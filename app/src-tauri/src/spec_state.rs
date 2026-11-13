//! The specs of the open workspace (concept §7): spec files found by `relay_core::spec::detect`
//! and remote specs from their cached copies, loaded off the UI thread and kept until a spec
//! document changes. The Tauri glue is `commands/spec.rs`.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use relay_core::Severity;
use relay_core::spec::{
    CoverageRequest, LoadOptions, MediaType, Operation, Spec, SpecDiagnostic, SpecFile, SpecMatch,
    coverage, detect, load_bytes, load_file, sniff,
};
use relay_core::workspace::ContentHash;

use crate::dto_spec::{
    MatchResult, OperationDocs, OperationRef, ProblemSeverity, RequestSpecMatch, SpecCoverage,
    SpecEndpoint, SpecLocation, SpecMediaType, SpecOverview, SpecParameter, SpecProblem,
    SpecRequestBody, SpecResponse, SpecSource, SpecState, SpecSummary,
};
use crate::dto_wave3::relative;
use crate::settings::RemoteSpec;
use crate::state::{WorkspaceState, lock};

/// Bytes `sniff` looks at; the same window `detect` uses.
const SNIFF_BYTES: usize = 64 * 1024;

pub struct LoadedSpec {
    pub id: String,
    pub source: SpecSource,
    /// The reason a spec cannot be used is its only problem.
    pub result: Result<Arc<Spec>, SpecProblem>,
}

#[derive(Default)]
pub struct SpecIndex {
    pub specs: Vec<LoadedSpec>,
    /// A load runs; its result replaces `specs` unless a newer load started.
    pub indexing: bool,
    /// Set once the first load started, so reopening the same folder does not load again.
    pub started: bool,
    generation: u64,
    /// Spec files and every file their `$ref`s loaded, canonical, to decide whether a changed
    /// document concerns the specs.
    documents: HashSet<PathBuf>,
}

impl SpecIndex {
    pub fn overview(&self, root: &Path) -> SpecOverview {
        SpecOverview {
            specs: self.specs.iter().map(|spec| summary(spec, root)).collect(),
            endpoints: self
                .ready()
                .flat_map(|(id, spec)| endpoints(id, spec))
                .collect(),
            indexing: self.indexing,
        }
    }

    pub fn ready(&self) -> impl Iterator<Item = (&str, &Arc<Spec>)> {
        self.specs
            .iter()
            .filter_map(|loaded| Some((loaded.id.as_str(), loaded.result.as_ref().ok()?)))
    }

    /// The first spec that loaded: files by path, then remote specs. The schema check after a
    /// send uses it (`spec_check::loaded_spec`), so it never parses a spec on the send path.
    pub fn first_ready(&self) -> Option<Arc<Spec>> {
        self.ready().next().map(|(_, spec)| Arc::clone(spec))
    }

    pub fn find(&self, id: &str) -> Option<&LoadedSpec> {
        self.specs.iter().find(|loaded| loaded.id == id)
    }

    /// `relay_core::spec::coverage` of every ready spec, summed; an ambiguous request counts
    /// for each candidate, as in `relay spec coverage`.
    pub fn coverage(&self, requests: &[CoverageRequest]) -> SpecCoverage {
        self.ready().fold(
            SpecCoverage {
                covered: 0,
                total: 0,
                uncovered: Vec::new(),
            },
            |sum, (id, spec)| {
                let found = coverage(spec, requests.iter().cloned());
                let uncovered = found
                    .operations
                    .iter()
                    .filter(|op| op.requests.is_empty())
                    .map(|op| endpoint(id, &spec.operations[op.operation]));
                SpecCoverage {
                    covered: sum.covered + found.covered(),
                    total: sum.total + found.total(),
                    uncovered: sum.uncovered.into_iter().chain(uncovered).collect(),
                }
            },
        )
    }
}

/// `specs/<root key>/<first 16 hex digits of SHA-256 of the URL>`: names from a URL never become
/// file names.
pub fn cache_file(cache_dir: &Path, url: &str) -> PathBuf {
    let hash = ContentHash::of(url.as_bytes()).to_hex();
    cache_dir.join(&hash[..16])
}

/// Reads every spec of the workspace. Slow for big specs, so callers run it off the UI thread.
pub fn load_all(
    root: &Path,
    trusted: bool,
    remotes: &[RemoteSpec],
    cache_dir: &Path,
) -> (Vec<LoadedSpec>, HashSet<PathBuf>) {
    let mut documents = HashSet::new();
    let mut specs = Vec::new();
    for file in detect(root) {
        documents.insert(canonical(&file.path));
        let result = load_detected(&file, root, trusted).map(Arc::new);
        if let Ok(spec) = &result {
            documents.extend(
                spec.documents()
                    .map(|(_, label)| canonical(Path::new(label))),
            );
        }
        let relative = relative(&file.relative, Path::new(""));
        specs.push(LoadedSpec {
            id: relative.clone(),
            source: SpecSource::File {
                path: file.path.display().to_string(),
                relative,
            },
            result,
        });
    }
    for remote in remotes {
        specs.push(LoadedSpec {
            id: remote.url.clone(),
            source: SpecSource::Remote {
                url: remote.url.clone(),
                loaded_at: remote.loaded_at,
            },
            result: load_cached(&cache_file(cache_dir, &remote.url), &remote.url, root),
        });
    }
    (specs, documents)
}

/// Loads a spec file `detect` found. A symlink out of an untrusted workspace is a problem and
/// stays unread: `load_file` exempts the file it is given from the workspace check.
pub fn load_detected(file: &SpecFile, root: &Path, trusted: bool) -> Result<Spec, SpecProblem> {
    if file.outside_root && !trusted {
        let shown = relative(&file.relative, Path::new(""));
        return Err(SpecProblem {
            code: "spec.outside_workspace",
            severity: ProblemSeverity::Error,
            message: format!(
                "{shown} resolves outside the workspace and is not loaded without trust"
            ),
            file: shown,
            line: None,
            column: None,
        });
    }
    let options = LoadOptions {
        root: root.to_path_buf(),
        allow_outside_workspace: trusted,
    };
    load_file(&file.path, &options).map_err(|error| problem(&error, root))
}

fn load_cached(file: &Path, url: &str, root: &Path) -> Result<Arc<Spec>, SpecProblem> {
    let bytes = std::fs::read(file).map_err(|error| SpecProblem {
        code: "spec.unreadable",
        severity: ProblemSeverity::Error,
        message: format!("the cached copy of {url} cannot be read: {error}"),
        file: url.to_owned(),
        line: None,
        column: None,
    })?;
    load_bytes(&bytes, url)
        .map(Arc::new)
        .map_err(|error| problem(&error, root))
}

/// Starts a load on its own thread; `notify` runs after the result is stored. A load that a
/// newer one overtook drops its result, so the last change always wins.
pub fn reindex(workspace: &Arc<WorkspaceState>, notify: impl FnOnce() + Send + 'static) {
    let generation = {
        let mut index = lock(&workspace.specs);
        index.generation += 1;
        index.indexing = true;
        index.started = true;
        index.generation
    };
    let (trusted, remotes) = {
        let config = lock(&workspace.config);
        (config.trusted, config.remote_specs.clone())
    };
    let workspace = Arc::clone(workspace);
    std::thread::spawn(move || {
        let (specs, documents) =
            load_all(&workspace.root, trusted, &remotes, &workspace.spec_cache);
        {
            let mut index = lock(&workspace.specs);
            if index.generation != generation {
                return;
            }
            index.specs = specs;
            index.documents = documents;
            index.indexing = false;
        }
        notify();
    });
}

/// Whether a changed `.json`/`.yaml` file is a loaded spec document, or now looks like a spec.
pub fn concerns(index: &SpecIndex, path: &Path) -> bool {
    if index.documents.contains(&canonical(path)) || index.documents.contains(path) {
        return true;
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    std::io::Read::read_to_end(
        &mut std::io::Read::take(&mut file, SNIFF_BYTES as u64),
        &mut head,
    )
    .is_ok()
        && sniff(&head).is_some()
}

/// Matches requests against every ready spec (concept §7.3). `choices` are the remembered
/// operations by `<relative file>#<key>`, `file` is the relative path of the request file.
pub fn match_targets(
    index: &SpecIndex,
    targets: &[relay_core::runner::RequestTarget],
    file: &str,
    choices: &BTreeMap<String, OperationRef>,
) -> Vec<RequestSpecMatch> {
    if index.ready().next().is_none() {
        return Vec::new();
    }
    targets
        .iter()
        .map(|target| {
            let result = match_one(index, &target.method, &target.url);
            let choice = choices.get(&format!("{file}#{}", target.key));
            RequestSpecMatch {
                index: target.index,
                key: target.key.clone(),
                result: apply_choice(result, choice),
            }
        })
        .collect()
}

fn match_one(index: &SpecIndex, method: &str, url: &str) -> MatchResult {
    let mut candidates: Vec<Vec<SpecEndpoint>> = Vec::new();
    let mut methods: Vec<String> = Vec::new();
    for (id, spec) in index.ready() {
        match spec.match_request(method, url) {
            SpecMatch::Matched(found) => {
                candidates.push(vec![endpoint(id, &spec.operations[found.operation])]);
            }
            SpecMatch::Ambiguous { candidates: found } => candidates.push(
                found
                    .iter()
                    .map(|c| endpoint(id, &spec.operations[c.operation]))
                    .collect(),
            ),
            SpecMatch::NotInSpec { methods: other } => {
                for name in other {
                    if !methods.contains(&name) {
                        methods.push(name);
                    }
                }
            }
        }
    }
    let mut all: Vec<SpecEndpoint> = candidates.into_iter().flatten().collect();
    match all.len() {
        0 => MatchResult::NotInSpec { methods },
        1 => MatchResult::Matched {
            operation: all.remove(0),
            chosen: false,
            candidates: Vec::new(),
        },
        _ => MatchResult::Ambiguous { candidates: all },
    }
}

fn apply_choice(result: MatchResult, choice: Option<&OperationRef>) -> MatchResult {
    let MatchResult::Ambiguous { candidates } = result else {
        return result;
    };
    let picked = choice.and_then(|choice| {
        candidates
            .iter()
            .find(|c| {
                c.spec_id == choice.spec_id && c.method == choice.method && c.path == choice.path
            })
            .cloned()
    });
    match picked {
        Some(operation) => MatchResult::Matched {
            operation,
            chosen: true,
            candidates,
        },
        None => MatchResult::Ambiguous { candidates },
    }
}

pub fn docs(index: &SpecIndex, operation: &OperationRef, root: &Path) -> Option<OperationDocs> {
    let spec = index.find(&operation.spec_id)?.result.as_ref().ok()?;
    let op = spec.operations.iter().find(|op| {
        op.method.eq_ignore_ascii_case(&operation.method) && op.path == operation.path
    })?;
    let media = |media: &MediaType| SpecMediaType {
        media_type: media.media_type.clone(),
        schema: media
            .schema
            .as_ref()
            .map(|schema| spec.bundle_schema(schema)),
        schema_name: media
            .schema
            .as_ref()
            .and_then(|schema| schema.ref_name().map(str::to_owned)),
        examples: media.examples.clone(),
    };
    Some(OperationDocs {
        endpoint: endpoint(&operation.spec_id, op),
        spec_title: spec.title.clone(),
        description: op.description.clone(),
        tags: op.tags.clone(),
        parameters: op
            .parameters
            .iter()
            .map(|p| SpecParameter {
                name: p.name.clone(),
                location: p.location,
                required: p.required,
                deprecated: p.deprecated,
                description: p.description.clone(),
                schema: p.schema.as_ref().map(|schema| spec.bundle_schema(schema)),
                enum_values: p.enum_values.clone(),
                examples: p.examples.clone(),
            })
            .collect(),
        request_body: op.request_body.as_ref().map(|body| SpecRequestBody {
            required: body.required,
            description: body.description.clone(),
            content: body.content.iter().map(media).collect(),
        }),
        responses: op
            .responses
            .iter()
            .map(|response| SpecResponse {
                status: response.status.clone(),
                description: response.description.clone(),
                content: response.content.iter().map(media).collect(),
            })
            .collect(),
        location: op.location.as_ref().map(|at| SpecLocation {
            file: shown_source(&at.source, root),
            line: at.line,
        }),
    })
}

pub fn summary(loaded: &LoadedSpec, root: &Path) -> SpecSummary {
    match &loaded.result {
        Ok(spec) => SpecSummary {
            id: loaded.id.clone(),
            source: loaded.source.clone(),
            state: SpecState::Ready,
            title: spec.title.clone(),
            version: Some(spec.version),
            api_version: spec.api_version.clone(),
            operation_count: spec.operations.len(),
            problems: spec.diagnostics.iter().map(|d| problem(d, root)).collect(),
        },
        Err(error) => SpecSummary {
            id: loaded.id.clone(),
            source: loaded.source.clone(),
            state: SpecState::Invalid,
            title: None,
            version: None,
            api_version: None,
            operation_count: 0,
            problems: vec![error.clone()],
        },
    }
}

fn endpoints<'a>(id: &'a str, spec: &'a Spec) -> impl Iterator<Item = SpecEndpoint> + 'a {
    spec.operations.iter().map(move |op| endpoint(id, op))
}

fn endpoint(id: &str, op: &Operation) -> SpecEndpoint {
    SpecEndpoint {
        spec_id: id.to_owned(),
        method: op.method.clone(),
        path: op.path.clone(),
        summary: op.summary.clone(),
        operation_id: op.operation_id.clone(),
        deprecated: op.deprecated,
    }
}

pub fn problem(diagnostic: &SpecDiagnostic, root: &Path) -> SpecProblem {
    let location = diagnostic.location.as_ref();
    SpecProblem {
        code: diagnostic.kind.code(),
        severity: if diagnostic.severity == Severity::Error {
            ProblemSeverity::Error
        } else {
            ProblemSeverity::Warning
        },
        message: diagnostic.message.clone(),
        file: shown_source(location.map_or(&diagnostic.source, |l| &l.source), root),
        line: location.map(|l| l.line),
        column: location.map(|l| l.column),
    }
}

/// Relative to the workspace when the source is a file inside it; a URL or outside path as is.
fn shown_source(source: &str, root: &Path) -> String {
    let path = Path::new(source);
    if path.starts_with(root) {
        return relative(path, root);
    }
    let canonical = canonical(path);
    if canonical.starts_with(root) {
        relative(&canonical, root)
    } else {
        source.to_owned()
    }
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

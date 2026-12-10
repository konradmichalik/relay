//! Baseline benchmarks for the CPU-bound stages: parse, resolve, response handler.
//! Targets are in `docs/concept.md` §10, results in `docs/benchmarks.md`.

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use relay_core::env::{EnvVariable, ValueSource, Visibility};
use relay_core::resolve::{Masker, ResolveContext, resolve};
use relay_core::script::{Globals, HandlerInput, HandlerOrigin, Limits, run_response_handler};
use relay_core::{Response, Timings, parse_file};
use serde_json::{Value, json};

const FIXTURES: [&str; 4] = [
    include_str!("../../../fixtures/project/auth.http"),
    include_str!("../../../fixtures/project/catalog.http"),
    include_str!("../../../fixtures/project/loans.http"),
    include_str!("../../../fixtures/project/shelves.http"),
];
const TARGET_LINES: usize = 1_000;

/// Repeats the fixture files as whole blocks and pads with comments to exactly 1,000 lines.
fn thousand_line_file() -> String {
    let mut lines: Vec<&str> = Vec::with_capacity(TARGET_LINES);
    'fill: loop {
        for fixture in FIXTURES {
            let block: Vec<&str> = fixture.lines().collect();
            if lines.len() + block.len() + 1 > TARGET_LINES {
                break 'fill;
            }
            lines.push("###");
            lines.extend(block);
        }
    }
    lines.resize(TARGET_LINES, "# padding");
    lines.join("\n") + "\n"
}

fn bench_parse(c: &mut Criterion) {
    let text = thousand_line_file();
    let path = Path::new("bench.http");
    let parsed = parse_file(path, &text);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    assert!(
        parsed.requests.len() > 100,
        "expected the fixtures repeated"
    );
    c.bench_function("parse/1000_lines", |b| {
        b.iter(|| parse_file(black_box(path), black_box(&text)));
    });
}

const RESOLVE_FILE: &str = r#"@scheme = http
@api = {{host}}/v{{version}}
@shelf = s-{{shelfNumber}}
@book = b-1042
@page = 2
@limit = 25
@sort = family
@lang = en
@trace = {{tenant}}-{{region}}-trace
@agent = relay-bench/{{version}}

### Create a loan
POST {{scheme}}://{{api}}/shelves/{{shelf}}/loans?page={{page}}&limit={{limit}}&sort={{sort}}
Authorization: Bearer {{token}}
X-Api-Key: {{apiKey}}
X-Tenant: {{tenant}}
X-Region: {{region}}
X-Trace: {{trace}}
Accept-Language: {{lang}}
User-Agent: {{agent}}
Content-Type: application/json

{
  "book": "{{book}}",
  "reader": "{{readerId}}",
  "days": {{loanDays}},
  "shelf": "{{shelf}}",
  "notify": "{{notifyEmail}}",
  "secret": "{{clientSecret}}"
}
"#;

fn env_var(value: Value, visibility: Visibility) -> EnvVariable {
    EnvVariable {
        value,
        source: ValueSource {
            file: PathBuf::from("http-client.env.json"),
            environment: "local".to_owned(),
            visibility,
        },
    }
}

fn resolve_context(root: PathBuf) -> ResolveContext {
    let mut ctx = ResolveContext::new(root);
    let public = [
        ("host", json!("localhost:8787")),
        ("version", json!(2)),
        ("shelfNumber", json!(7)),
        ("tenant", json!("bookshelf")),
        ("region", json!("eu-central")),
        ("readerId", json!("r-311")),
        ("loanDays", json!(14)),
    ];
    let private = [
        ("token", json!("fixture-token-1")),
        ("apiKey", json!("fixture-api-key")),
        ("notifyEmail", json!("reader@example.invalid")),
        ("clientSecret", json!("fixture-secret")),
    ];
    for (name, value) in public {
        ctx.env
            .public
            .insert(name.to_owned(), env_var(value, Visibility::Public));
    }
    for (name, value) in private {
        ctx.env
            .private
            .insert(name.to_owned(), env_var(value, Visibility::Private));
    }
    ctx
}

fn bench_resolve(c: &mut Criterion) {
    let root = std::env::temp_dir();
    let parsed = parse_file(&root.join("bench.http"), RESOLVE_FILE);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    let request = parsed.requests.last().expect("a request");
    let ctx = resolve_context(root);
    let resolved = resolve(&parsed, request, &ctx).expect("resolves");
    assert!(
        resolved
            .request
            .url
            .starts_with("http://localhost:8787/v2/shelves/s-7/loans"),
        "{}",
        resolved.request.url
    );
    c.bench_function("resolve/21_variables", |b| {
        b.iter(|| resolve(black_box(&parsed), black_box(request), black_box(&ctx)));
    });
}

const HANDLER: &str = r#"
client.test("Book list is complete", function () {
    var items = response.body.items;
    client.assert(response.status === 200, "status should be 200");
    client.assert(items.length === 16, "expected 16 books");
    client.assert(items[3].author.family === "Author 3", "author of the fourth book");
    client.assert(response.body.page.next === 2, "next page should be 2");
});
client.global.set("firstBookId", response.body.items[0].id);
"#;

/// A ~2 KB JSON list of books, the shape a typical API returns.
fn json_response() -> Response {
    let items: Vec<Value> = (0..16)
        .map(|i| {
            json!({
                "id": format!("b-{}", 1000 + i),
                "title": format!("Lighthouse keeper volume {i}"),
                "author": { "id": format!("a-{i}"), "family": format!("Author {i}") },
                "year": 1990 + i,
                "available": i % 2 == 0,
            })
        })
        .collect();
    let body = json!({ "items": items, "page": { "current": 1, "next": 2, "size": 16 } });
    Response {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: body.to_string().into_bytes(),
        timings: Timings::default(),
        redirects: Vec::new(),
    }
}

fn bench_script(c: &mut Criterion) {
    let response = json_response();
    assert!(
        (1_800..=2_600).contains(&response.body.len()),
        "body is {} bytes",
        response.body.len()
    );
    let globals = Globals::new();
    let environment = Globals::new();
    let input = HandlerInput {
        response: &response,
        method: "GET",
        url: "http://localhost:8787/catalog/books",
        globals: &globals,
        global_headers: &[],
        environment: &environment,
        variables: &Globals::new(),
        origin: HandlerOrigin {
            path: Path::new("bench.http"),
            first_line: 1,
        },
        limits: Limits::default(),
    };
    let outcome = run_response_handler(HANDLER, &input);
    assert!(
        outcome.assertion_failures.is_empty() && outcome.tests.len() == 1,
        "{outcome:?}"
    );
    assert_eq!(outcome.globals["firstBookId"], json!("b-1000"));
    c.bench_function("script/test_on_2kb_json", |b| {
        b.iter(|| run_response_handler(black_box(HANDLER), black_box(&input)));
    });
}

/// Ten private values that do not occur in a 2 MB JSON body: what every response of a workspace
/// with a private env file goes through before it is shown or stored.
fn bench_mask(c: &mut Criterion) {
    let values: Vec<String> = (0..10).map(|i| format!("s3cr3t-value-{i:02}")).collect();
    let masker = Masker::new(&values);
    let mut body = String::new();
    for i in 0.. {
        if body.len() >= 2 * 1024 * 1024 {
            break;
        }
        let _ = writeln!(body, "{{\"id\": {i}, \"title\": \"Book {i}\"}},");
    }
    assert_eq!(masker.apply(&body), body);
    c.bench_function("mask/2mb_json_10_values", |b| {
        b.iter(|| masker.apply(black_box(&body)));
    });
}

fn config() -> Criterion {
    Criterion::default().measurement_time(Duration::from_secs(5))
}

criterion_group! {
    name = benches;
    config = config();
    targets = bench_parse, bench_resolve, bench_script, bench_mask
}
criterion_main!(benches);

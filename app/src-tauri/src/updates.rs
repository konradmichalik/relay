//! Opt-in update check (concept §6.7 "Update available", §6.9 General). Off by default; when on,
//! at most one request a day to the GitHub releases API, sent through relay-core's own engine, with
//! nothing but a `relay/<version>` User-Agent. Only app releases (`app-v*` tags) count; CLI
//! releases (`cli/v*`), drafts and prereleases are ignored.

use std::time::Duration;

use relay_core::engine::{Engine, HttpEngine};
use relay_core::{RequestOptions, ResolvedRequest};
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::settings::AppSettings;

pub const RELEASES_API: &str =
    "https://api.github.com/repos/konradmichalik/relay/releases?per_page=50";

const APP_TAG_PREFIX: &str = "app-v";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// Short on purpose: the check runs at launch and must never be noticed when the network is slow.
const PHASE_TIMEOUT: Duration = Duration::from_secs(4);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(8);

/// What the last check left in `app.json`. Times are milliseconds since the Unix epoch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateCheckRecord {
    /// The last request, successful or not; the daily limit counts from here.
    pub attempted_at: u64,
    /// The last request that got an answer.
    pub succeeded_at: Option<u64>,
    /// The newest app release that answer listed; `None` when there was none yet.
    pub latest_version: Option<String>,
}

/// The last known result, as Settings › General shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateStatus {
    /// The setting is off; nothing is sent.
    Off,
    /// On, but no request has been answered yet.
    NotChecked,
    UpToDate {
        checked_at: u64,
    },
    Available {
        version: String,
        checked_at: u64,
    },
}

/// `checked` is true when this call sent the request; the launch toast shows only then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub checked: bool,
    pub status: UpdateStatus,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The highest version among published, final `app-v*` releases. Tags that do not parse as
/// semver are skipped rather than failing the check.
pub fn newest_app_release(json: &[u8]) -> Result<Option<Version>, serde_json::Error> {
    let releases: Vec<Release> = serde_json::from_slice(json)?;
    Ok(releases
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = Version::parse(release.tag_name.strip_prefix(APP_TAG_PREFIX)?).ok()?;
            version.pre.is_empty().then_some(version)
        })
        .max())
}

/// A clock that went backwards (attempt in the future) counts as due, so a wrong system time
/// cannot silence the check for good.
pub fn is_due(record: Option<&UpdateCheckRecord>, now_ms: u64) -> bool {
    record
        .is_none_or(|record| now_ms < record.attempted_at || now_ms - record.attempted_at >= DAY_MS)
}

/// Compares against the running version at read time, so a stored result goes stale on its own
/// once the app itself is updated.
pub fn status(settings: &AppSettings, running: &Version) -> UpdateStatus {
    if !settings.check_for_updates {
        return UpdateStatus::Off;
    }
    let Some(record) = &settings.update_check else {
        return UpdateStatus::NotChecked;
    };
    let Some(checked_at) = record.succeeded_at else {
        return UpdateStatus::NotChecked;
    };
    match record
        .latest_version
        .as_deref()
        .and_then(|latest| Version::parse(latest).ok())
    {
        Some(latest) if latest > *running => UpdateStatus::Available {
            version: latest.to_string(),
            checked_at,
        },
        _ => UpdateStatus::UpToDate { checked_at },
    }
}

/// The record after a request at `now_ms`; a failure keeps the previous answer.
pub fn record_attempt<E>(
    previous: Option<&UpdateCheckRecord>,
    now_ms: u64,
    answer: &Result<Option<Version>, E>,
) -> UpdateCheckRecord {
    let previous = previous.cloned().unwrap_or_default();
    match answer {
        Ok(latest) => UpdateCheckRecord {
            attempted_at: now_ms,
            succeeded_at: Some(now_ms),
            latest_version: latest.as_ref().map(ToString::to_string),
        },
        Err(_) => UpdateCheckRecord {
            attempted_at: now_ms,
            ..previous
        },
    }
}

/// One GET through relay-core's engine: platform TLS, the environment proxy, no cookies kept.
pub async fn fetch_newest(running: &Version) -> Result<Option<Version>, String> {
    let engine = HttpEngine::new().map_err(|error| error.to_string())?;
    let request = ResolvedRequest {
        method: "GET".to_owned(),
        url: RELEASES_API.to_owned(),
        headers: vec![
            ("User-Agent".to_owned(), format!("relay/{running}")),
            (
                "Accept".to_owned(),
                "application/vnd.github+json".to_owned(),
            ),
        ],
        body: None,
        options: RequestOptions {
            follow_redirects: true,
            connection_timeout: PHASE_TIMEOUT,
            read_timeout: PHASE_TIMEOUT,
            use_cookie_jar: false,
            ..RequestOptions::default()
        },
    };
    let response = tokio::time::timeout(TOTAL_TIMEOUT, engine.send(&request))
        .await
        .map_err(|_| "timed out".to_owned())?
        .map_err(|error| error.to_string())?;
    if response.status != 200 {
        return Err(format!("GitHub answered {}", response.status));
    }
    newest_app_release(&response.body).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn version(text: &str) -> Version {
        Version::parse(text).expect("version")
    }

    fn on(record: Option<UpdateCheckRecord>) -> AppSettings {
        AppSettings {
            check_for_updates: true,
            update_check: record,
            ..AppSettings::default()
        }
    }

    #[test]
    fn only_published_app_releases_count() {
        let json = br#"[
            {"tag_name": "app-v0.12.0", "draft": true, "prerelease": false},
            {"tag_name": "app-v0.11.0", "draft": false, "prerelease": true},
            {"tag_name": "cli/v9.0.0", "draft": false, "prerelease": false},
            {"tag_name": "app-v0.10.1-beta.1", "draft": false, "prerelease": false},
            {"tag_name": "app-vnext", "draft": false, "prerelease": false},
            {"tag_name": "app-v0.9.0", "draft": false, "prerelease": false, "name": "relay app 0.9.0"},
            {"tag_name": "app-v0.10.0", "draft": false, "prerelease": false},
            {"tag_name": "v1.0.0", "draft": false, "prerelease": false}
        ]"#;

        assert_eq!(
            newest_app_release(json).expect("json"),
            Some(version("0.10.0"))
        );
    }

    #[test]
    fn no_app_release_and_broken_json() {
        let json = br#"[{"tag_name": "cli/v0.1.0", "draft": false, "prerelease": false}]"#;

        assert_eq!(newest_app_release(json).expect("json"), None);
        assert_eq!(newest_app_release(b"[]").expect("json"), None);
        assert!(newest_app_release(br#"{"message": "API rate limit exceeded"}"#).is_err());
    }

    #[test]
    fn the_check_is_due_once_a_day() {
        let record = UpdateCheckRecord {
            attempted_at: NOW,
            ..UpdateCheckRecord::default()
        };

        assert!(is_due(None, NOW));
        assert!(!is_due(Some(&record), NOW));
        assert!(!is_due(Some(&record), NOW + DAY_MS - 1));
        assert!(is_due(Some(&record), NOW + DAY_MS));
        assert!(is_due(Some(&record), NOW - 1), "clock moved back");
    }

    #[test]
    fn status_compares_with_the_running_version() {
        let found = |latest: Option<&str>| {
            on(Some(UpdateCheckRecord {
                attempted_at: NOW,
                succeeded_at: Some(NOW),
                latest_version: latest.map(str::to_owned),
            }))
        };
        let running = version("0.1.0");

        assert_eq!(status(&AppSettings::default(), &running), UpdateStatus::Off);
        assert_eq!(status(&on(None), &running), UpdateStatus::NotChecked);
        assert_eq!(
            status(&found(Some("0.2.0")), &running),
            UpdateStatus::Available {
                version: "0.2.0".to_owned(),
                checked_at: NOW
            }
        );
        assert_eq!(
            status(&found(Some("0.1.0")), &running),
            UpdateStatus::UpToDate { checked_at: NOW }
        );
        assert_eq!(
            status(&found(Some("0.2.0")), &version("0.3.0")),
            UpdateStatus::UpToDate { checked_at: NOW }
        );
        assert_eq!(
            status(&found(None), &running),
            UpdateStatus::UpToDate { checked_at: NOW }
        );
        assert_eq!(
            status(&found(Some("garbage")), &running),
            UpdateStatus::UpToDate { checked_at: NOW }
        );
    }

    #[test]
    fn a_failure_counts_for_the_limit_and_keeps_the_last_answer() {
        let answered = record_attempt::<String>(None, NOW, &Ok(Some(version("0.2.0"))));
        let failed = record_attempt(Some(&answered), NOW + DAY_MS, &Err("offline"));

        assert_eq!(
            answered,
            UpdateCheckRecord {
                attempted_at: NOW,
                succeeded_at: Some(NOW),
                latest_version: Some("0.2.0".to_owned()),
            }
        );
        assert_eq!(failed.attempted_at, NOW + DAY_MS);
        assert_eq!(failed.succeeded_at, Some(NOW));
        assert_eq!(failed.latest_version.as_deref(), Some("0.2.0"));
        assert!(!is_due(Some(&failed), NOW + DAY_MS + 1));
        assert_eq!(
            record_attempt::<String>(Some(&answered), NOW + 5, &Ok(None)).latest_version,
            None
        );
    }

    #[test]
    fn status_serializes_for_the_webview() {
        let json = serde_json::to_value(UpdateStatus::Available {
            version: "0.2.0".to_owned(),
            checked_at: NOW,
        })
        .expect("json");

        assert_eq!(
            json,
            serde_json::json!({"kind": "available", "version": "0.2.0", "checkedAt": NOW})
        );
    }
}

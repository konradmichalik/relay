//! The opt-in update check (M4-05); the rules live in `crate::updates`.

use std::time::{SystemTime, UNIX_EPOCH};

use semver::Version;
use tauri::{AppHandle, State};

use crate::dto::CommandError;
use crate::settings;
use crate::state::AppState;
use crate::updates::{self, UpdateCheck, UpdateStatus};

fn running_version(app: &AppHandle) -> Version {
    app.package_info().version.clone()
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The stored result; never sends anything. Tauri needs a `Result` for async commands that
/// borrow state.
#[tauri::command]
pub async fn update_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateStatus, CommandError> {
    let stored = settings::load(&settings::app_settings_path(state.data_dir()));
    Ok(updates::status(&stored, &running_version(&app)))
}

/// Sends the request only when the setting is on and, unless `manual` (Check now), when the last
/// attempt is a day old. A failed request is still recorded so a launch retries the next day.
#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    manual: bool,
) -> Result<UpdateCheck, CommandError> {
    let path = settings::app_settings_path(state.data_dir());
    let running = running_version(&app);
    let stored: settings::AppSettings = settings::load(&path);
    let now = now_ms();
    if !stored.check_for_updates || (!manual && !updates::is_due(stored.update_check.as_ref(), now))
    {
        return Ok(UpdateCheck {
            checked: false,
            status: updates::status(&stored, &running),
        });
    }

    let answer = updates::fetch_newest(&running).await;

    // Read again: the language may have been saved while the request was out.
    let current: settings::AppSettings = settings::load(&path);
    let record = updates::record_attempt(current.update_check.as_ref(), now, &answer);
    let next = settings::AppSettings {
        update_check: Some(record),
        ..current
    };
    settings::save(&path, &next).map_err(|error| {
        CommandError::new(
            "usage.unwritable_file",
            format!("{}: {error}", path.display()),
        )
    })?;
    answer.map_err(|message| CommandError::new("app.update_check", message))?;
    Ok(UpdateCheck {
        checked: true,
        status: updates::status(&next, &running),
    })
}

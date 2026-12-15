//! Per-host disk cache of the last successful inbox rows. Display-only: a
//! cached row renders immediately on the next start and is replaced by the
//! first successful refresh; opening a PR always fetches a fresh snapshot.
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Utc};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use super::Dashboard;
use super::model::{Row, Scope};

#[derive(Serialize, Deserialize)]
struct ScopeCache {
    viewer: Option<String>,
    limited: bool,
    saved_at: DateTime<Utc>,
    rows: Vec<Row>,
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    scopes: HashMap<String, ScopeCache>,
}

const VERSION: u32 = 1;

fn path(host: &str) -> Option<PathBuf> {
    let dirs = ProjectDirs::from("", "", "tuicr")?;
    Some(path_in(dirs.cache_dir(), host))
}

fn path_in(dir: &std::path::Path, host: &str) -> PathBuf {
    let slug: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    dir.join("inbox").join(format!("{slug}.json"))
}

fn scope_from_label(label: &str) -> Option<Scope> {
    match label {
        "Inbox" => Some(Scope::Inbox),
        "Requested" => Some(Scope::Requested),
        "Authored" => Some(Scope::Authored),
        "Commented" => Some(Scope::Participating),
        _ => None,
    }
}

/// Fill each known scope's queue from the cache. Returns true when at least
/// one scope was restored. A missing or corrupt cache is a silent no-op.
pub(super) fn restore(dashboard: &mut Dashboard) -> bool {
    let Some(file) = path(&dashboard.options.host) else {
        return false;
    };
    restore_from(dashboard, &file)
}

pub(super) fn restore_from(dashboard: &mut Dashboard, file_path: &std::path::Path) -> bool {
    if dashboard.options.repo_scoped && dashboard.repo.is_some() {
        return false;
    }

    let Some(file) = fs::read(file_path)
        .ok()
        .and_then(|raw| serde_json::from_slice::<CacheFile>(&raw).ok())
    else {
        return false;
    };
    if file.version != VERSION {
        return false;
    }
    let now = Utc::now();
    let mut restored = false;
    for (label, scope_cache) in file.scopes {
        let Some(scope) = scope_from_label(&label) else {
            continue;
        };
        if scope_cache.rows.is_empty() {
            continue;
        }
        let elapsed = now
            .signed_duration_since(scope_cache.saved_at)
            .to_std()
            .unwrap_or(Duration::ZERO);
        let queue = dashboard.queues.entry(scope).or_default();
        queue.viewer = scope_cache.viewer;
        queue.rows = scope_cache.rows;
        queue.limited = scope_cache.limited;
        queue.loaded_at = Some(std::time::Instant::now() - elapsed);
        restored = true;
    }
    if restored {
        dashboard.message = "Showing cached rows · refreshing".into();
    }
    restored
}

/// Persist every scope that holds loaded rows. Best effort: a failed write
/// only means the next start shows no cached rows.
pub(super) fn persist(dashboard: &Dashboard) {
    let Some(file_path) = path(&dashboard.options.host) else {
        return;
    };
    persist_to(dashboard, &file_path)
}

pub(super) fn persist_to(dashboard: &Dashboard, file_path: &std::path::Path) {
    if dashboard.options.repo_scoped && dashboard.repo.is_some() {
        return;
    }

    let mut scopes = HashMap::new();
    for (scope, queue) in &dashboard.queues {
        let Some(label) = scope_label(*scope) else {
            continue;
        };
        if queue.rows.is_empty() || queue.loaded_at.is_none() {
            continue;
        }
        scopes.insert(
            label.to_string(),
            ScopeCache {
                viewer: queue.viewer.clone(),
                limited: queue.limited,
                saved_at: Utc::now(),
                rows: queue.rows.clone(),
            },
        );
    }
    if scopes.is_empty() {
        return;
    }
    let file = CacheFile {
        version: VERSION,
        scopes,
    };
    let Ok(raw) = serde_json::to_vec(&file) else {
        return;
    };
    if let Some(dir) = file_path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = file_path.with_extension("json.tmp");
    if fs::write(&tmp, &raw).is_ok() {
        let _ = fs::rename(&tmp, file_path);
    }
}

fn scope_label(scope: Scope) -> Option<&'static str> {
    match scope {
        Scope::Inbox => Some("Inbox"),
        Scope::Requested => Some("Requested"),
        Scope::Authored => Some("Authored"),
        Scope::Participating => Some("Commented"),
        // The repo scope's rows belong to whichever checkout started the
        // dashboard; caching them would replay one project's PRs in another.
        Scope::Search | Scope::Repo => None,
    }
}

use std::collections::HashMap;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Inbox,
    Requested,
    Authored,
    Participating,
    Search,
    /// Every open PR of one project, resolved from the checkout tuicr
    /// started in; not limited to PRs the viewer is involved with.
    Repo,
}

impl Scope {
    pub const TABS: [Self; 4] = [
        Self::Inbox,
        Self::Requested,
        Self::Authored,
        Self::Participating,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Inbox => "Inbox",
            Self::Requested => "Requested",
            Self::Authored => "Authored",
            Self::Participating => "Commented",
            Self::Search => "Search",
            Self::Repo => "Repo",
        }
    }
    pub fn queries(self, org: Option<&str>, search: &str, repo: Option<&str>) -> Vec<String> {
        let queries: Vec<String> = match self {
            Self::Inbox => vec![
                "is:open author:@me".to_string(),
                "is:open review-requested:@me".to_string(),
                "is:open commenter:@me -author:@me".to_string(),
            ],
            Self::Requested => vec!["is:open review-requested:@me".to_string()],
            Self::Authored => vec!["is:open author:@me".to_string()],
            Self::Participating => vec!["is:open commenter:@me -author:@me".to_string()],
            Self::Search => vec![search.to_string()],
            Self::Repo => vec![format!("is:open repo:{}", repo.unwrap_or_default())],
        };
        queries
            .into_iter()
            .map(|q| {
                // The repo scope already names one project; an org: qualifier
                // could only narrow it away.
                let org_suffix = if self == Self::Repo {
                    String::new()
                } else {
                    org.map(|o| format!(" org:{o}")).unwrap_or_default()
                };
                let repo_suffix = if self == Self::Repo {
                    String::new()
                } else {
                    repo.map(|r| format!(" repo:{r}")).unwrap_or_default()
                };
                format!("is:pr {q}{org_suffix}{repo_suffix}")
            })
            .collect()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub number: u64,
    pub title: String,
    pub repository: Repository,
    pub author: Option<Actor>,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub head_ref_oid: String,
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub is_draft: bool,
    pub state: String,
    pub review_decision: Option<String>,
    pub mergeable: String,
    pub labels: Connection<Label>,
    pub review_threads: Connection<ThreadState>,
    #[serde(default)]
    pub review_requests: Option<Connection<ReviewRequest>>,
    pub commits: Connection<CommitNode>,
    pub body: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub name_with_owner: String,
    pub squash_merge_allowed: bool,
    pub merge_commit_allowed: bool,
    pub rebase_merge_allowed: bool,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Actor {
    pub login: String,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRequest {
    pub requested_reviewer: Option<RequestedReviewer>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RequestedReviewer {
    pub login: Option<String>,
    pub slug: Option<String>,
    pub organization: Option<Actor>,
}
impl RequestedReviewer {
    pub fn label(&self) -> String {
        if let Some(login) = &self.login {
            format!("@{login}")
        } else if let Some(slug) = &self.slug {
            self.organization.as_ref().map_or_else(
                || format!("@{slug}"),
                |org| format!("@{}/{slug}", org.login),
            )
        } else {
            "unavailable reviewer".into()
        }
    }
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Label {
    pub name: String,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadState {
    pub is_resolved: bool,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CommitNode {
    pub commit: Commit,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub committed_date: DateTime<Utc>,
    pub status_check_rollup: Option<CheckState>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CheckState {
    pub state: String,
}
#[derive(Debug, Clone, Deserialize, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub has_next_page: bool,
    pub end_cursor: Option<String>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection<T> {
    pub nodes: Vec<T>,
    #[serde(default)]
    pub page_info: PageInfo,
}

impl Row {
    pub fn key(&self) -> String {
        format!("{}#{}", self.repository.name_with_owner, self.number)
    }
    pub fn url(&self, host: &str) -> String {
        format!(
            "https://{host}/{}/pull/{}",
            self.repository.name_with_owner, self.number
        )
    }
    pub fn author(&self) -> &str {
        self.author.as_ref().map_or("deleted", |a| &a.login)
    }
    pub fn review(&self) -> &str {
        match self.review_decision.as_deref() {
            Some("APPROVED") => "approved",
            Some("CHANGES_REQUESTED") => "changes requested",
            Some("REVIEW_REQUIRED") => "review required",
            _ => "review —",
        }
    }
    pub fn checks(&self) -> &str {
        match self
            .commits
            .nodes
            .last()
            .and_then(|n| n.commit.status_check_rollup.as_ref())
            .map(|s| s.state.as_str())
        {
            Some("SUCCESS") => "checks passed",
            Some("FAILURE" | "ERROR") => "checks failed",
            Some("PENDING" | "EXPECTED") => "checks pending",
            _ => "checks —",
        }
    }
    pub fn open_threads(&self) -> String {
        format!(
            "{}{} open",
            self.review_threads
                .nodes
                .iter()
                .filter(|t| !t.is_resolved)
                .count(),
            if self.review_threads.page_info.has_next_page {
                "+"
            } else {
                ""
            }
        )
    }
    pub fn labels(&self) -> String {
        let mut text = self
            .labels
            .nodes
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if self.labels.page_info.has_next_page {
            text.push_str(", …");
        }
        text
    }
    pub fn matches(&self, filter: &str) -> bool {
        let haystack = format!(
            "{} {} {} {} {} {}",
            self.key(),
            self.title,
            self.author(),
            self.head_ref_name,
            self.base_ref_name,
            self.labels()
        )
        .to_lowercase();
        filter
            .split_whitespace()
            .all(|word| haystack.contains(&word.to_lowercase()))
    }
}

#[derive(Debug, Clone)]
pub struct Source {
    pub query: String,
    pub cursor: Option<String>,
    pub done: bool,
}
impl Source {
    pub fn new(query: String) -> Self {
        Self {
            query,
            cursor: None,
            done: false,
        }
    }
}

#[derive(Debug)]
pub struct Batch {
    pub viewer: Option<String>,
    pub rows: Vec<Row>,
    pub sources: Vec<Source>,
    pub limited: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub enum Sort {
    #[default]
    Updated,
    Size,
    Created,
    Repository,
}
impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Updated => Self::Size,
            Self::Size => Self::Created,
            Self::Created => Self::Repository,
            Self::Repository => Self::Updated,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Updated => "updated ↓",
            Self::Size => "size ↑",
            Self::Created => "created ↓",
            Self::Repository => "repository",
        }
    }
}

#[derive(Default)]
pub struct Queue {
    pub viewer: Option<String>,
    pub rows: Vec<Row>,
    pub sources: Vec<Source>,
    pub filter: String,
    pub cursor: usize,
    pub scroll: usize,
    pub attempted_at: Option<Instant>,
    pub loaded_at: Option<Instant>,
    pub error: Option<String>,
    pub limited: bool,
    pub sort: Sort,
}
impl Queue {
    pub fn visible(&self) -> Vec<&Row> {
        self.rows
            .iter()
            .filter(|r| r.matches(&self.filter))
            .collect()
    }
    pub fn selected(&self) -> Option<&Row> {
        self.visible().get(self.cursor).copied()
    }
    pub fn has_more(&self) -> bool {
        self.sources.iter().any(|s| !s.done)
    }
    pub fn clamp(&mut self) {
        self.cursor = self.cursor.min(self.visible().len().saturating_sub(1));
    }
    pub fn move_by(&mut self, delta: isize) {
        self.cursor = self.cursor.saturating_add_signed(delta);
        self.clamp();
    }
    pub fn apply(&mut self, batch: Batch, replace: bool) {
        if let Some(viewer) = batch.viewer {
            self.viewer = Some(viewer);
        }
        let selected = self.selected().map(Row::key);
        let mut by_key: HashMap<String, Row> = if replace {
            HashMap::new()
        } else {
            self.rows.drain(..).map(|r| (r.key(), r)).collect()
        };
        for row in batch.rows {
            by_key.insert(row.key(), row);
        }
        self.rows = by_key.into_values().collect();
        self.sources = batch.sources;
        self.limited = batch.limited;
        self.loaded_at = Some(Instant::now());
        self.error = None;
        self.sort_and_restore(selected);
    }
    pub fn cycle_sort(&mut self) {
        let selected = self.selected().map(Row::key);
        self.sort = self.sort.next();
        self.sort_and_restore(selected);
    }
    fn sort_and_restore(&mut self, selected: Option<String>) {
        self.rows.sort_by(|a, b| {
            let order = match self.sort {
                Sort::Updated => b.updated_at.cmp(&a.updated_at),
                Sort::Created => b.created_at.cmp(&a.created_at),
                Sort::Size => (a.additions.saturating_add(a.deletions))
                    .cmp(&b.additions.saturating_add(b.deletions)),
                Sort::Repository => a
                    .repository
                    .name_with_owner
                    .cmp(&b.repository.name_with_owner),
            };
            order.then_with(|| a.key().cmp(&b.key()))
        });
        if let Some(index) =
            selected.and_then(|key| self.visible().iter().position(|r| r.key() == key))
        {
            self.cursor = index;
        }
        self.clamp();
    }
}

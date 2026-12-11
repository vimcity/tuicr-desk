use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::model::{Batch, Row, Source};
use crate::forge::github::gh::{GhCommandRunner, SystemGhRunner};

const FIELDS: &str = r#"__typename ... on PullRequest {
  number title body state isDraft headRefName baseRefName headRefOid
  additions deletions changedFiles createdAt updatedAt reviewDecision mergeable
  author { login }
  repository { nameWithOwner squashMergeAllowed mergeCommitAllowed rebaseMergeAllowed }
  labels(first:20) { nodes { name } pageInfo { hasNextPage } }
  reviewRequests(first:30) { nodes { requestedReviewer { ... on User { login } ... on Team { slug organization { login } } } } pageInfo { hasNextPage } }
  reviewThreads(first:100) { nodes { isResolved } pageInfo { hasNextPage } }
  commits(last:1) { nodes { commit { committedDate statusCheckRollup { state } } } }
}"#;

pub struct Client<R = SystemGhRunner> {
    pub host: String,
    pub runner: R,
}
impl<R: GhCommandRunner> Client<R> {
    pub fn call(&self, args: Vec<String>) -> Result<String> {
        self.runner
            .run(&args)
            .map_err(|e| anyhow::anyhow!("GitHub request failed: {e:?}"))
    }
    pub fn graphql(&self, query: String, vars: Vec<(String, Value)>) -> Result<Value> {
        let payload = json!({"query": query, "variables": vars.into_iter().collect::<serde_json::Map<_, _>>()});
        let args = vec![
            "api".into(),
            "graphql".into(),
            "--hostname".into(),
            self.host.clone(),
            "--input".into(),
            "-".into(),
        ];
        let text = self
            .runner
            .run_with_stdin(&args, &payload.to_string())
            .map_err(|e| {
                anyhow::anyhow!(
                    "GitHub request failed; verify the outcome before retrying a write: {e:?}"
                )
            })?;
        checked_response(&text)
    }
    pub fn load(&self, sources: &[Source]) -> Result<Batch> {
        let mut fields = Vec::new();
        let mut declarations = Vec::new();
        let mut vars = Vec::new();
        for (i, source) in sources.iter().enumerate().filter(|(_, s)| !s.done) {
            declarations.push(format!("$q{i}:String!,$a{i}:String"));
            fields.push(format!("s{i}:search(query:$q{i},type:ISSUE,first:30,after:$a{i}) {{ issueCount pageInfo {{ hasNextPage endCursor }} nodes {{ {FIELDS} }} }}"));
            vars.push((format!("q{i}"), source.query.clone().into()));
            if let Some(cursor) = &source.cursor {
                vars.push((format!("a{i}"), cursor.clone().into()));
            }
        }
        if fields.is_empty() {
            bail!("No more inbox results");
        }
        let query = format!(
            "query PrdeskInbox({}) {{ viewer {{ login }} {} }}",
            declarations.join(","),
            fields.join(" ")
        );
        let value = self.graphql(query, vars)?;
        let mut next = sources.to_vec();
        let mut rows = Vec::new();
        let mut limited = false;
        for (i, source) in next.iter_mut().enumerate().filter(|(_, s)| !s.done) {
            let conn = value
                .pointer(&format!("/data/s{i}"))
                .filter(|v| v.is_object())
                .context("Missing inbox search results")?;
            let nodes = conn["nodes"].as_array().context("Missing inbox rows")?;
            for node in nodes {
                if node.is_null() || node["__typename"] != "PullRequest" {
                    continue;
                }
                let row: Row =
                    serde_json::from_value(node.clone()).context("Invalid PR metadata")?;
                validate_row(&row)?;
                rows.push(row);
            }
            let info: super::model::PageInfo = serde_json::from_value(conn["pageInfo"].clone())
                .context("Missing inbox pagination")?;
            source.done = !info.has_next_page;
            if info.has_next_page && (info.end_cursor.is_none() || info.end_cursor == source.cursor)
            {
                bail!("Inbox pagination did not advance");
            }
            source.cursor = info.end_cursor;
            limited |= conn["issueCount"].as_u64().unwrap_or(0) > 1000;
        }
        Ok(Batch {
            viewer: value
                .pointer("/data/viewer/login")
                .and_then(Value::as_str)
                .map(str::to_owned),
            rows,
            sources: next,
            limited,
        })
    }
    pub fn threads(
        &self,
        row: &Row,
    ) -> Result<Vec<crate::forge::remote_comments::RemoteReviewThread>> {
        use crate::forge::github::review_threads::{build_query, parse_graphql_page};
        let (owner, name) = row
            .repository
            .name_with_owner
            .split_once('/')
            .context("Invalid PR repository")?;
        let mut cursor: Option<String> = None;
        let mut threads = Vec::new();
        for _ in 0..100 {
            let mut vars = vec![
                ("owner".into(), owner.into()),
                ("name".into(), name.into()),
                ("number".into(), row.number.into()),
            ];
            if let Some(after) = &cursor {
                vars.push(("after".into(), Value::String(after.clone())));
            }
            let query = build_query(cursor.as_deref()).replace(
                "comments(first: 100) {",
                "comments(first: 100) { pageInfo { hasNextPage }",
            );
            let value = self.graphql(query, vars)?;
            if value
                .pointer("/data/repository/pullRequest")
                .is_none_or(Value::is_null)
            {
                bail!("PR threads are unavailable");
            }
            let connection = value
                .pointer("/data/repository/pullRequest/reviewThreads")
                .context("Missing review thread connection")?;
            if connection["pageInfo"].is_null() {
                bail!("Missing thread pagination; results are incomplete");
            }
            if connection["nodes"].as_array().is_some_and(|nodes| {
                nodes
                    .iter()
                    .any(|t| t["comments"]["pageInfo"]["hasNextPage"] == true)
            }) {
                bail!(
                    "A thread exceeds 100 comments; open this PR in the browser for the complete discussion"
                );
            }
            let page = parse_graphql_page(&value.to_string())?;
            threads.extend(page.threads);
            let Some(info) = page.page_info.filter(|p| p.has_next_page) else {
                return Ok(threads);
            };
            if info.end_cursor.is_none() || info.end_cursor == cursor {
                bail!("Thread pagination did not advance");
            }
            cursor = info.end_cursor;
        }
        bail!("Thread pagination limit reached; open this PR in the browser")
    }
    pub fn write_thread(&self, row: &Row, id: &str, action: &ThreadAction) -> Result<String> {
        let value = self.graphql("query PrdeskThreadState($id:ID!){node(id:$id){... on PullRequestReviewThread {id isResolved viewerCanResolve viewerCanUnresolve pullRequest {number repository {nameWithOwner}}}}}".into(), vec![("id".into(), id.into())])?;
        let node = &value["data"]["node"];
        if node["id"].as_str() != Some(id)
            || node["pullRequest"]["number"].as_u64() != Some(row.number)
            || node["pullRequest"]["repository"]["nameWithOwner"].as_str()
                != Some(&row.repository.name_with_owner)
        {
            bail!("Thread no longer belongs to the selected PR; nothing was sent");
        }
        let (query, vars, pointer) = match action {
            ThreadAction::Reply(body) => {
                if body.trim().is_empty() {
                    bail!("Reply cannot be empty");
                }
                (
                    "mutation PrdeskThreadWrite($id:ID!,$body:String!){addPullRequestReviewThreadReply(input:{pullRequestReviewThreadId:$id,body:$body}){comment{id}}}",
                    vec![
                        ("id".into(), id.into()),
                        ("body".into(), body.clone().into()),
                    ],
                    "/data/addPullRequestReviewThreadReply/comment/id",
                )
            }
            ThreadAction::Resolve(resolve) => {
                let capability = if *resolve {
                    "viewerCanResolve"
                } else {
                    "viewerCanUnresolve"
                };
                if node["isResolved"].as_bool() == Some(*resolve) {
                    bail!("Thread state changed; reload threads before acting");
                }
                if node[capability] != true {
                    bail!("You do not have permission to change this thread");
                }
                let query = if *resolve {
                    "mutation PrdeskThreadWrite($id:ID!){resolveReviewThread(input:{threadId:$id}){thread{id}}}"
                } else {
                    "mutation PrdeskThreadWrite($id:ID!){unresolveReviewThread(input:{threadId:$id}){thread{id}}}"
                };
                (
                    query,
                    vec![("id".into(), id.into())],
                    if *resolve {
                        "/data/resolveReviewThread/thread/id"
                    } else {
                        "/data/unresolveReviewThread/thread/id"
                    },
                )
            }
        };
        let result = self.graphql(query.into(), vars)?;
        if result.pointer(pointer).and_then(Value::as_str).is_none() {
            bail!("No thread-write receipt returned; verify the outcome before retrying");
        }
        Ok(format!("{} · {}", row.key(), action.label()))
    }
    pub fn mutate(&self, row: &Row, action: Action) -> Result<String> {
        let fresh: Value = serde_json::from_str(&self.call(vec![
            "pr".into(),
            "view".into(),
            row.url(&self.host),
            "--json".into(),
            "headRefOid,state".into(),
        ])?)?;
        if fresh["headRefOid"].as_str() != Some(&row.head_ref_oid)
            || fresh["state"].as_str() != Some(&row.state)
        {
            bail!(
                "PR changed since the queue loaded; refresh and confirm again. Nothing was sent."
            );
        }
        let (method, suffix, body) = match action {
            Action::Merge => (
                "PUT",
                "/merge",
                json!({"sha": row.head_ref_oid, "merge_method": "squash"}),
            ),
            Action::MergeCommit => (
                "PUT",
                "/merge",
                json!({"sha": row.head_ref_oid, "merge_method": "merge"}),
            ),
            Action::Rebase => (
                "PUT",
                "/merge",
                json!({"sha": row.head_ref_oid, "merge_method": "rebase"}),
            ),
            Action::Close => ("PATCH", "", json!({"state": "closed"})),
            Action::Reopen => ("PATCH", "", json!({"state": "open"})),
            Action::Update => (
                "PUT",
                "/update-branch",
                json!({"expected_head_sha": row.head_ref_oid}),
            ),
        };
        let args = vec![
            "api".into(),
            format!(
                "repos/{}/pulls/{}{suffix}",
                row.repository.name_with_owner, row.number
            ),
            "--hostname".into(),
            self.host.clone(),
            "--method".into(),
            method.into(),
            "--input".into(),
            "-".into(),
        ];
        let out = self
            .runner
            .run_with_stdin(&args, &body.to_string())
            .map_err(|e| {
                anyhow::anyhow!(
                    "Action failed; outcome may be unknown. Refresh before retrying: {e:?}"
                )
            })?;
        let result = checked_response(&out)?;
        if action.is_merge() && result["merged"] != true {
            bail!("Merge not completed: {}", result["message"]);
        }
        if matches!(action, Action::Close | Action::Reopen)
            && result["state"].as_str()
                != Some(if action == Action::Close {
                    "closed"
                } else {
                    "open"
                })
        {
            bail!("No matching state-change receipt; verify the outcome before retrying");
        }
        Ok(format!("{}: {}", row.key(), action.success()))
    }
}

pub fn checked_response(text: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(text).context("Invalid GitHub JSON response")?;
    if value["errors"].as_array().is_some_and(|e| !e.is_empty()) {
        bail!("GitHub: {}", value["errors"]);
    }
    Ok(value)
}
fn validate_row(row: &Row) -> Result<()> {
    let parts: Vec<_> = row.repository.name_with_owner.split('/').collect();
    if row.number == 0
        || parts.len() != 2
        || parts.iter().any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
        || ![40, 64].contains(&row.head_ref_oid.len())
        || !row.head_ref_oid.bytes().all(|b| b.is_ascii_hexdigit())
    {
        bail!("Invalid PR identity or revision from GitHub");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Merge,
    MergeCommit,
    Rebase,
    Close,
    Reopen,
    Update,
}
impl Action {
    pub fn is_merge(self) -> bool {
        matches!(self, Self::Merge | Self::MergeCommit | Self::Rebase)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Merge => "Squash merge",
            Self::MergeCommit => "Merge commit",
            Self::Rebase => "Rebase merge",
            Self::Close => "Close PR",
            Self::Reopen => "Reopen PR",
            Self::Update => "Update branch from base",
        }
    }
    fn success(self) -> &'static str {
        match self {
            Self::Merge | Self::MergeCommit | Self::Rebase => "merged",
            Self::Close => "closed",
            Self::Reopen => "reopened",
            Self::Update => "branch update requested",
        }
    }
    pub fn allowed(self, row: &Row) -> bool {
        match self {
            Self::Reopen => row.state == "CLOSED",
            Self::Merge => {
                row.state == "OPEN" && !row.is_draft && row.repository.squash_merge_allowed
            }
            Self::MergeCommit => {
                row.state == "OPEN" && !row.is_draft && row.repository.merge_commit_allowed
            }
            Self::Rebase => {
                row.state == "OPEN" && !row.is_draft && row.repository.rebase_merge_allowed
            }
            Self::Close | Self::Update => row.state == "OPEN",
        }
    }
}

#[derive(Clone)]
pub enum ThreadAction {
    Reply(String),
    Resolve(bool),
}
impl ThreadAction {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Reply(_) => "Reply to thread",
            Self::Resolve(true) => "Resolve thread",
            Self::Resolve(false) => "Reopen thread",
        }
    }
}

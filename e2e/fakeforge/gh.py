"""Fake `gh`: PR open/list/ready, REST (files, commits, compare, contents, reviews), GraphQL.

Fixtures: data/github/. Knobs (env): E2E_VARIANT / E2E_VARIANT_FILE (overlay dir),
E2E_LIST_ROWS / E2E_LIST_FAIL_ABOVE (PR list size, failing load-more),
E2E_HEAD_MODE=once|every (PR head moves while the PR opens), E2E_HOLD_DIR (core),
E2E_BASE_OID / E2E_HEAD_OID (PR SHAs that a local repo holds), E2E_DIFF_TOO_LARGE=1 (GitHub refuses the PR diff).
"""

from __future__ import annotations

import json
import os
import re
import urllib.parse

from .core import Fake

API_VALUE_FLAGS = ("-H", "--hostname", "--jq", "-f", "-F", "--method", "--input", "-X")
EMPTY_THREADS = {
    "data": {
        "repository": {
            "pullRequest": {"reviewThreads": {"pageInfo": {"hasNextPage": False, "endCursor": None}, "nodes": []}}
        }
    }
}
EMPTY_REVIEWS = {
    "data": {
        "repository": {"pullRequest": {"reviews": {"pageInfo": {"hasNextPage": False, "endCursor": None}, "nodes": []}}}
    }
}
EMPTY_METADATA = {
    "data": {
        "viewer": {"login": "reviewer"},
        "repository": {
            "pullRequest": {"reviews": {"pageInfo": {"hasNextPage": False, "endCursor": None}, "nodes": []}}
        },
    }
}
REVIEW_CREATED = (
    '{"id": 1001, "html_url": "https://github.com/octo/demo/pull/1#pullrequestreview-1001", "state": "COMMENTED"}'
)


def handle(f: Fake) -> None:
    argv = f.argv
    f.start(read_stdin="--input" in argv and f.flag("--input") == "-")
    if argv[:2] == ["pr", "list"]:
        return pr_list(f)
    if argv[:2] == ["pr", "view"]:
        return pr_view(f)
    if argv[:2] == ["pr", "diff"]:
        if os.environ.get("E2E_DIFF_TOO_LARGE"):
            f.fail("HTTP 406: Sorry, the diff exceeded the maximum number of files (300).")
        f.serve("pr_diff.patch")
    if argv[:2] == ["pr", "ready"]:  # :ready / :draft (--undo); gh prints its notice on stderr
        f.out("")
    if argv[:1] != ["api"]:
        f.unexpected("unsupported gh command")
    if "--jq" in argv:  # tuicr's fork-parent probe: `api repos/o/r --jq {parent:...}`
        if re.fullmatch(r"repos/[^/]+/[^/]+", argv[1]):
            f.serve("repo_parent.json", '{"parent":null}\n')
        f.unexpected("unsupported --jq call")
    fields = {}
    for i, a in enumerate(argv):
        if a in ("-f", "-F") and "=" in argv[i + 1]:
            k, v = argv[i + 1].split("=", 1)
            fields[k] = v
    pos = f.positional(argv[1:], API_VALUE_FLAGS)
    if pos == ["graphql"]:
        if f.stdin:
            payload = json.loads(f.stdin)
            fields = {"query": payload["query"], **{k: str(v) for k, v in payload.get("variables", {}).items()}}
        return graphql(f, fields)
    return rest(f, pos[0] if pos else "")


def pr_list(f: Fake) -> None:
    """`gh pr list`: the fixture rows (or E2E_LIST_ROWS generated ones), narrowed like the real gh by `--head <branch>`
    (exact head branch name) and truncated to `--limit`."""
    # E2E_LIST_ROWS=N: serve N rows; E2E_LIST_FAIL_ABOVE=M: --limit > M fails (a failing load-more)
    limit = int(f.flag("--limit") or 30)
    above = os.environ.get("E2E_LIST_FAIL_ABOVE")
    if above and limit > int(above):
        f.fail("simulated network failure")
    rows = f.load_json("pr_list.json")
    if os.environ.get("E2E_LIST_ROWS"):
        rows = [
            dict(
                rows[0],
                number=i,
                title=f"Row {i} {'alpha' if i % 2 else 'beta'}",
                url=f"https://github.com/octo/demo/pull/{i}",
            )
            for i in range(1, int(os.environ["E2E_LIST_ROWS"]) + 1)
        ]
    head = f.flag("--head")
    if head is not None:
        rows = [r for r in rows if r["headRefName"] == head]
    f.out(json.dumps(rows[:limit]) + "\n")


def data_calls_so_far(f: Fake) -> int:
    """Number of PR data calls (files/commits/diff) already logged: drives E2E_HEAD_MODE."""
    n = 0
    if f.log and os.path.exists(f.log):
        for line in open(f.log):
            try:
                a = json.loads(line)["argv"]
            except Exception:
                continue
            if any(
                x.startswith(("repos/octo/demo/pulls/1/files", "repos/octo/demo/pulls/1/commits"))
                or x in ("pulls/1/files", "pulls/1/commits")
                for x in a
            ) or a[:2] == ["pr", "diff"]:
                n += 1
    return n


def pr_view(f: Fake) -> None:
    mode = os.environ.get("E2E_HEAD_MODE")
    oids = {
        k: os.environ[e] for k, e in (("baseRefOid", "E2E_BASE_OID"), ("headRefOid", "E2E_HEAD_OID")) if e in os.environ
    }
    if oids:
        f.out(json.dumps(f.load_json("pr_view.json") | oids) + "\n")
    if not mode:
        if f.flag("--json") == "headRefOid,state":
            moved = os.environ.get("E2E_INBOX_MOVE_HEAD_FILE")
            f.out({"headRefOid": "4" * 40 if moved and os.path.exists(moved) else "2" * 40, "state": "OPEN"})
        f.serve("pr_view.json")
    # once: head A (2222..) until the first data call, then 4444..;
    # every: a new head after every data call (a push racing PR open)
    n = data_calls_so_far(f)
    body = f.load_json("pr_view.json")
    if mode == "once":
        body["headRefOid"] = "2" * 40 if n == 0 else "4" * 40
    else:
        body["headRefOid"] = ("%x" % (n % 16)) * 40 if n else "2" * 40
    f.out(json.dumps(body) + "\n")


def fixture_name(rel: str) -> str:
    """Fixture files are stored under Windows-safe names: `\\` -> _BACKSLASH_, `?` -> _QUESTION_."""
    return rel.replace("\\", "_BACKSLASH_").replace("?", "_QUESTION_")


def graphql(f: Fake, fields: dict[str, str]) -> None:
    q = fields.get("query", "")
    if "PrdeskThreadState" in q:
        state = f.state_json("inbox-thread-state.json", {})
        f.out(
            {
                "data": {
                    "node": {
                        "id": fields["id"],
                        "isResolved": state.get("resolved", False),
                        "viewerCanResolve": True,
                        "viewerCanUnresolve": True,
                        "pullRequest": {"number": 1, "repository": {"nameWithOwner": "platform/api"}},
                    }
                }
            }
        )
    if "PrdeskThreadWrite" in q:
        state = f.state_json("inbox-thread-state.json", {})
        if "addPullRequestReviewThreadReply" in q:
            state["reply"] = fields["body"]
            result = {"addPullRequestReviewThreadReply": {"comment": {"id": "REPLY1"}}}
        else:
            resolve = "unresolveReviewThread" not in q
            state["resolved"] = resolve
            result = {"resolveReviewThread" if resolve else "unresolveReviewThread": {"thread": {"id": fields["id"]}}}
        f.save_state("inbox-thread-state.json", state)
        f.out({"data": result})
    if "PrdeskInbox" in q:
        if os.environ.get("E2E_INBOX_FAIL_FILE") and os.path.exists(os.environ["E2E_INBOX_FAIL_FILE"]):
            f.fail("simulated inbox request failure")
        rows = f.load_json("inbox.json")
        data = {"viewer": {"login": "alice"}}
        for key, query in fields.items():
            if not re.fullmatch(r"q\d+", key):
                continue
            index = key[1:]
            if "review-requested:@me" in query:
                selected = rows[1:2]
            elif "commenter:@me" in query:
                selected = rows[2:3]
            elif "author:@me" in query:
                selected = rows[:1]
            else:
                selected = rows
            more = os.environ.get("E2E_INBOX_PAGES") == "1" and "a" + index not in fields
            if "a" + index in fields:
                selected = [dict(r, number=r["number"] + 10, title="Next page " + r["title"]) for r in selected]
            data["s" + index] = {
                "nodes": selected,
                "issueCount": len(selected) * 2 if more else len(selected),
                "pageInfo": {"hasNextPage": more, "endCursor": "page2" if more else None},
            }
        f.out({"data": data})
    if "committedDate" in q:
        repo = {
            f"pr{n}": {"commits": {"nodes": [{"commit": {"committedDate": "2026-01-02T03:04:05Z"}}]}}
            for n in re.findall(r"pr(\d+): pullRequest", q)
        }
        f.out(json.dumps({"data": {"repository": repo}}) + "\n")
    if "object(expression" in q:
        f._hold("blob_texts")
        repo = {}
        for k, v in fields.items():
            m = re.fullmatch(r"e(\d+)", k)
            if m:
                p = os.path.join(f.data_dir, "contents", fixture_name(v.split(":", 1)[1]))
                repo[f"f{m.group(1)}"] = {"text": open(p).read(), "isTruncated": False} if os.path.exists(p) else None
        f.out(json.dumps({"data": {"repository": repo}}) + "\n")
    if "reviewThreads" in q:
        if os.path.exists(f.state_path("inbox-thread-state.json")):
            state = f.state_json("inbox-thread-state.json", {})
            value = f.load_json("threads.json")
            thread = value["data"]["repository"]["pullRequest"]["reviewThreads"]["nodes"][0]
            thread["isResolved"] = state.get("resolved", False)
            if state.get("reply"):
                thread["comments"]["nodes"].append(
                    {"id": "REPLY1", "body": state["reply"], "author": {"login": "reviewer"}}
                )
            f.out(value)
        f.serve("threads.json", json.dumps(EMPTY_THREADS))
    if "viewer { login }" in q:
        f.serve("review_metadata.json", json.dumps(EMPTY_METADATA))
    if "reviews(first" in q:
        f.serve("review_summaries.json", json.dumps(EMPTY_REVIEWS))
    f.unexpected("unrecognised graphql query")


def rest(f: Fake, endpoint: str) -> None:
    m = re.match(r"repos/[^/]+/[^/]+/(.*)", endpoint)
    if not m:
        f.unexpected("unrecognised api endpoint")
    path = m.group(1)
    method = f.flag("--method")
    if method == "POST" and re.fullmatch(r"pulls/\d+/reviews", path):
        f.serve("review_created.json", REVIEW_CREATED)
    if method == "PUT" and re.fullmatch(r"pulls/\d+/merge", path):
        f.out({"merged": True, "message": "merged"})
    if method == "PUT" and re.fullmatch(r"pulls/\d+/update-branch", path):
        f.out({"message": "Updating pull request branch"})
    if method == "PATCH" and re.fullmatch(r"pulls/\d+", path):
        f.out({"state": json.loads(f.stdin or "{}").get("state")})
    if method not in (None, "GET"):
        f.unexpected(f"unexpected {method} to {path}")
    base, _, query = path.partition("?")
    first_page = f.page(query) == "1"
    if re.fullmatch(r"pulls/\d+/files", base):
        f.serve("files.json") if first_page else f.out("[]\n")
    if re.fullmatch(r"pulls/\d+/commits", base):
        f.serve("commits.json") if first_page else f.out("[]\n")
    if base.startswith("compare/"):
        # Range-specific answers: <variant>/compare_end_<end-sha>.{json,patch}; fallback to the PR-wide files.
        end = base[len("compare/") :].split("...")[-1]
        diff_req = any("vnd.github.diff" in a for a in f.argv)
        rel = f"compare_end_{end}.{'patch' if diff_req else 'json'}"
        v = f.variant()
        if v and os.path.exists(os.path.join(f.data_dir, v, rel)):
            f.serve(rel)
        f.serve("pr_diff.patch" if diff_req else "compare.json")
    if base.startswith("contents/"):
        f.serve("contents/" + fixture_name(urllib.parse.unquote(base[len("contents/") :])))
    f.unexpected("unrecognised REST endpoint " + path)

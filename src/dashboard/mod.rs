//! Cross-repository attention queue. The existing PR TUI remains the review engine.
mod cache;
mod client;
mod model;
mod render;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use crate::cli::InboxOptions;
use crate::forge::github::gh::SystemGhRunner;
use crate::forge::remote_comments::RemoteReviewThread;
use crate::forge::traits::{ForgeKind, ForgeRepository};
use crate::terminal_state::TerminalFeatures;
use crate::theme::{AppearanceArg, Theme};
use client::{Action, Client, ThreadAction};
use model::{Batch, Queue, Row, Scope, Source};

pub(super) enum Prompt {
    Filter(String),
    Search(String),
    Reply(String),
}
pub(super) struct Confirmation {
    row: Row,
    action: Action,
}
pub(super) struct ThreadView {
    row: Row,
    threads: Vec<RemoteReviewThread>,
    cursor: usize,
    scroll: u16,
}
pub(super) struct ThreadConfirmation {
    row: Row,
    thread: RemoteReviewThread,
    action: ThreadAction,
}
enum Completed {
    Page {
        scope: Scope,
        replace: bool,
        search: String,
        result: Result<Batch>,
    },
    Action(Result<String>),
    Notice(Result<String>),
    Threads {
        key: String,
        result: Result<Vec<RemoteReviewThread>>,
    },
    ThreadWrite {
        row: Box<Row>,
        result: Result<String>,
    },
}

pub(super) struct Dashboard {
    options: InboxOptions,
    scope: Scope,
    /// The GitHub project of the checkout tuicr started in, when one is
    /// detected on the inbox host; enables the `Repo` scope.
    repo: Option<ForgeRepository>,
    queues: HashMap<Scope, Queue>,
    search: String,
    prompt: Option<Prompt>,
    confirm: Option<Confirmation>,
    thread_confirm: Option<ThreadConfirmation>,
    threads: Option<ThreadView>,
    pending: Option<Receiver<Completed>>,
    mutating: bool,
    detail_scroll: u16,
    message: String,
    help: bool,
    details: bool,
    preview: bool,
    viewport: usize,
}
impl Dashboard {
    fn new(options: InboxOptions) -> Self {
        let search = options.query.clone().unwrap_or_default();
        let scope = if search.is_empty() {
            Scope::Inbox
        } else {
            Scope::Search
        };
        let mut queues = HashMap::new();
        queues.insert(scope, Queue::default());
        let repo = detect_repo_scope(&options.host);
        let mut dashboard = Self {
            options,
            scope,
            repo,
            queues,
            search,
            prompt: None,
            confirm: None,
            thread_confirm: None,
            threads: None,
            pending: None,
            mutating: false,
            detail_scroll: 0,
            message: String::new(),
            help: false,
            details: false,
            preview: true,
            viewport: 1,
        };
        cache::restore(&mut dashboard);
        dashboard
    }
    fn queue(&self) -> &Queue {
        &self.queues[&self.scope]
    }
    /// The scope tabs on screen: the four personal scopes plus `Repo` when a
    /// checkout on the inbox host was detected.
    fn tabs(&self) -> Vec<Scope> {
        let mut tabs = Scope::TABS.to_vec();
        if self.repo.is_some() {
            tabs.push(Scope::Repo);
        }
        tabs
    }
    fn queue_mut(&mut self) -> &mut Queue {
        self.queues.entry(self.scope).or_default()
    }
    fn switch(&mut self, scope: Scope) {
        self.scope = scope;
        self.queues.entry(scope).or_default();
        self.message.clear();
        self.details = false;
    }
    fn load(&mut self, replace: bool) {
        if self.pending.is_some() {
            return;
        }
        let scope = self.scope;
        let repo = self
            .repo
            .as_ref()
            .filter(|_| self.options.repo_scoped || scope == Scope::Repo)
            .map(|r| r.slug());
        let sources = if replace {
            scope
                .queries(self.options.org.as_deref(), &self.search, repo.as_deref())
                .into_iter()
                .map(Source::new)
                .collect()
        } else {
            self.queue().sources.clone()
        };
        if !replace && !self.queue().has_more() {
            return;
        }
        self.queue_mut().attempted_at = Some(Instant::now());
        let client = Client {
            host: self.options.host.clone(),
            runner: SystemGhRunner,
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let search = self.search.clone();
        std::thread::spawn(move || {
            let result = client.load(&sources);
            let _ = tx.send(Completed::Page {
                scope,
                replace,
                search,
                result,
            });
        });
    }
    fn poll(&mut self) {
        let result = self.pending.as_ref().map(Receiver::try_recv);
        match result {
            Some(Ok(event)) => {
                self.pending = None;
                match event {
                    Completed::Page {
                        scope,
                        replace,
                        search,
                        result,
                    } => {
                        if scope == Scope::Search && search != self.search {
                            return;
                        }
                        let queue = self.queues.entry(scope).or_default();
                        match result {
                            Ok(mut batch) => {
                                if let Some(repo) =
                                    self.repo.as_ref().filter(|_| self.options.repo_scoped)
                                {
                                    // GitHub treats multiple repo: search terms as a union.
                                    let slug = repo.slug();
                                    batch.rows.retain(|row| {
                                        row.repository.name_with_owner.eq_ignore_ascii_case(&slug)
                                    });
                                }
                                queue.apply(batch, replace);
                                cache::persist(self);
                            }
                            Err(e) => queue.error = Some(format!("{e:#}")),
                        }
                    }
                    Completed::Threads { key, result } => {
                        if let Some(view) = &mut self.threads
                            && view.row.key() == key
                        {
                            match result {
                                Ok(threads) => {
                                    view.threads = threads;
                                    view.cursor =
                                        view.cursor.min(view.threads.len().saturating_sub(1));
                                }
                                Err(e) => self.message = format!("{e:#}"),
                            }
                        }
                    }
                    Completed::ThreadWrite { row, result } => {
                        self.mutating = false;
                        match result {
                            Ok(message) => {
                                self.message = message;
                                if self
                                    .threads
                                    .as_ref()
                                    .is_some_and(|v| v.row.key() == row.key())
                                {
                                    self.load_threads(*row);
                                }
                            }
                            Err(e) => self.message = format!("{e:#}"),
                        }
                    }
                    Completed::Notice(result) => {
                        self.message = match result {
                            Ok(message) => message,
                            Err(e) => format!("{e:#}"),
                        };
                    }
                    Completed::Action(result) => {
                        self.mutating = false;
                        match result {
                            Ok(message) => {
                                self.message = message;
                                for queue in self.queues.values_mut() {
                                    queue.attempted_at = None;
                                }
                                self.load(true);
                            }
                            Err(e) => self.message = format!("{e:#}"),
                        }
                    }
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.pending = None;
                self.mutating = false;
                self.message =
                    "Background request stopped; verify any write outcome before retrying".into();
            }
            _ => {}
        }
        let queue = self.queue();
        let due = queue.attempted_at.is_none()
            || (self.options.refresh_seconds > 0
                && queue.error.is_none()
                && queue.attempted_at.is_some_and(|t| {
                    t.elapsed() >= Duration::from_secs(self.options.refresh_seconds)
                }));
        if due
            && self.pending.is_none()
            && self.prompt.is_none()
            && self.confirm.is_none()
            && self.thread_confirm.is_none()
            && self.threads.is_none()
        {
            self.load(true);
        }
    }
    fn load_threads(&mut self, row: Row) {
        if self.pending.is_some() {
            self.message = "Wait for the current request before loading threads".into();
            return;
        }
        if self
            .threads
            .as_ref()
            .is_none_or(|v| v.row.key() != row.key())
        {
            self.threads = Some(ThreadView {
                row: row.clone(),
                threads: Vec::new(),
                cursor: 0,
                scroll: 0,
            });
        }
        let client = Client {
            host: self.options.host.clone(),
            runner: SystemGhRunner,
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Completed::Threads {
                key: row.key(),
                result: client.threads(&row),
            });
        });
    }
    fn confirm_thread(&mut self) {
        let Some(ThreadConfirmation {
            row,
            thread,
            action,
        }) = self.thread_confirm.take()
        else {
            return;
        };
        let client = Client {
            host: self.options.host.clone(),
            runner: SystemGhRunner,
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.mutating = true;
        self.message = format!(
            "{} in progress; do not retry until the outcome is known",
            action.label()
        );
        std::thread::spawn(move || {
            let result = client.write_thread(&row, &thread.id, &action);
            let _ = tx.send(Completed::ThreadWrite {
                row: Box::new(row),
                result,
            });
        });
    }
    fn open_browser(&mut self) {
        if self.pending.is_some() {
            self.message = "Wait for the current request before opening the browser".into();
            return;
        }
        let row = self
            .threads
            .as_ref()
            .map(|v| &v.row)
            .or_else(|| self.queue().selected());
        let Some(row) = row else {
            return;
        };
        let url = row.url(&self.options.host);
        let key = row.key();
        let client = Client {
            host: self.options.host.clone(),
            runner: SystemGhRunner,
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = client
                .call(vec!["pr".into(), "view".into(), url, "--web".into()])
                .map(|_| format!("Opened {key} in browser"));
            let _ = tx.send(Completed::Notice(result));
        });
    }
    fn begin_action(&mut self, action: Action) {
        if self.pending.is_some() {
            self.message = "Wait for the current request before acting".into();
            return;
        }
        if let Some(row) = self.queue().selected().cloned() {
            if action.allowed(&row) {
                self.confirm = Some(Confirmation { row, action });
            } else {
                self.message =
                    "Action unavailable for this PR (state, draft, or repository merge policy)"
                        .into();
            }
        }
    }
    fn confirm_action(&mut self) {
        let Some(Confirmation { row, action }) = self.confirm.take() else {
            return;
        };
        let client = Client {
            host: self.options.host.clone(),
            runner: SystemGhRunner,
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.mutating = true;
        self.message = format!(
            "{} in progress; do not retry until the outcome is known",
            action.label()
        );
        std::thread::spawn(move || {
            let _ = tx.send(Completed::Action(client.mutate(&row, action)));
        });
    }
}

/// The GitHub project of the checkout at `cwd`, when its remote is a GitHub
/// forge on `host`. The inbox only speaks GitHub, so other kinds (and other
/// hosts) get no `Repo` scope rather than a query aimed at the wrong server.
fn detect_repo_scope(host: &str) -> Option<ForgeRepository> {
    let cwd = std::env::current_dir().ok()?;
    let repo = crate::forge::detect_forge_repository(&cwd)?;
    let same_host = repo
        .host
        .trim_end_matches('.')
        .eq_ignore_ascii_case(host.trim_end_matches('.'));
    (repo.kind == ForgeKind::GitHub && same_host).then_some(repo)
}

pub fn run(
    options: InboxOptions,
    theme: Theme,
    review_theme: Option<String>,
    review_appearance: Option<AppearanceArg>,
) -> Result<()> {
    let mut app = Dashboard::new(options);
    let mut terminal = TerminalFeatures::new().enter(io::stdout())?;
    terminal.repaint_from_scratch()?;
    loop {
        app.poll();
        terminal.draw(|f| render::draw(f, &mut app, &theme))?;
        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        let event = event::read()?;
        if matches!(event, Event::Resize(..)) {
            terminal.repaint_from_scratch()?;
            continue;
        }
        if let Event::Paste(text) = &event {
            if let Some(prompt) = &mut app.prompt {
                let reply = matches!(prompt, Prompt::Reply(_));
                let (Prompt::Filter(buf) | Prompt::Search(buf) | Prompt::Reply(buf)) = prompt;
                buf.extend(
                    text.chars()
                        .filter(|c| !c.is_control() || (reply && *c == '\n')),
                );
            }
            continue;
        }
        let Event::Key(key) = event else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if app.mutating {
                app.message = "Action running. Wait for its outcome before quitting.".into();
                continue;
            }
            break;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('l') {
            terminal.repaint_from_scratch()?;
            continue;
        }
        if app.thread_confirm.is_some() {
            match key.code {
                KeyCode::Char('y') => app.confirm_thread(),
                KeyCode::Esc | KeyCode::Char('n') => app.thread_confirm = None,
                _ => {}
            }
            continue;
        }
        if app.confirm.is_some() {
            match key.code {
                KeyCode::Char(c @ ('1' | '2' | '3')) => {
                    let confirm = app.confirm.as_mut().unwrap();
                    let action = match c {
                        '1' => Action::Merge,
                        '2' => Action::MergeCommit,
                        _ => Action::Rebase,
                    };
                    if confirm.action.is_merge() && action.allowed(&confirm.row) {
                        confirm.action = action;
                    }
                }
                KeyCode::Char('y') => app.confirm_action(),
                KeyCode::Esc | KeyCode::Char('n') => app.confirm = None,
                _ => {}
            }
            continue;
        }
        if let Some(prompt) = &mut app.prompt {
            let reply = matches!(prompt, Prompt::Reply(_));
            let buf = match prompt {
                Prompt::Filter(buf) | Prompt::Search(buf) | Prompt::Reply(buf) => buf,
            };
            match key.code {
                KeyCode::Esc => app.prompt = None,
                KeyCode::Enter if reply && key.modifiers.contains(KeyModifiers::ALT) => {
                    buf.push('\n')
                }
                KeyCode::Enter => match app.prompt.take().unwrap() {
                    Prompt::Reply(body) if !body.trim().is_empty() => {
                        if let Some(view) = &app.threads
                            && let Some(thread) = view.threads.get(view.cursor)
                        {
                            app.thread_confirm = Some(ThreadConfirmation {
                                row: view.row.clone(),
                                thread: thread.clone(),
                                action: ThreadAction::Reply(body),
                            });
                        }
                    }
                    Prompt::Filter(filter) => {
                        let queue = app.queue_mut();
                        queue.filter = filter;
                        queue.cursor = 0;
                        queue.scroll = 0;
                    }
                    Prompt::Search(query) if !query.trim().is_empty() => {
                        app.search = query;
                        app.queues.insert(Scope::Search, Queue::default());
                        app.switch(Scope::Search);
                    }
                    _ => {}
                },
                KeyCode::Backspace => {
                    buf.pop();
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => buf.clear(),
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    buf.push(c)
                }
                _ => {}
            }
            continue;
        }
        if app.help {
            app.help = false;
            continue;
        }
        if let Some(view) = &mut app.threads {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => app.threads = None,
                KeyCode::Char('j') | KeyCode::Down => {
                    view.cursor = (view.cursor + 1).min(view.threads.len().saturating_sub(1));
                    view.scroll = 0;
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    view.cursor = view.cursor.saturating_sub(1);
                    view.scroll = 0;
                }
                KeyCode::PageDown => view.scroll = view.scroll.saturating_add(10),
                KeyCode::PageUp => view.scroll = view.scroll.saturating_sub(10),
                KeyCode::Char('R') => {
                    let row = view.row.clone();
                    app.load_threads(row);
                }
                KeyCode::Char('r') if app.pending.is_none() && !view.threads.is_empty() => {
                    app.prompt = Some(Prompt::Reply(String::new()))
                }
                KeyCode::Char('x') if app.pending.is_none() => {
                    if let Some(thread) = view.threads.get(view.cursor) {
                        app.thread_confirm = Some(ThreadConfirmation {
                            row: view.row.clone(),
                            thread: thread.clone(),
                            action: ThreadAction::Resolve(!thread.is_resolved),
                        });
                    }
                }
                KeyCode::Char('B') => app.open_browser(),
                KeyCode::Char('?') => app.help = true,
                _ => {}
            }
            continue;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc if app.details => app.details = false,
            KeyCode::Char('q') => {
                if app.mutating {
                    app.message = "Action running. Wait for its outcome before quitting.".into();
                } else {
                    break;
                }
            }
            KeyCode::Esc => {
                let queue = app.queue_mut();
                queue.filter.clear();
                queue.clamp();
                app.message.clear();
            }
            KeyCode::Char('j') | KeyCode::Down if app.details => {
                app.detail_scroll = app.detail_scroll.saturating_add(1)
            }
            KeyCode::Char('k') | KeyCode::Up if app.details => {
                app.detail_scroll = app.detail_scroll.saturating_sub(1)
            }
            KeyCode::PageDown if app.details => {
                app.detail_scroll = app.detail_scroll.saturating_add(10)
            }
            KeyCode::PageUp if app.details => {
                app.detail_scroll = app.detail_scroll.saturating_sub(10)
            }
            KeyCode::Char('j') | KeyCode::Down => app.queue_mut().move_by(1),
            KeyCode::Char('k') | KeyCode::Up => app.queue_mut().move_by(-1),
            KeyCode::PageDown => {
                let n = app.viewport;
                app.queue_mut().move_by(n as isize);
            }
            KeyCode::PageUp => {
                let n = app.viewport;
                app.queue_mut().move_by(-(n as isize));
            }
            KeyCode::Char('g') | KeyCode::Home => app.queue_mut().cursor = 0,
            KeyCode::Char('G') | KeyCode::End => {
                app.queue_mut().cursor = usize::MAX;
                app.queue_mut().clamp();
            }
            KeyCode::Char('1') => app.switch(Scope::Inbox),
            KeyCode::Char('2') => app.switch(Scope::Requested),
            KeyCode::Char('3') => app.switch(Scope::Authored),
            KeyCode::Char('4') => app.switch(Scope::Participating),
            KeyCode::Char('5') if app.repo.is_some() => app.switch(Scope::Repo),
            KeyCode::Tab | KeyCode::BackTab => {
                let tabs = app.tabs();
                let pos = tabs.iter().position(|s| *s == app.scope).unwrap_or(0);
                let delta = if key.code == KeyCode::BackTab {
                    tabs.len() - 1
                } else {
                    1
                };
                app.switch(tabs[(pos + delta) % tabs.len()]);
            }
            KeyCode::Char('/') => app.prompt = Some(Prompt::Filter(app.queue().filter.clone())),
            KeyCode::Char('S') => app.prompt = Some(Prompt::Search(app.search.clone())),
            KeyCode::Char('s') => app.queue_mut().cycle_sort(),
            KeyCode::Char('R') => {
                app.message.clear();
                app.load(true);
            }
            KeyCode::Char('n') => app.load(false),
            KeyCode::Char('p') => {
                app.preview = !app.preview;
                app.details = false;
            }
            KeyCode::Char('d') | KeyCode::Char('u')
                if key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                // Ctrl-D/Ctrl-U scroll half a viewport. They must be matched
                // before the plain `d` toggle: crossterm reports Ctrl-D as
                // Char('d') with the CONTROL modifier.
                // viewport is roughly half the body height (rows are 4 lines tall
                // when the pane is roomy), so one viewport is about a half-page.
                let step = (app.viewport.max(1) * 2) as isize;
                let down = key.code == KeyCode::Char('d');
                if app.details {
                    if down {
                        app.detail_scroll = app.detail_scroll.saturating_add(step as u16);
                    } else {
                        app.detail_scroll = app.detail_scroll.saturating_sub(step as u16);
                    }
                } else if down {
                    app.queue_mut().move_by(step);
                } else {
                    app.queue_mut().move_by(-step);
                }
            }
            KeyCode::Char('d') => {
                app.details = !app.details;
                app.detail_scroll = 0;
            }
            KeyCode::Char('?') => app.help = true,
            KeyCode::Char('m') => {
                let action = [Action::Merge, Action::MergeCommit, Action::Rebase]
                    .into_iter()
                    .find(|a| app.queue().selected().is_some_and(|r| a.allowed(r)))
                    .unwrap_or(Action::Merge);
                app.begin_action(action);
            }
            KeyCode::Char('t') => {
                if let Some(row) = app.queue().selected().cloned() {
                    app.load_threads(row);
                }
            }
            KeyCode::Char('x') => app.begin_action(
                if app.queue().selected().is_some_and(|r| r.state == "CLOSED") {
                    Action::Reopen
                } else {
                    Action::Close
                },
            ),
            KeyCode::Char('u') => app.begin_action(Action::Update),
            KeyCode::Char('B') => app.open_browser(),
            KeyCode::Enter => {
                if let Some(row) = app.queue().selected().cloned() {
                    app.message = format!("Opening {}… loading review", row.key());
                    terminal.draw(|f| render::draw(f, &mut app, &theme))?;
                    let suspension = terminal.suspend_for_tui()?;
                    let mut command = Command::new(std::env::current_exe()?);
                    command.arg("--no-update-check");
                    if let Some(theme) = &review_theme {
                        command.args(["--theme", theme]);
                    }
                    if let Some(mode) = review_appearance {
                        command.args([
                            "--appearance",
                            match mode {
                                AppearanceArg::Light => "light",
                                AppearanceArg::Dark => "dark",
                                AppearanceArg::System => "system",
                            },
                        ]);
                    }
                    let result = command
                        .args(["pr", &row.url(&app.options.host)])
                        .stdin(Stdio::inherit())
                        .stdout(Stdio::inherit())
                        .stderr(Stdio::piped())
                        .output();
                    suspension.resume()?;
                    terminal.repaint_from_scratch()?;
                    app.message = match result {
                        Ok(output) if output.status.success() => {
                            "Returned to queue · R refreshes review status".into()
                        }
                        Ok(output) => format!(
                            "Reviewer failed ({}): {}",
                            output.status,
                            String::from_utf8_lossy(&output.stderr)
                                .lines()
                                .collect::<Vec<_>>()
                                .join(" · ")
                        ),
                        Err(e) => format!("Could not launch reviewer: {e}"),
                    };
                }
            }
            _ => {}
        }
    }
    terminal.restore()?;
    Ok(())
}

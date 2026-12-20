//! Shared history, comparisons and restore decisions for previews, push and pull.
use crate::{
    config::{App, State, safe},
    files::{File, Tree},
    git::{self, git, rev},
    snapshot::{self, META, initial_tree, rules, tree},
    ui,
};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, path::PathBuf, rc::Rc};

pub struct History {
    pub state: State,
    head: String,
    pub branch: String,
    pub target: String,
    pub ahead: bool,
    pub base: Rc<Tree>,
    pub committed: Rc<Tree>,
    pub remote: Rc<Tree>,
    seed: Tree,
}

impl History {
    pub fn load(app: &App, preview: bool) -> Result<Self> {
        let repo = &app.repo;
        let state = if app.dry && !app.state.try_exists()? {
            State::default()
        } else {
            app.baseline()?
        };
        let head = rev(repo, "HEAD")?;
        let branch = git(repo, &["symbolic-ref", "--short", "HEAD"])?;
        let temp = tempfile::tempdir()?;
        let (source, target) = if preview || app.dry {
            let url = git(repo, &["remote", "get-url", "origin"])?;
            git::clone(&url, temp.path(), true)?;
            (
                temp.path(),
                rev(temp.path(), &format!("refs/heads/{branch}"))?,
            )
        } else {
            git(repo, &["fetch", "--prune", "origin"])?;
            (
                repo.as_path(),
                rev(repo, &format!("refs/remotes/origin/{branch}"))?,
            )
        };
        if !preview && !state.commit.is_empty() {
            ensure!(!target.is_empty(), "remote branch missing")
        }
        let ahead = !preview && git::ahead(repo, source, &head, &target)?;

        // Most runs have a single commit for all three views. Share its file contents.
        let base = Rc::new(tree(app, repo, &state.commit)?);
        let committed = if head == state.commit {
            Rc::clone(&base)
        } else {
            Rc::new(tree(app, repo, &head)?)
        };
        let remote = if target == head {
            Rc::clone(&committed)
        } else if target == state.commit {
            Rc::clone(&base)
        } else {
            Rc::new(tree(app, source, &target)?)
        };
        for (old, expected) in &state.retired {
            let path = format!("profiles/{old}");
            safe(&repo.join(&path))?;
            ensure!(
                !repo.join(&path).try_exists()?,
                "profile {old} reappeared before removal"
            );
            let incoming = if target.is_empty() {
                String::new()
            } else {
                rev(source, &format!("{target}:{path}"))?
            };
            let current = rev(repo, &format!("HEAD:{path}"))?;
            ensure!(
                !expected.is_empty()
                    && (incoming.is_empty() || incoming == *expected)
                    && (current.is_empty() || current == *expected),
                "profile {old} changed since removal"
            );
        }
        let seed = if committed.is_empty() {
            initial_tree(app)?
        } else {
            Tree::new()
        };
        Ok(Self {
            state,
            head,
            branch,
            target,
            ahead,
            base,
            committed,
            remote,
            seed,
        })
    }

    pub fn baseline(&self) -> &Tree {
        if self.committed.is_empty() {
            &self.seed
        } else {
            &self.committed
        }
    }
    fn restore_from(&self) -> &Tree {
        if self.remote.is_empty() && self.committed.is_empty() {
            &self.seed
        } else {
            &self.remote
        }
    }
    pub fn advance(&self, app: &App) -> Result<()> {
        if !self.ahead && self.head != self.target && !self.target.is_empty() {
            git(&app.repo, &["merge", "--ff-only", &self.target])?;
        }
        Ok(())
    }

    pub fn report_pending(&self) {
        for name in self.state.retired.keys() {
            println!("Pending removal of profile {name}");
        }
        if !self.state.pending.is_empty() {
            println!("Interrupted pull of {}, retry pull", self.state.pending);
        }
    }
}

#[derive(Clone, Copy)]
pub enum Output {
    Summary,
    Patch,
}

pub fn preview(app: &App, output: Output) -> Result<()> {
    let history = History::load(app, true)?;
    let local = snapshot::capture(app, history.baseline())?;
    let incoming = changes(&history.base, &history.remote, "Incoming", output)?;
    let changed = changes(&history.committed, &local, "Local", output)?;
    history.report_pending();
    let todo = history.plan(app, &local, RestoreMode::Preview)?;
    if history.head != history.target && history.committed != history.base {
        changes(
            &history.base,
            &history.committed,
            "Committed locally",
            output,
        )?;
    }
    if history.state.pending.is_empty()
        && history.state.retired.is_empty()
        && changed.is_empty()
        && incoming.is_empty()
        && todo.is_empty()
        && history.head == history.target
    {
        println!("Up to date")
    }
    Ok(())
}

pub fn changes(old: &Tree, new: &Tree, label: &str, output: Output) -> Result<Vec<String>> {
    let mut changed = vec![];
    for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let a = old.get(key);
        let b = new.get(key);
        if a != b {
            let kind = if a.is_none() {
                "add"
            } else if b.is_none() {
                "remove"
            } else {
                "modify"
            };
            println!("{label} {kind} {key}");
            if matches!(output, Output::Patch) {
                ui::patch(key, a, b)?
            }
            changed.push(key.clone());
        }
    }
    Ok(changed)
}

pub enum RestoreMode {
    Preview,
    Ask,
    Overwrite,
}

pub struct Restore {
    pub path: PathBuf,
    pub old: Option<File>,
    pub new: File,
}
impl History {
    pub fn plan(&self, app: &App, local: &Tree, mode: RestoreMode) -> Result<Vec<Restore>> {
        let base = &self.base;
        let remote = self.restore_from();
        let mut todo = vec![];
        let mut blocked = false;
        let preview = matches!(mode, RestoreMode::Preview);
        let mut effective = Tree::new();
        if let Some(config) = remote.get("dotto.toml") {
            effective.insert("dotto.toml".into(), config.clone());
        }
        for key in META {
            if local.get(key) != base.get(key) && local.get(key) != remote.get(key) {
                if base.get(key) != remote.get(key) {
                    println!("Conflict in {key}: reconcile pending profile edits before pull");
                    blocked = true
                }
                if let Some(f) = local.get(key) {
                    effective.insert(key.into(), f.clone());
                }
            }
        }
        if remote.is_empty() {
            ensure!(preview || !blocked, "unresolved profile changes");
            return Ok(todo);
        }
        let rules = rules(app, &effective)?;
        for (key, new) in remote {
            let Some(s) = key.strip_prefix("home/") else {
                continue;
            };
            ensure!(
                rules.tracks(s) || local.get("dotto.toml") != remote.get("dotto.toml"),
                "untracked repository path {s}"
            );
            if !rules.tracks(s) {
                continue;
            }
            let path = app.home.join(s);
            safe(&path)?;
            let old = if path.try_exists()? {
                Some(File::read(&path)?)
            } else {
                None
            };
            if let Some(f) = &old {
                if f == new || (!self.state.switched && base.get(key) == Some(new)) {
                    continue;
                }
                if self.state.switched || base.get(key) != Some(f) {
                    if matches!(mode, RestoreMode::Overwrite) {
                        println!("Conflict in {s}, backing up local file");
                    } else {
                        if preview || app.dry || !ui::interactive() {
                            println!("Conflict in {s}");
                            blocked = true;
                            continue;
                        }
                        if !ui::use_remote(s, f, new)? {
                            continue;
                        }
                    }
                }
            }
            println!("Restore {s}");
            todo.push(Restore {
                path,
                old,
                new: new.clone(),
            });
        }
        ensure!(
            preview || !blocked,
            "unresolved conflicts, no files restored"
        );
        Ok(todo)
    }
}

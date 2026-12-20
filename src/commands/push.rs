use crate::{
    config::{App, safe},
    files::{File, Tree},
    git::{bytes, git, rev},
    snapshot,
    sync::{self, History, Output},
};
use anyhow::{Context, Result, ensure};
use std::fs;

pub fn run(app: &App) -> Result<()> {
    let history = History::load(app, false)?;
    let repo = &app.repo;
    let baseline = history.baseline();
    let local = snapshot::capture(app, baseline)?;
    let incoming = sync::changes(&history.base, &history.remote, "Incoming", Output::Summary)?;
    let changed = sync::changes(&history.committed, &local, "Local", Output::Summary)?;
    history.report_pending();
    ensure!(
        history.state.pending.is_empty(),
        "finish interrupted pull first"
    );
    ensure!(incoming.is_empty(), "incoming profile changes, pull first");
    // Protect edits in the managed checkout, including work left by a failed commit.
    for key in &changed {
        let path = app.profile().join(key);
        safe(&path)?;
        if key.starts_with("home/") && path.try_exists()? {
            let existing = File::read(&path)?;
            ensure!(
                baseline.get(key) == Some(&existing) || local.get(key) == Some(&existing),
                "pending edit in checkout: {key}"
            );
        }
    }
    // Refuse to replace a different staged version of a managed file.
    let staged = bytes(
        repo,
        &["diff", "--cached", "--name-only", "-z", "--", &app.prefix()],
    )?;
    for path in std::str::from_utf8(&staged)?.split_terminator('\0') {
        let key = path
            .strip_prefix(&format!("{}/", app.prefix()))
            .context("invalid staged path")?;
        if changed.iter().any(|s| s == key) {
            ensure!(
                git(repo, &["diff", "--name-only", "--", path])?.is_empty(),
                "conflicting staged change: {path}"
            );
        }
    }
    if app.dry {
        return Ok(());
    }
    history.advance(app)?;
    publish(app, &local, &changed, &history.branch)
}

fn publish(app: &App, local: &Tree, changed: &[String], branch: &str) -> Result<()> {
    let repo = &app.repo;
    if !changed.is_empty() {
        let mut paths = vec![];
        for key in changed {
            let path = app.profile().join(key);
            safe(&path)?;
            if key.starts_with("home/") {
                if let Some(file) = local.get(key) {
                    file.save(&path)?
                } else if path.try_exists()? {
                    fs::remove_file(&path)?
                }
            }
            paths.push(format!("{}/{key}", app.prefix()));
        }
        let mut args = vec!["add", "--force", "--all", "--"];
        args.extend(paths.iter().map(String::as_str));
        git(repo, &args)?;
        let msg = format!("Sync {} profile", app.name);
        let mut args = vec!["commit", "--only", "-m", &msg, "--"];
        args.extend(paths.iter().map(String::as_str));
        git(repo, &args)?;
    }
    let id = rev(repo, "HEAD")?;
    ensure!(!id.is_empty(), "nothing to publish");
    git(
        repo,
        &["push", "-u", "origin", &format!("HEAD:refs/heads/{branch}")],
    )?;
    app.save(&id, "")?;
    println!("Published {}", app.name);
    Ok(())
}

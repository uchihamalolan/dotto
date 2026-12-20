use crate::{
    config::{App, safe},
    files::File,
    git::git,
    snapshot::{self, META},
    sync::{self, History, Output, Restore, RestoreMode},
};
use anyhow::{Result, ensure};
use std::{fs, io};

pub fn run(app: &App, overwrite: bool) -> Result<()> {
    let history = History::load(app, false)?;
    let repo = &app.repo;
    let local = snapshot::metadata(app)?;
    sync::changes(&history.base, &history.remote, "Incoming", Output::Summary)?;
    history.report_pending();
    ensure!(!history.ahead, "unpublished commit, retry push first");
    let mode = if overwrite {
        RestoreMode::Overwrite
    } else {
        RestoreMode::Ask
    };
    let todo = history.plan(app, &local, mode)?;
    if app.dry {
        return Ok(());
    }
    app.save(&history.state.commit, &history.target, false)?;
    // Git's fast-forward can retain a staged version identical to the target.
    for name in META {
        if local.get(name) == history.remote.get(name)
            && history.committed.get(name) != history.remote.get(name)
        {
            let path = format!("{}/{name}", app.prefix());
            ensure!(
                git(repo, &["diff", "--cached", "--name-only", "--", &path])?.is_empty()
                    || git(
                        repo,
                        &[
                            "diff",
                            "--cached",
                            "--name-only",
                            &history.target,
                            "--",
                            &path
                        ]
                    )?
                    .is_empty(),
                "conflicting staged change: {path}"
            );
            git(repo, &["add", "--force", "--all", "--", &path])?;
        }
    }
    history.advance(app)?;
    restore(todo)?;
    app.save(&history.target, "", false)?;
    println!("Pulled {}", app.name);
    Ok(())
}

fn restore(todo: Vec<Restore>) -> Result<()> {
    for Restore { path, old, new } in todo {
        safe(&path)?;
        if let Some(f) = old {
            ensure!(
                File::read(&path)? == f,
                "changed during pull: {}",
                path.display()
            );
            for i in 0u64.. {
                let mut backup = path.as_os_str().to_owned();
                backup.push(if i == 0 {
                    ".bak".to_owned()
                } else {
                    format!(".bak.{i}")
                });
                match fs::hard_link(&path, &backup) {
                    Ok(()) => break,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                }
            }
        } else {
            ensure!(!path.try_exists()?, "file appeared during pull")
        }
        new.save(&path)?;
    }
    Ok(())
}

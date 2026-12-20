use super::*;
use config::safe;
use files::{File, Rules, Tree, validate};
use git::{bytes, git, rev};
use std::process::Stdio;
const META: [&str; 2] = ["dotto.toml", "Brewfile"];

fn tree(app: &App, repo: &Path, commit: &str) -> Result<Tree> {
    let mut map = Tree::new();
    if commit.is_empty() {
        return Ok(map);
    }
    let prefix = format!("{}/", app.prefix());
    let listing = bytes(repo, &["ls-tree", "-rz", commit, "--", &prefix])?;
    for row in std::str::from_utf8(&listing)?.split_terminator('\0') {
        let (info, path) = row.split_once('\t').context("invalid git tree")?;
        let name = path.strip_prefix(&prefix).context("invalid profile")?;
        ensure!(name != "home", "profile home must be a directory");
        if let Some(s) = name.strip_prefix("home/") {
            validate(app, s)?
        } else if !META.contains(&name) {
            continue;
        }
        let mode = info.split_whitespace().next().unwrap_or("");
        ensure!(matches!(mode, "100644" | "100755"), "unsafe entry {name}");
        let data = bytes(
            repo,
            &[
                "cat-file",
                "blob",
                info.split_whitespace().last().context("invalid object")?,
            ],
        )?;
        map.insert(
            name.into(),
            File {
                data,
                exec: mode == "100755",
            },
        );
    }
    Ok(map)
}
fn metadata(app: &App) -> Result<Tree> {
    let mut m = Tree::new();
    for name in META {
        let p = app.profile().join(name);
        safe(&p)?;
        if p.try_exists()? {
            m.insert(name.into(), File::read(&p)?);
        }
    }
    Ok(m)
}
fn rules(app: &App, map: &Tree) -> Result<Rules> {
    Rules::parse(
        app,
        &map.get("dotto.toml")
            .context("missing profile config")?
            .data,
    )
}
// A profile copied during init has a worktree but no Git tree until its first push.
fn initial_tree(app: &App) -> Result<Tree> {
    let mut seed = metadata(app)?;
    let home = app.profile().join("home");
    safe(&home)?;
    if home.try_exists()? {
        for entry in walkdir::WalkDir::new(&home) {
            let e = entry?;
            if e.file_type().is_dir() {
                continue;
            }
            let rel = e
                .path()
                .strip_prefix(&home)?
                .to_str()
                .context("invalid copied path")?;
            validate(app, rel)?;
            seed.insert(format!("home/{rel}"), File::read(e.path())?);
        }
    }
    Ok(seed)
}
fn capture(app: &App, head: &Tree) -> Result<Tree> {
    let mut m = metadata(app)?;
    let rules = rules(app, &m)?;
    m.extend(rules.scan(app)?);
    for (name, file) in head {
        if let Some(s) = name.strip_prefix("home/")
            && rules.tracks(s)
            && !m.contains_key(name)
        {
            println!("Missing {s} (restore with pull)");
            m.insert(name.clone(), file.clone());
        }
    }
    Ok(m)
}
fn patch(name: &str, a: Option<&File>, b: Option<&File>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut paths = ["/dev/null", "/dev/null"];
    for (i, f) in [a, b].into_iter().enumerate() {
        if let Some(f) = f {
            paths[i] = ["before", "after"][i];
            f.save(&dir.path().join(paths[i]))?
        }
    }
    let out = git::command(dir.path())
        .args(["diff", "--no-index", "--no-ext-diff", "--no-textconv", "--"])
        .args(paths)
        .output()?;
    ensure!(matches!(out.status.code(), Some(0 | 1)), "git diff failed");
    println!("Diff {name}");
    if io::stdout().is_terminal()
        && let Ok(mut delta) = Command::new("delta").stdin(Stdio::piped()).spawn()
    {
        delta.stdin.take().unwrap().write_all(&out.stdout)?;
        if delta.wait()?.success() {
            return Ok(());
        }
    }
    io::stdout().write_all(&out.stdout)?;
    Ok(())
}
fn changes(old: &Tree, new: &Tree, label: &str, diff: bool) -> Result<Vec<String>> {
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
            if diff {
                patch(key, a, b)?
            }
            changed.push(key.clone());
        }
    }
    Ok(changed)
}
fn choose(name: &str, local: &File, remote: &File) -> Result<bool> {
    loop {
        match dialoguer::Select::new()
            .with_prompt(format!("Conflict in {name}"))
            .items([
                "Show diff",
                "Keep local",
                "Use remote (backup local)",
                "Abort",
            ])
            .default(0)
            .interact()?
        {
            0 => patch(name, Some(local), Some(remote))?,
            1 => return Ok(false),
            2 => return Ok(true),
            _ => bail!("aborted"),
        }
    }
}
struct Restore {
    path: PathBuf,
    old: Option<File>,
    new: File,
}
fn plan(
    app: &App,
    base: &Tree,
    remote: &Tree,
    local: &Tree,
    action: &Action,
) -> Result<Vec<Restore>> {
    let mut todo = vec![];
    let mut blocked = false;
    let preview = matches!(action, Action::Status | Action::Diff);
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
            if f == new || base.get(key) == Some(new) {
                continue;
            }
            if base.get(key) != Some(f) {
                println!("Conflict in {s}");
                if !matches!(action, Action::Pull { overwrite: true }) {
                    if preview || app.dry || !interactive() {
                        blocked = true;
                        continue;
                    }
                    if !choose(s, f, new)? {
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
fn advance(app: &App, head: &str, target: &str) -> Result<()> {
    if head != target && !target.is_empty() {
        git(&app.repo, &["merge", "--ff-only", target])?;
    }
    Ok(())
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
pub fn run(app: &App, action: Action) -> Result<()> {
    let repo = &app.repo;
    let state = if app.dry && !app.state.try_exists()? {
        config::State::default()
    } else {
        app.baseline()?
    };
    let head = rev(repo, "HEAD")?;
    let branch = git(repo, &["symbolic-ref", "--short", "HEAD"])?;
    let preview = matches!(action, Action::Status | Action::Diff);
    let diff = matches!(action, Action::Diff);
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
    let base = tree(app, repo, &state.commit)?;
    let head_tree;
    let h = if head == state.commit {
        &base
    } else {
        head_tree = tree(app, repo, &head)?;
        &head_tree
    };
    let remote_tree;
    let remote = if target == head {
        h
    } else if target == state.commit {
        &base
    } else {
        remote_tree = tree(app, source, &target)?;
        &remote_tree
    };
    let seed = if h.is_empty() {
        initial_tree(app)?
    } else {
        Tree::new()
    };
    let baseline = if h.is_empty() { &seed } else { h };
    let restore_from = if remote.is_empty() && h.is_empty() {
        &seed
    } else {
        remote
    };
    let local = if matches!(action, Action::Pull { .. }) {
        metadata(app)?
    } else {
        capture(app, baseline)?
    };
    let incoming = changes(&base, remote, "Incoming", diff)?;
    let changed = if matches!(action, Action::Pull { .. }) {
        vec![]
    } else {
        changes(h, &local, "Local", diff)?
    };
    if !state.pending.is_empty() {
        println!("Interrupted pull of {}, retry pull", state.pending);
    }
    if preview {
        let todo = plan(app, &base, restore_from, &local, &action)?;
        if head != target && h != &base {
            changes(&base, h, "Committed locally", diff)?;
        }
        if state.pending.is_empty()
            && changed.is_empty()
            && incoming.is_empty()
            && todo.is_empty()
            && head == target
        {
            println!("Up to date")
        }
        return Ok(());
    }
    if !state.commit.is_empty() {
        ensure!(!target.is_empty(), "remote branch missing")
    }
    let ahead = if head.is_empty() || head == target {
        false
    } else if target.is_empty() {
        true
    } else {
        let graph = if app.dry && !rev(repo, &format!("{target}^{{commit}}"))?.is_empty() {
            repo
        } else {
            source
        };
        let common = git(graph, &["merge-base", &head, &target])
            .context("cannot fast-forward repository")?;
        ensure!(
            common == head || common == target,
            "diverged Git history, reconcile repository before syncing"
        );
        common == target
    };
    if matches!(action, Action::Push) {
        ensure!(state.pending.is_empty(), "finish interrupted pull first");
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
        if !ahead {
            advance(app, &head, &target)?
        }
        publish(app, &local, &changed, &branch)
    } else {
        ensure!(!ahead, "unpublished commit, retry push first");
        let todo = plan(app, &base, restore_from, &local, &action)?;
        if app.dry {
            return Ok(());
        }
        app.save(&state.commit, &target)?;
        // Git's fast-forward can retain a staged version identical to the target.
        for name in META {
            if local.get(name) == remote.get(name) && h.get(name) != remote.get(name) {
                let path = format!("{}/{name}", app.prefix());
                ensure!(
                    git(repo, &["diff", "--cached", "--name-only", "--", &path])?.is_empty()
                        || git(
                            repo,
                            &["diff", "--cached", "--name-only", &target, "--", &path]
                        )?
                        .is_empty(),
                    "conflicting staged change: {path}"
                );
                git(repo, &["add", "--force", "--all", "--", &path])?;
            }
        }
        advance(app, &head, &target)?;
        restore(todo)?;
        app.save(&target, "")?;
        println!("Pulled {}", app.name);
        Ok(())
    }
}

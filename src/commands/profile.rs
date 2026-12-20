use crate::{
    cli::Profile,
    config::{App, Checkpoints, safe, valid, write},
    git::{git, rev},
    ui,
};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};

pub(super) fn names(app: &App) -> Result<Vec<String>> {
    let root = app.repo.join("profiles");
    safe(&root)?;
    let mut names = vec![];
    if root.try_exists()? {
        for e in fs::read_dir(root)? {
            let e = e?;
            if e.file_type()?.is_dir() {
                let n = e
                    .file_name()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("invalid profile"))?;
                valid(&n)?;
                names.push(n)
            }
        }
    }
    names.sort();
    Ok(names)
}

const DEFAULT: &[u8] =
    b"[files]\ninclude = []\nexclude = [\"**/*.log\", \"**/.env\", \"**/cache/**\"]\n";
pub(super) fn create(app: &App, p: &Path, copy: Option<String>) -> Result<()> {
    if let Some(name) = copy {
        valid(&name)?;
        let from = app.repo.join("profiles").join(name);
        safe(&from.join("dotto.toml"))?;
        ensure!(from.join("dotto.toml").is_file(), "unknown source profile");
        for item in walkdir::WalkDir::new(&from) {
            let e = item?;
            ensure!(
                e.file_type().is_dir() || e.file_type().is_file(),
                "unsafe profile entry"
            );
            let rel = e.path().strip_prefix(&from)?;
            if let Ok(home) = rel.strip_prefix("home")
                && e.file_type().is_file()
            {
                crate::files::validate(app, home.to_str().context("invalid path")?)?;
            }
            if e.file_type().is_file()
                && (rel.starts_with("home")
                    || rel == Path::new("Brewfile")
                    || rel == Path::new("dotto.toml"))
            {
                let dest = p.join(rel);
                fs::create_dir_all(dest.parent().unwrap())?;
                fs::copy(e.path(), dest)?;
            }
        }
    } else {
        write(&p.join("dotto.toml"), DEFAULT, 0o600)?;
        write(&p.join("Brewfile"), b"", 0o600)?;
    }
    fs::create_dir_all(p.join("home"))?;
    Ok(())
}
pub fn run(app: &App, action: Option<Profile>) -> Result<()> {
    if matches!(action, Some(Profile::Current)) {
        println!("{}", app.name);
        return Ok(());
    }
    let mut names = names(app)?;
    if action.is_none() {
        // Pressing Enter without navigating should keep the current selection.
        names.sort_by_key(|name| name != &app.name);
    }
    let labels = || {
        names
            .iter()
            .map(|n| {
                if n == &app.name {
                    format!("* {n}")
                } else {
                    format!("  {n}")
                }
            })
            .collect::<Vec<_>>()
    };
    let action = match action {
        Some(Profile::List) => {
            for label in labels() {
                println!("{label}");
            }
            return Ok(());
        }
        Some(action) => action,
        None => {
            ensure!(
                ui::interactive(),
                "use dotto profile list or dotto profile switch NAME"
            );
            ensure!(!names.is_empty(), "no profiles");
            let index = ui::pick("Switch profile", &labels())?;
            Profile::Switch {
                name: names[index].clone(),
            }
        }
    };
    let mut states = app.checkpoints()?;
    ensure!(
        states.profiles.values().all(|s| s.pending.is_empty()),
        "finish interrupted pull first"
    );
    let root = app.repo.join("profiles");
    let existing = |name: &String| -> Result<()> {
        valid(name)?;
        ensure!(names.contains(name), "unknown profile {name}");
        let cfg = root.join(name).join("dotto.toml");
        safe(&cfg)?;
        ensure!(cfg.is_file(), "missing profile configuration");
        Ok(())
    };
    let available = |name: &str| -> Result<()> {
        valid(name)?;
        let dest = root.join(name);
        ensure!(
            !names.iter().any(|n| n.eq_ignore_ascii_case(name)),
            "profile already exists: {name}"
        );
        safe(&dest)?;
        ensure!(!dest.try_exists()?, "profile already exists: {name}");
        ensure!(
            !states
                .profiles
                .values()
                .any(|s| s.retired.keys().any(|old| old.eq_ignore_ascii_case(name))),
            "push pending removal first"
        );
        ensure!(
            git(&app.repo, &["ls-files", "--", &format!("profiles/{name}")])?.is_empty(),
            "profile already tracked"
        );
        Ok(())
    };
    match action {
        Profile::Switch { name } => {
            existing(&name)?;
            if name != app.name {
                states.profiles.entry(name.clone()).or_default().switched = true;
                if !app.dry {
                    app.save_checkpoints(&states)?;
                    select(app, &name)?;
                }
            }
            println!("Profile {name}");
        }
        Profile::Create { ref name } | Profile::Copy { ref name, .. } => {
            available(name)?;
            let source = match action {
                Profile::Copy { source, .. } => {
                    existing(&source)?;
                    Some(source)
                }
                _ => None,
            };
            let tmp = if app.dry {
                tempfile::tempdir()?
            } else {
                tempfile::tempdir_in(&app.repo)?
            };
            create(app, tmp.path(), source)?;
            if !app.dry {
                fs::create_dir_all(&root)?;
                fs::rename(tmp.path(), root.join(name))?;
            }
            println!("Create profile {name}. Select it with dotto profile switch {name}");
        }
        Profile::Rename { old, new } => {
            existing(&old)?;
            available(&new)?;
            retire(app, &mut states, &old, &new)?;
            if !app.dry {
                move_profile(app, &states, &old, &root.join(&new), Some(&new))?;
            }
            println!("Rename {old} to {new}. Push from {new} to publish");
        }
        Profile::Delete { name, yes } => {
            existing(&name)?;
            ensure!(
                name != app.name,
                "switch away from the active profile before deleting it"
            );
            retire(app, &mut states, &name, &app.name)?;
            if !app.dry {
                ensure!(
                    yes || ui::confirm(&format!("Delete profile {name}?"))?,
                    "cancelled"
                );
                let backup = tempfile::Builder::new()
                    .prefix("deleted-")
                    .tempdir_in(app.repo.parent().unwrap())?;
                let dest = backup.keep().join(&name);
                move_profile(app, &states, &name, &dest, None)?;
                println!("Backup {}", dest.display());
            }
            println!("Delete profile {name}");
        }
        Profile::Current | Profile::List => unreachable!(),
    }
    Ok(())
}

fn select(app: &App, name: &str) -> Result<()> {
    let mut config = fs::read_to_string(&app.cfg)?.parse::<toml_edit::DocumentMut>()?;
    config["profile"] = toml_edit::value(name);
    write(&app.cfg, config.to_string().as_bytes(), 0o600)
}

fn retire(app: &App, states: &mut Checkpoints, old: &str, owner: &str) -> Result<()> {
    let path = format!("profiles/{old}");
    ensure!(
        git(&app.repo, &["diff", "--cached", "--name-only", "--", &path])?.is_empty(),
        "staged changes in {old}"
    );
    let mut removed = states.profiles.remove(old).unwrap_or_default().retired;
    let id = rev(&app.repo, &format!("HEAD:{path}"))?;
    if !id.is_empty() {
        removed.insert(old.into(), id);
    }
    states
        .profiles
        .entry(owner.into())
        .or_default()
        .retired
        .extend(removed);
    Ok(())
}

fn move_profile(
    app: &App,
    states: &Checkpoints,
    old: &str,
    dest: &Path,
    new: Option<&str>,
) -> Result<()> {
    let from = app.repo.join("profiles").join(old);
    let original = fs::read(&app.state)?;
    fs::rename(&from, dest)?;
    let result = app.save_checkpoints(states).and_then(|()| {
        if old == app.name {
            select(app, new.context("missing new name")?)
        } else {
            Ok(())
        }
    });
    if result.is_err() {
        fs::rename(dest, from)?;
        write(&app.state, &original, 0o600)?;
    }
    result
}

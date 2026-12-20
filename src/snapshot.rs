//! Read the files in a Git commit, a copied profile, or the current home.
use crate::{
    config::{self, App},
    files, git,
};
use anyhow::{Context, Result, ensure};
use config::safe;
use files::{File, Rules, Tree, validate};
use git::bytes;
use std::path::Path;

pub const META: [&str; 2] = ["dotto.toml", "Brewfile"];

pub fn tree(app: &App, repo: &Path, commit: &str) -> Result<Tree> {
    let mut map = Tree::new();
    if commit.is_empty() {
        return Ok(map);
    }
    let prefix = format!("{}/", app.prefix());
    let listing = bytes(repo, &["ls-tree", "-rz", commit, "--", &prefix])?;
    let mut entries = Vec::new();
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
        let id = info.split_whitespace().last().context("invalid object")?;
        entries.push((name, mode, id));
    }
    let blobs = git::blobs(repo, entries.iter().map(|entry| entry.2))?;
    for ((name, mode, _), data) in entries.into_iter().zip(blobs) {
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
pub fn metadata(app: &App) -> Result<Tree> {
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
pub fn rules(app: &App, map: &Tree) -> Result<Rules> {
    Rules::parse(
        app,
        &map.get("dotto.toml")
            .context("missing profile config")?
            .data,
    )
}
// A profile copied during init has a worktree but no Git tree until its first push.
pub fn initial_tree(app: &App) -> Result<Tree> {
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
pub fn capture(app: &App, head: &Tree) -> Result<Tree> {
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

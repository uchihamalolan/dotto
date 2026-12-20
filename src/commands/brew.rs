use crate::{
    cli::Packages,
    config::{App, safe, write},
    ui,
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    process::Command,
};

// Recognize literal declarations only. All other lines remain opaque.
fn declaration(line: &str) -> Option<String> {
    let (kind, rest) = line.trim_start().split_once(char::is_whitespace)?;
    if !matches!(kind, "brew" | "cask" | "tap") {
        return None;
    }
    let rest = rest.trim_start();
    let quote = rest.chars().next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    let (name, tail) = rest[1..].split_once(quote)?;
    let tail = tail.trim_start();
    if name.is_empty()
        || name.contains(['#', '\\'])
        || !(tail.is_empty() || tail.starts_with([',', '#']))
    {
        return None;
    }
    Some(format!("{kind}:{name}"))
}
fn inventory() -> Result<BTreeMap<String, String>> {
    let dir = tempfile::tempdir()?;
    let out = Command::new("brew")
        .current_dir(dir.path())
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .args(["bundle", "dump", "--file=-", "--no-vscode", "--no-mas"])
        .output()
        .context("cannot run Homebrew")?;
    ensure!(
        out.status.success(),
        "brew bundle dump: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?
        .lines()
        .filter_map(|line| Some((declaration(line)?, line.into())))
        .collect())
}
fn matches_name(key: &str, s: &str) -> bool {
    key == s || key.split_once(':').is_some_and(|(_, name)| name == s)
}
pub fn run(app: &App, action: Option<Packages>) -> Result<()> {
    let p = app.profile().join("Brewfile");
    safe(&p)?;
    let mut text = if p.try_exists()? {
        fs::read_to_string(&p)?
    } else {
        String::new()
    };
    let tracked: BTreeSet<_> = text.lines().filter_map(declaration).collect();
    let before = text.clone();
    match action {
        None => {
            let installed: BTreeSet<_> = inventory()?.into_keys().collect();
            for (label, list) in [
                (
                    "Tracked",
                    tracked.intersection(&installed).collect::<Vec<_>>(),
                ),
                ("Untracked", installed.difference(&tracked).collect()),
                ("Missing", tracked.difference(&installed).collect()),
            ] {
                println!("{label}");
                for k in list {
                    println!("  {k}")
                }
            }
            return Ok(());
        }
        Some(Packages::Add { all, mut packages }) => {
            let installed = inventory()?;
            if !all && packages.is_empty() {
                packages = ui::select(
                    "Packages to track",
                    &installed
                        .keys()
                        .filter(|k| !tracked.contains(*k))
                        .cloned()
                        .collect::<Vec<_>>(),
                )?
            }
            for s in &packages {
                ensure!(
                    installed.keys().chain(&tracked).any(|k| matches_name(k, s)),
                    "package is not installed: {s}"
                )
            }
            for (k, line) in installed {
                if !tracked.contains(&k) && (all || packages.iter().any(|s| matches_name(&k, s))) {
                    println!("Track {k}");
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n')
                    }
                    text.push_str(&line);
                    text.push('\n');
                }
            }
        }
        Some(Packages::Remove { all: true, .. }) => {
            println!("Clear {}", p.display());
            if app.dry || text.is_empty() {
                return Ok(());
            }
            if ui::confirm("Clear the entire Brewfile?")? {
                text.clear()
            }
        }
        Some(Packages::Remove { mut packages, .. }) => {
            if packages.is_empty() {
                packages = ui::select(
                    "Packages to untrack",
                    &tracked.into_iter().collect::<Vec<_>>(),
                )?
            }
            text = text
                .split_inclusive('\n')
                .filter(|line| {
                    if let Some(k) = declaration(line)
                        && packages.iter().any(|s| matches_name(&k, s))
                    {
                        println!("Untrack {k}");
                        return false;
                    }
                    true
                })
                .collect()
        }
    }
    if !app.dry && text != before {
        write(&p, text.as_bytes(), 0o600)?
    }
    Ok(())
}

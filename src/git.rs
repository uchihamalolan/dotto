use anyhow::{Context, Result, bail, ensure};
use std::{env, path::Path, process::Command};

pub fn command(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root)
        .args(["--literal-pathspecs", "-c", "core.autocrlf=false"])
        .env("GIT_OPTIONAL_LOCKS", "0");
    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
    ] {
        c.env_remove(k);
    }
    c
}
pub fn bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = command(root).args(args).output()?;
    ensure!(
        out.status.success(),
        "git {}: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(out.stdout)
}
pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(bytes(root, args)?)?.trim_end().into())
}
pub fn rev(root: &Path, r: &str) -> Result<String> {
    let out = command(root)
        .args(["rev-parse", "--verify", "--quiet", r])
        .output()?;
    match out.status.code() {
        Some(1) => Ok(String::new()),
        Some(0) => Ok(String::from_utf8(out.stdout)?.trim().into()),
        _ => bail!("cannot resolve {r}"),
    }
}
pub fn clone(url: &str, path: &Path, bare: bool) -> Result<()> {
    let mut c = command(&env::current_dir()?);
    if bare {
        c.args(["clone", "--bare"]);
    } else {
        c.arg("clone");
    }
    let o = c.arg("--").arg(url).arg(path).output()?;
    ensure!(
        o.status.success(),
        "clone failed: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(())
}

/// Check that one branch can fast-forward to the other, including unborn branches.
pub fn ahead(repo: &Path, source: &Path, head: &str, target: &str) -> Result<bool> {
    if head.is_empty() || head == target {
        return Ok(false);
    }
    if target.is_empty() {
        return Ok(true);
    }
    // A dry run fetches into a temporary clone. Only the local repo has unpublished commits.
    let graph = if source != repo && !rev(repo, &format!("{target}^{{commit}}"))?.is_empty() {
        repo
    } else {
        source
    };
    let common =
        git(graph, &["merge-base", head, target]).context("cannot fast-forward repository")?;
    ensure!(
        common == head || common == target,
        "diverged Git history, reconcile repository before syncing"
    );
    Ok(common == target)
}

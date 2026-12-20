//! Terminal prompts and patch display.
use crate::{files, git};
use anyhow::{Result, bail, ensure};
use files::File;
use std::process::Stdio;
use std::{
    io::{self, IsTerminal, Write},
    process::Command,
};

pub fn interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

pub fn confirm(prompt: &str) -> Result<bool> {
    ensure!(interactive(), "confirmation requires a terminal");
    Ok(cliclack::confirm(prompt).initial_value(false).interact()?)
}

pub fn profile_name() -> Result<String> {
    Ok(cliclack::input("New profile").interact()?)
}

pub fn pick(prompt: &str, items: &[String]) -> Result<usize> {
    let mut menu = cliclack::select(prompt);
    for (index, label) in items.iter().enumerate() {
        menu = menu.item(index, label, "");
    }
    Ok(menu.interact()?)
}

pub fn select(prompt: &str, items: &[String]) -> Result<Vec<String>> {
    if items.is_empty() {
        return Ok(vec![]);
    }
    ensure!(interactive(), "specify entries in non-interactive mode");
    let mut menu = cliclack::multiselect(prompt).required(false);
    for label in items {
        menu = menu.item(label.clone(), label, "");
    }
    Ok(menu.interact()?)
}

pub fn use_remote(name: &str, local: &File, remote: &File) -> Result<bool> {
    #[derive(Clone, PartialEq, Eq)]
    enum Choice {
        Diff,
        Local,
        Remote,
        Abort,
    }
    loop {
        match cliclack::select(format!("Conflict in {name}"))
            .item(Choice::Diff, "Show diff", "")
            .item(Choice::Local, "Keep local", "")
            .item(Choice::Remote, "Use remote", "back up local file")
            .item(Choice::Abort, "Abort", "")
            .interact()?
        {
            Choice::Diff => patch(name, Some(local), Some(remote))?,
            Choice::Local => return Ok(false),
            Choice::Remote => return Ok(true),
            Choice::Abort => bail!("aborted"),
        }
    }
}

pub fn patch(name: &str, a: Option<&File>, b: Option<&File>) -> Result<()> {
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

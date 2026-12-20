//! Terminal prompts and patch display.
use crate::{files, git};
use anyhow::{Result, bail, ensure};
use files::File;
use inquire::ui::{Attributes, Color, RenderConfig, StyleSheet, Styled};
use inquire::{Confirm, MultiSelect, Select, Text};
use std::process::Stdio;
use std::{
    io::{self, IsTerminal, Write},
    process::Command,
};

fn theme() -> RenderConfig<'static> {
    if std::env::var_os("NO_COLOR").is_some() {
        return RenderConfig::empty();
    }
    let accent = StyleSheet::new().with_fg(Color::LightCyan);
    let success = StyleSheet::new().with_fg(Color::LightGreen);
    RenderConfig {
        prompt_prefix: Styled::new("◆").with_style_sheet(accent),
        prompt: StyleSheet::new().with_attr(Attributes::BOLD),
        highlighted_option_prefix: Styled::new("❯").with_style_sheet(accent),
        selected_option: Some(accent.with_attr(Attributes::BOLD)),
        selected_checkbox: Styled::new("●").with_style_sheet(success),
        unselected_checkbox: Styled::new("○").with_fg(Color::DarkGrey),
        scroll_up_prefix: Styled::new("↑"),
        scroll_down_prefix: Styled::new("↓"),
        answered_prompt_prefix: Styled::new("✓").with_style_sheet(success),
        answer: success,
        help_message: StyleSheet::new().with_fg(Color::DarkGrey),
        ..RenderConfig::default_colored()
    }
}

pub fn interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

pub fn confirm(prompt: &str) -> Result<bool> {
    ensure!(interactive(), "confirmation requires a terminal");
    Ok(Confirm::new(prompt)
        .with_render_config(theme())
        .with_default(false)
        .prompt()?)
}

pub fn profile_name() -> Result<String> {
    Ok(Text::new("New profile")
        .with_render_config(theme())
        .with_placeholder("e.g. macos")
        .prompt()?)
}

pub fn pick(prompt: &str, items: &[String]) -> Result<usize> {
    Ok(Select::new(prompt, items.to_vec())
        .with_render_config(theme())
        .with_help_message("↑↓ Move · Type to filter · Enter Select · Esc Cancel")
        .with_page_size(10)
        .raw_prompt()?
        .index)
}

pub fn select(prompt: &str, items: &[String]) -> Result<Vec<String>> {
    if items.is_empty() {
        return Ok(vec![]);
    }
    ensure!(interactive(), "specify entries in non-interactive mode");
    Ok(MultiSelect::new(prompt, items.to_vec())
        .with_render_config(theme())
        .with_formatter(&|items| format!("{} selected", items.len()))
        .with_page_size(10)
        .with_help_message(
            "↑↓ Move · Space Toggle · → All · ← Clear · Type to filter · Enter OK · Esc Quit",
        )
        .prompt()?)
}

pub fn use_remote(name: &str, local: &File, remote: &File) -> Result<bool> {
    let items = [
        "Show diff",
        "Keep local",
        "Use remote (back up local file)",
        "Abort",
    ]
    .map(String::from);
    loop {
        match pick(&format!("Conflict in {name}"), &items)? {
            0 => patch(name, Some(local), Some(remote))?,
            1 => return Ok(false),
            2 => return Ok(true),
            _ => bail!("aborted"),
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

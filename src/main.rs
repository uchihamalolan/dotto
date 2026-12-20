#![forbid(unsafe_code)]
mod brew;
mod config;
mod files;
mod git;
mod sync;
use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use config::App;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Parser)]
#[command(version, about = "Dotto (ドット) · Git-backed dotfiles")]
struct Cli {
    /// Preview without changing managed data
    #[arg(long, global = true)]
    dry_run: bool,
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Clone a repository and select or create a profile
    Init {
        repository: String,
        #[arg(long)]
        profile: Option<String>,
        #[arg(long)]
        pull: bool,
        #[arg(long, requires = "profile")]
        copy_from: Option<String>,
    },
    /// Track home paths or quoted globs
    Add {
        #[arg(required = true)]
        paths: Vec<String>,
    },
    /// Stop tracking entries without deleting originals
    Remove { paths: Vec<String> },
    /// Inspect or edit the package inventory
    Brew {
        #[command(subcommand)]
        action: Option<Packages>,
    },
    /// Summarize local and incoming changes
    Status,
    /// Show patches
    Diff,
    /// Capture, commit and publish
    Push,
    /// Restore files with backups
    Pull {
        #[arg(long)]
        overwrite: bool,
    },
}
#[derive(Subcommand)]
enum Packages {
    Add {
        #[arg(long, conflicts_with = "packages")]
        all: bool,
        packages: Vec<String>,
    },
    Remove {
        #[arg(long, conflicts_with = "packages")]
        all: bool,
        packages: Vec<String>,
    },
}
fn interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}
fn select(items: &[String]) -> Result<Vec<String>> {
    if items.is_empty() {
        return Ok(vec![]);
    }
    ensure!(interactive(), "specify entries in non-interactive mode");
    Ok(dialoguer::MultiSelect::new()
        .with_prompt("Choose entries")
        .items(items)
        .interact()?
        .into_iter()
        .map(|i| items[i].clone())
        .collect())
}
fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut app = App::new(cli.dry_run)?;
    if app.dry {
        println!("Dry run")
    }
    if let Action::Init {
        repository,
        profile,
        pull,
        copy_from,
    } = cli.action
    {
        return git::init(&mut app, repository, profile, pull, copy_from);
    }
    app.load()?;
    match cli.action {
        Action::Add { paths } => files::edit(&app, paths, true),
        Action::Remove { paths } => files::edit(&app, paths, false),
        Action::Brew { action } => brew::run(&app, action),
        action => sync::run(&app, action),
    }
}

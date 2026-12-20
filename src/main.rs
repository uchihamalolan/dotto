#![forbid(unsafe_code)]
mod cli;
mod commands;
mod config;
mod files;
mod git;
mod snapshot;
mod sync;
mod ui;

use anyhow::Result;
use clap::Parser;
use cli::{Action, Cli};
use config::App;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut app = App::new(cli.dry_run)?;
    if app.dry {
        println!("Dry run")
    }
    if !matches!(cli.action, Action::Init { .. }) {
        app.load()?;
    }
    match cli.action {
        Action::Init {
            repository,
            profile,
            pull,
            copy_from,
        } => commands::init::run(&mut app, repository, profile, pull, copy_from),
        Action::Profile { action } => commands::profile::run(&app, action),
        Action::Add { paths } => commands::add::run(&app, paths),
        Action::Remove { paths } => commands::remove::run(&app, paths),
        Action::Brew { action } => commands::brew::run(&app, action),
        Action::Status => commands::status::run(&app),
        Action::Diff => commands::diff::run(&app),
        Action::Push => commands::push::run(&app),
        Action::Pull { overwrite } => commands::pull::run(&app, overwrite),
    }
}

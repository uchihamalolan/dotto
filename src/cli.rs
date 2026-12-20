use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "Dotto (ドット) · Git-backed dotfiles")]
pub struct Cli {
    /// Preview without changing managed data
    #[arg(long, global = true)]
    pub dry_run: bool,
    #[command(subcommand)]
    pub action: Action,
}
#[derive(Subcommand)]
pub enum Action {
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
pub enum Packages {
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

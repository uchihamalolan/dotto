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
    /// Choose or manage profiles in the local checkout
    Profile {
        #[command(subcommand)]
        action: Option<Profile>,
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

#[derive(Subcommand)]
pub enum Profile {
    /// List profiles and mark the active one
    List,
    /// Print the active name
    Current,
    /// Select a profile without restoring files
    Switch { name: String },
    /// Create an empty profile without switching
    Create { name: String },
    /// Duplicate a profile without switching
    Copy { source: String, name: String },
    /// Rename a profile locally
    Rename { old: String, new: String },
    /// Remove an inactive profile, keeping a local backup
    Delete {
        name: String,
        /// Skip interactive confirmation
        #[arg(long, short)]
        yes: bool,
    },
}

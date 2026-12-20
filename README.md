# Dotto (ドット)

Dotto keeps dotfiles and a Homebrew inventory in a Git repository. Each machine
selects one profile. Use the same profile on machines that should stay in sync.
Copy a profile to give another machine an independent starting point.

## Getting started

Build with a recent stable Rust toolchain on macOS or Linux. Install Git and
configure a Git author and access to a private repository you trust. Dotto stores
files in plain text. Review the diff for secrets before publishing.

```sh
cargo build --release
export PATH="$PWD/target/release:$PATH"

dotto init owner/dotfiles --profile default
dotto add .zshrc .config/nvim/ '.config/tools/*.toml'
dotto status
dotto diff
dotto push --dry-run
dotto push
```

GitHub shorthand uses HTTPS. Local paths and standard Git URLs also work.
An empty repository starts with the default profile unless you choose another
name. Run `dotto init <repository>` in a terminal to choose a profile and
whether to restore. For a fresh machine, run one of these commands.

```sh
dotto init owner/dotfiles --profile default --pull
dotto init owner/dotfiles --profile laptop --copy-from default --pull
```

Initialization never publishes. Push a new profile to make it available to
other machines. If you skipped restoration of an existing profile, run
`dotto pull` before the first push. If restoration failed after initialization,
resolve the error and retry `dotto pull`.

## Tracking files

Paths are relative to your home directory. Absolute paths inside it also work.
Quote globs to keep the shell from expanding them. Dotto scans directories
recursively. A single star matches within one path component and `**` can span
directories. Edit the profile's `dotto.toml` to change exclusions.

```toml
[files]
include = [".zshrc", ".config/nvim/", ".config/tools/*.toml"]
exclude = ["**/*.log", "**/.env", "**/cache/**"]
```

Exclusions win. Dotto rejects traversal and symlinks, and skips Git metadata,
its own storage, backup names ending in .bak or .bak.NUMBER, and common
credential locations such as .ssh, .aws and .gnupg. These checks cannot
recognize secrets inside arbitrary files.

Use `dotto remove` to select entries or pass exact entries as arguments.
A file covered by another include stays tracked. Push removes untracked copies
from the repository. Home files stay in place. Missing files remain tracked
and can be restored with pull.

## Synchronization and recovery

- `status` and `diff` compare the last synchronization, the checkout, home
  files and the remote. Previews use a temporary bare clone and need access
  to the remote. Interactive diffs use Delta when available.
- `push` fetches first. It fast-forwards unrelated profile changes, captures
  tracked files and commits pending profile edits. Only push publishes. Retry
  push after a rejected publication. If Git history has diverged, inspect the
  checkout and reconcile the branches before retrying.
- `pull` restores missing files, accepts identical changes and preserves local
  edits when the remote copy is unchanged. For competing edits, choose a
  side interactively or use `pull --overwrite` to take the remote file. Dotto
  saves replaced files beside the original as .bak, .bak.1 and so on.
  Conflicting profile configuration or Brewfile edits require manual resolution.
- Pull checks conflicts before writing home files. Each replacement is atomic.
  A failure midway can leave some files restored. Retry pull to finish before
  pushing. Inspect the state file for the pending target.
- Add `--dry-run` to modifying commands to preview without writing managed data.
  Use `dotto --help` or `dotto <command> --help` for syntax.

## Homebrew

```sh
dotto brew
dotto brew add git cask:firefox
dotto brew add --all
dotto brew remove git
dotto brew remove --all
```

The inventory comes from `brew bundle dump`. Dotto reads literal, single-line
brew, cask and tap declarations. Qualify names with `brew:`, `cask:` or `tap:`
to distinguish packages. Omit names to select interactively. Adding packages
preserves existing options and comments. Clearing the entire Brewfile requires
terminal confirmation. Push publishes the saved Brewfile without refreshing it.
Dotto never executes the Brewfile or installs or removes packages.

## Storage

| Default path | Purpose |
| --- | --- |
| ~/.config/dotto/dotto.toml | Selected profile |
| ~/.local/state/dotto/state.toml | Last synchronized commit and pending pull |
| ~/.local/share/dotto/repo/profiles/NAME/ | dotto.toml, Brewfile and home/ |

Absolute XDG_CONFIG_HOME, XDG_STATE_HOME and XDG_DATA_HOME override the
respective roots. Edit tracked files in your home directory. Dotto manages the
checkout's home/ subtree.

## Development

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` and `cargo build --release`. Integration tests use temporary homes,
local remotes and a simulated brew executable.

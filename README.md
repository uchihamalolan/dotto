# Dotto (ドット)

Dotto keeps dotfiles and a Homebrew inventory in a Git repository. Each machine
selects one profile. Use the same profile on machines that should stay in sync.
Copy a profile to give another machine an independent starting point.

## Installation

Dotto requires Git. Choose one install method to avoid having multiple copies
on your PATH.

### Download a binary

Install the [latest stable release](https://github.com/uchihamalolan/dotto/releases/latest)
on macOS or Linux with curl and either `shasum` or `sha256sum`.

```sh
curl -fL --progress-bar --connect-timeout 15 --max-time 30 https://raw.githubusercontent.com/uchihamalolan/dotto/main/install.sh | sh
"$HOME/.local/bin/dotto" --version
```

The [installer](install.sh) downloads the binary for your platform, checks its
SHA-256 against the release's `SHA256SUMS`, and installs it in `~/.local/bin`.
Rerun the same curl command to upgrade. The installer replaces the binary
only after verification. It never uses sudo or edits shell profiles.
You manage your own PATH. Include `~/.local/bin` to run `dotto` by name.
To uninstall, delete `~/.local/bin/dotto`.

For a specific [published release](https://github.com/uchihamalolan/dotto/releases),
replace `v0.1.1` below with its tag. You can inspect the script before running it.

```sh
curl -fL --progress-bar --connect-timeout 15 --max-time 30 https://raw.githubusercontent.com/uchihamalolan/dotto/main/install.sh -o dotto-install.sh
DOTTO_VERSION=v0.1.1 DOTTO_INSTALL_DIR="$HOME/.local/bin" sh dotto-install.sh
```

To try the rolling development build, use `DOTTO_VERSION=dev sh dotto-install.sh`.
The installer allows 15 seconds to connect and 90 seconds per download.
A failed download or checksum mismatch leaves any existing binary in place.

For manual installation, download your asset and `SHA256SUMS` from the same
release. Compare the file's SHA-256 digest with its entry, then install the
file as an executable named `dotto` on your PATH.

| Machine | Release asset |
| --- | --- |
| Apple Silicon Mac | `dotto-macos-arm64` |
| Intel Mac | `dotto-macos-x86_64` |
| Linux ARM64 | `dotto-linux-arm64` |
| Linux x86-64 | `dotto-linux-x86_64` |

The curl commands require public access to the repository. Linux binaries are
built on Ubuntu 24.04 with glibc. For other environments, build from source.

### Install from source

With stable Rust installed, run these commands from the project directory.

```sh
cargo install --locked --path .
dotto --version
```

Include Cargo's bin directory on your PATH. Rerun the install command after
updating your checkout, or use `cargo uninstall dotto` to remove it.

## Getting started

Configure a Git author and access to a private dotfiles repository you trust.
Dotto stores files in plain text. Review the diff for secrets before publishing.

```sh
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

## Profiles

Run `dotto profile` to open the picker. Type to filter and press Enter to
switch. The current profile is marked with `*` and selected initially.
Use `dotto profile list` to see the local checkout or `dotto profile current`
to print just the active name.

To start a macOS profile from an existing default profile, run

```sh
dotto profile copy default macos
dotto profile switch macos
dotto status
```

Skip the copy if `macos` already exists. For an empty profile, use
`dotto profile create macos` instead of copying. Neither command switches
profiles. Copy includes the checkout's tracking rules, Brewfile and saved
files. Run `dotto push` from the new profile to publish it with the current
contents of tracked home files.

Switching leaves home files and pending profile edits in place. Each profile
has its own sync history. Run `dotto pull` to restore the selected profile.
On the first pull after switching, Dotto asks before replacing different
home files and backs up replacements. Finish any interrupted pull before
changing profiles.

- `dotto profile rename old new` keeps the active selection if you rename
  it. Push from `new` to publish the rename.
- `dotto profile delete old` requires an inactive profile and confirmation
  (or `--yes`). It moves the profile to a local backup beside the checkout
  and prints the backup path. Push from the profile active at deletion
  to publish the removal. Home files stay in place.
- Use `--dry-run` to preview changes. Only `dotto push` publishes them.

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

Try `dotto brew add --dry-run` to preview a selection. Type to filter, move
with ↑/↓ and press Space to toggle a package. → replaces your selection with
all matching packages. ← clears the entire selection. Press Enter to accept
or Esc to cancel. Set `NO_COLOR=1` for plain prompts.

## Storage

| Default path | Purpose |
| --- | --- |
| ~/.config/dotto/dotto.toml | Selected profile |
| ~/.local/state/dotto/state.toml | Per-profile sync history, interrupted pulls and pending removals |
| ~/.local/share/dotto/repo/profiles/NAME/ | dotto.toml, Brewfile and home/ |

Absolute XDG_CONFIG_HOME, XDG_STATE_HOME and XDG_DATA_HOME override the
respective roots. Edit tracked files in your home directory. Dotto manages the
checkout's home/ subtree.

## Development

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`, `sh tests/install.sh` and `cargo build --release`. Integration tests use temporary homes,
local remotes and a simulated brew executable.

## Publishing releases

The [release workflow](.github/workflows/release.yml) checks formatting, lints,
runs the integration and installer tests, and builds on all four platforms.
Each successful push at the tip of `main` updates the rolling `dev` prerelease.
Its release notes identify the source commit. GitHub Actions needs permission
to write repository contents and update the `dev` tag and release assets.

To publish a permanent release, commit the desired version in `Cargo.toml`
and update `Cargo.lock`. Push a matching tag on that commit. For example,
for version `0.1.1` run the following commands once.

```sh
git tag v0.1.1
git push origin v0.1.1
```

The workflow rejects tags that do not match the package version. Each release
contains four binaries and a SHA-256 checksum file.

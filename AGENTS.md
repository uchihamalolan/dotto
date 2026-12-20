# Working on Dotto

Read SPEC.md first. Keep a single synchronous Rust binary with safe code.
Keep preview and execution decisions together. Preserve pending edits and
recovery state. Limit Git writes to the active profile and publish only on push.

Test with temporary HOME and XDG directories, local Git remotes and fake brew.
Never exercise synchronization on personal files. Run cargo fmt --check,
cargo clippy --all-targets -- -D warnings, cargo test and cargo build --release.
Measure release size when changing optimization settings.

# Dotto (ドット) v1

Dotto synchronizes home files and a package inventory through independent Git profiles.
Initialize from a Git repository, select or copy a profile, then add or remove
home-relative paths and globs. Exclusions win. Only push publishes changes.
Status and diff preview changes. Modifying commands support --dry-run.

Push fetches first and rejects outstanding active-profile changes. Pull compares
the last successful commit, home and the incoming profile. Restore missing files,
keep local edits and preflight divergent edits for interactive resolution or
--overwrite. Back up replacements. Never delete home files. Reject symlinks,
credentials, Git metadata, storage paths and traversal.

Brew commands maintain formula, cask and tap declarations in each profile's
Brewfile. Never run Brewfile code or install packages. Package tracking is explicit.

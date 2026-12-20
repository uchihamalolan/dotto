use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
struct Lab {
    root: tempfile::TempDir,
    remote: PathBuf,
}
impl Lab {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let remote = root.path().join("remote");
        assert!(
            Command::new("git")
                .env("HOME", root.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .args(["init", "--bare", "-q", "-b", "main"])
                .arg(&remote)
                .status()
                .unwrap()
                .success()
        );
        Self { root, remote }
    }
    fn home(&self, m: &str) -> PathBuf {
        self.root.path().join(m)
    }
    fn cmd(&self, m: &str) -> Command {
        let h = self.home(m);
        fs::create_dir_all(&h).unwrap();
        let mut c = Command::new(env!("CARGO_BIN_EXE_dotto"));
        c.current_dir(&h)
            .env_clear()
            .env("HOME", &h)
            .env("XDG_CONFIG_HOME", h.join("cfg"))
            .env("XDG_STATE_HOME", h.join("state"))
            .env("XDG_DATA_HOME", h.join("data"))
            .env("PATH", format!("{}:/usr/bin:/bin", h.display()))
            .env("GIT_AUTHOR_NAME", "Tester")
            .env("GIT_COMMITTER_NAME", "Tester")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_EMAIL", "t@example.com");
        c
    }
    fn ok(&self, m: &str, args: &[&str]) -> String {
        let o = self.cmd(m).args(args).output().unwrap();
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    }
    fn init(&self, m: &str) {
        self.ok(
            m,
            &[
                "init",
                self.remote.to_str().unwrap(),
                "--profile",
                "default",
            ],
        );
    }
    fn profile(&self, m: &str) -> PathBuf {
        self.home(m).join("data/dotto/repo/profiles/default")
    }
}
#[test]
fn empty_init() {
    let l = Lab::new();
    l.ok("a", &["init", l.remote.to_str().unwrap(), "--dry-run"]);
    assert!(!l.home("a").join("data").exists());
    l.init("a");
    assert!(l.profile("a").join("Brewfile").is_file());
    assert!(Path::new(&l.home("a").join("cfg/dotto/dotto.toml")).exists());
}
#[test]
fn tracking() {
    let l = Lab::new();
    l.init("a");
    let h = l.home("a");
    let cfg = l.profile("a").join("dotto.toml");
    fs::create_dir(h.join("dir")).unwrap();
    fs::write(&cfg, "# retain\n[files]\ninclude = []\nexclude = []\n").unwrap();
    l.ok("a", &["add", h.join("dir").to_str().unwrap(), "dir/*.txt"]);
    let s = fs::read_to_string(&cfg).unwrap();
    assert!(s.contains("# retain") && s.contains("dir/") && s.contains("dir/*.txt"));
    l.ok("a", &["remove", "dir", "--dry-run"]);
    assert_eq!(fs::read_to_string(&cfg).unwrap(), s);
    std::os::unix::fs::symlink(&h, h.join("link")).unwrap();
    for path in [
        "../x",
        "/etc/passwd",
        ".ssh/id_rsa",
        ".aws/config",
        "dir/.git/config",
        "cfg/dotto/dotto.toml",
        "link/file",
    ] {
        assert!(
            !l.cmd("a")
                .args(["add", path])
                .output()
                .unwrap()
                .status
                .success(),
            "{path}"
        );
    }
}
use std::os::unix::fs::PermissionsExt;
fn executable(path: &Path, contents: &str) {
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap()
}
impl Lab {
    fn fail(&self, m: &str, args: &[&str]) {
        let o = self.cmd(m).args(args).output().unwrap();
        assert!(!o.status.success(), "unexpected success: {args:?}");
    }
    fn fresh(&self, m: &str) {
        self.ok(
            m,
            &[
                "init",
                self.remote.to_str().unwrap(),
                "--profile",
                "default",
                "--pull",
            ],
        );
    }
    fn state(&self, m: &str) -> String {
        fs::read_to_string(self.home(m).join("state/dotto/state.toml")).unwrap()
    }
}
#[test]
fn round_trip() {
    let l = Lab::new();
    l.init("a");
    let a = l.home("a").join("run");
    let b = l.home("b").join("run");
    executable(&a, "first\n");
    l.ok("a", &["add", "run", "other"]);
    assert!(l.ok("a", &["diff"]).contains("first"));
    l.ok("a", &["push", "--dry-run"]);
    assert!(!l.profile("a").join("home/run").exists());
    l.ok("a", &["push"]);
    let state = l.state("a");
    l.ok("a", &["push"]);
    assert_eq!(state, l.state("a"));
    l.fresh("b");
    assert_eq!(fs::read_to_string(&b).unwrap(), "first\n");
    assert_ne!(fs::metadata(&b).unwrap().permissions().mode() & 0o100, 0);
    fs::write(&b, "mine").unwrap();
    l.ok("b", &["pull"]);
    assert_eq!(fs::read_to_string(&b).unwrap(), "mine");
    fs::write(&a, "new").unwrap();
    fs::write(l.home("a").join("other"), "new").unwrap();
    l.ok("a", &["push"]);
    assert!(l.ok("b", &["status"]).contains("Conflict"));
    l.fail("b", &["push"]);
    l.fail("b", &["pull"]);
    assert!(!l.home("b").join("other").exists());
    fs::write(b.with_extension("bak"), "old").unwrap();
    l.ok("b", &["pull", "--overwrite", "--dry-run"]);
    assert_eq!(fs::read_to_string(&b).unwrap(), "mine");
    l.ok("b", &["pull", "--overwrite"]);
    assert_eq!(fs::read_to_string(&b).unwrap(), "new");
    assert_eq!(
        fs::read_to_string(b.with_extension("bak.1")).unwrap(),
        "mine"
    );
    fs::remove_file(&b).unwrap();
    l.ok("b", &["push"]);
    l.ok("b", &["pull"]);
    assert!(b.exists());
}
#[test]
fn retry() {
    let l = Lab::new();
    l.init("a");
    let hook = l.remote.join("hooks/pre-receive");
    executable(&hook, "#!/bin/sh\nexit 1\n");
    l.fail("a", &["push"]);
    fs::remove_file(hook).unwrap();
    l.ok("a", &["push"]);
    l.fresh("b");
}
#[test]
fn packages() {
    let l = Lab::new();
    l.init("a");
    let brew = l.home("a").join("brew");
    executable(
        &brew,
        r#"#!/bin/sh
[ "$1 $2 $3" = "bundle dump --file=-" ] || exit 1
echo 'brew "git"'
echo 'cask "firefox"'
echo 'tap "owner/repo"'
"#,
    );
    let p = l.profile("a").join("Brewfile");
    let old = "brew \"git\", restart_service: true\n# keep\nbrew 'gone'\nraise 'do not evaluate'\n";
    fs::write(&p, old).unwrap();
    let status = l.ok("a", &["brew"]);
    assert!(status.contains("brew:gone") && status.contains("cask:firefox"));
    l.ok("a", &["brew", "add", "--all", "--dry-run"]);
    assert_eq!(fs::read_to_string(&p).unwrap(), old);
    for _ in 0..2 {
        l.ok("a", &["brew", "add", "--all"]);
    }
    let new = fs::read_to_string(&p).unwrap();
    assert!(new.starts_with(old) && new.contains("owner/repo"));
    assert_eq!(new.matches("firefox").count(), 1);
    assert_eq!(new.matches("git").count(), 1);
    fs::remove_file(brew).unwrap();
    for _ in 0..2 {
        l.ok("a", &["brew", "remove", "firefox"]);
    }
    l.fail("a", &["brew", "remove", "--all"]);
    l.ok("a", &["push"]);
    l.fresh("b");
    assert!(
        !fs::read_to_string(l.profile("b").join("Brewfile"))
            .unwrap()
            .contains("firefox")
    );
}
#[test]
fn profiles_and_overlap() {
    let l = Lab::new();
    l.init("a");
    let h = l.home("a");
    fs::create_dir(h.join("d")).unwrap();
    for name in ["x.txt", "y", "skip.log", "x.bak.1"] {
        fs::write(h.join("d").join(name), "a").unwrap();
    }
    l.ok("a", &["add", "d", "d/*.txt"]);
    l.ok("a", &["push"]);
    let d = l.profile("a").join("home/d");
    assert!(d.join("y").exists() && !d.join("skip.log").exists() && !d.join("x.bak.1").exists());
    l.ok(
        "b",
        &[
            "init",
            l.remote.to_str().unwrap(),
            "--profile",
            "other",
            "--copy-from",
            "default",
        ],
    );
    l.ok("b", &["push"]);
    l.ok("a", &["remove", "d"]);
    l.ok("a", &["push"]);
    assert!(d.join("x.txt").exists() && !d.join("y").exists() && h.join("d/y").exists());
    l.ok(
        "c",
        &[
            "init",
            l.remote.to_str().unwrap(),
            "--profile",
            "other",
            "--pull",
        ],
    );
    assert!(l.home("c").join("d/y").exists());
}
#[test]
fn interrupted_pull_and_concurrent_changes() {
    let l = Lab::new();
    l.init("a");
    for file in ["one", "two"] {
        fs::write(l.home("a").join(file), "first").unwrap();
    }
    l.ok("a", &["add", "one", "two"]);
    l.ok("a", &["push"]);
    l.fresh("b");
    for file in ["one", "two"] {
        fs::write(l.home("a").join(file), "second").unwrap();
    }
    l.ok("a", &["push"]);
    // Simulate interruption after restoring the first of two files.
    let target = l
        .state("a")
        .lines()
        .next()
        .unwrap()
        .strip_prefix("commit = ")
        .unwrap()
        .to_owned();
    let state = l
        .state("b")
        .replace("pending = \"\"", &format!("pending = {target}"));
    fs::write(l.home("b").join("state/dotto/state.toml"), &state).unwrap();
    fs::write(l.home("b").join("one"), "second").unwrap();
    l.fail("b", &["push"]);
    l.fail("b", &["profile", "rename", "default", "macos"]);
    l.ok("b", &["pull", "--dry-run"]);
    assert_eq!(l.state("b"), state);
    l.ok("b", &["pull"]);
    assert_eq!(l.state("b"), l.state("a"));
    assert!(!l.home("b").join("one.bak").exists());
    assert_eq!(
        fs::read_to_string(l.home("b").join("two.bak")).unwrap(),
        "first"
    );
    fs::write(l.home("a").join("two"), "same").unwrap();
    fs::write(l.home("b").join("two"), "same").unwrap();
    l.ok("a", &["push"]);
    l.ok("b", &["pull"]);
    assert!(!l.home("b").join("two.bak.1").exists());
}
#[test]
fn preflight_and_pending_config() {
    let l = Lab::new();
    l.init("a");
    fs::write(l.home("a").join("a"), "ok").unwrap();
    fs::create_dir(l.home("a").join("z")).unwrap();
    fs::write(l.home("a").join("z/item"), "ok").unwrap();
    l.ok("a", &["add", "a", "z"]);
    l.ok("a", &["push"]);
    l.init("b");
    std::os::unix::fs::symlink(l.home("a"), l.home("b").join("z")).unwrap();
    l.fail("b", &["pull", "--overwrite"]);
    assert!(!l.home("b").join("a").exists());
    fs::remove_file(l.home("b").join("z")).unwrap();
    l.ok("b", &["pull"]);
    l.ok("b", &["add", "local"]);
    l.ok("a", &["add", "remote"]);
    l.ok("a", &["push"]);
    l.fail("b", &["pull", "--overwrite"]);
    assert!(
        fs::read_to_string(l.profile("b").join("dotto.toml"))
            .unwrap()
            .contains("local")
    );
}
#[test]
fn identical_config_and_copy_restore() {
    let l = Lab::new();
    l.init("a");
    l.ok("a", &["push"]);
    l.fresh("b");
    for m in ["a", "b"] {
        l.ok(m, &["add", "example"]);
        fs::write(l.home(m).join("example"), "same").unwrap();
    }
    l.ok("a", &["push"]);
    l.ok("b", &["pull"]);
    assert!(!l.home("b").join("example.bak").exists());
    l.ok(
        "c",
        &[
            "init",
            l.remote.to_str().unwrap(),
            "--profile",
            "copy",
            "--copy-from",
            "default",
            "--pull",
        ],
    );
    assert_eq!(
        fs::read_to_string(l.home("c").join("example")).unwrap(),
        "same"
    );
}

#[test]
fn profile_lifecycle() {
    let l = Lab::new();
    l.init("a");
    let home = l.home("a");
    let file = home.join("settings");
    fs::write(&file, "one").unwrap();
    l.ok("a", &["add", "settings"]);
    l.ok("a", &["push"]);
    let profiles = l.profile("a").parent().unwrap().to_owned();
    l.ok("a", &["profile", "create", "work"]);
    l.ok("a", &["profile", "copy", "default", "macos"]);
    assert_eq!(
        l.ok("a", &["profile", "list"]),
        "* default\n  macos\n  work\n"
    );
    assert_eq!(
        fs::read(profiles.join("macos/home/settings")).unwrap(),
        b"one"
    );
    l.ok("a", &["add", "pending"]);
    fs::write(&file, "local").unwrap();
    l.ok("a", &["profile", "switch", "macos"]);
    assert_eq!(l.ok("a", &["profile", "current"]), "macos\n");
    assert_eq!(fs::read(&file).unwrap(), b"local");
    l.ok("a", &["push"]);
    l.ok("a", &["profile", "switch", "default"]);
    assert!(
        fs::read_to_string(l.profile("a").join("dotto.toml"))
            .unwrap()
            .contains("pending")
    );
    l.fail("a", &["pull"]);
    l.ok("a", &["pull", "--overwrite"]);
    assert_eq!(fs::read(&file).unwrap(), b"one");
    assert_eq!(fs::read(home.join("settings.bak")).unwrap(), b"local");
    l.ok("a", &["profile", "rename", "default", "personal"]);
    assert_eq!(l.ok("a", &["profile", "current"]), "personal\n");
    l.init("b");
    assert_eq!(l.ok("b", &["profile", "list"]), "* default\n  macos\n");
    l.ok("a", &["push"]);
    l.ok("a", &["profile", "delete", "macos", "--yes"]);
    assert!(
        l.ok("a", &["status"])
            .contains("Pending removal of profile macos")
    );
    l.ok("a", &["push"]);
    l.ok(
        "c",
        &[
            "init",
            l.remote.to_str().unwrap(),
            "--profile",
            "personal",
            "--pull",
        ],
    );
    assert_eq!(l.ok("c", &["profile", "list"]), "* personal\n");
    assert_eq!(fs::read(l.home("c").join("settings")).unwrap(), b"one");
}

#[test]
fn profile_guards_and_previews() {
    let l = Lab::new();
    l.init("a");
    l.ok("a", &["profile", "create", "second"]);
    let before = l.state("a");
    for args in [
        &["profile", "create", "other", "--dry-run"][..],
        &["profile", "copy", "second", "other", "--dry-run"],
        &["profile", "delete", "second", "--dry-run"],
        &["profile", "rename", "default", "other", "--dry-run"],
        &["profile", "switch", "second", "--dry-run"],
    ] {
        l.ok("a", args);
    }
    assert_eq!(l.state("a"), before);
    assert_eq!(l.ok("a", &["profile", "list"]), "* default\n  second\n");
    for args in [
        &["profile", "delete", "default", "--yes"][..],
        &["profile", "delete", "second"],
        &["profile", "copy", "second", "default"],
        &["profile", "rename", "second", "default"],
        &["profile", "switch", "missing"],
        &["profile", "create", "../bad"],
        &["profile"],
    ] {
        l.fail("a", args);
    }
    l.ok("a", &["profile", "rename", "second", "third"]);
    l.ok("a", &["profile", "delete", "third", "--yes"]);
    assert_eq!(l.ok("a", &["profile", "list"]), "* default\n");
}

#[test]
fn profile_removal_rejects_concurrent_remote_changes() {
    let l = Lab::new();
    l.init("a");
    l.ok("a", &["push"]);
    l.fresh("b");
    l.ok("a", &["profile", "rename", "default", "macos"]);
    l.ok("b", &["add", "new"]);
    l.ok("b", &["push"]);
    l.fail("a", &["push"]);
    l.fresh("c");
    assert!(
        fs::read_to_string(l.profile("c").join("dotto.toml"))
            .unwrap()
            .contains("new")
    );
}

#[test]
fn profile_rename_can_retry_failed_push() {
    let l = Lab::new();
    l.init("a");
    l.ok("a", &["push"]);
    l.ok("a", &["profile", "rename", "default", "macos"]);
    let hook = l.remote.join("hooks/pre-receive");
    executable(&hook, "#!/bin/sh\nexit 1\n");
    l.fail("a", &["push"]);
    fs::remove_file(hook).unwrap();
    l.ok("a", &["push"]);
    l.ok("b", &["init", l.remote.to_str().unwrap()]);
    assert_eq!(l.ok("b", &["profile", "list"]), "* macos\n");
}

#[test]
fn profile_copy_refuses_symlinks_without_leaving_partial_files() {
    let l = Lab::new();
    l.init("a");
    let link = l.profile("a").join("home/link");
    std::os::unix::fs::symlink(l.home("a"), &link).unwrap();
    l.fail("a", &["profile", "copy", "default", "work"]);
    assert_eq!(l.ok("a", &["profile", "list"]), "* default\n");
    fs::remove_file(link).unwrap();
    l.ok("a", &["profile", "copy", "default", "work"]);
}

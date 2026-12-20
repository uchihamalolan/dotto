use super::*;
use config::{safe, valid, write};
use dialoguer::{Confirm, Input, Select};

pub fn command(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root)
        .args(["--literal-pathspecs", "-c", "core.autocrlf=false"])
        .env("GIT_OPTIONAL_LOCKS", "0");
    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
    ] {
        c.env_remove(k);
    }
    c
}
pub fn bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = command(root).args(args).output()?;
    ensure!(
        out.status.success(),
        "git {}: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(out.stdout)
}
pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(bytes(root, args)?)?.trim_end().into())
}
pub fn rev(root: &Path, r: &str) -> Result<String> {
    let out = command(root)
        .args(["rev-parse", "--verify", "--quiet", r])
        .output()?;
    match out.status.code() {
        Some(1) => Ok(String::new()),
        Some(0) => Ok(String::from_utf8(out.stdout)?.trim().into()),
        _ => bail!("cannot resolve {r}"),
    }
}
pub fn clone(url: &str, path: &Path, bare: bool) -> Result<()> {
    let mut c = command(&env::current_dir()?);
    if bare {
        c.args(["clone", "--bare"]);
    } else {
        c.arg("clone");
    }
    let o = c.arg("--").arg(url).arg(path).output()?;
    ensure!(
        o.status.success(),
        "clone failed: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(())
}
const DEFAULT: &[u8] =
    b"[files]\ninclude = []\nexclude = [\"**/*.log\", \"**/.env\", \"**/cache/**\"]\n";
fn create(app: &App, copy: Option<String>) -> Result<()> {
    let p = app.profile();
    if let Some(name) = copy {
        valid(&name)?;
        let from = app.repo.join("profiles").join(name);
        safe(&from)?;
        ensure!(from.join("dotto.toml").is_file(), "unknown source profile");
        for item in walkdir::WalkDir::new(&from) {
            let e = item?;
            let rel = e.path().strip_prefix(&from)?;
            ensure!(!e.file_type().is_symlink(), "symlink in profile");
            if e.file_type().is_file()
                && (rel.starts_with("home")
                    || rel == Path::new("Brewfile")
                    || rel == Path::new("dotto.toml"))
            {
                let dest = p.join(rel);
                fs::create_dir_all(dest.parent().unwrap())?;
                fs::copy(e.path(), dest)?;
            }
        }
    } else {
        write(&p.join("dotto.toml"), DEFAULT, 0o600)?;
        write(&p.join("Brewfile"), b"", 0o600)?;
    }
    fs::create_dir_all(p.join("home"))?;
    Ok(())
}
pub fn init(
    app: &mut App,
    mut url: String,
    profile: Option<String>,
    pull: bool,
    mut copy: Option<String>,
) -> Result<()> {
    ensure!(
        !app.cfg.try_exists()? && !app.repo.try_exists()? && !app.state.try_exists()?,
        "already initialized or incomplete initialization"
    );
    if let Some(n) = &profile {
        valid(n)?
    }
    if !Path::new(&url).exists()
        && url.split('/').count() == 2
        && url.split('/').all(|s| valid(s).is_ok())
    {
        url = format!("https://github.com/{url}");
        if !url.ends_with(".git") {
            url.push_str(".git")
        }
    }
    let temp = tempfile::tempdir()?;
    let dest = app.repo.clone();
    if app.dry {
        app.repo = temp.path().join("repo")
    } else {
        fs::create_dir_all(dest.parent().unwrap())?;
        app.repo = tempfile::tempdir_in(dest.parent().unwrap())?.keep();
    }
    let prepared = (|| -> Result<()> {
        clone(&url, &app.repo, false)?;
        let root = app.repo.join("profiles");
        safe(&root)?;
        let mut names = vec![];
        if root.try_exists()? {
            for e in fs::read_dir(root)? {
                let e = e?;
                if e.file_type()?.is_dir() {
                    let n = e
                        .file_name()
                        .into_string()
                        .map_err(|_| anyhow::anyhow!("invalid profile"))?;
                    valid(&n)?;
                    names.push(n)
                }
            }
        }
        names.sort();
        let ask = profile.is_none() && interactive();
        app.name = if let Some(n) = profile {
            n
        } else if names.is_empty() {
            "default".into()
        } else if ask {
            let mut choices = names.clone();
            choices.push("Create profile".into());
            let i = Select::new()
                .with_prompt("Profile")
                .items(&choices)
                .default(0)
                .interact()?;
            if i == names.len() {
                if Confirm::new()
                    .with_prompt("Copy existing profile?")
                    .default(false)
                    .interact()?
                {
                    copy = Some(names[Select::new().items(&names).interact()?].clone())
                }
                Input::new().with_prompt("New profile").interact_text()?
            } else {
                names[i].clone()
            }
        } else if names.len() == 1 {
            names[0].clone()
        } else {
            bail!("choose --profile from {}", names.join(", "))
        };
        valid(&app.name)?;
        safe(&app.profile())?;
        if names.contains(&app.name) {
            ensure!(copy.is_none(), "profile already exists")
        } else {
            ensure!(!app.profile().try_exists()?, "profile name collision");
            create(app, copy)?
        }
        safe(&app.profile().join("dotto.toml"))?;
        ensure!(
            app.profile().join("dotto.toml").is_file(),
            "missing profile configuration"
        );
        println!("Profile {}", app.name);
        Ok(())
    })();
    if let Err(e) = prepared {
        if !app.dry {
            let _ = fs::remove_dir_all(&app.repo);
        }
        return Err(e);
    }
    if !app.dry {
        fs::rename(&app.repo, &dest)?;
        app.repo = dest;
        app.save("", "")?;
        write(
            &app.cfg,
            format!("profile = \"{}\"\n", app.name).as_bytes(),
            0o600,
        )?;
    }
    if pull
        || interactive()
            && Confirm::new()
                .with_prompt("Restore files?")
                .default(false)
                .interact()?
    {
        sync::run(app, Action::Pull { overwrite: false })?
    }
    Ok(())
}

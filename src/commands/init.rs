use crate::{
    config::{App, safe, valid, write},
    git, ui,
};
use anyhow::{Result, bail, ensure};
use std::{fs, path::Path};

pub fn run(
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
        git::clone(&url, &app.repo, false)?;
        let names = super::profile::names(app)?;
        let ask = profile.is_none() && ui::interactive();
        app.name = if let Some(n) = profile {
            n
        } else if names.is_empty() {
            "default".into()
        } else if ask {
            let mut choices = names.clone();
            choices.push("Create profile".into());
            let i = ui::pick("Profile", &choices)?;
            if i == names.len() {
                if ui::confirm("Copy existing profile?")? {
                    copy = Some(names[ui::pick("Copy from", &names)?].clone())
                }
                ui::profile_name()?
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
            super::profile::create(app, &app.profile(), copy)?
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
        app.save("", "", false)?;
        write(
            &app.cfg,
            format!("profile = \"{}\"\n", app.name).as_bytes(),
            0o600,
        )?;
    }
    if pull || ui::interactive() && ui::confirm("Restore files?")? {
        super::pull::run(app, false)?
    }
    Ok(())
}

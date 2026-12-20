use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
#[derive(Deserialize)]
struct Config {
    profile: String,
}
#[derive(Deserialize, Serialize, Default)]
pub struct Checkpoints {
    pub profiles: BTreeMap<String, State>,
}

#[derive(Deserialize, Serialize, Default)]
pub struct State {
    pub commit: String,
    #[serde(default)]
    pub pending: String,
    #[serde(default)]
    pub switched: bool,
    // Old profile name -> tree ID approved for removal on the next push.
    #[serde(default)]
    pub retired: BTreeMap<String, String>,
}
pub struct App {
    pub home: PathBuf,
    pub cfg: PathBuf,
    pub state: PathBuf,
    pub repo: PathBuf,
    pub name: String,
    pub dry: bool,
}
impl App {
    pub fn new(dry: bool) -> Result<Self> {
        let home = PathBuf::from(env::var("HOME")?);
        ensure!(home.is_absolute(), "HOME must be absolute");
        let dir = |key: &str, d: &str| {
            env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(d))
                .join("dotto")
        };
        let app = Self {
            cfg: dir("XDG_CONFIG_HOME", ".config").join("dotto.toml"),
            state: dir("XDG_STATE_HOME", ".local/state").join("state.toml"),
            repo: dir("XDG_DATA_HOME", ".local/share").join("repo"),
            home,
            name: String::new(),
            dry,
        };
        for path in [&app.cfg, &app.state, &app.repo] {
            safe(path)?
        }
        Ok(app)
    }
    pub fn load(&mut self) -> Result<()> {
        self.name = toml_edit::de::from_str::<Config>(
            &fs::read_to_string(&self.cfg).context("run dotto init first")?,
        )?
        .profile;
        valid(&self.name)?;
        safe(&self.repo.join(".git"))?;
        ensure!(self.repo.join(".git").is_dir(), "missing repository");
        safe(&self.profile())?;
        Ok(())
    }
    pub fn prefix(&self) -> String {
        format!("profiles/{}", self.name)
    }
    pub fn profile(&self) -> PathBuf {
        self.repo.join(self.prefix())
    }
    pub fn checkpoints(&self) -> Result<Checkpoints> {
        let text = fs::read_to_string(&self.state)?;
        let states: Checkpoints = if text
            .parse::<toml_edit::DocumentMut>()?
            .contains_key("profiles")
        {
            toml_edit::de::from_str(&text)?
        } else {
            // Pre-profile versions stored only the active profile's checkpoint.
            let mut states = Checkpoints::default();
            states
                .profiles
                .insert(self.name.clone(), toml_edit::de::from_str(&text)?);
            states
        };
        for (name, state) in &states.profiles {
            valid(name)?;
            for retired in state.retired.keys() {
                valid(retired)?;
                ensure!(retired != name, "invalid profile removal");
            }
            for id in [&state.commit, &state.pending]
                .into_iter()
                .chain(state.retired.values())
            {
                ensure!(
                    id.is_empty()
                        || matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()),
                    "invalid state"
                );
            }
        }
        Ok(states)
    }
    pub fn baseline(&self) -> Result<State> {
        Ok(self
            .checkpoints()?
            .profiles
            .remove(&self.name)
            .unwrap_or_default())
    }
    pub fn save_checkpoints(&self, states: &Checkpoints) -> Result<()> {
        write(
            &self.state,
            toml_edit::ser::to_string(states)?.as_bytes(),
            0o600,
        )
    }
    pub fn save(&self, commit: &str, pending: &str, published: bool) -> Result<()> {
        let mut states = if self.state.try_exists()? {
            self.checkpoints()?
        } else {
            Checkpoints::default()
        };
        let state = states.profiles.entry(self.name.clone()).or_default();
        state.commit = commit.into();
        state.pending = pending.into();
        if published {
            state.retired.clear();
        }
        if pending.is_empty() {
            state.switched = false;
        }
        let simple = state.retired.is_empty() && !state.switched;
        if simple && states.profiles.len() == 1 {
            return write(
                &self.state,
                format!("commit = \"{commit}\"\npending = \"{pending}\"\n").as_bytes(),
                0o600,
            );
        }
        self.save_checkpoints(&states)
    }
}
pub fn valid(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && !s.starts_with(['.', '-'])
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
        "invalid profile name"
    );
    Ok(())
}
pub fn safe(path: &Path) -> Result<()> {
    for p in path.ancestors() {
        if p == Path::new("/var") || p == Path::new("/tmp") {
            continue;
        }
        match fs::symlink_metadata(p) {
            Ok(m) => {
                ensure!(!m.is_symlink(), "unsafe symlink {}", p.display());
                ensure!(
                    if p == path {
                        m.is_dir() || m.is_file()
                    } else {
                        m.is_dir()
                    },
                    "invalid path {}",
                    p.display()
                )
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn write(path: &Path, data: &[u8], mode: u32) -> Result<()> {
    safe(path)?;
    let dir = path.parent().context("missing parent")?;
    fs::create_dir_all(dir)?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(data)?;
    f.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}

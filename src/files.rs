use super::*;
use config::{safe, write};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::os::unix::fs::PermissionsExt;
use toml_edit::{Array, DocumentMut};
use walkdir::WalkDir;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct File {
    pub data: Vec<u8>,
    pub exec: bool,
}
impl File {
    pub fn read(p: &Path) -> Result<Self> {
        safe(p)?;
        let m = fs::metadata(p)?;
        ensure!(m.is_file(), "expected regular file {}", p.display());
        Ok(Self {
            data: fs::read(p)?,
            exec: m.permissions().mode() & 0o111 != 0,
        })
    }
    pub fn save(&self, p: &Path) -> Result<()> {
        let mode = fs::metadata(p)
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0o600);
        write(
            p,
            &self.data,
            if self.exec {
                mode | 0o100
            } else {
                mode & !0o111
            },
        )
    }
}
pub type Tree = BTreeMap<String, File>;
fn forbidden(app: &App, s: &str) -> bool {
    let lower = s.to_lowercase();
    let path = app.home.join(&lower);
    let backup = lower.rsplit_once(".bak").is_some_and(|(_, suffix)| {
        suffix.is_empty()
            || suffix
                .strip_prefix('.')
                .is_some_and(|n| n.bytes().all(|c| c.is_ascii_digit()))
    });
    backup
        || lower.split('/').any(|c| {
            matches!(c.trim_end_matches(['.', ' ']), "git~1")
                || matches!(
                    c,
                    ".git"
                        | ".ssh"
                        | ".aws"
                        | ".gnupg"
                        | ".kube"
                        | ".netrc"
                        | ".npmrc"
                        | ".pypirc"
                        | ".git-credentials"
                        | ".env"
                        | ".password-store"
                        | "id_rsa"
                        | "id_ed25519"
                        | "id_ecdsa"
                        | ".azure"
                        | ".configstore"
                        | ".authinfo"
                        | ".authinfo.gpg"
                        | ".gem"
                        | ".vault-token"
                        | ".terraform.d"
                        | ".docker"
                )
                || c.starts_with(".env.")
                || c.ends_with(".pem")
                || c.ends_with(".key")
                || c.trim_end_matches(['.', ' ']) == ".git"
        })
        || [
            ".config/gh",
            ".config/gcloud",
            ".config/git/credentials",
            ".cargo/credentials",
            ".cargo/credentials.toml",
            "library/keychains",
            ".config/dotto",
            ".local/state/dotto",
            ".local/share/dotto",
        ]
        .iter()
        .any(|p| Path::new(&lower).starts_with(p))
        || [&app.cfg, &app.state, &app.repo].iter().any(|p| {
            Path::new(&path.to_string_lossy().to_lowercase())
                .starts_with(p.parent().unwrap().to_string_lossy().to_lowercase())
        })
}
pub fn validate(app: &App, s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && !s.contains(['\\', '\0', '\n', '\r'])
            && !s.split('/').any(|c| matches!(c, "" | "." | ".."))
            && !forbidden(app, s),
        "unsafe or reserved path: {s}"
    );
    Ok(())
}
fn magic(s: &str) -> bool {
    s.contains(['*', '?', '[', '{'])
}
fn normalize(app: &App, s: &str) -> Result<String> {
    let rel = if Path::new(s).is_absolute() {
        Path::new(s)
            .strip_prefix(&app.home)
            .context("outside HOME")?
            .to_str()
            .unwrap()
    } else {
        s.strip_prefix("~/")
            .or_else(|| s.strip_prefix("./"))
            .unwrap_or(s)
    };
    let path = rel.trim_end_matches('/');
    validate(app, path)?;
    let p = app.home.join(path);
    if !magic(path) {
        safe(&p)?
    }
    Ok(if rel.ends_with('/') || !magic(path) && p.is_dir() {
        format!("{path}/")
    } else {
        path.into()
    })
}
pub struct Rules {
    include: GlobSet,
    exclude: GlobSet,
    roots: BTreeSet<PathBuf>,
}
fn entries(doc: &DocumentMut, key: &str) -> Result<Vec<String>> {
    let Some(a) = doc.get("files").and_then(|f| f.get(key)) else {
        return Ok(vec![]);
    };
    a.as_array()
        .context("expected array")?
        .iter()
        .map(|v| Ok(v.as_str().context("expected string")?.into()))
        .collect()
}
fn patterns(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let s = p.trim_end_matches('/');
        for glob in [s.to_owned(), format!("{s}/**")] {
            b.add(GlobBuilder::new(&glob).literal_separator(true).build()?);
        }
    }
    Ok(b.build()?)
}
impl Rules {
    pub fn parse(app: &App, data: &[u8]) -> Result<Self> {
        let doc = std::str::from_utf8(data)?.parse::<DocumentMut>()?;
        ensure!(
            doc.get("files").and_then(|f| f.get("include")).is_some(),
            "missing files.include"
        );
        let inc = entries(&doc, "include")?;
        let mut roots = BTreeSet::new();
        for s in &inc {
            let s = s.trim_end_matches('/');
            validate(app, s)?;
            let mut root = app.home.clone();
            for part in s.split('/').take_while(|c| !magic(c)) {
                root.push(part)
            }
            safe(&root)?;
            roots.insert(root);
        }
        Ok(Self {
            roots,
            include: patterns(&inc)?,
            exclude: patterns(&entries(&doc, "exclude")?)?,
        })
    }
    pub fn tracks(&self, s: &str) -> bool {
        self.include.is_match(s) && !self.exclude.is_match(s)
    }
    pub fn scan(&self, app: &App) -> Result<Tree> {
        let mut files = Tree::new();
        for root in &self.roots {
            if !root.try_exists()? {
                continue;
            }
            for e in WalkDir::new(root)
                .follow_root_links(false)
                .into_iter()
                .filter_entry(|e| {
                    let rel = e.path().strip_prefix(&app.home).unwrap();
                    rel.as_os_str().is_empty()
                        || rel
                            .to_str()
                            .is_some_and(|s| !forbidden(app, s) && !self.exclude.is_match(s))
                })
            {
                let e = e?;
                let s = e
                    .path()
                    .strip_prefix(&app.home)?
                    .to_str()
                    .context("non-UTF8 path")?;
                if !e.file_type().is_dir() && self.tracks(s) {
                    validate(app, s)?;
                    files.insert(format!("home/{s}"), File::read(e.path())?);
                }
            }
        }
        Ok(files)
    }
}
pub fn edit(app: &App, mut paths: Vec<String>, add: bool) -> Result<()> {
    let p = app.profile().join("dotto.toml");
    let mut doc = String::from_utf8(File::read(&p)?.data)?.parse::<DocumentMut>()?;
    let old = entries(&doc, "include")?;
    if paths.is_empty() {
        paths = ui::select("Files to untrack", &old)?
    }
    let arr: &mut Array = doc
        .get_mut("files")
        .and_then(|f| f.get_mut("include"))
        .context("missing files.include")?
        .as_array_mut()
        .context("invalid include array")?;
    for path in paths {
        let s = normalize(app, &path)?;
        let idx = arr.iter().position(|v| {
            v.as_str()
                .is_some_and(|v| v.trim_end_matches('/') == s.trim_end_matches('/'))
        });
        match (add, idx) {
            (true, None) => {
                arr.push(&s);
                println!("Track {s}")
            }
            (false, Some(i)) => {
                arr.remove(i);
                println!("Untrack {s}")
            }
            _ => (),
        }
    }
    let new = doc.to_string();
    Rules::parse(app, new.as_bytes())?;
    if !app.dry {
        write(&p, new.as_bytes(), 0o600)?
    }
    Ok(())
}

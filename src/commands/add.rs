use crate::{config::App, files};
use anyhow::Result;

pub fn run(app: &App, paths: Vec<String>) -> Result<()> {
    files::edit_includes(app, |entries| {
        for path in paths {
            let path = files::normalize(app, &path)?;
            if files::find_include(entries, &path).is_none() {
                entries.push(&path);
                println!("Track {path}");
            }
        }
        Ok(())
    })
}

use crate::{config::App, files, ui};
use anyhow::Result;

pub fn run(app: &App, mut paths: Vec<String>) -> Result<()> {
    files::edit_includes(app, |entries| {
        if paths.is_empty() {
            let options = files::patterns_from_array(entries)?;
            paths = ui::select("Files to untrack", &options)?;
        }
        for path in paths {
            let path = files::normalize(app, &path)?;
            if let Some(index) = files::find_include(entries, &path) {
                entries.remove(index);
                println!("Untrack {path}");
            }
        }
        Ok(())
    })
}

use crate::{
    config::App,
    sync::{self, Output},
};
use anyhow::Result;

pub fn run(app: &App) -> Result<()> {
    sync::preview(app, Output::Summary)
}

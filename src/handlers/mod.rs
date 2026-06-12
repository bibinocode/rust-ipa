mod auth;
mod crack;
mod download;
mod purchase;
mod search;
mod versions;

use anyhow::Result;

use crate::{appstore::Store, commands::Command, gui};

pub fn dispatch(command: Command, json: bool, store: &Store) -> Result<()> {
    match command {
        Command::Gui => gui::run(),
        Command::Auth(args) => auth::handle(args, json, store),
        Command::Search(args) => search::handle(args, json, store),
        Command::Purchase(selector) => purchase::handle(selector, json, store),
        Command::Versions(selector) => versions::handle(selector, json, store),
        Command::Download(args) => download::handle(args, json, store),
        Command::Crack(args) => crack::handle(args, json, store),
    }
}

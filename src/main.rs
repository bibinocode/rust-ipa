mod account;
mod appstore;
mod commands;
mod crack_accounts;
mod gui;
mod handlers;
mod ipa;
mod models;
mod output;
mod plist_util;
mod storefront;

use anyhow::Result;
use clap::Parser;

use crate::{appstore::Store, commands::Cli};

fn main() -> Result<()> {
    let cli = Cli::parse();
    let store = Store::new(cli.verbose)?;

    handlers::dispatch(cli.command, cli.json, &store)
}

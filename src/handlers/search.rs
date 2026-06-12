use anyhow::Result;

use crate::{
    account::country_for_search,
    appstore::Store,
    commands::SearchArgs,
    models::Platform,
    output::{print_apps, print_value},
};

pub fn handle(args: SearchArgs, json: bool, store: &Store) -> Result<()> {
    let country = country_for_search(args.country)?;
    let platform = args.platform.unwrap_or(Platform::Iphone);
    let result = store.search(&args.term, args.limit, &country, platform)?;
    print_value(json, &result, || print_apps(result.count, &result.results))
}

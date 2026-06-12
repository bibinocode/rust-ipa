use anyhow::Result;

use crate::{
    account::{load_account, save_account},
    appstore::Store,
    commands::AppSelector,
    output::print_value,
};

pub fn handle(selector: AppSelector, json: bool, store: &Store) -> Result<()> {
    let mut account = load_account()?;
    let app = store.resolve_app(&account, selector)?;
    let versions = store.list_versions(&mut account, &app)?;
    save_account(&account)?;
    print_value(json, &versions, || {
        println!("最新外部版本 ID：{}", versions.latest);
        println!("全部可见版本：");
        for item in &versions.all {
            println!("- {item}");
        }
    })
}

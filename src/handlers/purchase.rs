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
    store.purchase(&mut account, &app)?;
    save_account(&account)?;
    print_value(
        json,
        &serde_json::json!({"success": true, "app_id": app.id}),
        || println!("许可证获取成功：{} ({})", app.name_or_id(), app.id),
    )
}

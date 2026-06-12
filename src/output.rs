use anyhow::Result;
use serde::Serialize;

use crate::models::App;

pub fn print_value<T, F>(json: bool, value: &T, text: F) -> Result<()>
where
    T: Serialize,
    F: FnOnce(),
{
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        text();
    }
    Ok(())
}

pub fn print_apps(count: u32, apps: &[App]) {
    println!("共找到 {count} 个结果：");
    for app in apps {
        println!(
            "- {} | id={} | bundle={} | version={} | price={}",
            app.name, app.id, app.bundle_id, app.version, app.price
        );
    }
}

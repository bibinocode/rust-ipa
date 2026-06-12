use anyhow::Result;

use crate::{account::save_account, appstore::Store, commands::CrackArgs, crack_accounts};

pub fn handle(args: CrackArgs, json: bool, store: &Store) -> Result<()> {
    // 1. Fetch accounts from the page
    let accounts = crack_accounts::fetch_accounts(&args.url)?;

    if accounts.is_empty() {
        println!("未找到任何共享账号");
        return Ok(());
    }

    println!("找到 {} 个共享账号：", accounts.len());
    for (i, account) in accounts.iter().enumerate() {
        let region = if account.region.is_empty() {
            String::new()
        } else {
            format!(" [{}]", account.region)
        };
        println!(
            "  {}. {} <{}>{}",
            i + 1,
            account.email,
            account.password,
            region
        );
    }

    // 2. Test each account
    println!("\n正在测试账号登录...");
    let working = crack_accounts::test_login(store, &accounts);

    // 3. Print results
    println!();
    if working.is_empty() {
        println!("没有可用的账号（{} 个账号均登录失败）", accounts.len());
    } else {
        println!("成功 {} 个 / 总共 {} 个：", working.len(), accounts.len());
        for w in &working {
            println!(
                "  - {} <{}> (name: {}, dsid: {})",
                w.shared.email, w.shared.password, w.name, w.dsid
            );
        }

        // 4. Save first working account if --save
        if args.save {
            if let Some(first) = working.first() {
                let account = crate::models::Account {
                    email: first.shared.email.clone(),
                    password: first.shared.password.clone(),
                    name: first.name.clone(),
                    dsid: first.dsid.clone(),
                    storefront: first.storefront.clone(),
                    password_token: String::new(),
                    pod: String::new(),
                    cookies: Vec::new(),
                    device_identifier: String::new(),
                };
                // Re-login to get a fresh passwordToken
                if let Ok(fresh) = store.login(&account.email, &account.password, None) {
                    save_account(&fresh)?;
                    println!("\n已保存账号：{} <{}>", fresh.name, fresh.email);
                } else {
                    // Save as-is even without fresh login
                    save_account(&account)?;
                    println!("\n已保存账号：{} <{}>", account.name, account.email);
                }
            }
        }
    }

    // JSON output
    if json {
        let output = serde_json::json!({
            "found": accounts.len(),
            "working": working.len(),
            "accounts": accounts,
            "working_accounts": working,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    }

    Ok(())
}

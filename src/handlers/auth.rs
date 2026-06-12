use anyhow::Result;

use crate::{
    account::{load_account, remove_account, save_account},
    appstore::Store,
    commands::{AuthCommand, AuthSubcommand},
    output::print_value,
};

pub fn handle(args: AuthCommand, json: bool, store: &Store) -> Result<()> {
    match args.command {
        AuthSubcommand::Login(args) => {
            let password = match args.password {
                Some(value) => value,
                None => rpassword::prompt_password("请输入 Apple ID 密码: ")?,
            };
            let account = store.login(&args.email, &password, args.auth_code.as_deref())?;
            save_account(&account)?;
            print_value(
                json,
                &serde_json::json!({"success": true, "name": account.name, "email": account.email}),
                || println!("登录成功：{} <{}>", account.name, account.email),
            )
        }
        AuthSubcommand::Info => {
            let account = load_account()?;
            print_value(json, &account, || {
                println!("当前账号：{} <{}>", account.name, account.email)
            })
        }
        AuthSubcommand::Revoke => {
            remove_account()?;
            print_value(json, &serde_json::json!({"success": true}), || {
                println!("已清除本地账号信息")
            })
        }
    }
}

use anyhow::Result;

use crate::{
    account::{load_account, save_account},
    appstore::Store,
    commands::DownloadArgs,
    output::print_value,
};

pub fn handle(args: DownloadArgs, json: bool, store: &Store) -> Result<()> {
    let mut account = load_account()?;
    let app = store.resolve_app(&account, args.selector.clone())?;
    let info = match store.download(
        &mut account,
        &app,
        args.output.as_deref(),
        args.external_version_id.as_deref(),
        args.selector.platform,
    ) {
        Err(err) if token_refresh_required(&err) => {
            let refreshed = store.login(&account.email, &account.password, None)?;
            save_account(&refreshed)?;
            account = refreshed;
            store.download(
                &mut account,
                &app,
                args.output.as_deref(),
                args.external_version_id.as_deref(),
                args.selector.platform,
            )?
        }
        Err(err) if args.purchase && err.to_string().contains("缺少许可证") => {
            store.purchase(&mut account, &app)?;
            store.download(
                &mut account,
                &app,
                args.output.as_deref(),
                args.external_version_id.as_deref(),
                args.selector.platform,
            )?
        }
        other => other?,
    };

    save_account(&account)?;
    store.replicate_sinf(&info.destination, &info.sinfs)?;
    print_value(
        json,
        &serde_json::json!({"success": true, "output": info.destination}),
        || println!("下载完成：{}", info.destination.display()),
    )
}

fn token_refresh_required(err: &anyhow::Error) -> bool {
    let text = err.to_string();
    text.contains("登录凭据已过期")
}

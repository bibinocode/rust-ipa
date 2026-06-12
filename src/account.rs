use std::{fs, path::PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::{models::Account, storefront::country_from_storefront};

pub fn save_account(account: &Account) -> Result<()> {
    fs::write(account_path()?, serde_json::to_vec_pretty(account)?).context("保存账号信息失败")
}

pub fn load_account() -> Result<Account> {
    let path = account_path()?;
    let data = fs::read(&path)
        .with_context(|| format!("没有找到账号信息，请先运行 auth login：{}", path.display()))?;
    serde_json::from_slice(&data).context("账号信息文件解析失败")
}

pub fn remove_account() -> Result<()> {
    let path = account_path()?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn country_for_search(country: Option<String>) -> Result<String> {
    if let Some(country) = country {
        return Ok(country.to_uppercase());
    }
    if let Ok(account) = load_account() {
        if let Some(country) = country_from_storefront(&account.storefront) {
            return Ok(country.to_owned());
        }
    }
    Ok("CN".to_owned())
}

fn account_path() -> Result<PathBuf> {
    let dir = dirs::config_dir()
        .ok_or_else(|| anyhow!("无法定位用户配置目录"))?
        .join("rust-ipa");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("account.json"))
}

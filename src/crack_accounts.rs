use anyhow::{Context, Result};
use base64::Engine;
use regex::Regex;
use reqwest::blocking::Client;
use serde::Serialize;

use crate::appstore::Store;

#[derive(Debug, Clone, Serialize)]
pub struct SharedAccount {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub updated: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkingAccount {
    #[serde(flatten)]
    pub shared: SharedAccount,
    pub name: String,
    pub dsid: String,
    pub storefront: String,
}

#[derive(Debug, Clone)]
pub struct CrackResult {
    pub accounts: Vec<SharedAccount>,
    pub working: Vec<WorkingAccount>,
}

/// Decode a CloudFlare XOR-obfuscated email address.
fn decode_cf_email(encoded: &str) -> Result<String> {
    let bytes = hex_decode(encoded).context("CloudFlare email hex 解码失败")?;
    if bytes.is_empty() {
        return Ok(String::new());
    }
    let key = bytes[0];
    Ok(bytes[1..].iter().map(|b| (b ^ key) as char).collect())
}

/// Decode a hex string into bytes.
fn hex_decode(s: &str) -> Result<Vec<u8>> {
    if s.len() % 2 != 0 {
        anyhow::bail!("无效的 hex 字符串长度");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).context("hex 解码失败"))
        .collect()
}

/// Try to base64 decode a password string. Returns decoded value if
/// successful and all printable ASCII; otherwise returns the original.
fn try_decode_password(raw: &str) -> Option<String> {
    let decoded = base64::engine::general_purpose::STANDARD.decode(raw).ok()?;
    let s = String::from_utf8(decoded).ok()?;
    if s.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
        Some(s)
    } else {
        None
    }
}

/// Fetch shared accounts from the target page.
pub fn fetch_accounts(url: &str) -> Result<Vec<SharedAccount>> {
    let client = Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .build()
        .context("创建 HTTP 客户端失败")?;

    let html = client
        .get(url)
        .send()
        .context("获取页面失败")?
        .error_for_status()
        .context("页面返回错误状态")?
        .text()
        .context("读取页面内容失败")?;

    // Extract CloudFlare-obfuscated emails
    let cf_re = Regex::new(r#"data-cfemail="([a-f0-9]+)""#).unwrap();
    let emails: Vec<String> = cf_re
        .captures_iter(&html)
        .filter_map(|cap| cap.get(1))
        .filter_map(|m| decode_cf_email(m.as_str()).ok())
        .collect();

    // Extract passwords from copy('...') onclick handlers
    let pw_re = Regex::new(r"copy\('([^']+)'\)").unwrap();
    let passwords: Vec<String> = pw_re
        .captures_iter(&html)
        .filter_map(|cap| cap.get(1))
        .map(|m| m.as_str().to_owned())
        .collect();

    // Extract region markers like 【美国】, 【香港】 etc.
    let region_re = Regex::new(r"【([^】]+)】").unwrap();
    let regions: Vec<String> = region_re
        .captures_iter(&html)
        .filter_map(|cap| cap.get(1))
        .map(|m| m.as_str().to_owned())
        .collect();

    // Zip emails and passwords (they appear in order)
    let accounts: Vec<SharedAccount> = emails
        .into_iter()
        .zip(passwords)
        .enumerate()
        .map(|(i, (email, password))| SharedAccount {
            email,
            password,
            region: regions.get(i).cloned().unwrap_or_default(),
            updated: String::new(),
        })
        .collect();

    Ok(accounts)
}

/// Test login for each account. Returns the list of successfully logged-in accounts.
pub fn test_login(store: &Store, accounts: &[SharedAccount]) -> Vec<WorkingAccount> {
    let mut working = Vec::new();

    for account in accounts {
        // Try raw password first
        let mut success = false;
        match store.login(&account.email, &account.password, None) {
            Ok(acc) => {
                working.push(WorkingAccount {
                    shared: account.clone(),
                    name: acc.name,
                    dsid: acc.dsid,
                    storefront: acc.storefront,
                });
                success = true;
            }
            Err(err) => {
                eprintln!(
                    "[crack] {} 原始密码登录失败: {err}",
                    account.email
                );
            }
        }

        // If raw password failed, try base64-decoded version
        if !success && let Some(decoded_pw) = try_decode_password(&account.password) && decoded_pw != account.password {
            match store.login(&account.email, &decoded_pw, None) {
                Ok(acc) => {
                    working.push(WorkingAccount {
                        shared: SharedAccount {
                            password: decoded_pw,
                            ..account.clone()
                        },
                        name: acc.name,
                        dsid: acc.dsid,
                        storefront: acc.storefront,
                    });
                }
                Err(err) => {
                    eprintln!(
                        "[crack] {} Base64 解码密码登录失败: {err}",
                        account.email
                    );
                }
            }
        }
    }

    working
}

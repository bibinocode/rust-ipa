use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use indicatif::{ProgressBar, ProgressStyle};
use plist::Value;
use reqwest::{
    Url,
    blocking::{Client, Response},
    header::{CONTENT_TYPE, HeaderMap, HeaderValue, LOCATION, SET_COOKIE},
    StatusCode,
    redirect::Policy,
};

use crate::{
    commands::AppSelector,
    ipa,
    models::{Account, App, Cookie, DownloadInfo, Platform, SearchResponse, VersionList},
    plist_util::{
        dict_at, first_song, header_string, plist_dict, plist_string, response_to_plist,
        value_to_string,
    },
    storefront::country_from_storefront,
};

const ITUNES_DOMAIN: &str = "itunes.apple.com";
const INIT_DOMAIN: &str = "init.itunes.apple.com";
const BUY_DOMAIN: &str = "buy.itunes.apple.com";
const BAG_PATH: &str = "/bag.xml";
const NATIVE_AUTH_FAST_PATH: &str = "/auth/v1/native/fast/";
const PURCHASE_PATH: &str = "/WebObjects/MZFinance.woa/wa/buyProduct";
const VOLUME_STORE_DOWNLOAD_PATH: &str = "/WebObjects/MZFinance.woa/wa/volumeStoreDownloadProduct";
const REDOWNLOAD_PATH: &str = "/r/redownload";
const RETRYABLE_DOWNLOAD_FAILURE: &str = "5002";
const DEFAULT_USER_AGENT: &str =
    "Configurator/2.17 (Macintosh; OS X 15.2; 24C5089c) AppleWebKit/0620.1.16.11.6";

#[derive(Debug)]
pub struct Store {
    client: Client,
    verbose: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

impl Store {
    pub fn new(verbose: bool) -> Result<Self> {
        let client = Client::builder()
            .cookie_store(true)
            .user_agent(DEFAULT_USER_AGENT)
            .timeout(Duration::from_secs(120))
            .redirect(Policy::none())
            .build()
            .context("创建 HTTP 客户端失败")?;

        Ok(Self { client, verbose })
    }

    pub fn login(&self, email: &str, password: &str, auth_code: Option<&str>) -> Result<Account> {
        let endpoint = self.bag_auth_endpoint()?;
        let guid = machine_guid();
        let mut url = endpoint;
        let auth_suffix = auth_code.unwrap_or("").replace(' ', "");

        // Apple 登录端点可能返回 302，ipatool 会带着新地址重试；这里保持同样策略。
        for attempt in 1..=4 {
            let body = plist_dict([
                ("appleId", Value::String(email.to_owned())),
                (
                    "attempt",
                    Value::String(if auth_code.is_some() { "2" } else { "4" }.to_owned()),
                ),
                ("guid", Value::String(guid.clone())),
                (
                    "password",
                    Value::String(format!("{password}{auth_suffix}")),
                ),
                ("rmp", Value::String("0".to_owned())),
                ("why", Value::String("signIn".to_owned())),
            ]);
            let response = self
                .post_plist(&url, HeaderMap::new(), &Value::Dictionary(body))
                .with_context(|| "登录请求失败")?;

            if response.status().is_redirection() {
                url = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| anyhow!("登录重定向缺少 Location 响应头"))?
                    .to_owned();
                continue;
            }

            let storefront = header_string(response.headers(), "X-Set-Apple-Store-Front");
            let pod = header_string(response.headers(), "pod").unwrap_or_default();
            let cookies = extract_cookies(response.headers());
            let data = response_to_plist(response)?;

            if plist_string(&data, &["failureType"]).as_deref() == Some("-5000") && attempt == 1 {
                continue;
            }

            if let Some(message) = plist_string(&data, &["customerMessage"]) {
                if message == "MZFinance.BadLogin.Configurator_message" && auth_code.is_none() {
                    bail!("需要双重认证验证码，请重新运行并添加 --auth-code");
                }
                bail!("登录失败：{message}");
            }

            let password_token = plist_string(&data, &["passwordToken"])
                .ok_or_else(|| anyhow!("登录失败：响应中没有 passwordToken"))?;
            let dsid = plist_string(&data, &["dsPersonId"])
                .ok_or_else(|| anyhow!("登录失败：响应中没有 dsPersonId"))?;
            let account_email =
                plist_string(&data, &["accountInfo", "appleId"]).unwrap_or_else(|| email.into());
            let first =
                plist_string(&data, &["accountInfo", "address", "firstName"]).unwrap_or_default();
            let last =
                plist_string(&data, &["accountInfo", "address", "lastName"]).unwrap_or_default();
            let name = format!("{first} {last}").trim().to_owned();

            return Ok(Account {
                email: account_email,
                password_token,
                dsid,
                name,
                storefront: storefront.unwrap_or_else(|| "143465-19,29".to_owned()),
                password: password.to_owned(),
                pod,
                cookies,
                device_identifier: guid,
            });
        }

        bail!("登录失败：重试次数过多")
    }

    pub fn search(
        &self,
        term: &str,
        limit: u32,
        country: &str,
        platform: Platform,
    ) -> Result<SearchResponse> {
        let url = format!(
            "https://{ITUNES_DOMAIN}/search?entity={}&limit={limit}&media=software&term={}&country={}",
            platform.search_entity(),
            urlencoding::encode(term),
            urlencoding::encode(country),
        );
        self.log(&format!("GET {url}"));
        self.client
            .get(url)
            .send()
            .context("搜索请求失败")?
            .error_for_status()
            .context("搜索接口返回错误")?
            .json()
            .context("解析搜索结果失败")
    }

    pub fn resolve_app(&self, account: &Account, selector: AppSelector) -> Result<App> {
        if let Some(bundle_id) = selector.bundle_identifier {
            return self.lookup(
                account,
                &bundle_id,
                selector.platform.unwrap_or(Platform::Iphone),
            );
        }
        let id = selector
            .app_id
            .ok_or_else(|| anyhow!("必须提供 --app-id 或 --bundle-identifier"))?;
        Ok(App {
            id,
            ..Default::default()
        })
    }

    pub fn purchase(&self, account: &mut Account, app: &App) -> Result<()> {
        if app.price > 0.0 {
            bail!("出于安全考虑，不支持购买付费应用");
        }
        let mut headers = auth_headers(account);
        headers.insert(
            "X-Apple-Store-Front",
            HeaderValue::from_str(&account.storefront)?,
        );
        headers.insert("X-Token", HeaderValue::from_str(&account.password_token)?);

        let payload = plist_dict([
            ("appExtVrsId", Value::String("0".to_owned())),
            (
                "hasAskedToFulfillPreorder",
                Value::String("true".to_owned()),
            ),
            ("buyWithoutAuthorization", Value::String("true".to_owned())),
            ("hasDoneAgeCheck", Value::String("true".to_owned())),
            ("guid", Value::String(machine_guid())),
            ("needDiv", Value::String("0".to_owned())),
            ("origPage", Value::String(format!("Software-{}", app.id))),
            ("origPageLocation", Value::String("Buy".to_owned())),
            ("price", Value::String("0".to_owned())),
            ("pricingParameters", Value::String("STDQ".to_owned())),
            ("productType", Value::String("C".to_owned())),
            ("salableAdamId", Value::Integer(app.id.into())),
        ]);
        let url = format!(
            "https://{}{}{}",
            pod_prefix(account),
            BUY_DOMAIN,
            PURCHASE_PATH
        );
        let response = self.post_plist_with_account(&url, headers, &Value::Dictionary(payload), account)?;
        let data = response_to_plist(response)?;
        if plist_string(&data, &["failureType"]).as_deref() == Some("5002") {
            return Ok(());
        }
        if let Some(message) = plist_string(&data, &["customerMessage"]) {
            bail!("获取许可证失败：{message}");
        }
        if plist_string(&data, &["jingleDocType"]).as_deref() != Some("purchaseSuccess") {
            bail!("获取许可证失败：App Store 未返回 purchaseSuccess");
        }
        Ok(())
    }

    pub fn list_versions(&self, account: &mut Account, app: &App) -> Result<VersionList> {
        let data = self.download_plist(account, app, None)?;
        report_download_error(&data)?;
        let item = first_song(&data)?;
        let metadata = dict_at(item, "metadata")?;
        let latest = value_to_string(
            metadata
                .get("softwareVersionExternalIdentifier")
                .ok_or_else(|| anyhow!("响应中没有最新外部版本 ID"))?,
        );
        let all = metadata
            .get("softwareVersionExternalIdentifiers")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("响应中没有版本列表"))?
            .iter()
            .map(value_to_string)
            .collect();

        Ok(VersionList { latest, all })
    }

    pub fn download(
        &self,
        account: &mut Account,
        app: &App,
        output: Option<&Path>,
        external_version_id: Option<&str>,
        platform: Option<Platform>,
    ) -> Result<DownloadInfo> {
        self.download_inner(account, app, output, external_version_id, platform, None)
    }

    pub fn download_with_progress<F>(
        &self,
        account: &mut Account,
        app: &App,
        output: Option<&Path>,
        external_version_id: Option<&str>,
        platform: Option<Platform>,
        mut on_progress: F,
    ) -> Result<DownloadInfo>
    where
        F: FnMut(DownloadProgress),
    {
        self.download_inner(
            account,
            app,
            output,
            external_version_id,
            platform,
            Some(&mut on_progress),
        )
    }

    fn download_inner(
        &self,
        account: &mut Account,
        app: &App,
        output: Option<&Path>,
        external_version_id: Option<&str>,
        platform: Option<Platform>,
        on_progress: Option<&mut dyn FnMut(DownloadProgress)>,
    ) -> Result<DownloadInfo> {
        let data = self.download_plist(account, app, external_version_id)?;
        report_download_error(&data)?;
        let item = first_song(&data)?;

        let ipa_url = item
            .get("URL")
            .and_then(Value::as_string)
            .ok_or_else(|| anyhow!("下载响应中没有 IPA 地址"))?;
        let metadata = dict_at(item, "metadata")?;
        let version = metadata
            .get("bundleShortVersionString")
            .map(value_to_string)
            .unwrap_or_else(|| "unknown".to_owned());
        let destination = ipa::resolve_output_path(app, &version, output)?;
        let tmp_path = destination.with_extension("ipa.tmp");
        self.download_file(ipa_url, &tmp_path, on_progress)?;
        ipa::patch_ipa(&tmp_path, &destination, metadata, account)?;
        fs::remove_file(&tmp_path).ok();

        if platform == Some(Platform::Appletv) {
            ipa::validate_appletv_package(&destination)?;
        }

        let sinfs = item
            .get("sinfs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(DownloadInfo { destination, sinfs })
    }

    pub fn replicate_sinf(&self, path: &Path, sinfs: &[Value]) -> Result<()> {
        if sinfs.is_empty() {
            self.log("下载响应中没有 sinf 数据，跳过授权文件补写");
        }
        ipa::replicate_sinf(path, sinfs)
    }

    fn bag_auth_endpoint(&self) -> Result<String> {
        let fallback = format!("https://auth.itunes.apple.com{NATIVE_AUTH_FAST_PATH}");
        let plist = match self.fetch_bag_plist() {
            Ok(plist) => plist,
            Err(err) => {
                self.log(&format!(
                    "bag.xml 无法解析（{err}），回退到新登录端点 {fallback}"
                ));
                return Ok(fallback);
            }
        };

        let endpoint = plist_string(&plist, &["urlBag", "authenticateAccount"])
            .unwrap_or_else(|| fallback.clone());
        Ok(normalize_auth_endpoint(&endpoint))
    }

    fn fetch_bag_plist(&self) -> Result<Value> {
        let url = format!("https://{INIT_DOMAIN}{BAG_PATH}?guid={}", machine_guid());
        self.log(&format!("GET {url}"));
        let response = self
            .client
            .get(url)
            .header("Accept", "application/xml")
            .send()
            .context("获取 bag.xml 失败")?;
        if response.status() == StatusCode::FORBIDDEN {
            bail!("bag.xml 返回 403");
        }
        response_to_plist(response)
    }

    fn lookup(&self, account: &Account, bundle_id: &str, platform: Platform) -> Result<App> {
        let country = country_from_storefront(&account.storefront).unwrap_or("CN");
        let url = format!(
            "https://{ITUNES_DOMAIN}/lookup?entity={}&limit=1&media=software&bundleId={}&country={country}",
            platform.lookup_entity(),
            urlencoding::encode(bundle_id),
        );
        self.log(&format!("GET {url}"));
        let response: SearchResponse = self
            .client
            .get(url)
            .send()
            .context("应用查询请求失败")?
            .error_for_status()
            .context("应用查询接口返回错误")?
            .json()
            .context("解析应用查询结果失败")?;
        response
            .results
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("没有找到 bundle id 为 {bundle_id} 的应用"))
    }

    fn download_plist(
        &self,
        account: &mut Account,
        app: &App,
        external_version_id: Option<&str>,
    ) -> Result<Value> {
        let guid = account_device_identifier(account);
        let mut payload = plist_dict([
            ("creditDisplay", Value::String(String::new())),
            ("guid", Value::String(guid.clone())),
            ("salableAdamId", Value::Integer(app.id.into())),
        ]);
        if let Some(version) = external_version_id {
            payload.insert(
                "externalVersionId".to_owned(),
                Value::String(version.to_owned()),
            );
        }

        let volume_store_url = format!(
            "https://{}{}{}?guid={}",
            pod_prefix(account),
            BUY_DOMAIN,
            VOLUME_STORE_DOWNLOAD_PATH,
            guid
        );
        let data = response_to_plist(self.post_plist_with_account(
            &volume_store_url,
            auth_headers(account),
            &Value::Dictionary(payload.clone()),
            account,
        )?)?;

        if plist_string(&data, &["failureType"]).as_deref() != Some(RETRYABLE_DOWNLOAD_FAILURE) {
            return Ok(data);
        }

        self.log("volumeStoreDownloadProduct 返回 5002，回退到 redownload 端点");
        let mut redownload_payload = payload;
        if let Some(version) = external_version_id {
            redownload_payload.remove("externalVersionId");
            redownload_payload.insert("appExtVrsId".to_owned(), Value::String(version.to_owned()));
        }
        let redownload_url = format!(
            "https://downloaddispatch.itunes.apple.com{REDOWNLOAD_PATH}?guid={guid}"
        );
        response_to_plist(self.post_plist_with_account(
            &redownload_url,
            auth_headers(account),
            &Value::Dictionary(redownload_payload),
            account,
        )?)
    }

    fn download_file(
        &self,
        url: &str,
        path: &Path,
        mut on_progress: Option<&mut dyn FnMut(DownloadProgress)>,
    ) -> Result<()> {
        let existing = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let mut request = self.client.get(url);
        if existing > 0 {
            request = request.header("Range", format!("bytes={existing}-"));
        }
        let mut response = request.send().context("下载 IPA 失败")?;
        let total = response.content_length().map(|length| length + existing);
        let bar = if on_progress.is_none() {
            let bar = ProgressBar::new(total.unwrap_or(0));
            bar.set_style(
                ProgressStyle::with_template(
                    "{spinner:.green} {msg} [{bar:40.cyan/blue}] {bytes}/{total_bytes}",
                )
                .unwrap(),
            );
            bar.set_message("正在下载");
            bar.set_position(existing);
            Some(bar)
        } else {
            None
        };
        if let Some(callback) = on_progress.as_deref_mut() {
            callback(DownloadProgress {
                downloaded: existing,
                total,
            });
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .with_context(|| format!("打开临时文件失败：{}", path.display()))?;
        let mut buffer = [0_u8; 64 * 1024];
        let mut downloaded = existing;
        loop {
            let read = response.read(&mut buffer).context("读取下载数据失败")?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read]).context("写入 IPA 失败")?;
            downloaded += read as u64;
            if let Some(callback) = on_progress.as_deref_mut() {
                callback(DownloadProgress { downloaded, total });
            } else if let Some(bar) = &bar {
                bar.inc(read as u64);
            }
        }
        if let Some(bar) = bar {
            bar.finish_and_clear();
        }
        Ok(())
    }

    fn post_plist(&self, url: &str, headers: HeaderMap, body: &Value) -> Result<Response> {
        self.log(&format!("POST {url}"));
        let mut payload = Vec::new();
        body.to_writer_xml(&mut payload)
            .context("编码 plist 请求失败")?;
        let has_content_type = headers.contains_key(CONTENT_TYPE);
        let mut request = self.client.post(url).headers(headers);
        if !has_content_type {
            request = request.header(
                CONTENT_TYPE,
                HeaderValue::from_static("application/x-apple-plist"),
            );
        }
        let response = request
            .body(payload)
            .send()
            .context("发送 plist 请求失败")?;
        Ok(response)
    }

    fn post_plist_with_account(
        &self,
        url: &str,
        headers: HeaderMap,
        body: &Value,
        account: &mut Account,
    ) -> Result<Response> {
        let mut headers = headers;
        if let Some(cookie) = build_cookie_header(&account.cookies, url) {
            headers.insert("Cookie", HeaderValue::from_str(&cookie)?);
        }
        let response = self.post_plist(url, headers, body)?;
        merge_cookies(&mut account.cookies, extract_cookies(response.headers()));
        Ok(response)
    }

    fn log(&self, text: &str) {
        if self.verbose {
            eprintln!("[调试] {text}");
        }
    }
}

fn machine_guid() -> String {
    if let Ok(output) = std::process::Command::new("getmac").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for token in text.split_whitespace() {
                let mac = token.trim();
                if mac.len() == 17
                    && mac
                        .chars()
                        .all(|ch| ch.is_ascii_hexdigit() || ch == '-' || ch == ':')
                {
                    let compact = mac.replace(['-', ':'], "");
                    if compact.len() == 12 && compact.chars().all(|ch| ch.is_ascii_hexdigit()) {
                        return compact.to_uppercase();
                    }
                }
            }
        }
    }

    // Fallback: if the machine does not expose a MAC address, derive a stable value.
    let seed = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "rust-ipa".to_owned());
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in seed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:012X}")
}

fn auth_headers(account: &Account) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("iCloud-DSID", HeaderValue::from_str(&account.dsid).unwrap());
    headers.insert("X-Dsid", HeaderValue::from_str(&account.dsid).unwrap());
    headers
}

fn pod_prefix(account: &Account) -> String {
    if account.pod.is_empty() {
        String::new()
    } else {
        format!("p{}-", account.pod)
    }
}

fn account_device_identifier(account: &mut Account) -> String {
    if account.device_identifier.is_empty() {
        account.device_identifier = machine_guid();
    }
    account.device_identifier.clone()
}

fn extract_cookies(headers: &HeaderMap) -> Vec<Cookie> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(parse_set_cookie)
        .collect()
}

fn parse_set_cookie(header: &str) -> Option<Cookie> {
    let mut parts = header.split(';').map(str::trim);
    let name_value = parts.next()?;
    let eq = name_value.find('=')?;
    let name = name_value[..eq].trim();
    let value = name_value[eq + 1..].trim();
    if name.is_empty() || value.is_empty() {
        return None;
    }

    let mut cookie = Cookie {
        name: name.to_owned(),
        value: value.to_owned(),
        path: "/".to_owned(),
        domain: None,
        expires_at: None,
        http_only: false,
        secure: false,
    };

    for part in parts {
        let mut split = part.splitn(2, '=');
        let key = split.next().unwrap_or_default().trim().to_ascii_lowercase();
        let value = split.next().unwrap_or_default().trim();
        match key.as_str() {
            "path" => cookie.path = if value.is_empty() { "/" } else { value }.to_owned(),
            "domain" => cookie.domain = Some(value.trim_start_matches('.').to_ascii_lowercase()),
            "max-age" => {
                if let Ok(seconds) = value.parse::<f64>() {
                    cookie.expires_at = Some(unix_now_seconds() + seconds);
                }
            }
            "httponly" => cookie.http_only = true,
            "secure" => cookie.secure = true,
            _ => {}
        }
    }

    Some(cookie)
}

fn merge_cookies(existing: &mut Vec<Cookie>, incoming: Vec<Cookie>) {
    for cookie in incoming {
        if let Some(existing_cookie) = existing.iter_mut().find(|item| item.name == cookie.name) {
            *existing_cookie = cookie;
        } else {
            existing.push(cookie);
        }
    }
}

fn build_cookie_header(cookies: &[Cookie], url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let path = url.path();
    let now = unix_now_seconds();
    let values = cookies
        .iter()
        .filter(|cookie| !cookie.name.is_empty() && !cookie.value.is_empty())
        .filter(|cookie| {
            cookie
                .domain
                .as_ref()
                .map(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
                .unwrap_or(true)
        })
        .filter(|cookie| path_matches(&cookie.path, path))
        .filter(|cookie| cookie.expires_at.map(|expires| expires > now).unwrap_or(true))
        .filter(|cookie| !cookie.secure || url.scheme() == "https")
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect::<Vec<_>>();

    if values.is_empty() {
        None
    } else {
        Some(values.join("; "))
    }
}

fn path_matches(cookie_path: &str, request_path: &str) -> bool {
    if cookie_path == "/" || request_path == cookie_path {
        return true;
    }
    request_path.starts_with(cookie_path)
        && (cookie_path.ends_with('/')
            || request_path
                .as_bytes()
                .get(cookie_path.len())
                .is_some_and(|byte| *byte == b'/'))
}

fn unix_now_seconds() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

fn normalize_auth_endpoint(endpoint: &str) -> String {
    if endpoint.contains("/auth/v1/native/fast") {
        let trimmed = endpoint.trim_end_matches('/');
        return format!("{trimmed}/");
    }
    if let Some(prefix) = endpoint.strip_suffix("/auth/v1/native") {
        return format!("{prefix}{NATIVE_AUTH_FAST_PATH}");
    }
    endpoint.to_owned()
}

fn report_download_error(data: &Value) -> Result<()> {
    if let Some(failure) = plist_string(data, &["failureType"]) {
        match failure.as_str() {
            "9610" => bail!("缺少许可证，可追加 --purchase 获取免费应用许可证"),
            "2034" | "2042" | "1008" => bail!("登录凭据已过期，请重新登录"),
            _ => {
                if let Some(message) = plist_string(data, &["customerMessage"]) {
                    bail!("下载接口返回错误：{failure} ({message})");
                }
                bail!("下载接口返回错误：{failure}");
            }
        }
    }
    if let Some(message) = plist_string(data, &["customerMessage"]) {
        bail!("下载接口返回错误：{message}");
    }
    Ok(())
}

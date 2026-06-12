use std::io::Cursor;

use anyhow::{Context, Result, anyhow, bail};
use plist::{Dictionary, Value};
use reqwest::{
    Url,
    blocking::Response,
    header::{HeaderMap, HeaderName},
};

pub fn plist_dict<const N: usize>(items: [(&str, Value); N]) -> Dictionary {
    items
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

pub fn response_to_plist(response: Response) -> Result<Value> {
    let status = response.status();
    let url = response.url().clone();
    let headers = response.headers().clone();
    let bytes = response.bytes().context("读取响应失败")?;
    if !status.is_success() && !status.is_redirection() {
        bail!(
            "HTTP 请求失败：{}",
            response_debug_summary(status, &url, &headers, &bytes)
        );
    }
    let normalized = normalize_plist_body(&bytes);
    if normalized.is_empty() {
        bail!(
            "解析 plist 响应失败：{}",
            response_debug_summary(status, &url, &headers, &bytes)
        );
    }
    Value::from_reader_xml(normalized.as_slice())
        .or_else(|_| Value::from_reader(Cursor::new(normalized.as_slice())))
        .with_context(|| {
            format!(
                "解析 plist 响应失败：{}",
                response_debug_summary(status, &url, &headers, &bytes)
            )
        })
}

pub fn header_string(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
}

pub fn plist_string(root: &Value, path: &[&str]) -> Option<String> {
    let mut current = root;
    for key in path {
        current = current.as_dictionary()?.get(*key)?;
    }
    Some(value_to_string(current))
}

pub fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(v) => v.clone(),
        Value::Integer(v) => v.to_string(),
        Value::Real(v) => v.to_string(),
        Value::Boolean(v) => v.to_string(),
        _ => format!("{value:?}"),
    }
}

pub fn first_song(root: &Value) -> Result<&Dictionary> {
    root.as_dictionary()
        .and_then(|dict| dict.get("songList"))
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(Value::as_dictionary)
        .ok_or_else(|| anyhow!("下载响应中没有 songList"))
}

pub fn dict_at<'a>(dict: &'a Dictionary, key: &str) -> Result<&'a Dictionary> {
    dict.get(key)
        .and_then(Value::as_dictionary)
        .ok_or_else(|| anyhow!("响应中缺少 {key} 字典"))
}

fn normalize_plist_body(body: &[u8]) -> Vec<u8> {
    // Strip UTF-8 BOM
    let body = if body.starts_with(b"\xef\xbb\xbf") {
        &body[3..]
    } else {
        body
    };

    let mut text = String::from_utf8_lossy(body).trim().to_owned();
    if text.is_empty() {
        return Vec::new();
    }

    // Strip any leading junk (e.g. non-XML noise before the opening tag).
    if let Some(lt) = text.find('<') {
        if lt > 0 {
            text = text[lt..].to_owned();
        }
    }

    // Apple may wrap the plist in a <Document> envelope.
    if let Some(inner) = extract_tag_inner(&text, "Document") {
        text = inner.trim().to_owned();
        // A <Document> may contain just the plist root; re-trim leading
        // non-tag bytes in case of whitespace / declarations.
        if let Some(lt) = text.find('<') {
            if lt > 0 {
                text = text[lt..].to_owned();
            }
        }
    }

    // Strip XML declaration and DOCTYPE that may precede the plist root.
    while text.starts_with("<?xml") || text.starts_with("<!DOCTYPE") {
        if let Some(end) = text.find('>') {
            text = text[end + 1..].trim().to_owned();
        } else {
            break;
        }
    }

    // Now pick the root element: <plist>, <dict>, or bare <key> fragments.
    if let Some(plist) = extract_tag_with_body(&text, "plist") {
        text = plist;
    } else if let Some(dict) = extract_tag_with_body(&text, "dict") {
        text = dict;
    } else if text.contains("<key>") {
        text = format!("<dict>{text}</dict>");
    }

    text.into_bytes()
}

fn extract_tag_inner(text: &str, tag: &str) -> Option<String> {
    let open_start = text.find(&format!("<{tag}"))?;
    let open_end = text[open_start..].find('>')? + open_start + 1;
    let close_start = text[open_end..].find(&format!("</{tag}>"))? + open_end;
    Some(text[open_end..close_start].to_owned())
}

fn extract_tag_with_body(text: &str, tag: &str) -> Option<String> {
    let open_start = text.find(&format!("<{tag}"))?;
    let close_end = text.find(&format!("</{tag}>"))? + tag.len() + 3;
    Some(text[open_start..close_end].trim().to_owned())
}

fn response_preview(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let preview = text
        .chars()
        .filter(|ch| !ch.is_control() || ch.is_whitespace())
        .take(240)
        .collect::<String>();
    format!(
        "响应前 {} 字符：{}",
        preview.chars().count(),
        preview.trim()
    )
}

fn response_debug_summary(status: reqwest::StatusCode, url: &Url, headers: &HeaderMap, body: &[u8]) -> String {
    let mut parts = vec![format!("status={status}"), format!("url={url}")];
    let header_dump = headers_debug_summary(headers);
    if !header_dump.is_empty() {
        parts.push(format!("headers=[{header_dump}]"));
    }
    parts.push(response_preview(body));
    parts.join(", ")
}

fn headers_debug_summary(headers: &HeaderMap) -> String {
    let interesting = [
        HeaderName::from_static("content-type"),
        HeaderName::from_static("content-length"),
        HeaderName::from_static("location"),
        HeaderName::from_static("server"),
        HeaderName::from_static("x-apple-request-uuid"),
        HeaderName::from_static("x-apple-jingle-correlation-key"),
        HeaderName::from_static("x-apple-orig-url"),
        HeaderName::from_static("x-apple-application-site"),
        HeaderName::from_static("x-set-apple-store-front"),
        HeaderName::from_static("pod"),
        HeaderName::from_static("set-cookie"),
    ];
    let mut parts = Vec::new();
    for name in interesting {
        for value in headers.get_all(&name) {
            let value = value.to_str().unwrap_or("<non-utf8>");
            parts.push(format!("{}={}", name.as_str(), value));
        }
    }
    parts.join("; ")
}

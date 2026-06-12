use std::path::PathBuf;

use clap::ValueEnum;
use plist::Value;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, Serialize, Deserialize, ValueEnum, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Iphone,
    Ipad,
    Appletv,
}

impl Platform {
    /// iTunes Search API 对不同平台使用不同 entity。
    pub fn search_entity(self) -> &'static str {
        match self {
            Self::Iphone => "software",
            Self::Ipad => "iPadSoftware",
            Self::Appletv => "software,tvSoftware",
        }
    }

    pub fn lookup_entity(self) -> &'static str {
        match self {
            Self::Iphone => "software",
            Self::Ipad => "iPadSoftware",
            Self::Appletv => "tvSoftware",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    #[serde(rename = "passwordToken")]
    pub password_token: String,
    #[serde(rename = "directoryServicesIdentifier")]
    pub dsid: String,
    pub name: String,
    #[serde(rename = "storeFront")]
    pub storefront: String,
    pub password: String,
    #[serde(default)]
    pub pod: String,
    #[serde(default)]
    pub cookies: Vec<Cookie>,
    #[serde(default, rename = "deviceIdentifier")]
    pub device_identifier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    #[serde(default = "default_cookie_path")]
    pub path: String,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default, rename = "expiresAt")]
    pub expires_at: Option<f64>,
    #[serde(default, rename = "httpOnly")]
    pub http_only: bool,
    #[serde(default)]
    pub secure: bool,
}

fn default_cookie_path() -> String {
    "/".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct App {
    #[serde(rename = "trackId", default)]
    pub id: u64,
    #[serde(rename = "bundleId", default)]
    pub bundle_id: String,
    #[serde(rename = "trackName", default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub price: f64,
    #[serde(rename = "artworkUrl100", default)]
    pub artwork_url: String,
    #[serde(rename = "sellerName", default)]
    pub seller_name: String,
    #[serde(rename = "primaryGenreName", default)]
    pub primary_genre: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "averageUserRating", default)]
    pub rating: f64,
    #[serde(rename = "userRatingCount", default)]
    pub rating_count: u64,
    #[serde(rename = "fileSizeBytes", default)]
    pub file_size_bytes: String,
}

impl App {
    pub fn name_or_id(&self) -> String {
        if self.name.is_empty() {
            self.id.to_string()
        } else {
            self.name.clone()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResponse {
    #[serde(rename = "resultCount")]
    pub count: u32,
    #[serde(default)]
    pub results: Vec<App>,
}

#[derive(Debug, Serialize)]
pub struct VersionList {
    pub latest: String,
    pub all: Vec<String>,
}

#[derive(Debug)]
pub struct DownloadInfo {
    pub destination: PathBuf,
    pub sinfs: Vec<Value>,
}

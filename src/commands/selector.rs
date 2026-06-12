use clap::Args;

use crate::models::Platform;

#[derive(Args, Debug, Clone)]
pub struct AppSelector {
    /// App Store 应用 ID
    #[arg(short = 'i', long)]
    pub app_id: Option<u64>,

    /// Bundle Identifier；设置后会先查找对应 App ID
    #[arg(short = 'b', long)]
    pub bundle_identifier: Option<String>,

    /// 平台：iphone、ipad 或 appletv
    #[arg(long, value_enum)]
    pub platform: Option<Platform>,
}

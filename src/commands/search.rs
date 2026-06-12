use clap::Args;

use crate::models::Platform;

#[derive(Args, Debug)]
pub struct SearchArgs {
    /// 搜索关键词
    pub term: String,

    /// 最多返回多少条结果
    #[arg(short, long, default_value_t = 5)]
    pub limit: u32,

    /// 搜索平台：iphone、ipad 或 appletv
    #[arg(long, value_enum)]
    pub platform: Option<Platform>,

    /// App Store 国家或地区代码；未登录时默认 CN，登录后默认账号所属地区
    #[arg(long)]
    pub country: Option<String>,
}

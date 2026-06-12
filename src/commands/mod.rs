mod auth;
mod crack;
mod download;
mod search;
mod selector;

use clap::{Parser, Subcommand};

pub use auth::{AuthCommand, AuthSubcommand};
pub use crack::CrackArgs;
pub use download::DownloadArgs;
pub use search::SearchArgs;
pub use selector::AppSelector;

/// 一个参考 ipatool 行为实现的 Rust IPA 下载工具。
///
/// 说明：App Store 私有接口可能随 Apple 调整而失效；本工具只面向你拥有授权的应用。
#[derive(Parser, Debug)]
#[command(name = "rust-ipa")]
#[command(version, about = "基于 Rust 的 App Store IPA 下载工具", long_about = None)]
pub struct Cli {
    /// 输出 JSON，便于脚本处理
    #[arg(long, global = true)]
    pub json: bool,

    /// 打印更详细的调试信息
    #[arg(long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// 启动图形界面
    Gui,
    /// 登录、查看或清除 App Store 账号
    Auth(AuthCommand),
    /// 搜索 App Store 应用
    Search(SearchArgs),
    /// 为免费应用获取许可证
    Purchase(AppSelector),
    /// 下载已授权的 IPA 包
    Download(DownloadArgs),
    /// 查询应用可下载的外部版本 ID 列表
    Versions(AppSelector),
    /// 自动获取共享账号并测试登录
    Crack(CrackArgs),
}

use std::path::PathBuf;

use clap::Args;

use super::AppSelector;

#[derive(Args, Debug)]
pub struct DownloadArgs {
    #[command(flatten)]
    pub selector: AppSelector,

    /// 输出文件或目录；不传时写入当前目录
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// 指定外部版本 ID；不传时下载最新版
    #[arg(long)]
    pub external_version_id: Option<String>,

    /// 如果缺少许可证，先尝试获取免费应用许可证
    #[arg(long)]
    pub purchase: bool,
}

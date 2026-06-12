use clap::Args;

#[derive(Args, Debug)]
pub struct CrackArgs {
    /// 自定义页面 URL（默认 tkbaohe.com）
    #[arg(long, default_value = "https://tkbaohe.com/Shadowrocket/")]
    pub url: String,
    /// 将成功的账号保存到本地
    #[arg(long)]
    pub save: bool,
}

use clap::{Args, Subcommand};

#[derive(Args, Debug)]
pub struct AuthCommand {
    #[command(subcommand)]
    pub command: AuthSubcommand,
}

#[derive(Subcommand, Debug)]
pub enum AuthSubcommand {
    /// 使用 Apple ID 登录
    Login(LoginArgs),
    /// 查看当前保存的账号信息
    Info,
    /// 删除本地保存的账号信息
    Revoke,
}

#[derive(Args, Debug)]
pub struct LoginArgs {
    /// Apple ID 邮箱
    #[arg(short, long)]
    pub email: String,

    /// Apple ID 密码；不传时会安全地从终端读取
    #[arg(short, long)]
    pub password: Option<String>,

    /// 双重认证验证码
    #[arg(long)]
    pub auth_code: Option<String>,
}

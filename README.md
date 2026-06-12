# Rust IPA

这是一个参考 `ipatool` 行为实现的 Rust 版 App Store IPA 工具。

> App Store 下载接口属于 Apple 私有接口，可能随时变化。请只下载你自己账号已授权的应用。

## 功能

- [x] 中文 CLI 帮助与中文代码注释
- [x] App Store 搜索应用
- [x] Apple ID 登录，支持双重认证验证码
- [x] 查看和清除本地账号信息
- [x] 为免费应用获取许可证
- [x] 查询可下载的外部版本 ID
- [x] 下载 IPA，并补写 `iTunesMetadata.plist` 与 `sinf` 授权数据

## 使用

```powershell
cargo run -- --help
```

启动 GPU 图形界面：

```powershell
cargo run -- gui
```

搜索应用：

```powershell
cargo run -- search wechat --limit 5 --country CN
```

登录：

```powershell
cargo run -- auth login --email you@example.com
```

如果 Apple 要求双重认证：

```powershell
cargo run -- auth login --email you@example.com --auth-code 123456
```

下载应用：

```powershell
cargo run -- download --app-id 414478124 --purchase --output .
```

也可以使用 Bundle Identifier：

```powershell
cargo run -- download --bundle-identifier com.tencent.xin --purchase --output .
```

查询版本：

```powershell
cargo run -- versions --app-id 414478124
```

输出 JSON：

```powershell
cargo run -- --json search wechat --limit 1 --country CN
```

## 本地账号文件

账号信息保存在系统用户配置目录的 `rust-ipa/account.json` 中。当前实现为了便于开发调试使用 JSON 保存，请保护好这份文件；后续可以替换为系统 keychain。

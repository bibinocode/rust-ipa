use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
};

use anyhow::{Result, anyhow};
use eframe::egui;
use reqwest::blocking::Client;

use crate::{
    account::{load_account, save_account},
    appstore::{DownloadProgress, Store},
    commands::AppSelector,
    crack_accounts::{self, CrackResult},
    models::{App, Platform},
    storefront::app_store_regions,
};

pub fn run() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rust IPA")
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([920.0, 620.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Rust IPA",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            setup_style(&cc.egui_ctx);
            Ok(Box::new(IpaGui::default()))
        }),
    )
    .map_err(|err| anyhow!("启动 GUI 失败：{err}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Account,
    Search,
    Download,
    Crack,
}

#[derive(Debug)]
enum UiMessage {
    AccountLoaded(Result<Option<String>, String>),
    Login(Result<String, String>),
    Search(Result<Vec<SearchItem>, String>),
    Purchase(Result<String, String>),
    Versions(Result<Vec<String>, String>),
    DownloadStage(&'static str),
    DownloadProgress(DownloadProgress),
    Download(Result<String, String>),
    Crack(Result<CrackResult, String>),
    CrackSave(Result<String, String>),
}

#[derive(Debug)]
struct SearchItem {
    app: App,
    icon: Option<egui::ColorImage>,
}

struct SearchResultRow {
    app: App,
    icon: Option<egui::TextureHandle>,
}

#[derive(Debug, Clone, Copy)]
struct DownloadProgressState {
    downloaded: u64,
    total: Option<u64>,
}

struct IpaGui {
    tab: Tab,
    busy: bool,
    receiver: Option<Receiver<UiMessage>>,
    status_text: String,
    account_status: String,
    email: String,
    password: String,
    auth_code: String,
    search_term: String,
    search_country: &'static str,
    search_limit: u32,
    search_platform: Platform,
    search_results: Vec<SearchResultRow>,
    selected_app: Option<App>,
    app_id: String,
    bundle_id: String,
    output_path: String,
    external_version_id: String,
    download_platform: Platform,
    acquire_license: bool,
    download_progress: Option<DownloadProgressState>,
    logs: Vec<String>,
    log_panel_expanded: bool,
    crack_url: String,
    crack_result: Option<CrackResult>,
}

impl Default for IpaGui {
    fn default() -> Self {
        Self {
            tab: Tab::Search,
            busy: false,
            receiver: None,
            status_text: "就绪".to_owned(),
            account_status: "正在检查账号...".to_owned(),
            email: String::new(),
            password: String::new(),
            auth_code: String::new(),
            search_term: String::new(),
            search_country: "CN",
            search_limit: 10,
            search_platform: Platform::Iphone,
            search_results: Vec::new(),
            selected_app: None,
            app_id: String::new(),
            bundle_id: String::new(),
            output_path: String::new(),
            external_version_id: String::new(),
            download_platform: Platform::Iphone,
            acquire_license: true,
            download_progress: None,
            logs: vec!["图形界面已启动，GPU 后端：wgpu".to_owned()],
            log_panel_expanded: true,
            crack_url: "https://tkbaohe.com/Shadowrocket/".to_owned(),
            crack_result: None,
        }
    }
}

impl eframe::App for IpaGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_messages(ctx);

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Rust IPA");
                ui.separator();
                self.tab_button(ui, Tab::Account, "账号");
                self.tab_button(ui, Tab::Search, "搜索");
                self.tab_button(ui, Tab::Download, "下载");
                self.tab_button(ui, Tab::Crack, "共享账号");
                ui.separator();
                ui.label(&self.status_text);
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Account => self.account_view(ui),
            Tab::Search => self.search_view(ui),
            Tab::Download => self.download_view(ui),
            Tab::Crack => self.crack_view(ui),
        });

        egui::TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .min_height(44.0)
            .default_height(if self.log_panel_expanded { 260.0 } else { 44.0 })
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("日志");
                    if self.log_panel_expanded {
                        if ui.button("收起").clicked() {
                            self.log_panel_expanded = false;
                        }
                    } else if ui.button("展开").clicked() {
                        self.log_panel_expanded = true;
                    }
                    ui.separator();
                    ui.label(format!("{} 条", self.logs.len()));
                    if ui.button("清空").clicked() {
                        self.logs.clear();
                    }
                });
                if self.log_panel_expanded {
                    ui.set_min_height(180.0);
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for line in &self.logs {
                                ui.label(line);
                            }
                        });
                } else if let Some(last) = self.logs.last() {
                    ui.label(last);
                }
            });
    }
}

impl IpaGui {
    fn tab_button(&mut self, ui: &mut egui::Ui, tab: Tab, text: &str) {
        if ui.selectable_label(self.tab == tab, text).clicked() {
            self.tab = tab;
            if tab == Tab::Account {
                self.refresh_account();
            }
        }
    }

    fn account_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("当前状态");
            ui.monospace(&self.account_status);
            if ui.button("刷新").clicked() {
                self.refresh_account();
            }
        });
        ui.separator();

        ui.label("Apple ID 邮箱");
        ui.text_edit_singleline(&mut self.email);
        ui.label("密码");
        ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
        ui.label("双重认证验证码");
        ui.text_edit_singleline(&mut self.auth_code);

        ui.add_space(8.0);
        if ui
            .add_enabled(!self.busy, egui::Button::new("登录并保存账号"))
            .clicked()
        {
            self.login();
        }
    }

    fn search_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("关键词");
            ui.text_edit_singleline(&mut self.search_term);
            region_combo(ui, "地区", &mut self.search_country);
            ui.add(egui::DragValue::new(&mut self.search_limit).range(1..=50));
            platform_combo(ui, "搜索平台", &mut self.search_platform);
            if ui
                .add_enabled(!self.busy, egui::Button::new("搜索"))
                .clicked()
            {
                self.search();
            }
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for index in 0..self.search_results.len() {
                let mut use_for_download = false;
                let app = self.search_results[index].app.clone();
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        if let Some(icon) = &self.search_results[index].icon {
                            ui.add(
                                egui::Image::new(icon).fit_to_exact_size(egui::vec2(72.0, 72.0)),
                            );
                        } else {
                            ui.allocate_ui(egui::vec2(72.0, 72.0), |ui| {
                                ui.centered_and_justified(|ui| {
                                    ui.label("无图标");
                                });
                            });
                        }

                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.heading(&app.name);
                                ui.label(format!("v{}", app.version));
                                if !app.primary_genre.is_empty() {
                                    ui.label(format!("分类：{}", app.primary_genre));
                                }
                            });
                            if !app.seller_name.is_empty() {
                                ui.label(format!("开发者：{}", app.seller_name));
                            }
                            ui.monospace(format!(
                                "App ID: {}    Bundle ID: {}",
                                app.id, app.bundle_id
                            ));
                            ui.label(format!(
                                "价格：{}    评分：{} ({})    大小：{}",
                                price_label(app.price),
                                rating_label(app.rating),
                                app.rating_count,
                                file_size_label(&app.file_size_bytes)
                            ));
                            if !app.description.is_empty() {
                                ui.label(short_description(&app.description));
                            }
                            if ui.button("用于下载").clicked() {
                                use_for_download = true;
                            }
                        });
                    });
                });
                ui.add_space(8.0);

                if use_for_download {
                    self.selected_app = Some(app.clone());
                    self.app_id = app.id.to_string();
                    self.bundle_id = app.bundle_id.clone();
                    self.tab = Tab::Download;
                    self.log(format!("已选择：{} ({})", app.name_or_id(), app.id));
                }
            }
        });
    }

    fn download_view(&mut self, ui: &mut egui::Ui) {
        if let Some(app) = &self.selected_app {
            ui.label(format!("已选应用：{} ({})", app.name_or_id(), app.id));
        }

        ui.label("App ID");
        ui.text_edit_singleline(&mut self.app_id);
        ui.label("Bundle Identifier");
        ui.text_edit_singleline(&mut self.bundle_id);
        ui.label("输出文件或目录");
        ui.text_edit_singleline(&mut self.output_path);
        ui.label("外部版本 ID");
        ui.text_edit_singleline(&mut self.external_version_id);
        platform_combo(ui, "下载平台", &mut self.download_platform);
        ui.checkbox(
            &mut self.acquire_license,
            "缺少许可证时自动获取免费应用许可证",
        );

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.busy, egui::Button::new("获取许可证"))
                .clicked()
            {
                self.purchase();
            }
            if ui
                .add_enabled(!self.busy, egui::Button::new("查询版本"))
                .clicked()
            {
                self.versions();
            }
            if ui
                .add_enabled(!self.busy, egui::Button::new("下载 IPA"))
                .clicked()
            {
                self.download();
            }
        });

        if let Some(progress) = self.download_progress {
            ui.add_space(12.0);
            ui.label("下载进度");
            match progress.total {
                Some(total) if total > 0 => {
                    let fraction = (progress.downloaded as f32 / total as f32).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .desired_width(f32::INFINITY)
                            .text(format!(
                                "{:.1}%  {} / {}",
                                fraction * 100.0,
                                bytes_label(progress.downloaded),
                                bytes_label(total)
                            )),
                    );
                }
                _ => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("已下载 {}", bytes_label(progress.downloaded)));
                    });
                }
            }
        }
    }

    fn refresh_account(&mut self) {
        self.spawn("读取账号信息", || {
            let label = match load_account() {
                Ok(account) => Some(format!("{} <{}>", account.name, account.email)),
                Err(_) => None,
            };
            UiMessage::AccountLoaded(Ok(label))
        });
    }

    fn login(&mut self) {
        let email = self.email.trim().to_owned();
        let password = self.password.clone();
        let auth_code = empty_to_none(self.auth_code.trim());
        self.spawn("登录账号", move || {
            UiMessage::Login(
                (|| {
                    let store = Store::new(false)?;
                    let account = store.login(&email, &password, auth_code.as_deref())?;
                    save_account(&account)?;
                    Ok(format!("{} <{}>", account.name, account.email))
                })()
                .map_err(to_text),
            )
        });
    }

    fn search(&mut self) {
        let term = self.search_term.trim().to_owned();
        let country = self.search_country.to_owned();
        let limit = self.search_limit;
        let platform = self.search_platform;
        self.spawn("搜索应用", move || {
            UiMessage::Search(
                (|| {
                    let store = Store::new(false)?;
                    let result = store.search(&term, limit, &country, platform)?;
                    Ok(load_search_items(result.results))
                })()
                .map_err(to_text),
            )
        });
    }

    fn purchase(&mut self) {
        let selector = self.selector_from_form();
        self.spawn("获取许可证", move || {
            UiMessage::Purchase(
                (|| {
                    let store = Store::new(false)?;
                    let mut account = load_account()?;
                    let app = store.resolve_app(&account, selector)?;
                    store.purchase(&mut account, &app)?;
                    save_account(&account)?;
                    Ok(format!("许可证获取成功：{}", app.name_or_id()))
                })()
                .map_err(to_text),
            )
        });
    }

    fn versions(&mut self) {
        let selector = self.selector_from_form();
        self.spawn("查询版本", move || {
            UiMessage::Versions(
                (|| {
                    let store = Store::new(false)?;
                    let mut account = load_account()?;
                    let app = store.resolve_app(&account, selector)?;
                    let versions = store.list_versions(&mut account, &app)?;
                    save_account(&account)?;
                    Ok(versions.all)
                })()
                .map_err(to_text),
            )
        });
    }

    fn download(&mut self) {
        if self.busy {
            return;
        }
        let selector = self.selector_from_form();
        let output = empty_to_none(self.output_path.trim()).map(PathBuf::from);
        let version = empty_to_none(self.external_version_id.trim());
        let acquire_license = self.acquire_license;
        self.download_progress = Some(DownloadProgressState {
            downloaded: 0,
            total: None,
        });
        self.busy = true;
        self.status_text = "正在准备下载...".to_owned();
        self.log("下载 IPA开始");
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        thread::spawn(move || {
            let result = (|| {
                let store = Store::new(false)?;
                let mut account = load_account()?;
                let app = store.resolve_app(&account, selector.clone())?;
                let progress_sender = sender.clone();
                let download_once = |account: &mut crate::models::Account| {
                    let progress_sender = progress_sender.clone();
                    let _ = progress_sender.send(UiMessage::DownloadStage("正在下载 IPA..."));
                    store.download_with_progress(
                        account,
                        &app,
                        output.as_deref(),
                        version.as_deref(),
                        selector.platform,
                        move |progress| {
                            let _ = progress_sender.send(UiMessage::DownloadProgress(progress));
                        },
                    )
                };
                let info = match download_once(&mut account) {
                    Err(err) if acquire_license && err.to_string().contains("缺少许可证") => {
                        let _ = sender.send(UiMessage::DownloadStage("正在获取许可证..."));
                        store.purchase(&mut account, &app)?;
                        download_once(&mut account)?
                    }
                    other => other?,
                };
                let _ = sender.send(UiMessage::DownloadStage("正在保存账号..."));
                save_account(&account)?;
                let _ = sender.send(UiMessage::DownloadStage("正在补写授权文件..."));
                store.replicate_sinf(&info.destination, &info.sinfs)?;
                Ok(format!("{}", info.destination.display()))
            })()
            .map_err(to_text);
            let _ = sender.send(UiMessage::Download(result));
        });
    }

    fn selector_from_form(&self) -> AppSelector {
        AppSelector {
            app_id: self.app_id.trim().parse().ok(),
            bundle_identifier: empty_to_none(self.bundle_id.trim()),
            platform: Some(self.download_platform),
        }
    }

    fn crack_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("页面 URL");
            ui.text_edit_singleline(&mut self.crack_url);
        });

        ui.add_space(8.0);
        if ui
            .add_enabled(!self.busy, egui::Button::new("获取并测试账号"))
            .clicked()
        {
            self.crack_run();
        }

        ui.separator();

        // Collect save clicks outside the closure to avoid borrow conflicts
        let mut save_target: Option<crack_accounts::WorkingAccount> = None;

        if let Some(result) = &self.crack_result {
            ui.heading(format!(
                "找到 {} 个共享账号，可用 {} 个",
                result.accounts.len(),
                result.working.len()
            ));

            // Pre-collect working emails for fast lookup
            let working_emails: std::collections::HashSet<&str> = result
                .working
                .iter()
                .map(|w| w.shared.email.as_str())
                .collect();

            egui::ScrollArea::vertical().show(ui, |ui| {
                for account in &result.accounts {
                    let is_working = working_emails.contains(account.email.as_str());
                    let status = if is_working { "✓" } else { "✗" };
                    let region = if account.region.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", account.region)
                    };
                    ui.label(format!(
                        "{status} {} <{}>{}",
                        account.email, account.password, region
                    ));
                }

                if !result.working.is_empty() {
                    ui.separator();
                    ui.heading("可用账号详情：");
                    for w in &result.working {
                        ui.label(format!(
                            "  {} (name: {}, dsid: {})",
                            w.shared.email, w.name, w.dsid
                        ));
                        if ui
                            .button(format!("保存 {} 到本地", w.shared.email))
                            .clicked()
                        {
                            save_target = Some(w.clone());
                        }
                    }
                }
            });
        }

        if let Some(w) = save_target {
            self.crack_save(w);
        }
    }

    fn crack_run(&mut self) {
        let url = self.crack_url.trim().to_owned();
        self.crack_result = None;
        self.spawn("获取共享账号", move || {
            UiMessage::Crack(
                (|| {
                    let store = Store::new(false)?;
                    let accounts = crack_accounts::fetch_accounts(&url)?;
                    let working = crack_accounts::test_login(&store, &accounts);
                    Ok(CrackResult { accounts, working })
                })()
                .map_err(to_text),
            )
        });
    }

    fn crack_save(&mut self, working: crack_accounts::WorkingAccount) {
        let email = working.shared.email.clone();
        let password = working.shared.password.clone();
        self.spawn("保存账号", move || {
            UiMessage::CrackSave(
                (|| {
                    let store = Store::new(false)?;
                    let account = store
                        .login(&email, &password, None)
                        .map_err(|e| anyhow::anyhow!("重新登录失败：{e}"))?;
                    save_account(&account)?;
                    Ok(format!("已保存：{} <{}>", account.name, account.email))
                })()
                .map_err(to_text),
            )
        });
    }

    fn spawn<F>(&mut self, name: &'static str, task: F)
    where
        F: FnOnce() -> UiMessage + Send + 'static,
    {
        if self.busy {
            return;
        }
        self.download_progress = None;
        self.busy = true;
        self.status_text = "处理中...".to_owned();
        self.log(format!("{name}开始"));
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        thread::spawn(move || {
            let _ = sender.send(task());
        });
    }

    fn poll_messages(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.receiver.take() else {
            return;
        };

        let mut finished = false;
        while let Ok(message) = receiver.try_recv() {
            if self.handle_message(ctx, message) {
                finished = true;
            }
        }

        if finished {
            self.busy = false;
            self.status_text = "就绪".to_owned();
        } else {
            self.receiver = Some(receiver);
            if self.busy {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    fn handle_message(&mut self, ctx: &egui::Context, message: UiMessage) -> bool {
        match message {
            UiMessage::DownloadStage(text) => {
                self.status_text = text.to_owned();
                self.log(text);
                false
            }
            UiMessage::DownloadProgress(progress) => {
                self.download_progress = Some(DownloadProgressState {
                    downloaded: progress.downloaded,
                    total: progress.total,
                });
                self.status_text = match progress.total {
                    Some(total) if progress.downloaded >= total => "正在封装 IPA...".to_owned(),
                    _ => "正在下载 IPA...".to_owned(),
                };
                false
            }
            UiMessage::AccountLoaded(Ok(Some(label))) => {
                self.account_status = label.clone();
                self.log(format!("已读取账号：{label}"));
                true
            }
            UiMessage::AccountLoaded(Ok(None)) => {
                self.account_status = "未登录".to_owned();
                self.log("当前没有保存账号");
                true
            }
            UiMessage::AccountLoaded(Err(err))
            | UiMessage::Login(Err(err))
            | UiMessage::Search(Err(err))
            | UiMessage::Purchase(Err(err))
            | UiMessage::Versions(Err(err))
            | UiMessage::Download(Err(err))
            | UiMessage::Crack(Err(err))
            | UiMessage::CrackSave(Err(err)) => {
                self.download_progress = None;
                self.status_text = "失败".to_owned();
                self.log(format!("失败：{err}"));
                true
            }
            UiMessage::Login(Ok(label)) => {
                self.account_status = label.clone();
                self.log(format!("登录成功：{label}"));
                true
            }
            UiMessage::Search(Ok(apps)) => {
                self.log(format!("搜索完成：{} 个结果", apps.len()));
                self.search_results = apps
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| SearchResultRow {
                        app: item.app,
                        icon: item.icon.map(|image| {
                            ctx.load_texture(
                                format!("app_icon_{index}"),
                                image,
                                egui::TextureOptions::LINEAR,
                            )
                        }),
                    })
                    .collect();
                true
            }
            UiMessage::Purchase(Ok(text)) => {
                self.log(text);
                true
            }
            UiMessage::Versions(Ok(items)) => {
                self.log(format!("查询到 {} 个版本", items.len()));
                for item in items.iter().take(30) {
                    self.log(format!("版本 ID：{item}"));
                }
                true
            }
            UiMessage::Download(Ok(path)) => {
                self.download_progress = None;
                 self.status_text = "就绪".to_owned();
                self.log(format!("下载完成：{path}"));
                true
            }
            UiMessage::Crack(Ok(result)) => {
                self.log(format!(
                    "获取完成：找到 {} 个账号，{} 个可用",
                    result.accounts.len(),
                    result.working.len()
                ));
                for w in &result.working {
                    self.log(format!(
                        "可用账号：{} <{}> (name: {})",
                        w.shared.email, w.shared.password, w.name
                    ));
                }
                self.crack_result = Some(result);
                true
            }
            UiMessage::CrackSave(Ok(msg)) => {
                self.log(msg);
                true
            }
        }
    }

    fn log(&mut self, text: impl Into<String>) {
        self.logs.push(text.into());
    }
}

fn platform_combo(ui: &mut egui::Ui, label: &str, platform: &mut Platform) {
    egui::ComboBox::from_label(label)
        .selected_text(platform_name(*platform))
        .show_ui(ui, |ui| {
            ui.selectable_value(platform, Platform::Iphone, "iPhone");
            ui.selectable_value(platform, Platform::Ipad, "iPad");
            ui.selectable_value(platform, Platform::Appletv, "Apple TV");
        });
}

fn region_combo(ui: &mut egui::Ui, label: &str, code: &mut &'static str) {
    egui::ComboBox::from_label(label)
        .selected_text(region_label(*code))
        .width(150.0)
        .show_ui(ui, |ui| {
            for region in app_store_regions() {
                ui.selectable_value(code, region.code, region_label(region.code));
            }
        });
}

fn region_label(code: &str) -> String {
    app_store_regions()
        .iter()
        .find(|region| region.code == code)
        .map(|region| format!("{} ({})", region.name, region.code))
        .unwrap_or_else(|| code.to_owned())
}

fn load_search_items(apps: Vec<App>) -> Vec<SearchItem> {
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .ok();

    apps.into_iter()
        .map(|app| {
            let icon = client
                .as_ref()
                .and_then(|client| load_icon(client, &app.artwork_url));
            SearchItem { app, icon }
        })
        .collect()
}

fn load_icon(client: &Client, url: &str) -> Option<egui::ColorImage> {
    if url.is_empty() {
        return None;
    }
    let bytes = client.get(url).send().ok()?.bytes().ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        image.as_raw(),
    ))
}

fn short_description(value: &str) -> String {
    let text = value.split_whitespace().collect::<Vec<_>>().join(" ");
    const MAX_CHARS: usize = 160;
    if text.chars().count() <= MAX_CHARS {
        return text;
    }
    let mut short = text.chars().take(MAX_CHARS).collect::<String>();
    short.push_str("...");
    short
}

fn price_label(price: f64) -> String {
    if price == 0.0 {
        "免费".to_owned()
    } else {
        format!("{price:.2}")
    }
}

fn rating_label(rating: f64) -> String {
    if rating <= 0.0 {
        "暂无".to_owned()
    } else {
        format!("{rating:.1}")
    }
}

fn file_size_label(value: &str) -> String {
    let Ok(bytes) = value.parse::<f64>() else {
        return "未知".to_owned();
    };
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else {
        format!("{:.1} MB", bytes / MB)
    }
}

fn bytes_label(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * KB;
    const GB: f64 = 1024.0 * MB;
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{bytes:.0} B")
    }
}

fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Iphone => "iPhone",
        Platform::Ipad => "iPad",
        Platform::Appletv => "Apple TV",
    }
}

fn empty_to_none(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

fn to_text(err: anyhow::Error) -> String {
    err.to_string()
}

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.visuals.widgets.active.corner_radius = 4.into();
    style.visuals.widgets.hovered.corner_radius = 4.into();
    style.visuals.widgets.inactive.corner_radius = 4.into();
    ctx.set_style(style);
}

fn setup_fonts(ctx: &egui::Context) {
    let Some((name, data)) = load_cjk_font() else {
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert(name.clone(), egui::FontData::from_owned(data).into());

    // 把中文字体放在最前面，避免 egui 默认字体找不到中文字符时渲染成方块。
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, name.clone());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .insert(0, name);

    ctx.set_fonts(fonts);
}

fn load_cjk_font() -> Option<(String, Vec<u8>)> {
    let candidates = [
        ("microsoft_yahei", "C:/Windows/Fonts/msyh.ttc"),
        ("simhei", "C:/Windows/Fonts/simhei.ttf"),
        ("dengxian", "C:/Windows/Fonts/Deng.ttf"),
        ("simsun", "C:/Windows/Fonts/simsun.ttc"),
        (
            "noto_cjk",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ),
        (
            "noto_cjk",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        ),
        ("pingfang", "/System/Library/Fonts/PingFang.ttc"),
    ];

    candidates.iter().find_map(|(name, path)| {
        fs::read(Path::new(path))
            .ok()
            .map(|data| ((*name).to_owned(), data))
    })
}

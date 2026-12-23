//! 界面应用状态、启动初始化与主事件循环；动作与后台事件处理见 `actions.rs`。

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate};
use eframe::egui::{self, Context};
use filepulse::config::Config;
use filepulse::logging::{load_day, DailyStats, LogRecord};
use filepulse::paths::AppPaths;
use filepulse::worker::{Command, WorkerHandle, WorkerStatus};

use super::widgets::{Alert, AlertKind};
use super::{about, header, logs, settings, theme, widgets};
use crate::tray::TrayHandle;

pub const MAX_UI_LOGS: usize = 2000;
pub(super) const AUTOSAVE_DELAY: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFilter {
    All,
    Copy,
    Scan,
    Error,
    System,
}

pub struct FilePulseApp {
    pub(crate) paths: AppPaths,
    pub(crate) worker: WorkerHandle,
    pub(crate) form: Config,
    pub(crate) saved_config: Config,
    /// 当前后台生效的设置；仅在运行时有值。
    pub(crate) running_config: Option<Config>,
    pub(crate) status: WorkerStatus,
    pub(crate) pause_requested: bool,
    /// 最新日志在前，最多保留 MAX_UI_LOGS 条；统计始终基于全天完整日志。
    pub(crate) records: VecDeque<LogRecord>,
    pub(crate) stats: DailyStats,
    pub(crate) total_today: usize,
    pub(crate) view_day: NaiveDate,
    pub(crate) filter: LogFilter,
    pub(crate) alert: Option<Alert>,
    pub(crate) last_edit_at: Option<Instant>,
    /// 应用 Logo 纹理（顶栏与关于窗口共用）。
    pub(crate) logo: egui::TextureHandle,
    /// 系统托盘句柄；托盘初始化失败时为 None。
    pub(crate) tray: Option<TrayHandle>,
    pub(crate) show_about: bool,
}

impl FilePulseApp {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: AppPaths) -> Self {
        theme::install(&cc.egui_ctx);
        let logo = theme::logo_texture(&cc.egui_ctx);
        let tray = TrayHandle::init(&cc.egui_ctx);
        let mut startup_alert: Option<Alert> = None;
        if let Err(err) = paths.ensure() {
            startup_alert = Some(Alert::new(
                AlertKind::Error,
                format!(
                    "无法创建数据目录 {}：{err}。设置与日志可能无法保存。",
                    paths.root().display()
                ),
                true,
            ));
        }
        let form = match Config::load(&paths.config_file()) {
            Ok(Some(cfg)) => cfg,
            Ok(None) => Config::default(),
            Err(err) => {
                if startup_alert.is_none() {
                    startup_alert = Some(Alert::new(
                        AlertKind::Warning,
                        format!("{err}。已加载默认设置，保存后将覆盖旧配置文件。"),
                        true,
                    ));
                }
                Config::default()
            }
        };
        let today = Local::now().date_naive();
        let (records, stats, total_today, view_alert) = load_initial(&paths, today);
        if startup_alert.is_none() {
            startup_alert = view_alert;
        }
        let saved_config = form.clone();
        let auto_start = form.auto_start;
        let mut app = Self {
            worker: WorkerHandle::spawn(paths.clone()),
            paths,
            form,
            saved_config,
            running_config: None,
            status: WorkerStatus::default(),
            pause_requested: false,
            records,
            stats,
            total_today,
            view_day: today,
            filter: LogFilter::All,
            alert: startup_alert,
            last_edit_at: None,
            logo,
            tray,
            show_about: false,
        };
        if auto_start {
            match app.form.resolve().map(|_| ()) {
                Ok(()) => {
                    if let Err(err) = app.save_form() {
                        app.set_alert(AlertKind::Error, err, true);
                    } else {
                        app.begin_start();
                    }
                }
                Err(err) if !app.form.source_dir.trim().is_empty() => {
                    app.set_alert(
                        AlertKind::Warning,
                        format!("自动开始监控失败：{err}。请修正设置后点击「开始监控」。"),
                        false,
                    );
                }
                Err(_) => {}
            }
        }
        app
    }

    /// 托盘交互：最小化后隐藏到右下角；处理「关于」与「退出程序」请求。
    fn handle_tray(&mut self, ctx: &Context) {
        let Some(tray) = self.tray.as_ref() else {
            return;
        };
        if tray.hide_if_minimized() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if tray.take_about() {
            self.show_about = true;
        }
        if tray.take_quit() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn load_initial(
    paths: &AppPaths,
    day: NaiveDate,
) -> (VecDeque<LogRecord>, DailyStats, usize, Option<Alert>) {
    let view = load_day(&paths.logs_dir(), day, Some(MAX_UI_LOGS));
    let alert = if let Some(err) = &view.read_error {
        Some(Alert::new(AlertKind::Error, err.clone(), true))
    } else if view.skipped_lines > 0 {
        Some(Alert::new(
            AlertKind::Warning,
            format!(
                "今日日志文件中有 {} 行损坏记录，已在统计中忽略。",
                view.skipped_lines
            ),
            false,
        ))
    } else {
        None
    };
    (
        view.records.into_iter().rev().collect(),
        view.stats,
        view.total_records,
        alert,
    )
}

impl eframe::App for FilePulseApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let form_before = self.form.clone();
        self.check_rollover();
        self.drain_events();
        self.handle_tray(ctx);

        egui::TopBottomPanel::top("app_header")
            .frame(
                egui::Frame::none()
                    .fill(theme::SURFACE)
                    .inner_margin(egui::Margin::symmetric(22.0, 0.0)),
            )
            .exact_height(74.0)
            .show(ctx, |ui| header::show(ui, self));
        egui::TopBottomPanel::top("app_header_line")
            .frame(egui::Frame::none().fill(theme::BORDER))
            .exact_height(1.0)
            .show(ctx, |_ui| {});

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(20.0, 16.0)),
            )
            .show(ctx, |ui| {
                if let Some(alert) = self.alert.clone() {
                    if widgets::alert_banner(ui, &alert) {
                        self.alert = None;
                    }
                    ui.add_space(12.0);
                }
                let full_height = ui.available_height();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(416.0, full_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("settings_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    settings::show(ui, self);
                                });
                        },
                    );
                    ui.add_space(8.0);
                    let right_width = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(right_width, full_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            logs::show(ui, self);
                        },
                    );
                });
            });

        about::show(ctx, self);

        if self.form != form_before {
            self.last_edit_at = Some(Instant::now());
            if self.alert.as_ref().is_some_and(|alert| !alert.sticky) {
                self.alert = None;
            }
        }
        self.autosave_if_stopped();
        #[cfg(feature = "uitest")]
        crate::uitest::tick(ctx);
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(tray) = self.tray.take() {
            tray.shutdown();
        }
        if !self.status.running
            && self.form != self.saved_config
            && self.form.validate_syntax().is_ok()
        {
            let _ = self.form.save(&self.paths.config_file());
        }
        let _ = self.worker.send(Command::Shutdown);
    }
}

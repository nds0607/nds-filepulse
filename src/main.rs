#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! 文件哨兵 FilePulse —— 纯 Rust 原生桌面应用入口。

mod tray;
#[cfg(feature = "uitest")]
mod uitest;
mod ui;

use std::path::PathBuf;

use eframe::egui;
use filepulse::paths::AppPaths;

fn main() -> eframe::Result<()> {
    let paths = AppPaths::discover(parse_data_dir_arg());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(tray::APP_TITLE)
            .with_inner_size(egui::vec2(1320.0, 860.0))
            .with_min_inner_size(egui::vec2(1120.0, 720.0))
            .with_icon(ui::theme::app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        tray::APP_TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(ui::app::FilePulseApp::new(cc, paths)))),
    )
}

/// 支持 `--data-dir <目录>` 或 `--data-dir=<目录>`，便于便携使用与自动化验证。
fn parse_data_dir_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            return args.next().filter(|v| !v.trim().is_empty()).map(PathBuf::from);
        }
        if let Some(value) = arg.strip_prefix("--data-dir=") {
            if !value.trim().is_empty() {
                return Some(PathBuf::from(value));
            }
        }
    }
    None
}

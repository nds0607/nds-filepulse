//! 顶部栏：品牌标识、运行状态胶囊、下次扫描倒计时与主控按钮。

use eframe::egui::{
    self, Align, Align2, Color32, Layout, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2,
};

use super::app::FilePulseApp;
use super::theme::*;
use super::widgets::{button, measure_text, ButtonStyle};

pub fn show(ui: &mut Ui, app: &mut FilePulseApp) {
    let size = Vec2::new(ui.available_width(), 73.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        paint_logo(ui, app, logo_rect);
        ui.add_space(2.0);
        ui.allocate_ui_with_layout(
            Vec2::new(260.0, 48.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("文件哨兵").font(bold(21.0)).color(TEXT));
                ui.add_space(0.0);
                ui.label(
                    RichText::new("FilePulse · 定时检测 · 自动归档")
                        .font(regular(11.5))
                        .color(TEXT_MUTED),
                );
            },
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if app.pause_requested {
                button(ui, "正在暂停…", ButtonStyle::Secondary, false)
                    .on_hover_text("正在完成当前扫描，马上暂停");
            } else if app.status.running {
                if button(ui, "暂停监控", ButtonStyle::Secondary, true).clicked() {
                    app.on_primary();
                }
            } else {
                let enabled = !app.status.scanning;
                let label = if app.status.scanning { "正在扫描…" } else { "开始监控" };
                if button(ui, label, ButtonStyle::Primary, enabled).clicked() {
                    app.on_primary();
                }
            }
            ui.add_space(2.0);
            let scan_enabled =
                !app.status.scanning && !app.pause_requested && !app.dirty_running();
            let scan_response = button(ui, "立即扫描", ButtonStyle::Secondary, scan_enabled);
            if scan_response.clicked() {
                app.on_scan_now();
            }
            if app.dirty_running() {
                scan_response.on_hover_text("左侧设置已修改，请先在左侧点击「应用并立即扫描」");
            } else if app.status.scanning {
                scan_response.on_hover_text("当前正在扫描，请稍候");
            }
            ui.add_space(8.0);
            if let Some(countdown) = app.countdown_text() {
                ui.label(
                    RichText::new(format!("下次扫描 {countdown}"))
                        .font(bold(12.5))
                        .color(TEXT_MUTED),
                );
                ui.add_space(2.0);
            }
            status_pill(ui, app);
        });
    });
}

/// 品牌图标：使用应用图标（assets/icon.png）纹理，圆形裁切。
fn paint_logo(ui: &mut Ui, app: &FilePulseApp, cell: Rect) {
    let rect = Rect::from_center_size(cell.center(), Vec2::splat(40.0));
    let image = egui::Image::new((app.logo.id(), Vec2::splat(40.0)))
        .fit_to_exact_size(rect.size())
        .rounding(20.0);
    ui.put(rect, image);
}

fn status_pill(ui: &mut Ui, app: &FilePulseApp) {
    let (label, fg, bg, dot, pulsing) = if app.pause_requested && app.status.running {
        ("正在暂停", WARN, WARN_SOFT, WARN, false)
    } else if app.status.scanning {
        if app.status.running {
            ("正在扫描", PRIMARY, PRIMARY_SOFT, PRIMARY, true)
        } else {
            ("单次扫描中", PRIMARY, PRIMARY_SOFT, PRIMARY, true)
        }
    } else if app.status.running {
        ("运行中", SUCCESS_TEXT, SUCCESS_SOFT, SUCCESS, false)
    } else {
        ("已暂停", TEXT_MUTED, NEUTRAL_SOFT, TEXT_FAINT, false)
    };
    let font = bold(12.5);
    let text_width = measure_text(ui, label, &font);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(text_width + 34.0, 30.0), Sense::hover());
    let painter = ui.painter();
    painter.rect(rect, Rounding::same(15.0), bg, Stroke::NONE);
    let time = ui.input(|input| input.time) as f32;
    let center = egui::pos2(rect.left() + 15.0, rect.center().y);
    if pulsing {
        let radius = 3.4 + 0.9 * (time * 5.0).sin();
        let ring = 6.2 + 1.6 * (time * 5.0).sin().max(0.0);
        painter.circle_stroke(
            center,
            ring,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(dot.r(), dot.g(), dot.b(), 70)),
        );
        painter.circle_filled(center, radius, dot);
    } else {
        painter.circle_filled(center, 3.6, dot);
    }
    painter.text(
        egui::pos2(rect.left() + 25.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
}

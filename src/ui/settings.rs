//! 左侧「监控设置」卡片：目录、间隔、文件类型、时间条件与运行中应用/放弃更改。

use std::path::PathBuf;

use eframe::egui::{
    self, Align, Color32, Layout, Margin, RichText, Rounding, Sense, Stroke, Ui, Vec2,
};
use filepulse::matcher::ExtensionFilter;
use filepulse::paths::clean_path;

use super::app::FilePulseApp;
use super::cards::{self, drag_u64, field_label, hint, text_input};
use super::theme::*;
use super::widgets::{button, checkbox, measure_text, ButtonStyle};

pub fn show(ui: &mut Ui, app: &mut FilePulseApp) {
    let mut apply_clicked = false;
    let mut discard_clicked = false;
    cards::card(ui, |ui| {
        title_row(ui, app);
        ui.add_space(10.0);
        source_field(ui, app);
        ui.add_space(10.0);
        dest_field(ui, app);
        ui.add_space(10.0);
        interval_field(ui, app);
        ui.add_space(10.0);
        extensions_field(ui, app);
        ui.add_space(10.0);
        time_rules(ui, app);
        ui.add_space(10.0);
        checkbox(ui, &mut app.form.auto_start, "启动程序时自动开始监控（设置有效时）", true);
        ui.add_space(8.0);
        divider(ui);
        ui.add_space(8.0);
        action_area(ui, app, &mut apply_clicked, &mut discard_clicked);
    });
    if apply_clicked {
        app.on_apply();
    }
    if discard_clicked {
        app.on_discard();
    }
}

fn title_row(ui: &mut Ui, app: &FilePulseApp) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("监控设置").font(bold(16.0)).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (text, color) = if app.status.running && app.dirty_running() {
                ("有未应用的更改", WARN)
            } else if app.status.running {
                ("修改后需点击应用", TEXT_FAINT)
            } else {
                ("停止时自动保存", TEXT_FAINT)
            };
            ui.label(RichText::new(text).font(bold(11.5)).color(color));
        });
    });
}

fn source_field(ui: &mut Ui, app: &mut FilePulseApp) {
    field_label(ui, "目标文件夹 / 共享目录");
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let input_width = input_width(ui);
        text_input(
            ui,
            &mut app.form.source_dir,
            r"例如 D:\共享资料 或 \\server\share",
            true,
            input_width,
        );
        if button(ui, "浏览…", ButtonStyle::Secondary, true).clicked() {
            if let Some(folder) = pick_folder("选择目标文件夹或共享目录", &app.form.source_dir) {
                app.form.source_dir = folder;
            }
        }
    });
    hint(ui, "支持本机文件夹与共享目录（UNC），子文件夹会递归检测。", TEXT_FAINT);
}

fn dest_field(ui: &mut Ui, app: &mut FilePulseApp) {
    ui.horizontal(|ui| {
        field_label(ui, "本机复制目录（可选）");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            checkbox(ui, &mut app.form.copy_enabled, "复制到本机目录", true);
        });
    });
    ui.add_space(2.0);
    let enabled = app.form.copy_enabled;
    ui.horizontal(|ui| {
        let input_width = input_width(ui);
        text_input(
            ui,
            &mut app.form.dest_dir,
            r"例如 D:\FilePulseReceived",
            enabled,
            input_width,
        );
        if button(ui, "浏览…", ButtonStyle::Secondary, enabled).clicked() {
            if let Some(folder) = pick_folder("选择本机复制目录", &app.form.dest_dir) {
                app.form.dest_dir = folder;
            }
        }
    });
    if enabled {
        hint(ui, "保留源目录结构；文件未变化不重复写入，源文件更新或目标丢失时自动覆盖/补拷。", TEXT_FAINT);
    } else {
        hint(ui, "已关闭复制：只检测命中文件并写入工作日志，不会在本机创建或写入任何文件。", WARN);
    }
}

fn interval_field(ui: &mut Ui, app: &mut FilePulseApp) {
    field_label(ui, "扫描间隔");
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        drag_u64(ui, &mut app.form.interval_secs, 1..=86_400, " 秒", 128.0);
        ui.label(
            RichText::new("1–86400 秒；每轮扫描结束后开始计时")
                .font(regular(12.0))
                .color(TEXT_MUTED),
        );
    });
}

fn extensions_field(ui: &mut Ui, app: &mut FilePulseApp) {
    field_label(ui, "文件类型（手动填写）");
    ui.add_space(2.0);
    let width = ui.available_width();
    text_input(
        ui,
        &mut app.form.extensions,
        "如 pdf, docx, xlsx；留空或 * 表示全部",
        true,
        width,
    );
    match ExtensionFilter::parse(&app.form.extensions) {
        Ok(filter) if filter.is_all() => hint(ui, "当前匹配：全部文件类型（留空或 *）。", PRIMARY),
        Ok(filter) => hint(
            ui,
            &format!(
                "当前匹配 {} 种类型：{}",
                filter.count().unwrap_or(0),
                filter.summary()
            ),
            PRIMARY,
        ),
        Err(err) => hint(ui, &err, ERROR),
    }
    hint(ui, "用逗号、分号或空格分隔，支持 pdf、.pdf、*.pdf，不区分大小写。", TEXT_FAINT);
}

fn time_rules(ui: &mut Ui, app: &mut FilePulseApp) {
    egui::Frame::none()
        .fill(SURFACE_ALT)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(12.0, 11.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("时间条件").font(bold(12.5)).color(TEXT_SECONDARY));
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                checkbox(ui, &mut app.form.match_today, "今日修改的文件", true);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("按本机日历日").font(regular(11.5)).color(TEXT_FAINT));
                });
            });
            ui.horizontal(|ui| {
                checkbox(ui, &mut app.form.match_latest, "最新文件：最近", true);
                let latest_on = app.form.match_latest;
                ui.add_enabled_ui(latest_on, |ui| {
                    drag_u64(ui, &mut app.form.latest_minutes, 1..=525_600, " 分钟", 116.0);
                });
                ui.label(
                    RichText::new("内修改")
                        .font(regular(13.5))
                        .color(if latest_on { TEXT } else { TEXT_MUTED }),
                );
            });
            ui.add_space(3.0);
            match (app.form.match_today, app.form.match_latest) {
                (false, false) => hint(ui, "请至少勾选一个时间条件。", ERROR),
                (true, true) => hint(
                    ui,
                    "两个条件为「或」关系：今日修改，或最近 N 分钟内修改，满足任意一个即可。",
                    TEXT_MUTED,
                ),
                (true, false) => hint(ui, "仅处理修改日期为今天的文件。", TEXT_MUTED),
                (false, true) => hint(ui, "仅处理最近 N 分钟内修改过的文件（最新文件）。", TEXT_MUTED),
            }
        });
}

fn action_area(
    ui: &mut Ui,
    app: &mut FilePulseApp,
    apply_clicked: &mut bool,
    discard_clicked: &mut bool,
) {
    if app.status.running && app.dirty_running() {
        egui::Frame::none()
            .fill(PRIMARY_SOFT)
            .stroke(Stroke::new(1.0_f32, PRIMARY_SOFT_BORDER))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(12.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("设置有修改，尚未应用").font(bold(12.5)).color(PRIMARY));
                ui.add_space(2.0);
                hint(ui, "当前仍按上次生效的设置运行。应用后会立即扫描一次并重新计时。", TEXT_SECONDARY);
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let can_apply = !app.pause_requested;
                    if button(ui, "应用并立即扫描", ButtonStyle::Primary, can_apply).clicked() {
                        *apply_clicked = true;
                    }
                    if button(ui, "放弃更改", ButtonStyle::Link, true).clicked() {
                        *discard_clicked = true;
                    }
                });
            });
    } else if app.status.running {
        status_line(ui, SUCCESS, "当前设置已生效。修改左侧内容后，这里会出现「应用」按钮。");
    } else if app.pause_requested {
        status_line(ui, WARN, "正在完成当前扫描，随后暂停…");
    } else {
        match app.form.validate_syntax() {
            Ok(()) if app.form == app.saved_config => {
                status_line(ui, SUCCESS, "设置已自动保存，点击右上角「开始监控」启动定时检测。");
            }
            Ok(()) => hint(ui, "设置已修改，停止状态下将自动保存…", TEXT_MUTED),
            Err(err) => hint(ui, &format!("暂时无法开始：{err}"), WARN),
        }
    }
}

fn status_line(ui: &mut Ui, dot_color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 3.2, dot_color);
        ui.add(
            egui::Label::new(RichText::new(text).font(regular(12.0)).color(TEXT_MUTED)).wrap(),
        );
    });
}

fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::ZERO, BORDER);
}

fn input_width(ui: &Ui) -> f32 {
    let button_width = measure_text(ui, "浏览…", &bold(13.0)) + 32.0;
    (ui.available_width() - button_width - 8.0).max(100.0)
}

fn pick_folder(title: &str, current: &str) -> Option<String> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if let Some(start) = browse_start(current) {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder().map(|path| clean_path(&path))
}

fn browse_start(current: &str) -> Option<PathBuf> {
    let trimmed = current.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    if path.is_dir() {
        Some(path)
    } else {
        path.parent().filter(|parent| parent.is_dir()).map(PathBuf::from)
    }
}

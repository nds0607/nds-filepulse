//! 右侧工作区：今日统计卡片、工作日志卡片头部、筛选标签与滚动表格装配。

use eframe::egui::{
    self, Align, Color32, Layout, Margin, RichText, Rounding, Shadow, Stroke, Ui,
};
use filepulse::logging::{format_secs, format_size};

use super::app::{FilePulseApp, LogFilter};
use super::cards;
use super::log_table;
use super::theme::*;
use super::widgets::{button, ButtonStyle};

const ROW_HEIGHT: f32 = log_table::ROW_HEIGHT;

pub fn show(ui: &mut Ui, app: &mut FilePulseApp) {
    stats_row(ui, app);
    ui.add_space(12.0);
    let mut export_clicked = false;
    let mut open_clicked = false;

    let frame = egui::Frame::none()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(18.0))
        .shadow(Shadow {
            offset: egui::vec2(0.0, 2.0),
            blur: 10.0,
            spread: 0.0,
            color: Color32::from_black_alpha(10),
        });
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        log_header(ui, app, &mut export_clicked, &mut open_clicked);
        ui.add_space(8.0);
        filter_row(ui, app);
        ui.add_space(8.0);
        log_table::table_header(ui);

        let filtered: Vec<usize> = app
            .records
            .iter()
            .enumerate()
            .filter(|(_, record)| app.record_passes_filter(record))
            .map(|(index, _)| index)
            .collect();
        let scroll_height = (ui.available_height() - 2.0).max(150.0);
        if filtered.is_empty() {
            log_table::empty_state(ui, app, scroll_height);
        } else {
            egui::ScrollArea::vertical()
                .id_salt("log_scroll")
                .max_height(scroll_height)
                .min_scrolled_height(scroll_height)
                .auto_shrink([false, false])
                .show_rows(ui, ROW_HEIGHT, filtered.len(), |ui, range| {
                    for row in range {
                        let record = &app.records[filtered[row]];
                        log_table::draw_row(ui, record, row % 2 == 1);
                    }
                });
        }
    });

    if export_clicked {
        app.export_today();
    }
    if open_clicked {
        app.open_logs_dir();
    }
}

fn stats_row(ui: &mut Ui, app: &FilePulseApp) {
    let stats = &app.stats;
    let (scan_sub, scan_sub_color) = match &app.status.last_scan {
        Some(last) if last.error.is_some() => ("上次扫描中止，请查看异常日志".to_owned(), ERROR),
        Some(last) => (
            format!("上次用时 {} 秒", format_secs(last.duration_us)),
            TEXT_MUTED,
        ),
        None => ("尚未执行扫描".to_owned(), TEXT_MUTED),
    };
    let copy_sub = if stats.copies > 0 {
        format!("复制数据量 {}", format_size(stats.copied_bytes))
    } else {
        "今天还没有复制文件".to_owned()
    };
    let time_sub = if stats.copies > 0 {
        format!("平均每次 {} 秒", format_secs(stats.avg_copy_us()))
    } else {
        "暂无耗时数据".to_owned()
    };
    let (error_sub, error_sub_color) = if stats.errors > 0 {
        ("包含扫描中止与复制失败".to_owned(), ERROR)
    } else {
        ("运行正常，无错误记录".to_owned(), TEXT_MUTED)
    };
    let gap = 12.0_f32;
    let card_width = ((ui.available_width() - gap * 3.0) / 4.0).max(120.0);
    let card_height = 108.0_f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(
            egui::vec2(card_width, card_height),
            Layout::top_down(Align::Min),
            |ui| {
                cards::stat_card(
                    ui,
                    "今日已复制",
                    &stats.copies.to_string(),
                    "个",
                    &copy_sub,
                    PRIMARY,
                    TEXT,
                    TEXT_MUTED,
                );
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(card_width, card_height),
            Layout::top_down(Align::Min),
            |ui| {
                cards::stat_card(
                    ui,
                    "复制总耗时",
                    &format_secs(stats.copied_us),
                    "秒",
                    &time_sub,
                    PURPLE,
                    TEXT,
                    TEXT_MUTED,
                );
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(card_width, card_height),
            Layout::top_down(Align::Min),
            |ui| {
                cards::stat_card(
                    ui,
                    "扫描次数",
                    &stats.scans.to_string(),
                    "次",
                    &scan_sub,
                    SUCCESS,
                    TEXT,
                    scan_sub_color,
                );
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(card_width, card_height),
            Layout::top_down(Align::Min),
            |ui| {
                cards::stat_card(
                    ui,
                    "今日异常",
                    &stats.errors.to_string(),
                    "条",
                    &error_sub,
                    ERROR,
                    if stats.errors > 0 { ERROR } else { TEXT },
                    error_sub_color,
                );
            },
        );
    });
}

fn log_header(
    ui: &mut Ui,
    app: &FilePulseApp,
    export_clicked: &mut bool,
    open_clicked: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("工作日志").font(bold(16.0)).color(TEXT));
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("今日 · {}", app.view_day.format("%Y-%m-%d")))
                .font(regular(12.0))
                .color(TEXT_MUTED),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, "导出今日日志", ButtonStyle::Secondary, true).clicked() {
                *export_clicked = true;
            }
            ui.add_space(2.0);
            if button(ui, "打开日志目录", ButtonStyle::Secondary, true).clicked() {
                *open_clicked = true;
            }
        });
    });
}

fn filter_row(ui: &mut Ui, app: &mut FilePulseApp) {
    ui.horizontal(|ui| {
        let chips = [
            (LogFilter::All, "全部"),
            (LogFilter::Copy, "复制"),
            (LogFilter::Scan, "扫描"),
            (LogFilter::Error, "异常"),
            (LogFilter::System, "系统"),
        ];
        for (filter, label) in chips {
            let style = if app.filter == filter {
                ButtonStyle::ChipActive
            } else {
                ButtonStyle::Chip
            };
            if button(ui, label, style, true).clicked() {
                app.filter = filter;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let info = if app.records.len() < app.total_today {
                format!(
                    "显示最近 {} 条 / 今日共 {} 条",
                    app.records.len(),
                    app.total_today
                )
            } else {
                format!("今日共 {} 条", app.total_today)
            };
            ui.label(RichText::new(info).font(regular(11.5)).color(TEXT_MUTED));
        });
    });
}

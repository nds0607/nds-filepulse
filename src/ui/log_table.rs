//! 工作日志表格：表头、自绘虚拟化行、类型徽标与空状态。

use eframe::egui::{
    self, Align2, Color32, Rounding, Sense, Stroke, Ui, Vec2,
};
use filepulse::logging::{format_secs, LogKind, LogLevel, LogRecord};

use super::app::FilePulseApp;
use super::theme::*;
use super::widgets::fit_text;

pub const ROW_HEIGHT: f32 = 34.0;
const HEADER_HEIGHT: f32 = 34.0;

// 列偏移（相对于表格左边界）：时间 | 类型 | 耗时 | 工作内容
const COL_TIME: f32 = 12.0;
const COL_KIND: f32 = 82.0;
const COL_DURATION: f32 = 140.0;
const COL_MESSAGE: f32 = 232.0;

pub fn table_header(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        Rounding { nw: 8.0, ne: 8.0, sw: 0.0, se: 0.0 },
        TABLE_HEAD,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, BORDER),
    );
    let font = bold(11.5);
    let cy = rect.center().y;
    for (offset, label) in [
        (COL_TIME, "时间"),
        (COL_KIND, "类型"),
        (COL_DURATION, "耗时"),
        (COL_MESSAGE, "工作内容"),
    ] {
        painter.text(
            egui::pos2(rect.left() + offset, cy),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            TEXT_MUTED,
        );
    }
}

pub fn draw_row(ui: &mut Ui, record: &LogRecord, alternate: bool) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, Rounding::same(6.0), ROW_HOVER);
    } else if alternate {
        painter.rect_filled(rect, Rounding::ZERO, ROW_ALT);
    }
    painter.line_segment(
        [
            egui::pos2(rect.left() + 10.0, rect.bottom() - 0.5),
            egui::pos2(rect.right() - 10.0, rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, DIVIDER_SOFT),
    );
    let cy = rect.center().y;

    painter.text(
        egui::pos2(rect.left() + COL_TIME, cy),
        Align2::LEFT_CENTER,
        record.time_text(),
        regular(12.5),
        TEXT_MUTED,
    );

    let (badge, badge_fg, badge_bg) = badge_style(record);
    let badge_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + COL_KIND, cy - 11.0),
        Vec2::new(44.0, 22.0),
    );
    painter.rect(badge_rect, Rounding::same(6.0), badge_bg, Stroke::NONE);
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        badge,
        bold(11.5),
        badge_fg,
    );

    let (duration_text, duration_color) = match record.duration_us {
        Some(us) => (format!("{} 秒", format_secs(us)), TEXT_SECONDARY),
        None => ("—".to_owned(), TEXT_FAINT),
    };
    painter.text(
        egui::pos2(rect.left() + COL_DURATION, cy),
        Align2::LEFT_CENTER,
        duration_text,
        regular(12.5),
        duration_color,
    );

    let font = regular(13.0);
    let message_x = rect.left() + COL_MESSAGE;
    let max_width = (rect.right() - 12.0 - message_x).max(60.0);
    let fitted = fit_text(ui, &record.message, &font, max_width);
    let message_color = match record.level {
        LogLevel::Error => ERROR,
        LogLevel::Warn => WARN,
        LogLevel::Success | LogLevel::Info => TEXT,
    };
    let clip = egui::Rect::from_min_max(
        egui::pos2(message_x - 2.0, rect.top()),
        egui::pos2(rect.right() - 8.0, rect.bottom()),
    );
    ui.painter_at(clip).text(
        egui::pos2(message_x, cy),
        Align2::LEFT_CENTER,
        fitted,
        font,
        message_color,
    );
    response.on_hover_text(record.detail_text());
}

fn badge_style(record: &LogRecord) -> (&'static str, Color32, Color32) {
    match (record.kind, record.level) {
        (LogKind::Copy, LogLevel::Error) => ("失败", ERROR, ERROR_SOFT),
        (LogKind::Copy, LogLevel::Success) => ("复制", SUCCESS_TEXT, SUCCESS_SOFT),
        (LogKind::Copy, _) => ("复制", PRIMARY, PRIMARY_SOFT),
        (LogKind::Scan, LogLevel::Error) => ("异常", ERROR, ERROR_SOFT),
        (LogKind::Scan, _) => ("扫描", PRIMARY, PRIMARY_SOFT),
        (LogKind::Detect, _) => ("命中", PURPLE, PURPLE_SOFT),
        (LogKind::Lifecycle, LogLevel::Warn) => ("系统", WARN, WARN_SOFT),
        (LogKind::Lifecycle, _) => ("系统", TEXT_MUTED, NEUTRAL_SOFT),
    }
}

pub fn empty_state(ui: &mut Ui, app: &FilePulseApp, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let center_x = rect.center().x;
    let center_y = (rect.top() + (height - 120.0) * 0.42).max(rect.top() + 30.0);
    let icon_center = egui::pos2(center_x, center_y);
    painter.circle_filled(icon_center, 26.0, PRIMARY_SOFT);
    let pulse = [
        (-14.0, 0.0),
        (-6.0, 0.0),
        (-2.0, -8.0),
        (3.0, 8.0),
        (7.0, -4.0),
        (10.0, 0.0),
        (14.0, 0.0),
    ];
    let points: Vec<egui::Pos2> = pulse
        .iter()
        .map(|(dx, dy)| egui::pos2(icon_center.x + dx, icon_center.y + dy))
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(2.0_f32, PRIMARY)));

    let (title, subtitle) = if app.total_today == 0 {
        (
            "今天还没有工作日志",
            "完成设置并开始监控后，每次扫描、复制与异常都会记录在这里。",
        )
    } else {
        (
            "当前筛选条件下没有日志",
            "切换上方筛选标签，查看其他类型的工作记录。",
        )
    };
    painter.text(
        egui::pos2(center_x, center_y + 44.0),
        Align2::CENTER_CENTER,
        title,
        bold(14.5),
        TEXT_SECONDARY,
    );
    painter.text(
        egui::pos2(center_x, center_y + 67.0),
        Align2::CENTER_CENTER,
        subtitle,
        regular(12.0),
        TEXT_MUTED,
    );
}

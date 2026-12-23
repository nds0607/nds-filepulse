//! 卡片与表单基础控件：卡片容器、字段标签、输入框、数字步进框、统计卡片。

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Label, Layout, Margin, Response, RichText, Rounding,
    Sense, Shadow, Stroke, TextEdit, Ui, Vec2,
};

use super::theme::*;

/// 标准白色卡片容器。
pub fn card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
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
        add_contents(ui);
    });
}

pub fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(12.5)).color(TEXT_SECONDARY));
}

pub fn hint(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(Label::new(RichText::new(text).font(regular(12.0)).color(color)).wrap());
}

pub fn text_input(
    ui: &mut Ui,
    value: &mut String,
    placeholder: &str,
    enabled: bool,
    width: f32,
) -> Response {
    let hint_text = RichText::new(placeholder)
        .font(regular(13.0))
        .color(TEXT_FAINT);
    ui.add_enabled(
        enabled,
        TextEdit::singleline(value)
            .hint_text(hint_text)
            .font(FontId::new(13.5, FontFamily::Proportional))
            .margin(Margin::symmetric(10.0, 8.0))
            .desired_width(width),
    )
}

pub fn drag_u64(
    ui: &mut Ui,
    value: &mut u64,
    range: RangeInclusive<u64>,
    suffix: &str,
    width: f32,
) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = Vec2::new(width, 34.0);
        ui.add(
            egui::DragValue::new(value)
                .range(range)
                .speed(1.0)
                .min_decimals(0)
                .suffix(suffix),
        )
    })
    .inner
}

/// 顶部统计卡片：小标签 + 大数值 + 单位 + 辅助说明。
#[allow(clippy::too_many_arguments)]
pub fn stat_card(
    ui: &mut Ui,
    label: &str,
    value: &str,
    unit: &str,
    sub: &str,
    accent: Color32,
    value_color: Color32,
    sub_color: Color32,
) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 4.0, accent);
            ui.label(RichText::new(label).font(bold(12.5)).color(TEXT_MUTED));
        });
        ui.add_space(4.0);
        // 固定数值行高度并底部对齐，避免 with_layout 吃掉父容器剩余高度导致卡片被撑高。
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 31.0),
            Layout::left_to_right(Align::Max),
            |ui| {
                ui.label(RichText::new(value).font(bold(25.0)).color(value_color));
                ui.add_space(1.0);
                ui.label(RichText::new(unit).font(regular(12.5)).color(TEXT_MUTED));
            },
        );
        ui.add_space(3.0);
        ui.add(Label::new(RichText::new(sub).font(regular(11.5)).color(sub_color)).truncate());
    });
}

//! 自绘交互组件：按钮、复选框、顶部提示条，以及文本测量/截断工具。

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Label, Layout, Response, RichText, Rounding,
    Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType,
};

use super::theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Chip,
    ChipActive,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Error,
    Warning,
    Success,
}

/// 顶部提示条数据：`sticky` 为 true 时不会因编辑设置而自动消失（例如日志写入失败）。
#[derive(Clone, Debug)]
pub struct Alert {
    pub kind: AlertKind,
    pub text: String,
    pub sticky: bool,
}

impl Alert {
    pub fn new(kind: AlertKind, text: impl Into<String>, sticky: bool) -> Self {
        Self { kind, text: text.into(), sticky }
    }
}

pub fn measure_text(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

/// 超出最大宽度时截断并追加省略号（按字符边界二分，适配中英文混排）。
pub fn fit_text(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    if max_width <= 0.0 || measure_text(ui, text, font) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0usize, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if measure_text(ui, &candidate, font) <= max_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let mut fitted: String = chars[..low].iter().collect();
    fitted.push('…');
    fitted
}

/// 自绘圆角按钮，保证主按钮、次按钮、筛选标签与链接的视觉一致。
pub fn button(ui: &mut Ui, text: &str, style: ButtonStyle, enabled: bool) -> Response {
    let (font, height, pad_x) = match style {
        ButtonStyle::Primary | ButtonStyle::Secondary => (bold(13.0), 34.0, 16.0),
        ButtonStyle::Chip | ButtonStyle::ChipActive => (bold(12.5), 28.0, 11.0),
        ButtonStyle::Link => (bold(12.5), 26.0, 6.0),
    };
    let text_width = measure_text(ui, text, &font);
    let size = Vec2::new(text_width + pad_x * 2.0, height);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, stroke, text_color) = match style {
        ButtonStyle::Primary => (
            if !enabled {
                PRIMARY_DISABLED
            } else if pressed {
                PRIMARY_PRESSED
            } else if hovered {
                PRIMARY_HOVER
            } else {
                PRIMARY
            },
            Stroke::NONE,
            Color32::WHITE,
        ),
        ButtonStyle::Secondary => (
            if !enabled {
                SURFACE_ALT
            } else if pressed {
                DIVIDER_SOFT
            } else if hovered {
                SURFACE_ALT
            } else {
                SURFACE
            },
            Stroke::new(
                1.0_f32,
                if !enabled {
                    BORDER
                } else if hovered {
                    TEXT_FAINT
                } else {
                    BORDER_STRONG
                },
            ),
            if enabled { TEXT } else { TEXT_FAINT },
        ),
        ButtonStyle::Chip => (
            if hovered { SURFACE_ALT } else { Color32::TRANSPARENT },
            if hovered { Stroke::new(1.0_f32, BORDER) } else { Stroke::NONE },
            if hovered { TEXT } else { TEXT_MUTED },
        ),
        ButtonStyle::ChipActive => (PRIMARY_SOFT, Stroke::new(1.0_f32, PRIMARY_SOFT_BORDER), PRIMARY),
        ButtonStyle::Link => (
            if hovered { PRIMARY_SOFT } else { Color32::TRANSPARENT },
            Stroke::NONE,
            if enabled { PRIMARY } else { TEXT_FAINT },
        ),
    };
    let rounding = match style {
        ButtonStyle::Chip | ButtonStyle::ChipActive => Rounding::same(height / 2.0),
        ButtonStyle::Link => Rounding::same(6.0),
        _ => Rounding::same(8.0),
    };
    let painter = ui.painter();
    painter.rect(rect, rounding, fill, stroke);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, text_color);
    response
}

/// 自绘复选框：整行（方框 + 文案）均可点击。
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str, enabled: bool) -> Response {
    let font = regular(13.5);
    let text_width = measure_text(ui, label, &font);
    let size = Vec2::new(18.0 + 8.0 + text_width + 2.0, 24.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    if enabled && response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *checked, label));

    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 1.0, rect.center().y - 9.0),
        Vec2::splat(18.0),
    );
    let hovered = enabled && response.hovered();
    let (fill, border) = if !enabled {
        (SURFACE_ALT, BORDER)
    } else if *checked {
        (PRIMARY, PRIMARY)
    } else if hovered {
        (SURFACE_ALT, PRIMARY)
    } else {
        (SURFACE, BORDER_STRONG)
    };
    let painter = ui.painter();
    painter.rect(box_rect, Rounding::same(5.0), fill, Stroke::new(1.0_f32, border));
    if *checked {
        let check = vec![
            egui::pos2(box_rect.left() + 4.2, box_rect.center().y + 0.2),
            egui::pos2(box_rect.left() + 7.6, box_rect.center().y + 3.6),
            egui::pos2(box_rect.left() + 13.6, box_rect.center().y - 3.4),
        ];
        painter.add(egui::Shape::line(check, Stroke::new(2.0_f32, Color32::WHITE)));
    }
    painter.text(
        egui::pos2(box_rect.right() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        if !enabled {
            TEXT_FAINT
        } else if *checked {
            TEXT
        } else {
            TEXT_SECONDARY
        },
    );
    response
}

/// 顶部提示条；返回 true 表示用户点击了「关闭」。
pub fn alert_banner(ui: &mut Ui, alert: &Alert) -> bool {
    let (bg, border, fg, icon) = match alert.kind {
        AlertKind::Error => (ERROR_SOFT, ERROR_BORDER, ERROR, "!"),
        AlertKind::Warning => (WARN_SOFT, WARN_BORDER, WARN, "!"),
        AlertKind::Success => (
            SUCCESS_SOFT,
            SUCCESS_BORDER,
            SUCCESS_TEXT,
            "✓",
        ),
    };
    let mut dismissed = false;
    let frame = egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(14.0, 9.0));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let inner_width = ui.available_width();
        let message_width = (inner_width - 22.0 - 10.0 - 46.0 - 8.0).max(140.0);
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            let painter = ui.painter();
            painter.circle_filled(icon_rect.center(), 9.5, fg);
            painter.text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                icon,
                bold(12.0),
                Color32::WHITE,
            );
            ui.allocate_ui_with_layout(
                Vec2::new(message_width, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(message_width);
                    ui.add(
                        Label::new(RichText::new(&alert.text).font(regular(13.0)).color(fg))
                            .wrap(),
                    );
                },
            );
            if button(ui, "关闭", ButtonStyle::Link, true).clicked() {
                dismissed = true;
            }
        });
    });
    dismissed
}

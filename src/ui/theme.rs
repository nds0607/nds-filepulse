//! 视觉令牌（颜色、字体、间距）与全局样式安装。
//!
//! 所有界面颜色统一从这里引用，避免在页面代码中散落硬编码色值。

use std::fs;
use std::sync::Arc;

use eframe::egui::style::WidgetVisuals;
use eframe::egui::{
    self, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke,
    TextStyle, Visuals,
};

// ---- 语义色令牌 ----
pub const BG: Color32 = Color32::from_rgb(0xF3, 0xF5, 0xFA);
pub const SURFACE: Color32 = Color32::WHITE;
pub const SURFACE_ALT: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
pub const BORDER: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xF0);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0xCB, 0xD5, 0xE1);
pub const TEXT: Color32 = Color32::from_rgb(0x0F, 0x17, 0x2A);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
pub const PRIMARY: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(0x1D, 0x4E, 0xD8);
pub const PRIMARY_PRESSED: Color32 = Color32::from_rgb(0x1E, 0x40, 0xAF);
pub const PRIMARY_DISABLED: Color32 = Color32::from_rgb(0xA9, 0xC1, 0xF5);
pub const PRIMARY_SOFT: Color32 = Color32::from_rgb(0xEF, 0xF6, 0xFF);
pub const PRIMARY_SOFT_BORDER: Color32 = Color32::from_rgb(0xBF, 0xDB, 0xFE);
pub const SUCCESS: Color32 = Color32::from_rgb(0x16, 0xA3, 0x4A);
pub const SUCCESS_TEXT: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
pub const SUCCESS_SOFT: Color32 = Color32::from_rgb(0xEC, 0xFD, 0xF5);
pub const SUCCESS_BORDER: Color32 = Color32::from_rgb(0xBB, 0xF7, 0xD0);
pub const ERROR: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
pub const ERROR_SOFT: Color32 = Color32::from_rgb(0xFE, 0xF2, 0xF2);
pub const ERROR_BORDER: Color32 = Color32::from_rgb(0xFE, 0xCA, 0xCA);
pub const WARN: Color32 = Color32::from_rgb(0xD9, 0x77, 0x06);
pub const WARN_SOFT: Color32 = Color32::from_rgb(0xFF, 0xFB, 0xEB);
pub const WARN_BORDER: Color32 = Color32::from_rgb(0xFD, 0xE6, 0x8A);
pub const PURPLE: Color32 = Color32::from_rgb(0x7C, 0x3A, 0xED);
pub const PURPLE_SOFT: Color32 = Color32::from_rgb(0xF5, 0xF3, 0xFF);
pub const ROW_ALT: Color32 = Color32::from_rgb(0xFA, 0xFB, 0xFD);
pub const ROW_HOVER: Color32 = Color32::from_rgb(0xF1, 0xF7, 0xFF);
pub const TABLE_HEAD: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
pub const SELECTION: Color32 = Color32::from_rgb(0xDB, 0xEA, 0xFE);
/// 中性浅底：暂停态胶囊、系统类日志徽标。
pub const NEUTRAL_SOFT: Color32 = Color32::from_rgb(0xEE, 0xF2, 0xF7);
/// 浅分隔/按下底色：次要按钮按下态、日志行分隔线。
pub const DIVIDER_SOFT: Color32 = Color32::from_rgb(0xF1, 0xF5, 0xF9);

/// 加粗字体族（由微软雅黑粗体或回退字体组成）。
pub fn bold_family() -> FontFamily {
    FontFamily::Name(Arc::from("bold"))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// 安装字体与全局样式；应用启动时调用一次。
pub fn install(ctx: &Context) {
    install_fonts(ctx);
    let mut style = (*ctx.style()).clone();
    style.visuals = build_visuals();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(36.0, 32.0);
    style.spacing.window_margin = egui::Margin::same(12.0);
    let mut scroll = egui::style::ScrollStyle::solid();
    scroll.bar_width = 7.0;
    scroll.bar_inner_margin = 2.0;
    scroll.bar_outer_margin = 2.0;
    style.spacing.scroll = scroll;
    style.text_styles = [
        (TextStyle::Body, regular(14.0)),
        (TextStyle::Button, regular(13.5)),
        (TextStyle::Small, regular(12.0)),
        (TextStyle::Heading, bold(20.0)),
        (TextStyle::Monospace, regular(12.5)),
    ]
    .into();
    ctx.set_style(style);
}

fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let regular = load_first(&cjk_regular_candidates());
    let Some(regular_bytes) = regular else {
        ctx.set_fonts(fonts);
        return;
    };
    let bold_bytes = load_first(&cjk_bold_candidates()).unwrap_or_else(|| regular_bytes.clone());
    fonts
        .font_data
        .insert("cjk".to_owned(), FontData::from_owned(regular_bytes));
    fonts
        .font_data
        .insert("cjk_bold".to_owned(), FontData::from_owned(bold_bytes));

    let proportional = fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default();
    proportional.insert(0, "cjk".to_owned());
    let monospace = fonts.families.entry(FontFamily::Monospace).or_default();
    monospace.insert(0, "cjk".to_owned());
    fonts.families.insert(
        bold_family(),
        vec![
            "cjk_bold".to_owned(),
            "cjk".to_owned(),
            "NotoEmoji-Regular".to_owned(),
            "emoji-icon-font".to_owned(),
            "Ubuntu-Light".to_owned(),
        ],
    );
    ctx.set_fonts(fonts);
}

fn cjk_regular_candidates() -> Vec<String> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_owned());
    vec![
        format!(r"{windir}\Fonts\msyh.ttc"),
        format!(r"{windir}\Fonts\msyh.ttf"),
        format!(r"{windir}\Fonts\simhei.ttf"),
        format!(r"{windir}\Fonts\Deng.ttf"),
        format!(r"{windir}\Fonts\NotoSansSC-VF.ttf"),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_owned(),
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc".to_owned(),
        "/System/Library/Fonts/PingFang.ttc".to_owned(),
    ]
}

fn cjk_bold_candidates() -> Vec<String> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_owned());
    vec![
        format!(r"{windir}\Fonts\msyhbd.ttc"),
        format!(r"{windir}\Fonts\msyhbd.ttf"),
        format!(r"{windir}\Fonts\simhei.ttf"),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc".to_owned(),
    ]
}

fn load_first(candidates: &[String]) -> Option<Vec<u8>> {
    candidates.iter().find_map(|path| fs::read(path).ok())
}

fn build_visuals() -> Visuals {
    let mut visuals = Visuals::light();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_rounding = Rounding::same(10.0);
    visuals.menu_rounding = Rounding::same(8.0);
    visuals.extreme_bg_color = SURFACE;
    visuals.faint_bg_color = SURFACE_ALT;
    visuals.code_bg_color = SURFACE_ALT;
    visuals.hyperlink_color = PRIMARY;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = ERROR;
    visuals.selection.bg_fill = SELECTION;
    visuals.selection.stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.button_frame = true;
    visuals.striped = false;

    let rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive = WidgetVisuals {
        bg_fill: SURFACE,
        weak_bg_fill: SURFACE,
        bg_stroke: Stroke::new(1.0_f32, BORDER),
        rounding,
        fg_stroke: Stroke::new(1.0_f32, TEXT),
        expansion: 0.0,
    };
    visuals.widgets.inactive = WidgetVisuals {
        bg_fill: SURFACE,
        weak_bg_fill: SURFACE,
        bg_stroke: Stroke::new(1.0_f32, BORDER_STRONG),
        rounding,
        fg_stroke: Stroke::new(1.0_f32, TEXT),
        expansion: 0.0,
    };
    visuals.widgets.hovered = WidgetVisuals {
        bg_fill: SURFACE_ALT,
        weak_bg_fill: SURFACE_ALT,
        bg_stroke: Stroke::new(1.0_f32, PRIMARY),
        rounding,
        fg_stroke: Stroke::new(1.0_f32, TEXT),
        expansion: 0.0,
    };
    visuals.widgets.active = WidgetVisuals {
        bg_fill: PRIMARY_SOFT,
        weak_bg_fill: PRIMARY_SOFT,
        bg_stroke: Stroke::new(1.0_f32, PRIMARY),
        rounding,
        fg_stroke: Stroke::new(1.0_f32, PRIMARY),
        expansion: 0.0,
    };
    visuals.widgets.open = visuals.widgets.hovered;
    visuals
}

/// 应用图标边长（与 assets/icon.png 一致）。
pub const LOGO_SIZE: usize = 192;
/// assets/icon.png 解码后的 RGBA 像素，编译期嵌入。
const LOGO_RGBA: &[u8] = include_bytes!("../../assets/icon.rgba");

/// 窗口/任务栏图标：来自 assets/icon.png（与 exe 资源图标、托盘图标同一图案）。
pub fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: LOGO_RGBA.to_vec(),
        width: LOGO_SIZE as u32,
        height: LOGO_SIZE as u32,
    }
}

/// 界面内使用的 Logo 纹理（顶栏品牌图标与关于窗口共用）。
pub fn logo_texture(ctx: &Context) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied([LOGO_SIZE, LOGO_SIZE], LOGO_RGBA);
    ctx.load_texture("app_logo", image, egui::TextureOptions::LINEAR)
}

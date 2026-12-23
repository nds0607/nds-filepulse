//! 「关于」对话框：应用图标、名称与版本、作者与博客信息。

use eframe::egui::{self, Align2, Context, RichText, Sense, Stroke, Vec2};

use super::app::FilePulseApp;
use super::theme::*;
use super::widgets::{button, ButtonStyle};
use crate::tray;

pub const AUTHOR: &str = "牛哲";
pub const BLOG: &str = "blog.wcld.top";
const BLOG_URL: &str = "https://blog.wcld.top";

/// 在居中窗口展示关于信息；由托盘菜单「关于」或应用内部触发。
pub fn show(ctx: &Context, app: &mut FilePulseApp) {
    if !app.show_about {
        return;
    }
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        app.show_about = false;
        return;
    }
    let mut open = true;
    egui::Window::new("关于")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([312.0, 0.0])
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                let icon = egui::Image::new((app.logo.id(), Vec2::splat(84.0)))
                    .fit_to_exact_size(Vec2::splat(84.0))
                    .rounding(42.0);
                ui.add(icon);
                ui.add_space(6.0);
                ui.label(RichText::new("文件哨兵 FilePulse").font(bold(19.0)).color(TEXT));
                ui.label(
                    RichText::new(format!("版本 {}", env!("CARGO_PKG_VERSION")))
                        .font(regular(12.5))
                        .color(TEXT_MUTED),
                );
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new(format!("作者：{AUTHOR}")).font(regular(14.0)).color(TEXT));
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("博客：").font(regular(14.0)).color(TEXT));
                    let link = ui
                        .add(egui::Label::new(
                            RichText::new(BLOG).font(regular(14.0)).color(PRIMARY),
                        )
                        .sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("点击在浏览器中打开博客");
                    let underline = Stroke::new(1.0_f32, PRIMARY);
                    ui.painter().line_segment(
                        [
                            egui::pos2(link.rect.left(), link.rect.bottom() - 1.0),
                            egui::pos2(link.rect.right(), link.rect.bottom() - 1.0),
                        ],
                        underline,
                    );
                    if link.clicked() {
                        tray::open_url(BLOG_URL);
                    }
                });
                ui.add_space(12.0);
                if button(ui, "确定", ButtonStyle::Primary, true).clicked() {
                    app.show_about = false;
                }
                ui.add_space(2.0);
            });
        });
    if !open {
        app.show_about = false;
    }
}

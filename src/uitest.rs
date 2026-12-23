//! 自动化界面验证辅助（仅在启用 Cargo feature `uitest` 时编译，不进入正式发布版本）。
//!
//! 设置环境变量 `FILEPULSE_UITEST_DIR=<目录>` 后，每约 400ms 通过 egui 的
//! `ViewportCommand::Screenshot` 读取当前帧像素并写出 `shot_NNN.bmp`，同时把最新文件路径
//! 写入 `latest.txt`。这样在无交互桌面（无法用 GDI 截屏）时也能核对界面渲染结果。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{ColorImage, Context, Event, ViewportCommand};

struct ShotState {
    dir: Option<PathBuf>,
    pending: bool,
    last: Instant,
    seq: usize,
}

static STATE: OnceLock<Mutex<ShotState>> = OnceLock::new();

pub fn tick(ctx: &Context) {
    let cell = STATE.get_or_init(|| {
        Mutex::new(ShotState {
            dir: std::env::var_os("FILEPULSE_UITEST_DIR").map(PathBuf::from),
            pending: false,
            last: Instant::now() - Duration::from_secs(1),
            seq: 0,
        })
    });
    let mut st = cell.lock().expect("uitest state poisoned");
    let Some(dir) = st.dir.clone() else { return };
    let shot: Option<ColorImage> = ctx.input(|input| {
        input.events.iter().find_map(|event| match event {
            Event::Screenshot { image, .. } => Some((**image).clone()),
            _ => None,
        })
    });
    if let Some(image) = shot {
        let path = dir.join(format!("shot_{:03}.bmp", st.seq));
        st.seq += 1;
        if write_bmp(&path, &image).is_ok() {
            let _ = fs::write(dir.join("latest.txt"), path.display().to_string());
        }
        st.pending = false;
    }
    if !st.pending && st.last.elapsed() >= Duration::from_millis(400) {
        st.pending = true;
        st.last = Instant::now();
        ctx.send_viewport_cmd(ViewportCommand::Screenshot);
        ctx.request_repaint();
    }
}

fn write_bmp(path: &Path, image: &ColorImage) -> std::io::Result<()> {
    let (width, height) = (image.size[0], image.size[1]);
    let row_bytes = (width * 3 + 3) & !3;
    let pixel_bytes = row_bytes * height;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for y in (0..height).rev() {
        let mut written = 0usize;
        for x in 0..width {
            let pixel = image.pixels[y * width + x];
            out.push(pixel.b());
            out.push(pixel.g());
            out.push(pixel.r());
            written += 3;
        }
        while written < row_bytes {
            out.push(0);
            written += 1;
        }
    }
    fs::write(path, out)
}

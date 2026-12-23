//! Windows 系统托盘（入口）：托盘句柄、与 UI 线程共享的状态、窗口显示/退出控制。
//!
//! 托盘运行在独立线程的隐藏窗口中（实现见 `window.rs`）；主窗口的隐藏/恢复直接调用 Win32，
//! 对 egui 事件循环透明；"关于"与"退出"以标志位交给 UI 线程处理。

mod window;

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::thread::JoinHandle;

use eframe::egui;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, IsWindowVisible, PostMessageW, SetForegroundWindow, ShowWindow,
    SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE,
};

pub const APP_TITLE: &str = "文件哨兵 FilePulse";
pub(super) const ID_SHOW: u32 = 1;
pub(super) const ID_ABOUT: u32 = 2;
pub(super) const ID_QUIT: u32 = 3;

pub(super) struct Shared {
    pub(super) ctx: egui::Context,
    pub(super) main_hwnd: AtomicIsize,
    pub(super) tray_hwnd: AtomicIsize,
    pub(super) icon: AtomicIsize,
    pub(super) taskbar_message: AtomicU32,
    pub(super) about: AtomicBool,
    pub(super) quit: AtomicBool,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

pub(super) fn shared() -> Option<&'static Shared> {
    SHARED.get()
}

/// 托盘句柄：持有后台线程，退出时发送关闭消息并回收托盘图标。
pub struct TrayHandle {
    join: Option<JoinHandle<()>>,
}

impl TrayHandle {
    /// 创建托盘图标并启动托盘线程；已初始化或线程创建失败时返回 None（不影响主功能）。
    pub fn init(ctx: &egui::Context) -> Option<Self> {
        let main = find_main_window();
        let state = Shared {
            ctx: ctx.clone(),
            main_hwnd: AtomicIsize::new(main as isize),
            tray_hwnd: AtomicIsize::new(0),
            icon: AtomicIsize::new(0),
            taskbar_message: AtomicU32::new(0),
            about: AtomicBool::new(false),
            quit: AtomicBool::new(false),
        };
        SHARED.set(state).ok()?;
        let join = std::thread::Builder::new()
            .name("filepulse-tray".to_owned())
            .spawn(window::tray_thread)
            .ok()?;
        Some(Self { join: Some(join) })
    }

    /// 主窗口被最小化时将其隐藏到托盘（只保留右下角图标）；返回是否执行了隐藏。
    pub fn hide_if_minimized(&self) -> bool {
        let Some(s) = shared() else { return false };
        let hwnd = ensure_main_window(s);
        if hwnd.is_null() {
            return false;
        }
        unsafe {
            if IsIconic(hwnd) != 0 && IsWindowVisible(hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
                return true;
            }
        }
        false
    }

    /// 托盘菜单点击「关于」后置位，由 UI 线程取走并弹出关于窗口。
    pub fn take_about(&self) -> bool {
        shared().is_some_and(|s| s.about.swap(false, Ordering::AcqRel))
    }

    /// 托盘菜单点击「退出程序」后置位，由 UI 线程正常关闭窗口（触发退出日志）。
    pub fn take_quit(&self) -> bool {
        shared().is_some_and(|s| s.quit.swap(false, Ordering::AcqRel))
    }

    pub fn shutdown(mut self) {
        if let Some(join) = self.join.take() {
            if let Some(s) = shared() {
                let hwnd = s.tray_hwnd.load(Ordering::Acquire) as HWND;
                if !hwnd.is_null() {
                    unsafe {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
            }
            let _ = join.join();
        }
    }
}

/// 用系统默认浏览器打开外部链接（博客地址）。
pub fn open_url(url: &str) {
    let verb = wide("open");
    let target = wide(url);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn find_main_window() -> HWND {
    let title = wide(APP_TITLE);
    unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) }
}

fn ensure_main_window(s: &Shared) -> HWND {
    let raw = s.main_hwnd.load(Ordering::Acquire) as HWND;
    if !raw.is_null() {
        return raw;
    }
    let hwnd = find_main_window();
    s.main_hwnd.store(hwnd as isize, Ordering::Release);
    hwnd
}

pub(super) fn handle_command(id: u32, s: &Shared) {
    match id {
        ID_SHOW => show_main_window(s),
        ID_ABOUT => {
            show_main_window(s);
            s.about.store(true, Ordering::Release);
            s.ctx.request_repaint();
        }
        ID_QUIT => {
            // 窗口隐藏在托盘时 egui 不再出帧，因此先恢复窗口再置退出标志，保证 UI 线程能处理关闭并写退出日志。
            show_main_window(s);
            s.quit.store(true, Ordering::Release);
            s.ctx.request_repaint();
        }
        _ => {}
    }
}

/// 从任意线程恢复并聚焦主窗口（主窗口被隐藏到托盘或最小化时均适用）。
fn show_main_window(s: &Shared) {
    let hwnd = ensure_main_window(s);
    if hwnd.is_null() {
        return;
    }
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
    s.ctx.request_repaint();
}

//! 托盘隐藏窗口、图标注册与弹出菜单的 Win32 实现（运行在独立托盘线程）。

use std::mem::size_of;

use windows_sys::Win32::Foundation::{HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, LoadImageW,
    MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, WNDCLASSEXW,
    IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXSMICON, SM_CYSMICON, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TPM_TOPALIGN, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
};

use super::{handle_command, shared, wide, APP_TITLE, ID_ABOUT, ID_QUIT, ID_SHOW};

const TRAY_CLASS: &str = "FilePulseTrayWindow";
const TRAY_UID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const ICON_RESOURCE_ID: usize = 1;

pub(super) fn tray_thread() {
    let Some(s) = shared() else { return };
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        s.taskbar_message.store(taskbar, std::sync::atomic::Ordering::Release);
        let class_name = wide(TRAY_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);
        let title = wide(APP_TITLE);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        s.tray_hwnd.store(hwnd as isize, std::sync::atomic::Ordering::Release);
        let icon = load_tray_icon(instance);
        if !icon.is_null() {
            s.icon.store(icon as isize, std::sync::atomic::Ordering::Release);
            add_icon(hwnd, icon);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        remove_icon(hwnd);
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
}

unsafe fn load_tray_icon(instance: HMODULE) -> HICON {
    let cx = GetSystemMetrics(SM_CXSMICON);
    let cy = GetSystemMetrics(SM_CYSMICON);
    let resource = ICON_RESOURCE_ID as *const u16;
    LoadImageW(instance as HINSTANCE, resource, IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR) as HICON
}

fn make_nid(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = icon;
    for (slot, ch) in nid.szTip.iter_mut().zip(APP_TITLE.encode_utf16()) {
        *slot = ch;
    }
    nid
}

fn add_icon(hwnd: HWND, icon: HICON) {
    if icon.is_null() {
        return;
    }
    let nid = make_nid(hwnd, icon);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_icon(hwnd: HWND) {
    let nid = make_nid(hwnd, std::ptr::null_mut());
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(s) = shared() else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    if msg == WM_TRAY {
        let event = (lparam & 0xFFFF) as u32;
        if matches!(event, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) {
            show_menu(hwnd);
        }
        return 0;
    }
    if msg == WM_COMMAND {
        handle_command((wparam & 0xFFFF) as u32, s);
        return 0;
    }
    let taskbar = s.taskbar_message.load(std::sync::atomic::Ordering::Acquire);
    if taskbar != 0 && msg == taskbar {
        // 资源管理器重启后重新注册托盘图标。
        add_icon(hwnd, s.icon.load(std::sync::atomic::Ordering::Acquire) as HICON);
        return 0;
    }
    match msg {
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let show = wide("显示主界面");
    let about = wide("关于");
    let quit = wide("退出程序");
    AppendMenuW(menu, MF_STRING, ID_SHOW as usize, show.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, ID_ABOUT as usize, about.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, ID_QUIT as usize, quit.as_ptr());
    let mut point = POINT { x: 0, y: 0 };
    GetCursorPos(&mut point);
    SetForegroundWindow(hwnd);
    let command = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN,
        point.x,
        point.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    if command != 0 {
        if let Some(s) = shared() {
            handle_command(command as u32, s);
        }
    }
}

//! Windows 平台集成：单实例、系统托盘、主窗口隐藏 / 唤回。
//!
//! 系统通知与打开链接由 GPUI 自带能力处理，不在这里重复实现。

use std::path::PathBuf;

pub const APP_ID: &str = "com.muedsa.multiple-jenkins-build-pipeline-tool";
pub const APP_NAME: &str = "Jenkins 发布管道";

/// 配置目录：和旧版 Tauri 的 app_data_dir 保持一致，升级后配置不丢。
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join(APP_ID);
        }
    }
    std::env::temp_dir().join(APP_ID)
}

#[cfg(windows)]
mod imp {
    // 本模块里的 Win32 回调函数都显式标了 unsafe，调用位置也都在 unsafe 块中。
    #![allow(unsafe_op_in_unsafe_fn)]

    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::time::Duration;

    use async_channel::Sender;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT,
        WPARAM,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
        WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, IsIconic,
        LoadIconW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
        RegisterWindowMessageW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
        TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN, TrackPopupMenu,
        TranslateMessage, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_NULL,
        WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };

    use crate::backend::AppEvent;

    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static QUITTING: AtomicBool = AtomicBool::new(false);
    static TRAY_TX: OnceLock<Sender<AppEvent>> = OnceLock::new();

    const MUTEX_NAME: &str = "Local\\com.muedsa.multiple-jenkins-build-pipeline-tool.instance";
    const SHOW_EVENT_NAME: &str = "Local\\com.muedsa.multiple-jenkins-build-pipeline-tool.show";
    const TRAY_CLASS: &str = "JenkinsBuildPipelineTrayWindow";
    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
    const MENU_SHOW: u32 = 1001;
    const MENU_QUIT: u32 = 1002;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 单实例句柄：进程存活期间保持不关闭，用来占住互斥量。
    pub struct SingleInstance {
        mutex: isize,
        event: isize,
    }

    impl Drop for SingleInstance {
        fn drop(&mut self) {
            unsafe {
                if self.mutex != 0 {
                    CloseHandle(self.mutex as HANDLE);
                }
                if self.event != 0 {
                    CloseHandle(self.event as HANDLE);
                }
            }
        }
    }

    /// 第一个实例返回守卫；若是第二个实例则唤回已有窗口后直接退出进程。
    pub fn acquire_single_instance() -> Option<SingleInstance> {
        unsafe {
            let mutex_name = wide(MUTEX_NAME);
            let mutex = CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
            let err = GetLastError();
            if !mutex.is_null() && err == ERROR_ALREADY_EXISTS {
                // 已有实例在跑：通知它把窗口唤回前台，然后自己退出。
                let event_name = wide(SHOW_EVENT_NAME);
                for _ in 0..100 {
                    let ev = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
                    if !ev.is_null() {
                        SetEvent(ev);
                        CloseHandle(ev);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                let args: Vec<String> = std::env::args().skip(1).collect();
                let cwd = std::env::current_dir()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                eprintln!(
                    "[single-instance] 程序已在运行，第二个实例已退出；参数 {args:?}，工作目录 {cwd}"
                );
                CloseHandle(mutex);
                std::process::exit(0);
            }
            if mutex.is_null() {
                return None;
            }
            let event_name = wide(SHOW_EVENT_NAME);
            let event = CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr());
            if event.is_null() {
                CloseHandle(mutex);
                return None;
            }
            Some(SingleInstance {
                mutex: mutex as isize,
                event: event as isize,
            })
        }
    }

    /// 后台线程等待「唤回窗口」事件（自动复位）。
    pub fn watch_single_instance(instance: &SingleInstance, tx: Sender<AppEvent>) {
        let event = instance.event;
        let spawned = std::thread::Builder::new()
            .name("single-instance-watch".into())
            .spawn(move || unsafe {
                let ev = event as HANDLE;
                loop {
                    let r = WaitForSingleObject(ev, INFINITE);
                    if r != 0 {
                        break;
                    }
                    show_main_window();
                    let _ = tx.send_blocking(AppEvent::ShowMainWindow);
                }
            });
        if let Err(e) = spawned {
            eprintln!("[single-instance] 启动监听线程失败：{e}");
        }
    }

    /// 记录 GPUI 主窗口的原生句柄，供托盘与单实例线程唤回 / 隐藏。
    pub fn remember_window(window: &gpui_kit::Window) {
        if let Ok(handle) = HasWindowHandle::window_handle(window) {
            if let RawWindowHandle::Win32(win) = handle.as_raw() {
                MAIN_HWND.store(win.hwnd.get(), Ordering::SeqCst);
            }
        }
    }

    pub fn is_quitting() -> bool {
        QUITTING.load(Ordering::SeqCst)
    }

    pub fn set_quitting() {
        QUITTING.store(true, Ordering::SeqCst);
    }

    /// 关闭按钮触发的隐藏：只藏窗口，程序继续在托盘里跑。
    pub fn hide_main_window() {
        let h = MAIN_HWND.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                ShowWindow(h as HWND, SW_HIDE);
            }
        }
    }

    /// 把主窗口显示并唤到前台（最小化时先还原）。
    pub fn show_main_window() {
        let h = MAIN_HWND.load(Ordering::SeqCst);
        if h == 0 {
            return;
        }
        unsafe {
            let hwnd = h as HWND;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            SetForegroundWindow(hwnd);
        }
    }

    fn load_tray_icon() -> HICON {
        const ICO: &[u8] = include_bytes!("../assets/icon.ico");
        unsafe {
            if ICO.len() >= 6 {
                let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
                let mut best: Option<(u32, usize, usize)> = None;
                for i in 0..count {
                    let e = 6 + i * 16;
                    if e + 16 > ICO.len() {
                        break;
                    }
                    let w = if ICO[e] == 0 { 256 } else { ICO[e] as u32 };
                    let h = if ICO[e + 1] == 0 {
                        256
                    } else {
                        ICO[e + 1] as u32
                    };
                    let size =
                        u32::from_le_bytes([ICO[e + 8], ICO[e + 9], ICO[e + 10], ICO[e + 11]])
                            as usize;
                    let off =
                        u32::from_le_bytes([ICO[e + 12], ICO[e + 13], ICO[e + 14], ICO[e + 15]])
                            as usize;
                    if off + size > ICO.len() {
                        continue;
                    }
                    if w == 32 && h == 32 {
                        best = Some((u32::MAX, off, size));
                        break;
                    }
                    let area = w * h;
                    if best.map_or(true, |(a, _, _)| area > a) {
                        best = Some((area, off, size));
                    }
                }
                if let Some((_, off, size)) = best {
                    let data = ICO[off..off + size].to_vec();
                    let icon = CreateIconFromResourceEx(
                        data.as_ptr(),
                        size as u32,
                        1,
                        0x0003_0000,
                        0,
                        0,
                        0,
                    );
                    if !icon.is_null() {
                        return icon;
                    }
                }
            }
            // 兜底：使用 exe 内嵌图标（由资源脚本写入）
            LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as *const u16)
        }
    }

    unsafe fn add_icon(hwnd: HWND, hicon: HICON) {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = hicon;
        let tip = wide(crate::platform::APP_NAME);
        let n = tip.len().min(127);
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }

    unsafe fn remove_icon(hwnd: HWND) {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }

    unsafe fn show_tray_menu(hwnd: HWND) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let show_label = wide("显示主窗口");
        let quit_label = wide("退出程序");
        AppendMenuW(menu, MF_STRING, MENU_SHOW as usize, show_label.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, quit_label.as_ptr());
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match cmd as u32 {
            MENU_SHOW => {
                show_main_window();
                if let Some(tx) = TRAY_TX.get() {
                    let _ = tx.try_send(AppEvent::ShowMainWindow);
                }
            }
            MENU_QUIT => {
                if let Some(tx) = TRAY_TX.get() {
                    let _ = tx.try_send(AppEvent::Quit);
                }
            }
            _ => {}
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let taskbar_created = TASKBAR_CREATED.load(Ordering::SeqCst);
        if taskbar_created != 0 && msg == taskbar_created {
            // 资源管理器重启后重新挂上托盘图标。
            add_icon(hwnd, load_tray_icon());
            return 0;
        }
        if msg == WM_TRAY_CALLBACK {
            match (lparam as u32) & 0xFFFF {
                WM_LBUTTONUP => {
                    show_main_window();
                    if let Some(tx) = TRAY_TX.get() {
                        let _ = tx.try_send(AppEvent::ShowMainWindow);
                    }
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => show_tray_menu(hwnd),
                _ => {}
            }
            return 0;
        }
        match msg {
            WM_CLOSE => {
                remove_icon(hwnd);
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

    /// 后台线程创建隐藏窗口并挂托盘图标，自带消息循环。
    pub fn spawn_tray(tx: Sender<AppEvent>) {
        let _ = TRAY_TX.set(tx);
        let spawned = std::thread::Builder::new()
            .name("system-tray".into())
            .spawn(|| unsafe {
                let hinstance = GetModuleHandleW(std::ptr::null());
                let class_name = wide(TRAY_CLASS);
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(tray_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class_name.as_ptr(),
                };
                RegisterClassW(&wc);
                let title = wide(TRAY_CLASS);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    eprintln!("[tray] 创建托盘窗口失败");
                    return;
                }
                TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
                let tbc_name = wide("TaskbarCreated");
                let tbc = RegisterWindowMessageW(tbc_name.as_ptr());
                TASKBAR_CREATED.store(tbc, Ordering::SeqCst);
                add_icon(hwnd, load_tray_icon());
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                TRAY_HWND.store(0, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            eprintln!("[tray] 创建托盘失败：{e}");
        }
    }

    /// 请求托盘线程退出并移除托盘图标。
    pub fn shutdown_tray() {
        let h = TRAY_HWND.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                PostMessageW(h as HWND, WM_CLOSE, 0, 0);
            }
        }
    }

    type HICON = *mut c_void;
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use imp::{
    SingleInstance, acquire_single_instance, hide_main_window, is_quitting, remember_window,
    set_quitting, show_main_window, shutdown_tray, spawn_tray, watch_single_instance,
};

#[cfg(not(windows))]
mod stub {
    use async_channel::Sender;

    use crate::backend::AppEvent;

    #[derive(Default)]
    pub struct SingleInstance;

    pub fn acquire_single_instance() -> Option<SingleInstance> {
        Some(SingleInstance)
    }

    pub fn watch_single_instance(_instance: &SingleInstance, _tx: Sender<AppEvent>) {}

    pub fn remember_window(_window: &gpui_kit::Window) {}

    pub fn is_quitting() -> bool {
        false
    }

    pub fn set_quitting() {}

    pub fn hide_main_window() {}

    pub fn show_main_window() {}

    pub fn spawn_tray(_tx: Sender<AppEvent>) {}

    pub fn shutdown_tray() {}
}

#[cfg(not(windows))]
#[allow(unused_imports)]
pub use stub::{
    SingleInstance, acquire_single_instance, hide_main_window, is_quitting, remember_window,
    set_quitting, show_main_window, shutdown_tray, spawn_tray, watch_single_instance,
};

//! 多 Jenkins 发布管道工具 —— GPUI 桌面版入口。

// release 构建不弹控制台窗口；debug 保留控制台方便看日志。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_view;
mod backend;
mod icons;
mod platform;
mod theme;
mod widgets;

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;

use app_view::AppView;
use backend::Backend;

fn main() {
    // 单实例：第二个实例唤回第一个实例的窗口后自己退出。
    let single_instance = platform::acquire_single_instance();

    let (tx, rx) = backend::channel();
    if let Some(instance) = &single_instance {
        platform::watch_single_instance(instance, tx.clone());
    }

    let data_dir = platform::data_dir();
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        eprintln!("[startup] 创建配置目录失败：{e}");
    }
    let backend = match Backend::new(&data_dir, tx.clone()) {
        Ok(backend) => Arc::new(backend),
        Err(e) => {
            eprintln!("[startup] 启动失败：{e}");
            return;
        }
    };

    let tray_tx = tx.clone();
    platform::spawn_tray(tray_tx);

    let app_backend = backend.clone();
    gpui_kit::application()
        .with_assets(icons::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply(cx);
            cx.set_app_identity(platform::APP_ID, platform::APP_NAME);

            let bounds = Bounds::centered(None, size(px(1220.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.), px(620.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Jenkins 发布管道".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            let view_backend = app_backend.clone();
            let events = rx.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                platform::remember_window(window);
                // 点窗口关闭按钮只隐藏到托盘，真正退出走托盘菜单。
                window.on_window_should_close(cx, |_window, _cx| {
                    if platform::is_quitting() || !cfg!(windows) {
                        return true;
                    }
                    platform::hide_main_window();
                    false
                });
                cx.new(|cx| AppView::new(window, cx, view_backend.clone(), events.clone()))
            })
            .detach_and_log_err(cx);
        });

    platform::shutdown_tray();
    drop(single_instance);
    let _ = backend;
}

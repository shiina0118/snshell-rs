#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

extern crate gpui_kit as gpui;

mod assets;
mod win_icon;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;
use snshell_core::{AppConfig, ThemePreference};
use snshell_ui::{
    CloseActiveTab, NewHostConnection, SnShellWorkbench, ToggleHostSidebar, ToggleSftpDrawer,
};
use tracing_subscriber::EnvFilter;

actions!(snshell, [QuitApp]);

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn main() {
    init_tracing();
    tracing::info!("Starting SnShell-RS (Monochrome Arc UI + live russh SSHv2)...");

    let config = AppConfig::load_or_default();

    gpui_kit::application()
        .with_assets(assets::SnShellAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            match config.theme {
                ThemePreference::Dark => Theme::change(ThemeMode::Dark, None, cx),
                ThemePreference::Light => Theme::change(ThemeMode::Light, None, cx),
            }

            cx.bind_keys([
                KeyBinding::new("ctrl-q", QuitApp, None),
                KeyBinding::new("ctrl-b", ToggleHostSidebar, None),
                KeyBinding::new("ctrl-e", ToggleSftpDrawer, None),
                KeyBinding::new("ctrl-t", NewHostConnection, None),
                KeyBinding::new("ctrl-w", CloseActiveTab, None),
            ]);
            cx.on_action(|_: &QuitApp, cx| cx.quit());

            let bounds = Bounds::centered(None, size(px(1340.), px(840.)), cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("snshell".into()),
                    ..TitleBar::title_bar_options()
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.), px(580.))),
                ..TitleBar::window_options()
            };

            let app_config = config.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                win_icon::apply_process_window_icons();
                cx.new(|cx| SnShellWorkbench::new(app_config, window, cx))
            })
            .detach_and_log_err(cx);
        });
}

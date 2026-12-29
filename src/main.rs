//! Desktop Themes: a Windows 95/98 theme manager for XFCE.

mod app;
mod art;
mod demo;
mod i18n;
mod library;
mod parse;
mod register;
mod sound;
mod theme;
mod ui;
mod xfce;

use eframe::egui;

fn main() -> eframe::Result {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("xfce-plus {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let strings = i18n::Strings::load(i18n::Language::from_env());
    let notice = register::register()
        .err()
        .map(|error| vec![strings.register_failed.clone(), error.to_string()]);
    let viewport = egui::ViewportBuilder::default()
        .with_title(&strings.window_title)
        .with_app_id("xfce-plus")
        .with_inner_size(app::WINDOW_SIZE)
        .with_resizable(false)
        // The title bar is part of the replicated interface.
        .with_decorations(false)
        .with_icon(egui::IconData {
            rgba: art::app_icon().to_rgba(),
            width: 16,
            height: 16,
        });
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "xfce-plus",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx, strings, notice)?))),
    )
}

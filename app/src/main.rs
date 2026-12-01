//! PicBrnCraft: programador PIC para placas K150 y compatibles. Reemplaza por completo
//! a MicroBrn: no lo ejecuta ni lee nada de su carpeta.
//!
//! * Sin argumentos: abre la ventana.
//! * `--screenshot archivo.png`: abre la ventana sin foco, dibuja ~120 cuadros,
//!   guarda una captura y sale.
//! * `cli ...`: línea de comandos (la usa la extensión de VS Code).

// Nunca abre una ventana de comandos, tampoco compilado en debug.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[macro_use]
mod i18n;

mod builtin_chips;
mod chip_editor;
mod chipdb;
mod cli;
mod drvinstall;
mod favorites;
mod firmware;
mod fonts;
mod fusehelp;
mod gui;
mod hexfile;
mod icon;
mod icsp;
mod notes;
mod ops;
mod pl2303;
mod protocol;
mod settings;
mod sim;
mod splash;
mod status;

use std::path::PathBuf;

fn main() {
    // antes de mostrar o escribir nada
    i18n::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // en debug, lanzado desde una terminal, los errores y pánicos se siguen viendo en ella
    if cfg!(debug_assertions) {
        attach_console();
    }
    if args.first().map(|a| a == "cli").unwrap_or(false) {
        attach_console();
        std::process::exit(cli::main(&args[1..]));
    }
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);

    // en las capturas no se muestra, salvo que se pida para verlo (entonces se queda fijo)
    let hold = std::env::var("PICBRNCRAFT_WIZARD").as_deref() == Ok("splash");
    if screenshot.is_none() || hold {
        splash::show(hold);
        splash::progress(15);
    }

    if screenshot.is_none() {
        START_MAXIMIZED.store(take_saved_maximized("PicBrnCraft"), std::sync::atomic::Ordering::Relaxed);
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(gui::window_title())
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([900.0, 600.0])
        .with_icon(egui::IconData { rgba: icon::render(64), width: 64, height: 64 });
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions {
        viewport,
        run_and_return: false,
        #[cfg(target_os = "macos")]
        event_loop_builder: if screenshot.is_some() {
            Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }))
        } else {
            None
        },
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("PicBrnCraft", options, Box::new(move |cc| Ok(Box::new(gui::App::new(cc, screenshot))))) {
        eprintln!("{}", tf!("No se pudo abrir la ventana: {e}", "Could not open the window: {e}", e = e));
        std::process::exit(1);
    }
}

/// La ventana debe abrirse maximizada (la última sesión terminó así). `gui::App` la maximiza en su
/// primer cuadro; no se le pide a eframe al crearla (ver `take_saved_maximized`).
pub static START_MAXIMIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// eframe restaura la ventana creándola **oculta y maximizada a la vez**; en Windows eso la muestra y
/// la oculta varias veces en los primeros 200 ms, un parpadeo de pantalla completa alrededor del
/// splash. Para evitarlo se quita `maximized:true` del estado guardado (`app.ron`) antes de abrirla y se
/// devuelve si lo tenía; al cerrar, eframe vuelve a guardar el estado real. Si el archivo no existe o su
/// formato cambia, no se toca nada y la ventana se abre como antes.
fn take_saved_maximized(app_id: &str) -> bool {
    let Some(path) = eframe::storage_dir(app_id).map(|d| d.join("app.ron")) else { return false };
    let Ok(text) = std::fs::read_to_string(&path) else { return false };
    let Some(start) = text.find("\"window\"") else { return false };
    let end = text[start..].find('\n').map_or(text.len(), |n| start + n);
    let line = &text[start..end];
    if !line.contains("maximized:true") {
        return false;
    }
    let fixed = format!("{}{}{}", &text[..start], line.replacen("maximized:true", "maximized:false", 1), &text[end..]);
    // Si no se puede reescribir, mejor no tocar nada: la ventana se abre como antes.
    std::fs::write(&path, fixed).is_ok()
}

/// En Windows (programa sin consola propia) se engancha a la consola que lo llamó, si la hay.
fn attach_console() {
    #[cfg(windows)]
    unsafe {
        extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        AttachConsole(0xFFFF_FFFF);
    }
}

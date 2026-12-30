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
mod chip_blanks;
mod chip_editor;
mod chip_updates;
mod chipdb;
mod cli;
mod configbits;
mod dfp;
mod diagnostics;
mod drvinstall;
mod favorites;
mod firmware;
mod fonts;
mod fusehelp;
mod gui;
mod hexdiff;
mod hexfile;
mod icon;
mod icsp;
mod notes;
mod ops;
mod pk3;
mod pk3_device;
mod pk3_firmware;
mod pk3_table;
mod pl2303;
mod protocol;
mod settings;
mod sim;
mod splash;
mod status;
mod update;

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_cli = args.first().is_some_and(|a| a == "cli");
    // en debug, lanzado desde una terminal, los errores y pánicos se siguen viendo en ella
    if cfg!(debug_assertions) || is_cli {
        attach_console();
    }
    diagnostics::init(if is_cli { "cli" } else { "gui" });
    i18n::init();
    if is_cli {
        let code = cli::main(&args[1..]);
        diagnostics::event(if code == 0 { "INFO" } else { "WARN" }, "session.exit", &format!("code={code}"));
        std::process::exit(code);
    }
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(PathBuf::from);

    // en las capturas no se muestra, salvo que se pida para verlo (entonces se queda fijo)
    let hold = std::env::var("PICBRNCRAFT_WIZARD").as_deref() == Ok("splash");
    if screenshot.is_none() || hold {
        splash::show(hold);
        splash::progress(15);
    }

    if screenshot.is_none() {
        START_MAXIMIZED.store(prepare_saved_window("PicBrnCraft"), std::sync::atomic::Ordering::Relaxed);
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
        diagnostics::event("ERROR", "gui.start", &e.to_string());
        eprintln!("{}", tf!("No se pudo abrir la ventana: {e}", "Could not open the window: {e}", e = e));
        std::process::exit(1);
    }
}

/// Qué hacer con el estado de ventana que eframe guardó en la sesión anterior.
#[derive(Debug, PartialEq)]
enum SavedWindow {
    /// Usable tal cual.
    Keep,
    /// Posición o tamaño absurdos: Windows guarda `-32000,-32000` y `0×0` si la app se cierra minimizada, y
    /// al restaurarlo la ventana sale como una ventanita de ~80×100 px en la esquina. Se descarta.
    Unusable,
    /// Estaba maximizada.
    Maximized,
}

fn classify_window(line: &str) -> SavedWindow {
    // `outer_position_pixels:Some((x:-8.0,y:-8.0))`, `inner_size_points:Some((x:1920.0,y:1009.0))`
    fn pair(line: &str, key: &str) -> Option<(f32, f32)> {
        let rest = &line[line.find(key)? + key.len()..];
        let (x, rest) = rest.split_once(",y:")?;
        Some((x.parse().ok()?, rest.split(')').next()?.parse().ok()?))
    }
    let far = |(x, y): (f32, f32)| x <= -10_000.0 || y <= -10_000.0;
    let tiny = |(w, h): (f32, f32)| w < 400.0 || h < 300.0;
    if pair(line, "outer_position_pixels:Some((x:").is_some_and(far) || pair(line, "inner_size_points:Some((x:").is_some_and(tiny) {
        SavedWindow::Unusable
    } else if line.contains("maximized:true") {
        SavedWindow::Maximized
    } else {
        SavedWindow::Keep
    }
}

/// La ventana debe abrirse maximizada (la última sesión terminó así). `gui::App` la maximiza en su
/// primer cuadro; no se le pide a eframe al crearla (ver `prepare_saved_window`).
pub static START_MAXIMIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Arregla en `app.ron` (el estado de ventana que guarda eframe) dos problemas de arranque y dice si hay
/// que maximizar:
/// * Si el estado es inservible (cerrada minimizada), se borra y la ventana se abre con su tamaño normal.
/// * eframe restaura una ventana maximizada creándola **oculta y maximizada a la vez**; en Windows eso la
///   muestra y la oculta varias veces en los primeros 200 ms, un parpadeo de pantalla completa alrededor del
///   splash. Se quita `maximized:true` antes de abrirla y la app la maximiza en su primer cuadro; al cerrar,
///   eframe vuelve a guardar el estado real.
///
/// Si el archivo no existe o su formato cambia, no se toca nada y la ventana se abre como antes.
fn prepare_saved_window(app_id: &str) -> bool {
    let Some(path) = eframe::storage_dir(app_id).map(|d| d.join("app.ron")) else { return false };
    let Ok(text) = std::fs::read_to_string(&path) else { return false };
    let Some(start) = text.find("\"window\"") else { return false };
    let end = text[start..].find('\n').map_or(text.len(), |n| start + n);
    let line = &text[start..end];
    let state = classify_window(line);
    let fixed = match state {
        SavedWindow::Keep => return false,
        // Se quita la línea entera (con su salto): cada entrada del mapa va en la suya.
        SavedWindow::Unusable => format!("{}{}", &text[..start], text.get(end + 1..).unwrap_or("")),
        SavedWindow::Maximized => format!("{}{}{}", &text[..start], line.replacen("maximized:true", "maximized:false", 1), &text[end..]),
    };
    // Si no se puede reescribir, mejor no tocar nada: la ventana se abre como antes.
    std::fs::write(&path, fixed).is_ok() && state == SavedWindow::Maximized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_closed_while_minimized_is_unusable() {
        let minimized = r#""window": "(inner_position_pixels:Some((x:-32000.0,y:-32000.0)),outer_position_pixels:Some((x:-32000.0,y:-32000.0)),fullscreen:false,maximized:false,inner_size_points:Some((x:0.0,y:0.0)))","#;
        assert_eq!(classify_window(minimized), SavedWindow::Unusable);
    }

    #[test]
    fn a_maximized_or_normal_window_is_kept_and_a_missing_one_is_not_touched() {
        let maximized = r#""window": "(inner_position_pixels:Some((x:0.0,y:23.0)),outer_position_pixels:Some((x:-8.0,y:-8.0)),fullscreen:false,maximized:true,inner_size_points:Some((x:1920.0,y:1009.0)))","#;
        assert_eq!(classify_window(maximized), SavedWindow::Maximized);
        let normal = r#""window": "(inner_position_pixels:Some((x:210.0,y:120.0)),outer_position_pixels:Some((x:200.0,y:90.0)),fullscreen:false,maximized:false,inner_size_points:Some((x:1180.0,y:760.0)))","#;
        assert_eq!(classify_window(normal), SavedWindow::Keep);
        assert_eq!(classify_window(r#""window": "(maximized:false)","#), SavedWindow::Keep, "formato desconocido: no se toca");
    }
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

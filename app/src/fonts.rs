//! Fuentes de la ventana: usa la tipografía del sistema (Segoe UI y Consolas en Windows,
//! Noto/DejaVu/Ubuntu/Liberation en Linux) y deja las que trae egui solo como respaldo
//! de glifos (flechas, símbolos, emoji). Si el sistema no tiene ninguna, no cambia nada.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Carpetas de fuentes por sistema; solo se leen, nunca se escribe en ellas.
fn font_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")).unwrap_or_else(|| "C:\\Windows".into());
        v.push(PathBuf::from(root).join("Fonts"));
    } else {
        for d in ["/usr/share/fonts", "/usr/local/share/fonts", "/run/host/fonts"] {
            v.push(PathBuf::from(d));
        }
        if let Some(h) = std::env::var_os("HOME") {
            v.push(PathBuf::from(&h).join(".local/share/fonts"));
            v.push(PathBuf::from(h).join(".fonts"));
        }
    }
    v
}

/// Busca por nombre de archivo (sin distinguir mayúsculas) hasta 3 niveles de profundidad.
fn find_file(dir: &Path, names: &[&str], depth: u8) -> Option<PathBuf> {
    let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    for n in names {
        for e in &entries {
            if e.file_name().to_string_lossy().eq_ignore_ascii_case(n) && e.path().is_file() {
                return Some(e.path());
            }
        }
    }
    if depth == 0 {
        return None;
    }
    for e in &entries {
        if e.path().is_dir() {
            if let Some(p) = find_file(&e.path(), names, depth - 1) {
                return Some(p);
            }
        }
    }
    None
}

/// Primer archivo que exista, respetando el orden de preferencia de `names`.
fn first_font(names: &[&str]) -> Option<Vec<u8>> {
    for d in font_dirs() {
        if let Some(p) = find_file(&d, names, 3) {
            if let Ok(b) = std::fs::read(&p) {
                return Some(b);
            }
        }
    }
    None
}

/// Instala las fuentes del sistema delante de las de egui.
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // Iconos de un solo estilo (Phosphor): igual en cualquier PC, sin depender de las fuentes de emoji del sistema.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    // Solo .ttf/.otf: egui no lee colecciones .ttc.
    let sans: &[&str] =
        &["segoeui.ttf", "NotoSans-Regular.ttf", "Ubuntu-R.ttf", "DejaVuSans.ttf", "LiberationSans-Regular.ttf", "Cantarell-Regular.otf"];
    let mono: &[&str] =
        &["consola.ttf", "UbuntuMono-R.ttf", "DejaVuSansMono.ttf", "LiberationMono-Regular.ttf", "NotoSansMono-Regular.ttf"];
    for (key, family, names) in
        [("sistema-sans", egui::FontFamily::Proportional, sans), ("sistema-mono", egui::FontFamily::Monospace, mono)]
    {
        if let Some(bytes) = first_font(names) {
            fonts.font_data.insert(key.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, key.to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

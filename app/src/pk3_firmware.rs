//! Firmware de familia del PICkit 3 (PIC18F, Midrange, Enhanced Midrange). Es de Microchip y no viene con
//! PicBrnCraft: se copia una vez desde `PICKIT3.jar` (o un `PK3AP_*.hex` suelto) a la carpeta de datos, y desde ahí
//! lo carga la propia app. Formato deducido de capturas (2026-12-29): se reproduce byte a byte.

use crate::protocol::Res;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Familias que se cargan: PIC18F, Midrange y Enhanced Midrange.
const FAMILIES: [u8; 3] = [0x05, 0x07, 0x09];

/// Zona del firmware de aplicación en el PIC24 del PICkit 3: instrucciones de 3 bytes desde 0xF000.
pub const ADDRESS: u32 = 0xF000;
pub const LENGTH: usize = 0x28800;

fn folder() -> PathBuf {
    crate::settings::data_dir().join("pk3-firmware")
}

fn cached(family: u8) -> PathBuf {
    folder().join(format!("PK3AP_{family:02}.hex"))
}

/// Los bytes que se mandan al PICkit 3. En el HEX cada instrucción ocupa 4 bytes y el cuarto no se envía; lo que no
/// está va en FF. Falla si no es el firmware de `family`.
pub fn image(hex: &str, family: u8) -> Res<Vec<u8>> {
    let bad =
        || tf!("No es el firmware de familia {family:02} del PICkit 3", "Not the PICkit 3 family {family:02} firmware", family = family);
    let map = crate::hexfile::parse_intel_hex(hex)?;
    let (start, end) = (2 * ADDRESS, 2 * ADDRESS + (LENGTH / 3 * 4) as u32);
    if map.keys().any(|&a| a < start || a >= end) {
        return Err(bad());
    }
    let image: Vec<u8> = (start..end).step_by(4).flat_map(|a| [a, a + 1, a + 2].map(|a| map.get(&a).copied().unwrap_or(0xFF))).collect();
    // Cabecera del firmware: 5A A5 00 y la familia.
    if image[..4] != [0x5A, 0xA5, 0x00, family] {
        return Err(bad());
    }
    Ok(image)
}

/// El firmware guardado; la primera vez se copia solo si hay un MPLAB X instalado del que leerlo (no se ejecuta).
pub fn load(family: u8) -> Res<Vec<u8>> {
    if !cached(family).is_file() {
        if let Some(jar) = installed_jar() {
            import(&jar)?;
        }
    }
    let hex = std::fs::read_to_string(cached(family)).map_err(|_| {
        tf!(
            "Falta el firmware de familia {family:02} del PICkit 3. Impórtelo una vez en Programador › Importar firmware del PICkit 3 (PICKIT3.jar de Microchip)",
            "The PICkit 3 family {family:02} firmware is missing. Import it once in Programmer › Import PICkit 3 firmware (Microchip's PICKIT3.jar)",
            family = family
        )
    })?;
    image(&hex, family)
}

/// Guarda los firmware que traiga `path` (un `.jar` o un `.hex`) y devuelve sus familias.
pub fn import(path: &Path) -> Res<Vec<u8>> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let mut found = Vec::new();
    if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("hex")) {
        let hex = std::fs::read_to_string(path).map_err(|e| fail(e.to_string()))?;
        if let Some(family) = FAMILIES.into_iter().find(|&f| image(&hex, f).is_ok()) {
            found.push((family, hex));
        }
    } else {
        let file = std::fs::File::open(path).map_err(|e| fail(e.to_string()))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| fail(e.to_string()))?;
        for family in FAMILIES {
            // La versión va en el nombre: se toma la más nueva.
            let prefix = format!("PK3AP_{family:02}_");
            let Some(name) = zip.file_names().filter_map(|n| n.ok()).filter(|n| n.starts_with(&prefix)).map(|n| n.to_string()).max() else {
                continue;
            };
            let mut hex = String::new();
            zip.by_name(&name).map_err(|e| fail(e.to_string()))?.read_to_string(&mut hex).map_err(|e| fail(e.to_string()))?;
            image(&hex, family)?;
            found.push((family, hex));
        }
    }
    if found.is_empty() {
        return Err(fail(t!("no trae firmware del PICkit 3", "it holds no PICkit 3 firmware").into()));
    }
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    for (family, hex) in &found {
        std::fs::write(cached(*family), hex).map_err(|e| e.to_string())?;
    }
    Ok(found.into_iter().map(|(family, _)| family).collect())
}

/// El `PICKIT3.jar` de un MPLAB X instalado, si lo hay.
fn installed_jar() -> Option<PathBuf> {
    let roots: Vec<PathBuf> = if cfg!(windows) {
        ('C'..='Z').map(|d| PathBuf::from(format!("{d}:\\Program Files\\Microchip\\MPLABX"))).collect()
    } else {
        vec!["/opt/microchip/mplabx".into()]
    };
    roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flat_map(|d| d.flatten())
        .map(|version| version.path().join("mplab_platform/mplablibs/modules/ext/PICKIT3.jar"))
        .filter(|jar| jar.is_file())
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_family_is_accepted_and_the_fourth_byte_is_dropped() {
        // Dos instrucciones en 0x1E000: 5A A5 00 · 05 02 03.
        let hex = ":020000040001F9\n:08E000005AA50000050203000F\n:00000001FF\n";
        let image_05 = image(hex, 5).unwrap();
        assert_eq!(image_05.len(), LENGTH);
        assert_eq!(&image_05[..7], [0x5A, 0xA5, 0x00, 0x05, 0x02, 0x03, 0xFF]);
        assert!(image(hex, 9).is_err());
    }
}

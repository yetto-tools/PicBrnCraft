//! Incrusta el ícono de PicBrnCraft en el .exe de Windows. El ícono se dibuja con
//! src/icon.rs (el mismo código que usa la ventana) en tamaños 16, 24, 32, 48, 64 y 256.

#[path = "src/icon.rs"]
mod icon;

use std::io::Write;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico_path = out.join("PicBrnCraft.ico");

    // Archivo .ico con varias imágenes PNG (formato válido desde Windows Vista).
    let sizes = [16u32, 24, 32, 48, 64, 256];
    let mut pngs = Vec::new();
    for &s in &sizes {
        let mut buf = Vec::new();
        let rgba = icon::render(s);
        image::ImageEncoder::write_image(
            image::codecs::png::PngEncoder::new(&mut buf),
            &rgba,
            s,
            s,
            image::ExtendedColorType::Rgba8,
        )
        .expect("png del ícono");
        pngs.push((s, buf));
    }
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(pngs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (s, data) in &pngs {
        let dim = if *s >= 256 { 0 } else { *s as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes()); // planos
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits por píxel
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &pngs {
        ico.extend_from_slice(data);
    }
    std::fs::write(&ico_path, &ico).expect("escribir .ico");

    let rc_path = out.join("PicBrnCraft.rc");
    let mut rc = std::fs::File::create(&rc_path).expect("escribir .rc");
    let ico_str = ico_path.display().to_string().replace('\\', "\\\\");
    writeln!(rc, "1 ICON \"{ico_str}\"").unwrap();
    writeln!(
        rc,
        "1 VERSIONINFO\nFILEVERSION {n}\nPRODUCTVERSION {n}\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"0C0A04B0\"\n  BEGIN\n   VALUE \"FileDescription\", \"PicBrnCraft - programador PIC para K150\"\n   VALUE \"ProductName\", \"PicBrnCraft\"\n   VALUE \"FileVersion\", \"{v}\"\n   VALUE \"ProductVersion\", \"{v}\"\n   VALUE \"OriginalFilename\", \"PicBrnCraft.exe\"\n  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x0C0A, 1200\n END\nEND",
        v = std::env::var("CARGO_PKG_VERSION").unwrap(),
        n = format!("{},{},{},0", env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"), env!("CARGO_PKG_VERSION_PATCH"))
    )
    .unwrap();
    drop(rc);
    let _ = embed_resource::compile(&rc_path, embed_resource::NONE);
}

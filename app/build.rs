//! Incrusta el ícono de PicBrnCraft en el .exe de Windows. El ícono se dibuja con
//! src/icon.rs (el mismo código que usa la ventana) en tamaños 16, 24, 32, 48, 64 y 256.

#[path = "src/icon.rs"]
mod icon;

use std::io::Write;
use std::path::PathBuf;

/// Todos los textos de `t!("español", "english")` y `tf!(...)` del código, para la plantilla de idiomas
/// (`PicBrnCraft cli lang-template`). Se leen del código fuente, así la plantilla nunca se queda atrás.
fn collect_strings(dir: &std::path::Path, out: &mut std::collections::BTreeMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            collect_strings(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") && path.file_name().is_some_and(|n| n != "i18n.rs") {
            if let Ok(src) = std::fs::read_to_string(&path) {
                scan_macros(&src, out);
            }
        }
    }
}

fn scan_macros(src: &str, out: &mut std::collections::BTreeMap<String, String>) {
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let start = if b[i..].starts_with(b"tf!(") {
            4
        } else if b[i..].starts_with(b"t!(") {
            3
        } else {
            i += 1;
            continue;
        };
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            i += 1;
            continue;
        }
        let mut j = i + start;
        let parsed = (|| {
            let (es, k) = literal(src, skip_ws(src, j))?;
            let k = skip_ws(src, k);
            if src.as_bytes().get(k) != Some(&b',') {
                return None;
            }
            let (en, k) = literal(src, skip_ws(src, k + 1))?;
            Some((es, en, k))
        })();
        if let Some((es, en, k)) = parsed {
            out.entry(es).or_insert(en);
            j = k;
        }
        i = j.max(i + 1);
    }
}

fn skip_ws(src: &str, mut i: usize) -> usize {
    while src.as_bytes().get(i).is_some_and(|c| c.is_ascii_whitespace()) {
        i += 1;
    }
    i
}

/// Lee un literal de texto (normal o crudo) en `i`; devuelve su valor y dónde termina.
fn literal(src: &str, i: usize) -> Option<(String, usize)> {
    let b = src.as_bytes();
    match *b.get(i)? {
        b'r' => {
            let mut j = i + 1;
            let mut hashes = 0;
            while b.get(j) == Some(&b'#') {
                hashes += 1;
                j += 1;
            }
            if b.get(j) != Some(&b'"') {
                return None;
            }
            let close = format!("\"{}", "#".repeat(hashes));
            let end = src[j + 1..].find(&close)? + j + 1;
            Some((src[j + 1..end].to_string(), end + close.len()))
        }
        b'"' => {
            let mut out = String::new();
            let mut chars = src[i + 1..].char_indices();
            while let Some((off, c)) = chars.next() {
                match c {
                    '"' => return Some((out, i + 1 + off + 1)),
                    '\\' => match chars.next()?.1 {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '0' => out.push('\0'),
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        '\'' => out.push('\''),
                        'x' => {
                            let h: String = [chars.next()?.1, chars.next()?.1].iter().collect();
                            out.push(u8::from_str_radix(&h, 16).ok()? as char);
                        }
                        'u' => {
                            chars.next()?; // {
                            let mut h = String::new();
                            loop {
                                match chars.next()?.1 {
                                    '}' => break,
                                    '_' => {}
                                    d => h.push(d),
                                }
                            }
                            out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                        }
                        '\n' | '\r' => {
                            // «\» al final de la línea: sigue en la próxima sin los espacios de la sangría
                            let mut rest = chars.clone().peekable();
                            while rest.peek().is_some_and(|(_, c)| c.is_whitespace()) {
                                rest.next();
                                chars.next();
                            }
                        }
                        _ => return None,
                    },
                    c => out.push(c),
                }
            }
            None
        }
        _ => None,
    }
}

fn main() {
    // Identifica cada build: commit corto (y «+» si hay cambios sin commitear). Sin git, queda vacío.
    println!("cargo:rerun-if-changed=../.git/HEAD");
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let build = git(&["rev-parse", "--short=7", "HEAD"])
        .map(|h| if git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty()) { format!("{h}+") } else { h })
        .unwrap_or_default();
    println!("cargo:rustc-env=PICBRNCRAFT_BUILD={build}");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    {
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let mut strings = std::collections::BTreeMap::new();
        collect_strings(std::path::Path::new("src"), &mut strings);
        std::fs::write(out.join("strings.json"), serde_json::to_string(&strings).unwrap()).expect("escribir strings.json");
    }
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
        image::ImageEncoder::write_image(image::codecs::png::PngEncoder::new(&mut buf), &rgba, s, s, image::ExtendedColorType::Rgba8)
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

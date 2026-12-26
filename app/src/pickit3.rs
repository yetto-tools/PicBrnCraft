//! PICkit 3 en modo MPLAB: las operaciones se hacen con `ipecmd`, de MPLAB X (la última versión que admite el
//! PICkit 3 es la 6.20). Solo ICSP. No se habla con el PICkit 3 directamente.

use crate::chipdb::Chip;
use crate::hexfile::{self, ByteMap, Image};
use crate::ops::{Op, Outcome, Reporter};
use crate::protocol::Res;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Variable de entorno con la ruta completa de `ipecmd`, si no está en una carpeta habitual.
const ENV: &str = "PICBRNCRAFT_IPECMD";

/// `v5.50` → (5, 50), solo para las versiones que todavía admiten el PICkit 3.
fn version(folder: &str) -> Option<(u32, u32)> {
    let (major, minor) = folder.strip_prefix('v')?.split_once('.')?;
    let v = (major.parse().ok()?, minor.parse().ok()?);
    (v <= (6, 20)).then_some(v)
}

/// Carpetas `MPLABX` posibles: la instalación estándar en cualquier unidad (Windows) o en /opt (Linux).
fn roots() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return vec!["/opt/microchip/mplabx".into()];
    }
    ('C'..='Z')
        .flat_map(|d| ["Program Files", "Program Files (x86)"].map(|p| PathBuf::from(format!("{d}:\\{p}\\Microchip\\MPLABX"))))
        .collect()
}

/// La `ipecmd` más nueva que admite el PICkit 3.
fn find_in(roots: &[PathBuf]) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "ipecmd.exe" } else { "ipecmd.sh" };
    roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flat_map(|d| d.flatten())
        .filter_map(|d| {
            let v = version(&d.file_name().to_string_lossy())?;
            let path = d.path().join("mplab_platform").join("mplab_ipe").join(exe);
            path.is_file().then_some((v, path))
        })
        .max()
        .map(|(_, path)| path)
}

fn find() -> Res<PathBuf> {
    let found = match std::env::var_os(ENV) {
        Some(p) => Some(PathBuf::from(p)).filter(|p| p.is_file()),
        None => find_in(&roots()),
    };
    found.ok_or_else(|| {
        tf!(
            "No se encontró ipecmd. Instale MPLAB X 6.20 o anterior (las posteriores no admiten el PICkit 3) o indique su ruta en {}",
            "ipecmd was not found. Install MPLAB X 6.20 or older (later ones do not support the PICkit 3) or set its path in {}",
            ENV
        )
    })
}

/// Órdenes para `ipecmd`. `hex` es el archivo de entrada (programar, verificar) o de salida (leer).
/// Nunca se pasa `-OU`: la calibración de fábrica se conserva.
fn arguments(chip: &Chip, op: &Op, hex: &Path, power: bool) -> Res<Vec<String>> {
    let mut args = vec!["-TPPK3".to_string(), format!("-P{}", chip.name)];
    let hex = hex.display();
    match op {
        Op::Program(_, o) => {
            if !(o.rom && o.fuses && (o.eeprom || chip.eeprom_size == 0)) {
                return Err(t!(
                    "Con el PICkit 3 todavía no se puede programar por partes (--no-rom, --no-eeprom, --no-fuses)",
                    "Programming only some areas is not supported with the PICkit 3 yet (--no-rom, --no-eeprom, --no-fuses)"
                )
                .into());
            }
            args.extend([format!("-F{hex}"), "-M".into()]);
            if o.verify_after {
                args.push("-Y".into());
            }
            if !o.erase_first {
                args.push("-OH".into());
            }
            if o.check_id {
                args.push("-OV".into());
            }
            args.push("-OL".into()); // suelta el MCLR para que el programa arranque
        }
        Op::Verify(_) => args.extend([format!("-F{hex}"), "-Y".into()]),
        Op::Read => args.push(format!("-GF{hex}")),
        Op::Erase { .. } => args.push("-E".into()),
        Op::Blank => args.push("-C".into()),
        _ => return Err(tf!("«{}» no está disponible con el PICkit 3", "'{}' is not available with the PICkit 3", op.name())),
    }
    if power {
        args.push("-W".into());
    }
    Ok(args)
}

/// El HEX que se le entrega a `ipecmd`: la imagen ya con `--fuses` aplicado y, en un 16F88x, CONFIG2 (que la
/// K150 no graba pero el PICkit 3 sí).
fn hex_for(chip: &Chip, img: &Image) -> String {
    let mut map: ByteMap = hexfile::map_from_image(chip, img, false);
    if let Some(c2) = img.config2 {
        map.insert(0x2008 * 2, (c2 & 0xFF) as u8);
        map.insert(0x2008 * 2 + 1, (c2 >> 8) as u8);
    }
    hexfile::write_intel_hex(&map)
}

/// Ejecuta `ipecmd` en `dir` (deja allí sus registros) y pasa su salida al registro según llega.
fn execute(exe: &Path, args: &[String], dir: &Path, rep: &mut dyn Reporter) -> Res<()> {
    let mut command = Command::new(exe);
    command.args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command.spawn().map_err(|e| tf!("No se pudo ejecutar {}: {e}", "Could not run {}: {e}", exe.display(), e = e))?;
    let mut stderr = child.stderr.take().expect("stderr redirigido");
    let errors = std::thread::spawn(move || {
        let mut bytes = vec![];
        let _ = stderr.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let mut last = String::new();
    for line in BufReader::new(child.stdout.take().expect("stdout redirigido")).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line).trim().to_string();
        if !line.is_empty() {
            rep.log(&line);
            last = line;
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    for line in errors.join().unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()) {
        rep.log(line);
        last = line.to_string();
    }
    if status.success() {
        return Ok(());
    }
    Err(tf!("ipecmd terminó con error (código {}): {last}", "ipecmd failed (code {}): {last}", status.code().unwrap_or(-1), last = last))
}

pub fn run(chip: &Chip, op: &Op, power: bool, rep: &mut dyn Reporter) -> Res<Outcome> {
    let dir = std::env::temp_dir().join(format!("picbrncraft-pk3-{}", std::process::id()));
    let hex = dir.join(if matches!(op, Op::Read) { "leido.hex" } else { "programa.hex" });
    let args = arguments(chip, op, &hex, power)?;
    let exe = find()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = (|| {
        if let Op::Program(img, _) | Op::Verify(img) = op {
            std::fs::write(&hex, hex_for(chip, img)).map_err(|e| e.to_string())?;
        }
        rep.log(&format!("{} {}", exe.display(), args.join(" ")));
        rep.progress(0.1, t!("Trabajando con el PICkit 3", "Working with the PICkit 3"));
        execute(&exe, &args, &dir, rep)?;
        let mut out = Outcome { message: String::new(), image: None, firmware: None, chip_id: None };
        out.message = match op {
            Op::Program(_, o) if o.verify_after => t!("Chip programado y verificado", "Chip programmed and verified").into(),
            Op::Program(..) => t!("Chip programado", "Chip programmed").into(),
            Op::Verify(_) => {
                t!("Verificación correcta: el chip coincide con el archivo", "Verification OK: the chip matches the file").into()
            }
            Op::Erase { .. } => t!("Chip borrado", "Chip erased").into(),
            Op::Blank => t!("El chip está en blanco", "The chip is blank").into(),
            _ => {
                let (img, ..) = hexfile::load_file(chip, &hex)?;
                let words = img.used_rom_words(chip);
                out.image = Some(img);
                tf!("Lectura completa: {} palabras de ROM con datos", "Read complete: {} ROM words with data", words)
            }
        };
        rep.progress(1.0, &out.message);
        Ok(out)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::ProgramOptions;

    fn chip(name: &str) -> Chip {
        crate::chipdb::builtin().into_iter().find(|c| c.name == name).unwrap()
    }

    fn args(op: &Op, power: bool) -> Vec<String> {
        arguments(&chip("16F887"), op, Path::new("a.hex"), power).unwrap()
    }

    #[test]
    fn each_operation_asks_ipecmd_for_the_right_thing() {
        let img = Image::blank(&chip("16F887"));
        let program = Op::Program(img.clone(), ProgramOptions::default());
        assert_eq!(args(&program, false), ["-TPPK3", "-P16F887", "-Fa.hex", "-M", "-Y", "-OV", "-OL"]);
        let careless = ProgramOptions { erase_first: false, verify_after: false, check_id: false, ..Default::default() };
        assert_eq!(args(&Op::Program(img.clone(), careless), true), ["-TPPK3", "-P16F887", "-Fa.hex", "-M", "-OH", "-OL", "-W"]);
        assert_eq!(args(&Op::Read, false), ["-TPPK3", "-P16F887", "-GFa.hex"]);
        assert_eq!(args(&Op::Erase { check_id: true }, false), ["-TPPK3", "-P16F887", "-E"]);
        assert_eq!(args(&Op::Verify(img.clone()), false), ["-TPPK3", "-P16F887", "-Fa.hex", "-Y"]);
        assert!(arguments(&chip("16F887"), &Op::WriteCal(0x3400), Path::new("a.hex"), false).is_err());
        let partial = ProgramOptions { fuses: false, ..Default::default() };
        assert!(arguments(&chip("16F887"), &Op::Program(img, partial), Path::new("a.hex"), false).is_err());
    }

    #[test]
    fn the_hex_for_ipecmd_keeps_config2() {
        let chip = chip("16F887");
        let mut img = Image::blank(&chip);
        img.config2 = Some(0x3EFF);
        let map = hexfile::parse_intel_hex(&hex_for(&chip, &img)).unwrap();
        assert_eq!(hexfile::image_from_map(&chip, &map).0.config2, Some(0x3EFF));
    }

    #[test]
    fn the_newest_mplab_x_that_still_supports_the_pickit3_is_used() {
        let root = std::env::temp_dir().join(format!("picbrncraft-mplabx-{}", std::process::id()));
        let exe = if cfg!(windows) { "ipecmd.exe" } else { "ipecmd.sh" };
        for v in ["v5.50", "v6.20", "v6.25"] {
            let dir = root.join(v).join("mplab_platform").join("mplab_ipe");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(exe), "").unwrap();
        }
        let found = find_in(std::slice::from_ref(&root)).unwrap();
        assert!(found.components().any(|c| c.as_os_str() == "v6.20"), "{}", found.display());
        let _ = std::fs::remove_dir_all(root);
    }
}

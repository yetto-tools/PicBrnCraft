//! Línea de comandos: `PicBrnCraft cli <orden> [opciones]`.
//! La extensión de VS Code la usa con `--json` (una línea JSON por evento).

use crate::chipdb::{self, Chip};
use crate::hexfile;
use crate::ops::{self, Connection, Op, ProgramOptions, Reporter};
use crate::protocol;
use crate::settings::Settings;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const HELP_EN: &str = "PicBrnCraft cli - PIC programmer for K150 boards (P18A protocol)

Commands:
  ports                          List serial ports and their USB-serial chip
  ping                           Test the connection with the board (no voltages)
  usb-list                       PL2303 adapters the built-in driver can open (WinUSB)
  drivers [--vid 067B --pid 2303]  Windows drivers available for the adapter
  driver-install --hwid ID --inf FILE  Install that driver (as administrator)
  driver-guide                   How to switch the PL2303 to WinUSB and back
  chips                          List the chips in chipdata.cid
  chip <NAME>                    Show the data and fuses of a chip
  info     --chip X              Read the chip ID and fuses
  program  --chip X file.hex     Program (erase, program and verify)
  read     --chip X output.hex   Read the chip and save it to a HEX
  verify   --chip X file.hex     Compare the chip with the file
  erase    --chip X              Erase the chip (Flash)
  blank    --chip X              Check whether it is blank
  vtest    --chip X [--seconds 10]  Turn VCC/VPP on (NO chip) to measure them
  fw-info  file.hex              Identify a programmer firmware (epk*.hex)
  fixhex   input.hex output.hex  Fix odd lines (like fixhex2)
  hex-diff A.hex B.hex --chip X  Compare two HEX files by zone (ROM, EEPROM, ID, fuses); exit code 2 if they differ
  notes                          Answers about the 16F887, chipdata.cid and speed
  import-dfp SOURCE --chip X     Build a chip block from a Microchip DFP (.atpack, folder or .PIC); see below
  lang-template CODE [NAME]      Print a translation file to add another language (see wiki)

Options:
  --port COM3        Serial port (defaults to the one saved by the app)
  --baud 19200       Speed
  --cid PATH         chipdata.cid file
  --sim              Use the simulated programmer
  --pk3              Use a PICkit 3 over ICSP: read, verify and blank (PIC16F like the 16F887, 12F675, 18F4550);
                     erase and program: 16F887 and 16F1829 only
  --pk3-power        The PICkit 3 powers the circuit
  --pk3-volts 3.3    VDD it supplies (default: the chip nominal)
  --download-pack    Download Microchip's device pack if it is missing
  --usb              Use the PL2303 over direct USB (built-in driver, WinUSB)
  --dtr-negative     Negative reset polarity
  --no-erase         Do not erase before programming
  --no-verify        Do not verify after programming
  --ignore-blank     Do not blank check non-Flash chips
  --fuses 31C4[,..]  Configuration word(s) to use instead of the HEX ones (hex, comma-separated)
  --no-date          18F: do not write today's date to the empty IDLOC2..4
  --accept-mismatch  program even if the HEX looks built for another PIC
  --accept-untested  --pk3: erase or program a chip never tested with the PICkit 3
  --accept-config2   16F88x: program even if the HEX asks for a CONFIG2 other than 3FFF (the board cannot write it)
  --accept-id        Program or erase even if the chip ID is not the selected chip's
  --no-eeprom / --no-fuses / --no-rom
  --power Vpp1Vcc    Override PowerSequence (Vcc, VccVpp1, VccVpp2, Vpp1Vcc,
                     Vpp2Vcc, VccFastVpp1, VccFastVpp2, Vpp1FastVcc, Vpp2FastVcc)
  --delay 60         Override ProgramDelay (units of ~0.1 ms)
  --save-full        When reading, also save blank areas
  --json             Output as JSON lines

hex-diff: --detail N lines of detail per zone (default 8, 0 = only ranges), --ignore-cal does not count the calibration word.

import-dfp (reads ID, ROM, EEPROM, fuses and timing from the DFP; never overwrites an existing chip):
  --list [--only 18F]  List the chips in the source and whether the board can program them
  --like CHIP        Take CoreType, EraseMode, PowerSequence and socket from this chip
                     (without it, chips of the same programming specification are used if they all agree)
  --socket 28Npin    Package (socket); the DFP does not give it
  --out FILE         Write the block to a file instead of printing it
  --save-user        Add the chip to your own list (user_chips.cid); refused for blocked chips

Language: follows Windows; set PICBRNCRAFT_LANG=es or en (or the code of a .json language file) to force it.
";

const HELP: &str = "PicBrnCraft cli - programador PIC para placas K150 (protocolo P18A)

Órdenes:
  ports                          Lista los puertos serie y su chip USB-serie
  ping                           Prueba la conexión con la placa (sin voltajes)
  usb-list                       PL2303 que el driver propio puede abrir (WinUSB)
  drivers [--vid 067B --pid 2303]  Drivers de Windows posibles para el adaptador
  driver-install --hwid ID --inf ARCHIVO  Instala ese driver (como administrador)
  driver-guide                   Cómo pasar el PL2303 a WinUSB y volver atrás
  chips                          Lista los chips de chipdata.cid
  chip <NOMBRE>                  Muestra los datos y fusibles de un chip
  info     --chip X              Lee el ID y los fusibles del chip
  program  --chip X archivo.hex  Programa (borra, programa y verifica)
  read     --chip X salida.hex   Lee el chip y lo guarda en un HEX
  verify   --chip X archivo.hex  Compara el chip con el archivo
  erase    --chip X              Borra el chip (Flash)
  blank    --chip X              Comprueba si está en blanco
  vtest    --chip X [--seconds 10]  Enciende VCC/VPP (SIN chip) para medirlos
  fw-info  archivo.hex           Identifica un firmware del programador (epk*.hex)
  fixhex   entrada.hex salida.hex  Corrige líneas impares (como fixhex2)
  hex-diff A.hex B.hex --chip X  Compara dos HEX por zonas (ROM, EEPROM, ID, fusibles); código de salida 2 si difieren
  notes                          Respuestas sobre 16F887, chipdata.cid y velocidad
  import-dfp FUENTE --chip X     Arma el bloque de un chip desde un DFP de Microchip (.atpack, carpeta o .PIC); ver abajo
  lang-template CODIGO [NOMBRE]  Imprime un archivo para traducir el programa a otro idioma (ver wiki)

Opciones:
  --port COM3        Puerto serie (por defecto el guardado en la app)
  --baud 19200       Velocidad
  --cid RUTA         Archivo chipdata.cid
  --sim              Usar el programador simulado
  --pk3              Usar un PICkit 3 por ICSP: read, verify y blank (PIC16F como el 16F887, 12F675, 18F4550);
                     erase y program: solo 16F887 y 16F1829
  --pk3-power        El PICkit 3 alimenta el circuito
  --pk3-volts 3.3    VDD que entrega (por defecto, el nominal del chip)
  --download-pack    Descargar el paquete de Microchip del chip si falta
  --usb              Usar el PL2303 directo por USB (driver propio, WinUSB)
  --dtr-negative     Polaridad de reinicio negativa
  --no-erase         No borrar antes de programar
  --no-verify        No verificar después de programar
  --ignore-blank     No comprobar blanco en chips no Flash
  --fuses 31C4[,..]  Palabra(s) de configuración que mandan sobre las del HEX (hex, separadas por coma)
  --no-date          18F: no anotar la fecha en IDLOC2..4 cuando vienen vacíos
  --accept-mismatch  programar aunque el HEX parezca de otro PIC
  --accept-untested  --pk3: borrar o programar un chip nunca probado con el PICkit 3
  --accept-config2   16F88x: programar aunque el HEX pida un CONFIG2 distinto de 3FFF (la placa no lo graba)
  --accept-id        Programar o borrar aunque el ID del chip no sea el del chip elegido
  --no-eeprom / --no-fuses / --no-rom
  --power Vpp1Vcc    Cambia PowerSequence (Vcc, VccVpp1, VccVpp2, Vpp1Vcc,
                     Vpp2Vcc, VccFastVpp1, VccFastVpp2, Vpp1FastVcc, Vpp2FastVcc)
  --delay 60         Cambia ProgramDelay (unidades de ~0,1 ms)
  --save-full        Al leer, guarda también las zonas en blanco
  --json             Salida en líneas JSON

hex-diff: --detail N líneas de detalle por zona (8 por defecto, 0 = solo rangos), --ignore-cal no cuenta la palabra de calibración.

import-dfp (lee ID, ROM, EEPROM, fusibles y tiempos del DFP; nunca reemplaza un chip que ya existe):
  --list [--only 18F]  Lista los chips de la fuente y si la placa puede programarlos
  --like CHIP        Toma CoreType, EraseMode, PowerSequence y zócalo de ese chip
                     (sin él se usan los de la misma especificación de programación, si todos coinciden)
  --socket 28Npin    Encapsulado (zócalo); el DFP no lo da
  --out ARCHIVO      Escribe el bloque en un archivo en vez de imprimirlo
  --save-user        Agrega el chip a su lista propia (user_chips.cid); no se hace con chips bloqueados

Idioma: el de Windows; con PICBRNCRAFT_LANG=es o en (o el código de un archivo de idioma .json) se fuerza.
";

struct Args {
    cmd: String,
    positional: Vec<String>,
    flags: std::collections::HashMap<String, String>,
}

fn parse(args: &[String]) -> Args {
    let mut a = Args { cmd: String::new(), positional: vec![], flags: Default::default() };
    let with_value = [
        "--port",
        "--baud",
        "--cid",
        "--chip",
        "--power",
        "--delay",
        "--seconds",
        "--hwid",
        "--inf",
        "--result",
        "--vid",
        "--pid",
        "--fuses",
        "--pk3-volts",
        "--like",
        "--socket",
        "--out",
        "--only",
        "--detail",
    ];
    let mut i = 0;
    while i < args.len() {
        let s = &args[i];
        if with_value.contains(&s.as_str()) && i + 1 < args.len() {
            a.flags.insert(s.clone(), args[i + 1].clone());
            i += 2;
            continue;
        }
        if s.starts_with("--") {
            a.flags.insert(s.clone(), String::new());
        } else if a.cmd.is_empty() {
            a.cmd = s.clone();
        } else {
            a.positional.push(s.clone());
        }
        i += 1;
    }
    a
}

struct Out {
    json: bool,
    last_pct: i32,
    /// ID leído cuando el chip del zócalo no es el elegido (ver `ops::check_chip_id`).
    id_mismatch: Option<u16>,
}

impl Reporter for Out {
    fn progress(&mut self, f: f32, text: &str) {
        let pct = (f * 100.0) as i32;
        if pct == self.last_pct {
            return;
        }
        self.last_pct = pct;
        if self.json {
            println!("{}", json!({"type":"progress","percent":pct,"text":text}));
        } else {
            eprint!("\r{pct:3}% {text:<40}");
        }
    }
    fn log(&mut self, text: &str) {
        if self.json {
            println!("{}", json!({"type":"log","text":text}));
        } else {
            eprintln!("\r{text}");
        }
    }
    fn id_mismatch(&mut self, read: u16) {
        self.id_mismatch = Some(read);
    }
}

/// Lista base más los chips propios (`user_chips.cid`), que reemplazan a los de igual nombre.
pub fn load_chips(cid: Option<&str>, settings: &Settings) -> (Vec<Chip>, String) {
    let (mut base, mut source) = load_base_chips(cid, settings);
    let done = crate::chip_updates::apply(&mut base);
    if done != crate::chip_updates::Applied::default() {
        source = tf!(
            "{source} + revisión V2 ({fixed} correcciones, {added} chips nuevos)",
            "{source} + V2 revision ({fixed} fixes, {added} new chips)",
            source = source,
            fixed = done.fixed,
            added = done.added
        );
    }
    let user = chipdb::load_user();
    if user.is_empty() {
        return (base, source);
    }
    let n = user.len();
    (chipdb::merge(base, user), tf!("{source} + {n} chips propios", "{source} + {n} custom chips", source = source, n = n))
}

/// Lista de chips: la indicada con --cid; si no, la propia de PicBrnCraft. Si aún no existe,
/// se importa una vez desde un chipdata.cid encontrado y desde entonces no se vuelve a leer.
fn load_base_chips(cid: Option<&str>, settings: &Settings) -> (Vec<Chip>, String) {
    if let Some(c) = cid {
        if let Ok(chips) = chipdb::load(std::path::Path::new(c)) {
            return (chips, c.to_string());
        }
    }
    let own = chipdb::own_db_path();
    if !own.is_file() {
        // La lista propia de un nombre anterior del programa se copia tal cual.
        if let Some(old) = crate::settings::old_data_dirs().into_iter().map(|d| d.join("chips.cid")).find(|p| p.is_file()) {
            if let Some(dir) = own.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::copy(&old, &own);
        }
    }
    if own.is_file() {
        if let Ok(chips) = chipdb::load(&own) {
            return (chips, tf!("lista propia de PicBrnCraft ({})", "PicBrnCraft list ({})", own.display()));
        }
    }
    let mut tries: Vec<PathBuf> = vec![];
    if let Some(c) = &settings.cid_path {
        tries.push(c.into());
    }
    tries.extend(chipdb::default_paths());
    for p in tries {
        if p.is_file() {
            if let Ok(chips) = chipdb::import(&p) {
                return (chips, tf!("lista propia de PicBrnCraft (importada de {})", "PicBrnCraft list (imported from {})", p.display()));
            }
        }
    }
    (chipdb::builtin(), t!("lista incluida (familia 16F88x)", "built-in list (16F88x family)").into())
}

/// `hex-diff`: compara dos HEX por zonas. Devuelve 0 si son iguales y 2 si difieren.
fn hex_diff(a: &Args, settings: &Settings, json: bool) -> Result<i32, String> {
    let (pa, pb) = match (a.positional.first(), a.positional.get(1)) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            return Err(t!(
                "Faltan los dos archivos: hex-diff A.hex B.hex --chip X",
                "Both files are needed: hex-diff A.hex B.hex --chip X"
            )
            .into())
        }
    };
    let (chips, source) = load_chips(a.flags.get("--cid").map(String::as_str), settings);
    let name = a.flags.get("--chip").cloned().unwrap_or(settings.chip.clone());
    let chip = chips
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(name.trim_start_matches("PIC").trim_start_matches("pic")))
        .ok_or_else(|| tf!("Chip '{name}' no está en {source}", "Chip '{name}' is not in {source}", name = name, source = source))?;
    let load = |path: &str| -> Result<(hexfile::Image, usize), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let map = hexfile::parse_intel_hex(&text).map_err(|e| format!("{path}: {e}"))?;
        let (img, rep) = hexfile::image_from_map(chip, &map);
        Ok((img, rep.outside))
    };
    let (ia, oa) = load(pa)?;
    let (ib, ob) = load(pb)?;
    let detail = a.flags.get("--detail").and_then(|d| d.parse().ok()).unwrap_or(8);
    let report =
        crate::hexdiff::compare(chip, &ia, &ib, crate::hexdiff::Options { detail, ignore_cal: a.flags.contains_key("--ignore-cal") });
    if json {
        let zones: Vec<_> = report
            .zones
            .iter()
            .map(|z| json!({"name":z.name,"differing":z.differing,"checked":z.checked,"informative":z.informative,"lines":z.lines}))
            .collect();
        println!(
            "{}",
            json!({"type":"result","ok":true,"chip":chip.name,"identical":!report.differs(),"outside_a":oa,"outside_b":ob,"zones":zones})
        );
    } else {
        println!(
            "A: {pa}
B: {pb}
{}: {}",
            t!("Chip", "Chip"),
            chip.name
        );
        for (side, n) in [("A", oa), ("B", ob)] {
            if n > 0 {
                println!(
                    "{}",
                    tf!(
                        "Aviso: {n} bytes de {side} caen fuera de la memoria del chip y no se comparan",
                        "Warning: {n} bytes of {side} fall outside the chip memory and are not compared",
                        n = n,
                        side = side
                    )
                );
            }
        }
        for z in &report.zones {
            let state = if z.differing == 0 {
                t!("IGUAL", "SAME").to_string()
            } else if z.informative {
                tf!("{n} distinto(s) (informativo)", "{n} differing (informative)", n = z.differing)
            } else {
                tf!("DIFERENTE ({n})", "DIFFERENT ({n})", n = z.differing)
            };
            println!("{:<44} {:>6} {:<22}", z.name, z.checked, state);
            for l in &z.lines {
                println!("    {l}");
            }
        }
        println!(
            "{}",
            if report.differs() { t!("Resultado: DIFERENTES", "Result: DIFFERENT") } else { t!("Resultado: IGUALES", "Result: IDENTICAL") }
        );
    }
    Ok(if report.differs() { 2 } else { 0 })
}

/// `import-dfp`: arma el bloque de chipdata.cid de un chip desde un paquete DFP de Microchip.
fn import_dfp(a: &Args, settings: &Settings, json: bool) -> Result<(), String> {
    use std::path::Path;
    let src_path = a.positional.first().ok_or(t!(
        "Falta la fuente: un .atpack, una carpeta con .atpack o un archivo .PIC",
        "The source is missing: an .atpack, a folder with .atpack files or a .PIC file"
    ))?;
    let src = crate::dfp::Source::open(Path::new(src_path))?;
    let (chips, _) = load_chips(a.flags.get("--cid").map(String::as_str), settings);
    let psids = src.psids();
    // Chips de la lista que comparten la especificación de programación (psid) de `psid`.
    let group = |psid: &str| -> Vec<&Chip> {
        chips.iter().filter(|c| !c.user && psids.get(&c.name.to_ascii_uppercase()).is_some_and(|p| p == psid)).collect()
    };
    let template_for = |dev: &crate::dfp::Device| -> Result<Option<crate::dfp::Template>, String> {
        if let Some(like) = a.flags.get("--like") {
            let c = chips
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(like))
                .ok_or_else(|| tf!("--like: la lista no tiene el chip {like}", "--like: the list has no chip {like}", like = like))?;
            return Ok(Some(crate::dfp::Template::from_chip(c)));
        }
        let g = group(&dev.psid);
        Ok(crate::dfp::Template::from_group(&g))
    };
    if a.flags.contains_key("--list") {
        let only = a.flags.get("--only").map(|s| s.to_ascii_uppercase()).unwrap_or_default();
        let mut rows = Vec::new();
        for name in src.names().into_iter().filter(|n| n.starts_with(&only)) {
            let Ok(dev) = src.device(&name) else { continue };
            let reason = crate::dfp::refusal(&dev);
            let tpl = template_for(&dev)
                .ok()
                .flatten()
                .is_some_and(|t| t.core_type.is_some() && t.erase_mode.is_some() && t.power_sequence.is_some());
            let known = chips.iter().any(|c| c.name.eq_ignore_ascii_case(&dev.name));
            rows.push((dev, reason, tpl, known));
        }
        if json {
            let v: Vec<_> = rows
                .iter()
                .map(|(d, r, t, k)| json!({"name":d.name,"arch":d.arch,"rom":d.rom_words,"eeprom":d.eeprom_bytes,"chip_id":d.devid.map(|v| format!("{v:04X}")),"blocked":r,"template":t,"in_list":k}))
                .collect();
            println!("{}", json!({"type":"result","ok":true,"devices":v}));
        } else {
            println!("{:<14} {:>7} {:>6} {:>5}  {:<8} {}", "Chip", "ROM", "EEPROM", "ID", t!("Lista", "List"), t!("Estado", "Status"));
            for (d, r, t, k) in &rows {
                let status = match r {
                    Some(r) => format!("{} {r}", t!("BLOQUEADO:", "BLOCKED:")),
                    None if *t => t!("importable con plantilla", "importable with a template").to_string(),
                    None => t!("importable con --like", "importable with --like").to_string(),
                };
                println!(
                    "{:<14} {:>7} {:>6} {:>5}  {:<8} {status}",
                    d.name,
                    d.rom_words,
                    d.eeprom_bytes,
                    d.devid.map(|v| format!("{v:04X}")).unwrap_or_else(|| "-".into()),
                    if *k { t!("sí", "yes") } else { "-" }
                );
            }
            eprintln!("{} {}", rows.len(), t!("chips", "chips"));
        }
        return Ok(());
    }
    let name = a.flags.get("--chip").or(a.positional.get(1)).ok_or(t!(
        "Falta el chip: --chip NOMBRE (o --list para ver cuáles hay)",
        "The chip is missing: --chip NAME (or --list to see which there are)"
    ))?;
    let dev = src.device(name)?;
    let tpl = template_for(&dev)?;
    let mut imp = crate::dfp::to_chip(&dev, tpl.as_ref(), a.flags.get("--socket").map(String::as_str));
    if crate::dfp::adapt_for_pk3(&dev, &mut imp) && !json {
        eprintln!("{}", t!("Solo para el PICkit 3: la placa K150 no lo programará", "PICkit 3 only: the K150 board will not program it"));
    }
    let note = tf!(
        "importado de un DFP de Microchip: PIC{n} (psid {psid}, núcleo {arch})",
        "imported from a Microchip DFP: PIC{n} (psid {psid}, core {arch})",
        n = dev.name,
        psid = dev.psid,
        arch = dev.arch
    );
    let existing = chips.iter().find(|c| c.name.eq_ignore_ascii_case(&dev.name));
    if let Some(ex) = existing {
        let diff = crate::dfp::diff(ex, &imp.chip);
        if json {
            println!("{}", json!({"type":"result","ok":true,"exists":true,"name":dev.name,"diff":diff}));
        } else {
            println!(
                "{}",
                tf!(
                    "{n} ya está en la lista; no se reemplaza. Diferencias con el DFP:",
                    "{n} is already in the list; it is not replaced. Differences with the DFP:",
                    n = dev.name
                )
            );
            if diff.is_empty() {
                println!("  {}", t!("ninguna", "none"));
            }
            for d in &diff {
                println!("  {d}");
            }
        }
        return if a.flags.contains_key("--save-user") {
            Err(tf!(
                "{n} ya existe: no se reemplaza. Edítelo en «Chips propios» si quiere cambiarlo",
                "{n} already exists: it is not replaced. Edit it in “Custom chips” to change it",
                n = dev.name
            ))
        } else {
            Ok(())
        };
    }
    let block = crate::dfp::render(&imp, &note);
    if a.flags.contains_key("--save-user") {
        if let Some(b) = &imp.blocked {
            return Err(tf!("{n} no se guarda: {b}", "{n} is not saved: {b}", n = dev.name, b = b));
        }
        let mut user = chipdb::load_user();
        user.push(imp.chip.clone());
        chipdb::save_user(&user)?;
    }
    if let Some(out) = a.flags.get("--out").filter(|s| !s.is_empty()) {
        std::fs::write(out, &block).map_err(|e| format!("{out}: {e}"))?;
    }
    if json {
        println!(
            "{}",
            json!({"type":"result","ok":true,"exists":false,"name":dev.name,"blocked":imp.blocked,"notes":imp.notes,"block":block,"saved":a.flags.contains_key("--save-user")})
        );
    } else if !a.flags.contains_key("--out") {
        print!("{block}");
    }
    if !json {
        if a.flags.contains_key("--save-user") {
            eprintln!("{}", tf!("Guardado en {}", "Saved to {}", chipdb::user_db_path().display()));
        }
        if let Some(b) = &imp.blocked {
            eprintln!("{} {b}", t!("Chip oculto (INCLUDE=N):", "Hidden chip (INCLUDE=N):"));
        }
    }
    Ok(())
}

pub fn main(args: &[String]) -> i32 {
    let a = parse(args);
    let json = a.flags.contains_key("--json");
    let settings = Settings::load();
    let fail = |msg: &str| -> i32 {
        crate::diagnostics::event("ERROR", "cli.error", msg);
        if json {
            println!("{}", json!({"type":"result","ok":false,"message":msg}));
        } else {
            eprintln!("\nError: {msg}");
        }
        1
    };
    if a.cmd.is_empty() || a.cmd == "help" || a.flags.contains_key("--help") {
        println!("{}", if crate::i18n::lang() == crate::i18n::Lang::En { HELP_EN } else { HELP });
        return 0;
    }
    if a.cmd == "hex-diff" {
        return match hex_diff(&a, &settings, json) {
            Ok(code) => code,
            Err(e) => fail(&e),
        };
    }
    if a.cmd == "import-dfp" {
        return match import_dfp(&a, &settings, json) {
            Ok(()) => 0,
            Err(e) => fail(&e),
        };
    }
    if a.cmd == "lang-template" {
        // Archivo de partida para traducir el programa a otro idioma (sin recompilar).
        let Some(code) = a.positional.first() else {
            return fail(t!("Falta el código del idioma (ej. fr-FR)", "The language code is missing (e.g. fr-FR)"));
        };
        let name = a.positional.get(1).unwrap_or(code);
        println!("{}", crate::i18n::template(code, name));
        return 0;
    }
    if a.cmd == "fw-info" || a.cmd == "fixhex" {
        let Some(input) = a.positional.first() else { return fail(t!("Falta el archivo .hex", "The .hex file is missing")) };
        if a.cmd == "fixhex" {
            let Some(output) = a.positional.get(1) else { return fail(t!("Falta el archivo de salida", "The output file is missing")) };
            return match crate::firmware::fix_file(std::path::Path::new(input), std::path::Path::new(output)) {
                Ok(msg) => {
                    if json {
                        println!("{}", json!({"type":"result","ok":true,"message":msg}));
                    } else {
                        println!("{msg}");
                    }
                    0
                }
                Err(e) => fail(&e),
            };
        }
        let map = match std::fs::read_to_string(input).map_err(|e| e.to_string()).and_then(|t| hexfile::parse_intel_hex(&t)) {
            Ok(m) => m,
            Err(e) => return fail(&e),
        };
        let r = crate::firmware::analyze(&map);
        if json {
            println!(
                "{}",
                json!({"type":"result","ok":true,"known":r.known,"digest":r.digest,"type_code":r.type_code,"protocol":r.protocol,"max_command":r.max_command,"config":r.config.map(|c| format!("{c:04X}")),"lines":r.lines})
            );
        } else {
            for l in &r.lines {
                println!("{l}");
            }
        }
        return 0;
    }
    if a.cmd == "drivers" {
        // Drivers de Windows posibles para un adaptador (por defecto el PL2303 067B:2303).
        let hex = |k: &str, d: u16| a.flags.get(k).and_then(|v| u16::from_str_radix(v, 16).ok()).unwrap_or(d);
        let (vid, pid) = (hex("--vid", 0x067B), hex("--pid", 0x2303));
        let opts = crate::drvinstall::options_for(vid, pid);
        if json {
            let list: Vec<_> = opts
                .iter()
                .map(|o| json!({"label":o.label,"inf":o.inf.display().to_string(),"service":o.service,"winusb":o.winusb}))
                .collect();
            println!("{}", json!({"type":"result","ok":true,"hwid":format!("USB\\VID_{vid:04X}&PID_{pid:04X}"),"drivers":list}));
        } else {
            for o in opts {
                println!("{}\n    {}", o.label, o.inf.display());
            }
        }
        return 0;
    }
    if a.cmd == "driver-install" {
        // Lo lanza la ventana con permisos de administrador (runas); también sirve a mano.
        let (Some(hwid), Some(inf)) = (a.flags.get("--hwid"), a.flags.get("--inf")) else {
            return fail(t!("Faltan --hwid y --inf", "--hwid and --inf are missing"));
        };
        let res = crate::drvinstall::install_now(hwid, std::path::Path::new(inf));
        let (code, text) = match &res {
            Ok(true) => (
                0,
                t!(
                    "Driver instalado. Windows pide reiniciar el equipo para terminar.",
                    "Driver installed. Windows asks for a restart to finish."
                )
                .to_string(),
            ),
            Ok(false) => (
                0,
                t!(
                    "Driver instalado. Desconecte y vuelva a conectar la placa si no se actualiza solo.",
                    "Driver installed. Unplug and replug the board if it does not update by itself."
                )
                .to_string(),
            ),
            Err(e) => (1, e.clone()),
        };
        if let Some(r) = a.flags.get("--result") {
            let _ = std::fs::write(r, &text);
        }
        if json {
            println!("{}", json!({"type":"result","ok":code == 0,"message":text}));
        } else {
            println!("{text}");
        }
        return code;
    }
    if a.cmd == "make-icon" {
        // Guarda el ícono en PNG (para la extensión de VS Code, accesos directos, etc.).
        let out = a.positional.first().cloned().unwrap_or_else(|| "PicBrnCraft.png".into());
        let size = 256;
        return match image::save_buffer(&out, &crate::icon::render(size), size, size, image::ExtendedColorType::Rgba8) {
            Ok(()) => {
                println!("{}", tf!("Ícono guardado en {out}", "Icon saved to {out}", out = out));
                0
            }
            Err(e) => fail(&tf!("No se pudo guardar el ícono: {e}", "Could not save the icon: {e}", e = e)),
        };
    }
    if a.cmd == "driver-guide" {
        println!("{}", crate::pl2303::guide());
        return 0;
    }
    if a.cmd == "usb-list" {
        let found = crate::pl2303::list();
        if json {
            let list: Vec<_> = found
                .iter()
                .map(|d| json!({"vid":format!("{:04X}",d.vid),"pid":format!("{:04X}",d.pid),"product":d.product,"serial":d.serial,"revision":d.revision(),"driver":d.driver,"ready":d.ready(),"bcd":format!("{:04X}",d.bcd_device)}))
                .collect();
            println!("{}", json!({"type":"result","ok":true,"adapters":list}));
        } else if found.is_empty() {
            println!(
                "{}",
                t!(
                    "No hay PL2303 con WinUSB. Vea: PicBrnCraft cli driver-guide",
                    "No PL2303 with WinUSB. See: PicBrnCraft cli driver-guide"
                )
            );
        } else {
            for d in found {
                println!(
                    "{}",
                    tf!(
                        "{:04X}:{:04X}  {}  revisión {} ({:04X})  driver {}{}",
                        "{:04X}:{:04X}  {}  revision {} ({:04X})  driver {}{}",
                        d.vid,
                        d.pid,
                        d.product,
                        d.revision(),
                        d.bcd_device,
                        d.driver,
                        if d.ready() {
                            t!("  → listo para el driver propio", "  → ready for the built-in driver")
                        } else {
                            t!("  → falta cambiarlo a WinUSB (cli driver-guide)", "  → still needs WinUSB (cli driver-guide)")
                        }
                    )
                );
            }
        }
        return 0;
    }
    if a.cmd == "notes" {
        println!("{}", crate::notes::text());
        return 0;
    }
    if a.cmd == "ports" {
        let info = protocol::list_ports_detailed();
        if json {
            let ports: Vec<_> = info.iter().map(|p| p.name.clone()).collect();
            let details: Vec<_> =
                info.iter().map(|p| json!({"port":p.name,"chip":p.chip,"description":p.description,"advice":p.advice})).collect();
            println!("{}", json!({"type":"result","ok":true,"ports":ports,"details":details}));
        } else {
            if info.is_empty() {
                println!(
                    "{}",
                    t!(
                        "No hay puertos serie. ¿Está conectada la placa y tiene driver?",
                        "No serial ports. Is the board plugged in and does it have a driver?"
                    )
                );
            }
            for p in info {
                println!("{}  {}  {}", p.name, p.chip, p.description);
                if !p.advice.is_empty() {
                    println!("    {}", p.advice);
                }
            }
        }
        return 0;
    }
    // un --cid que no se puede leer es un error: usar otra lista grabaría con datos de chip que no se pidieron
    let cid = a.flags.get("--cid").map(|s| s.as_str());
    if let Some(c) = cid {
        if let Err(e) = chipdb::load(std::path::Path::new(c)) {
            return fail(&e);
        }
    }
    let (chips, source) = load_chips(cid, &settings);
    if a.cmd == "chips" {
        if json {
            let list: Vec<_> = chips
                .iter()
                .map(|c| json!({"name":c.name,"rom":c.rom_size,"eeprom":c.eeprom_size,"core":c.core_type,"socket":c.socket,"flash":c.flash,"include":c.include,"user":c.user,"pickit3":crate::pk3_device::algorithm(&c.name).is_some()}))
                .collect();
            println!("{}", json!({"type":"result","ok":true,"source":source,"chips":list}));
        } else {
            println!("{}", tf!("# {} chips desde {source}", "# {} chips from {source}", chips.len(), source = source));
            for c in &chips {
                println!("{}", c.description());
            }
        }
        return 0;
    }
    let find = |name: &str| chips.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim_start_matches("PIC").trim_start_matches("pic")));
    if a.cmd == "chip" {
        let Some(c) = a.positional.first().and_then(|n| find(n)) else { return fail(t!("Chip no encontrado", "Chip not found")) };
        if json {
            let lists: Vec<_> = c
                .lists
                .iter()
                .map(|l| json!({"fuse":l.fuse+1,"name":l.name,"options":l.options.iter().map(|o| json!({"name":o.name,"value":format!("{:04X}",o.value)})).collect::<Vec<_>>()}))
                .collect();
            println!(
                "{}",
                json!({"type":"result","ok":true,"name":c.name,"rom":c.rom_size,"eeprom":c.eeprom_size,"core":c.core_type,"socket":c.socket,"chip_id":format!("{:04X}",c.chip_id),"fuse_blank":c.blank_fuses().iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>(),"lists":lists})
            );
        } else {
            println!("{}", c.description());
            for l in &c.lists {
                let opts: Vec<String> = l.options.iter().map(|o| format!("{}={:04X}", o.name, o.value)).collect();
                println!("  FUSE{} {}: {}", l.fuse + 1, l.name, opts.join(", "));
            }
        }
        return 0;
    }
    let chip_name = a.flags.get("--chip").cloned().unwrap_or(settings.chip.clone());
    let Some(mut chip) = find(&chip_name).cloned() else {
        return fail(&tf!(
            "Chip '{chip_name}' no está en {source}",
            "Chip '{chip_name}' is not in {source}",
            chip_name = chip_name,
            source = source
        ));
    };
    if let Some(p) = a.flags.get("--power") {
        chip.power_sequence = p.clone();
    }
    if let Some(d) = a.flags.get("--delay").and_then(|d| d.parse::<u8>().ok()) {
        chip.program_delay = d;
    }
    let pk3_volts = match a.flags.get("--pk3-volts").map(|v| v.parse::<f32>()) {
        None => None,
        Some(Ok(v)) => Some(v),
        Some(Err(_)) => return fail(t!("--pk3-volts no es un número", "--pk3-volts is not a number")),
    };
    // La descarga solo ocurre si se pide, y no repite la que ya está.
    if a.flags.contains_key("--download-pack") && crate::pk3_device::find_pack(&chip.name).is_none() {
        if let Err(e) = crate::pk3_device::download(&chip.name) {
            return fail(&e);
        }
    }
    let conn = Connection {
        port: a.flags.get("--port").cloned().unwrap_or(settings.port.clone()),
        baud: a.flags.get("--baud").and_then(|b| b.parse().ok()).unwrap_or(settings.baud),
        dtr_positive: !a.flags.contains_key("--dtr-negative") && settings.dtr_positive,
        simulate: a.flags.contains_key("--sim"),
        usb_direct: a.flags.contains_key("--usb") || (settings.usb_direct && !a.flags.contains_key("--port")),
        pk3: a.flags.contains_key("--pk3"),
        pk3_power: a.flags.contains_key("--pk3-power"),
        pk3_volts,
        accept_untested: a.flags.contains_key("--accept-untested"),
    };
    let file = a.positional.first().cloned();
    let op = match a.cmd.as_str() {
        "info" => Op::Info,
        "read" => Op::Read,
        "erase" => Op::Erase { check_id: !a.flags.contains_key("--accept-id") },
        "blank" => Op::Blank,
        "ping" => Op::Ping,
        "vtest" => Op::VoltageTest(a.flags.get("--seconds").and_then(|s| s.parse().ok()).unwrap_or(10)),
        "program" | "verify" => {
            let Some(f) = &file else { return fail(t!("Falta el archivo .hex", "The .hex file is missing")) };
            let (mut img, map) = match hexfile::load_file(&chip, std::path::Path::new(f)) {
                Ok((img, _, map)) => (img, map),
                Err(e) => return fail(&e),
            };
            // Como la ventana: un programa que parece de otro PIC hay que aceptarlo expresamente.
            if a.cmd == "program" && !a.flags.contains_key("--accept-mismatch") {
                let problems = hexfile::target_problems(&chip, Some(std::path::Path::new(f)), &map);
                if !problems.is_empty() {
                    let msg = tf!(
                        "{}. No se ha tocado el chip; repita con --accept-mismatch para programar de todos modos",
                        "{}. The chip has not been touched; repeat with --accept-mismatch to program anyway",
                        problems.join(". ")
                    );
                    crate::diagnostics::event("ERROR", "cli.error", &msg);
                    if json {
                        println!("{}", json!({"type":"result","ok":false,"message":msg,"needs_hex":true}));
                    } else {
                        eprintln!("\nError: {msg}");
                    }
                    return 1;
                }
            }
            // --fuses 31C4[,xxxx]: palabras de configuración que mandan sobre las del HEX (las guarda el proyecto).
            if let Some(list) = a.flags.get("--fuses").filter(|l| !l.is_empty()) {
                let words: Result<Vec<u16>, _> =
                    list.split([',', ' ']).filter(|w| !w.is_empty()).map(|w| u16::from_str_radix(w, 16)).collect();
                match words {
                    Ok(w) if !w.is_empty() && w.len() <= img.fuses.len() => {
                        let mask = chip.family().word_mask();
                        for (slot, word) in img.fuses.iter_mut().zip(w) {
                            *slot = word & mask;
                        }
                    }
                    _ => {
                        return fail(&tf!(
                            "--fuses '{list}' no es válido: hasta {n} palabras hexadecimales separadas por coma",
                            "--fuses '{list}' is not valid: up to {n} hexadecimal words separated by commas",
                            list = list,
                            n = img.fuses.len()
                        ))
                    }
                }
            }
            if a.cmd == "verify" {
                Op::Verify(img)
            } else {
                let opts = ProgramOptions {
                    rom: !a.flags.contains_key("--no-rom"),
                    eeprom: !a.flags.contains_key("--no-eeprom"),
                    fuses: !a.flags.contains_key("--no-fuses"),
                    erase_first: !a.flags.contains_key("--no-erase"),
                    verify_after: !a.flags.contains_key("--no-verify"),
                    ignore_blank: a.flags.contains_key("--ignore-blank"),
                    keep_cal: true,
                    check_id: !a.flags.contains_key("--accept-id"),
                    stamp_date: settings.stamp_date && !a.flags.contains_key("--no-date"),
                };
                // Como la ventana: si el HEX pide un CONFIG2 que la placa no graba, hay que aceptarlo expresamente.
                if let (Some(c2), true) = (img.config2, opts.fuses) {
                    if chip.is_16f88x()
                        && !a.flags.contains_key("--pk3")
                        && !chip.config2_is_default(c2)
                        && !a.flags.contains_key("--accept-config2")
                    {
                        let msg = tf!(
                            "El HEX pide CONFIG2 (0x2008) = {c2:04X}, que la placa no graba: el chip quedará con 3FFF (BOR 4,0 V y sin protección de escritura). Repita con --accept-config2 para programar de todos modos.",
                            "The HEX asks for CONFIG2 (0x2008) = {c2:04X}, which the board cannot write: the chip will be left with 3FFF (BOR 4.0 V, no write protection). Repeat with --accept-config2 to program anyway.",
                            c2 = c2
                        );
                        crate::diagnostics::event("ERROR", "cli.error", &msg);
                        if json {
                            println!(
                                "{}",
                                json!({"type":"result","ok":false,"message":msg,"needs_config2":true,"config2":format!("{c2:04X}")})
                            );
                        } else {
                            eprintln!(
                                "
Error: {msg}"
                            );
                        }
                        return 1;
                    }
                }
                Op::Program(img, opts)
            }
        }
        other => return fail(&tf!("Orden desconocida '{other}'. Use 'help'.", "Unknown command '{other}'. Use 'help'.", other = other)),
    };
    // Como la ventana: escribir un chip sin probar con el PICkit 3 hay que aceptarlo expresamente.
    if conn.pk3
        && !conn.simulate
        && !conn.accept_untested
        && matches!(op, Op::Program(..) | Op::Erase { .. })
        && crate::pk3::untested(&chip.name)
    {
        let msg = tf!(
            "El {} está sin probar con el PICkit 3. Repita con --accept-untested para borrarlo o programarlo",
            "The {} is untested with the PICkit 3. Repeat with --accept-untested to erase or program it",
            chip.name
        );
        crate::diagnostics::event("ERROR", "cli.error", &msg);
        if json {
            println!("{}", json!({"type":"result","ok":false,"message":msg,"needs_untested":true}));
        } else {
            eprintln!("\nError: {msg}");
        }
        return 1;
    }
    let mut out = Out { json, last_pct: -1, id_mismatch: None };
    let sim = if conn.simulate {
        let s = Arc::new(Mutex::new(crate::sim::SimChip::default()));
        s.lock().unwrap().insert_blank(chip.chip_id, chip.family().word_mask());
        Some(s)
    } else {
        None
    };
    let result = ops::run(&conn, sim, &chip, &op, &mut out);
    // Las grabaciones en la placa real quedan anotadas para el indicador de la ventana.
    if matches!(op, Op::Program(..)) && !conn.simulate {
        let mut s = Settings::load();
        let path = file.clone().unwrap_or_default();
        match &result {
            Ok(r) => s.record_program(&path, &chip.name, true, &r.message),
            Err(e) => s.record_program(&path, &chip.name, false, e),
        }
        s.save();
    }
    match result {
        Ok(res) => {
            if let (Some(img), Some(f)) = (&res.image, &file) {
                let text = hexfile::write_intel_hex(&hexfile::map_from_image(&chip, img, a.flags.contains_key("--save-full")));
                if let Err(e) = std::fs::write(f, text) {
                    return fail(&tf!("No se pudo guardar {f}: {e}", "Could not save {f}: {e}", f = f, e = e));
                }
            }
            if json {
                println!(
                    "{}",
                    json!({"type":"result","ok":true,"message":res.message,"firmware":res.firmware,"chip_id":res.chip_id.map(|i| format!("{i:04X}"))})
                );
            } else {
                eprintln!("\r{}", res.message);
            }
            0
        }
        Err(e) => match out.id_mismatch {
            // El chip del zócalo no es el elegido: se dice qué chips de la lista tienen ese ID y cómo seguir.
            Some(read) => {
                let like: Vec<&str> = chips.iter().filter(|c| c.has_chip_id() && c.id_matches(read)).map(|c| c.name.as_str()).collect();
                crate::diagnostics::event("ERROR", "cli.error", &e);
                if json {
                    println!(
                        "{}",
                        json!({"type":"result","ok":false,"message":e,"needs_id":true,"chip_id":format!("{read:04X}"),"looks_like":like})
                    );
                } else {
                    eprintln!("\nError: {e}");
                    if !like.is_empty() {
                        eprintln!("{}", tf!("Ese ID es el de: {}", "That ID belongs to: {}", like.join(", ")));
                    }
                    eprintln!(
                        "{}",
                        t!(
                            "Si está seguro de que el chip es el elegido, repita con --accept-id.",
                            "If you are sure the chip is the selected one, repeat with --accept-id."
                        )
                    );
                }
                1
            }
            None => fail(&e),
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_unreadable_cid_is_an_error_and_not_another_chip_list() {
        let missing = std::env::temp_dir().join("picbrncraft-no-existe.cid");
        let empty = std::env::temp_dir().join(format!("picbrncraft-sin-chips-{}.cid", std::process::id()));
        std::fs::write(&empty, "esto no es una lista de chips\n").unwrap();
        for cid in [missing.to_str().unwrap(), empty.to_str().unwrap(), ""] {
            for command in ["chips", "info"] {
                let args: Vec<String> = [command, "--sim", "--chip", "16F887", "--cid", cid].iter().map(|s| s.to_string()).collect();
                assert_eq!(super::main(&args), 1, "{command} --cid '{cid}'");
            }
        }
        let _ = std::fs::remove_file(empty);
    }
}

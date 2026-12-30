//! Operaciones completas (programar, leer, verificar, borrar, blank, info)
//! armadas con los comandos del protocolo. Las usan la ventana y la línea de comandos.

use crate::chipdb::{Chip, CoreFamily};
use crate::hexfile::Image;
use crate::protocol::{firmware_name, ChipConfig, Link, Res, SerialLink, K150};
use crate::sim::{SimChip, SimLink};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Connection {
    pub port: String,
    pub baud: u32,
    pub dtr_positive: bool,
    pub simulate: bool,
    /// Usar el PL2303 directo por USB con el driver propio (pl2303.rs) en vez de un puerto COM.
    pub usb_direct: bool,
    /// Usar un PICkit 3 (ICSP, ver pk3.rs) en vez de la placa K150.
    pub pk3: bool,
    /// El PICkit 3 alimenta el circuito a 5 V.
    pub pk3_power: bool,
    /// VDD que da el PICkit 3 (None = el nominal del chip).
    pub pk3_volts: Option<f32>,
    /// La persona aceptó borrar o programar con el PICkit 3 un chip sin probar.
    pub accept_untested: bool,
}

impl Default for Connection {
    fn default() -> Self {
        Connection {
            port: crate::settings::default_port(),
            baud: 19200,
            dtr_positive: true,
            simulate: false,
            usb_direct: false,
            pk3: false,
            pk3_power: false,
            pk3_volts: None,
            accept_untested: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProgramOptions {
    pub rom: bool,
    pub eeprom: bool,
    pub fuses: bool,
    pub erase_first: bool,
    pub verify_after: bool,
    pub ignore_blank: bool,
    /// Conserva la palabra de calibración que trae el chip (OSCCAL).
    pub keep_cal: bool,
    /// Comprueba antes de borrar que el ID del chip del zócalo es el del chip elegido.
    pub check_id: bool,
    /// En un 18F, anota la fecha en IDLOC2..4 si esos bytes vienen vacíos.
    pub stamp_date: bool,
}

impl Default for ProgramOptions {
    fn default() -> Self {
        ProgramOptions {
            rom: true,
            eeprom: true,
            fuses: true,
            erase_first: true,
            verify_after: true,
            ignore_blank: false,
            keep_cal: true,
            check_id: true,
            stamp_date: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Op {
    Program(Image, ProgramOptions),
    Read,
    Verify(Image),
    /// `check_id`: comprobar antes el ID del chip (ver `check_chip_id`).
    Erase {
        check_id: bool,
    },
    Blank,
    Info,
    WriteCal(u16),
    /// Deja VCC/VPP encendidos N segundos (sin chip) para medirlos en el zócalo.
    VoltageTest(u32),
    /// Solo reinicia la placa y pregunta versión y protocolo (sin voltajes).
    Ping,
}

impl Op {
    pub fn name(&self) -> &'static str {
        match self {
            Op::Program(..) => t!("Programar", "Program"),
            Op::Read => t!("Leer", "Read"),
            Op::Verify(_) => t!("Verificar HEX", "Verify HEX"),
            Op::Erase { .. } => t!("Borrar", "Erase"),
            Op::Blank => t!("Verificar PIC", "Verify PIC"),
            Op::Info => t!("Info del chip", "Chip info"),
            Op::WriteCal(_) => t!("Calibración", "Calibration"),
            Op::VoltageTest(_) => t!("Prueba de voltajes", "Voltage test"),
            Op::Ping => t!("Probar conexión", "Test connection"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub message: String,
    pub image: Option<Image>,
    pub firmware: Option<String>,
    pub chip_id: Option<u16>,
}

pub trait Reporter {
    fn progress(&mut self, fraction: f32, text: &str);
    fn log(&mut self, text: &str);
    /// El chip del zócalo no es el elegido (ID leído). La operación termina con error justo después; quien la
    /// lanzó puede preguntar y repetirla con la comprobación desactivada.
    fn id_mismatch(&mut self, _read: u16) {}
    /// Empieza o termina la carga del firmware del PICkit 3, que se reinicia en el USB.
    fn pk3_loading(&mut self, _loading: bool) {}
}

/// Antes de borrar o programar, como MicroBrn (estado 15): el ID del chip (0x2006) debe ser el del chip elegido.
/// Microchip lo da en la especificación de programación de cada chip; los bits bajos son la revisión.
/// Sin esto, un chip equivocado se grabaría con la secuencia de voltajes y el algoritmo de otro.
/// Devuelve la configuración leída para no volver a leerla: dos lecturas seguidas dañan la calibración.
fn check_chip_id<L: Link>(k: &mut K150<L>, chip: &Chip, rep: &mut dyn Reporter) -> Res<Option<ChipConfig>> {
    if !chip.has_chip_id() {
        rep.log(&tf!(
            "{} no tiene ID de chip: no se puede comprobar que sea el del zócalo",
            "{} has no chip ID: cannot check that it is the one in the socket",
            chip.name
        ));
        return Ok(None);
    }
    let cfg = k.read_config()?;
    let read = cfg.chip_id;
    if chip.id_matches(read) {
        return Ok(Some(cfg));
    }
    rep.id_mismatch(read);
    if read == 0 || read & 0x3FFF == 0x3FFF {
        return Err(tf!(
            "No se detecta el chip: su ID se lee como {read:04X}. Compruebe que esté bien puesto en el zócalo (o el cable ICSP) y que sea un {}",
            "No chip detected: its ID reads as {read:04X}. Check that it is seated correctly in the socket (or the ICSP cable) and that it is a {}",
            chip.name,
            read = read
        ));
    }
    Err(tf!(
        "El chip del zócalo no es un {}: su ID es {read:04X} y el de {} es {:04X}. No se ha borrado ni grabado nada",
        "The chip in the socket is not a {}: its ID is {read:04X} and {}'s is {:04X}. Nothing was erased or written",
        chip.name,
        chip.name,
        chip.chip_id,
        read = read
    ))
}

pub fn run(conn: &Connection, sim: Option<Arc<Mutex<SimChip>>>, chip: &Chip, op: &Op, rep: &mut dyn Reporter) -> Res<Outcome> {
    use crate::diagnostics::event;

    let transport = if conn.simulate {
        "simulator"
    } else if conn.pk3 {
        "pickit3"
    } else if conn.usb_direct {
        "usb"
    } else {
        &conn.port
    };
    event(
        "INFO",
        "operation.start",
        &format!("operation={} chip={} transport={transport} baud={} dtr_positive={}", op.name(), chip.name, conn.baud, conn.dtr_positive),
    );
    if let Op::Program(_, options) = op {
        event(
            "INFO",
            "operation.options",
            &format!(
                "{options:?} program_delay={} power_sequence={} erase_mode={}",
                chip.program_delay, chip.power_sequence, chip.erase_mode
            ),
        );
    }

    let start = std::time::Instant::now();
    let mut reporter = DiagnosticReporter { inner: rep, stage: "open".into() };
    let result = run_with_connection(conn, sim, chip, op, &mut reporter);
    // Si el chip leído trae algo en el ID se muestra (con el PICkit 3 ya lo registra pk3.rs).
    if let Some(image) = result.as_ref().ok().and_then(|outcome| outcome.image.as_ref()) {
        if !conn.pk3 && image.id != Image::blank(chip).id && image.id.iter().any(|&b| b != 0xFF) {
            let id: Vec<String> = image.id.iter().map(|b| format!("{b:02X}")).collect();
            reporter.log(&tf!("ID de usuario: {}", "User ID: {}", id.join(" ")));
        }
    }
    // Lo leído de un 18F puede traer la fecha en que se grabó.
    let read = result.as_ref().ok().and_then(|outcome| outcome.image.as_ref()).filter(|_| chip.family() == CoreFamily::Bit16);
    if let Some(date) = read.and_then(|image| stamped_date(&image.id)) {
        reporter.log(&tf!("Fecha anotada en el ID del chip: {date}", "Date written in the chip ID: {date}", date = date));
    }
    let elapsed_ms = start.elapsed().as_millis();
    match &result {
        Ok(outcome) => event("INFO", "operation.finish", &format!("elapsed_ms={elapsed_ms} {}", outcome.message)),
        Err(error) => event("ERROR", "operation.fail", &format!("elapsed_ms={elapsed_ms} stage={} {error}", reporter.stage)),
    }
    result
}

/// Reparte la barra de avance entre fases: lo que la fase informa de 0 a 1 cae entre `base` y `base + span`.
/// Así grabar y verificar no hacen retroceder ni se estancan la barra (la verificación vuelve a leer de 0 a 1).
struct Scaled<'a> {
    inner: &'a mut dyn Reporter,
    base: f32,
    span: f32,
    prefix: &'static str,
}

impl Reporter for Scaled<'_> {
    fn progress(&mut self, fraction: f32, text: &str) {
        let text = if self.prefix.is_empty() { text.to_owned() } else { format!("{}{text}", self.prefix) };
        self.inner.progress(self.base + self.span * fraction.clamp(0.0, 1.0), &text);
    }

    fn log(&mut self, text: &str) {
        self.inner.log(text);
    }

    fn id_mismatch(&mut self, read: u16) {
        self.inner.id_mismatch(read);
    }
}

struct DiagnosticReporter<'a> {
    inner: &'a mut dyn Reporter,
    stage: String,
}

impl Reporter for DiagnosticReporter<'_> {
    fn progress(&mut self, fraction: f32, text: &str) {
        if self.stage != text && fraction < 1.0 {
            self.stage = text.to_owned();
            crate::diagnostics::event("INFO", "operation.stage", text);
        }
        self.inner.progress(fraction, text);
    }

    fn log(&mut self, text: &str) {
        crate::diagnostics::event("INFO", "operation.detail", text);
        self.inner.log(text);
    }

    fn id_mismatch(&mut self, read: u16) {
        crate::diagnostics::event("WARN", "operation.chip_id", &format!("read={read:04X}"));
        self.inner.id_mismatch(read);
    }
}

/// Escribe `yymmdd` en IDLOC2..4 (año, mes y día en BCD) solo si los tres están vacíos.
fn stamp(id: &mut [u8], yymmdd: &str) -> bool {
    let Some(slot) = id.get_mut(2..5).filter(|s| s.iter().all(|&b| b == 0xFF)) else { return false };
    for (byte, digits) in slot.iter_mut().zip(yymmdd.as_bytes().chunks(2)) {
        *byte = ((digits[0] - b'0') << 4) | (digits[1] - b'0');
    }
    true
}

/// La fecha de IDLOC2..4 como «dd/mm/20aa», si lo que hay ahí es una fecha.
fn stamped_date(id: &[u8]) -> Option<String> {
    let bcd = |b: u8| (b >> 4 < 10 && b & 15 < 10).then(|| (b >> 4) * 10 + (b & 15));
    let [y, m, d] = [bcd(*id.get(2)?)?, bcd(*id.get(3)?)?, bcd(*id.get(4)?)?];
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{d:02}/{m:02}/20{y:02}"))
}

fn run_with_connection(conn: &Connection, sim: Option<Arc<Mutex<SimChip>>>, chip: &Chip, op: &Op, rep: &mut dyn Reporter) -> Res<Outcome> {
    // Antes que nada: en la placa, hasta leer aplica VPP.
    if !chip.board_takes() && (conn.simulate || !conn.pk3) && !matches!(op, Op::Ping) {
        return Err(tf!(
            "El {} solo se maneja con el PICkit 3: la placa K150 no lo admite",
            "The {} is only handled with the PICkit 3: the K150 board does not support it",
            chip.name
        ));
    }
    let stamped;
    let mut op = op;
    if let Op::Program(img, opts) = op {
        if opts.stamp_date && chip.family() == CoreFamily::Bit16 {
            let mut img = img.clone();
            let today = chrono::Local::now().format("%y%m%d").to_string();
            if stamp(&mut img.id, &today) {
                rep.log(&tf!(
                    "Se anota la fecha de hoy en el ID (IDLOC2..4): {}",
                    "Today's date is written to the ID (IDLOC2..4): {}",
                    stamped_date(&img.id).unwrap_or_default()
                ));
                stamped = Op::Program(img, opts.clone());
                op = &stamped;
            }
        }
    }
    if conn.simulate {
        let sim = sim.unwrap_or_default();
        let link = SimLink::new(sim);
        run_on(K150::new(link), conn, chip, op, rep)
    } else if conn.pk3 {
        crate::pk3::run(chip, op, conn.pk3_power, conn.pk3_volts, conn.accept_untested, rep)
    } else if conn.usb_direct {
        rep.log(&tf!(
            "Abriendo el PL2303 directo por USB (WinUSB) a {} baudios",
            "Opening the PL2303 over direct USB (WinUSB) at {} baud",
            conn.baud
        ));
        let link = crate::pl2303::Pl2303Link::open(conn.baud)?;
        run_on(K150::new(link), conn, chip, op, rep)
    } else {
        rep.log(&tf!("Abriendo {} a {} baudios", "Opening {} at {} baud", conn.port, conn.baud));
        let link = SerialLink::open(&conn.port, conn.baud)?;
        run_on(K150::new(link), conn, chip, op, rep)
    }
}

/// ProgramDelay mínimo al grabar la EEPROM (unidad ≈ 98,7 µs: 100 ≈ 9,9 ms).
const EEPROM_MIN_DELAY: u8 = 100;
/// Bits de la calibración BandGap en la palabra de configuración 0x2007 (12F629/675, 16F630/676).
const BANDGAP_BITS: u16 = 0x3000;

/// Vuelve a enviar los datos del chip (comando 3) con los voltajes apagados.
fn reconfigure<L: Link>(k: &mut K150<L>, chip: &Chip) -> Res<()> {
    k.vpp_off()?;
    k.init_vars(chip)?;
    k.vpp_on()
}

fn pad16(words: &mut Vec<u16>, blank: u16) {
    while !words.len().is_multiple_of(16) {
        words.push(blank);
    }
}

fn run_on<L: Link>(mut k: K150<L>, conn: &Connection, chip: &Chip, op: &Op, rep: &mut dyn Reporter) -> Res<Outcome> {
    rep.progress(0.0, t!("Reiniciando programador", "Resetting the programmer"));
    let fw = k.reset(conn.dtr_positive)?;
    let fw_name = firmware_name(fw).to_string();
    rep.log(&tf!(
        "Programador listo: firmware {fw_name} (código {fw})",
        "Programmer ready: firmware {fw_name} (code {fw})",
        fw_name = fw_name,
        fw = fw
    ));
    k.start(crate::protocol::cmd::NOP)?;
    if let Op::Ping = op {
        let ver = k.version()?;
        let proto = k.protocol()?;
        log_cleanup("end", k.end());
        let message = tf!(
            "Conexión correcta: placa {} (tipo {fw}), versión {ver}, protocolo {proto}",
            "Connection OK: board {} (type {fw}), version {ver}, protocol {proto}",
            fw_name,
            fw = fw,
            ver = ver,
            proto = proto
        );
        rep.progress(1.0, &message);
        return Ok(Outcome { message, image: None, firmware: Some(fw_name), chip_id: None });
    }
    k.init_vars(chip)?;
    rep.log(&tf!("Chip configurado: {}", "Chip configured: {}", chip.description()));
    k.vpp_on()?;
    let result = do_op(&mut k, chip, op, rep, conn.dtr_positive);
    // Apagar voltajes y salir aunque algo haya fallado.
    log_cleanup("vpp_off", k.vpp_off());
    log_cleanup("end", k.end());
    let mut out = result?;
    out.firmware = Some(fw_name);
    rep.progress(1.0, &out.message);
    Ok(out)
}

fn log_cleanup(step: &str, result: Res<()>) {
    if let Err(error) = result {
        crate::diagnostics::event("WARN", "operation.cleanup", &format!("{step}: {error}"));
    }
}

fn read_all<L: Link>(k: &mut K150<L>, chip: &Chip, rep: &mut dyn Reporter) -> Res<(Image, u16)> {
    let fam = chip.family();
    let rom_n = chip.rom_size as usize;
    let rom = k.read_rom(rom_n, &mut |d, t| rep.progress(0.05 + 0.75 * d as f32 / t.max(1) as f32, t!("Leyendo ROM", "Reading ROM")))?;
    let mask = fam.word_mask();
    let rom: Vec<u16> = rom.into_iter().map(|w| w & mask).collect();
    let eeprom = if chip.eeprom_size > 0 {
        k.read_eeprom(chip.eeprom_size as usize, &mut |d, t| {
            rep.progress(0.8 + 0.15 * d as f32 / t.max(1) as f32, t!("Leyendo EEPROM", "Reading EEPROM"))
        })?
    } else {
        vec![]
    };
    rep.progress(0.96, t!("Leyendo configuración", "Reading configuration"));
    let cfg = k.read_config()?;
    let n = chip.fuse_count();
    let idn = crate::hexfile::id_len(fam);
    let img = Image {
        rom,
        eeprom,
        id: cfg.id[..idn].to_vec(),
        fuses: cfg.fuses[..n.min(7)].iter().map(|f| f & mask).collect(),
        cal: if chip.cal_word { Some(cfg.cal) } else { None },
        config2: if chip.is_16f88x() { Some(cfg.fuses[1] & mask) } else { None },
        cal2009: if chip.is_16f88x() { Some(cfg.fuses[2] & mask) } else { None },
    };
    Ok((img, cfg.chip_id))
}

/// Bits de cada palabra de fusibles que importan al comparar.
pub(crate) fn fuse_mask(chip: &Chip, k: usize) -> u16 {
    let m: u16 = chip.lists.iter().filter(|l| l.fuse == k).map(|l| l.mask()).fold(0, |a, b| a | b);
    if m == 0 {
        chip.family().word_mask()
    } else {
        m
    }
}

/// El chip leído no tiene nada grabado: ROM (salvo la calibración de fábrica) y EEPROM en blanco.
fn chip_is_empty(chip: &Chip, got: &Image) -> bool {
    let blank = chip.family().word_mask();
    let last_cal = if chip.cal_word { (chip.rom_size as usize).checked_sub(1) } else { None };
    let rom_blank = got.rom.iter().take(chip.rom_size as usize).enumerate().all(|(i, &w)| w == blank || Some(i) == last_cal);
    let eeprom_blank = chip.eeprom_size == 0 || got.eeprom.iter().take(chip.eeprom_size as usize).all(|&b| b == 0xFF);
    rom_blank && eeprom_blank
}

pub fn compare(chip: &Chip, want: &Image, got: &Image, check_rom: bool, check_ee: bool, check_fuses: bool) -> Vec<String> {
    let mut errs = Vec::new();
    if check_rom {
        let used = want.used_rom_words(chip);
        let last_cal = if chip.cal_word { chip.rom_size as usize - 1 } else { usize::MAX };
        for i in 0..used.min(got.rom.len()) {
            if i == last_cal {
                continue;
            }
            if want.rom[i] != got.rom[i] {
                errs.push(tf!(
                    "ROM {i:04X}: esperado {:04X}, leído {:04X}",
                    "ROM {i:04X}: expected {:04X}, read {:04X}",
                    want.rom[i],
                    got.rom[i],
                    i = i
                ));
                if errs.len() >= 8 {
                    return errs;
                }
            }
        }
    }
    if check_ee {
        for i in 0..want.used_eeprom_bytes().min(got.eeprom.len()) {
            if want.eeprom[i] != got.eeprom[i] {
                errs.push(tf!(
                    "EEPROM {i:02X}: esperado {:02X}, leído {:02X}",
                    "EEPROM {i:02X}: expected {:02X}, read {:02X}",
                    want.eeprom[i],
                    got.eeprom[i],
                    i = i
                ));
                if errs.len() >= 8 {
                    return errs;
                }
            }
        }
    }
    if check_fuses {
        for (k, (&a, &b)) in want.fuses.iter().zip(got.fuses.iter()).enumerate() {
            let m = fuse_mask(chip, k);
            if (a ^ b) & m != 0 {
                let diffs = crate::chipdb::fuse_differences(chip, k, a, b);
                let detail = if diffs.is_empty() { String::new() } else { format!(" ({})", diffs.join("; ")) };
                errs.push(tf!(
                    "Fusible {}: esperado {a:04X}, leído {b:04X}{detail}",
                    "Fuse {}: expected {a:04X}, read {b:04X}{detail}",
                    k + 1,
                    a = a,
                    b = b,
                    detail = detail
                ));
            }
        }
    }
    errs
}

fn do_op<L: Link>(k: &mut K150<L>, chip: &Chip, op: &Op, rep: &mut dyn Reporter, dtr: bool) -> Res<Outcome> {
    let fam = chip.family();
    let blank = fam.word_mask();
    let mut out = Outcome { message: String::new(), image: None, firmware: None, chip_id: None };
    match op {
        Op::Ping => out.message = t!("Conexión correcta", "Connection OK").into(),
        Op::Info => {
            let cfg = k.read_config()?;
            let ver = k.version().ok();
            let proto = k.protocol().ok();
            out.chip_id = Some(cfg.chip_id);
            let id_txt = if !chip.has_chip_id() {
                t!("este chip no tiene ID de dispositivo", "this chip has no device ID").to_string()
            } else if chip.id_matches(cfg.chip_id) {
                tf!("coincide con {} (revisión {})", "matches {} (revision {})", chip.name, cfg.chip_id & 0x1F)
            } else {
                tf!("NO coincide con {} (se esperaba {:04X})", "does NOT match {} (expected {:04X})", chip.name, chip.chip_id)
            };
            // 16F88x: la calibración de fábrica está en 0x2009 (no en `cfg.cal`) y CONFIG2 en 0x2008; ambas solo informativas.
            // Los chips sin palabra de calibración (CALword=N) no la muestran: lo leído es la última palabra de la ROM.
            let cal_txt = if chip.is_16f88x() {
                format!(
                    "{}. ",
                    tf!(
                        "Calibración de fábrica (0x2009) {:04X}, CONFIG2 (0x2008) {:04X}",
                        "Factory calibration (0x2009) {:04X}, CONFIG2 (0x2008) {:04X}",
                        cfg.fuses[2] & fam.word_mask(),
                        cfg.fuses[1] & fam.word_mask()
                    )
                )
            } else if chip.cal_word {
                format!("{}. ", tf!("Calibración {:04X}", "Calibration {:04X}", cfg.cal))
            } else {
                String::new()
            };
            rep.log(&tf!(
                "ID leído {:04X}: {id_txt}. Fusibles {}. {cal_txt}Versión {:?}, protocolo {:?}",
                "ID read {:04X}: {id_txt}. Fuses {}. {cal_txt}Version {:?}, protocol {:?}",
                cfg.chip_id,
                cfg.fuses[..chip.fuse_count().min(7)].iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "),
                ver,
                proto,
                id_txt = id_txt,
                cal_txt = cal_txt
            ));
            out.message = tf!("ID del chip {:04X}: {id_txt}", "Chip ID {:04X}: {id_txt}", cfg.chip_id, id_txt = id_txt);
        }
        Op::Read => {
            let (img, id) = read_all(k, chip, rep)?;
            out.chip_id = Some(id);
            out.message =
                tf!("Lectura completa: {} palabras de ROM con datos", "Read complete: {} ROM words with data", img.used_rom_words(chip));
            out.image = Some(img);
        }
        Op::Verify(want) => {
            let (got, _) = read_all(k, chip, rep)?;
            let errs = compare(chip, want, &got, true, chip.eeprom_size > 0, true);
            if errs.is_empty() {
                out.message =
                    t!("Verificación correcta: el chip coincide con el archivo", "Verification OK: the chip matches the file").into();
            } else if chip_is_empty(chip, &got) {
                // Un chip vacío no es un error: no hay nada que comparar. Se dice lo que se encontró.
                let words = want.used_rom_words(chip);
                rep.log(&tf!(
                    "El chip no tiene programa ni datos (toda la memoria está en blanco); el archivo tiene {words} palabras de ROM",
                    "The chip has no program or data (all its memory is blank); the file has {words} ROM words",
                    words = words
                ));
                out.message = t!(
                    "El chip está vacío (en blanco): no hay programa que comparar con el archivo",
                    "The chip is empty (blank): there is no program to compare with the file"
                )
                .into();
            } else {
                for e in &errs {
                    rep.log(e);
                }
                return Err(tf!("La verificación falló: {}", "Verification failed: {}", errs[0]));
            }
        }
        Op::Erase { check_id } => {
            if *check_id {
                check_chip_id(k, chip, rep)?;
            }
            if !chip.flash {
                return Err(tf!(
                    "{} no es Flash: no se puede borrar eléctricamente",
                    "{} is not Flash: it cannot be erased electrically",
                    chip.name
                ));
            }
            rep.progress(0.3, t!("Borrando", "Erasing"));
            k.erase()?;
            out.message = t!("Chip borrado", "Chip erased").into();
        }
        Op::Blank => {
            rep.progress(0.2, t!("Comprobando ROM en blanco", "Checking that ROM is blank"));
            let rom = k.rom_blank(chip)?;
            let ee = if chip.eeprom_size > 0 { Some(k.eeprom_blank()?) } else { None };
            out.message = match (rom, ee) {
                (Ok(()), None | Some(true)) => t!("El chip está en blanco", "The chip is blank").into(),
                (Err(c), _) => tf!("La ROM NO está en blanco (respuesta {c})", "ROM is NOT blank (reply {c})", c = c),
                (Ok(()), Some(false)) => t!("La ROM está en blanco pero la EEPROM no", "ROM is blank but EEPROM is not").into(),
            };
        }
        Op::VoltageTest(secs) => {
            let (seq, fast) = chip.power_code();
            rep.log(&tf!(
                "Voltajes encendidos con {} (secuencia {seq}{}): mida ahora en el zócalo",
                "Voltages on with {} (sequence {seq}{}): measure at the socket now",
                chip.power_sequence,
                if fast { t!(", rápida", ", fast") } else { "" },
                seq = seq
            ));
            let total = (*secs).clamp(1, 120) * 10;
            for i in 0..total {
                std::thread::sleep(std::time::Duration::from_millis(100));
                rep.progress(i as f32 / total as f32, t!("Voltajes encendidos", "Voltages on"));
            }
            out.message = tf!(
                "Prueba terminada: voltajes encendidos {} s y apagados",
                "Test finished: voltages were on for {} s and are now off",
                total / 10
            );
        }
        Op::WriteCal(cal) => {
            let fuse = chip.blank_fuses()[0];
            k.program_cal(*cal, fuse)?;
            out.message = tf!("Calibración {cal:04X} programada", "Calibration {cal:04X} written", cal = cal);
        }
        Op::Program(img, opts) => {
            // La grabación ocupa la primera parte de la barra y la verificación (que relee todo) el resto.
            let write_span = if opts.verify_after { 0.55 } else { 1.0 };
            let mut scaled = Scaled { inner: &mut *rep, base: 0.0, span: write_span, prefix: "" };
            let rep: &mut dyn Reporter = &mut scaled;
            let mut img = img.clone();
            let cfg_id = if opts.check_id { check_chip_id(k, chip, rep)? } else { None };
            // Calibración original (OSCCAL) antes de borrar.
            let mut saved_cal = None;
            // BandGap (12F629/675, 16F630/676): calibración de fábrica en los bits 13–12 de 0x2007. El borrado
            // la quita y el comando 9 graba la palabra tal cual, así que se lee antes y se copia a los fusibles
            // que se graban. MicroBrn hace lo mismo, restaurándola con el comando 10 tras borrar.
            // Una sola lectura de la configuración (la de la comprobación del ID, si la hubo): en la placa, una
            // segunda seguida devolvió una calibración que no era la del chip (00A1 en vez de 343C en un 12F675)
            // y se grabó en 0x3FF.
            let keep_bg = chip.band_gap && opts.keep_cal && opts.fuses && fam != CoreFamily::Bit16;
            let cfg_before = match cfg_id {
                Some(cfg) => Some(cfg),
                None if keep_bg || (chip.cal_word && opts.keep_cal) => Some(k.read_config()?),
                None => None,
            };
            if let (true, Some(cfg)) = (keep_bg, &cfg_before) {
                let bg = cfg.fuses[0] & BANDGAP_BITS;
                if img.fuses[0] & BANDGAP_BITS != bg {
                    rep.log(&tf!(
                        "Se conserva la calibración BandGap original (bits 13–12 = {bg})",
                        "Keeping the original BandGap calibration (bits 13–12 = {bg})",
                        bg = format!("{:02b}", bg >> 12)
                    ));
                }
                img.fuses[0] = (img.fuses[0] & !BANDGAP_BITS) | bg;
            }
            if let (true, Some(cfg)) = (chip.cal_word && opts.keep_cal, &cfg_before) {
                if fam != CoreFamily::Bit16 && chip.rom_size > 0 && cfg.cal != blank && cfg.cal != 0 {
                    let last = chip.rom_size as usize - 1;
                    img.rom[last] = cfg.cal & blank;
                    saved_cal = Some(cfg.cal);
                    rep.log(&tf!("Se conserva la calibración original {:04X}", "Keeping the original calibration {:04X}", cfg.cal));
                } else if fam != CoreFamily::Bit16 && chip.rom_size > 0 {
                    rep.log(&tf!(
                        "Aviso: el chip no trae calibración original (se leyó {:04X}); una grabación fallida anterior pudo borrarla. CALIB escribe una",
                        "Warning: the chip has no original calibration (read {:04X}); an earlier failed write may have erased it. CALIB writes one",
                        cfg.cal
                    ));
                }
            }
            if chip.flash && opts.erase_first {
                rep.progress(0.03, t!("Borrando", "Erasing"));
                k.erase()?;
                k.vpp_cycle()?;
                rep.log(t!("Chip borrado", "Chip erased"));
                if let Some(cal) = saved_cal {
                    rep.log(&tf!(
                        "Anote la calibración {cal:04X}: si la grabación falla ahora, el chip queda borrado sin ella (CALIB la restaura)",
                        "Write down calibration {cal:04X}: if programming fails now the chip is left erased without it (CALIB restores it)",
                        cal = cal
                    ));
                }
            } else if !opts.ignore_blank {
                rep.progress(0.03, t!("Comprobando que esté en blanco", "Checking that it is blank"));
                if let Err(c) = k.rom_blank(chip)? {
                    return Err(tf!(
                        "El chip no está en blanco (respuesta {c}). Bórrelo o active 'Ignorar blank check'",
                        "The chip is not blank (reply {c}). Erase it or enable 'Skip blank check'",
                        c = c
                    ));
                }
                k.vpp_cycle()?;
            }
            if opts.rom {
                let mut used = img.used_rom_words(chip);
                if chip.cal_word && opts.keep_cal {
                    used = chip.rom_size as usize;
                }
                if used > 0 {
                    let mut words: Vec<u16> = img.rom[..used].to_vec();
                    pad16(&mut words, blank);
                    words.truncate(chip.rom_size as usize);
                    rep.log(&tf!("Programando {} palabras de ROM", "Writing {} ROM words", words.len()));
                    let write = |k: &mut K150<L>, rep: &mut dyn Reporter| {
                        k.program_rom(&words, &mut |d, t| {
                            rep.progress(0.05 + 0.6 * d as f32 / t.max(1) as f32, t!("Programando ROM", "Writing ROM"))
                        })
                    };
                    if let Err(first) = write(k, rep) {
                        // La placa a veces rechaza el primer bloque y al repetir graba bien (issue #22). Solo se
                        // reintenta si se puede volver a borrar: así el chip no queda sin programa ni calibración.
                        if !(chip.flash && opts.erase_first) {
                            return Err(first);
                        }
                        rep.log(&tf!("{first}. Se borra y se reintenta una vez", "{first}. Erasing and retrying once", first = first));
                        // Puede haber quedado parte del bloque en la línea: se reinicia la placa antes de repetir.
                        k.reset(dtr)?;
                        k.start(crate::protocol::cmd::NOP)?;
                        k.init_vars(chip)?;
                        k.vpp_on()?;
                        k.erase()?;
                        k.vpp_cycle()?;
                        write(k, rep).map_err(|e| match saved_cal {
                            Some(cal) => tf!(
                                "{e}. Calibración original {cal:04X}: restáurela con CALIB",
                                "{e}. Original calibration {cal:04X}: restore it with CALIB",
                                e = e,
                                cal = cal
                            ),
                            None => e,
                        })?;
                    }
                    k.vpp_cycle()?;
                }
            }
            if opts.eeprom && chip.eeprom_size > 0 {
                let used = img.used_eeprom_bytes();
                if used > 0 {
                    rep.log(&tf!("Programando {used} bytes de EEPROM", "Writing {used} EEPROM bytes", used = used));
                    // El firmware usa ProgramDelay también para la EEPROM, que tarda más que la Flash:
                    // con 4,9 ms en un 16F628A sus datos acababan en la memoria de programa.
                    let slow = fam != CoreFamily::Bit16 && chip.program_delay < EEPROM_MIN_DELAY;
                    if slow {
                        let mut c = chip.clone();
                        c.program_delay = EEPROM_MIN_DELAY;
                        reconfigure(k, &c)?;
                    }
                    k.program_eeprom(&img.eeprom[..used], &mut |d, t| {
                        rep.progress(0.65 + 0.15 * d as f32 / t.max(1) as f32, t!("Programando EEPROM", "Writing EEPROM"))
                    })?;
                    if slow {
                        reconfigure(k, chip)?;
                    } else {
                        k.vpp_cycle()?;
                    }
                }
            }
            if opts.fuses && chip.is_16f88x() {
                rep.log(t!(
                    "Aviso: el firmware P18A solo escribe CONFIG1 (0x2007); CONFIG2 (0x2008) queda en 3FFF tras el borrado",
                    "Warning: P18A firmware only writes CONFIG1 (0x2007); CONFIG2 (0x2008) stays 3FFF after erasing"
                ));
            }
            if opts.fuses {
                rep.progress(0.82, t!("Programando ID y fusibles", "Writing ID and fuses"));
                k.program_id_fuses(chip, &img.id, &img.fuses)?;
                rep.log(&tf!("Fusibles: {}", "Fuses: {}", img.fuses.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" ")));
                k.vpp_cycle()?;
            }
            if opts.verify_after {
                scaled.base = write_span;
                scaled.span = 0.98 - write_span;
                scaled.prefix = t!("Verificando: ", "Verifying: ");
                let rep: &mut dyn Reporter = &mut scaled;
                rep.log(t!("Verificando", "Verifying"));
                let (got, _) = read_all(k, chip, rep)?;
                let errs = compare(chip, &img, &got, opts.rom, opts.eeprom && chip.eeprom_size > 0, opts.fuses);
                for e in &errs {
                    rep.log(e);
                }
                if !errs.is_empty() {
                    return Err(tf!("Programado, pero la verificación falló: {}", "Programmed, but verification failed: {}", errs[0]));
                }
                out.message = t!("Chip programado y verificado", "Chip programmed and verified").into();
            } else {
                out.message = t!("Chip programado", "Chip programmed").into();
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_date_only_fills_empty_id_bytes() {
        let mut id = vec![1, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        assert!(super::stamp(&mut id, "261228"));
        assert_eq!(id, [1, 0, 0x26, 0x12, 0x28, 0xFF, 0xFF, 0xFF]);
        assert_eq!(super::stamped_date(&id).unwrap(), "28/12/2026");
        assert!(!super::stamp(&mut id, "270101"));
        assert!(super::stamped_date(&[0xFF; 8]).is_none());
    }

    use super::*;

    struct Quiet;
    impl Reporter for Quiet {
        fn progress(&mut self, _: f32, _: &str) {}
        fn log(&mut self, _: &str) {}
    }

    /// Guarda lo que la barra de avance recibiría.
    #[derive(Default)]
    struct Recorder(Vec<(f32, String)>);
    impl Reporter for Recorder {
        fn progress(&mut self, f: f32, text: &str) {
            self.0.push((f, text.to_owned()));
        }
        fn log(&mut self, _: &str) {}
    }

    #[test]
    fn a_pickit_only_chip_never_reaches_the_board() {
        let mut chip = crate::chipdb::builtin().remove(0);
        chip.pk3_only = true;
        let saved = crate::chipdb::parse(&chip.to_cid_block()).remove(0);
        assert!(saved.pk3_only && !saved.board_takes());
        struct Quiet;
        impl Reporter for Quiet {
            fn progress(&mut self, _: f32, _: &str) {}
            fn log(&mut self, _: &str) {}
        }
        let conn = Connection { simulate: true, ..Default::default() };
        assert!(run(&conn, None, &saved, &Op::Read, &mut Quiet).is_err());
    }

    #[test]
    fn progress_never_goes_back_and_verification_has_its_own_share() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let conn = Connection { simulate: true, ..Default::default() };
        let mut img = Image::blank(chip);
        img.rom[0] = 0x1234;
        let mut rec = Recorder::default();
        let sim = Arc::new(Mutex::new(SimChip::default()));
        run(&conn, Some(sim), chip, &Op::Program(img, ProgramOptions::default()), &mut rec).unwrap();
        let fractions: Vec<f32> = rec.0.iter().map(|(f, _)| *f).collect();
        assert!(fractions.windows(2).all(|w| w[1] >= w[0]), "la barra retrocedió: {fractions:?}");
        let (first_verify, _) = rec.0.iter().find(|(_, t)| t.starts_with("Verificando")).expect("la verificación informa su avance");
        assert!(*first_verify >= 0.55, "la verificación debe ocupar el tramo final: {first_verify}");
        assert_eq!(rec.0.last().unwrap().0, 1.0);
    }

    #[test]
    fn program_keeps_the_bandgap_calibration() {
        let text = "CHIPname=12F675
FlashChip=Y
EraseMode=1
PowerSequence=Vpp2Vcc
ProgramDelay=50
CoreType=bit14_B
                    ROMsize=000400
EEPROMsize=00000080
FUSEblank=31FF
CALword=Y
BandGap=Y
ChipID=0FC0
                    LIST1 FUSE1 \"MCLRE\" \"Enabled\"=3FFF \"Disabled\"=3FDF
";
        let chip = &crate::chipdb::parse(text)[0];
        let sim = Arc::new(Mutex::new(SimChip::default()));
        {
            let mut s = sim.lock().unwrap();
            s.insert_blank(chip.chip_id, 0x3FFF);
            s.fuses[0] = 0x11FF; // BandGap de fábrica = 01
            s.rom[0x3FF] = 0x3480; // OSCCAL
        }
        let conn = Connection { simulate: true, ..Default::default() };
        let mut img = Image::blank(chip);
        img.rom[0] = 0x2805;
        img.fuses[0] = 0x31C4; // el HEX trae BandGap = 11
        run(&conn, Some(sim.clone()), chip, &Op::Program(img, ProgramOptions::default()), &mut Quiet).unwrap();
        assert_eq!(sim.lock().unwrap().fuses[0], 0x11C4, "fusibles del HEX con la BandGap original");
        assert_eq!(sim.lock().unwrap().rom[0x3FF], 0x3480, "OSCCAL conservada");
    }

    #[test]
    fn program_and_read_back_in_simulator() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let sim = Arc::new(Mutex::new(SimChip::default()));
        let conn = Connection { simulate: true, ..Default::default() };
        let mut img = Image::blank(chip);
        for (i, word) in img.rom.iter_mut().enumerate().take(100) {
            *word = (i as u16 * 37) & 0x3FFF;
        }
        img.eeprom[0] = 0xAB;
        img.eeprom[3] = 0x01;
        img.fuses[0] = 0x20F4;
        let r = run(&conn, Some(sim.clone()), chip, &Op::Program(img.clone(), ProgramOptions::default()), &mut Quiet);
        assert!(r.is_ok(), "{r:?}");
        let r = run(&conn, Some(sim.clone()), chip, &Op::Read, &mut Quiet).unwrap();
        let got = r.image.unwrap();
        assert_eq!(&got.rom[..100], &img.rom[..100]);
        assert_eq!(got.eeprom[0], 0xAB);
        assert_eq!(got.eeprom[3], 0x01);
        assert_eq!(got.fuses[0], 0x20F4);
        assert!(chip.program_delay < EEPROM_MIN_DELAY);
        assert_eq!(sim.lock().unwrap().eeprom_delay, EEPROM_MIN_DELAY, "la EEPROM se graba con la espera larga");
        let r = run(&conn, Some(sim.clone()), chip, &Op::Blank, &mut Quiet).unwrap();
        assert!(r.message.contains("NO"));
        run(&conn, Some(sim.clone()), chip, &Op::Erase { check_id: true }, &mut Quiet).unwrap();
        let r = run(&conn, Some(sim), chip, &Op::Blank, &mut Quiet).unwrap();
        assert_eq!(r.message, "El chip está en blanco");
    }

    /// 18F: ROM en bytes, ID de 8, 7 fusibles y EEPROM, de HEX a chip y de vuelta.
    /// Solo cubre la app contra `sim.rs`; ningún 18F se ha grabado en la placa.
    #[test]
    fn program_and_read_back_an_18f_in_simulator() {
        let text = "CHIPname=18F4550
EraseMode=4
FlashChip=Y
PowerSequence=VccVpp1
ProgramDelay=10
CoreType=bit16_B
ROMsize=004000
EEPROMsize=00000100
FUSEblank=2700 0F0F 0100 0085 C00F E00F 400F
ChipID=1200
LIST1 FUSE1 \"Oscillator\" \"RC\"=FFFF \"HS\"=FAFF
";
        let chip = &crate::chipdb::parse(text)[0];
        let mut img = Image::blank(chip);
        for i in (0..100).chain(0x3FF0..0x4000) {
            img.rom[i] = (i as u16).wrapping_mul(0x9E37);
        }
        img.id = vec![1, 2, 3, 4, 5, 6, 7, 8];
        img.fuses = vec![0x2700, 0x0F0F, 0x0100, 0x0085, 0xC00F, 0xE00F, 0x400F];
        img.eeprom[0] = 0xAB;
        img.eeprom[0xFF] = 0x5A;
        let hex = crate::hexfile::write_intel_hex(&crate::hexfile::map_from_image(chip, &img, false));
        let (loaded, report) = crate::hexfile::image_from_map(chip, &crate::hexfile::parse_intel_hex(&hex).unwrap());
        assert_eq!(report.outside, 0);

        let sim = Arc::new(Mutex::new(SimChip::default()));
        sim.lock().unwrap().insert_blank(chip.chip_id, 0xFFFF);
        let conn = Connection { simulate: true, ..Default::default() };
        run(&conn, Some(sim.clone()), chip, &Op::Program(loaded, ProgramOptions::default()), &mut Quiet).unwrap();
        let got = run(&conn, Some(sim.clone()), chip, &Op::Read, &mut Quiet).unwrap().image.unwrap();
        assert_eq!(got.rom, img.rom);
        assert_eq!(got.id, img.id);
        assert_eq!(got.fuses, img.fuses);
        assert_eq!(got.eeprom, img.eeprom);
        run(&conn, Some(sim.clone()), chip, &Op::Erase { check_id: true }, &mut Quiet).unwrap();
        let r = run(&conn, Some(sim), chip, &Op::Blank, &mut Quiet).unwrap();
        assert_eq!(r.message, "El chip está en blanco");
    }

    /// Anota el ID que `check_chip_id` informa como equivocado.
    #[derive(Default)]
    struct Mismatch(Option<u16>);
    impl Reporter for Mismatch {
        fn progress(&mut self, _: f32, _: &str) {}
        fn log(&mut self, _: &str) {}
        fn id_mismatch(&mut self, read: u16) {
            self.0 = Some(read);
        }
    }

    #[test]
    fn a_different_chip_in_the_socket_is_not_erased_or_written() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let sim = Arc::new(Mutex::new(SimChip::default()));
        sim.lock().unwrap().insert_blank(0x1060, 0x3FFF); // un 16F628A
        sim.lock().unwrap().rom[0] = 0x1111;
        let conn = Connection { simulate: true, ..Default::default() };
        let mut img = Image::blank(chip);
        img.rom[0] = 0x2222;

        let mut rep = Mismatch::default();
        let err = run(&conn, Some(sim.clone()), chip, &Op::Program(img.clone(), ProgramOptions::default()), &mut rep).unwrap_err();
        assert!(err.contains("1065") && err.contains("2080"), "{err}");
        assert_eq!(rep.0, Some(0x1065));
        assert_eq!(sim.lock().unwrap().rom[0], 0x1111, "no se tocó el chip");

        let mut rep = Mismatch::default();
        run(&conn, Some(sim.clone()), chip, &Op::Erase { check_id: true }, &mut rep).unwrap_err();
        assert_eq!(sim.lock().unwrap().rom[0], 0x1111, "tampoco se borró");

        // Aceptado expresamente: se graba.
        let opts = ProgramOptions { check_id: false, ..Default::default() };
        run(&conn, Some(sim.clone()), chip, &Op::Program(img, opts), &mut Quiet).unwrap();
        assert_eq!(sim.lock().unwrap().rom[0], 0x2222);
    }

    #[test]
    fn the_right_chip_passes_the_id_check() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let sim = Arc::new(Mutex::new(SimChip::default()));
        let conn = Connection { simulate: true, ..Default::default() };
        let mut rep = Mismatch::default();
        run(&conn, Some(sim), chip, &Op::Erase { check_id: true }, &mut rep).unwrap();
        assert_eq!(rep.0, None);
    }

    /// Guarda cada línea del registro.
    #[derive(Default)]
    struct Logs(Vec<String>);
    impl Reporter for Logs {
        fn progress(&mut self, _: f32, _: &str) {}
        fn log(&mut self, text: &str) {
            self.0.push(text.to_owned());
        }
    }

    #[test]
    fn a_rom_word_that_does_not_take_is_reported_with_its_address_and_the_line_stays_in_sync() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let sim = Arc::new(Mutex::new(SimChip::default()));
        sim.lock().unwrap().fail_rom_at = Some(1);
        let conn = Connection { simulate: true, ..Default::default() };
        let mut img = Image::blank(chip);
        img.rom[0] = 0x280B;
        img.rom[5] = 0x1234;
        let err = run(&conn, Some(sim.clone()), chip, &Op::Program(img, ProgramOptions::default()), &mut Quiet).unwrap_err();
        assert!(err.contains("0001") && err.contains("3FFF") && err.contains("borrado"), "{err}");
        assert!(!err.contains("0x4E"), "la 'N' ya no se toma por un error de bloque: {err}");
        // Sin bytes sueltos en la línea, la siguiente operación funciona.
        sim.lock().unwrap().fail_rom_at = None;
        assert!(run(&conn, Some(sim.clone()), chip, &Op::Info, &mut Quiet).is_ok());

        // Un fallo de una sola vez: se reintenta y la grabación termina bien.
        let mut retry = Image::blank(chip);
        retry.rom[1] = 0x1234;
        sim.lock().unwrap().fail_rom_at = Some(1);
        sim.lock().unwrap().fail_rom_once = true;
        run(&conn, Some(sim.clone()), chip, &Op::Program(retry, ProgramOptions::default()), &mut Quiet).unwrap();
        assert_eq!(sim.lock().unwrap().rom[1], 0x1234);
    }

    #[test]
    fn verifying_an_empty_chip_says_so_instead_of_failing() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let sim = Arc::new(Mutex::new(SimChip::default()));
        let conn = Connection { simulate: true, ..Default::default() };
        let mut img = Image::blank(chip);
        img.rom[0] = 0x280B;
        img.rom[4] = 0x00DE;
        let mut logs = Logs::default();
        let r = run(&conn, Some(sim.clone()), chip, &Op::Verify(img.clone()), &mut logs).expect("un chip vacío no es un error");
        assert!(r.message.contains("vacío"), "{}", r.message);
        assert!(logs.0.iter().any(|l| l.contains("no tiene programa")), "{:?}", logs.0);
        assert!(!logs.0.iter().any(|l| l.contains("expected") || l.contains("esperado")), "no se lista palabra por palabra: {:?}", logs.0);
        // Con otro programa grabado sí hay diferencias que informar.
        let mut other = img.clone();
        other.rom[0] = 0x2810;
        run(&conn, Some(sim.clone()), chip, &Op::Program(other, ProgramOptions::default()), &mut Quiet).unwrap();
        let err = run(&conn, Some(sim), chip, &Op::Verify(img), &mut Quiet).unwrap_err();
        assert!(err.contains("falló"), "{err}");
    }

    #[test]
    fn the_original_calibration_is_announced_before_erasing_or_its_absence_is_warned() {
        let chips = crate::chipdb::builtin();
        let mut chip = chips.iter().find(|c| c.name == "16F887").unwrap().clone();
        chip.cal_word = true;
        let conn = Connection { simulate: true, ..Default::default() };
        let program = |sim: &Arc<Mutex<SimChip>>| {
            let mut logs = Logs::default();
            run(&conn, Some(sim.clone()), &chip, &Op::Program(Image::blank(&chip), ProgramOptions::default()), &mut logs).unwrap();
            logs.0
        };
        let sim = Arc::new(Mutex::new(SimChip::default()));
        let logs = program(&sim);
        assert!(logs.iter().any(|l| l.contains("Se conserva la calibración original 3480")), "{logs:?}");
        assert!(logs.iter().any(|l| l.contains("Anote la calibración 3480")), "{logs:?}");
        sim.lock().unwrap().cal = 0x3FFF;
        let logs = program(&sim);
        assert!(logs.iter().any(|l| l.contains("no trae calibración original")), "{logs:?}");
        assert!(!logs.iter().any(|l| l.contains("Anote la calibración")), "{logs:?}");
    }

    #[test]
    fn info_shows_the_factory_calibration_0x2009_and_config2_on_16f88x_only() {
        let chips = crate::chipdb::builtin();
        let conn = Connection { simulate: true, ..Default::default() };
        let info = |name: &str| {
            let chip = chips.iter().find(|c| c.name == name).unwrap();
            let mut logs = Logs::default();
            run(&conn, Some(Arc::new(Mutex::new(SimChip::default()))), chip, &Op::Info, &mut logs).unwrap();
            logs.0.join("\n")
        };
        let l = info("16F887");
        assert!(l.contains("Calibración de fábrica (0x2009)") && l.contains("CONFIG2 (0x2008)"), "{l}");
    }

    #[test]
    fn info_shows_the_calibration_only_on_chips_with_a_calibration_word() {
        let conn = Connection { simulate: true, ..Default::default() };
        let info = |chip: &Chip| {
            let mut logs = Logs::default();
            run(&conn, Some(Arc::new(Mutex::new(SimChip::default()))), chip, &Op::Info, &mut logs).unwrap();
            logs.0.join("\n")
        };
        let chip = |name: &str, cal: &str| {
            let text = format!(
                "CHIPname={name}\nFlashChip=Y\nCoreType=bit14_B\nROMsize=000400\nFUSEblank=3FFF\nCALword={cal}\nChipID=FFFF\nLIST1 FUSE1 \"WDT\" \"On\"=3FFF \"Off\"=3FF7\n"
            );
            crate::chipdb::parse(&text).remove(0)
        };
        let l = info(&chip("12F675", "Y"));
        assert!(l.contains("Calibración ") && l.contains(". Versión"), "{l}");
        let l = info(&chip("16F628A", "N"));
        assert!(!l.contains("Calibración") && l.contains("Fusibles ") && l.contains(". Versión"), "{l}");
    }
}

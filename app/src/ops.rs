//! Operaciones completas (programar, leer, verificar, borrar, blank, info)
//! armadas con los comandos del protocolo. Las usan la ventana y la línea de comandos.

use crate::chipdb::{Chip, CoreFamily};
use crate::hexfile::Image;
use crate::protocol::{firmware_name, Link, Res, SerialLink, K150};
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
}

impl Default for Connection {
    fn default() -> Self {
        Connection { port: "COM1".into(), baud: 19200, dtr_positive: true, simulate: false, usb_direct: false }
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
        }
    }
}

#[derive(Clone, Debug)]
pub enum Op {
    Program(Image, ProgramOptions),
    Read,
    Verify(Image),
    Erase,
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
            Op::Program(..) => "Programar",
            Op::Read => "Leer",
            Op::Verify(_) => "Verificar",
            Op::Erase => "Borrar",
            Op::Blank => "Blank",
            Op::Info => "Info del chip",
            Op::WriteCal(_) => "Calibración",
            Op::VoltageTest(_) => "Prueba de voltajes",
            Op::Ping => "Probar conexión",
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
}

pub fn run(
    conn: &Connection,
    sim: Option<Arc<Mutex<SimChip>>>,
    chip: &Chip,
    op: &Op,
    rep: &mut dyn Reporter,
) -> Res<Outcome> {
    if conn.simulate {
        let sim = sim.unwrap_or_default();
        let link = SimLink::new(sim);
        run_on(K150::new(link), conn, chip, op, rep)
    } else if conn.usb_direct {
        rep.log(&format!("Abriendo el PL2303 directo por USB (WinUSB) a {} baudios", conn.baud));
        let link = crate::pl2303::Pl2303Link::open(conn.baud)?;
        run_on(K150::new(link), conn, chip, op, rep)
    } else {
        rep.log(&format!("Abriendo {} a {} baudios", conn.port, conn.baud));
        let link = SerialLink::open(&conn.port, conn.baud)?;
        run_on(K150::new(link), conn, chip, op, rep)
    }
}

fn pad16(words: &mut Vec<u16>, blank: u16) {
    while !words.len().is_multiple_of(16) {
        words.push(blank);
    }
}

fn run_on<L: Link>(mut k: K150<L>, conn: &Connection, chip: &Chip, op: &Op, rep: &mut dyn Reporter) -> Res<Outcome> {
    rep.progress(0.0, "Reiniciando programador");
    let fw = k.reset(conn.dtr_positive)?;
    let fw_name = firmware_name(fw).to_string();
    rep.log(&format!("Programador listo: firmware {fw_name} (código {fw})"));
    k.start(crate::protocol::cmd::NOP)?;
    if let Op::Ping = op {
        let ver = k.version()?;
        let proto = k.protocol()?;
        let _ = k.end();
        let message = format!(
            "Conexión correcta: placa {} (tipo {fw}), versión {ver}, protocolo {proto}",
            fw_name
        );
        rep.progress(1.0, &message);
        return Ok(Outcome { message, image: None, firmware: Some(fw_name), chip_id: None });
    }
    k.init_vars(chip)?;
    rep.log(&format!("Chip configurado: {}", chip.description()));
    k.vpp_on()?;
    let result = do_op(&mut k, chip, op, rep);
    // Apagar voltajes y salir aunque algo haya fallado.
    let _ = k.vpp_off();
    let _ = k.end();
    let mut out = result?;
    out.firmware = Some(fw_name);
    rep.progress(1.0, &out.message);
    Ok(out)
}

fn read_all<L: Link>(k: &mut K150<L>, chip: &Chip, rep: &mut dyn Reporter) -> Res<(Image, u16)> {
    let fam = chip.family();
    let rom_n = chip.rom_size as usize;
    let rom = k.read_rom(rom_n, &mut |d, t| rep.progress(0.05 + 0.75 * d as f32 / t.max(1) as f32, "Leyendo ROM"))?;
    let mask = fam.word_mask();
    let rom: Vec<u16> = rom.into_iter().map(|w| w & mask).collect();
    let eeprom = if chip.eeprom_size > 0 {
        k.read_eeprom(chip.eeprom_size as usize, &mut |d, t| {
            rep.progress(0.8 + 0.15 * d as f32 / t.max(1) as f32, "Leyendo EEPROM")
        })?
    } else {
        vec![]
    };
    rep.progress(0.96, "Leyendo configuración");
    let cfg = k.read_config()?;
    let n = chip.fuse_count();
    let idn = crate::hexfile::id_len(fam);
    let img = Image {
        rom,
        eeprom,
        id: cfg.id[..idn].to_vec(),
        fuses: cfg.fuses[..n.min(7)].iter().map(|f| f & mask).collect(),
        cal: if chip.cal_word { Some(cfg.cal) } else { None },
    };
    Ok((img, cfg.chip_id))
}

/// Bits de cada palabra de fusibles que importan al comparar.
fn fuse_mask(chip: &Chip, k: usize) -> u16 {
    let m: u16 = chip.lists.iter().filter(|l| l.fuse == k).map(|l| l.mask()).fold(0, |a, b| a | b);
    if m == 0 {
        chip.family().word_mask()
    } else {
        m
    }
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
                errs.push(format!("ROM {i:04X}: esperado {:04X}, leído {:04X}", want.rom[i], got.rom[i]));
                if errs.len() >= 8 {
                    return errs;
                }
            }
        }
    }
    if check_ee {
        for i in 0..want.used_eeprom_bytes().min(got.eeprom.len()) {
            if want.eeprom[i] != got.eeprom[i] {
                errs.push(format!("EEPROM {i:02X}: esperado {:02X}, leído {:02X}", want.eeprom[i], got.eeprom[i]));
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
                errs.push(format!("Fusible {}: esperado {a:04X}, leído {b:04X}{detail}", k + 1));
            }
        }
    }
    errs
}

fn do_op<L: Link>(k: &mut K150<L>, chip: &Chip, op: &Op, rep: &mut dyn Reporter) -> Res<Outcome> {
    let fam = chip.family();
    let blank = fam.word_mask();
    let mut out = Outcome { message: String::new(), image: None, firmware: None, chip_id: None };
    match op {
        Op::Ping => out.message = "Conexión correcta".into(),
        Op::Info => {
            let cfg = k.read_config()?;
            let ver = k.version().ok();
            let proto = k.protocol().ok();
            out.chip_id = Some(cfg.chip_id);
            let id_txt = if !chip.has_chip_id() {
                "este chip no tiene ID de dispositivo".to_string()
            } else if chip.id_matches(cfg.chip_id) {
                format!("coincide con {} (revisión {})", chip.name, cfg.chip_id & 0x1F)
            } else {
                format!("NO coincide con {} (se esperaba {:04X})", chip.name, chip.chip_id)
            };
            rep.log(&format!(
                "ID leído {:04X}: {id_txt}. Fusibles {}. Calibración {:04X}. Versión {:?}, protocolo {:?}",
                cfg.chip_id,
                cfg.fuses[..chip.fuse_count().min(7)].iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "),
                cfg.cal,
                ver,
                proto
            ));
            out.message = format!("ID del chip {:04X}: {id_txt}", cfg.chip_id);
        }
        Op::Read => {
            let (img, id) = read_all(k, chip, rep)?;
            out.chip_id = Some(id);
            out.message = format!("Lectura completa: {} palabras de ROM con datos", img.used_rom_words(chip));
            out.image = Some(img);
        }
        Op::Verify(want) => {
            let (got, _) = read_all(k, chip, rep)?;
            let errs = compare(chip, want, &got, true, chip.eeprom_size > 0, true);
            for e in &errs {
                rep.log(e);
            }
            if errs.is_empty() {
                out.message = "Verificación correcta: el chip coincide con el archivo".into();
            } else {
                return Err(format!("La verificación falló: {}", errs[0]));
            }
        }
        Op::Erase => {
            if !chip.flash {
                return Err(format!("{} no es Flash: no se puede borrar eléctricamente", chip.name));
            }
            rep.progress(0.3, "Borrando");
            k.erase()?;
            out.message = "Chip borrado".into();
        }
        Op::Blank => {
            rep.progress(0.2, "Comprobando ROM en blanco");
            let rom = k.rom_blank(chip)?;
            let ee = if chip.eeprom_size > 0 { Some(k.eeprom_blank()?) } else { None };
            out.message = match (rom, ee) {
                (Ok(()), None | Some(true)) => "El chip está en blanco".into(),
                (Err(c), _) => format!("La ROM NO está en blanco (respuesta {c})"),
                (Ok(()), Some(false)) => "La ROM está en blanco pero la EEPROM no".into(),
            };
        }
        Op::VoltageTest(secs) => {
            let (seq, fast) = chip.power_code();
            rep.log(&format!(
                "Voltajes encendidos con {} (secuencia {seq}{}): mida ahora en el zócalo",
                chip.power_sequence,
                if fast { ", rápida" } else { "" }
            ));
            let total = (*secs).clamp(1, 120) * 10;
            for i in 0..total {
                std::thread::sleep(std::time::Duration::from_millis(100));
                rep.progress(i as f32 / total as f32, "Voltajes encendidos");
            }
            out.message = format!("Prueba terminada: voltajes encendidos {} s y apagados", total / 10);
        }
        Op::WriteCal(cal) => {
            let fuse = chip.blank_fuses()[0];
            k.program_cal(*cal, fuse)?;
            out.message = format!("Calibración {cal:04X} programada");
        }
        Op::Program(img, opts) => {
            let mut img = img.clone();
            // Calibración original (OSCCAL) antes de borrar.
            if chip.cal_word && opts.keep_cal {
                let cfg = k.read_config()?;
                if fam != CoreFamily::Bit16 && chip.rom_size > 0 && cfg.cal != blank && cfg.cal != 0 {
                    let last = chip.rom_size as usize - 1;
                    img.rom[last] = cfg.cal & blank;
                    rep.log(&format!("Se conserva la calibración original {:04X}", cfg.cal));
                }
            }
            if chip.flash && opts.erase_first {
                rep.progress(0.03, "Borrando");
                k.erase()?;
                k.vpp_cycle()?;
                rep.log("Chip borrado");
            } else if !opts.ignore_blank {
                rep.progress(0.03, "Comprobando que esté en blanco");
                if let Err(c) = k.rom_blank(chip)? {
                    return Err(format!(
                        "El chip no está en blanco (respuesta {c}). Bórrelo o active 'Ignorar blank check'"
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
                    rep.log(&format!("Programando {} palabras de ROM", words.len()));
                    k.program_rom(&words, &mut |d, t| {
                        rep.progress(0.05 + 0.6 * d as f32 / t.max(1) as f32, "Programando ROM")
                    })?;
                    k.vpp_cycle()?;
                }
            }
            if opts.eeprom && chip.eeprom_size > 0 {
                let used = img.used_eeprom_bytes();
                if used > 0 {
                    rep.log(&format!("Programando {used} bytes de EEPROM"));
                    k.program_eeprom(&img.eeprom[..used], &mut |d, t| {
                        rep.progress(0.65 + 0.15 * d as f32 / t.max(1) as f32, "Programando EEPROM")
                    })?;
                    k.vpp_cycle()?;
                }
            }
            if opts.fuses && chip.is_16f88x() {
                rep.log("Aviso: el firmware P18A solo escribe CONFIG1 (0x2007); CONFIG2 (0x2008) queda en 3FFF tras el borrado");
            }
            if opts.fuses {
                rep.progress(0.82, "Programando ID y fusibles");
                k.program_id_fuses(chip, &img.id, &img.fuses)?;
                rep.log(&format!(
                    "Fusibles: {}",
                    img.fuses.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" ")
                ));
                k.vpp_cycle()?;
            }
            if opts.verify_after {
                rep.log("Verificando");
                let (got, _) = read_all(k, chip, rep)?;
                let errs = compare(chip, &img, &got, opts.rom, opts.eeprom && chip.eeprom_size > 0, opts.fuses);
                for e in &errs {
                    rep.log(e);
                }
                if !errs.is_empty() {
                    return Err(format!("Programado, pero la verificación falló: {}", errs[0]));
                }
                out.message = "Chip programado y verificado".into();
            } else {
                out.message = "Chip programado".into();
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Quiet;
    impl Reporter for Quiet {
        fn progress(&mut self, _: f32, _: &str) {}
        fn log(&mut self, _: &str) {}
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
        let r = run(&conn, Some(sim.clone()), chip, &Op::Blank, &mut Quiet).unwrap();
        assert!(r.message.contains("NO"));
        run(&conn, Some(sim.clone()), chip, &Op::Erase, &mut Quiet).unwrap();
        let r = run(&conn, Some(sim), chip, &Op::Blank, &mut Quiet).unwrap();
        assert_eq!(r.message, "El chip está en blanco");
    }
}

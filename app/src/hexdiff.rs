//! Compara dos archivos HEX por zonas (ROM, EEPROM, ID, fusibles, calibración) para cotejar lo que
//! graba o lee este programa con lo de otro programador (PICkit 3 con MPLAB IPE, por ejemplo).
//! Los dos HEX se pasan por el mismo `image_from_map` del chip, así que un formato distinto de
//! volcado (zonas en blanco incluidas o no, direcciones de EEPROM y fusibles) no cuenta como diferencia.

use crate::chipdb::{self, Chip};
use crate::hexfile::Image;

/// Una zona comparada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub name: &'static str,
    /// Cuántos elementos (palabras, bytes…) difieren.
    pub differing: usize,
    /// Elementos revisados.
    pub checked: usize,
    /// Descripción de las diferencias (rangos o detalle), la primera es la más importante.
    pub lines: Vec<String>,
    /// Zonas que no cuentan como diferencia (solo informativas).
    pub informative: bool,
}

#[derive(Debug, Default)]
pub struct Report {
    pub zones: Vec<Zone>,
}

impl Report {
    /// Hay diferencias en alguna zona que cuenta.
    pub fn differs(&self) -> bool {
        self.zones.iter().any(|z| !z.informative && z.differing > 0)
    }
}

/// Rangos contiguos de índices: [3,4,5,9] › [(3,5),(9,9)].
fn ranges(idx: &[usize]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &i in idx {
        match out.last_mut() {
            Some(r) if r.1 + 1 == i => r.1 = i,
            _ => out.push((i, i)),
        }
    }
    out
}

fn range_lines(
    name: &str,
    idx: &[usize],
    width: usize,
    what: &str,
    a: &dyn Fn(usize) -> u32,
    b: &dyn Fn(usize) -> u32,
    detail: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    let all = ranges(idx);
    // Pocas líneas por zona: los rangos más cortos primero se llevan la atención, el resto se resume.
    let shown = detail.max(6);
    for &(lo, hi) in all.iter().take(shown) {
        let n = hi - lo + 1;
        if lo == hi {
            lines.push(format!("{name} {lo:0width$X}: A={:0width$X} B={:0width$X}", a(lo), b(lo), width = width));
        } else {
            lines.push(format!("{name} {lo:0width$X}–{hi:0width$X}: {n} {what}", width = width));
        }
    }
    if all.len() > shown {
        lines.push(tf!("… y {n} rangos más", "… and {n} more ranges", n = all.len() - shown));
    }
    // El detalle de las primeras diferencias de los rangos largos (los sueltos ya muestran A y B).
    let in_long: Vec<usize> = all.iter().filter(|r| r.1 > r.0).flat_map(|r| r.0..=r.1).take(detail).collect();
    for i in in_long {
        lines.push(format!("  {i:0width$X}: A={:0width$X}  B={:0width$X}", a(i), b(i), width = width));
    }
    lines
}

/// Opciones de la comparación.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Líneas de detalle por zona (0 = solo los rangos).
    pub detail: usize,
    /// No contar la palabra de calibración (la última de la ROM en los 12F629/675) ni OSCCAL.
    pub ignore_cal: bool,
}

pub fn compare(chip: &Chip, a: &Image, b: &Image, o: Options) -> Report {
    let mut rep = Report::default();
    let hex_w = |n: usize| if n > 0xFFFF { 6 } else { 4 };
    // ROM: hasta la última palabra con datos de cualquiera de los dos.
    let used = a.used_rom_words(chip).max(b.used_rom_words(chip)).min(a.rom.len()).min(b.rom.len());
    let last_cal = if chip.cal_word { (chip.rom_size as usize).checked_sub(1) } else { None };
    let mut rom = Vec::new();
    let mut cal = Vec::new();
    for i in 0..used {
        if a.rom[i] != b.rom[i] {
            if Some(i) == last_cal {
                cal.push(i);
            } else {
                rom.push(i);
            }
        }
    }
    rep.zones.push(Zone {
        name: "ROM",
        differing: rom.len(),
        checked: used,
        lines: range_lines(
            "ROM",
            &rom,
            hex_w(used),
            t!("palabras distintas", "words differ"),
            &|i| a.rom[i] as u32,
            &|i| b.rom[i] as u32,
            o.detail,
        ),
        informative: false,
    });
    if chip.cal_word {
        let n = cal.len();
        rep.zones.push(Zone {
            name: t!("Calibración (última palabra de ROM)", "Calibration (last ROM word)"),
            differing: n,
            checked: 1,
            lines: if n > 0 {
                let i = last_cal.unwrap_or(0);
                vec![format!("ROM {i:04X}: A={:04X} B={:04X}", a.rom[i], b.rom[i])]
            } else {
                vec![]
            },
            informative: o.ignore_cal,
        });
    }
    // EEPROM.
    let ee = a.used_eeprom_bytes().max(b.used_eeprom_bytes()).min(a.eeprom.len()).min(b.eeprom.len());
    let ee_diff: Vec<usize> = (0..ee).filter(|&i| a.eeprom[i] != b.eeprom[i]).collect();
    rep.zones.push(Zone {
        name: "EEPROM",
        differing: ee_diff.len(),
        checked: ee,
        lines: range_lines(
            "EEPROM",
            &ee_diff,
            2.max(hex_w(ee) / 2),
            t!("bytes distintos", "bytes differ"),
            &|i| a.eeprom[i] as u32,
            &|i| b.eeprom[i] as u32,
            o.detail,
        ),
        informative: false,
    });
    // ID.
    let id_diff: Vec<usize> = (0..a.id.len().min(b.id.len())).filter(|&i| a.id[i] != b.id[i]).collect();
    rep.zones.push(Zone {
        name: "ID",
        differing: id_diff.len(),
        checked: a.id.len().min(b.id.len()),
        lines: range_lines("ID", &id_diff, 2, t!("bytes distintos", "bytes differ"), &|i| a.id[i] as u32, &|i| b.id[i] as u32, o.detail),
        informative: false,
    });
    // Fusibles: solo los bits que las listas del chip conocen; el resto se avisa aparte.
    let n = a.fuses.len().min(b.fuses.len());
    let mut fuse_lines = Vec::new();
    let mut fuse_diff = 0;
    let mut outside = Vec::new();
    for k in 0..n {
        let m = crate::ops::fuse_mask(chip, k);
        let (x, y) = (a.fuses[k], b.fuses[k]);
        if (x ^ y) & m != 0 {
            fuse_diff += 1;
            let names = chipdb::fuse_differences(chip, k, x, y);
            let detail = if names.is_empty() { String::new() } else { format!("  ({})", names.join("; ")) };
            fuse_lines.push(format!(
                "FUSE{}: A={x:04X} B={y:04X}  {}: {:04X}{detail}",
                k + 1,
                t!("bits distintos", "differing bits"),
                (x ^ y) & m
            ));
        } else if x != y {
            outside.push(format!("FUSE{}: A={x:04X} B={y:04X}", k + 1));
        }
    }
    rep.zones.push(Zone { name: t!("Fusibles", "Fuses"), differing: fuse_diff, checked: n, lines: fuse_lines, informative: false });
    if !outside.is_empty() {
        rep.zones.push(Zone {
            name: t!("Fusibles (bits que el chip no define)", "Fuses (bits the chip does not define)"),
            differing: outside.len(),
            checked: n,
            lines: outside,
            informative: true,
        });
    }
    // Calibración de OSCCAL y 16F88x: informativas, no son fusibles.
    let mut info = Vec::new();
    if a.cal != b.cal {
        info.push(format!("OSCCAL: A={} B={}", opt(a.cal), opt(b.cal)));
    }
    if a.config2 != b.config2 {
        info.push(format!("CONFIG2 (0x2008): A={} B={}", opt(a.config2), opt(b.config2)));
    }
    if a.cal2009 != b.cal2009 {
        info.push(format!("{} (0x2009): A={} B={}", t!("Calibración de fábrica", "Factory calibration"), opt(a.cal2009), opt(b.cal2009)));
    }
    if !info.is_empty() {
        rep.zones.push(Zone {
            name: t!("Calibración y CONFIG2 (informativo)", "Calibration and CONFIG2 (informative)"),
            differing: info.len(),
            checked: 3,
            lines: info,
            informative: true,
        });
    }
    rep
}

fn opt(v: Option<u16>) -> String {
    v.map(|v| format!("{v:04X}")).unwrap_or_else(|| "-".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip() -> Chip {
        chipdb::builtin().into_iter().find(|c| c.name == "16F887").unwrap()
    }

    #[test]
    fn groups_contiguous_words_and_reports_each_zone() {
        let c = chip();
        let mut a = Image::blank(&c);
        a.rom[0] = 0x2805;
        a.rom[1] = 0x0000;
        a.eeprom[3] = 0xAA;
        let mut b = a.clone();
        let same = compare(&c, &a, &b, Options::default());
        assert!(!same.differs());
        assert_eq!(same.zones[0].checked, 2);
        b.rom[0] = 0x2806;
        b.rom[1] = 0x1234;
        b.rom[10] = 0x0001;
        b.eeprom[3] = 0xAB;
        b.id[0] = 0x0F ^ 1;
        let r = compare(&c, &a, &b, Options { detail: 2, ..Default::default() });
        assert!(r.differs());
        let rom = &r.zones[0];
        assert_eq!(rom.differing, 3);
        assert!(rom.lines[0].starts_with("ROM 0000–0001"), "{:?}", rom.lines);
        assert!(rom.lines.iter().any(|l| l.contains("A=2805") && l.contains("B=2806")));
        assert_eq!(r.zones.iter().find(|z| z.name == "EEPROM").unwrap().differing, 1);
        assert_eq!(r.zones.iter().find(|z| z.name == "ID").unwrap().differing, 1);
    }

    #[test]
    fn fuses_count_only_the_bits_the_chip_defines() {
        let c = chip();
        let mut a = Image::blank(&c);
        let mut b = a.clone();
        a.fuses[0] = 0x3FFF;
        // Bit 15 y 14 no existen en 14 bits: no es una diferencia de fusibles.
        b.fuses[0] = 0xFFFF;
        let r = compare(&c, &a, &b, Options::default());
        assert!(!r.differs());
        assert!(r.zones.iter().any(|z| z.informative && z.differing == 1));
        // WDT (bit 3) sí.
        b.fuses[0] = 0x3FF7;
        let r = compare(&c, &a, &b, Options::default());
        assert!(r.differs());
        let f = r.zones.iter().find(|z| z.name == t!("Fusibles", "Fuses")).unwrap();
        assert!(f.lines[0].contains("WDT"), "{:?}", f.lines);
    }

    #[test]
    fn calibration_word_is_separate_and_can_be_ignored() {
        let mut c = chip();
        c.cal_word = true;
        let mut a = Image::blank(&c);
        a.rom[0] = 0x2805;
        let mut b = a.clone();
        let last = c.rom_size as usize - 1;
        a.rom[last] = 0x3475;
        b.rom[last] = 0x3480;
        let r = compare(&c, &a, &b, Options::default());
        assert!(r.differs());
        assert_eq!(r.zones[0].differing, 0, "la calibración no se cuenta como ROM");
        let r = compare(&c, &a, &b, Options { ignore_cal: true, ..Default::default() });
        assert!(!r.differs());
    }

    #[test]
    fn ranges_join_neighbours() {
        assert_eq!(ranges(&[3, 4, 5, 9, 11, 12]), vec![(3, 5), (9, 9), (11, 12)]);
    }
}

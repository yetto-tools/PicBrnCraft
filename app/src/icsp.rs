//! Conexión ICSP: orden del conector de la placa y pines de cada PIC.
//!
//! * El orden del conector se leyó de la serigrafía de la placa K150 de la persona usuaria
//!   (foto de la cara inferior): desde el pad cuadrado VPP, VDD, GND, PGD, PGC, -NC.
//! * Los pines de los PIC son los de sus hojas de datos, escritos a mano: no salen de
//!   `chipdata.cid` (que no los tiene) ni se probaron en la placa.
//! * Un chip que no está en la tabla no recibe pines inventados, salvo el caso marcado
//!   `known = false` (chips propios), deducido del encapsulado y anunciado como tal.

use crate::chipdb::Chip;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    Vpp,
    Vdd,
    Gnd,
    Pgd,
    Pgc,
    Nc,
}

/// Contactos del conector, del 1 (pad cuadrado) al 6.
pub const CONNECTOR: [Signal; 6] = [Signal::Vpp, Signal::Vdd, Signal::Gnd, Signal::Pgd, Signal::Pgc, Signal::Nc];

impl Signal {
    /// Como está escrito en la placa.
    pub fn name(self) -> &'static str {
        match self {
            Signal::Vpp => "VPP",
            Signal::Vdd => "VDD",
            Signal::Gnd => "GND",
            Signal::Pgd => "PGD",
            Signal::Pgc => "PGC",
            // Con guion, tal como está impreso en la placa.
            Signal::Nc => "-NC",
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            Signal::Vpp => t!("MCLR/VPP, unos 13 V", "MCLR/VPP, about 13 V"),
            Signal::Vdd => t!("alimentación +5 V", "+5 V supply"),
            Signal::Gnd => t!("tierra (VSS)", "ground (VSS)"),
            Signal::Pgd => t!("datos", "data"),
            Signal::Pgc => t!("reloj", "clock"),
            Signal::Nc => t!("no se conecta", "not connected"),
        }
    }
}

/// Pines del PIC (en su encapsulado) para cada señal.
#[derive(Clone, Debug)]
pub struct Pins {
    pub package: &'static str,
    pub count: u32,
    pub vpp: u32,
    pub vdd: &'static [u32],
    pub vss: &'static [u32],
    pub pgd: u32,
    pub pgc: u32,
    /// Pin PGM (programación a bajo voltaje). El conector no lo lleva.
    pub pgm: Option<u32>,
    /// Falso: deducido solo del encapsulado (chip que no está en la tabla).
    pub known: bool,
    pub note: Option<&'static str>,
}

impl Pins {
    pub fn of(&self, s: Signal) -> Vec<u32> {
        match s {
            Signal::Vpp => vec![self.vpp],
            Signal::Vdd => self.vdd.to_vec(),
            Signal::Gnd => self.vss.to_vec(),
            Signal::Pgd => vec![self.pgd],
            Signal::Pgc => vec![self.pgc],
            Signal::Nc => vec![],
        }
    }

    /// Solo los DIP se pueden dibujar como dos filas de patas.
    pub fn is_dip(&self) -> bool {
        self.package.starts_with("DIP")
    }
}

pub enum Support {
    Yes(Pins),
    /// Se programa por ICSP, pero la app no tiene sus pines.
    NoPins(&'static str),
    No(&'static str),
}

const fn pins(package: &'static str, count: u32, vpp: u32, vdd: &'static [u32], vss: &'static [u32], pgd: u32, pgc: u32) -> Pins {
    Pins { package, count, vpp, vdd, vss, pgd, pgc, pgm: None, known: true, note: None }
}

const DIP8: Pins = pins("DIP-8", 8, 4, &[1], &[8], 7, 6);
const DIP8_10F: Pins = pins("DIP-8", 8, 8, &[2], &[7], 5, 4);
const DIP14: Pins = pins("DIP-14", 14, 4, &[1], &[14], 13, 12);
const DIP18: Pins = pins("DIP-18", 18, 4, &[14], &[5], 13, 12);
const DIP20: Pins = pins("DIP-20", 20, 4, &[1], &[20], 19, 18);
const DIP28: Pins = pins("DIP-28", 28, 1, &[20], &[8, 19], 28, 27);
const DIP28_A: Pins = pins("DIP-28", 28, 1, &[7, 20], &[8, 19], 28, 27);
const DIP28_57: Pins = pins("DIP-28", 28, 28, &[2], &[4], 17, 16);
const DIP40: Pins = pins("DIP-40", 40, 1, &[11, 32], &[12, 31], 40, 39);
const TQFP64: Pins = pins("TQFP-64", 64, 7, &[10, 19, 26, 38, 57], &[9, 20, 25, 41, 56], 37, 42);
const TQFP80: Pins = pins("TQFP-80", 80, 9, &[12, 25, 32, 48, 71], &[11, 26, 31, 51, 70], 47, 52);

fn with(p: Pins, pgm: Option<u32>, note: Option<&'static str>) -> Pins {
    Pins { pgm, note, ..p }
}

/// Pines de un PIC por su nombre.
fn by_name(name: &str) -> Option<Pins> {
    Some(match name {
        "10F200" | "10F202" | "10F204" | "10F206" | "10F220" | "10F222" => with(
            DIP8_10F,
            None,
            Some(t!(
                "En SOT-23 de 6 patas los pines cambian: VPP 6, VDD 5, GND 2, PGD 1, PGC 3.",
                "In the 6-pin SOT-23 package the pins differ: VPP 6, VDD 5, GND 2, PGD 1, PGC 3."
            )),
        ),
        "12C508" | "12C508A" | "12C509" | "12C509A" | "12CE518" | "12CE519" | "12C671" | "12C672" | "12CE673" | "12CE674" | "12F508"
        | "12F509" | "12F629" | "12F635" | "12F675" | "12F683" => DIP8,
        "16C505" | "16F505" | "16F506" | "16F610" | "16F616" | "16F630" | "16F676" | "16F684" | "16F688" => DIP14,
        "16F1829" => DIP20,
        "16F631" | "16F677" | "16F685" | "16F687" | "16F689" | "16F690" => with(
            DIP20,
            None,
            Some(t!(
                "Este chip tiene 20 patas: la lista de chips lo marca como de 14. Úselo por ICSP, no en la posición de 14 del zócalo.",
                "This chip has 20 pins: the chip list marks it as 14-pin. Use it over ICSP, not in the 14-pin socket position."
            )),
        ),
        "16F54" | "16C554" | "16C558" | "16C61" | "16C620" | "16C620A" | "16C621" | "16C621A" | "16C622" | "16C622A" | "16C71"
        | "16C71A" | "16C710" | "16C711" | "16C712" | "16C716" | "16F716" | "16C84" | "16F83" | "16F84" | "16F84A" => DIP18,
        "16F627" | "16F627A" | "16F628" | "16F628A" | "16F648A" => with(DIP18, Some(10), None),
        "16F87" | "16F88" | "16F818" | "16F819" => with(DIP18, Some(9), None),
        "18F1220" | "18F1320" => with(DIP18, Some(11), None),
        "16F57" => with(
            DIP28_57,
            None,
            Some(t!(
                "El 16F57 no usa los pines habituales de 28 patas: VPP está en la pata 28.",
                "The 16F57 does not use the usual 28-pin layout: VPP is on pin 28."
            )),
        ),
        "16C773" => DIP28_A,
        "16C62" | "16C62A" | "16C62B" | "16C63" | "16C63A" | "16C66" | "16C72" | "16C72A" | "16C73" | "16C73A" | "16C73B" | "16C76"
        | "16C745" | "16F72" | "16F73" | "16F76" | "16F737" | "16F767" | "16F913" | "16F916" => DIP28,
        "16F870" | "16F872" | "16F873" | "16F873A" | "16F876" | "16F876A" | "16F882" | "16F883" | "16F886" => with(DIP28, Some(24), None),
        "18F2331" | "18F2431" => with(DIP28_A, Some(26), None),
        "18F242" | "18F248" | "18F252" | "18F258" | "18F2220" | "18F2221" | "18F2320" | "18F2321" | "18F2410" | "18F2420" | "18F2450"
        | "18F2455" | "18F2480" | "18F2510" | "18F2520" | "18F2550" | "18F2580" => with(DIP28, Some(26), None),
        "16C64" | "16C64A" | "16C65" | "16C65A" | "16C65B" | "16C67" | "16C74" | "16C74A" | "16C74B" | "16C77" | "16C765" | "16C774"
        | "16F74" | "16F77" | "16F747" | "16F777" | "16F914" | "16F917" => DIP40,
        "16F871" | "16F874" | "16F874A" | "16F877" | "16F877A" | "16F884" | "16F887" => with(DIP40, Some(36), None),
        "18F442" | "18F448" | "18F452" | "18F458" | "18F4220" | "18F4320" | "18F4331" | "18F4410" | "18F4420" | "18F4431" | "18F4450"
        | "18F4455" | "18F4480" | "18F4510" | "18F4520" | "18F4550" | "18F4580" => with(DIP40, Some(38), None),
        "18F4221" | "18F4321" => with(
            DIP40,
            Some(38),
            Some(t!(
                "Este chip tiene 40 patas: la lista de chips lo marca como de 28.",
                "This chip has 40 pins: the chip list marks it as 28-pin."
            )),
        ),
        "18F6520" | "18F6525" | "18F6621" => with(TQFP64, Some(43), None),
        "18F8520" | "18F8525" | "18F8621" => with(TQFP80, Some(53), None),
        _ => return None,
    })
}

/// Si el chip se puede programar por ICSP y en qué patas se conecta.
pub fn support(chip: &Chip) -> Support {
    let name = chip.name.trim().to_ascii_uppercase();
    let name = name.strip_prefix("PIC").unwrap_or(&name);
    if let Some(p) = by_name(name) {
        return Support::Yes(p);
    }
    if matches!(name, "16C52" | "16C54" | "16C55" | "16C56" | "16C57" | "16C58")
        || (name.starts_with("16C5") && name.len() == 6 && name.ends_with(['A', 'B', 'C']))
    {
        return Support::No(t!(
            "Los 16C5x se programan en paralelo: no tienen ICSP.",
            "16C5x chips are programmed in parallel: they have no ICSP."
        ));
    }
    if name == "16F59" {
        return Support::NoPins(t!(
            "Se programa por ICSP, pero la app no tiene confirmados sus pines: búsquelos en su hoja de datos.",
            "It is programmed over ICSP, but the app has not confirmed its pins: look them up in the datasheet."
        ));
    }
    // Chip propio: lo único que se sabe es el encapsulado.
    let guess = match chip.pins() {
        8 => DIP8,
        14 => DIP14,
        18 => DIP18,
        28 => DIP28,
        40 => DIP40,
        _ => {
            return Support::NoPins(t!(
                "La app no tiene los pines de este chip: búsquelos en su hoja de datos (MCLR/VPP, VDD, VSS, PGD y PGC).",
                "The app does not have the pins of this chip: look them up in the datasheet (MCLR/VPP, VDD, VSS, PGD and PGC)."
            ))
        }
    };
    Support::Yes(Pins { known: false, ..guess })
}

/// Línea de alto voltaje que enciende una secuencia de encendido ("VPP1", "VPP2" o ninguna).
pub fn vpp_line(power_sequence: &str) -> Option<&'static str> {
    let s = power_sequence.to_ascii_lowercase();
    if s.contains("vpp1") {
        Some("VPP1")
    } else if s.contains("vpp2") {
        Some("VPP2")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &[&str] = &[
        "10F200", "12C508", "12F675", "16C505", "16F676", "16F690", "16F84A", "16F628A", "16F88", "18F1320", "16F57", "16C773", "16F876A",
        "16F886", "18F2331", "18F2550", "16C74", "16F877A", "16F887", "18F4550", "18F4321", "18F6520", "18F8621",
    ];

    /// Ningún pin repetido ni fuera del encapsulado: un error aquí pondría 13 V en otra pata.
    #[test]
    fn pins_are_distinct_and_inside_the_package() {
        for n in NAMES {
            let p = by_name(n).unwrap_or_else(|| panic!("{n}"));
            let mut all = vec![p.vpp, p.pgd, p.pgc];
            all.extend(p.vdd);
            all.extend(p.vss);
            all.extend(p.pgm);
            let total = all.len();
            all.sort();
            all.dedup();
            assert_eq!(all.len(), total, "{n}: pin repetido");
            assert!(all.iter().all(|&x| x >= 1 && x <= p.count), "{n}: pin fuera del encapsulado");
        }
    }

    #[test]
    fn connector_and_known_layouts() {
        let names: Vec<_> = CONNECTOR.iter().map(|s| s.name()).collect();
        assert_eq!(names, ["VPP", "VDD", "GND", "PGD", "PGC", "-NC"]);
        let p = by_name("16F887").unwrap();
        assert_eq!((p.vpp, p.pgd, p.pgc, p.pgm), (1, 40, 39, Some(36)));
        let p = by_name("16F628A").unwrap();
        assert_eq!((p.vpp, p.vdd, p.vss, p.pgd, p.pgc), (4, &[14][..], &[5][..], 13, 12));
    }

    #[test]
    fn unknown_chips_are_not_presented_as_known() {
        let mut c = crate::chipdb::builtin()[0].clone();
        c.name = "16F9999".into();
        c.socket = "18pin".into();
        assert!(matches!(support(&c), Support::Yes(p) if !p.known));
        c.socket = "0pin".into();
        assert!(matches!(support(&c), Support::NoPins(_)));
        c.name = "16C54A".into();
        assert!(matches!(support(&c), Support::No(_)));
        c.name = "16F59".into();
        assert!(matches!(support(&c), Support::NoPins(_)));
    }

    #[test]
    fn vpp_line_from_sequence() {
        assert_eq!(vpp_line("VccFastVpp1"), Some("VPP1"));
        assert_eq!(vpp_line("VccVPP2"), Some("VPP2"));
        assert_eq!(vpp_line("Vcc"), None);
    }
}

//! Datos de cada PIC para el PICkit 3: salen del paquete de dispositivos (DFP) de Microchip, que se busca en el
//! equipo y, si falta, se descarga cuando la persona lo pide. Con ellos se arma el bloque que anuncia `40 00 4E 01`.

use roxmltree::{Document, Node};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Paquete de Microchip que describe el chip.
pub fn pack(chip: &str) -> &'static str {
    if chip.starts_with("18F") {
        "PIC18Fxxxx_DFP"
    } else if chip.starts_with("16F1") || chip.starts_with("12F1") {
        "PIC12-16F1xxx_DFP"
    } else if chip.starts_with("10F") || chip.starts_with("12F") {
        "PIC10-12Fxxx_DFP"
    } else {
        "PIC16Fxxx_DFP"
    }
}
const SERVER: &str = "https://packs.download.microchip.com";

/// Chips admitidos (los PIC16F de `algorithmtype` 7, como el 16F887, el 12F675, que MPLAB trata igual, el 16F1829 y los 18F2455/2550/4455/4550, de las capturas) y sus tres
/// números propios del PICkit 3, que el DFP no trae: borrado, depuración y menor.
const ALGORITHMS: &str = "
16F627A 4 18 5; 16F628A 4 18 5; 16F630 5 12 6; 16F636 4 1 1; 16F639 4 1 1; 16F648A 4 18 5; 16F676 5
12 6; 16F631 4 2 1; 16F677 4 3 1; 16F684 4 3 1; 16F685 4 4 1; 16F687 4 3 1; 16F688 4 4 1; 16F689 4 4
1; 16F690 4 4 1; 16F716 4 14 8; 16F818 3 21 7; 16F819 3 21 7; 16F720 0 23 1; 16F721 0 23 1; 16F722 5
19 1; 16F722A 0 19 1; 16F723 5 19 1; 16F723A 0 19 1; 16F724 5 19 1; 16F726 5 19 1; 16F727 5 19 1;
16F707 5 19 1; 16F737 4 13 3; 16F747 4 13 3; 16F767 4 13 3; 16F777 4 13 3; 16F785 4 3 1; 16F87 3 20
7; 16F870 2 10 4; 16F871 2 10 4; 16F872 2 10 4; 16F873 2 8 4; 16F873A 3 8 2; 16F874 2 8 4; 16F874A 3
8 2; 16F876 2 9 4; 16F876A 3 9 2; 16F877 2 9 4; 16F877A 3 9 2; 16F88 3 20 7; 16F882 5 17 1; 16F883 5
5 1; 16F884 5 5 1; 16F886 5 6 1; 16F887 5 6 1; 16F913 5 7 1; 16F914 5 7 1; 16F916 5 7 1; 16F917 5 7
1; 16F946 5 7 1; 16F610 4 15 6; 16F616 4 16 6; 16F627 9 0 5; 16F628 9 0 5; 16F72 10 0 3; 16F73 1 0
3; 16F74 1 0 3; 16F76 1 0 3; 16F77 1 0 3; 16F83 8 0 4; 16F84 8 0 4; 16F84A 8 0 4; 16F753 1 31 6; 16F1829 0 34 1; 12F675 5 12 6; 18F2455 7 5 2; 18F2550 7 5 2; 18F4455 7 5 2; 18F4550 7 5 2;
";

/// (borrado, depuración, menor) de un chip admitido.
pub fn algorithm(chip: &str) -> Option<[u16; 3]> {
    ALGORITHMS.split(';').find_map(|entry| {
        let mut fields = entry.split_whitespace();
        (fields.next() == Some(chip)).then(|| {
            let mut number = || fields.next().and_then(|f| f.parse().ok()).unwrap_or(0);
            [number(), number(), number()]
        })
    })
}

/// Lo que se necesita de un PIC para hablar con él.
#[derive(Debug, Clone, Default)]
pub struct Device {
    pub proc_id: u16,
    id_address: u32,
    id_mask: u32,
    id_value: u32,
    /// Tiempos en µs: programa, LVP, EEPROM, configuración, ID, borrado y borrado en LVP.
    waits: [u16; 7],
    /// Palabras por fila: programa, EEPROM, configuración, ID y borrado de fila.
    pub rows: [u8; 5],
    pub vdd_min: f32,
    pub vdd_max: f32,
    pub vdd_nominal: f32,
    pub vdd_min_default: f32,
    vdd_max_default: f32,
    lvp_threshold: f32,
    /// VPP mínimo, máximo y por defecto.
    pub vpp: [f32; 3],
    pub rom_words: u32,
    pub eeprom_bytes: u32,
    test_words: u32,
    /// (implementados, valor borrado) de cada palabra de configuración.
    config: Vec<(u16, u16)>,
    debug_mask: u32,
    calibration: (u32, u32),
    erase_algorithm: u16,
    row_erase: bool,
    pub vpp_first: bool,
    revisions: Vec<u32>,
    /// Inicio de la zona de prueba (0x2000, o 0x8000 en los 16F1xxx) y de la configuración.
    test_address: u32,
    config_address: u32,
    /// Palabra de configuración que tiene el bit DEBUG.
    debug_word: u32,
}

fn attr<'a>(n: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

fn number(n: Node, name: &str) -> u32 {
    let text = attr(n, name).unwrap_or("0");
    match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).unwrap_or(0),
        None => text.parse().unwrap_or(0),
    }
}

fn volts(n: Node, name: &str) -> f32 {
    attr(n, name).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

impl Device {
    /// PIC18F: configuración en 0x300000.
    pub fn is_pic18(&self) -> bool {
        self.config_address >= 0x30_0000
    }

    pub fn test_words(&self) -> u32 {
        self.test_words
    }

    pub fn config_words(&self) -> usize {
        self.config.len()
    }

    /// Valor de una palabra de configuración recién borrada (solo los bits implementados).
    pub fn config_default(&self, word: usize) -> u16 {
        self.config.get(word).map_or(0, |c| c.1 & c.0)
    }

    /// Bits implementados de una palabra de configuración.
    pub fn config_mask(&self, word: usize) -> u16 {
        self.config.get(word).map_or(0, |c| c.0)
    }

    /// Lee el XML `edc` de un chip.
    pub fn parse(xml: &str) -> Result<Device, String> {
        let doc = Document::parse(xml).map_err(|e| e.to_string())?;
        let root = doc.root_element();
        let mut d = Device { proc_id: number(root, "procid") as u16, ..Device::default() };
        let span = |n| number(n, "endaddr").saturating_sub(number(n, "beginaddr"));
        for n in root.descendants().filter(Node::is_element) {
            match n.tag_name().name() {
                "VDD" => {
                    d.vdd_min = volts(n, "minvoltage");
                    d.vdd_max = volts(n, "maxvoltage");
                    d.vdd_nominal = volts(n, "nominalvoltage");
                    d.vdd_min_default = volts(n, "mindefaultvoltage");
                    d.vdd_max_default = volts(n, "maxdefaultvoltage");
                }
                "VPP" => d.vpp = [volts(n, "minvoltage"), volts(n, "maxvoltage"), volts(n, "defaultvoltage")],
                "Programming" => {
                    d.erase_algorithm = number(n, "erasealgo") as u16;
                    d.row_erase = attr(n, "hasrowerasecmd") == Some("true");
                    d.vpp_first = attr(n, "hasvppfirst") == Some("true");
                    d.lvp_threshold = volts(n, "lvpthresh");
                }
                "ProgrammingWaitTime" => {
                    let ops = ["pgm", "lvpgm", "eedata", "cfg", "userid", "erase", "lverase"];
                    if let Some(i) = ops.iter().position(|op| attr(n, "progop") == Some(op)) {
                        d.waits[i] = number(n, "time") as u16;
                    }
                }
                "ProgrammingRowSize" => {
                    let ops = ["pgm", "eedata", "cfg", "userid", "rowerase"];
                    if let Some(i) = ops.iter().position(|op| attr(n, "progop") == Some(op)) {
                        d.rows[i] = number(n, "nzsize") as u8;
                    }
                }
                "CodeSector" => d.rom_words = d.rom_words.max(number(n, "endaddr")),
                "EEDataSector" => d.eeprom_bytes = span(n),
                "TestZone" => (d.test_words, d.test_address) = (span(n), number(n, "beginaddr")),
                "ConfigFuseSector" => d.config_address = number(n, "beginaddr"),
                "DEVIDToRev" => d.revisions.push(number(n, "value")),
                "DeviceIDSector" => {
                    d.id_address = number(n, "beginaddr");
                    d.id_mask = number(n, "mask");
                    d.id_value = number(n, "value");
                }
                "CalDataZone" => d.calibration = (number(n, "beginaddr"), span(n)),
                "DCRDef" => {
                    let (implemented, default) = (number(n, "impl") as u16, number(n, "default") as u16);
                    // Los 18F describen la configuración byte a byte: se juntan de dos en dos; los huecos quedan en 0.
                    if d.is_pic18() {
                        let at = number(n, "_addr").saturating_sub(d.config_address);
                        let (word, shift) = ((at / 2) as usize, 8 * (at % 2));
                        if word >= d.config.len() {
                            d.config.resize(word + 1, (0, 0));
                        }
                        d.config[word].0 |= implemented << shift;
                        d.config[word].1 |= default << shift;
                        let mask = field_mask(n, "DEBUG");
                        if mask != 0 {
                            (d.debug_mask, d.debug_word) = (mask, at); // por byte, como MPLAB
                        }
                        continue;
                    }
                    d.config.push((implemented, default));
                    let mask = field_mask(n, "DEBUG");
                    if d.debug_mask == 0 && mask != 0 {
                        (d.debug_mask, d.debug_word) = (mask, d.config.len() as u32 - 1);
                    }
                }
                _ => {}
            }
        }
        // Los 18F dan las direcciones de programa y prueba en bytes; aquí se cuentan palabras.
        if d.is_pic18() {
            d.rom_words /= 2;
            d.test_words /= 2;
        }
        if d.proc_id == 0
            || d.rom_words == 0
            || d.vdd_max <= 0.0
            || d.vpp[2] <= 0.0
            || d.config.is_empty()
            || d.config.len() > if d.is_pic18() { 7 } else { 2 }
        {
            return Err(t!("El paquete no trae los datos completos de este chip", "The pack lacks complete data for this chip").into());
        }
        Ok(d)
    }

    /// El bloque de 336 bytes, tal como lo arma MPLAB. Los voltajes van en octavos de voltio.
    pub fn block(&self, [erase, debug, minor]: [u16; 3], vpp_first: bool) -> Vec<u8> {
        let mut b = Vec::with_capacity(336);
        let u16s = |b: &mut Vec<u8>, values: &[u16]| values.iter().for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
        let u32s = |b: &mut Vec<u8>, values: &[u32]| values.iter().for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
        let eighths = |v: f32| (v * 8.0).round() as u8;
        u16s(&mut b, &[self.proc_id, 2]); // 2 = modo programación
        u32s(&mut b, &[self.id_address, self.id_mask, self.id_value]);
        for i in 0..8 {
            u32s(&mut b, &[self.revisions.get(i).copied().unwrap_or(0)]);
        }
        u16s(&mut b, &self.waits);
        u16s(&mut b, &[erase]);
        b.extend_from_slice(&self.rows);
        for v in [self.vdd_min, self.vdd_max, self.vdd_nominal, self.vpp[0], self.vpp[1], self.vpp[2]] {
            b.push(eighths(v));
        }
        for v in [self.vdd_min_default, self.vdd_max_default] {
            b.push(eighths(v));
        }
        // Este MPLAB lo trunca: 2,7 V sale como 21 octavos.
        b.push((self.lvp_threshold * 8.0) as u8);
        // Memorias: programa, EEPROM, ID, configuración, prueba y «prueba de aplicación».
        u32s(&mut b, &[0, self.rom_words * 2, 0, self.eeprom_bytes, self.test_address, 8]);
        u32s(&mut b, &[self.config_address, self.config.len() as u32 * 2, self.test_address, self.test_words * 2, 0, 0]);
        u16s(&mut b, &[1, 0]); // paneles
        for i in 0..10 {
            u16s(&mut b, &[self.config.get(i).map_or(0, |c| c.0)]);
        }
        for i in 0..10 {
            u16s(&mut b, &[self.config.get(i).map_or(0, |c| c.1)]);
        }
        let (cal_address, cal_words) = self.calibration;
        u32s(&mut b, &[cal_address, self.debug_word, self.debug_mask, 0]);
        u16s(&mut b, &[minor]);
        u32s(&mut b, &[0, 0]); // configuración de arranque
        u16s(&mut b, &[debug]);
        b.extend_from_slice(&[0; 26]); // cabecera de depuración
        u16s(&mut b, &[self.erase_algorithm]);
        u32s(&mut b, &[u32::from(vpp_first) * 2 | u32::from(self.row_erase) * 4, 0, 0, cal_address, cal_words * 2]);
        b.resize(334, 0);
        // Control: complemento a dos de la suma de palabras big-endian.
        let sum = b.chunks(2).fold(0u16, |a, w| a.wrapping_add(u16::from_be_bytes([w[0], w[1]])));
        u16s(&mut b, &[0u16.wrapping_sub(sum)]);
        b
    }
}

/// Bits que ocupa el campo `name` de una palabra de configuración (0 si no lo tiene).
fn field_mask(word: Node, name: &str) -> u32 {
    for mode in word.descendants().filter(|n| n.tag_name().name() == "DCRMode") {
        let mut shift = 0;
        for n in mode.children().filter(Node::is_element) {
            // Hueco sin campo: desplaza los siguientes.
            if n.tag_name().name() == "AdjustPoint" {
                shift += number(n, "offset");
                continue;
            }
            let width = number(n, "nzwidth");
            if n.tag_name().name() == "DCRFieldDef" && attr(n, "cname") == Some(name) {
                return ((1 << width) - 1) << shift;
            }
            shift += width;
        }
    }
    0
}

fn version(folder: &str) -> Option<[u32; 3]> {
    let mut parts = folder.split('.').map(|p| p.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// Paquetes `PACK` presentes en el equipo, con su versión: los descargados, los de MPLAB X y los de `~/.mchp_packs`.
fn installed(pack: &str) -> Vec<([u32; 3], PathBuf)> {
    let mut found = vec![];
    let list = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    for file in list(&downloads()) {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let v = name.strip_prefix(&format!("Microchip.{pack}.")).and_then(|n| n.strip_suffix(".atpack")).and_then(version);
        if let Some(v) = v {
            found.push((v, file));
        }
    }
    let mut roots = vec![];
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        roots.push(PathBuf::from(home).join(".mchp_packs"));
    }
    let installs: Vec<PathBuf> = if cfg!(windows) {
        ('C'..='Z')
            .flat_map(|d| ["Program Files", "Program Files (x86)"].map(|p| PathBuf::from(format!("{d}:\\{p}\\Microchip\\MPLABX"))))
            .collect()
    } else {
        vec!["/opt/microchip/mplabx".into()]
    };
    roots.extend(installs.iter().flat_map(|r| list(r)).map(|v| v.join("packs")));
    for root in roots {
        for dir in list(&root.join("Microchip").join(pack)) {
            if let Some(v) = dir.file_name().and_then(|n| version(&n.to_string_lossy())) {
                found.push((v, dir));
            }
        }
    }
    found
}

fn downloads() -> PathBuf {
    crate::settings::data_dir().join("packs")
}

/// El paquete más nuevo del equipo (o el de `PICBRNCRAFT_DFP`); None si no hay ninguno.
pub fn find_pack(chip: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PICBRNCRAFT_DFP") {
        return Some(path.into()).filter(|p: &PathBuf| p.exists());
    }
    installed(pack(chip)).into_iter().max().map(|(_, path)| path)
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("curl");
    command.args(["-fsSL", "--max-time", "300"]).args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    let out = command.output().map_err(|e| tf!("No se pudo ejecutar curl: {e}", "Could not run curl: {e}", e = e))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(tf!("La descarga falló: {why}", "The download failed: {why}", why = why));
    }
    Ok(out.stdout)
}

/// Versión publicada del paquete según el índice de Microchip.
fn latest(index: &str, pack: &str) -> Option<String> {
    let rest = &index[index.find(&format!("name=\"Microchip.{pack}.pdsc\""))?..];
    let rest = &rest[rest.find("version=\"")? + 9..];
    let v = &rest[..rest.find('"')?];
    version(v).map(|_| v.to_string())
}

/// Descarga el paquete más reciente. Solo se llama cuando la persona lo pide.
pub fn download(chip: &str) -> Result<PathBuf, String> {
    let pack = pack(chip);
    let index = String::from_utf8_lossy(&curl(&[&format!("{SERVER}/index.idx")])?).into_owned();
    let v = latest(&index, pack).ok_or_else(|| {
        t!("El índice de Microchip no trae la versión del paquete", "Microchip's index lacks the pack version").to_string()
    })?;
    let name = format!("Microchip.{pack}.{v}.atpack");
    let dir = downloads();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (part, done) = (dir.join(format!("{name}.part")), dir.join(&name));
    curl(&["-o", &part.to_string_lossy(), &format!("{SERVER}/{name}")])?;
    std::fs::rename(&part, &done).map_err(|e| e.to_string())?;
    Ok(done)
}

/// Datos del chip desde el paquete del equipo.
pub fn load(chip: &str) -> Result<Device, String> {
    let path = find_pack(chip).ok_or_else(|| {
        tf!(
            "Falta el paquete de dispositivos {} de Microchip (unos 6 MB, licencia Apache 2.0). Para descargarlo, repita con --download-pack",
            "Microchip's {} device pack is missing (about 6 MB, Apache 2.0 license). To download it, repeat with --download-pack",
            pack(chip)
        )
    })?;
    let xml = crate::dfp::Source::open(&path)?.xml(chip)?;
    Device::parse(&xml)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que del DFP del 16F887 usa el bloque.
    const PIC16F887: &str = r#"<PIC procid="0x887f"><VDD minvoltage="2.000" maxvoltage="5.500" nominalvoltage="5.000" mindefaultvoltage="4.500" maxdefaultvoltage="5.500"/>
<VPP minvoltage="10.000" maxvoltage="12.000" defaultvoltage="11.000"/><Programming erasealgo="1" hasrowerasecmd="true" hasvppfirst="true" lvpthresh="4.500">
<ProgrammingWaitTime progop="pgm" time="2500"/><ProgrammingWaitTime progop="lvpgm" time="2500"/><ProgrammingWaitTime progop="eedata" time="8000"/>
<ProgrammingWaitTime progop="cfg" time="2500"/><ProgrammingWaitTime progop="userid" time="2500"/><ProgrammingWaitTime progop="erase" time="6000"/>
<ProgrammingRowSize progop="pgm" nzsize="8"/><ProgrammingRowSize progop="eedata" nzsize="1"/><ProgrammingRowSize progop="cfg" nzsize="1"/>
<ProgrammingRowSize progop="userid" nzsize="1"/><ProgrammingRowSize progop="rowerase" nzsize="16"/></Programming>
<ConfigFuseSector beginaddr="0x2007" endaddr="0x2009"/><CodeSector beginaddr="0x0" endaddr="0x2000"/><EEDataSector beginaddr="0x2100" endaddr="0x2200"/><TestZone beginaddr="0x2000" endaddr="0x2100"/>
<DeviceIDSector beginaddr="0x2006" endaddr="0x2007" mask="0x3fe0" value="0x2080"/><CalDataZone beginaddr="0x2009" endaddr="0x200A"/>
<DCRDef impl="0x3fff" default="0x3FFF"><DCRModeList><DCRMode><DCRFieldDef cname="FOSC" nzwidth="0xD"/><DCRFieldDef cname="DEBUG" nzwidth="0x1"/></DCRMode></DCRModeList></DCRDef>
<DCRDef impl="0x700" default="0x3FFF"/></PIC>"#;

    /// El bloque que MPLAB envió por USB al leer un 16F887 con VDD primero.
    const CAPTURED: &str = "7f88020006200000e03f0000802000000000000000000000000000000000000000000000000000000000000000000000c409c409401fc409c4097017000005000801010110102c28506058242c2400000000004000000000000000010000002000000800000007200000040000000020000000020000000000000000000001000000ff3f000700000000000000000000000000000000ff3fff3f000000000000000000000000000000000920000000000000002000000000000001000000000000000000060000000000000000000000000000000000000000000000000000000100040000000000000000000000092000000200000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f605";

    #[test]
    fn the_block_built_from_the_pack_is_the_one_mplab_sent() {
        let d = Device::parse(PIC16F887).unwrap();
        assert_eq!((d.rom_words, d.eeprom_bytes, d.config_words()), (0x2000, 256, 2));
        let built: String = d.block(algorithm("16F887").unwrap(), false).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(built, CAPTURED);
    }

    /// Lo que del DFP del 16F1829 usa el bloque.
    const PIC16F1829: &str = r#"<PIC procid="0x1829">
<VDD minvoltage="1.800" maxvoltage="5.500" nominalvoltage="5.000" mindefaultvoltage="1.800" maxdefaultvoltage="5.500"/>
<VPP minvoltage="8.000" maxvoltage="9.000" defaultvoltage="9.000"/>
<Programming erasealgo="1" hasvppfirst="true" lvpthresh="2.700">
<ProgrammingWaitTime progop="lvpgm" time="2500" timeunits="us"/>
<ProgrammingWaitTime progop="erase" time="6000" timeunits="us"/>
<ProgrammingWaitTime progop="pgm" time="2500" timeunits="us"/>
<ProgrammingWaitTime progop="cfg" time="5000" timeunits="us"/>
<ProgrammingWaitTime progop="eedata" time="8000" timeunits="us"/>
<ProgrammingWaitTime progop="userid" time="2500" timeunits="us"/>
<ProgrammingRowSize nzsize="32" progop="rowerase"/>
<ProgrammingRowSize nzsize="32" progop="pgm"/>
<ProgrammingRowSize nzsize="1" progop="cfg"/>
<ProgrammingRowSize nzsize="1" progop="eedata"/>
<ProgrammingRowSize nzsize="1" progop="userid"/>
</Programming>
<CodeSector beginaddr="0x0" endaddr="0x2000"/>
<EEDataSector beginaddr="0xF000" endaddr="0xF100"/>
<TestZone beginaddr="0x8000" endaddr="0x8200"/>
<DeviceIDSector beginaddr="0x8006" endaddr="0x8007" mask="0x3fe0" value="0x27E0"/>
<ConfigFuseSector beginaddr="0x8007" endaddr="0x8009"/>
<DEVIDToRev revlist="a0" value="0x27E0"/>
<DCRDef impl="0x3fff" default="0x3FFF"/>
<DCRDef impl="0x3713" default="0x3FFF">
<DCRModeList>
<DCRMode>
<DCRFieldDef cname="WRT" nzwidth="0xC"/>
<DCRFieldDef cname="DEBUG" nzwidth="0x1"/>
</DCRMode>
</DCRModeList>
</DCRDef>
</PIC>"#;

    /// El bloque que MPLAB envió por USB al leer un 16F1829.
    const CAPTURED_1829: &str = "2918020006800000e03f0000e0270000e027000000000000000000000000000000000000000000000000000000000000c409c409401f8813c40970170000000020010101200e2c284048480e2c1500000000004000000000000000010000008000000800000007800000040000000080000000040000000000000000000001000000ff3f133700000000000000000000000000000000ff3fff3f0000000000000000000000000000000000000000010000000010000000000000010000000000000000002200000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b3c";

    #[test]
    fn the_enhanced_block_is_the_one_mplab_sent() {
        let d = Device::parse(PIC16F1829).unwrap();
        assert_eq!((d.rom_words, d.eeprom_bytes, d.config_words()), (0x2000, 256, 2));
        let built: String = d.block(algorithm("16F1829").unwrap(), false).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(built, CAPTURED_1829);
    }

    #[test]
    fn the_index_and_the_chip_table_are_read() {
        let index = r#"<pdsc name="Microchip.PIC16Fxxx_DFP.pdsc" version="1.9.176"/>"#;
        assert_eq!(latest(index, pack("16F887")).as_deref(), Some("1.9.176"));
        assert_eq!(algorithm("16F887"), Some([5, 6, 1]));
        assert_eq!(algorithm("18F2550"), Some([7, 5, 2]));
        assert_eq!(algorithm("18F45K22"), None);
    }

    #[test]
    fn pic18_config_is_joined_two_bytes_per_word_like_mplab() {
        let xml = r#"<PIC procid="0x4550"><CodeSector beginaddr="0x0" endaddr="0x8000"/>
<TestZone beginaddr="0x200000" endaddr="0x200040"/><ConfigFuseSector beginaddr="0x300000" endaddr="0x30000e"/>
<VDD maxvoltage="5.5"/><VPP defaultvoltage="12"/>
<DCRDef _addr="0x300000" impl="0x3f" default="0x00"/><DCRDef _addr="0x300001" impl="0xcf" default="0x05"/>
<DCRDef _addr="0x300006" impl="0xe5" default="0x85"><DCRModeList><DCRMode>
<DCRFieldDef cname="A" nzwidth="0x3"/><AdjustPoint offset="4"/><DCRFieldDef cname="DEBUG" nzwidth="0x1"/>
</DCRMode></DCRModeList></DCRDef></PIC>"#;
        let d = Device::parse(xml).unwrap();
        assert!(d.is_pic18());
        assert_eq!((d.rom_words, d.test_words(), d.config_words()), (0x4000, 0x20, 4));
        assert_eq!((d.config_mask(0), d.config_default(0), d.config_mask(3)), (0xCF3F, 0x0500, 0x00E5));
        // El bit DEBUG se da por posición de byte.
        assert_eq!((d.debug_mask, d.debug_word), (0x80, 6));
    }

    /// Con red: `APPDATA=<carpeta vacía> cargo test downloads_the_pack -- --ignored`.
    #[test]
    #[ignore = "descarga unos 6 MB de Microchip"]
    fn downloads_the_pack() {
        let pack = download("16F887").unwrap();
        let xml = crate::dfp::Source::open(&pack).unwrap().xml("16F887").unwrap();
        assert_eq!(Device::parse(&xml).unwrap().block([5, 6, 1], false), Device::parse(PIC16F887).unwrap().block([5, 6, 1], false));
    }
}

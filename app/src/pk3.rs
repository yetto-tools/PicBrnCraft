//! PICkit 3 en modo MPLAB, por HID y sin MPLAB. Protocolo deducido de capturas del tráfico de un 16F887.
//! Alcance: detectar el programador, leer el ID y leer el chip. No escribe ni borra. Probado en hardware con un
//! 16F887; los demás PIC16F admitidos comparten su algoritmo pero están sin probar. Voltajes, tiempos y memorias
//! de cada chip salen de `pk3_device`.
//!
//! Cada mensaje: 2 bytes de orden y sus datos. En informes de 64 bytes; el primero lleva 60 de datos y en los
//! últimos 4 la longitud total. No cambia el firmware del PICkit 3: exige que ya tenga el de la familia Midrange.

use crate::chipdb::Chip;
use crate::hexfile::Image;
use crate::ops::{Op, Outcome, Reporter};
use crate::pk3_device::{self, Device};
use crate::protocol::Res;

const VID: u16 = 0x04D8;
const PID: u16 = 0x900A;
/// Familia de firmware en la respuesta de versiones (`PK3AP_07_…` = Midrange).
const MIDRANGE: u8 = 0x07;
/// Palabras de programa por bloque de lectura.
const BLOCK: u32 = 0x300;

/// El chip y cómo alimentarlo y entrar en programación.
pub struct Target {
    device: Device,
    algorithm: [u16; 3],
    /// El PICkit 3 alimenta el circuito (y entra con VDD primero); si no, VPP primero, como en las capturas.
    power: bool,
    /// VDD de la orden `63`, en octavos de voltio.
    vdd: u8,
}

impl Target {
    /// Comprueba que el voltaje pedido lo admitan el chip y el PICkit 3.
    fn new(device: Device, algorithm: [u16; 3], power: bool, volts: Option<f32>) -> Res<Target> {
        if !power && volts.is_some() {
            return Err(t!("--pk3-volts necesita --pk3-power", "--pk3-volts needs --pk3-power").into());
        }
        if !power && !device.vpp_first {
            return Err(t!(
                "Este chip no admite VPP primero: aliméntelo desde el PICkit 3 (--pk3-power)",
                "This chip has no VPP-first entry: power it from the PICkit 3 (--pk3-power)"
            )
            .into());
        }
        let vdd = if power { volts.unwrap_or(device.vdd_nominal) } else { device.vdd_max };
        let max = if power { device.vdd_max.min(5.0) } else { device.vdd_max };
        if vdd < device.vdd_min || vdd > max {
            return Err(tf!(
                "{vdd} V no sirve para este chip: admite de {} a {} V",
                "{vdd} V is not valid for this chip: it takes {} to {} V",
                device.vdd_min,
                max,
                vdd = vdd
            ));
        }
        Ok(Target { device, algorithm, power, vdd: (vdd * 8.0).round() as u8 })
    }
}

const ZONE_ROM: u16 = 1;
const ZONE_EEPROM: u16 = 2;
const ZONE_ID: u16 = 3;
const ZONE_CONFIG: u16 = 4;

/// Informes HID de 64 bytes; aparte para poder probar sin hardware.
pub trait Reports {
    fn write(&mut self, report: &[u8; 64]) -> Res<()>;
    fn read(&mut self) -> Res<[u8; 64]>;
}

struct Usb(hidapi::HidDevice);

impl Reports for Usb {
    fn write(&mut self, report: &[u8; 64]) -> Res<()> {
        let mut with_id = [0u8; 65];
        with_id[1..].copy_from_slice(report);
        self.0.write(&with_id).map(drop).map_err(|e| tf!("Error al escribir al PICkit 3: {e}", "Error writing to the PICkit 3: {e}", e = e))
    }

    fn read(&mut self) -> Res<[u8; 64]> {
        let mut report = [0u8; 64];
        match self.0.read_timeout(&mut report, 10_000) {
            Ok(0) => Err(t!("El PICkit 3 no responde", "The PICkit 3 is not responding").into()),
            Ok(_) => Ok(report),
            Err(e) => Err(tf!("Error al leer del PICkit 3: {e}", "Error reading from the PICkit 3: {e}", e = e)),
        }
    }
}

fn open() -> Res<Usb> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let device = api.open(VID, PID).map_err(|e| {
        tf!(
            "No se pudo abrir el PICkit 3 (¿conectado? ¿lo está usando MPLAB?): {e}",
            "Could not open the PICkit 3 (plugged in? in use by MPLAB?): {e}",
            e = e
        )
    })?;
    Ok(Usb(device))
}

struct Pk3<R: Reports>(R);

impl<R: Reports> Pk3<R> {
    fn send(&mut self, data: &[u8]) -> Res<()> {
        let mut report = [0u8; 64];
        let first = data.len().min(60);
        report[..first].copy_from_slice(&data[..first]);
        report[60..].copy_from_slice(&(data.len() as u32).to_le_bytes());
        self.0.write(&report)?;
        for chunk in data[first..].chunks(64) {
            let mut report = [0u8; 64];
            report[..chunk.len()].copy_from_slice(chunk);
            self.0.write(&report)?;
        }
        Ok(())
    }

    fn receive(&mut self) -> Res<Vec<u8>> {
        let report = self.0.read()?;
        let len = u32::from_le_bytes(report[60..].try_into().expect("4 bytes")) as usize;
        if len > 0x10000 {
            return Err(tf!("Respuesta del PICkit 3 no válida (largo {len})", "Invalid reply from the PICkit 3 (length {len})", len = len));
        }
        let mut data = report[..len.min(60)].to_vec();
        while data.len() < len {
            let report = self.0.read()?;
            data.extend_from_slice(&report[..(len - data.len()).min(64)]);
        }
        Ok(data)
    }

    /// Orden con una sola respuesta, que repite el código de la orden.
    fn ask(&mut self, data: &[u8]) -> Res<Vec<u8>> {
        self.send(data)?;
        let reply = self.receive()?;
        if reply.len() < 2 || reply[..2] != data[..2] {
            return Err(tf!("El PICkit 3 no respondió a la orden {:02X}", "The PICkit 3 did not answer command {:02X}", data[0]));
        }
        Ok(reply)
    }

    /// Orden que tarda: manda estados intermedios y termina con un mensaje que empieza en `00 00`.
    fn run(&mut self, data: &[u8]) -> Res<Vec<u8>> {
        self.send(data)?;
        for _ in 0..500 {
            let reply = self.receive()?;
            if reply.starts_with(&[0, 0]) {
                return Ok(reply);
            }
        }
        Err(tf!("La orden {:02X} del PICkit 3 no termina", "PICkit 3 command {:02X} does not finish", data[0]))
    }

    /// Reinicia la conversación y devuelve la respuesta de versiones. No enciende voltajes.
    fn hello(&mut self) -> Res<Vec<u8>> {
        self.send(&[0x2D, 0])?; // no responde
        self.ask(&[0x3F, 0])?;
        let versions = self.ask(&[0x41, 0])?;
        if versions.len() < 28 {
            return Err(t!("Respuesta de versiones incompleta", "Incomplete version reply").into());
        }
        Ok(versions)
    }

    /// Entrega al PICkit 3 los datos del chip.
    fn setup(&mut self, versions: &[u8], target: &Target) -> Res<()> {
        if versions[10] != MIDRANGE {
            return Err(t!(
                "El PICkit 3 tiene cargado el firmware de otra familia. Todavía no se puede cambiar desde aquí: hace falta el Midrange (cualquier operación de MPLAB con un 16F887 lo carga)",
                "The PICkit 3 has another family's firmware. It cannot be changed from here yet: the Midrange one is needed (any MPLAB operation with a 16F887 loads it)"
            )
            .into());
        }
        self.ask(&[0x49, 0])?;
        self.ask(&[0xA1, 0])?;
        // Repite la versión de la suite que el PICkit 3 ya tiene.
        self.ask(&[0x42, 0, 0, versions[25], versions[26], versions[27]])?;
        let block = target.device.block(target.algorithm, !target.power);
        let announced = (block.len() as u16 - 2).to_le_bytes();
        self.ask(&[0x40, 0, announced[0], announced[1]])?;
        self.run(&block)?;
        Ok(())
    }

    fn enter(&mut self, target: &Target) -> Res<()> {
        let script = if target.power { 0x17 } else { 0x14 };
        // El último número es el VDD en octavos de voltio (0x28 = 5,0 V).
        self.run(&[0x63, 0, 4, 0, script, 0, target.vdd, 0])?;
        Ok(())
    }

    fn leave(&mut self, target: &Target) -> Res<()> {
        let script = if target.power { 0x07 } else { 0x04 };
        self.run(&[0xA0, 0, 0, 0])?;
        self.run(&[0x63, 0, 4, 0, script, 0, target.vdd, 0])?;
        Ok(())
    }

    /// Lee `len` bytes de una zona, desde `start` hasta `end` (en unidades de la zona, ambas incluidas).
    fn read_zone(&mut self, zone: u16, start: u32, end: u32, len: u32) -> Res<Vec<u8>> {
        let mut select = [0u8; 76];
        select[..4].copy_from_slice(&[0x50, 0, 0x48, 0]);
        select[4] = 1 << (zone - 1);
        let at = 12 + 8 * (zone as usize - 1);
        select[at..at + 4].copy_from_slice(&start.to_le_bytes());
        select[at + 4..at + 8].copy_from_slice(&end.to_le_bytes());
        self.ask(&select)?;
        self.run(&[0x54, 0])?;
        let mut request = vec![0x61, 0];
        request.extend_from_slice(&zone.to_le_bytes());
        request.extend_from_slice(&start.to_le_bytes());
        request.extend_from_slice(&len.to_le_bytes());
        let reply = self.ask(&request)?;
        block_data(&reply, len as usize)
    }

    fn chip_id(&mut self) -> Res<u16> {
        self.run(&[0xA0, 0, 1, 0])?;
        let reply = self.run(&[0x70, 0])?;
        if reply.len() < 4 {
            return Err(t!("No se pudo leer el ID del chip", "Could not read the chip ID").into());
        }
        self.run(&[0xA0, 0, 0, 0])?;
        Ok(u16::from_le_bytes([reply[2], reply[3]]))
    }

    fn read_config(&mut self, device: &Device) -> Res<Vec<u16>> {
        let words = device.config_words() as u32;
        let data = self.read_zone(ZONE_CONFIG, 0, words - 1, 2 * words)?;
        Ok(data.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]) & 0x3FFF).collect())
    }

    fn read_chip(&mut self, chip: &Chip, device: &Device, rep: &mut dyn Reporter) -> Res<Image> {
        let mut img = Image::blank(chip);
        let rom = device.rom_words;
        img.rom.resize(rom as usize, 0x3FFF);
        self.run(&[0xA0, 0, 1, 0])?;
        for block in 0..rom.div_ceil(BLOCK) {
            let start = block * BLOCK;
            let end = (start + BLOCK).min(rom) - 1;
            rep.progress(0.2 + 0.7 * start as f32 / rom as f32, t!("Leyendo ROM", "Reading ROM"));
            let data = self.read_zone(ZONE_ROM, start, end, 2 * (end - start + 1))?;
            for (word, pair) in img.rom[start as usize..].iter_mut().zip(data.chunks_exact(2)) {
                *word = u16::from_le_bytes([pair[0], pair[1]]) & 0x3FFF;
            }
        }
        if device.eeprom_bytes > 0 {
            rep.progress(0.92, t!("Leyendo EEPROM", "Reading EEPROM"));
            img.eeprom = self.read_zone(ZONE_EEPROM, 0, device.eeprom_bytes - 1, device.eeprom_bytes)?;
        }
        img.id = self.read_zone(ZONE_ID, 0, 3, 8)?.chunks_exact(2).map(|pair| pair[0]).collect();
        let config = self.read_config(device)?;
        img.fuses = vec![config[0]];
        img.config2 = config.get(1).copied();
        Ok(img)
    }
}

/// Datos de la respuesta `61 00 00 00 <datos> <control>`. El primer byte de control es la suma de los bytes
/// impares. El segundo es la de los pares solo en respuestas de un informe; en las largas no coincide con nada
/// conocido y no se comprueba.
fn block_data(reply: &[u8], len: usize) -> Res<Vec<u8>> {
    let bad = || t!("Bloque leído del PICkit 3 dañado", "Corrupt block read from the PICkit 3").to_string();
    if reply.len() != len + 6 || reply[2..4] != [0, 0] {
        return Err(bad());
    }
    let data = &reply[4..4 + len];
    let sum = |skip: usize| data.iter().skip(skip).step_by(2).fold(0u8, |a, b| a.wrapping_add(*b));
    if reply[4 + len] != sum(1) || (reply.len() <= 60 && reply[5 + len] != sum(0)) {
        return Err(bad());
    }
    Ok(data.to_vec())
}

fn session<R: Reports>(mut k: Pk3<R>, chip: &Chip, op: &Op, target: Option<Target>, rep: &mut dyn Reporter) -> Res<Outcome> {
    let mut out = Outcome { message: String::new(), image: None, firmware: None, chip_id: None };
    let versions = k.hello()?;
    let firmware = format!("{:02}.{:02}.{:02}", versions[11], versions[12], versions[13]);
    let family = versions[10];
    out.firmware = Some(format!("PICkit 3 {family:02}/{firmware}"));
    rep.log(&tf!(
        "PICkit 3: firmware de familia {family:02}, versión {firmware}",
        "PICkit 3: family {family:02} firmware, version {firmware}",
        family = family,
        firmware = firmware
    ));
    let Some(target) = target else {
        out.message = t!("Conexión correcta con el PICkit 3", "PICkit 3 connection OK").into();
        return Ok(out);
    };
    k.setup(&versions, &target)?;
    // Como MPLAB: entrar, leer la configuración y salir antes de pedir el ID.
    let result = (|| {
        rep.progress(0.1, t!("Leyendo el ID", "Reading the ID"));
        k.enter(&target)?;
        k.run(&[0xA0, 0, 1, 0])?;
        k.read_config(&target.device)?;
        k.leave(&target)?;
        k.ask(&[0x20, 0])?;
        k.ask(&[0x3F, 0])?;
        let id = k.chip_id()?;
        k.ask(&[0x93, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0])?;
        if !chip.id_matches(id) {
            return Err(tf!(
                "El chip no es un {}: su ID es {:04X} (0000 = no responde; revise el cableado y la alimentación)",
                "The chip is not a {}: its ID is {:04X} (0000 = no answer; check wiring and power)",
                chip.name,
                id
            ));
        }
        let image = if matches!(op, Op::Read) { Some(k.read_chip(chip, &target.device, rep)?) } else { None };
        Ok((id, image))
    })();
    // Salir del modo de programación aunque algo haya fallado.
    if let Err(error) = k.leave(&target) {
        crate::diagnostics::event("WARN", "operation.cleanup", &format!("pk3 leave: {error}"));
    }
    let (id, image) = result?;
    out.chip_id = Some(id);
    out.message = match &image {
        Some(img) => {
            tf!("Lectura completa: {} palabras de ROM con datos", "Read complete: {} ROM words with data", img.used_rom_words(chip))
        }
        None => tf!("ID del chip {:04X}: coincide con {}", "Chip ID {:04X}: matches {}", id, chip.name),
    };
    out.image = image;
    rep.progress(1.0, &out.message);
    Ok(out)
}

pub fn run(chip: &Chip, op: &Op, power: bool, volts: Option<f32>, rep: &mut dyn Reporter) -> Res<Outcome> {
    if !matches!(op, Op::Ping | Op::Info | Op::Read) {
        return Err(tf!("«{}» todavía no está disponible con el PICkit 3", "'{}' is not available with the PICkit 3 yet", op.name()));
    }
    // El chip y su voltaje se comprueban antes de abrir el PICkit 3.
    let target = if matches!(op, Op::Ping) {
        None
    } else {
        let algorithm = pk3_device::algorithm(&chip.name).ok_or_else(|| {
            tf!(
                "El {} no está entre los chips que se pueden leer con el PICkit 3 (PIC16F como el 16F887)",
                "The {} is not among the chips the PICkit 3 can read (PIC16F like the 16F887)",
                chip.name
            )
        })?;
        let device = pk3_device::load(&chip.name)?;
        if device.eeprom_bytes != chip.eeprom_size || device.rom_words != chip.rom_size {
            return Err(tf!(
                "Las memorias del {} no coinciden entre la lista de chips y el paquete de Microchip",
                "The {} memory sizes differ between the chip list and Microchip's pack",
                chip.name
            ));
        }
        if chip.name != "16F887" {
            rep.log(&tf!("Aviso: el {} está sin probar con el PICkit 3", "Warning: the {} is untested with the PICkit 3", chip.name));
        }
        let target = Target::new(device, algorithm, power, volts)?;
        rep.log(&tf!(
            "Se aplicará VDD {} V y VPP {} V, los del {}: el chip puesto tiene que ser ese",
            "VDD {} V and VPP {} V will be applied, those of the {}: the chip in place must be that one",
            f32::from(target.vdd) / 8.0,
            target.device.vpp[2],
            chip.name
        ));
        Some(target)
    };
    session(Pk3(open()?), chip, op, target, rep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        written: Vec<[u8; 64]>,
        replies: VecDeque<[u8; 64]>,
    }

    impl Reports for Fake {
        fn write(&mut self, report: &[u8; 64]) -> Res<()> {
            self.written.push(*report);
            Ok(())
        }
        fn read(&mut self) -> Res<[u8; 64]> {
            self.replies.pop_front().ok_or_else(|| "sin respuesta".into())
        }
    }

    #[test]
    fn long_messages_are_split_and_joined_like_mplab_does() {
        let data: Vec<u8> = (0..200u8).collect();
        let mut k = Pk3(Fake::default());
        k.send(&data).unwrap();
        assert_eq!(k.0.written.len(), 4);
        assert_eq!(k.0.written[0][..60], data[..60]);
        assert_eq!(k.0.written[0][60..], [200, 0, 0, 0]);
        assert_eq!(k.0.written[1][..], data[60..124]);
        k.0.replies = k.0.written.iter().copied().collect();
        assert_eq!(k.receive().unwrap(), data);
    }

    #[test]
    fn the_captured_version_reply_is_accepted() {
        // Respuesta a `41 00` tal como la dio el PICkit 3 (28 bytes, familia en el 10, suite en los tres últimos).
        let reply = [0x41, 0, 0x16, 0, 0, 0, 0, 1, 0x25, 3, 7, 1, 0x14, 0x35, 0xFF, 0xFF, 0xFF, 0xFF, 2, 0, 0, 0, 0, 0, 0, 1, 0x56, 9];
        let report = |data: &[u8]| {
            let mut r = [0u8; 64];
            r[..data.len()].copy_from_slice(data);
            r[60] = data.len() as u8;
            r
        };
        let mut k = Pk3(Fake::default());
        k.0.replies = [report(&[0x3F, 0]), report(&reply)].into();
        assert_eq!(k.hello().unwrap(), reply);
    }

    /// Respuestas tal como se capturaron del PICkit 3 (bloques de ID y configuración de un 16F887).
    #[test]
    fn captured_blocks_pass_the_check_and_a_changed_byte_does_not() {
        let config = [0x61, 0, 0, 0, 0xE4, 0x20, 0xFF, 0x3F, 0x5F, 0xE3];
        assert_eq!(block_data(&config, 4).unwrap(), [0xE4, 0x20, 0xFF, 0x3F]);
        let id = [0x61, 0, 0, 0, 0xFF, 0x3F, 0xFF, 0x3F, 0xFF, 0x3F, 0xFF, 0x3F, 0xFC, 0xFC];
        assert!(block_data(&id, 8).is_ok());
        let mut bad = config;
        bad[5] ^= 1;
        assert!(block_data(&bad, 4).is_err());
    }
}

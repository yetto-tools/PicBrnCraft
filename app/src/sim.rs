//! Programador K150 simulado: responde byte a byte como el firmware (epk150.hex),
//! con un chip virtual en el zócalo. Sirve para probar sin la placa.

use crate::protocol::{Link, Res};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug)]
enum St {
    Wait,
    Cmd,
    Echo,
    Init(Vec<u8>),
    RomCount(Vec<u8>),
    RomData { total: usize, done: usize, buf: Vec<u8>, chunk: usize },
    EepCount(Vec<u8>),
    EepData { total: usize, done: usize, buf: Vec<u8> },
    Fuses(Vec<u8>),
    Cal(Vec<u8>),
    Blank,
}

pub struct SimChip {
    out: VecDeque<u8>,
    st: St,
    vars: [u8; 11],
    pub rom: Vec<u16>,
    pub eeprom: Vec<u8>,
    /// ProgramDelay vigente en la última grabación de EEPROM (para las pruebas).
    #[allow(dead_code)]
    pub eeprom_delay: u8,
    pub id: [u8; 8],
    pub fuses: [u16; 7],
    pub cal: u16,
    pub chip_id: u16,
    #[allow(dead_code)]
    pub present: bool,
    /// Para las pruebas: la palabra de ROM que «no se graba»; el firmware contesta 'N' + dirección + valor leído.
    #[allow(dead_code)]
    pub fail_rom_at: Option<usize>,
    /// El fallo de `fail_rom_at` ocurre una sola vez.
    pub fail_rom_once: bool,
}

impl Default for SimChip {
    fn default() -> Self {
        SimChip {
            out: VecDeque::new(),
            st: St::Wait,
            vars: [0; 11],
            rom: vec![0x3FFF; 0x2000],
            eeprom: vec![0xFF; 256],
            eeprom_delay: 0,
            id: [0xFF; 8],
            fuses: [0x3FFF; 7],
            cal: 0x3480,
            chip_id: 0x2085,
            present: true,
            fail_rom_at: None,
            fail_rom_once: false,
        }
    }
}

impl SimChip {
    fn rom_size(&self) -> usize {
        ((self.vars[0] as usize) << 8) | self.vars[1] as usize
    }
    fn ee_size(&self) -> usize {
        ((self.vars[2] as usize) << 8) | self.vars[3] as usize
    }
    fn mask(&self) -> u16 {
        match self.vars[4] {
            0..=2 => 0xFFFF,
            4 | 8 | 11 | 12 => 0x0FFF,
            _ => 0x3FFF,
        }
    }
    fn ensure_sizes(&mut self) {
        let (r, e, m) = (self.rom_size(), self.ee_size(), self.mask());
        if self.rom.len() < r {
            self.rom.resize(r, m);
        }
        if self.eeprom.len() < e {
            self.eeprom.resize(e, 0xFF);
        }
    }

    /// Pone un chip nuevo (en blanco) con este ID en el zócalo.
    pub fn insert_blank(&mut self, chip_id: u16, mask: u16) {
        self.rom = vec![mask; 0x8000];
        self.eeprom = vec![0xFF; 1024];
        self.id = [0xFF; 8];
        self.fuses = [mask; 7];
        self.chip_id = chip_id | 0x0005;
    }

    pub fn reset(&mut self) {
        self.out.clear();
        self.st = St::Wait;
        self.out.push_back(b'B');
        self.out.push_back(3);
    }

    fn dispatch(&mut self, c: u8) {
        self.st = St::Cmd;
        match c {
            0 => {}
            1 => {
                self.out.push_back(b'Q');
                self.st = St::Wait;
            }
            2 => self.st = St::Echo,
            3 => self.st = St::Init(vec![]),
            4 | 6 => self.out.push_back(b'V'),
            5 => self.out.push_back(b'v'),
            7 => self.st = St::RomCount(vec![]),
            8 => {
                self.eeprom_delay = self.vars[6];
                self.st = St::EepCount(vec![]);
            }
            9 | 17 => self.st = St::Fuses(vec![]),
            10 => self.st = St::Cal(vec![]),
            11 => {
                self.ensure_sizes();
                for i in 0..self.rom_size() {
                    let w = self.rom[i];
                    self.out.push_back((w >> 8) as u8);
                    self.out.push_back(w as u8);
                }
            }
            12 => {
                self.ensure_sizes();
                for i in 0..self.ee_size() {
                    self.out.push_back(self.eeprom[i]);
                }
            }
            13 => {
                self.out.push_back(b'C');
                let mut b = vec![self.chip_id as u8, (self.chip_id >> 8) as u8];
                b.extend_from_slice(&self.id);
                for f in self.fuses {
                    b.push(f as u8);
                    b.push((f >> 8) as u8);
                }
                b.push(self.cal as u8);
                b.push((self.cal >> 8) as u8);
                self.out.extend(b);
            }
            14 => {
                let m = self.mask();
                let keep_cal = self.vars[5] & 1 != 0;
                let rs = self.rom_size();
                let cal = self.rom.get(rs.wrapping_sub(1)).copied();
                self.rom.iter_mut().for_each(|w| *w = m);
                if keep_cal && rs > 0 {
                    if let Some(c) = cal {
                        self.rom[rs - 1] = c;
                    }
                }
                self.eeprom.iter_mut().for_each(|b| *b = 0xFF);
                self.fuses = [m; 7];
                self.id = [0xFF; 8];
                self.out.push_back(b'Y');
            }
            15 => self.st = St::Blank,
            16 => {
                self.ensure_sizes();
                let blank = self.eeprom[..self.ee_size()].iter().all(|&b| b == 0xFF);
                self.out.push_back(if blank { b'Y' } else { b'N' });
            }
            18 | 19 => {
                self.out.push_back(b'A');
                self.out.push_back(b'Y');
            }
            20 => self.out.push_back(3),
            21 => self.out.extend(b"P18A"),
            22..=25 => {}
            _ => {
                self.out.push_back(b'Q');
                self.st = St::Wait;
            }
        }
    }

    pub fn feed(&mut self, b: u8) {
        let st = std::mem::replace(&mut self.st, St::Cmd);
        self.st = match st {
            St::Wait | St::Cmd => {
                if b == b'P' {
                    self.out.push_back(b'P');
                    St::Cmd
                } else {
                    self.dispatch(b);
                    return;
                }
            }
            St::Echo => {
                self.out.push_back(b);
                St::Cmd
            }
            St::Init(mut v) => {
                v.push(b);
                if v.len() == 11 {
                    self.vars.copy_from_slice(&v);
                    self.ensure_sizes();
                    self.out.push_back(b'I');
                    St::Cmd
                } else {
                    St::Init(v)
                }
            }
            St::RomCount(mut v) => {
                v.push(b);
                if v.len() == 2 {
                    let total = ((v[0] as usize) << 8) | v[1] as usize;
                    self.out.push_back(b'Y');
                    St::RomData { total, done: 0, buf: vec![], chunk: 0 }
                } else {
                    St::RomCount(v)
                }
            }
            St::RomData { total, mut done, mut buf, mut chunk } => {
                buf.push(b);
                chunk += 1;
                let mut failed = None;
                if buf.len() == 2 {
                    let w = (((buf[0] as u16) << 8) | buf[1] as u16) & self.mask();
                    if self.fail_rom_at == Some(done) {
                        failed = Some(done);
                        if std::mem::take(&mut self.fail_rom_once) {
                            self.fail_rom_at = None;
                        }
                    } else if done < self.rom.len() {
                        self.rom[done] = w;
                    }
                    done += 1;
                    buf.clear();
                }
                if let Some(at) = failed {
                    // La palabra no quedó grabada: 'N' + dirección + lo que se lee (en blanco) y se detiene.
                    let read = self.mask();
                    self.out.extend([b'N', (at >> 8) as u8, at as u8, (read >> 8) as u8, read as u8]);
                    return;
                }
                if chunk == 32 {
                    self.out.push_back(b'Y');
                    chunk = 0;
                }
                if done >= total {
                    if chunk != 0 {
                        self.out.push_back(b'Y');
                    }
                    self.out.push_back(b'P');
                    St::Cmd
                } else {
                    St::RomData { total, done, buf, chunk }
                }
            }
            St::EepCount(mut v) => {
                v.push(b);
                if v.len() == 2 {
                    let total = ((v[0] as usize) << 8) | v[1] as usize;
                    self.out.push_back(b'Y');
                    St::EepData { total, done: 0, buf: vec![] }
                } else {
                    St::EepCount(v)
                }
            }
            St::EepData { total, mut done, mut buf } => {
                buf.push(b);
                if buf.len() == 2 {
                    if done >= total {
                        self.out.push_back(b'P');
                        return;
                    }
                    for (i, x) in buf.iter().enumerate() {
                        if done + i < self.eeprom.len() {
                            self.eeprom[done + i] = *x;
                        }
                    }
                    done += 2;
                    buf.clear();
                    self.out.push_back(b'Y');
                }
                St::EepData { total, done, buf }
            }
            St::Fuses(mut v) => {
                v.push(b);
                if v.len() == 24 {
                    self.id.copy_from_slice(&v[2..10]);
                    let m = self.mask();
                    for k in 0..7 {
                        self.fuses[k] = ((v[10 + 2 * k] as u16) | ((v[11 + 2 * k] as u16) << 8)) & m;
                    }
                    self.out.push_back(b'Y');
                    St::Cmd
                } else {
                    St::Fuses(v)
                }
            }
            St::Cal(mut v) => {
                v.push(b);
                if v.len() == 4 {
                    self.cal = ((v[0] as u16) << 8) | v[1] as u16;
                    self.out.push_back(b'Y');
                    St::Cmd
                } else {
                    St::Cal(v)
                }
            }
            St::Blank => {
                self.ensure_sizes();
                let m = self.mask();
                let n = self.rom_size();
                let skip_last = self.vars[5] & 1 != 0;
                let mut res = b'Y';
                for i in 0..n {
                    if skip_last && i + 1 == n {
                        break;
                    }
                    if i % 256 == 255 {
                        self.out.push_back(b'B');
                    }
                    if self.rom[i] != m {
                        res = b'N';
                        break;
                    }
                }
                let _ = b;
                self.out.push_back(res);
                St::Cmd
            }
        };
    }
}

/// Enlace hacia el simulador compartido.
pub struct SimLink {
    pub chip: Arc<Mutex<SimChip>>,
    dtr: Option<bool>,
}

impl SimLink {
    pub fn new(chip: Arc<Mutex<SimChip>>) -> Self {
        SimLink { chip, dtr: None }
    }
}

impl Link for SimLink {
    fn write_all(&mut self, data: &[u8]) -> Res<()> {
        let mut c = self.chip.lock().unwrap();
        for &b in data {
            c.feed(b);
        }
        Ok(())
    }
    fn read_byte(&mut self, _timeout: Duration) -> Res<u8> {
        let mut c = self.chip.lock().unwrap();
        c.out.pop_front().ok_or_else(|| t!("El programador simulado no respondió", "The simulated programmer did not answer").to_string())
    }
    fn set_dtr(&mut self, on: bool) -> Res<()> {
        if self.dtr.is_some() && self.dtr != Some(on) {
            self.chip.lock().unwrap().reset();
        }
        self.dtr = Some(on);
        Ok(())
    }
    fn clear_input(&mut self) -> Res<()> {
        self.chip.lock().unwrap().out.clear();
        Ok(())
    }
}

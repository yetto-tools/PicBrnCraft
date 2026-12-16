//! Correcciones y chips nuevos de la revisión V2 de `chipdata.cid` (DIYPACK25 «Expansion Pack V2»,
//! octubre de 2008). Se aplican sobre la lista base, sea la incluida, una importada o la de `--cid`,
//! y antes de los chips propios, que siguen mandando.
//!
//! Un dato se corrige solo si todavía tiene el valor viejo: si alguien lo editó a mano, o la lista ya
//! viene corregida, no se toca. Un chip nuevo solo se agrega si la lista no tiene uno con ese nombre.
//! Los cambios de orden y texto de los fusibles de la V2 no se aplican.

use crate::chipdb::{self, Chip};

/// Dato de un chip que la V2 corrigió.
#[derive(Clone, Copy)]
enum Field {
    ChipId(u16, u16),
    ProgramDelay(u8, u8),
    CoreType(&'static str, &'static str),
    /// Palabras de ROM.
    RomSize(u32, u32),
    /// Bytes de EEPROM.
    EepromSize(u32, u32),
}

/// (chip, valor viejo → valor nuevo).
const FIXES: [(&str, Field); 20] = [
    // Los tres tenían el ID del 18F4620. Coinciden con la hoja de datos de la familia 18F2420/2520/4420/4520.
    ("18F2420", Field::ChipId(0x0C80, 0x1140)),
    ("18F2520", Field::ChipId(0x0C80, 0x1100)),
    ("18F4420", Field::ChipId(0x0C80, 0x10C0)),
    // Chips OTP sin ID de dispositivo.
    ("12C672", Field::ChipId(0x0520, 0xFFFF)),
    ("12CE674", Field::ChipId(0x0520, 0xFFFF)),
    ("16C66", Field::ChipId(0x0380, 0xFFFF)),
    // Más tiempo de grabación, como en la especificación de Microchip.
    ("16F627", Field::ProgramDelay(50, 80)),
    ("16F628", Field::ProgramDelay(50, 80)),
    ("16F627A", Field::ProgramDelay(50, 70)),
    ("16F628A", Field::ProgramDelay(50, 70)),
    // Núcleo de 12 bits con el algoritmo de los Flash nuevos.
    ("16F54", Field::CoreType("bit12_B", "NewF12B")),
    ("16F57", Field::CoreType("bit12_B", "NewF12B")),
    ("16F59", Field::CoreType("bit12_B", "NewF12B")),
    // Revisados con los paquetes DFP de Microchip (PIC16Fxxx 1.9.176 y PIC18Fxxxx 1.8.178) y con las hojas de
    // datos: el 16F677 tiene 2K palabras de ROM (la lista le daba 4K) y los 18F6x20/8x20 tienen 1024 bytes de
    // EEPROM (la lista les daba 256). Con 256 solo se leía y comparaba la cuarta parte de la EEPROM.
    ("16F677", Field::RomSize(0x1000, 0x800)),
    ("18F6520", Field::EepromSize(0x100, 0x400)),
    ("18F6525", Field::EepromSize(0x100, 0x400)),
    ("18F6621", Field::EepromSize(0x100, 0x400)),
    ("18F8520", Field::EepromSize(0x100, 0x400)),
    ("18F8525", Field::EepromSize(0x100, 0x400)),
    ("18F8621", Field::EepromSize(0x100, 0x400)),
];

/// Chips que la V2 agregó. El 16F639 se corrigió con su hoja de datos: la V2 le daba la ROM y la
/// EEPROM del 12F635 (00400 / 80); tiene las del 16F636.
const NEW_CHIPS: &str = r#"
CHIPname=12F508
INCLUDE=Y
KITSRUS.COM=8pin
EraseMode=6
FlashChip=Y
PowerSequence=VccVpp2
ProgramDelay=20
ProgramFlag2=1
PanelSizing=0
CoreType=NewF12B
ROMsize=000200
EEPROMsize=00000000
FUSEblank=0FFF
CPwarn=N
CALword=Y
BandGap=N
ICSPonly=N
ChipID=FFFF
LIST1 FUSE1 "CP" "Disabled"=0FFF "Enabled"=0FF7
LIST2 FUSE1 "MCLRE" "Enabled"=0FFF "Disabled"=0FEF
LIST3 FUSE1 "OSC" "ExtRC"=0FFF "IntRC"=0FFE "XT"=0FFD "LP"=0FFC
LIST4 FUSE1 "WDT" "Enabled"=0FFF "Disabled"=0FFB

CHIPname=12F510
INCLUDE=Y
KITSRUS.COM=14pin
EraseMode=6
FlashChip=Y
PowerSequence=VccVpp2
ProgramDelay=20
ProgramFlag2=1
PanelSizing=0
CoreType=NewF12B
ROMsize=000400
EEPROMsize=00000000
FUSEblank=0FFF
CPwarn=N
CALword=Y
BandGap=N
ICSPonly=N
ChipID=FFFF
LIST1 FUSE1 "CP" "Disabled"=0FFF "Enabled"=0FF7
LIST2 FUSE1 "IOSCFS" "8MHz OSC"=0FFF "4MHz OSC"=0FDF
LIST3 FUSE1 "MCLRE" "Enabled"=0FFF "Disabled"=0FEF
LIST4 FUSE1 "OSC" "ExtRC"=0FFF "IntRC"=0FFE "XT"=0FFD "LP"=0FFC
LIST5 FUSE1 "WDT" "Enabled"=0FFF "Disabled"=0FFB

CHIPname=12F635
INCLUDE=Y
KITSRUS.COM=8pin
EraseMode=2
FlashChip=Y
PowerSequence=Vpp2Vcc
ProgramDelay=60
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=00400
EEPROMsize=00000080
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=0FA0
LIST1 FUSE1 "BOREN" "Always On"=3FFF "RUN MODE/on;SLEEP/off;SBOREN/off"=3EFF "[on/off]=SBOREN"=3DFF "HW/off;SBOREN/off"=3CFF
LIST2 FUSE1 "CP" "Disabled"=3FFF "Enabled"=3FBF
LIST3 FUSE1 "CPD" "Disabled"=3FFF "Enabled"=3F7F
LIST4 FUSE1 "FCMEN" "Enabled"=3FFF "Disabled"=37FF
LIST5 FUSE1 "IESO" "Enabled"=3FFF "Disabled"=3BFF
LIST6 FUSE1 "MCLRE" "Enabled"=3FFF "Disabled"=3FDF
LIST7 FUSE1 "OSC" "ExtRC OSC2=ClkOut"=3FFF "ExtRC OSC2=I/O"=3FFE "IntRC OSC2=ClkOut"=3FFD "IntRC OSC2=I/O"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST8 FUSE1 "PWRTE" "Disabled"=3FFF "Enabled"=3FEF
LIST9 FUSE1 "WDT" "Enabled"=3FFF "Disabled"=3FF7
LIST10 FUSE1 "WURE" "Disabled"=3FFF "Enabled"=2FFF

CHIPname=16F636
INCLUDE=Y
KITSRUS.COM=14pin
EraseMode=2
FlashChip=Y
PowerSequence=Vpp2Vcc
ProgramDelay=60
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=00800
EEPROMsize=00000100
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=10A0
LIST1 FUSE1 "BOREN" "Always On"=3FFF "RUN MODE/on;SLEEP/off;SBOREN/off"=3EFF "[on/off]=SBOREN"=3DFF "HW/off;SBOREN/off"=3CFF
LIST2 FUSE1 "CP" "Disabled"=3FFF "Enabled"=3FBF
LIST3 FUSE1 "CPD" "Disabled"=3FFF "Enabled"=3F7F
LIST4 FUSE1 "FCMEN" "Enabled"=3FFF "Disabled"=37FF
LIST5 FUSE1 "IESO" "Enabled"=3FFF "Disabled"=3BFF
LIST6 FUSE1 "MCLRE" "Enabled"=3FFF "Disabled"=3FDF
LIST7 FUSE1 "OSC" "ExtRC OSC2=ClkOut"=3FFF "ExtRC OSC2=I/O"=3FFE "IntRC OSC2=ClkOut"=3FFD "IntRC OSC2=I/O"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST8 FUSE1 "PWRTE" "Disabled"=3FFF "Enabled"=3FEF
LIST9 FUSE1 "WDT" "Enabled"=3FFF "Disabled"=3FF7
LIST10 FUSE1 "WURE" "Disabled"=3FFF "Enabled"=2FFF

CHIPname=16F639
INCLUDE=Y
KITSRUS.COM=0pin
EraseMode=2
FlashChip=Y
PowerSequence=Vpp2Vcc
ProgramDelay=60
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=00800
EEPROMsize=00000100
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=Y
ChipID=10A0
LIST1 FUSE1 "BOREN" "Always On"=3FFF "RUN MODE/on;SLEEP/off;SBOREN/off"=3EFF "[on/off]=SBOREN"=3DFF "HW/off;SBOREN/off"=3CFF
LIST2 FUSE1 "CP" "Disabled"=3FFF "Enabled"=3FBF
LIST3 FUSE1 "CPD" "Disabled"=3FFF "Enabled"=3F7F
LIST4 FUSE1 "FCMEN" "Enabled"=3FFF "Disabled"=37FF
LIST5 FUSE1 "IESO" "Enabled"=3FFF "Disabled"=3BFF
LIST6 FUSE1 "MCLRE" "Enabled"=3FFF "Disabled"=3FDF
LIST7 FUSE1 "OSC" "ExtRC OSC2=ClkOut"=3FFF "ExtRC OSC2=I/O"=3FFE "IntRC OSC2=ClkOut"=3FFD "IntRC OSC2=I/O"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST8 FUSE1 "PWRTE" "Disabled"=3FFF "Enabled"=3FEF
LIST9 FUSE1 "WDT" "Enabled"=3FFF "Disabled"=3FF7
LIST10 FUSE1 "WURE" "Disabled"=3FFF "Enabled"=2FFF
"#;

/// Lo que cambió al aplicar las correcciones.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub fixed: usize,
    pub added: usize,
}

pub fn apply(chips: &mut Vec<Chip>) -> Applied {
    let mut done = Applied::default();
    for (name, field) in FIXES {
        let Some(c) = chips.iter_mut().find(|c| c.name.eq_ignore_ascii_case(name)) else { continue };
        let changed = match field {
            Field::ChipId(old, new) if c.chip_id == old => {
                c.chip_id = new;
                true
            }
            Field::ProgramDelay(old, new) if c.program_delay == old => {
                c.program_delay = new;
                true
            }
            Field::CoreType(old, new) if c.core_type.eq_ignore_ascii_case(old) => {
                c.core_type = new.to_string();
                true
            }
            Field::RomSize(old, new) if c.rom_size == old => {
                c.rom_size = new;
                true
            }
            Field::EepromSize(old, new) if c.eeprom_size == old => {
                c.eeprom_size = new;
                true
            }
            _ => false,
        };
        done.fixed += changed as usize;
    }
    for chip in chipdb::parse(NEW_CHIPS) {
        if !chips.iter().any(|c| c.name.eq_ignore_ascii_case(&chip.name)) {
            chips.push(chip);
            done.added += 1;
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(name: &str) -> Chip {
        chipdb::parse(&format!("CHIPname={name}\nCoreType=bit14_B\nChipID=FFFF\nProgramDelay=10\n")).remove(0)
    }

    #[test]
    fn fixes_only_the_old_values() {
        let mut a = chip("18F2420");
        a.chip_id = 0x0C80;
        let mut b = chip("16F628A");
        b.program_delay = 50;
        let mut c = chip("16f54");
        c.core_type = "BIT12_B".into();
        // Editado a mano: no se toca.
        let mut d = chip("18F2520");
        d.chip_id = 0x1234;
        let mut chips = vec![a, b, c, d];
        let done = apply(&mut chips);
        assert_eq!(done.fixed, 3);
        assert_eq!(chips[0].chip_id, 0x1140);
        assert_eq!(chips[1].program_delay, 70);
        assert_eq!(chips[2].core_type, "NewF12B");
        assert_eq!(chips[3].chip_id, 0x1234);
        // Una segunda pasada no cambia nada más.
        assert_eq!(apply(&mut chips), Applied { fixed: 0, added: 0 });
    }

    #[test]
    fn fixes_memory_sizes_checked_against_the_dfp() {
        let mut a = chip("16F677");
        a.rom_size = 0x1000;
        let mut b = chip("18F6520");
        b.eeprom_size = 0x100;
        // Ya corregido a mano o con otro valor: no se toca.
        let mut c = chip("18F8621");
        c.eeprom_size = 0x80;
        let mut chips = vec![a, b, c];
        assert_eq!(apply(&mut chips).fixed, 2);
        assert_eq!(chips[0].rom_size, 0x800);
        assert_eq!(chips[1].eeprom_size, 0x400);
        assert_eq!(chips[2].eeprom_size, 0x80);
    }

    #[test]
    fn adds_missing_chips_without_replacing() {
        let mut chips = vec![chip("12F508")];
        let done = apply(&mut chips);
        assert_eq!(done.added, 4);
        assert_eq!(chips.len(), 5);
        assert_eq!(chips[0].rom_size, 0, "el 12F508 que ya estaba no se reemplaza");
        let c639 = chips.iter().find(|c| c.name == "16F639").unwrap();
        assert_eq!((c639.rom_size, c639.eeprom_size, c639.chip_id), (0x800, 0x100, 0x10A0));
        let c510 = chips.iter().find(|c| c.name == "12F510").unwrap();
        assert_eq!(c510.core_type_code(), 12);
        assert_eq!(c510.lists.len(), 5);
    }

    #[test]
    fn builtin_list_gets_the_new_chips() {
        let mut chips = chipdb::builtin();
        let before = chips.len();
        assert_eq!(apply(&mut chips), Applied { fixed: 0, added: 5 });
        assert_eq!(chips.len(), before + 5);
        assert!(chips.iter().any(|c| c.name == "16F887"));
    }
}

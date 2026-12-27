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
    /// Palabras de configuración «en blanco» (valor viejo → valor nuevo).
    FuseBlank(&'static [u16], &'static [u16]),
    /// Reemplaza (o agrega) la lista de fusibles con ese nombre en esa palabra (FUSEn desde 0) si no
    /// tiene ya las máscaras de `options`.
    SetList(&'static str, usize, &'static [(&'static str, u16)]),
    /// Mueve una lista que está en los bits equivocados: (nombre, FUSEn desde 0, máscara vieja, máscara
    /// nueva, mismo ancho). Cada opción conserva su nombre y su patrón.
    MoveList(&'static str, usize, u16, u16),
    /// Quita una lista que no existe en ese chip: (nombre, FUSEn desde 0).
    RemoveList(&'static str, usize),
}

/// CONFIG1…7 de los PIC18F2221/2321/4221/4321 con el valor «Default/Unprogrammed» de la tabla 24-1 de
/// DS39689F (el DFP de Microchip trae los mismos). La lista tenía todos los bits implementados en 1,
/// lo que deja XINST (juego de instrucciones extendido) y DEBUG activos y FOSC en un modo distinto.
const BLANK_18F_X221: [u16; 7] = [0x0700, 0x1F1F, 0x8300, 0x0085, 0xC003, 0xE003, 0x4003];
const OLD_BLANK_18F_X221: [u16; 7] = [0xCF00, 0x1F1F, 0x8700, 0x00C5, 0xC003, 0xE003, 0x4003];

/// BBSIZ<1:0> (CONFIG4L bits 5:4) según DS39689F, registro 24-5. Sin programar vale 00 (256 palabras).
/// BOREN<1:0> (CONFIG2L bits 2:1), registro 24-2. La lista tenía un solo bit y «Disabled» era 10, que es
/// «solo hardware y apagado en Sleep»; el apagado de verdad es 00.
const BOREN_X221: [(&str, u16); 4] =
    [("Enabled (hardware only)", 0xFFFF), ("Enabled, off in Sleep", 0xFFFD), ("Software controlled", 0xFFFB), ("Disabled", 0xFFF9)];
const BBSIZ_X221: [(&str, u16); 4] = [("256 Words", 0xFFCF), ("512 Words (01)", 0xFFDF), ("512 Words (10)", 0xFFEF), ("512 Words", 0xFFFF)];
const BBSIZ_X321: [(&str, u16); 4] = [("256 Words", 0xFFCF), ("512 Words", 0xFFDF), ("1024 Words (10)", 0xFFEF), ("1024 Words", 0xFFFF)];

/// CONFIG1…7 de los PIC18F2455/2550/4455/4550 con la tabla 25-1 de DS39632E (también es el valor del DFP).
/// MicroBrn los pone en 1: deja FOSC en un modo distinto, activa XINST y pone ICPRT (CONFIG4L bit 5) en 1,
/// que la hoja manda dejar en 0 salvo en el 4455/4550 de 44 pines TQFP. En el 2455/4455 CP3, WRT3 y EBTR3
/// no existen y la hoja manda dejarlos en 1.
const BLANK_18F_X550: [u16; 7] = [0x0500, 0x1F1F, 0x8300, 0x0085, 0xC00F, 0xE00F, 0x400F];
const OLD_BLANK_18F_X550: [u16; 7] = [0xCF3F, 0x1F3F, 0x8700, 0x00E5, 0xC00F, 0xE00F, 0x400F];
const OLD_BLANK_18F_X455: [u16; 7] = [0xCF3F, 0x1F3F, 0x8700, 0x00E5, 0xC007, 0xE007, 0x4007];

/// FOSC<3:0> (CONFIG1H bits 3:0), registro 25-2; los bits «x» quedan en 1. La lista tenía 4 de los 12 modos.
const OSC_X550: [(&str, u16); 12] = [
    ("HS + PLL", 0xFFFF),
    ("HS", 0xFDFF),
    ("INT osc, HS for USB", 0xFBFF),
    ("INT osc, XT for USB", 0xFAFF),
    ("INT osc CLKO RA6, EC for USB", 0xF9FF),
    ("INT osc IO RA6, EC for USB", 0xF8FF),
    ("EC + PLL, CLKO RA6", 0xF7FF),
    ("EC + PLL, IO RA6", 0xF6FF),
    ("EC, CLKO RA6", 0xF5FF),
    ("EC, IO RA6", 0xF4FF),
    ("XT + PLL", 0xF3FF),
    ("XT", 0xF1FF),
];
const IESO: [(&str, u16); 2] = [("Enabled", 0xFFFF), ("Disabled", 0x7FFF)];
const FCMEN: [(&str, u16); 2] = [("Enabled", 0xFFFF), ("Disabled", 0xBFFF)];
const DEBUG_18F: [(&str, u16); 2] = [("Disabled", 0xFFFF), ("Enabled", 0xFF7F)];

/// Correcciones por grupo de chips con la misma hoja de datos.
const GROUPS: &[(&[&str], &[Field])] = &[
    (
        // DS39632E. La lista de MicroBrn tenía OSCSEN (no existe: es de los 18F2x2) y ECCMUX (tampoco; pisaba
        // PBADEN), le faltaban IESO, FCMEN y DEBUG, y VREGEN, BORV y BOREN estaban en los bits equivocados.
        &["18F2455", "18F2550", "18F4455", "18F4550"],
        &[
            Field::RemoveList("OSCSEN", 0),
            Field::RemoveList("ECCMUX", 2),
            Field::SetList("IE Switchover", 0, &IESO),
            Field::SetList("Fail Safe Clock Mon", 0, &FCMEN),
            Field::SetList("Oscillator", 0, &OSC_X550),
            Field::MoveList("VREGEN", 1, 0x0002, 0x0020),
            Field::MoveList("Brownout Voltage", 1, 0x000C, 0x0018),
            Field::SetList("Brownout Detect", 1, &BOREN_X221),
            Field::SetList("Background Debug", 3, &DEBUG_18F),
        ],
    ),
    (&["18F2550", "18F4550"], &[Field::FuseBlank(&OLD_BLANK_18F_X550, &BLANK_18F_X550)]),
    (&["18F2455", "18F4455"], &[Field::FuseBlank(&OLD_BLANK_18F_X455, &BLANK_18F_X550)]),
];

/// (chip, valor viejo → valor nuevo).
const FIXES: [(&str, Field); 45] = [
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
    // 16F882…887: DS41287D (tabla 6-1) pide TPROG1 ≥ 6 ms para la EEPROM de datos y ≥ 3 ms para programa; con 50
    // (≈ 4,9 ms) la EEPROM quedaba corta. 82 (≈ 8,1 ms) es la espera de EEPROM del DFP de Microchip.
    ("16F882", Field::ProgramDelay(50, 82)),
    ("16F883", Field::ProgramDelay(50, 82)),
    ("16F884", Field::ProgramDelay(50, 82)),
    ("16F886", Field::ProgramDelay(50, 82)),
    ("16F887", Field::ProgramDelay(50, 82)),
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
    // PIC18F2221/2321/4221/4321 (DS39689F): valores sin programar y la lista de BBSIZ, que faltaba.
    ("18F2221", Field::FuseBlank(&OLD_BLANK_18F_X221, &BLANK_18F_X221)),
    ("18F2321", Field::FuseBlank(&OLD_BLANK_18F_X221, &BLANK_18F_X221)),
    ("18F4221", Field::FuseBlank(&OLD_BLANK_18F_X221, &BLANK_18F_X221)),
    ("18F4321", Field::FuseBlank(&OLD_BLANK_18F_X221, &BLANK_18F_X221)),
    ("18F2221", Field::SetList("BBSIZ", 3, &BBSIZ_X221)),
    ("18F2321", Field::SetList("BBSIZ", 3, &BBSIZ_X221)),
    ("18F4221", Field::SetList("BBSIZ", 3, &BBSIZ_X321)),
    ("18F4321", Field::SetList("BBSIZ", 3, &BBSIZ_X321)),
    ("18F2221", Field::SetList("Brownout Detect", 1, &BOREN_X221)),
    ("18F2221", Field::MoveList("Brownout Voltage", 1, 0x000C, 0x0018)),
    ("18F2221", Field::MoveList("Watchdog Postscale", 1, 0x0F00, 0x1E00)),
    ("18F2321", Field::SetList("Brownout Detect", 1, &BOREN_X221)),
    ("18F2321", Field::MoveList("Brownout Voltage", 1, 0x000C, 0x0018)),
    ("18F2321", Field::MoveList("Watchdog Postscale", 1, 0x0F00, 0x1E00)),
    ("18F4221", Field::SetList("Brownout Detect", 1, &BOREN_X221)),
    ("18F4221", Field::MoveList("Brownout Voltage", 1, 0x000C, 0x0018)),
    ("18F4221", Field::MoveList("Watchdog Postscale", 1, 0x0F00, 0x1E00)),
    ("18F4321", Field::SetList("Brownout Detect", 1, &BOREN_X221)),
    ("18F4321", Field::MoveList("Brownout Voltage", 1, 0x000C, 0x0018)),
    ("18F4321", Field::MoveList("Watchdog Postscale", 1, 0x0F00, 0x1E00)),
];

/// Chips que la V2 agregó. El 16F639 se corrigió con su hoja de datos: la V2 le daba la ROM y la
/// EEPROM del 12F635 (00400 / 80); tiene las del 16F636.
const NEW_CHIPS: &str = r#"
CHIPname=16F1829
INCLUDE=Y
KITSRUS.COM=20pin
EraseMode=2
FlashChip=Y
PowerSequence=Vpp2Vcc
ProgramDelay=82
ProgramFlag2=1
PanelSizing=0
CoreType=enhanced14
ROMsize=002000
EEPROMsize=00000100
FUSEblank=3FFF 3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=Y
ChipID=27E0
LIST1 FUSE1 "FOSC" "ECH"=3FFF "ECM"=3FFE "ECL"=3FFD "INTOSC"=3FFC "EXTRC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST2 FUSE1 "WDTE" "ON"=3FFF "NSLEEP"=3FF7 "SWDTEN"=3FEF "OFF"=3FE7
LIST3 FUSE1 "PWRTE" "OFF"=3FFF "ON"=3FDF
LIST4 FUSE1 "MCLRE" "ON"=3FFF "OFF"=3FBF
LIST5 FUSE1 "CP" "OFF"=3FFF "ON"=3F7F
LIST6 FUSE1 "CPD" "OFF"=3FFF "ON"=3EFF
LIST7 FUSE1 "BOREN" "ON"=3FFF "NSLEEP"=3DFF "SBODEN"=3BFF "OFF"=39FF
LIST8 FUSE1 "CLKOUTEN" "OFF"=3FFF "ON"=37FF
LIST9 FUSE1 "IESO" "ON"=3FFF "OFF"=2FFF
LIST10 FUSE1 "FCMEN" "ON"=3FFF "OFF"=1FFF
LIST11 FUSE2 "WRT" "OFF"=3FFF "BOOT"=3FFE "HALF"=3FFD "ALL"=3FFC
LIST12 FUSE2 "PLLEN" "ON"=3FFF "OFF"=3EFF
LIST13 FUSE2 "STVREN" "ON"=3FFF "OFF"=3DFF
LIST14 FUSE2 "BORV" "LO"=3FFF "HI"=3BFF
LIST15 FUSE2 "DEBUG" "OFF"=3FFF "ON"=2FFF
LIST16 FUSE2 "LVP" "ON"=3FFF "OFF"=1FFF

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

/// Aplica una corrección a un chip si todavía tiene el valor viejo.
fn apply_field(c: &mut Chip, field: Field) -> bool {
    match field {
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
        Field::FuseBlank(old, new) if c.fuse_blank == old => {
            c.fuse_blank = new.to_vec();
            true
        }
        Field::SetList(name, fuse, options) => {
            let new = chipdb::FuseList {
                fuse,
                name: name.to_string(),
                options: options.iter().map(|(n, v)| chipdb::FuseOption { name: n.to_string(), value: *v }).collect(),
            };
            match c.lists.iter().position(|l| l.fuse == fuse && l.name.eq_ignore_ascii_case(name)) {
                Some(i) if c.lists[i].mask() == new.mask() => false,
                Some(i) => {
                    c.lists[i] = new;
                    true
                }
                None => {
                    c.lists.push(new);
                    true
                }
            }
        }
        Field::RemoveList(name, fuse) => {
            let before = c.lists.len();
            c.lists.retain(|l| !(l.fuse == fuse && l.name.eq_ignore_ascii_case(name)));
            c.lists.len() != before
        }
        Field::MoveList(name, fuse, from, to) => {
            match c.lists.iter_mut().find(|l| l.fuse == fuse && l.name.eq_ignore_ascii_case(name) && l.mask() == from) {
                Some(l) => {
                    let (a, b) = (from.trailing_zeros(), to.trailing_zeros());
                    for o in l.options.iter_mut() {
                        let pattern = (o.value & from) >> a;
                        // Los bits viejos vuelven a 1 (en blanco) y el patrón se pone en los nuevos.
                        o.value = ((o.value | from | to) & !to) | (pattern << b);
                    }
                    true
                }
                None => false,
            }
        }
        _ => false,
    }
}

pub fn apply(chips: &mut Vec<Chip>) -> Applied {
    let mut done = Applied::default();
    for (name, field) in FIXES {
        let Some(c) = chips.iter_mut().find(|c| c.name.eq_ignore_ascii_case(name)) else { continue };
        done.fixed += apply_field(c, field) as usize;
    }
    for (name, old, new) in crate::chip_blanks::BLANKS_18F {
        let Some(c) = chips.iter_mut().find(|c| c.name.eq_ignore_ascii_case(name)) else { continue };
        done.fixed += apply_field(c, Field::FuseBlank(old, new)) as usize;
    }
    for (names, fields) in GROUPS {
        for name in *names {
            let Some(c) = chips.iter_mut().find(|c| c.name.eq_ignore_ascii_case(name)) else { continue };
            for field in *fields {
                done.fixed += apply_field(c, *field) as usize;
            }
        }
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
    fn fixes_the_x221_family_with_the_datasheet_values() {
        let mut a = chip("18F2221");
        a.fuse_blank = OLD_BLANK_18F_X221.to_vec();
        // Las listas de MicroBrn: BBSIZ, BORV y WDTPS en los bits de al lado, y BOREN de un solo bit.
        let opt = |n: &str, v: u16| chipdb::FuseOption { name: n.into(), value: v };
        let list = |name: &str, fuse: usize, o: Vec<chipdb::FuseOption>| chipdb::FuseList { fuse, name: name.into(), options: o };
        a.lists = vec![
            list("BBSIZ", 3, vec![opt("512 words", 0xFFFF), opt("256 words", 0xFCFF)]),
            list("Brownout Voltage", 1, vec![opt("2.0V", 0xFFFF), opt("2.7V", 0xFFFB), opt("4.2V", 0xFFF7), opt("4.5V", 0xFFF3)]),
            list("Brownout Detect", 1, vec![opt("Enabled", 0xFFFF), opt("Disabled", 0xFFFD)]),
            list("Watchdog Postscale", 1, vec![opt("1:32768", 0xFFFF), opt("1:16384", 0xFEFF), opt("1:1", 0xF0FF)]),
        ];
        let mut b = chip("18F4321");
        b.fuse_blank = OLD_BLANK_18F_X221.to_vec();
        // Editado a mano: el blanco no se toca, pero BBSIZ sí se agrega.
        let mut c = chip("18F2321");
        c.fuse_blank = vec![0x1234];
        let mut chips = vec![a, b, c];
        assert_eq!(apply(&mut chips).fixed, 10);
        assert_eq!(chips[0].fuse_blank, BLANK_18F_X221);
        assert_eq!(chips[2].fuse_blank, [0x1234]);
        // CONFIG4L sin programar = 0x85: DEBUG y LVP y STVREN en 1, XINST y BBSIZ en 0.
        assert_eq!(chips[0].fuse_blank[3], 0x0085);
        let bb = |i: usize| chips[i].lists.iter().find(|l| l.name == "BBSIZ").unwrap();
        assert_eq!((bb(0).fuse, bb(0).mask()), (3, 0x0030));
        assert_eq!(bb(0).options.len(), 4);
        // En el 18F4321 el valor 1x son 1024 palabras; en el 18F2321 todo salvo 00 son 512.
        assert!(bb(1).options.iter().any(|o| o.name == "1024 Words" && o.value == 0xFFFF));
        assert!(bb(2).options.iter().all(|o| !o.name.contains("1024")));
        // BORV pasa a los bits 4:3 y WDTPS a los 12:9, con su nombre y su patrón; BOREN usa 2 bits.
        let l = |i: usize, n: &str| chips[i].lists.iter().find(|l| l.name == n).unwrap().clone();
        let borv = l(0, "Brownout Voltage");
        assert_eq!(borv.mask(), 0x0018);
        assert_eq!(borv.options.iter().map(|o| o.value).collect::<Vec<_>>(), [0xFFFF, 0xFFF7, 0xFFEF, 0xFFE7]);
        let wdt = l(0, "Watchdog Postscale");
        assert_eq!(wdt.mask(), 0x1E00);
        assert_eq!(wdt.options.iter().map(|o| o.value).collect::<Vec<_>>(), [0xFFFF, 0xFDFF, 0xE1FF]);
        assert_eq!(l(0, "Brownout Detect").mask(), 0x0006);
        // Una segunda pasada no cambia nada ni duplica listas.
        assert_eq!(apply(&mut chips), Applied { fixed: 0, added: 0 });
        assert_eq!(chips[0].lists.iter().filter(|l| l.name == "BBSIZ").count(), 1);
    }

    #[test]
    fn fixes_the_x550_family_with_the_datasheet_values() {
        let opt = |n: &str, v: u16| chipdb::FuseOption { name: n.into(), value: v };
        let list = |name: &str, fuse: usize, o: Vec<chipdb::FuseOption>| chipdb::FuseList { fuse, name: name.into(), options: o };
        let mut a = chip("18F2550");
        a.fuse_blank = OLD_BLANK_18F_X550.to_vec();
        a.lists = vec![
            list("OSCSEN", 0, vec![opt("Disabled", 0xFFFF), opt("Enabled", 0xDFFF)]),
            list("Oscillator", 0, vec![opt("HS + PLL", 0xFFFF), opt("HS", 0xFCFF)]),
            list("VREGEN", 1, vec![opt("Enabled", 0xFFFF), opt("Disabled", 0xFFFD)]),
            list("Brownout Voltage", 1, vec![opt("2.0V", 0xFFFF), opt("4.5V", 0xFFF3)]),
            list("PBADEN", 2, vec![opt("Analog", 0xFFFF), opt("Digital", 0xFDFF)]),
            list("ECCMUX", 2, vec![opt("A", 0xFFFF), opt("B", 0xFDFF)]),
        ];
        let mut b = chip("18F4455");
        b.fuse_blank = OLD_BLANK_18F_X455.to_vec();
        let mut chips = vec![a, b];
        apply(&mut chips);
        assert_eq!(chips[0].fuse_blank, BLANK_18F_X550);
        assert_eq!(chips[1].fuse_blank, BLANK_18F_X550, "el 4455 deja CP3, WRT3 y EBTR3 en 1");
        // CONFIG4L sin programar = 0x85: XINST, ICPRT y BBSIZ en 0.
        assert_eq!(chips[0].fuse_blank[3] & 0x60, 0);
        let find = |n: &str| chips[0].lists.iter().find(|l| l.name == n);
        assert!(find("OSCSEN").is_none() && find("ECCMUX").is_none());
        assert!(find("PBADEN").is_some(), "lo que sí existe se queda");
        assert_eq!(find("Oscillator").unwrap().options.len(), 12);
        assert_eq!(find("Oscillator").unwrap().mask(), 0x0F00);
        assert_eq!(find("VREGEN").unwrap().options[1].value, 0xFFDF, "VREGEN es el bit 5 de CONFIG2L");
        assert_eq!(find("Brownout Voltage").unwrap().mask(), 0x0018);
        assert_eq!(find("IE Switchover").unwrap().mask(), 0x8000);
        assert_eq!(find("Fail Safe Clock Mon").unwrap().mask(), 0x4000);
        assert_eq!(find("Background Debug").unwrap().mask(), 0x0080);
        assert_eq!(find("Brownout Detect").unwrap().mask(), 0x0006);
        let again = apply(&mut chips);
        assert_eq!(again, Applied { fixed: 0, added: 0 });
    }

    #[test]
    fn the_generated_blank_table_is_consistent() {
        use crate::chip_blanks::BLANKS_18F;
        assert!(BLANKS_18F.len() > 10);
        for (name, old, new) in BLANKS_18F {
            assert_eq!(old.len(), new.len(), "{name}");
            assert_ne!(old, new, "{name}");
        }
        // Solo cambia lo que todavía tiene el valor de MicroBrn.
        let (name, old, new) = BLANKS_18F[0];
        let mut a = chip(name);
        a.fuse_blank = old.to_vec();
        let mut b = chip(BLANKS_18F[1].0);
        b.fuse_blank = vec![0x1234];
        let mut chips = vec![a, b];
        assert_eq!(apply(&mut chips).fixed, 1);
        assert_eq!(chips[0].fuse_blank, new);
        assert_eq!(chips[1].fuse_blank, [0x1234]);
    }

    #[test]
    fn raises_the_16f88x_delay_above_the_eeprom_minimum() {
        let mut a = chip("16F887");
        a.program_delay = 50;
        let mut b = chip("16F886");
        b.program_delay = 60;
        let mut chips = vec![a, b];
        assert_eq!(apply(&mut chips).fixed, 1);
        assert_eq!(chips[0].program_delay, 82);
        // 82 × 98,7 µs ≈ 8,1 ms: por encima de los 6 ms de TPROG1 para la EEPROM de datos.
        assert!(chips[0].program_delay as f32 * 0.0987 > 6.0);
        assert_eq!(chips[1].program_delay, 60, "uno ya cambiado a mano no se toca");
    }

    #[test]
    fn adds_missing_chips_without_replacing() {
        let mut chips = vec![chip("12F508")];
        let done = apply(&mut chips);
        assert_eq!(done.added, 5);
        assert_eq!(chips.len(), 6);
        assert_eq!(chips[0].rom_size, 0, "el 12F508 que ya estaba no se reemplaza");
        let c639 = chips.iter().find(|c| c.name == "16F639").unwrap();
        assert_eq!((c639.rom_size, c639.eeprom_size, c639.chip_id), (0x800, 0x100, 0x10A0));
        let c510 = chips.iter().find(|c| c.name == "12F510").unwrap();
        assert_eq!(c510.core_type_code(), 12);
        assert_eq!(c510.lists.len(), 5);
    }

    #[test]
    fn lvp_follows_the_configuration() {
        let c = chipdb::parse(NEW_CHIPS).into_iter().find(|c| c.name == "16F1829").unwrap();
        assert!(c.lvp_enabled(&[0x3FFF, 0x3FFF]), "en blanco viene activado");
        assert!(!c.lvp_enabled(&[0x0F84, 0x1EFF]), "como el chip leído, con LVP desactivado");
        assert!(!chip("12F508").lvp_enabled(&[0x3FFF]), "sin fusible LVP");
    }

    #[test]
    fn builtin_list_gets_the_new_chips() {
        let mut chips = chipdb::builtin();
        let before = chips.len();
        // Los cinco 16F88x de la lista incluida suben su ProgramDelay a 82.
        assert_eq!(apply(&mut chips), Applied { fixed: 5, added: 6 });
        assert_eq!(chips.len(), before + 6);
        assert!(chips.iter().any(|c| c.name == "16F887"));
    }
}

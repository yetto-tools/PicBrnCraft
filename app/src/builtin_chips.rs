//! Lista mínima de chips (familia 16F88x y algunos comunes) escrita a partir de
//! las hojas de datos, para que el programa funcione aunque no encuentre el
//! archivo chipdata.cid del K150. Con el archivo cargado se usan sus 159 chips.

pub const TEXT: &str = r#"
CHIPname=16F887
INCLUDE=Y
KITSRUS.COM=40pin
EraseMode=2
FlashChip=Y
PowerSequence=VccVpp1
ProgramDelay=50
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=002000
EEPROMsize=00000100
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=2080
LIST1 FUSE1 "Oscilador" "EXTRC_CLKOUT"=3FFF "EXTRC_IO"=3FFE "INTRC_CLKOUT"=3FFD "INTRC_IO"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST2 FUSE1 "WDT" "Activado"=3FFF "Desactivado"=3FF7
LIST3 FUSE1 "PWRTE" "Desactivado"=3FFF "Activado"=3FEF
LIST4 FUSE1 "MCLRE" "Activado"=3FFF "Desactivado"=3FDF
LIST5 FUSE1 "Protección código" "Desactivada"=3FFF "Activada"=3FBF
LIST6 FUSE1 "Protección EEPROM" "Desactivada"=3FFF "Activada"=3F7F
LIST7 FUSE1 "BOR" "Activo"=3FFF "Solo en marcha"=3EFF "Por SBOREN"=3DFF "Apagado"=3CFF
LIST8 FUSE1 "IESO" "Activado"=3FFF "Desactivado"=3BFF
LIST9 FUSE1 "FCMEN" "Activado"=3FFF "Desactivado"=37FF
LIST10 FUSE1 "LVP" "Activado"=3FFF "Desactivado"=2FFF
LIST11 FUSE1 "DEBUG" "Desactivado"=3FFF "Activado"=1FFF

CHIPname=16F886
INCLUDE=Y
KITSRUS.COM=28Npin
EraseMode=2
FlashChip=Y
PowerSequence=VccVpp1
ProgramDelay=50
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=002000
EEPROMsize=00000100
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=2060
LIST1 FUSE1 "Oscilador" "EXTRC_CLKOUT"=3FFF "EXTRC_IO"=3FFE "INTRC_CLKOUT"=3FFD "INTRC_IO"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST2 FUSE1 "WDT" "Activado"=3FFF "Desactivado"=3FF7
LIST3 FUSE1 "PWRTE" "Desactivado"=3FFF "Activado"=3FEF
LIST4 FUSE1 "MCLRE" "Activado"=3FFF "Desactivado"=3FDF
LIST5 FUSE1 "Protección código" "Desactivada"=3FFF "Activada"=3FBF
LIST6 FUSE1 "Protección EEPROM" "Desactivada"=3FFF "Activada"=3F7F
LIST7 FUSE1 "BOR" "Activo"=3FFF "Solo en marcha"=3EFF "Por SBOREN"=3DFF "Apagado"=3CFF
LIST8 FUSE1 "LVP" "Activado"=3FFF "Desactivado"=2FFF

CHIPname=16F884
INCLUDE=Y
KITSRUS.COM=40pin
EraseMode=2
FlashChip=Y
PowerSequence=VccVpp1
ProgramDelay=50
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=001000
EEPROMsize=00000100
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=2040
LIST1 FUSE1 "Oscilador" "EXTRC_CLKOUT"=3FFF "EXTRC_IO"=3FFE "INTRC_CLKOUT"=3FFD "INTRC_IO"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST2 FUSE1 "WDT" "Activado"=3FFF "Desactivado"=3FF7
LIST3 FUSE1 "MCLRE" "Activado"=3FFF "Desactivado"=3FDF
LIST4 FUSE1 "LVP" "Activado"=3FFF "Desactivado"=2FFF

CHIPname=16F883
INCLUDE=Y
KITSRUS.COM=28Npin
EraseMode=2
FlashChip=Y
PowerSequence=VccVpp1
ProgramDelay=50
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=001000
EEPROMsize=00000100
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=2020
LIST1 FUSE1 "Oscilador" "EXTRC_CLKOUT"=3FFF "EXTRC_IO"=3FFE "INTRC_CLKOUT"=3FFD "INTRC_IO"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST2 FUSE1 "WDT" "Activado"=3FFF "Desactivado"=3FF7
LIST3 FUSE1 "MCLRE" "Activado"=3FFF "Desactivado"=3FDF
LIST4 FUSE1 "LVP" "Activado"=3FFF "Desactivado"=2FFF

CHIPname=16F882
INCLUDE=Y
KITSRUS.COM=28Npin
EraseMode=2
FlashChip=Y
PowerSequence=VccVpp1
ProgramDelay=50
ProgramFlag2=1
PanelSizing=0
CoreType=bit14_B
ROMsize=000800
EEPROMsize=00000080
FUSEblank=3FFF
CPwarn=N
CALword=N
BandGap=N
ICSPonly=N
ChipID=2000
LIST1 FUSE1 "Oscilador" "EXTRC_CLKOUT"=3FFF "EXTRC_IO"=3FFE "INTRC_CLKOUT"=3FFD "INTRC_IO"=3FFC "EC"=3FFB "HS"=3FFA "XT"=3FF9 "LP"=3FF8
LIST2 FUSE1 "WDT" "Activado"=3FFF "Desactivado"=3FF7
LIST3 FUSE1 "MCLRE" "Activado"=3FFF "Desactivado"=3FDF
LIST4 FUSE1 "LVP" "Activado"=3FFF "Desactivado"=2FFF
"#;

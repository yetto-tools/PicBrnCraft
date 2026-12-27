//! Tabla de bits de configuración de un chip, como la de MPLAB: registro, campo, categoría y ajustes. Sale del paquete
//! DFP de Microchip (cada chip trae los suyos); sin paquete, de las listas de fusibles de la lista de chips.

use crate::chipdb::{Chip, CoreFamily};
use crate::dfp::Device;

#[derive(Debug, PartialEq)]
pub struct Choice {
    /// Nombre corto («ON», «EXTRC»).
    pub name: String,
    /// Frase que describe el ajuste («WDT enabled»); vacía si no se conoce.
    pub setting: String,
    pub mask: u16,
    pub value: u16,
}

#[derive(Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub category: String,
    pub choices: Vec<Choice>,
}

impl Field {
    pub fn selected(&self, word: u16) -> Option<usize> {
        self.choices.iter().position(|c| word & c.mask == c.value)
    }

    /// La palabra con este campo puesto en esa opción; los demás bits no cambian.
    pub fn apply(&self, word: u16, choice: usize) -> u16 {
        let c = &self.choices[choice];
        (word & !c.mask) | c.value
    }
}

#[derive(Debug)]
pub struct Word {
    /// Posición en `Image::fuses`.
    pub index: usize,
    pub address: u32,
    pub name: String,
    pub fields: Vec<Field>,
}

pub fn from_dfp(d: &Device) -> Vec<Word> {
    let wide = d.family() == CoreFamily::Bit16;
    let Some(base) = d.cfg.first().map(|c| c.addr & !1) else { return vec![] };
    let mut words: Vec<Word> = Vec::new();
    for (i, register) in d.cfg.iter().enumerate() {
        // En los 18F dos bytes (L y H) forman una palabra de 16 bits.
        let (index, high) = if wide { (((register.addr - base) / 2) as usize, register.addr & 1 == 1) } else { (i, false) };
        let fields = register.fields.iter().filter(|f| !f.name.to_ascii_uppercase().starts_with("RES")).filter_map(|f| {
            let shift = f.shift + if high { 8 } else { 0 };
            let mut choices: Vec<Choice> = Vec::new();
            for ((name, m, v), setting) in f.options.iter().zip(&f.option_desc) {
                let mask = (*m << shift) as u16;
                let value = (*v << shift) as u16 & mask;
                if !choices.iter().any(|c| c.mask == mask && c.value == value) {
                    let name = if name.is_empty() { format!("0x{v:X}") } else { name.clone() };
                    choices.push(Choice { name, setting: setting.clone(), mask, value });
                }
            }
            (choices.len() >= 2).then(|| Field { name: f.name.clone(), category: f.desc.clone(), choices })
        });
        let fields: Vec<Field> = fields.collect();
        match words.iter_mut().find(|w| w.index == index) {
            Some(word) => {
                word.name = format!("{} / {}", word.name, register.name);
                word.fields.extend(fields);
            }
            None => words.push(Word { index, address: register.addr, name: register.name.clone(), fields }),
        }
    }
    words
}

pub fn from_lists(chip: &Chip) -> Vec<Word> {
    let (base, step) = match chip.family() {
        CoreFamily::Bit16 => (0x300000, 2),
        CoreFamily::Bit14 => (crate::hexfile::config_address(chip), 1),
        CoreFamily::Bit12 => (0xFFF, 1),
    };
    let mut words: Vec<Word> = Vec::new();
    for list in &chip.lists {
        let mask = list.mask();
        let choices = list.options.iter().map(|o| {
            let setting = crate::fusehelp::option_meaning(&list.name, &o.name).unwrap_or_default().to_string();
            Choice { name: o.name.clone(), setting, mask, value: o.value & mask }
        });
        let field = Field { name: list.name.clone(), category: String::new(), choices: choices.collect() };
        match words.iter_mut().find(|w| w.index == list.fuse) {
            Some(word) => word.fields.push(field),
            None => {
                let address = base + list.fuse as u32 * step;
                words.push(Word { index: list.fuse, address, name: format!("CONFIG{}", list.fuse + 1), fields: vec![field] });
            }
        }
    }
    words.sort_by_key(|w| w.index);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<edc:PIC xmlns:edc="http://crownking/edc" edc:name="PIC16F999" edc:arch="16xxxx">
      <edc:ProgramSpace><edc:ConfigFuseSector>
        <edc:DCRDef edc:cname="CONFIG" edc:default="0x3fff" edc:impl="0x3fff" edc:_addr="0x2007">
          <edc:DCRModeList><edc:DCRMode edc:id="DS.0">
            <edc:DCRFieldDef edc:cname="FOSC" edc:desc="Oscillator Selection bits" edc:nzwidth="0x2">
              <edc:DCRFieldSemantic edc:cname="EXTRC" edc:desc="RC oscillator" edc:when="(field &amp; 0x3) == 0x3"/>
              <edc:DCRFieldSemantic edc:cname="HS" edc:desc="HS oscillator" edc:when="(field &amp; 0x3) == 0x2"/>
            </edc:DCRFieldDef>
            <edc:DCRFieldDef edc:cname="WDTE" edc:desc="Watchdog Timer Enable bit" edc:nzwidth="0x1">
              <edc:DCRFieldSemantic edc:cname="ON" edc:desc="WDT enabled" edc:when="(field &amp; 0x1) == 0x1"/>
              <edc:DCRFieldSemantic edc:cname="OFF" edc:desc="WDT disabled" edc:when="(field &amp; 0x1) == 0x0"/>
            </edc:DCRFieldDef>
          </edc:DCRMode></edc:DCRModeList>
        </edc:DCRDef>
      </edc:ConfigFuseSector></edc:ProgramSpace>
    </edc:PIC>"#;

    #[test]
    fn the_table_comes_from_the_pack() {
        let words = from_dfp(&crate::dfp::parse_pic(XML).unwrap());
        assert_eq!((words[0].address, words[0].name.as_str()), (0x2007, "CONFIG"));
        let wdt = &words[0].fields[1];
        assert_eq!((wdt.category.as_str(), wdt.choices[1].setting.as_str()), ("Watchdog Timer Enable bit", "WDT disabled"));
        assert_eq!(wdt.selected(0x3FFF), Some(0));
        // Solo cambia el bit del watchdog.
        assert_eq!(wdt.apply(0x3FFF, 1), 0x3FFB);
    }
}

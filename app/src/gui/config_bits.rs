//! Pestaña Configuración: los bits de configuración en una tabla como la de MPLAB (campo, opción, categoría y ajuste),
//! con lo que dice el DFP de cada chip. Elegir un ajuste solo cambia la memoria; el PIC cambia al grabar.

use super::*;
use crate::chipdb::Chip;
use crate::configbits::{self, Field, Word};

/// Tabla del chip elegido; `official` dice si salió del paquete de Microchip.
pub(super) struct ConfigTable {
    chip: String,
    words: std::rc::Rc<Vec<Word>>,
    official: bool,
}

enum Action {
    Set(usize, u16),
    AllFromHex,
    Defaults,
    Copy(String),
    Info(usize),
    Edit,
}

const CAMPO: f32 = 84.0;
const OPCION: f32 = 118.0;

impl App {
    /// Fusibles que trae el HEX cargado, traducidos para este chip; `None` sin archivo o si no los incluye.
    pub(super) fn hex_fuses(&self, chip: &Chip) -> Option<Vec<u16>> {
        let (image, report) = crate::hexfile::image_from_map(chip, self.file_map.as_ref()?);
        report.fuses_found.then_some(image.fuses)
    }

    fn config_table(&mut self, chip: &Chip) -> (std::rc::Rc<Vec<Word>>, bool) {
        if self.config_table.as_ref().is_none_or(|t| t.chip != chip.name) {
            let official = crate::pk3_device::find_pack(&chip.name)
                .and_then(|path| crate::dfp::Source::open(&path).ok()?.device(&chip.name).ok())
                .map(|d| configbits::from_dfp(&d))
                .filter(|words| !words.is_empty());
            let found = official.is_some();
            let words = std::rc::Rc::new(official.unwrap_or_else(|| configbits::from_lists(chip)));
            self.config_table = Some(ConfigTable { chip: chip.name.clone(), words, official: found });
        }
        let table = self.config_table.as_ref().expect("recién creada");
        (table.words.clone(), table.official)
    }

    pub(super) fn config_bits(&mut self, ui: &mut egui::Ui, chip: &Chip) {
        let (words, official) = self.config_table(chip);
        let mut hex = self.hex_fuses(chip);
        // Con el PICkit 3, la CONFIG2 de los 16F88x cuenta como una palabra más.
        if self.config2_writable(chip) {
            if let (Some(h), Some(map)) = (&mut hex, &self.file_map) {
                h.push(crate::hexfile::image_from_map(chip, map).0.config2.unwrap_or(0x3FFF));
            }
        }
        let mut action = None;
        self.config_header(ui, chip, &hex, official, &mut action);
        for word in words.iter() {
            ui.add_space(8.0);
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0_f32, Color32::from_gray(205)))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| self.config_word(ui, chip, word, &hex, &mut action));
        }
        match action {
            Some(Action::Set(index, value)) => {
                match self.image.fuses.get_mut(index) {
                    Some(word) => *word = value,
                    None => self.image.config2 = Some(value),
                }
                self.sync_fuse_text();
            }
            Some(Action::AllFromHex) => {
                if let Some(mut hex) = hex {
                    if self.config2_writable(chip) {
                        self.image.config2 = hex.pop();
                    }
                    self.image.fuses = hex;
                    self.sync_fuse_text();
                }
            }
            Some(Action::Defaults) => {
                self.image.fuses = chip.blank_fuses().into_iter().collect();
                if self.config2_writable(chip) {
                    self.image.config2 = None;
                }
                self.sync_fuse_text();
            }
            Some(Action::Copy(text)) => ui.ctx().copy_text(text),
            Some(Action::Info(list)) => self.fuse_info = Some(list),
            Some(Action::Edit) => {
                self.sync_fuse_text();
                self.show_fuses = true;
            }
            None => {}
        }
    }

    fn config_header(&mut self, ui: &mut egui::Ui, chip: &Chip, hex: &Option<Vec<u16>>, official: bool, action: &mut Option<Action>) {
        let mut current = self.image.fuses.clone();
        if self.config2_writable(chip) {
            current.push(self.image.config2.unwrap_or(0x3FFF));
        }
        ui.horizontal_wrapped(|ui| {
            let (state, color) = match hex {
                Some(h) if *h == current => (t!("Fusibles: los del archivo HEX", "Fuses: those in the HEX file"), OKGREEN),
                Some(_) => (t!("Fusibles: modificados respecto al HEX", "Fuses: changed from the HEX file"), EDITED),
                None if self.file_map.is_some() => (t!("El HEX no trae fusibles", "The HEX file has no fuses"), GRAY),
                None => (t!("Sin archivo HEX cargado", "No HEX file loaded"), GRAY),
            };
            ui.label(RichText::new(state).strong().color(color));
            let differs = hex.as_ref().is_some_and(|h| *h != current);
            if ui.add_enabled(differs, egui::Button::new(t!("Usar los del HEX", "Use the HEX ones"))).clicked() {
                *action = Some(Action::AllFromHex);
            }
            let hint = t!("Los valores de un chip recién borrado", "The values of a freshly erased chip");
            if ui.button(t!("Valores de fábrica", "Factory values")).on_hover_text(hint).clicked() {
                *action = Some(Action::Defaults);
            }
        });
        if official {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let note = t!(
                "Descripciones básicas: faltan las de Microchip para este chip.",
                "Basic descriptions: Microchip's are missing for this chip."
            );
            ui.label(RichText::new(note).size(12.0).color(GRAY));
            let missing = crate::pk3_device::find_pack(&chip.name).is_none();
            let label = t!("Descargar datos del chip", "Download chip data");
            if missing && ui.add_enabled(self.busy.is_none(), egui::Button::new(label).small()).clicked() {
                self.download_pack(ui.ctx());
            }
        });
    }

    fn config_word(&mut self, ui: &mut egui::Ui, chip: &Chip, word: &Word, hex: &Option<Vec<u16>>, action: &mut Option<Action>) {
        ui.set_width(ui.available_width().min(1100.0));
        // La palabra que la placa no graba (CONFIG2 de los 16F88x) solo se muestra; el PICkit 3 sí la graba.
        let writable = word.index < self.image.fuses.len() || self.config2_writable(chip);
        let value = self.image.fuses.get(word.index).copied().or(self.image.config2).unwrap_or(0x3FFF);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&word.name).strong().color(NAVY));
            ui.label(RichText::new(format!("0x{:04X}", word.address)).monospace().size(12.0).color(GRAY));
            if !writable {
                ui.label(RichText::new(t!("solo informativa", "read only")).size(12.0).color(EDITED));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{value:04X}")).monospace().size(16.0).strong().color(NAVY));
            });
        });
        let wide = ui.available_width() >= 600.0;
        // El resto del ancho se reparte entre categoría y ajuste.
        let rest = (ui.available_width() - CAMPO - OPCION - 24.0).max(200.0);
        let (category_w, setting_w) = if wide { (rest * 0.46, rest * 0.54) } else { (rest, ui.available_width() - 16.0) };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let head = |ui: &mut egui::Ui, w: f32, text: &str| {
                cell(ui, w, |ui| {
                    ui.label(RichText::new(text).size(11.0).color(GRAY));
                });
            };
            head(ui, CAMPO, t!("Campo", "Field"));
            head(ui, OPCION, t!("Opción", "Option"));
            head(ui, category_w, t!("Categoría", "Category"));
            if wide {
                head(ui, setting_w, t!("Ajuste", "Setting"));
            }
        });
        let original = hex.as_ref().and_then(|h| h.get(word.index)).copied();
        for (row, field) in word.fields.iter().enumerate() {
            let fill = if row % 2 == 0 { Color32::from_rgb(0xF4, 0xF5, 0xF8) } else { Color32::WHITE };
            egui::Frame::new().fill(fill).corner_radius(3.0).inner_margin(egui::Margin::symmetric(0, 3)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let menu = |ui: &mut egui::Ui, action: &mut Option<Action>| config_menu(ui, chip, word, field, value, action);
                let selected = field.selected(value);
                let from_hex = original.and_then(|w| field.selected(w));
                let name = |i: usize| crate::i18n::label(&field.choices[i].name).into_owned();
                let line = |ui: &mut egui::Ui, action: &mut Option<Action>| {
                    let help = crate::fusehelp::for_list(&field.name);
                    cell(ui, CAMPO, |ui| {
                        ui.add_space(6.0);
                        let text = RichText::new(&field.name).monospace().strong().color(DARK);
                        let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                        let r = r.on_hover_text(crate::fusehelp::tooltip(&field.name));
                        r.context_menu(|ui| menu(ui, action));
                    });
                    cell(ui, OPCION, |ui| {
                        let text = selected.map_or_else(|| "?".to_string(), name);
                        ui.label(RichText::new(&text).monospace().strong().color(NAVY));
                        let option = selected.map_or("", |i| field.choices[i].name.as_str());
                        if let Some(w) = crate::fusehelp::option_warning(&field.name, option) {
                            ui.label(RichText::new("⚠").color(EDITED)).on_hover_text(w);
                        }
                    });
                    cell(ui, category_w, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let title = help.as_ref().map(|h| h.title.to_string());
                            let top = title.clone().unwrap_or_else(|| field.category.clone());
                            ui.add(egui::Label::new(RichText::new(top).color(DARK)).truncate()).context_menu(|ui| menu(ui, action));
                            if title.is_some() && !field.category.is_empty() {
                                ui.add(egui::Label::new(RichText::new(&field.category).size(11.0).color(GRAY)).truncate());
                            }
                        });
                    });
                };
                let setting = |ui: &mut egui::Ui, action: &mut Option<Action>| {
                    let describe = |i: usize| {
                        let c = &field.choices[i];
                        if c.setting.is_empty() {
                            name(i)
                        } else {
                            c.setting.clone()
                        }
                    };
                    // Cambiado respecto al archivo: un clic lo devuelve.
                    let back = from_hex.filter(|o| writable && selected != Some(*o));
                    let width = setting_w - if back.is_some() { 96.0 } else { 0.0 };
                    ui.add_enabled_ui(writable, |ui| {
                        let text = selected.map_or_else(|| t!("(valor no listado)", "(value not listed)").to_string(), describe);
                        let combo = egui::ComboBox::from_id_salt((word.index, &field.name)).width(width - 12.0).truncate();
                        let response = combo
                            .selected_text(text.clone())
                            .show_ui(ui, |ui| {
                                for i in 0..field.choices.len() {
                                    let c = &field.choices[i];
                                    let mut item = if c.setting.is_empty() { name(i) } else { format!("{}  —  {}", name(i), c.setting) };
                                    if from_hex == Some(i) {
                                        item.push_str("   · HEX");
                                    }
                                    if ui.selectable_label(selected == Some(i), item).clicked() {
                                        *action = Some(Action::Set(word.index, field.apply(value, i)));
                                    }
                                }
                            })
                            .response;
                        response.on_hover_text(text).context_menu(|ui| menu(ui, action));
                    });
                    if let Some(o) = back {
                        let text = RichText::new(format!("↺ HEX: {}", name(o))).size(12.0).color(EDITED);
                        if ui.add(egui::Button::new(text).small()).clicked() {
                            *action = Some(Action::Set(word.index, field.apply(value, o)));
                        }
                    }
                };
                if wide {
                    ui.horizontal(|ui| {
                        line(ui, action);
                        setting(ui, action);
                    });
                } else {
                    ui.horizontal(|ui| line(ui, action));
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        setting(ui, action);
                    });
                }
            });
        }
    }
}

/// Celda de ancho fijo, para que las columnas queden alineadas.
fn cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(egui::vec2(width, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn config_menu(ui: &mut egui::Ui, chip: &Chip, word: &Word, field: &Field, value: u16, action: &mut Option<Action>) {
    ui.set_min_width(230.0);
    let line = |f: &Field| {
        let option = f.selected(value).map_or("?", |i| f.choices[i].name.as_str());
        format!("{} {} = {option}", word.name, f.name)
    };
    let mut item = |ui: &mut egui::Ui, text: &str, chosen: Action| {
        if ui.button(text).clicked() {
            *action = Some(chosen);
            ui.close_menu();
        }
    };
    if let Some(list) = chip.lists.iter().position(|l| l.name.eq_ignore_ascii_case(&field.name)) {
        item(ui, t!("Ver toda la información", "Show full information"), Action::Info(list));
    }
    item(ui, t!("Copiar este fusible", "Copy this fuse"), Action::Copy(line(field)));
    let all = word.fields.iter().map(line).collect::<Vec<_>>().join("\n");
    item(ui, t!("Copiar toda la palabra", "Copy the whole word"), Action::Copy(all));
    item(ui, t!("Editar fusibles...", "Edit fuses..."), Action::Edit);
}

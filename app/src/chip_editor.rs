//! Ventana para añadir o corregir chips que la lista base no tiene. Lo guardado va a
//! `user_chips.cid` (formato chipdata.cid) y lo ven la ventana, la CLI y VS Code.

use crate::chipdb::{self, Chip, CORE_TYPES, POWER_SEQUENCES, SOCKETS};
use egui::{Color32, RichText};

pub enum Action {
    None,
    /// Guardar este chip (y el nombre que tenía antes, si se renombró).
    Save(Chip, Option<String>),
    /// Borrar el chip propio con este nombre.
    Delete(String),
    Close,
}

pub struct ChipEditor {
    chip: Chip,
    /// Nombre del chip propio que se está editando (para renombrar o borrar).
    original: Option<String>,
    rom: String,
    eeprom: String,
    blank: String,
    chip_id: String,
    lists: String,
    raw: bool,
    message: String,
    /// Se edita un chip de la lista base (también los ocultos): se guarda como versión propia
    /// con el mismo nombre, que reemplaza al de la lista base.
    editing_base: Option<String>,
}

fn hex_u32(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

impl ChipEditor {
    /// Editar una copia de `from` (un chip de la lista o uno propio).
    pub fn new(from: &Chip, as_copy: bool) -> ChipEditor {
        let mut chip = from.clone();
        let original = if from.user && !as_copy { Some(from.name.clone()) } else { None };
        let editing_base = if !from.user && !as_copy { Some(from.name.clone()) } else { None };
        if as_copy {
            chip.name = format!("{}_nuevo", from.name);
        }
        chip.user = true;
        ChipEditor {
            editing_base,
            rom: format!("{:X}", chip.rom_size),
            eeprom: format!("{:X}", chip.eeprom_size),
            blank: chip.fuse_blank.iter().map(|f| format!("{f:04X}")).collect::<Vec<_>>().join(" "),
            chip_id: format!("{:04X}", chip.chip_id),
            lists: chipdb::lists_to_text(&chip.lists),
            chip,
            original,
            raw: false,
            message: String::new(),
        }
    }

    pub fn blank() -> ChipEditor {
        ChipEditor::new(&Chip::empty("16FXXX"), false)
    }

    /// Arma el chip con lo escrito; devuelve el error si algo no se entiende.
    fn build(&self) -> Result<Chip, String> {
        let mut c = self.chip.clone();
        c.name = c.name.trim().to_uppercase();
        if c.name.is_empty() || c.name.contains(char::is_whitespace) {
            return Err("El nombre no puede estar vacío ni tener espacios (ej. 16F1827)".into());
        }
        c.rom_size = hex_u32(&self.rom).ok_or("Tamaño de ROM: escriba un número hexadecimal (ej. 2000)")?;
        if c.rom_size == 0 {
            return Err("El tamaño de ROM no puede ser 0".into());
        }
        c.eeprom_size = hex_u32(&self.eeprom).ok_or("Tamaño de EEPROM: escriba un número hexadecimal (0 si no tiene)")?;
        c.chip_id =
            hex_u32(&self.chip_id).filter(|v| *v <= 0xFFFF).ok_or("ID del chip: 4 dígitos hexadecimales (FFFF si no tiene)")? as u16;
        let blank: Result<Vec<u16>, _> = self.blank.split_whitespace().map(|w| u16::from_str_radix(w, 16)).collect();
        c.fuse_blank = blank.map_err(|_| "Fusibles en blanco: palabras hexadecimales separadas por espacios (ej. 3FFF 3FFF)")?;
        if c.fuse_blank.is_empty() {
            return Err("Fusibles en blanco: al menos una palabra (ej. 3FFF)".into());
        }
        let (lists, bad) = chipdb::lists_from_text(&self.lists);
        if bad > 0 {
            return Err(format!(
                "{bad} línea(s) de fusibles no se entienden. Formato: LIST1 FUSE1 \"WDT\" \"Activado\"=3FFF \"Desactivado\"=3FF7"
            ));
        }
        c.lists = lists;
        c.user = true;
        Ok(c)
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Action {
        let mut action = Action::None;
        let mut open = true;
        let title = match (&self.original, &self.editing_base) {
            (Some(n), _) => format!("Chip propio: {n}"),
            (None, Some(n)) => format!("Editar {n} (se guarda como versión propia)"),
            _ => "Nuevo chip propio".to_string(),
        };
        egui::Window::new(title)
            .id(egui::Id::new("chip_editor"))
            .open(&mut open)
            .default_size([640.0, 600.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Parámetros de grabado del K150 (mismo formato que chipdata.cid). Se guarda en su lista propia; la lista base no se toca.")
                        .size(12.0)
                        .color(Color32::from_gray(90)),
                );
                if let Some(n) = &self.editing_base {
                    ui.label(
                        RichText::new(format!(
                            "Está editando {n} de la lista base{}. Al guardar con el mismo nombre, su versión reemplaza a la original; \
                             para volver a la original, abra el chip y use «Quitar cambios».",
                            if self.chip.include { "" } else { " (oculto, INCLUDE=N)" }
                        ))
                        .size(12.0)
                        .color(Color32::from_rgb(0x24, 0x57, 0xA6)),
                    );
                }
                ui.checkbox(&mut self.raw, "Ver como texto (bloque chipdata.cid)");
                ui.separator();
                // El pie (avisos y botones) tiene que verse también en una ventana baja.
                let body_h = (ctx.screen_rect().height() - 290.0).clamp(150.0, 460.0);
                egui::ScrollArea::vertical().max_height(body_h).show(ui, |ui| {
                    if self.raw {
                        let text = match self.build() {
                            Ok(c) => c.to_cid_block(),
                            Err(e) => format!("; {e}\n{}", self.chip.to_cid_block()),
                        };
                        let mut t = text;
                        ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                        return;
                    }
                    egui::Grid::new("chip_fields").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("Nombre");
                        ui.add(egui::TextEdit::singleline(&mut self.chip.name).desired_width(160.0));
                        ui.end_row();
                        ui.label("Núcleo (CoreType)");
                        combo(ui, "core", &mut self.chip.core_type, &CORE_TYPES);
                        ui.end_row();
                        ui.label("ROM (palabras, hex)");
                        ui.add(egui::TextEdit::singleline(&mut self.rom).desired_width(90.0).font(egui::TextStyle::Monospace));
                        ui.end_row();
                        ui.label("EEPROM (bytes, hex)");
                        ui.add(egui::TextEdit::singleline(&mut self.eeprom).desired_width(90.0).font(egui::TextStyle::Monospace));
                        ui.end_row();
                        ui.label("ID del chip (hex)");
                        ui.add(egui::TextEdit::singleline(&mut self.chip_id).desired_width(90.0).font(egui::TextStyle::Monospace));
                        ui.end_row();
                        ui.label("Encapsulado (zócalo)");
                        combo(ui, "socket", &mut self.chip.socket, &SOCKETS);
                        ui.end_row();
                        ui.label("Secuencia de encendido");
                        combo(ui, "power", &mut self.chip.power_sequence, &POWER_SEQUENCES);
                        ui.end_row();
                        ui.label("Modo de borrado (EraseMode)");
                        ui.add(egui::DragValue::new(&mut self.chip.erase_mode).range(0..=7));
                        ui.end_row();
                        ui.label("ProgramDelay (≈0,1 ms)");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.chip.program_delay).range(1..=255));
                            ui.label(format!("≈ {:.1} ms", self.chip.program_delay as f32 * 0.0987));
                        });
                        ui.end_row();
                        ui.label("ProgramFlag2 / PanelSizing");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.chip.program_tries).range(0..=255));
                            ui.add(egui::DragValue::new(&mut self.chip.panel_sizing).range(0..=255));
                            ui.label(RichText::new("(el firmware P18A no los usa)").size(11.0).color(Color32::GRAY));
                        });
                        ui.end_row();
                        ui.label("Fusibles en blanco");
                        ui.add(egui::TextEdit::singleline(&mut self.blank).desired_width(320.0).font(egui::TextStyle::Monospace));
                        ui.end_row();
                        ui.label("Opciones");
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.chip.flash, "Flash (borrable)");
                            ui.checkbox(&mut self.chip.cal_word, "Calibración en ROM");
                            ui.checkbox(&mut self.chip.band_gap, "Bandgap");
                            ui.checkbox(&mut self.chip.icsp_only, "Solo ICSP");
                            ui.checkbox(&mut self.chip.cp_warn, "Aviso de protección");
                            ui.checkbox(&mut self.chip.include, "Visible en la lista (INCLUDE=Y)");
                        });
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new("Fusibles (una línea por opción)").strong());
                    ui.label(
                        RichText::new("LIST1 FUSE1 \"WDT\" \"Activado\"=3FFF \"Desactivado\"=3FF7   ← nombre, palabra de fusibles y valor de cada opción")
                            .monospace()
                            .size(11.0)
                            .color(Color32::from_gray(100)),
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut self.lists)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.separator();
                match self.build() {
                    Ok(c) => {
                        ui.label(
                            RichText::new(format!(
                                "✔ {}: ROM {} palabras, EEPROM {} bytes, {} fusible(s), {} lista(s) de opciones",
                                c.name,
                                c.rom_size,
                                c.eeprom_size,
                                c.fuse_count(),
                                c.lists.len()
                            ))
                            .color(Color32::from_rgb(0x00, 0x70, 0x20)),
                        );
                    }
                    Err(e) => {
                        ui.label(RichText::new(format!("✖ {e}")).color(Color32::from_rgb(0xB0, 0x10, 0x10)));
                    }
                }
                if !self.message.is_empty() {
                    ui.label(RichText::new(&self.message).color(Color32::from_rgb(0xB0, 0x10, 0x10)));
                }
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Guardar").strong()).clicked() {
                        match self.build() {
                            Ok(c) => action = Action::Save(c, self.original.clone()),
                            Err(e) => self.message = e,
                        }
                    }
                    if let Some(n) = &self.original {
                        if ui
                            .button("Quitar cambios / eliminar")
                            .on_hover_text("Borra este chip de su lista propia; si existe en la lista base, vuelve el original")
                            .clicked()
                        {
                            action = Action::Delete(n.clone());
                        }
                    }
                    if ui.button("Cerrar").clicked() {
                        action = Action::Close;
                    }
                });
            });
        if !open {
            action = Action::Close;
        }
        action
    }
}

fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[&str]) {
    egui::ComboBox::from_id_salt(id).selected_text(value.as_str()).show_ui(ui, |ui| {
        for o in options {
            if ui.selectable_label(value.eq_ignore_ascii_case(o), *o).clicked() {
                *value = o.to_string();
            }
        }
    });
}

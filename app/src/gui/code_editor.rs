//! Editor de código (doble clic en el visor), como el "Code Editor" del programa original:
//! dos tablas lado a lado, ROM (dirección [carácter], código) y EEPROM (dirección [carácter],
//! dato), con celdas editables. Se trabaja sobre una copia: «Aceptar» la aplica a la memoria
//! de la app y «Cancelar» la descarta. En «Solo lectura» las celdas no se pueden cambiar.

use super::*;

pub struct CodeEditor {
    rom: Vec<String>,
    ee: Vec<String>,
    /// Dirección a la que saltar (hex) y a qué tabla.
    goto: String,
    scroll_rom: Option<usize>,
    scroll_ee: Option<usize>,
    message: String,
    /// Celda a la que llevar el cursor (tabla, fila) y filas vistas en el último cuadro.
    focus: Option<(Table, usize)>,
    seen_rom: std::ops::Range<usize>,
    seen_ee: std::ops::Range<usize>,
    /// Pasar solo a la siguiente fila al completar los dígitos.
    auto_advance: bool,
    /// Escritura en bloque: desde qué dirección, en qué tabla y los valores.
    bulk_addr: String,
    bulk_vals: String,
    bulk_rom: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Table {
    Rom,
    Ee,
}

const ROW_H: f32 = 22.0;

/// Una celda editable con teclado: Enter/↓ siguiente, ↑ anterior y, si `auto`, salta sola al
/// completar los dígitos. Devuelve cuántas filas moverse.
#[allow(clippy::too_many_arguments)]
fn edit_field(
    ui: &mut egui::Ui,
    text: &mut String,
    id: egui::Id,
    digits: usize,
    width: f32,
    color: Color32,
    editable: bool,
    focus: bool,
    auto: bool,
) -> Option<isize> {
    let r = ui.add_enabled(
        editable,
        egui::TextEdit::singleline(text).id(id).char_limit(digits).desired_width(width).font(egui::TextStyle::Monospace).text_color(color),
    );
    if focus {
        r.request_focus();
        r.scroll_to_me(None);
        // Todo el texto seleccionado: lo que se escribe reemplaza al valor.
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            let range = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
            state.cursor.set_char_range(Some(range));
            state.store(ui.ctx(), id);
        }
    }
    if r.changed() {
        *text = text.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_ascii_uppercase();
        if auto && text.len() == digits {
            return Some(1);
        }
    }
    if r.has_focus() {
        let (enter, down, up) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            )
        });
        if enter || down {
            return Some(1);
        }
        if up {
            return Some(-1);
        }
    }
    None
}

fn ascii(b: u8) -> char {
    if (0x20..0x7F).contains(&b) {
        b as char
    } else {
        '.'
    }
}

impl CodeEditor {
    pub fn new(image: &Image) -> CodeEditor {
        CodeEditor {
            rom: image.rom.iter().map(|w| format!("{w:04X}")).collect(),
            ee: image.eeprom.iter().map(|b| format!("{b:02X}")).collect(),
            goto: String::new(),
            scroll_rom: None,
            scroll_ee: None,
            message: String::new(),
            focus: None,
            seen_rom: 0..0,
            seen_ee: 0..0,
            auto_advance: true,
            bulk_addr: String::new(),
            bulk_vals: String::new(),
            bulk_rom: true,
        }
    }

    /// Lleva el cursor a la fila `j` de la tabla, desplazando si quedó fuera de la vista.
    fn move_to(&mut self, t: Table, j: isize) {
        let len = match t {
            Table::Rom => self.rom.len(),
            Table::Ee => self.ee.len(),
        };
        if j < 0 || j as usize >= len {
            return;
        }
        let j = j as usize;
        self.focus = Some((t, j));
        let seen = match t {
            Table::Rom => &self.seen_rom,
            Table::Ee => &self.seen_ee,
        };
        let inside = seen.end > seen.start + 2 && j > seen.start && j + 1 < seen.end;
        if !inside {
            let top = if j <= seen.start { j.saturating_sub(1) } else { (j + 3).saturating_sub(seen.len()) };
            match t {
                Table::Rom => self.scroll_rom = Some(top),
                Table::Ee => self.scroll_ee = Some(top),
            }
        }
    }

    /// Escribe una lista de valores seguidos desde una dirección (en la copia de trabajo).
    fn write_bulk(&mut self, mask: u16) {
        let Ok(start) = usize::from_str_radix(self.bulk_addr.trim(), 16) else {
            self.message = t!(
                "Escritura en bloque: la dirección debe ser hexadecimal (ej. 0010)",
                "Block write: the address must be hexadecimal (e.g. 0010)"
            )
            .into();
            return;
        };
        let vals: Vec<&str> = self.bulk_vals.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|s| !s.is_empty()).collect();
        let (cells, digits, max) = if self.bulk_rom { (&mut self.rom, 4, mask as u32) } else { (&mut self.ee, 2, 0xFF) };
        let mut n = 0;
        for (k, v) in vals.iter().enumerate() {
            let v = v.trim_start_matches("0x").trim_start_matches("0X");
            let Ok(x) = u32::from_str_radix(v, 16) else {
                self.message = tf!("Escritura en bloque: «{v}» no es hexadecimal", "Block write: “{v}” is not hexadecimal", v = v);
                return;
            };
            if x > max {
                self.message = tf!(
                    "Escritura en bloque: {v} no cabe (máximo {max:X})",
                    "Block write: {v} does not fit (maximum {max:X})",
                    v = v,
                    max = max
                );
                return;
            }
            let Some(cell) = cells.get_mut(start + k) else { break };
            *cell = format!("{x:0digits$X}");
            n += 1;
        }
        self.message = String::new();
        let t = if self.bulk_rom { Table::Rom } else { Table::Ee };
        self.move_to(t, (start + n.max(1) - 1) as isize);
        self.goto = format!("{:04X}", start);
        self.bulk_vals.clear();
    }
}

impl App {
    pub(super) fn open_code_editor(&mut self) {
        self.code_editor = Some(CodeEditor::new(&self.image));
    }

    pub(super) fn code_editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.code_editor.take() else { return };
        let chip = self.chip().clone();
        let mask = chip.family().word_mask();
        let width = 4; // dígitos hex de una palabra de programa
        let mut close = false;
        let mut apply = false;
        let modal = egui::Modal::new(egui::Id::new("code_editor_modal")).show(ctx, |ui| {
            ui.set_width(720.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tf!("Editor de código — {}", "Code editor — {}", chip.name))
                        .size(19.0)
                        .strong()
                        .color(Color32::from_rgb(0x24, 0x57, 0xA6)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new(egui_phosphor::regular::X).size(16.0)).frame(false))
                        .on_hover_text(t!("Cancelar", "Cancel"))
                        .clicked()
                    {
                        close = true;
                    }
                    self.ro_rw_toggle(ui, false);
                });
            });
            ui.horizontal(|ui| {
                ui.label(t!("Ir a la dirección (hex):", "Go to address (hex):"));
                let r = ui.add(egui::TextEdit::singleline(&mut ed.goto).desired_width(70.0).font(egui::TextStyle::Monospace));
                let go = (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.button(t!("Ir", "Go")).clicked();
                if go {
                    if let Ok(a) = usize::from_str_radix(ed.goto.trim(), 16) {
                        ed.scroll_rom = Some(a.min(ed.rom.len().saturating_sub(1)));
                        ed.scroll_ee = Some(a.min(ed.ee.len().saturating_sub(1)));
                        // El cursor queda en esa dirección de la ROM, listo para escribir.
                        if a < ed.rom.len() {
                            ed.focus = Some((Table::Rom, a));
                        }
                    }
                }
                ui.checkbox(&mut ed.auto_advance, t!("Avanzar solo al completar", "Auto-advance when full")).on_hover_text(t!(
                    "Al escribir los 4 dígitos (ROM) o 2 (EEPROM) pasa a la fila siguiente",
                    "Typing 4 digits (ROM) or 2 (EEPROM) moves to the next row"
                ));
            });
            let editable = self.edit_hex;
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("Escribir en bloque:", "Block write:"));
                    ui.selectable_value(&mut ed.bulk_rom, true, "ROM");
                    ui.selectable_value(&mut ed.bulk_rom, false, "EEPROM");
                    ui.label(t!("desde", "from"));
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.bulk_addr)
                            .hint_text("0000")
                            .desired_width(48.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut ed.bulk_vals)
                            .hint_text(t!("valores: 2805 3FFF 0009 …", "values: 2805 3FFF 0009 …"))
                            .desired_width(250.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui
                        .button(t!("Escribir", "Write"))
                        .on_hover_text(t!(
                            "Pone los valores seguidos desde esa dirección (separados por espacio o coma)",
                            "Writes the values in a row from that address (separated by spaces or commas)"
                        ))
                        .clicked()
                        || enter)
                        && !ed.bulk_vals.trim().is_empty()
                    {
                        ed.write_bulk(mask);
                    }
                });
            });
            ui.label(
                RichText::new(if editable {
                    t!(
                        "Teclado: escriba el valor (reemplaza al actual) · Enter o ↓ siguiente · ↑ anterior · Aceptar aplica todo",
                        "Keyboard: type the value (replaces the current one) · Enter or ↓ next · ↑ previous · OK applies all"
                    )
                } else {
                    t!("Solo lectura: pase a «Edición» para cambiar valores", "Read only: switch to “Editing” to change values")
                })
                .size(12.0)
                .color(GRAY),
            );
            ui.separator();
            let auto = ed.auto_advance;
            let row_step = ROW_H + ui.spacing().item_spacing.y;
            let mut moved: Option<(Table, isize)> = None;
            ui.columns(2, |cols| {
                // ---- ROM
                let ui = &mut cols[0];
                ui.vertical_centered(|ui| ui.label(RichText::new("ROM").strong()));
                ui.horizontal(|ui| {
                    ui.add_sized([120.0, 18.0], egui::Label::new(RichText::new(t!("Dirección", "Address")).strong()));
                    ui.label(RichText::new(t!("Código", "Code")).strong());
                });
                let mut sa = egui::ScrollArea::vertical().id_salt("ce_rom").max_height(380.0).auto_shrink([false, false]);
                if let Some(a) = ed.scroll_rom.take() {
                    sa = sa.vertical_scroll_offset(a as f32 * row_step);
                }
                sa.show_rows(ui, ROW_H, ed.rom.len(), |ui, range| {
                    ed.seen_rom = range.clone();
                    for i in range {
                        ui.horizontal(|ui| {
                            let w = u16::from_str_radix(ed.rom[i].trim(), 16).ok();
                            let c = w.map(|w| ascii((w & 0xFF) as u8)).unwrap_or('?');
                            ui.add_sized(
                                [120.0, ROW_H - 4.0],
                                egui::Label::new(RichText::new(format!("{i:04X} [{c}]")).monospace().color(GRAY)),
                            );
                            let valid = w.is_some_and(|w| w & !mask == 0);
                            let changed = w != Some(self.image.rom[i]);
                            let color = if !valid {
                                BAD
                            } else if changed {
                                EDITED
                            } else if w == Some(mask) {
                                GRAY
                            } else {
                                NAVY
                            };
                            let focus = ed.focus == Some((Table::Rom, i));
                            if focus {
                                ed.focus = None;
                            }
                            let id = egui::Id::new(("ce_rom", i));
                            if let Some(d) = edit_field(ui, &mut ed.rom[i], id, width, 70.0, color, editable, focus, auto) {
                                moved = Some((Table::Rom, i as isize + d));
                            }
                        });
                    }
                });
                // ---- EEPROM
                let ui = &mut cols[1];
                ui.vertical_centered(|ui| ui.label(RichText::new("EEPROM").strong()));
                if ed.ee.is_empty() {
                    ui.label(RichText::new(t!("Este chip no tiene EEPROM", "This chip has no EEPROM")).color(GRAY));
                    return;
                }
                ui.horizontal(|ui| {
                    ui.add_sized([120.0, 18.0], egui::Label::new(RichText::new(t!("Dirección", "Address")).strong()));
                    ui.label(RichText::new(t!("Dato", "Data")).strong());
                });
                let mut sa = egui::ScrollArea::vertical().id_salt("ce_ee").max_height(380.0).auto_shrink([false, false]);
                if let Some(a) = ed.scroll_ee.take() {
                    sa = sa.vertical_scroll_offset(a as f32 * row_step);
                }
                sa.show_rows(ui, ROW_H, ed.ee.len(), |ui, range| {
                    ed.seen_ee = range.clone();
                    for i in range {
                        ui.horizontal(|ui| {
                            let b = u8::from_str_radix(ed.ee[i].trim(), 16).ok();
                            let c = b.map(ascii).unwrap_or('?');
                            ui.add_sized(
                                [120.0, ROW_H - 4.0],
                                egui::Label::new(RichText::new(format!("{i:04X} [{c}]")).monospace().color(GRAY)),
                            );
                            let changed = b != Some(self.image.eeprom[i]);
                            let color = if b.is_none() {
                                BAD
                            } else if changed {
                                EDITED
                            } else if b == Some(0xFF) {
                                GRAY
                            } else {
                                NAVY
                            };
                            let focus = ed.focus == Some((Table::Ee, i));
                            if focus {
                                ed.focus = None;
                            }
                            let id = egui::Id::new(("ce_ee", i));
                            if let Some(d) = edit_field(ui, &mut ed.ee[i], id, 2, 50.0, color, editable, focus, auto) {
                                moved = Some((Table::Ee, i as isize + d));
                            }
                        });
                    }
                });
            });
            if let Some((t, j)) = moved {
                ed.move_to(t, j);
            }
            if !ed.message.is_empty() {
                ui.label(RichText::new(&ed.message).color(BAD));
            }
            ui.separator();
            ui.horizontal(|ui| {
                let changes =
                    ed.rom.iter().enumerate().filter(|(i, s)| u16::from_str_radix(s.trim(), 16).ok() != Some(self.image.rom[*i])).count()
                        + ed.ee
                            .iter()
                            .enumerate()
                            .filter(|(i, s)| u8::from_str_radix(s.trim(), 16).ok() != Some(self.image.eeprom[*i]))
                            .count();
                ui.label(
                    RichText::new(tf!("{changes} valor(es) cambiado(s)", "{changes} value(s) changed", changes = changes))
                        .color(if changes > 0 { EDITED } else { GRAY }),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t!("✖ Cancelar", "✖ Cancel")).clicked() {
                        close = true;
                    }
                    if ui.add_enabled(editable && changes > 0, egui::Button::new(RichText::new(t!("✔ Aceptar", "✔ OK")).strong())).clicked()
                    {
                        apply = true;
                    }
                });
            });
        });
        if modal.should_close() {
            close = true;
        }
        if apply {
            // Validar todo antes de tocar la memoria.
            let mut rom = Vec::with_capacity(ed.rom.len());
            for (i, s) in ed.rom.iter().enumerate() {
                match u16::from_str_radix(s.trim(), 16) {
                    Ok(w) if w & !mask == 0 => rom.push(w),
                    _ => {
                        ed.message = tf!(
                            "ROM {i:04X}: «{s}» no es válido (hex de hasta {mask:04X})",
                            "ROM {i:04X}: “{s}” is not valid (hex up to {mask:04X})",
                            i = i,
                            s = s,
                            mask = mask
                        );
                        ed.scroll_rom = Some(i);
                        self.code_editor = Some(ed);
                        return;
                    }
                }
            }
            let mut ee = Vec::with_capacity(ed.ee.len());
            for (i, s) in ed.ee.iter().enumerate() {
                match u8::from_str_radix(s.trim(), 16) {
                    Ok(b) => ee.push(b),
                    Err(_) => {
                        ed.message = tf!(
                            "EEPROM {i:04X}: «{s}» no es válido (hex 00–FF)",
                            "EEPROM {i:04X}: “{s}” is not valid (hex 00–FF)",
                            i = i,
                            s = s
                        );
                        ed.scroll_ee = Some(i);
                        self.code_editor = Some(ed);
                        return;
                    }
                }
            }
            let mut n = 0;
            for (i, w) in rom.into_iter().enumerate() {
                if self.image.rom[i] != w {
                    self.image.rom[i] = w;
                    self.edited_rom.insert(i);
                    n += 1;
                }
            }
            for (i, b) in ee.into_iter().enumerate() {
                if self.image.eeprom[i] != b {
                    self.image.eeprom[i] = b;
                    self.edited_ee.insert(i);
                    n += 1;
                }
            }
            self.push_log(
                tf!(
                    "Editor de código: {n} valor(es) cambiado(s) en memoria (aún no grabados en el chip)",
                    "Code editor: {n} value(s) changed in memory (not yet written to the chip)",
                    n = n
                ),
                EDITED,
            );
            return;
        }
        if !close {
            self.code_editor = Some(ed);
        }
    }

    /// Botón tipo interruptor: 🔒 Solo lectura (RO) / ✏ Edición (RW) del visor de memoria.
    pub(super) fn ro_rw_toggle(&mut self, ui: &mut egui::Ui, compact: bool) {
        let (text, fill, hint) = if self.edit_hex {
            (
                if compact {
                    format!("{} RW", egui_phosphor::regular::PENCIL_SIMPLE)
                } else {
                    format!("{} {}", egui_phosphor::regular::PENCIL_SIMPLE, t!("Edición (RW)", "Editing (RW)"))
                },
                Color32::from_rgb(0xE0, 0x80, 0x10),
                t!("Se pueden cambiar valores. Clic para volver a solo lectura", "Values can be changed. Click to go back to read only"),
            )
        } else {
            (
                if compact {
                    format!("{} RO", egui_phosphor::regular::LOCK_SIMPLE)
                } else {
                    format!("{} {}", egui_phosphor::regular::LOCK_SIMPLE, t!("Solo lectura (RO)", "Read only (RO)"))
                },
                Color32::from_rgb(0x50, 0x70, 0x90),
                t!("Clic para permitir editar los valores", "Click to allow editing values"),
            )
        };
        let b = egui::Button::new(RichText::new(text).strong().color(Color32::WHITE)).fill(fill).corner_radius(10.0);
        if ui.add(b).on_hover_text(hint).clicked() {
            self.edit_hex = !self.edit_hex;
            if !self.edit_hex {
                // Al volver a solo lectura se deja de editar la celda (lo escrito se descarta).
                self.edit_cell = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_write_fills_consecutive_cells() {
        let chips = crate::chipdb::builtin();
        let chip = chips.iter().find(|c| c.name == "16F887").unwrap();
        let mut ed = CodeEditor::new(&Image::blank(chip));
        ed.bulk_addr = "0010".into();
        ed.bulk_vals = "2805, 3fff 9".into();
        ed.write_bulk(0x3FFF);
        assert_eq!(&ed.rom[0x10..0x13], &["2805", "3FFF", "0009"]);
        assert!(ed.message.is_empty());
        // Un valor que no cabe en 14 bits se rechaza sin tocar nada.
        ed.bulk_addr = "0020".into();
        ed.bulk_vals = "FFFF".into();
        ed.write_bulk(0x3FFF);
        assert_eq!(ed.rom[0x20], "3FFF");
        assert!(!ed.message.is_empty());
        // EEPROM.
        ed.bulk_rom = false;
        ed.bulk_addr = "0".into();
        ed.bulk_vals = "41 42".into();
        ed.write_bulk(0x3FFF);
        assert_eq!(&ed.ee[0..2], &["41", "42"]);
    }
}

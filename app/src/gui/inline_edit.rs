//! Edición rápida en el propio visor (modo «Edición (RW)»): el valor se escribe en la celda.
//!
//! * Al completar los dígitos (4 en ROM, 2 en EEPROM) se guarda y salta a la siguiente.
//! * Enter o Tab: guardar y siguiente · Shift+Tab: anterior · ↑/↓: fila de arriba/abajo.
//! * Enter con la celda vacía: deja el valor y pasa a la siguiente · Escape: cancelar.
//! * Clic en otra celda: guarda la actual y edita esa.

use super::*;

/// Qué hacer después de pintar la celda en edición.
pub(super) enum Nav {
    /// Guardar y moverse `n` posiciones (negativo hacia atrás).
    Move(isize),
    /// Guardar y terminar (se hizo clic fuera).
    Done,
    /// Descartar lo escrito.
    Cancel,
}

pub(super) struct CellOut {
    pub clicked: bool,
    pub double: bool,
    pub nav: Option<Nav>,
}

impl App {
    /// Pinta una celda del visor; si es la que se está editando, como cuadro de texto.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mem_cell(
        &mut self,
        ui: &mut egui::Ui,
        tab: Tab,
        i: usize,
        value: u16,
        digits: usize,
        color: Color32,
        per: usize,
    ) -> CellOut {
        let editing = matches!(&self.edit_cell, Some((t, j, _)) if *t == tab && *j == i);
        if !editing {
            let resp = ui.add(
                egui::Label::new(RichText::new(format!("{value:0digits$X}")).monospace().size(14.0).color(color))
                    .sense(egui::Sense::click()),
            );
            return CellOut { clicked: resp.clicked(), double: resp.double_clicked(), nav: None };
        }
        // Teclas de navegación: se toman antes de que el cuadro de texto las use.
        let (back, tab_key, enter, up, down, esc) = ui.input_mut(|inp| {
            (
                inp.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        let focus = std::mem::take(&mut self.edit_focus);
        let Some((_, _, text)) = self.edit_cell.as_mut() else {
            return CellOut { clicked: false, double: false, nav: None };
        };
        let r = ui.add(
            egui::TextEdit::singleline(text)
                .char_limit(digits)
                .desired_width(9.0 * digits as f32 + 4.0)
                .font(egui::FontId::monospace(14.0))
                .hint_text(RichText::new(format!("{value:0digits$X}")).color(GRAY))
                .text_color(EDITED)
                .margin(egui::Margin::symmetric(1, 0)),
        );
        if focus {
            r.request_focus();
            r.scroll_to_me(None);
        }
        // Solo letras hexadecimales, en mayúscula.
        if r.changed() {
            *text = text.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_ascii_uppercase();
        }
        let full = text.len() == digits;
        let nav = if esc {
            Some(Nav::Cancel)
        } else if back {
            Some(Nav::Move(-1))
        } else if up {
            Some(Nav::Move(-(per as isize)))
        } else if down {
            Some(Nav::Move(per as isize))
        } else if enter || tab_key || (r.changed() && full) {
            Some(Nav::Move(1))
        } else if r.lost_focus() && !focus {
            Some(Nav::Done)
        } else {
            None
        };
        CellOut { clicked: false, double: false, nav }
    }

    /// Guarda lo escrito en la celda en edición (si es válido) y aplica la navegación.
    pub(super) fn finish_cell(&mut self, nav: Nav, len: usize) {
        let Some((tab, i, text)) = self.edit_cell.take() else { return };
        if !matches!(nav, Nav::Cancel) && !text.is_empty() {
            let mask = self.chip().family().word_mask();
            match (tab, u16::from_str_radix(&text, 16)) {
                (Tab::Rom, Ok(v)) if v & !mask == 0 => {
                    if self.image.rom[i] != v {
                        self.image.rom[i] = v;
                        self.edited_rom.insert(i);
                    }
                }
                (Tab::Rom, _) => {
                    // Fuera de rango para este núcleo: se queda en la celda para corregirlo.
                    self.status = tf!(
                        "{text} no cabe en una palabra de {mask:04X}",
                        "{text} does not fit in a word of {mask:04X}",
                        text = text,
                        mask = mask
                    );
                    self.edit_cell = Some((tab, i, text));
                    self.edit_focus = true;
                    return;
                }
                (_, Ok(v)) if v <= 0xFF && self.image.eeprom[i] != v as u8 => {
                    self.image.eeprom[i] = v as u8;
                    self.edited_ee.insert(i);
                }
                _ => {}
            }
        }
        if let Nav::Move(d) = nav {
            let j = i as isize + d;
            if j >= 0 && (j as usize) < len {
                self.edit_cell = Some((tab, j as usize, String::new()));
                self.edit_focus = true;
            }
        }
    }

    /// Si la celda que se va a editar quedó fuera de lo visible, desplaza el visor hasta ella.
    pub(super) fn follow_cell(&self, ui: &egui::Ui, sa: egui::ScrollArea, tab: Tab, per: usize) -> egui::ScrollArea {
        let Some((t, i, _)) = &self.edit_cell else { return sa };
        if !self.edit_focus || *t != tab {
            return sa;
        }
        let row = i / per;
        let seen = &self.seen_rows;
        // Las filas de los bordes pueden estar cortadas: se cuentan como fuera.
        let inside = seen.end > seen.start + 2 && row > seen.start && row + 1 < seen.end;
        if inside {
            return sa;
        }
        let row_h = 20.0 + ui.spacing().item_spacing.y;
        let top = if row <= seen.start { row.saturating_sub(1) } else { (row + 3).saturating_sub(seen.len()) };
        sa.vertical_scroll_offset(top as f32 * row_h)
    }

    /// Empieza a editar la celda `i` (guardando antes la que se estuviera editando).
    pub(super) fn start_cell(&mut self, tab: Tab, i: usize, len: usize) {
        if self.edit_cell.is_some() {
            self.finish_cell(Nav::Done, len);
        }
        self.edit_cell = Some((tab, i, String::new()));
        self.edit_focus = true;
    }
}

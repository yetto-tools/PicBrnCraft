//! CONFIG2 (0x2008) de los 16F882..16F887. Con el PICkit 3 se edita y se graba; con la placa es solo lectura y, si lo
//! cargado pide un valor que no puede grabar, `start` pregunta antes de programar (el firmware P18A solo escribe
//! CONFIG1; ver Ayuda › Notas).

use super::*;

impl App {
    /// El CONFIG2 del chip elegido se puede editar y grabar: es un 16F88x y el programador es el PICkit 3.
    pub(super) fn config2_writable(&self, chip: &Chip) -> bool {
        chip.is_16f88x() && self.s.pk3()
    }

    /// Fila de la pestaña Configuración: el CONFIG2 de la memoria (del HEX, leído del chip o elegido), ya traducido.
    pub(super) fn config2_row(&self, ui: &mut egui::Ui, chip: &Chip) {
        if !chip.is_16f88x() {
            return;
        }
        if let Some(cal) = self.image.cal2009 {
            ui.add_space(6.0);
            ui.label(
                RichText::new(tf!(
                    "Calibración de fábrica (0x2009): {cal:04X} · solo lectura",
                    "Factory calibration (0x2009): {cal:04X} · read only",
                    cal = cal
                ))
                .monospace()
                .size(15.0)
                .color(NAVY),
            );
            ui.label(
                RichText::new(t!(
                    "Calibración del oscilador interno, POR y BOR. Según Microchip el borrado en bloque no la toca; conviene anotarla.",
                    "Calibration of the internal oscillator, POR and BOR. Microchip says bulk erase does not touch it; worth writing down."
                ))
                .size(12.0)
                .color(GRAY),
            );
        }
        let Some(c2) = self.image.config2 else { return };
        ui.add_space(6.0);
        let writable = self.config2_writable(chip);
        let title = if writable {
            tf!("CONFIG2 (0x2008): {c2:04X}", "CONFIG2 (0x2008): {c2:04X}", c2 = c2)
        } else {
            tf!("CONFIG2 (0x2008): {c2:04X} · solo lectura", "CONFIG2 (0x2008): {c2:04X} · read only", c2 = c2)
        };
        ui.label(RichText::new(title).monospace().size(15.0).color(NAVY));
        ui.label(RichText::new(chip.config2_text(c2)).color(NAVY));
        let (color, note) = if writable {
            (GRAY, t!("El PICkit 3 la graba junto con los fusibles.", "The PICkit 3 writes it along with the fuses."))
        } else if chip.config2_is_default(c2) {
            (
                GRAY,
                t!(
                    "Coincide con lo que deja el borrado (3FFF): la placa no necesita grabarla.",
                    "Matches what erasing leaves (3FFF): the board does not need to write it."
                ),
            )
        } else {
            (
                EDITED,
                t!(
                    "⚠ La placa no graba CONFIG2: al programar, el chip quedará con 3FFF (BOR 4,0 V y sin protección de escritura).",
                    "⚠ The board does not write CONFIG2: after programming, the chip will have 3FFF (BOR 4.0 V and no write protection)."
                ),
            )
        };
        ui.label(RichText::new(note).size(12.0).color(color));
    }

    /// Antes de programar: si lo cargado pide un CONFIG2 que la placa no graba, hay que confirmarlo.
    /// `true` si hay que detener el arranque y esperar la respuesta de la ventana.
    pub(super) fn config2_needs_confirm(&mut self, chip: &Chip, op: &Op) -> bool {
        let Op::Program(img, _) = op else { return false };
        // El PICkit 3 sí graba CONFIG2.
        if self.s.pk3() {
            return false;
        }
        match img.config2 {
            Some(c2) if chip.is_16f88x() && !chip.config2_is_default(c2) && !self.config2_accepted => {
                self.config2_confirm = Some((op.clone(), c2));
                true
            }
            _ => false,
        }
    }

    pub(super) fn config2_window(&mut self, ctx: &egui::Context) {
        let Some((_, c2)) = self.config2_confirm.as_ref() else { return };
        let c2 = *c2;
        let chip = self.chip().clone();
        let mut answer = None;
        message_modal(ctx, "config2_modal").show(ctx, |ui| {
            message_card(
                ui,
                Tone::Warn,
                t!("CONFIG2 no se grabará", "CONFIG2 will not be written"),
                |ui| {
                    ui.label(tf!(
                        "Los datos cargados piden CONFIG2 (0x2008) = {c2:04X}:",
                        "The loaded data asks for CONFIG2 (0x2008) = {c2:04X}:",
                        c2 = c2
                    ));
                    ui.label(RichText::new(chip.config2_text(c2)).strong());
                    ui.label(t!(
                        "El firmware de la placa (P18A) solo escribe CONFIG1 (0x2007). Con «Programar de todos modos», el chip queda con CONFIG2 = 3FFF: BOR a 4,0 V y sin protección de escritura de la Flash.",
                        "The board firmware (P18A) only writes CONFIG1 (0x2007). With “Program anyway”, the chip is left with CONFIG2 = 3FFF: BOR at 4.0 V and no Flash write protection."
                    ));
                    ui.label(RichText::new(t!(
                        "El resto del programa y los fusibles de CONFIG1 se graban igual.",
                        "The rest of the program and the CONFIG1 fuses are still written."
                    )).color(GRAY));
                },
                |ui| {
                    if dialog_button(ui, t!("Cancelar", "Cancel"), None).clicked() {
                        answer = Some(false);
                    }
                    if dialog_button(ui, t!("Programar de todos modos", "Program anyway"), Some(Tone::Warn)).clicked() {
                        answer = Some(true);
                    }
                },
            );
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                if let Some((op, _)) = self.config2_confirm.take() {
                    self.config2_accepted = true;
                    self.start(ctx, op);
                }
            }
            Some(false) => {
                self.config2_confirm = None;
                self.push_log(
                    t!("Programación cancelada: CONFIG2 no se puede grabar", "Programming cancelled: CONFIG2 cannot be written").into(),
                    GRAY,
                );
                self.status = t!("Listo", "Ready").into();
            }
            None => {}
        }
    }
}

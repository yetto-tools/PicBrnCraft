//! Antes de programar: el .hex cargado tiene que parecer del chip elegido.

use super::*;

impl App {
    /// `true` si hay que detener el arranque y esperar la respuesta de la ventana.
    pub(super) fn hex_needs_confirm(&mut self, chip: &Chip, op: &Op) -> bool {
        if !matches!(op, Op::Program(..)) || self.hex_accepted {
            return false;
        }
        let Some(map) = &self.file_map else { return false };
        let problems = hexfile::target_problems(chip, self.file.as_deref(), map);
        if problems.is_empty() {
            return false;
        }
        self.hex_confirm = Some((op.clone(), problems));
        true
    }

    pub(super) fn hex_window(&mut self, ctx: &egui::Context) {
        let Some((_, problems)) = &self.hex_confirm else { return };
        let problems = problems.clone();
        let mut answer = None;
        message_modal(ctx, "hex_modal").show(ctx, |ui| {
            message_card(
                ui,
                Tone::Warn,
                t!("¿Es el programa correcto?", "Is this the right program?"),
                |ui| {
                    for problem in &problems {
                        ui.label(RichText::new(problem).strong());
                    }
                    ui.label(t!(
                        "No se ha tocado el chip. Cambie el chip elegido o cargue el archivo que corresponda.",
                        "The chip has not been touched. Change the selected chip or load the matching file."
                    ));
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
                if let Some((op, _)) = self.hex_confirm.take() {
                    self.hex_accepted = true;
                    self.start(ctx, op);
                }
            }
            Some(false) => {
                self.hex_confirm = None;
                self.config2_accepted = false;
                self.status = t!("Listo", "Ready").into();
            }
            None => {}
        }
    }
}

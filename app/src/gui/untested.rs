//! Antes de borrar o programar con el PICkit 3 un chip nunca probado.

use super::*;

impl App {
    /// `true` si hay que detener el arranque y esperar la respuesta de la ventana.
    pub(super) fn untested_needs_confirm(&mut self, chip: &Chip, op: &Op) -> bool {
        let writes = matches!(op, Op::Program(..) | Op::Erase { .. });
        if !writes || !self.s.pk3() || self.s.simulate || self.untested_accepted || !crate::pk3::untested(&chip.name) {
            return false;
        }
        self.untested_confirm = Some(op.clone());
        true
    }

    pub(super) fn untested_window(&mut self, ctx: &egui::Context) {
        if self.untested_confirm.is_none() {
            return;
        }
        let name = self.chip().name.clone();
        let mut answer = None;
        message_modal(ctx, "untested_modal").show(ctx, |ui| {
            message_card(
                ui,
                Tone::Warn,
                t!("Chip sin probar", "Untested chip"),
                |ui| {
                    ui.label(tf!(
                        "El {} nunca se ha borrado ni programado con el PICkit 3 desde PicBrnCraft.",
                        "The {} has never been erased or programmed with the PICkit 3 from PicBrnCraft.",
                        name
                    ));
                    ui.label(t!(
                        "Se borrará entero. Si algo falla puede quedar en blanco o a medias. Lea antes el chip y guarde una copia.",
                        "It will be erased completely. If something fails it may be left blank or incomplete. Read it first and save a copy."
                    ));
                },
                |ui| {
                    if dialog_button(ui, t!("Cancelar", "Cancel"), None).clicked() {
                        answer = Some(false);
                    }
                    if dialog_button(ui, t!("Continuar", "Continue"), Some(Tone::Warn)).clicked() {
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
                if let Some(op) = self.untested_confirm.take() {
                    self.untested_accepted = true;
                    self.start(ctx, op);
                }
            }
            Some(false) => {
                self.untested_confirm = None;
                self.status = t!("Listo", "Ready").into();
            }
            None => {}
        }
    }
}

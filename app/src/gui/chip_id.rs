//! Antes de borrar o programar, `ops` comprueba que el ID del chip del zócalo sea el del chip elegido (como MicroBrn,
//! que pregunta «Continue anyway?»). Si no coincide, la operación se detiene sin tocar el chip y aquí se pregunta si
//! seguir de todos modos.

use super::*;

impl App {
    /// Tras un error: si fue porque el ID no coincide, prepara el diálogo con la misma operación sin la comprobación.
    pub(super) fn ask_about_chip_id(&mut self) {
        let (Some(read), Some(op)) = (self.id_mismatch.take(), self.last_op.take()) else { return };
        let again = match op {
            Op::Program(img, mut opts) => {
                opts.check_id = false;
                Op::Program(img, opts)
            }
            Op::Erase { .. } => Op::Erase { check_id: false },
            _ => return,
        };
        self.id_confirm = Some((again, read));
    }

    pub(super) fn chip_id_window(&mut self, ctx: &egui::Context) {
        let Some((op, read)) = self.id_confirm.as_ref() else { return };
        let read = *read;
        let erase = matches!(op, Op::Erase { .. });
        let chip = self.chip().clone();
        let like: Vec<String> = self.chips.iter().filter(|c| c.has_chip_id() && c.id_matches(read)).map(|c| c.name.clone()).collect();
        let no_chip = read == 0 || read & 0x3FFF == 0x3FFF;
        let mut answer = None;
        let title = if no_chip {
            t!("No se detecta el chip", "No chip detected").to_string()
        } else {
            tf!("El chip no es un {}", "The chip is not a {}", chip.name)
        };
        let go_label = if erase { t!("Borrar de todos modos", "Erase anyway") } else { t!("Programar de todos modos", "Program anyway") };
        message_modal(ctx, "chip_id_modal").show(ctx, |ui| {
            message_card(
                ui,
                Tone::Warn,
                &title,
                |ui| {
                    if no_chip {
                        ui.label(tf!(
                            "El ID del chip se lee como {read:04X}, lo que suele indicar que no hay chip, que está mal colocado o que el cable ICSP no hace contacto.",
                            "The chip ID reads as {read:04X}, which usually means there is no chip, it is seated wrongly or the ICSP cable is not making contact.",
                            read = read
                        ));
                    } else {
                        ui.label(tf!(
                            "El chip del zócalo tiene ID {read:04X} y el de {} es {:04X}.",
                            "The chip in the socket has ID {read:04X} and {}'s is {:04X}.",
                            chip.name,
                            chip.chip_id,
                            read = read
                        ));
                        if !like.is_empty() {
                            ui.label(RichText::new(tf!("Ese ID es el de: {}", "That ID belongs to: {}", like.join(", "))).strong());
                        }
                    }
                    ui.label(t!("No se ha borrado ni grabado nada.", "Nothing was erased or written."));
                    ui.label(RichText::new(t!(
                        "Elija el chip correcto en el selector, o revise el zócalo. Seguir con otro chip aplica la secuencia de voltajes y el algoritmo del chip elegido, que pueden no ser los suyos.",
                        "Pick the right chip in the selector, or check the socket. Going on with another chip applies the voltage sequence and algorithm of the selected chip, which may not be its own."
                    )).color(GRAY));
                },
                |ui| {
                    if dialog_button(ui, t!("Cancelar", "Cancel"), None).clicked() {
                        answer = Some(false);
                    }
                    if dialog_button(ui, go_label, Some(Tone::Warn)).clicked() {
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
                if let Some((op, read)) = self.id_confirm.take() {
                    self.push_log(
                        tf!(
                            "Se sigue aunque el ID del chip ({read:04X}) no es el de {}",
                            "Going on although the chip ID ({read:04X}) is not {}'s",
                            chip.name,
                            read = read
                        ),
                        EDITED,
                    );
                    // El aviso de CONFIG2, si lo hubo, ya se aceptó antes de este intento.
                    self.config2_accepted = true;
                    self.untested_accepted = true;
                    self.hex_accepted = true;
                    self.start(ctx, op);
                }
            }
            Some(false) => {
                self.id_confirm = None;
                self.status = t!("Listo", "Ready").into();
            }
            None => {}
        }
    }
}

//! Aviso de versión nueva (Ayuda › Buscar actualizaciones, y al abrir si no se desactivó).

use super::*;
use crate::update::{self, Release};

pub(super) enum Update {
    /// `manual` = lo pidió la persona: también se avisa si no hay nada nuevo o falla.
    Checking {
        manual: bool,
        rx: Receiver<Result<Option<Release>, String>>,
    },
    Downloading {
        rx: Receiver<Result<PathBuf, String>>,
    },
    Offer(Release),
    Message(String),
}

impl App {
    pub(super) fn check_updates(&mut self, ctx: &egui::Context, manual: bool) {
        if matches!(self.update, Some(Update::Downloading { .. })) {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
            ctx.request_repaint();
        });
        self.update = Some(Update::Checking { manual, rx });
    }

    pub(super) fn update_window(&mut self, ctx: &egui::Context) {
        match &self.update {
            Some(Update::Checking { manual, rx }) => {
                let manual = *manual;
                let Ok(result) = rx.try_recv() else { return };
                self.update = match result {
                    Ok(Some(release)) => Some(Update::Offer(release)),
                    Ok(None) if manual => {
                        let text =
                            tf!("Ya tiene la última versión ({})", "You already have the latest version ({})", env!("CARGO_PKG_VERSION"));
                        Some(Update::Message(text))
                    }
                    Err(e) if manual => Some(Update::Message(e)),
                    Ok(None) => None,
                    Err(e) => {
                        self.push_log(e, GRAY);
                        None
                    }
                };
            }
            Some(Update::Downloading { rx }) => {
                let Ok(result) = rx.try_recv() else { return };
                self.update = match result.and_then(|setup| std::process::Command::new(setup).spawn().map_err(|e| e.to_string())) {
                    Ok(_) => {
                        // El instalador no puede reemplazar el .exe mientras siga abierto.
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        None
                    }
                    Err(e) => Some(Update::Message(e)),
                };
            }
            _ => {}
        }
        let (release, message) = match &self.update {
            Some(Update::Offer(r)) => (Some(r.clone()), None),
            Some(Update::Message(m)) => (None, Some(m.clone())),
            Some(Update::Downloading { .. }) => (None, None),
            _ => return,
        };
        // Sin interrumpir una grabación en marcha ni tapar otro aviso.
        if self.busy.is_some() || self.wizard.is_some() || self.notice.is_some() {
            return;
        }
        let mut close = false;
        let mut start = None;
        let modal = egui::Modal::new(egui::Id::new("actualizacion")).show(ctx, |ui| {
            ui.set_width(380.0);
            if let Some(release) = &release {
                ui.heading(tf!("Hay una versión nueva: {}", "A new version is available: {}", release.version));
                ui.label(tf!("Tiene instalada la {}.", "You have {} installed.", env!("CARGO_PKG_VERSION")));
                ui.hyperlink_to(t!("Ver qué cambió", "See what changed"), &release.page);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if release.installable() {
                        if ui.button(t!("Actualizar ahora", "Update now")).clicked() {
                            start = Some(release.clone());
                        }
                    } else {
                        ui.hyperlink_to(t!("Descargar", "Download"), &release.page);
                    }
                    close = ui.button(t!("Más tarde", "Later")).clicked();
                });
                if release.installable() {
                    let note = t!(
                        "Se descarga el instalador, se cierra la app y se abre.",
                        "The installer is downloaded, the app closes and it opens."
                    );
                    ui.label(RichText::new(note).size(12.0).color(GRAY));
                }
            } else if let Some(message) = &message {
                ui.label(message);
                ui.add_space(8.0);
                close = ui.button(t!("Aceptar", "OK")).clicked();
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("Descargando el instalador...", "Downloading the installer..."));
                });
            }
        });
        if let Some(release) = start {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(update::download(&release));
                ctx.request_repaint();
            });
            self.update = Some(Update::Downloading { rx });
        } else if close || (modal.should_close() && !matches!(self.update, Some(Update::Downloading { .. }))) {
            self.update = None;
        }
    }
}

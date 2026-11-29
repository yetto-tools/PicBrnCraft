//! Pantalla de bienvenida: ícono, nombre y versión sobre la ventana durante el primer momento. Se quita sola o con un
//! clic o una tecla. Es solo visual: la ventana ya está cargada y la detección de la placa corre por detrás.

use super::*;

/// Segundos en pantalla, y cuántos de ellos (al final) se desvanece.
const SECONDS: f64 = 1.6;
const FADE: f64 = 0.35;

#[derive(Default)]
pub struct Splash {
    /// Momento del primer cuadro: el tiempo cuenta desde que se ve.
    start: Option<f64>,
    texture: Option<egui::TextureHandle>,
    /// Se queda fija (capturas: `PICBRNCRAFT_WIZARD=splash`).
    hold: bool,
}

impl Splash {
    pub fn held() -> Splash {
        Splash { hold: true, ..Default::default() }
    }
}

/// Opacidad a los `elapsed` segundos: 1 y, al final, bajando hasta 0. `None` cuando ya terminó.
fn opacity(elapsed: f64) -> Option<f32> {
    (elapsed < SECONDS).then(|| ((SECONDS - elapsed) / FADE).min(1.0) as f32)
}

impl App {
    /// Antes de dibujar la ventana: mientras se ve el splash, las teclas lo cierran y no llegan a lo que hay detrás.
    pub(super) fn splash_input(&mut self, ctx: &egui::Context) {
        if self.splash.as_ref().is_none_or(|s| s.hold) {
            return;
        }
        let dismissed = ctx.input_mut(|i| {
            let key = i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }));
            i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
            key
        });
        if dismissed {
            self.splash = None;
        }
    }

    /// Después de la ventana, para quedar encima de ella y de los asistentes.
    pub(super) fn splash_window(&mut self, ctx: &egui::Context) {
        let Some(splash) = &mut self.splash else { return };
        let now = ctx.input(|i| i.time);
        let elapsed = now - *splash.start.get_or_insert(now);
        let Some(alpha) = (if splash.hold { Some(1.0) } else { opacity(elapsed) }) else {
            self.splash = None;
            return;
        };
        let texture = splash
            .texture
            .get_or_insert_with(|| {
                let image = egui::ColorImage::from_rgba_unmultiplied([128, 128], &crate::icon::render(128));
                ctx.load_texture("splash", image, egui::TextureOptions::LINEAR)
            })
            .clone();
        let screen = ctx.screen_rect();
        let clicked = egui::Area::new(egui::Id::new("splash"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.set_opacity(alpha);
                let response = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, Color32::from_rgb(0xF4, 0xF4, 0xEE));
                let center = screen.center();
                let icon = egui::Rect::from_center_size(center - Vec2::new(0.0, 70.0), Vec2::splat(128.0));
                egui::Image::new(&texture).tint(Color32::WHITE.gamma_multiply(alpha)).paint_at(ui, icon);
                let text = |dy: f32, text: &str, size: f32, color: Color32| {
                    ui.painter().text(
                        center + Vec2::new(0.0, dy),
                        egui::Align2::CENTER_CENTER,
                        text,
                        egui::FontId::proportional(size),
                        color,
                    );
                };
                text(24.0, "PicBrnCraft", 34.0, NAVY);
                text(58.0, "Programador PIC para placas K150", 16.0, DARK);
                text(84.0, concat!("Versión ", env!("CARGO_PKG_VERSION")), 13.0, GRAY);
                response.clicked()
            })
            .inner;
        if clicked && !splash.hold {
            self.splash = None;
        } else {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_fades_and_ends() {
        assert_eq!(opacity(0.0), Some(1.0));
        assert!(opacity(SECONDS - FADE / 2.0).is_some_and(|a| a > 0.4 && a < 0.6));
        assert_eq!(opacity(SECONDS), None);
    }
}

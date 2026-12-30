//! Temas claro, oscuro y del sistema. La ventana se dibuja siempre con los colores claros; en oscuro, al final de
//! cada cuadro se les invierte la luminosidad conservando el tono, así no hay dos juegos de colores que mantener.
//! Lo dibujado dentro de [`keep`] (fotos y esquemas de piezas reales) conserva sus colores.

use eframe::egui::{self, layers::ShapeIdx, Color32, LayerId, SystemTheme, Theme, ViewportCommand};
use std::sync::Mutex;

pub const SYSTEM: &str = "system";
pub const LIGHT: &str = "light";
pub const DARK: &str = "dark";

#[derive(Default)]
struct State {
    choice: String,
    /// Lo último pedido a la barra de título.
    title_bar: Option<SystemTheme>,
    /// Tramos de este cuadro que no se recolorean: capa, desde y hasta.
    keep: Vec<(LayerId, usize, usize)>,
}

static STATE: Mutex<State> = Mutex::new(State { choice: String::new(), title_bar: None, keep: Vec::new() });

pub fn set(choice: &str) {
    STATE.lock().unwrap().choice = choice.to_owned();
}

pub fn install(ctx: &egui::Context) {
    // egui queda siempre en claro: el oscuro lo pone `end_pass`.
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.on_end_pass("tema", std::sync::Arc::new(end_pass));
}

/// Dibuja con sus colores de verdad, también en el tema oscuro.
pub fn keep<R>(painter: &egui::Painter, draw: impl FnOnce() -> R) -> R {
    let (ctx, layer) = (painter.ctx(), painter.layer_id());
    let next = || ctx.graphics_mut(|g| g.entry(layer).next_idx().0);
    let from = next();
    let out = draw();
    let to = next();
    STATE.lock().unwrap().keep.push((layer, from, to));
    out
}

fn end_pass(ctx: &egui::Context) {
    let (choice, keep, sent) = {
        let mut s = STATE.lock().unwrap();
        (s.choice.clone(), std::mem::take(&mut s.keep), s.title_bar)
    };
    let choice = std::env::var("PICBRNCRAFT_THEME").unwrap_or(choice);
    let title_bar = match choice.as_str() {
        LIGHT => SystemTheme::Light,
        DARK => SystemTheme::Dark,
        _ => SystemTheme::SystemDefault,
    };
    if sent != Some(title_bar) {
        STATE.lock().unwrap().title_bar = Some(title_bar);
        ctx.send_viewport_cmd(ViewportCommand::SetTheme(title_bar));
    }
    let dark = match choice.as_str() {
        LIGHT => false,
        DARK => true,
        _ => ctx.system_theme() == Some(Theme::Dark),
    };
    if !dark {
        return;
    }
    let mut layers: std::collections::HashSet<LayerId> = ctx.memory(|m| m.layer_ids().chain(m.areas().visible_layer_ids()).collect());
    layers.insert(LayerId::background());
    ctx.graphics_mut(|g| {
        for layer in layers {
            let Some(list) = g.get_mut(layer) else { continue };
            for i in 0..list.next_idx().0 {
                if keep.iter().any(|&(l, from, to)| l == layer && (from..to).contains(&i)) {
                    continue;
                }
                list.mutate_shape(ShapeIdx(i), |s| egui::epaint::shape_transform::adjust_colors(&mut s.shape, darken));
            }
        }
    });
}

/// Invierte la luminosidad (HSL) sin cambiar el tono; el blanco queda gris muy oscuro y el negro, casi blanco.
fn darken(color: &mut Color32) {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    // Transparente, marcador de egui y sombras (negro traslúcido) se dejan como están.
    if a == 0 || *color == Color32::PLACEHOLDER || (a < 255 && r.max(g).max(b) == 0) {
        return;
    }
    let shift = 255 - i32::from(r.max(g).max(b)) - i32::from(r.min(g).min(b));
    let new = |c: u8| (28 + (i32::from(c) + shift).clamp(0, 255) * 207 / 255) as u8;
    *color = Color32::from_rgba_unmultiplied(new(r), new(g), new(b), a);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dark(mut c: Color32) -> Color32 {
        darken(&mut c);
        c
    }

    #[test]
    fn dark_swaps_lightness_and_keeps_the_hue() {
        assert_eq!(dark(Color32::WHITE), Color32::from_gray(28));
        assert_eq!(dark(Color32::BLACK), Color32::from_gray(235));
        let navy = dark(Color32::from_rgb(0, 0, 0x80));
        assert!(navy.b() > navy.r() && navy.r() > 100, "{navy:?}");
        assert_eq!(dark(Color32::TRANSPARENT), Color32::TRANSPARENT);
        assert_eq!(dark(Color32::from_black_alpha(96)), Color32::from_black_alpha(96));
    }
}

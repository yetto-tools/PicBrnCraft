//! Ícono de PicBrnCraft dibujado por código: un chip DIP oscuro con patas doradas
//! sobre un cuadrado azul redondeado, y una chispa naranja (grabar = "burn").
//! Sin dependencias: lo usan tanto el programa (ícono de la ventana) como build.rs
//! (ícono del .exe), que lo incluye con `#[path]`.

#![allow(dead_code)]

/// Devuelve `size`×`size` píxeles RGBA (con suavizado 4×4 por píxel).
pub fn render(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let ss = 4u32;
    for py in 0..size {
        for px in 0..size {
            let mut acc = [0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = (px as f32 + (sx as f32 + 0.5) / ss as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / ss as f32) / size as f32;
                    let c = sample(x, y);
                    // Premultiplicar para promediar bien los bordes.
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let n = (ss * ss) as f32;
            let a = acc[3] / n;
            let i = ((py * size + px) * 4) as usize;
            if a > 0.0 {
                out[i] = (acc[0] / acc[3] * 255.0).round() as u8;
                out[i + 1] = (acc[1] / acc[3] * 255.0).round() as u8;
                out[i + 2] = (acc[2] / acc[3] * 255.0).round() as u8;
            }
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

fn rgb(hex: u32) -> [f32; 3] {
    [((hex >> 16) & 0xFF) as f32 / 255.0, ((hex >> 8) & 0xFF) as f32 / 255.0, (hex & 0xFF) as f32 / 255.0]
}

fn rounded_rect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn in_polygon(x: f32, y: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Rayo (la "chispa" de grabar).
const BOLT: [(f32, f32); 7] = [(0.60, 0.17), (0.37, 0.53), (0.50, 0.53), (0.41, 0.85), (0.67, 0.44), (0.54, 0.44), (0.66, 0.17)];

fn sample(x: f32, y: f32) -> [f32; 4] {
    // Fondo: cuadrado redondeado con degradado azul.
    if !rounded_rect(x, y, 0.02, 0.02, 0.98, 0.98, 0.20) {
        return [0.0; 4];
    }
    let top = rgb(0x2457A6);
    let bottom = rgb(0x0E1F3D);
    let t = y.clamp(0.0, 1.0);
    let mut c = [
        top[0] + (bottom[0] - top[0]) * t,
        top[1] + (bottom[1] - top[1]) * t,
        top[2] + (bottom[2] - top[2]) * t,
    ];

    // Rayo: contorno amarillo claro y relleno naranja, encima de todo.
    let bolt_outline = in_polygon_grown(x, y, 0.025);
    let bolt = in_polygon(x, y, &BOLT);

    // Patas doradas (4 por lado).
    let pin_ys = [0.30, 0.43, 0.56, 0.69];
    let on_pin = pin_ys.iter().any(|&py| {
        (y - py).abs() < 0.035 && ((x > 0.17 && x < 0.31) || (x > 0.69 && x < 0.83))
    });
    if on_pin {
        c = rgb(0xE8B84A);
    }
    // Cuerpo del chip con muesca.
    let body = rounded_rect(x, y, 0.29, 0.20, 0.71, 0.80, 0.04);
    if body {
        c = rgb(0x1C1C22);
        let notch = (x - 0.5).powi(2) + (y - 0.20).powi(2) < 0.055f32.powi(2);
        if notch {
            c = rgb(0x0E1F3D);
        }
        // Punto del pin 1.
        if (x - 0.37).powi(2) + (y - 0.28).powi(2) < 0.025f32.powi(2) {
            c = rgb(0xD0D0D8);
        }
    }
    if bolt_outline && !bolt {
        c = rgb(0xFFF1B0);
    }
    if bolt {
        // Degradado del rayo: amarillo arriba, naranja abajo.
        let a = rgb(0xFFD23F);
        let b = rgb(0xFF7A1A);
        let t = ((y - 0.17) / 0.68).clamp(0.0, 1.0);
        c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    }
    [c[0], c[1], c[2], 1.0]
}

/// Punto dentro del rayo agrandado `d` (prueba en 8 direcciones), para el contorno.
fn in_polygon_grown(x: f32, y: f32, d: f32) -> bool {
    const DIRS: [(f32, f32); 8] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)];
    DIRS.iter().any(|&(dx, dy)| in_polygon(x + dx * d, y + dy * d, &BOLT))
}

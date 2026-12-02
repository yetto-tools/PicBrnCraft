//! Pantalla de bienvenida con barra de carga. Se cierra cuando la ventana principal ya está dibujada y han pasado al
//! menos `SECONDS`; un clic la quita antes.
//!
//! * Windows: una ventanita Win32 sin bordes, centrada y por encima de todo, en su propio hilo; aparece al instante,
//!   antes de que egui cree la ventana principal.
//! * Linux y macOS: la misma pantalla dibujada con egui encima de la ventana principal (`overlay`), porque no hay
//!   una ventana previa portátil. Sale en cuanto egui pinta, no antes.
//!
//! El avance (`progress`, `ready`) y las reglas (`shown`, `should_close`) son las mismas en todos los sistemas.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

/// La ventana principal ya se dibujó (lo marca `ready`).
static READY: AtomicBool = AtomicBool::new(false);
/// Avance real del arranque, de 0 a 100 (lo suben `progress` y `ready`; nunca baja).
static PROGRESS: AtomicU32 = AtomicU32::new(0);

/// Momento en que se mostró (lo fija `show`); sin él no hay splash (p. ej. en las capturas).
static STARTED: OnceLock<Instant> = OnceLock::new();
/// Con `hold` no se cierra por tiempo.
static HELD: AtomicBool = AtomicBool::new(false);

/// Tiempo mínimo en pantalla, y máximo por si la ventana principal no llega a avisar.
const SECONDS: f32 = 2.5;
const LIMIT: f32 = 10.0;

/// Lo llama la ventana principal cuando ya está en pantalla.
pub fn ready() {
    progress(100);
    READY.store(true, Ordering::Relaxed);
}

/// Marca un hito del arranque (porcentaje de 0 a 100). Solo sube.
pub fn progress(percent: u32) {
    PROGRESS.fetch_max(percent.min(100), Ordering::Relaxed);
}

/// Fracción que muestra la barra: el hito real alcanzado, sin pasar de lo que marca el tiempo mínimo
/// (así llena de forma pareja y llega al 100 % justo cuando el splash puede cerrarse).
fn shown(elapsed: f32, percent: u32) -> f32 {
    (percent as f32 / 100.0).min(elapsed / SECONDS).clamp(0.0, 1.0)
}

fn should_close(elapsed: f32, ready: bool) -> bool {
    (ready && elapsed >= SECONDS) || elapsed >= LIMIT
}

/// Muestra el splash. Con `hold` no se cierra por tiempo (para verlo o capturarlo).
pub fn show(hold: bool) {
    let _ = STARTED.set(Instant::now());
    HELD.store(hold, Ordering::Relaxed);
    #[cfg(windows)]
    std::thread::spawn(move || win::run(hold));
}

/// En Windows el splash es la ventana Win32 de `win`: dentro de la ventana de egui no se dibuja nada.
#[cfg(windows)]
pub fn overlay(_ctx: &egui::Context) {}

/// Splash dibujado con egui (Linux y macOS), encima de todo. Se llama al final de cada cuadro.
#[cfg(not(windows))]
pub fn overlay(ctx: &egui::Context) {
    use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Vec2};
    static CLOSED: AtomicBool = AtomicBool::new(false);
    let Some(started) = STARTED.get() else { return };
    if CLOSED.load(Ordering::Relaxed) {
        return;
    }
    let elapsed = started.elapsed().as_secs_f32();
    let (held, ready) = (HELD.load(Ordering::Relaxed), READY.load(Ordering::Relaxed));
    if !held && should_close(elapsed, ready) {
        CLOSED.store(true, Ordering::Relaxed);
        ctx.request_repaint();
        return;
    }
    // El mismo dibujo que el de Windows: tarjeta de 460 × 300 puntos centrada en la ventana.
    let screen = ctx.screen_rect();
    let card = Rect::from_center_size(screen.center(), Vec2::new(460.0, 300.0));
    let id = egui::Id::new("splash-icon");
    let icon = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let side = (112.0 * ctx.pixels_per_point()).round() as usize;
        let pixels = crate::icon::render(side as u32);
        let image = egui::ColorImage::from_rgba_unmultiplied([side, side], &pixels);
        let texture = ctx.load_texture("splash-icon", image, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let response = egui::Area::new(egui::Id::new("splash"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            let p = ui.painter_at(rect);
            let navy = Color32::from_rgb(0x1C, 0x3F, 0x7A);
            p.rect_filled(rect, 0.0, Color32::from_rgb(0xF4, 0xF4, 0xEE));
            p.rect_filled(Rect::from_min_max(rect.left_bottom() - Vec2::new(0.0, 8.0), rect.right_bottom()), 0.0, navy);
            let at = |dy: f32| card.center_top() + Vec2::new(0.0, dy);
            p.image(
                icon.id(),
                Rect::from_center_size(at(34.0 + 56.0), Vec2::splat(112.0)),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            p.text(at(158.0), Align2::CENTER_TOP, "PicBrnCraft", FontId::proportional(36.0), Color32::from_rgb(0x00, 0x00, 0x80));
            let subtitle = t!("Programador PIC para placas K150", "PIC programmer for K150 boards");
            p.text(at(208.0), Align2::CENTER_TOP, subtitle, FontId::proportional(17.0), Color32::from_rgb(0x33, 0x33, 0x33));
            let version = tf!("Versión {} · iniciando…", "Version {} · starting…", env!("CARGO_PKG_VERSION"));
            p.text(at(242.0), Align2::CENTER_TOP, version, FontId::proportional(14.0), Color32::from_rgb(0x80, 0x80, 0x80));
            let track = Rect::from_min_size(egui::pos2(card.center().x - 170.0, card.top() + 272.0), Vec2::new(340.0, 6.0));
            p.rect_filled(track, 0.0, Color32::from_rgb(0xDC, 0xDC, 0xD2));
            let fraction = shown(elapsed, PROGRESS.load(Ordering::Relaxed));
            p.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * fraction, track.height())), 0.0, navy);
            p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, navy), egui::StrokeKind::Inside);
            response
        })
        .inner;
    if response.clicked() {
        CLOSED.store(true, Ordering::Relaxed);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(30));
}

#[cfg(windows)]
mod win {
    use super::{should_close, shown, Ordering, PROGRESS, READY};
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static HOLD: AtomicBool = AtomicBool::new(false);
    thread_local!(static START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) });
    // Última fracción dibujada en la barra (para repintar solo cuando cambia).
    thread_local!(static DRAWN: std::cell::Cell<f32> = const { std::cell::Cell::new(-1.0) });

    /// Tamaño a 96 ppp.
    const WIDTH: i32 = 460;
    const HEIGHT: i32 = 300;
    const ICON: i32 = 112;
    /// Barra de carga (a 96 ppp), entre la línea de versión y la franja inferior.
    const BAR: (i32, i32, i32, i32) = (60, 272, 340, 6);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Color de GDI (0x00BBGGRR).
    const fn rgb(r: u8, g: u8, b: u8) -> u32 {
        r as u32 | (g as u32) << 8 | (b as u32) << 16
    }

    pub fn run(hold: bool) {
        HOLD.store(hold, Ordering::Relaxed);
        // SAFETY: llamadas Win32 en el hilo que crea la ventana y atiende sus mensajes; las cadenas viven durante la llamada.
        unsafe {
            // la misma conciencia de ppp que pondrá después la ventana principal: sin ella Windows estira el splash
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let scale = GetDpiForSystem() as i32;
            let (w, h) = (WIDTH * scale / 96, HEIGHT * scale / 96);
            let instance = GetModuleHandleW(std::ptr::null());
            let class = wide("PicBrnCraftSplash");
            let mut definition: WNDCLASSW = std::mem::zeroed();
            definition.lpfnWndProc = Some(procedure);
            definition.hInstance = instance;
            definition.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            definition.lpszClassName = class.as_ptr();
            RegisterClassW(&definition);
            let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
            let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
            let title = wide("PicBrnCraft");
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                x,
                y,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if window.is_null() {
                return;
            }
            START.set(Some(Instant::now()));
            ShowWindow(window, SW_SHOWNOACTIVATE);
            UpdateWindow(window);
            SetTimer(window, 1, 50, None);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_PAINT => {
                paint(window);
                0
            }
            WM_TIMER => {
                let elapsed = START.get().map_or(0.0, |t| t.elapsed().as_secs_f32());
                let fraction = shown(elapsed, PROGRESS.load(Ordering::Relaxed));
                if fraction - DRAWN.get() >= 0.004 {
                    let dc = GetDC(window);
                    let mut area: RECT = std::mem::zeroed();
                    GetClientRect(window, &mut area);
                    draw_bar(dc, &area, fraction);
                    ReleaseDC(window, dc);
                }
                if !HOLD.load(Ordering::Relaxed) && should_close(elapsed, READY.load(Ordering::Relaxed)) {
                    DestroyWindow(window);
                }
                0
            }
            WM_LBUTTONDOWN => {
                DestroyWindow(window);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }

    unsafe fn paint(window: HWND) {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        let mut area: RECT = std::mem::zeroed();
        GetClientRect(window, &mut area);
        let scale = |v: i32| v * area.right / WIDTH;

        let background = (0xF4u8, 0xF4u8, 0xEEu8);
        let brush = CreateSolidBrush(rgb(background.0, background.1, background.2));
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        let border = CreateSolidBrush(rgb(0x1C, 0x3F, 0x7A));
        FrameRect(dc, &area, border);
        // franja azul inferior
        FillRect(dc, &RECT { left: 0, top: area.bottom - scale(8), right: area.right, bottom: area.bottom }, border);
        DeleteObject(border);

        // el ícono, ya mezclado con el fondo, como mapa de bits BGRA de arriba abajo
        let size = scale(ICON);
        let mut pixels = crate::icon::render(size as u32);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = pixel[3] as u32;
            let mix = |c: u8, under: u8| ((c as u32 * alpha + under as u32 * (255 - alpha)) / 255) as u8;
            let (r, g, b) = (mix(pixel[0], background.0), mix(pixel[1], background.1), mix(pixel[2], background.2));
            *pixel = [b, g, r, 255];
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size;
        info.bmiHeader.biHeight = -size;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        SetDIBitsToDevice(
            dc,
            (area.right - size) / 2,
            scale(34),
            size as u32,
            size as u32,
            0,
            0,
            0,
            size as u32,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );

        SetBkMode(dc, TRANSPARENT as _);
        let line = |top: i32, height: i32, weight: u32, color: u32, text: &str| {
            let face = wide("Segoe UI");
            let font = CreateFontW(-scale(height), 0, 0, 0, weight as i32, 0, 0, 0, 0, 0, 0, CLEARTYPE_QUALITY as _, 0, face.as_ptr());
            let previous = SelectObject(dc, font);
            SetTextColor(dc, color);
            let mut bounds = RECT { left: 0, top: scale(top), right: area.right, bottom: scale(top + height * 2) };
            let text = wide(text);
            DrawTextW(dc, text.as_ptr(), -1, &mut bounds, DT_CENTER | DT_SINGLELINE | DT_TOP);
            SelectObject(dc, previous);
            DeleteObject(font);
        };
        line(158, 36, FW_SEMIBOLD, rgb(0x00, 0x00, 0x80), "PicBrnCraft");
        line(208, 17, FW_NORMAL, rgb(0x33, 0x33, 0x33), t!("Programador PIC para placas K150", "PIC programmer for K150 boards"));
        let version = tf!("Versión {} · iniciando…", "Version {} · starting…", env!("CARGO_PKG_VERSION"));
        line(242, 14, FW_NORMAL, rgb(0x80, 0x80, 0x80), &version);
        let elapsed = START.get().map_or(0.0, |t| t.elapsed().as_secs_f32());
        draw_bar(dc, &area, shown(elapsed, PROGRESS.load(Ordering::Relaxed)));
        EndPaint(window, &paint);
    }

    /// Dibuja la barra de carga: pista clara y relleno azul hasta `fraction`. Se arma en un mapa de bits
    /// en memoria y se copia de una vez, para que repintarla cada 50 ms no parpadee.
    unsafe fn draw_bar(dc: HDC, area: &RECT, fraction: f32) {
        let scale = |v: i32| v * area.right / WIDTH;
        let (x, y, w, h) = (scale(BAR.0), scale(BAR.1), scale(BAR.2), scale(BAR.3).max(4));
        let memory = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let previous = SelectObject(memory, bitmap);
        let track = CreateSolidBrush(rgb(0xDC, 0xDC, 0xD2));
        FillRect(memory, &RECT { left: 0, top: 0, right: w, bottom: h }, track);
        DeleteObject(track);
        let filled = (w as f32 * fraction.clamp(0.0, 1.0)).round() as i32;
        if filled > 0 {
            let fill = CreateSolidBrush(rgb(0x1C, 0x3F, 0x7A));
            FillRect(memory, &RECT { left: 0, top: 0, right: filled, bottom: h }, fill);
            DeleteObject(fill);
        }
        BitBlt(dc, x, y, w, h, memory, 0, 0, SRCCOPY);
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        DRAWN.set(fraction);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_minimum_and_for_the_main_window() {
        assert!(!should_close(1.0, true), "aún no pasó el mínimo");
        assert!(!should_close(SECONDS + 1.0, false), "la ventana principal no está lista");
        assert!(should_close(SECONDS, true));
        assert!(should_close(LIMIT, false), "nunca se queda para siempre");
    }

    #[test]
    fn the_bar_never_runs_ahead_of_real_progress_or_of_the_clock() {
        assert_eq!(shown(0.0, 100), 0.0);
        assert!((shown(1.25, 100) - 0.5).abs() < 1e-6, "lo limita el reloj");
        assert!((shown(10.0, 35) - 0.35).abs() < 1e-6, "lo limita el avance real");
        assert_eq!(shown(SECONDS, 100), 1.0, "llena justo al cumplirse el mínimo");
        assert_eq!(shown(99.0, 250), 1.0);
    }
}

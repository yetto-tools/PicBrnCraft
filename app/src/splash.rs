//! Pantalla de bienvenida: una ventanita sin bordes, centrada y por encima de todo, que aparece al instante, antes de
//! que egui cree la ventana principal. Es Win32 puro en su propio hilo. Se cierra cuando la ventana principal ya está
//! dibujada y han pasado al menos `SECONDS`; un clic la quita antes.

use std::sync::atomic::{AtomicBool, Ordering};

/// La ventana principal ya se dibujó (lo marca `ready`).
static READY: AtomicBool = AtomicBool::new(false);

/// Tiempo mínimo en pantalla, y máximo por si la ventana principal no llega a avisar.
const SECONDS: f32 = 2.5;
const LIMIT: f32 = 10.0;

/// Lo llama la ventana principal cuando ya está en pantalla.
pub fn ready() {
    READY.store(true, Ordering::Relaxed);
}

fn should_close(elapsed: f32, ready: bool) -> bool {
    (ready && elapsed >= SECONDS) || elapsed >= LIMIT
}

/// Muestra el splash. Con `hold` no se cierra por tiempo (para verlo o capturarlo).
pub fn show(hold: bool) {
    #[cfg(windows)]
    std::thread::spawn(move || win::run(hold));
    #[cfg(not(windows))]
    let _ = hold;
}

#[cfg(windows)]
mod win {
    use super::{should_close, Ordering, READY};
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static HOLD: AtomicBool = AtomicBool::new(false);
    thread_local!(static START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) });

    /// Tamaño a 96 ppp.
    const WIDTH: i32 = 460;
    const HEIGHT: i32 = 300;
    const ICON: i32 = 112;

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
        EndPaint(window, &paint);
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
}

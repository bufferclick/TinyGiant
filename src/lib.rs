//! Native Android FPS visualizer. The counter measures successful EGL swaps,
//! not physical display scanout or an independent GPU benchmark.
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use std::{ffi::c_void, ptr, time::{Duration, Instant}};

type Ptr = *mut c_void;
#[link(name = "EGL")]
extern "C" {
    fn eglGetDisplay(id: Ptr) -> Ptr;
    fn eglInitialize(d: Ptr, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(d: Ptr, attrs: *const i32, configs: *mut Ptr, size: i32, count: *mut i32) -> u32;
    fn eglGetConfigAttrib(d: Ptr, config: Ptr, attr: i32, value: *mut i32) -> u32;
    fn eglCreateWindowSurface(d: Ptr, config: Ptr, window: Ptr, attrs: *const i32) -> Ptr;
    fn eglCreateContext(d: Ptr, config: Ptr, share: Ptr, attrs: *const i32) -> Ptr;
    fn eglMakeCurrent(d: Ptr, draw: Ptr, read: Ptr, ctx: Ptr) -> u32;
    fn eglSwapInterval(d: Ptr, interval: i32) -> u32;
    fn eglSwapBuffers(d: Ptr, surface: Ptr) -> u32;
    fn eglQuerySurface(d: Ptr, surface: Ptr, attr: i32, value: *mut i32) -> u32;
    fn eglDestroySurface(d: Ptr, surface: Ptr) -> u32;
    fn eglDestroyContext(d: Ptr, ctx: Ptr) -> u32;
    fn eglTerminate(d: Ptr) -> u32;
}
#[link(name = "android")]
extern "C" { fn ANativeWindow_setBuffersGeometry(window: Ptr, width: i32, height: i32, format: i32) -> i32; }
#[link(name = "GLESv2")]
extern "C" {
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: u32);
    fn glEnable(cap: u32);
    fn glScissor(x: i32, y: i32, w: i32, h: i32);
}
const NONE: i32 = 0x3038;
const WIDTH: i32 = 0x3057;
const HEIGHT: i32 = 0x3056;

struct Gfx { dpy: Ptr, surf: Ptr, ctx: Ptr }
impl Gfx {
    fn new(window: Ptr) -> Option<Self> {
        unsafe {
            let dpy = eglGetDisplay(ptr::null_mut());
            if dpy.is_null() || eglInitialize(dpy, ptr::null_mut(), ptr::null_mut()) == 0 { return None; }
            let mut gfx = Gfx { dpy, surf: ptr::null_mut(), ctx: ptr::null_mut() };
            let attrs = [0x3033, 4, 0x3040, 4, 0x3024, 8, 0x3023, 8, 0x3022, 8, NONE];
            let (mut config, mut count) = (ptr::null_mut(), 0);
            if eglChooseConfig(dpy, attrs.as_ptr(), &mut config, 1, &mut count) == 0 || count == 0 { return None; }
            let mut format = 0;
            if eglGetConfigAttrib(dpy, config, 0x302E, &mut format) == 0 || ANativeWindow_setBuffersGeometry(window, 0, 0, format) != 0 { return None; }
            gfx.surf = eglCreateWindowSurface(dpy, config, window, ptr::null());
            if gfx.surf.is_null() { return None; }
            gfx.ctx = eglCreateContext(dpy, config, ptr::null_mut(), [0x3098, 2, NONE].as_ptr());
            if gfx.ctx.is_null() || eglMakeCurrent(dpy, gfx.surf, gfx.surf, gfx.ctx) == 0 { return None; }
            // Ask for no swap interval; the driver/compositor may still impose one.
            eglSwapInterval(dpy, 0);
            glEnable(0x0C11);
            Some(gfx)
        }
    }
    fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        unsafe { eglQuerySurface(self.dpy, self.surf, WIDTH, &mut w); eglQuerySurface(self.dpy, self.surf, HEIGHT, &mut h); }
        (w, h)
    }
    fn swap(&self) -> bool { unsafe { eglSwapBuffers(self.dpy, self.surf) != 0 } }
}
impl Drop for Gfx {
    fn drop(&mut self) { unsafe {
        eglMakeCurrent(self.dpy, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        if !self.surf.is_null() { eglDestroySurface(self.dpy, self.surf); }
        if !self.ctx.is_null() { eglDestroyContext(self.dpy, self.ctx); }
        eglTerminate(self.dpy);
    } }
}

fn fill(x: i32, y: i32, w: i32, h: i32, sh: i32, c: (f32, f32, f32)) {
    if w <= 0 || h <= 0 { return; }
    unsafe { glScissor(x, sh - y - h, w, h); glClearColor(c.0, c.1, c.2, 1.0); glClear(0x4000); }
}
// 3x5 bitmap font, rows from top to bottom.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0'=>[7,5,5,5,7], '1'=>[2,6,2,2,7], '2'=>[7,1,7,4,7], '3'=>[7,1,7,1,7],
        '4'=>[5,5,7,1,1], '5'=>[7,4,7,1,7], '6'=>[7,4,7,5,7], '7'=>[7,1,1,1,1],
        '8'=>[7,5,7,5,7], '9'=>[7,5,7,1,7], 'A'=>[2,5,7,5,5], 'C'=>[7,4,4,4,7],
        'D'=>[6,5,5,5,6], 'E'=>[7,4,6,4,7], 'F'=>[7,4,6,4,4], 'I'=>[7,2,2,2,7],
        'L'=>[4,4,4,4,7], 'M'=>[5,7,7,5,5], 'N'=>[5,7,7,7,5], 'O'=>[7,5,5,5,7],
        'P'=>[6,5,6,4,4], 'R'=>[6,5,6,5,5], 'S'=>[7,4,7,1,7], 'T'=>[7,2,2,2,2],
        'U'=>[5,5,5,5,7], 'W'=>[5,5,7,7,5], 'Y'=>[5,5,2,2,2],
        '.'=>[0,0,0,0,2], ':'=>[0,2,0,2,0], '-'=>[0,0,7,0,0], _=>[0;5],
    }
}
fn text(s: &str, x: i32, y: i32, scale: i32, sh: i32, color: (f32,f32,f32)) {
    for (i, c) in s.chars().enumerate() {
        for (row, bits) in glyph(c).iter().enumerate() {
            // Draw each horizontal run in one clear instead of one per pixel.
            let mut col = 0;
            while col < 3 {
                if bits & (1 << (2 - col)) == 0 { col += 1; continue; }
                let first = col;
                while col < 3 && bits & (1 << (2 - col)) != 0 { col += 1; }
                fill(x + (i as i32 * 4 + first) * scale, y + row as i32 * scale,
                     (col - first) * scale, scale, sh, color);
            }
        }
    }
}
// A demo samples the same constant-speed movement at a fixed rate; the screen
// still updates at the app's own swap rate. No assumption about refresh rate.
fn position(seconds: f64, rate: Option<f64>, width: i32, square: usize) -> i32 {
    let t = match rate { Some(r) => (seconds * r).floor() / r, None => seconds };
    // Evenly spaced squares travel at the same speed and wrap independently.
    let phase = (t * 0.35 + square as f64 / 3.0).rem_euclid(1.0);
    (phase * width.max(0) as f64) as i32
}
fn draw(w: i32, h: i32, seconds: f64, fps: f64) {
    let bg = (0.035, 0.05, 0.085);
    let white = (0.88, 0.93, 1.0);
    fill(0, 0, w, h, h, bg);
    let margin = (w / 18).max(4);
    let scale = (w / 100).clamp(1, 8);
    text("TINYGIANT", margin, h / 20, scale * 2, h, white); // compact bitmap title
    text("LIVE SWAP RATE", margin, h / 7, scale, h, (0.40, 0.76, 1.0));
    text(&format!("{:.1} FPS", fps), margin, h / 7 + scale * 9, scale * 3, h, white);
    text("APP SWAPS NOT DISPLAY FPS", margin, h * 3 / 10, scale, h, (0.55, 0.65, 0.75));
    let rows = [("LIVE", None, (0.24, 0.88, 0.72)), ("60 FPS DEMO", Some(60.0), (0.35, 0.64, 1.0)), ("30 FPS DEMO", Some(30.0), (1.0, 0.65, 0.35))];
    let row_h = h * 19 / 100;
    let start = h * 37 / 100;
    let track_w = (w - margin * 2).max(1);
    for (i, (label, rate, color)) in rows.iter().enumerate() {
        let y = start + i as i32 * row_h;
        text(label, margin, y, scale, h, white);
        let track_y = y + scale * 8;
        let track_h = (row_h / 3).max(3);
        fill(margin, track_y, track_w, track_h, h, (0.12, 0.16, 0.22));
        let side = track_h.min((track_w / 8).max(1));
        for square in 0..3 {
            let x = position(seconds, *rate, track_w, square);
            // Clip both copies to the track. As a square leaves the right edge,
            // the remainder appears at the left rather than jumping across it.
            for left in [x, x - track_w] {
                let clipped_left = left.max(0);
                let clipped_right = (left + side).min(track_w);
                if clipped_right > clipped_left {
                    fill(margin + clipped_left, track_y + (track_h - side) / 2,
                         clipped_right - clipped_left, side, h, *color);
                }
            }
        }
    }
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    let mut gfx: Option<Gfx> = None;
    let (mut quit, mut resumed) = (false, false);
    let mut frames = 0u32;
    let mut fps = 0.0;
    let mut last = Instant::now();
    let start = Instant::now();
    while !quit {
        let active = gfx.is_some() && resumed;
        app.poll_events(if active { Some(Duration::ZERO) } else { None }, |event| {
            if let PollEvent::Main(e) = event { match e {
                MainEvent::InputAvailable => {
                    // Every input event must be finished, even though this app
                    // does not consume touch or key input. Leaving the queue
                    // pending can cause Android's input-dispatch ANR dialog.
                    if let Ok(mut input) = app.input_events_iter() {
                        while input.next(|_| InputStatus::Unhandled) {}
                    }
                }
                MainEvent::Resume { .. } => { resumed = true; last = Instant::now(); frames = 0; fps = 0.0; }
                MainEvent::Pause => { resumed = false; }
                MainEvent::InitWindow { .. } => {
                    gfx = None;
                    if let Some(w) = app.native_window() { gfx = Gfx::new(w.ptr().as_ptr() as Ptr); }
                    last = Instant::now(); frames = 0; fps = 0.0;
                }
                MainEvent::TerminateWindow { .. } => { gfx = None; }
                MainEvent::Destroy => quit = true,
                _ => {}
            } }
        });
        if quit || !resumed { continue; }
        if let Some(g) = &gfx {
            let (w, h) = g.size();
            if w <= 0 || h <= 0 { std::thread::sleep(Duration::from_millis(16)); continue; }
            draw(w, h, start.elapsed().as_secs_f64(), fps);
            if !g.swap() { gfx = None; continue; }
            frames += 1;
            let elapsed = last.elapsed();
            if elapsed >= Duration::from_secs(1) {
                fps = frames as f64 / elapsed.as_secs_f64();
                frames = 0; last = Instant::now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::position;
    #[test] fn fixed_rate_holds_between_ticks() {
        assert_eq!(position(1.001, Some(30.0), 1000, 0), position(1.020, Some(30.0), 1000, 0));
        assert_ne!(position(1.001, Some(60.0), 1000, 0), position(1.020, Some(60.0), 1000, 0));
    }
    #[test] fn moves_right_then_wraps() {
        assert!(position(1.0, None, 1000, 0) > position(0.0, None, 1000, 0));
        assert!(position(2.9, None, 1000, 0) < position(2.8, None, 1000, 0));
        assert_ne!(position(0.0, None, 1000, 0), position(0.0, None, 1000, 1));
        assert_ne!(position(0.0, None, 1000, 1), position(0.0, None, 1000, 2));
    }
    #[test] fn stays_on_track() {
        for n in 0..1000 { let x = position(n as f64 / 60.0, None, 100, 0); assert!((0..=100).contains(&x)); }
    }
}

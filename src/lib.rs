//! TinyGiant: shows the FPS of an uncapped (swap interval 0) GLES2 render loop.
//! No fonts, no UI toolkit: the number is drawn as 7-segment digits using
//! scissored glClear calls.

use android_activity::{AndroidApp, MainEvent, PollEvent};
use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};

type Ptr = *mut c_void;

// ---- EGL / GLES2 FFI (libEGL.so and libGLESv2.so are part of the NDK) ----
#[link(name = "EGL")]
extern "C" {
    fn eglGetDisplay(display_id: Ptr) -> Ptr;
    fn eglInitialize(dpy: Ptr, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(
        dpy: Ptr,
        attribs: *const i32,
        configs: *mut Ptr,
        config_size: i32,
        num_config: *mut i32,
    ) -> u32;
    fn eglCreateWindowSurface(dpy: Ptr, config: Ptr, win: Ptr, attribs: *const i32) -> Ptr;
    fn eglCreateContext(dpy: Ptr, config: Ptr, share: Ptr, attribs: *const i32) -> Ptr;
    fn eglMakeCurrent(dpy: Ptr, draw: Ptr, read: Ptr, ctx: Ptr) -> u32;
    fn eglSwapInterval(dpy: Ptr, interval: i32) -> u32;
    fn eglSwapBuffers(dpy: Ptr, surface: Ptr) -> u32;
    fn eglQuerySurface(dpy: Ptr, surface: Ptr, attribute: i32, value: *mut i32) -> u32;
    fn eglDestroySurface(dpy: Ptr, surface: Ptr) -> u32;
    fn eglDestroyContext(dpy: Ptr, ctx: Ptr) -> u32;
    fn eglTerminate(dpy: Ptr) -> u32;
}

#[link(name = "GLESv2")]
extern "C" {
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: u32);
    fn glEnable(cap: u32);
    fn glScissor(x: i32, y: i32, w: i32, h: i32);
}

const EGL_NONE: i32 = 0x3038;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_WINDOW_BIT: i32 = 0x0004;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

struct Gfx {
    dpy: Ptr,
    surf: Ptr,
    ctx: Ptr,
}

impl Gfx {
    fn new(window: Ptr) -> Option<Gfx> {
        unsafe {
            let dpy = eglGetDisplay(ptr::null_mut());
            if dpy.is_null() || eglInitialize(dpy, ptr::null_mut(), ptr::null_mut()) == 0 {
                return None;
            }
            let cfg_attribs = [
                EGL_SURFACE_TYPE,
                EGL_WINDOW_BIT,
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES2_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_NONE,
            ];
            let mut config: Ptr = ptr::null_mut();
            let mut n: i32 = 0;
            if eglChooseConfig(dpy, cfg_attribs.as_ptr(), &mut config, 1, &mut n) == 0 || n < 1 {
                return None;
            }
            let surf = eglCreateWindowSurface(dpy, config, window, ptr::null());
            let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let ctx = eglCreateContext(dpy, config, ptr::null_mut(), ctx_attribs.as_ptr());
            if surf.is_null() || ctx.is_null() {
                return None;
            }
            if eglMakeCurrent(dpy, surf, surf, ctx) == 0 {
                return None;
            }
            // 0 = don't wait for vsync => uncapped as far as the app is concerned
            eglSwapInterval(dpy, 0);
            glEnable(GL_SCISSOR_TEST);
            Some(Gfx { dpy, surf, ctx })
        }
    }

    fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0i32, 0i32);
        unsafe {
            eglQuerySurface(self.dpy, self.surf, EGL_WIDTH, &mut w);
            eglQuerySurface(self.dpy, self.surf, EGL_HEIGHT, &mut h);
        }
        (w, h)
    }

    fn swap(&self) {
        unsafe {
            eglSwapBuffers(self.dpy, self.surf);
        }
    }

    fn destroy(self) {
        unsafe {
            eglMakeCurrent(self.dpy, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            eglDestroySurface(self.dpy, self.surf);
            eglDestroyContext(self.dpy, self.ctx);
            eglTerminate(self.dpy);
        }
    }
}

// ---- tiny 7-segment renderer ----
// segment bits: a=1 b=2 c=4 d=8 e=16 f=32 g=64
const SEGS: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];
// (x, y, w, h) in units, digit cell is 5 wide x 9 tall
const RECTS: [(i32, i32, i32, i32); 7] = [
    (0, 0, 5, 1), // a
    (4, 0, 1, 5), // b
    (4, 4, 1, 5), // c
    (0, 8, 5, 1), // d
    (0, 4, 1, 5), // e
    (0, 0, 1, 5), // f
    (0, 4, 5, 1), // g
];

fn fill(x: i32, y_top: i32, w: i32, h: i32, screen_h: i32, c: (f32, f32, f32)) {
    unsafe {
        glScissor(x, screen_h - y_top - h, w, h);
        glClearColor(c.0, c.1, c.2, 1.0);
        glClear(GL_COLOR_BUFFER_BIT);
    }
}

fn draw_number(n: u32, sw: i32, sh: i32) {
    let digits: Vec<usize> = n.to_string().bytes().map(|b| (b - b'0') as usize).collect();
    let u = (sw / 40).max(1);
    let count = digits.len() as i32;
    let total_w = count * 5 * u + (count - 1) * 2 * u;
    let mut x0 = (sw - total_w) / 2;
    let y0 = (sh - 9 * u) / 2;
    for d in digits {
        let mask = SEGS[d];
        for (i, r) in RECTS.iter().enumerate() {
            if mask & (1 << i) != 0 {
                fill(x0 + r.0 * u, y0 + r.1 * u, r.2 * u, r.3 * u, sh, (1.0, 1.0, 1.0));
            }
        }
        x0 += 7 * u;
    }
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    let mut gfx: Option<Gfx> = None;
    let mut quit = false;

    let mut frames: u32 = 0;
    let mut fps: u32 = 0;
    let mut last = Instant::now();
    let mut tick: i32 = 0;

    while !quit {
        // Sleep until an event arrives while we have no window; otherwise never wait.
        let timeout = if gfx.is_some() { Some(Duration::ZERO) } else { None };

        app.poll_events(timeout, |event| {
            if let PollEvent::Main(e) = event {
                match e {
                    MainEvent::InitWindow { .. } => {
                        if let Some(w) = app.native_window() {
                            gfx = Gfx::new(w.ptr().as_ptr() as Ptr);
                            last = Instant::now();
                            frames = 0;
                        }
                    }
                    MainEvent::TerminateWindow { .. } => {
                        if let Some(g) = gfx.take() {
                            g.destroy();
                        }
                    }
                    MainEvent::Destroy => quit = true,
                    _ => {}
                }
            }
        });

        if let Some(g) = &gfx {
            let (w, h) = g.size();
            if w > 0 && h > 0 {
                // background (full-screen scissor)
                fill(0, 0, w, h, h, (0.05, 0.05, 0.08));
                draw_number(fps, w, h);
                // moving bar so you can see it is really animating
                tick = (tick + 4) % w;
                fill(tick, h - h / 50, w / 20, h / 50, h, (0.2, 0.8, 0.3));
            }
            g.swap();

            frames += 1;
            let elapsed = last.elapsed();
            if elapsed >= Duration::from_millis(500) {
                fps = (frames as f64 / elapsed.as_secs_f64()).round() as u32;
                frames = 0;
                last = Instant::now();
            }
        }
    }
}

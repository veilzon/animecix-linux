//! Animasyonlu tema arka planı: yavaşça süzülen yumuşak renk lekeleri.
//!
//! Öncelik GPU'dadır: `GtkGLArea` üzerinde çalışan fragment shader renk
//! odaklarını ve akışı gerçek zamanlı çizer. GL bağlamı/shader kurulamazsa
//! aynı palet düşük çözünürlüklü Cairo yedeğiyle çizilir.
//! Azaltılmış hareket (gtk-enable-animations kapalı) ve pencere
//! görünmez/minimize iken animasyon durur.

use gtk::cairo;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::theme::AnimatedSpec;

/// Cairo yedeği için düşük çözünürlüklü yüzey.
const SURF_W: i32 = 320;
const SURF_H: i32 = 200;
/// GL için ~20 fps; yavaş süzülen arka plan için akıcı ve hafif.
const FRAME_MS: u64 = 50;
/// Cairo yedeğinde CPU'yu sınırlamak için en az kare aralığı (ms).
const CAIRO_MIN_MS: u128 = 60;

// --- OpenGL sabitleri ve fonksiyon tablosu (libGL.so.1 çalışma zamanında) ---

type GlEnum = u32;
type GlUint = u32;
type GlInt = i32;
type GlSizei = i32;
type GlFloat = f32;
type GlChar = i8;

const GL_VERTEX_SHADER: GlEnum = 0x8B31;
const GL_FRAGMENT_SHADER: GlEnum = 0x8B30;
const GL_COMPILE_STATUS: GlEnum = 0x8B81;
const GL_LINK_STATUS: GlEnum = 0x8B82;
const GL_INFO_LOG_LENGTH: GlEnum = 0x8B84;
const GL_TRIANGLES: GlEnum = 0x0004;
const GL_COLOR_BUFFER_BIT: GlEnum = 0x00004000;

type FnCreateShader = unsafe extern "C" fn(GlEnum) -> GlUint;
type FnShaderSource = unsafe extern "C" fn(GlUint, GlSizei, *const *const GlChar, *const GlInt);
type FnCompileShader = unsafe extern "C" fn(GlUint);
type FnGetShaderiv = unsafe extern "C" fn(GlUint, GlEnum, *mut GlInt);
type FnGetShaderInfoLog = unsafe extern "C" fn(GlUint, GlSizei, *mut GlSizei, *mut GlChar);
type FnDeleteShader = unsafe extern "C" fn(GlUint);
type FnCreateProgram = unsafe extern "C" fn() -> GlUint;
type FnAttachShader = unsafe extern "C" fn(GlUint, GlUint);
type FnLinkProgram = unsafe extern "C" fn(GlUint);
type FnGetProgramiv = unsafe extern "C" fn(GlUint, GlEnum, *mut GlInt);
type FnGetProgramInfoLog = unsafe extern "C" fn(GlUint, GlSizei, *mut GlSizei, *mut GlChar);
type FnUseProgram = unsafe extern "C" fn(GlUint);
type FnGetUniformLocation = unsafe extern "C" fn(GlUint, *const GlChar) -> GlInt;
type FnUniform1f = unsafe extern "C" fn(GlInt, GlFloat);
type FnUniform2f = unsafe extern "C" fn(GlInt, GlFloat, GlFloat);
type FnUniform3f = unsafe extern "C" fn(GlInt, GlFloat, GlFloat, GlFloat);
type FnGenVertexArrays = unsafe extern "C" fn(GlSizei, *mut GlUint);
type FnBindVertexArray = unsafe extern "C" fn(GlUint);
type FnDrawArrays = unsafe extern "C" fn(GlEnum, GlInt, GlSizei);
type FnViewport = unsafe extern "C" fn(GlInt, GlInt, GlSizei, GlSizei);
type FnClearColor = unsafe extern "C" fn(GlFloat, GlFloat, GlFloat, GlFloat);
type FnClear = unsafe extern "C" fn(GlEnum);

struct GlFns {
    _lib: libloading::Library,
    create_shader: FnCreateShader,
    shader_source: FnShaderSource,
    compile_shader: FnCompileShader,
    get_shaderiv: FnGetShaderiv,
    get_shader_info_log: FnGetShaderInfoLog,
    delete_shader: FnDeleteShader,
    create_program: FnCreateProgram,
    attach_shader: FnAttachShader,
    link_program: FnLinkProgram,
    get_programiv: FnGetProgramiv,
    get_program_info_log: FnGetProgramInfoLog,
    use_program: FnUseProgram,
    get_uniform_location: FnGetUniformLocation,
    uniform1f: FnUniform1f,
    uniform2f: FnUniform2f,
    uniform3f: FnUniform3f,
    gen_vertex_arrays: FnGenVertexArrays,
    bind_vertex_array: FnBindVertexArray,
    draw_arrays: FnDrawArrays,
    viewport: FnViewport,
    clear_color: FnClearColor,
    clear: FnClear,
}

impl GlFns {
    unsafe fn load() -> Option<Self> {
        let lib = libloading::Library::new("libGL.so.1").ok()?;
        fn get<T: Copy>(lib: &libloading::Library, name: &[u8]) -> Option<T> {
            unsafe { lib.get::<T>(name).ok().map(|s| *s) }
        }
        Some(Self {
            create_shader: get(&lib, b"glCreateShader\0")?,
            shader_source: get(&lib, b"glShaderSource\0")?,
            compile_shader: get(&lib, b"glCompileShader\0")?,
            get_shaderiv: get(&lib, b"glGetShaderiv\0")?,
            get_shader_info_log: get(&lib, b"glGetShaderInfoLog\0")?,
            delete_shader: get(&lib, b"glDeleteShader\0")?,
            create_program: get(&lib, b"glCreateProgram\0")?,
            attach_shader: get(&lib, b"glAttachShader\0")?,
            link_program: get(&lib, b"glLinkProgram\0")?,
            get_programiv: get(&lib, b"glGetProgramiv\0")?,
            get_program_info_log: get(&lib, b"glGetProgramInfoLog\0")?,
            use_program: get(&lib, b"glUseProgram\0")?,
            get_uniform_location: get(&lib, b"glGetUniformLocation\0")?,
            uniform1f: get(&lib, b"glUniform1f\0")?,
            uniform2f: get(&lib, b"glUniform2f\0")?,
            uniform3f: get(&lib, b"glUniform3f\0")?,
            gen_vertex_arrays: get(&lib, b"glGenVertexArrays\0")?,
            bind_vertex_array: get(&lib, b"glBindVertexArray\0")?,
            draw_arrays: get(&lib, b"glDrawArrays\0")?,
            viewport: get(&lib, b"glViewport\0")?,
            clear_color: get(&lib, b"glClearColor\0")?,
            clear: get(&lib, b"glClear\0")?,
            _lib: lib,
        })
    }
}

struct GlProgram {
    fns: GlFns,
    program: GlUint,
    vao: GlUint,
    u_phase: GlInt,
    u_res: GlInt,
    u_base: GlInt,
    u_blobs: [GlInt; 4],
}

const VERTEX_SHADER_SRC: &str = r#"#version 330 core
out vec2 v_uv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0,
                  gl_VertexID == 2 ? 3.0 : -1.0);
    v_uv = p * 0.5 + 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}
"#;

const FRAGMENT_SHADER_SRC: &str = r#"#version 330 core
in vec2 v_uv;
out vec4 fragColor;
uniform float u_phase;
uniform vec2 u_res;
uniform vec3 u_base;
uniform vec3 u_b0;
uniform vec3 u_b1;
uniform vec3 u_b2;
uniform vec3 u_b3;

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash(i);
    float b = hash(i + vec2(1.0, 0.0));
    float c = hash(i + vec2(0.0, 1.0));
    float d = hash(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}
float blob(vec2 uv, vec2 aspect, vec2 center, vec2 radius) {
    vec2 d = (uv - center) * aspect / radius;
    return exp(-dot(d, d) * 2.2);
}
void main() {
    vec2 uv = v_uv;
    float aspect = u_res.x / max(u_res.y, 1.0);
    vec2 asp = vec2(aspect, 1.0);
    float a = u_phase;
    // Döngüsel organik bükülme; aynı periyotta başa döner.
    vec2 warp = vec2(
        sin(uv.y * 3.2 + a) + 0.5 * sin(uv.y * 5.7 - 2.0 * a),
        cos(uv.x * 3.0 - a) + 0.5 * cos(uv.x * 5.3 + 2.0 * a)
    ) * 0.05;
    vec2 p = uv + warp;
    vec2 c0 = vec2(0.18 + 0.14 * sin(a), 0.24 + 0.12 * cos(a + 0.7));
    vec2 c1 = vec2(0.82 + 0.12 * cos(a + 1.1), 0.22 + 0.13 * sin(a + 1.9));
    vec2 c2 = vec2(0.73 + 0.14 * sin(a + 2.7), 0.78 + 0.11 * cos(a + 1.3));
    vec2 c3 = vec2(0.20 + 0.12 * cos(a + 3.8), 0.82 + 0.12 * sin(a + 3.1));
    vec3 col = u_base;
    col += u_b0 * blob(p, asp, c0, vec2(0.48, 0.56)) * 0.32;
    col += u_b1 * blob(p, asp, c1, vec2(0.46, 0.54)) * 0.28;
    col += u_b2 * blob(p, asp, c2, vec2(0.50, 0.58)) * 0.26;
    col += u_b3 * blob(p, asp, c3, vec2(0.44, 0.52)) * 0.24;
    // Hafif akan doku (çok düşük katkı).
    float n = noise(vec2(uv.x * aspect, uv.y) * 3.0 + vec2(cos(a) * 1.4, sin(a) * 1.4));
    col += (u_b0 + u_b2) * 0.5 * (n - 0.5) * 0.05;
    // Kenarlarda hafif karartma: içerik okunabilirliği için.
    float vig = smoothstep(1.15, 0.35, length((uv - 0.5) * vec2(1.0, 1.12)));
    col *= 0.88 + 0.12 * vig;
    // Bantlanmayı azaltan ince dither.
    float dither = (hash(gl_FragCoord.xy) - 0.5) / 255.0;
    col += vec3(dither);
    fragColor = vec4(max(col, vec3(0.0)), 1.0);
}
"#;

fn shader_log(fns: &GlFns, shader: GlUint) -> String {
    unsafe {
        let mut len: GlInt = 0;
        (fns.get_shaderiv)(shader, GL_INFO_LOG_LENGTH, &mut len);
        let n = len.max(1) as usize;
        let mut buf = vec![0 as GlChar; n];
        let mut written: GlSizei = 0;
        (fns.get_shader_info_log)(shader, n as GlSizei, &mut written, buf.as_mut_ptr());
        if buf.last() != Some(&0) {
            buf.push(0);
        }
        CStr::from_ptr(buf.as_ptr() as *const std::ffi::c_char)
            .to_string_lossy()
            .into_owned()
    }
}

fn program_log(fns: &GlFns, program: GlUint) -> String {
    unsafe {
        let mut len: GlInt = 0;
        (fns.get_programiv)(program, GL_INFO_LOG_LENGTH, &mut len);
        let n = len.max(1) as usize;
        let mut buf = vec![0 as GlChar; n];
        let mut written: GlSizei = 0;
        (fns.get_program_info_log)(program, n as GlSizei, &mut written, buf.as_mut_ptr());
        if buf.last() != Some(&0) {
            buf.push(0);
        }
        CStr::from_ptr(buf.as_ptr() as *const std::ffi::c_char)
            .to_string_lossy()
            .into_owned()
    }
}

fn compile_shader(fns: &GlFns, kind: GlEnum, src: &str) -> Result<GlUint, String> {
    let c = CString::new(src).map_err(|e| e.to_string())?;
    unsafe {
        let sh = (fns.create_shader)(kind);
        if sh == 0 {
            return Err("shader oluşturulamadı".into());
        }
        let ptr = c.as_ptr() as *const GlChar;
        (fns.shader_source)(sh, 1, &ptr, std::ptr::null());
        (fns.compile_shader)(sh);
        let mut ok: GlInt = 0;
        (fns.get_shaderiv)(sh, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let log = shader_log(fns, sh);
            (fns.delete_shader)(sh);
            return Err(format!("shader derlenemedi: {log}"));
        }
        Ok(sh)
    }
}

fn init_program() -> Result<GlProgram, String> {
    let fns = unsafe { GlFns::load() }.ok_or_else(|| "libGL yüklenemedi".to_string())?;
    let vs = compile_shader(&fns, GL_VERTEX_SHADER, VERTEX_SHADER_SRC)?;
    let fs = compile_shader(&fns, GL_FRAGMENT_SHADER, FRAGMENT_SHADER_SRC)?;
    unsafe {
        let program = (fns.create_program)();
        if program == 0 {
            return Err("program oluşturulamadı".into());
        }
        (fns.attach_shader)(program, vs);
        (fns.attach_shader)(program, fs);
        (fns.link_program)(program);
        let mut ok: GlInt = 0;
        (fns.get_programiv)(program, GL_LINK_STATUS, &mut ok);
        if ok == 0 {
            let log = program_log(&fns, program);
            return Err(format!("program bağlanamadı: {log}"));
        }
        (fns.delete_shader)(vs);
        (fns.delete_shader)(fs);
        let loc = |name: &str| -> Result<GlInt, String> {
            let c = CString::new(name).unwrap();
            let l = (fns.get_uniform_location)(program, c.as_ptr());
            if l < 0 {
                Err(format!("uniform bulunamadı: {name}"))
            } else {
                Ok(l)
            }
        };
        let u_phase = loc("u_phase")?;
        let u_res = loc("u_res")?;
        let u_base = loc("u_base")?;
        let u_blobs = [loc("u_b0")?, loc("u_b1")?, loc("u_b2")?, loc("u_b3")?];
        let mut vao: GlUint = 0;
        (fns.gen_vertex_arrays)(1, &mut vao);
        if vao == 0 {
            return Err("VAO oluşturulamadı".into());
        }
        Ok(GlProgram {
            fns,
            program,
            vao,
            u_phase,
            u_res,
            u_base,
            u_blobs,
        })
    }
}

// --- Widget / durum ---

#[derive(Clone)]
pub struct AnimatedBackground {
    container: gtk::Overlay,
    /// Cairo yedeği (GL başarısızsa görünür kalır).
    area: gtk::DrawingArea,
    gl_area: gtk::GLArea,
    state: Rc<RefCell<AnimState>>,
    gl_ready: Rc<Cell<bool>>,
    gl_failed: Rc<Cell<bool>>,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
    enabled: Rc<Cell<bool>>,
}

struct AnimState {
    spec: Option<AnimatedSpec>,
    phase: f64,
    last_tick: Option<Instant>,
    last_cairo_draw: Option<Instant>,
    surface: cairo::ImageSurface,
}

impl AnimatedBackground {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_can_target(false);
        area.set_can_focus(false);
        let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, SURF_W, SURF_H)
            .expect("arka plan yüzeyi oluşturulamadı");
        let state = Rc::new(RefCell::new(AnimState {
            spec: None,
            phase: 0.0,
            last_tick: None,
            last_cairo_draw: None,
            surface,
        }));
        {
            let state = state.clone();
            area.set_draw_func(move |_, cr, w, h| {
                let st = state.borrow();
                if st.spec.is_none() || w <= 0 || h <= 0 {
                    return;
                }
                let _ = cr.save();
                cr.scale(w as f64 / SURF_W as f64, h as f64 / SURF_H as f64);
                let _ = cr.set_source_surface(&st.surface, 0.0, 0.0);
                let _ = cr.source().set_filter(cairo::Filter::Bilinear);
                let _ = cr.paint();
                let _ = cr.restore();
            });
        }

        let gl_area = gtk::GLArea::new();
        gl_area.set_hexpand(true);
        gl_area.set_vexpand(true);
        gl_area.set_halign(gtk::Align::Fill);
        gl_area.set_valign(gtk::Align::Fill);
        gl_area.set_can_target(false);
        gl_area.set_can_focus(false);
        gl_area.set_has_depth_buffer(false);
        gl_area.set_required_version(3, 3);
        gl_area.set_visible(false);

        let gl_prog: Rc<RefCell<Option<GlProgram>>> = Rc::new(RefCell::new(None));
        let gl_ready = Rc::new(Cell::new(false));
        let gl_failed = Rc::new(Cell::new(false));

        {
            let failed = gl_failed.clone();
            let gl_area_c = gl_area.clone();
            gl_area.connect_realize(move |a| {
                if let Some(err) = a.error() {
                    eprintln!("[TEMA] GL bağlamı kurulamadı, Cairo yedeği kullanılacak: {err}");
                    failed.set(true);
                    gl_area_c.set_visible(false);
                }
            });
        }
        {
            let gl_prog = gl_prog.clone();
            let gl_ready = gl_ready.clone();
            let gl_failed = gl_failed.clone();
            let fallback = area.clone();
            let state_c = state.clone();
            gl_area.connect_render(move |a, _ctx| {
                if gl_failed.get() {
                    return glib::Propagation::Stop;
                }
                a.make_current();
                let mut gs = gl_prog.borrow_mut();
                if gs.is_none() {
                    match init_program() {
                        Ok(p) => *gs = Some(p),
                        Err(e) => {
                            eprintln!(
                                "[TEMA] GL arka plan başlatılamadı, Cairo yedeği kullanılacak: {e}"
                            );
                            gl_failed.set(true);
                            drop(gs);
                            a.set_visible(false);
                            return glib::Propagation::Stop;
                        }
                    }
                }
                let Some(prog) = gs.as_ref() else {
                    return glib::Propagation::Stop;
                };
                let (spec, phase) = {
                    let st = state_c.borrow();
                    (st.spec, st.phase)
                };
                let Some(spec) = spec else {
                    return glib::Propagation::Stop;
                };
                let scale = a.scale_factor().max(1);
                let vw = (a.width().max(1) * scale) as GlSizei;
                let vh = (a.height().max(1) * scale) as GlSizei;
                let (br, bg, bb) = hex_rgb_f32(spec.base);
                unsafe {
                    let f = &prog.fns;
                    (f.viewport)(0, 0, vw, vh);
                    (f.clear_color)(br, bg, bb, 1.0);
                    (f.clear)(GL_COLOR_BUFFER_BIT);
                    (f.use_program)(prog.program);
                    (f.uniform1f)(prog.u_phase, (phase * std::f64::consts::TAU) as f32);
                    (f.uniform2f)(prog.u_res, vw as f32, vh as f32);
                    (f.uniform3f)(prog.u_base, br, bg, bb);
                    for (i, color) in spec.blobs.iter().enumerate() {
                        let (r, g, b) = hex_rgb_f32(color);
                        (f.uniform3f)(prog.u_blobs[i], r, g, b);
                    }
                    (f.bind_vertex_array)(prog.vao);
                    (f.draw_arrays)(GL_TRIANGLES, 0, 3);
                }
                if !gl_ready.replace(true) {
                    fallback.set_visible(false);
                }
                glib::Propagation::Stop
            });
        }

        let container = gtk::Overlay::new();
        container.set_hexpand(true);
        container.set_vexpand(true);
        container.set_can_target(false);
        container.set_can_focus(false);
        container.set_child(Some(&area));
        container.add_overlay(&gl_area);

        Self {
            container,
            area,
            gl_area,
            state,
            gl_ready,
            gl_failed,
            timer: Rc::new(RefCell::new(None)),
            enabled: Rc::new(Cell::new(true)),
        }
    }

    pub fn widget(&self) -> &gtk::Overlay {
        &self.container
    }

    /// Ayarlardaki "Animasyonlu Tema Arka Planı" anahtarı.
    pub fn set_enabled(&self, enabled: bool) {
        if self.enabled.replace(enabled) != enabled {
            {
                let mut st = self.state.borrow_mut();
                st.phase = 0.0;
                st.last_tick = None;
                st.last_cairo_draw = None;
                if !self.gl_ready.get() {
                    render_surface(&mut st);
                }
            }
            if self.gl_ready.get() {
                self.gl_area.queue_render();
            } else {
                self.area.queue_draw();
            }
        }
    }

    /// Tema değişince arka planı günceller; animasyonluysa zamanlayıcıyı başlatır.
    pub fn apply_theme(&self, theme_id: &str) {
        let spec = crate::theme::animated_spec(theme_id);
        {
            let mut st = self.state.borrow_mut();
            st.spec = spec;
            st.phase = 0.0;
            st.last_tick = None;
            st.last_cairo_draw = None;
            if spec.is_some() {
                render_surface(&mut st);
            }
        }
        if spec.is_none() {
            self.gl_area.set_visible(false);
            self.area.queue_draw();
            if let Some(id) = self.timer.borrow_mut().take() {
                id.remove();
            }
            return;
        }
        if self.gl_ready.get() {
            self.area.set_visible(false);
        } else {
            self.area.set_visible(true);
        }
        self.area.queue_draw();
        if !self.gl_failed.get() {
            self.gl_area.set_visible(true);
            self.gl_area.queue_render();
        }
        if self.timer.borrow().is_some() {
            return;
        }
        let state = self.state.clone();
        let enabled = self.enabled.clone();
        let area = self.area.clone();
        let gl_area = self.gl_area.clone();
        let gl_ready = self.gl_ready.clone();
        let id = glib::timeout_add_local(Duration::from_millis(FRAME_MS), move || {
            if !enabled.get() || !crate::theme::animations_enabled() {
                let mut st = state.borrow_mut();
                if st.last_tick.is_some() || st.phase != 0.0 {
                    st.phase = 0.0;
                    st.last_tick = None;
                    st.last_cairo_draw = None;
                    let gl = gl_ready.get();
                    if !gl {
                        render_surface(&mut st);
                    }
                    drop(st);
                    if gl {
                        gl_area.queue_render();
                    } else {
                        area.queue_draw();
                    }
                }
                return glib::ControlFlow::Continue;
            }
            // Yalnızca pencere görünmezken (minimize/örtülü) duraklat;
            // odak başka penceredeyken de akmaya devam eder.
            let mapped = area.is_mapped() || gl_area.is_mapped();
            if !mapped {
                state.borrow_mut().last_tick = None;
                return glib::ControlFlow::Continue;
            }
            let now = Instant::now();
            let mut st = state.borrow_mut();
            let Some(spec) = st.spec else {
                return glib::ControlFlow::Continue;
            };
            let dt = st
                .last_tick
                .map(|t| now.saturating_duration_since(t).as_secs_f64())
                .unwrap_or(0.0)
                .min(0.15);
            st.last_tick = Some(now);
            if dt <= 0.0 {
                return glib::ControlFlow::Continue;
            }
            st.phase = (st.phase + dt / spec.period_secs).fract();
            let gl = gl_ready.get();
            let mut cairo_draw = false;
            if !gl {
                let due = st
                    .last_cairo_draw
                    .map(|t| now.saturating_duration_since(t).as_millis() >= CAIRO_MIN_MS)
                    .unwrap_or(true);
                if due {
                    st.last_cairo_draw = Some(now);
                    render_surface(&mut st);
                    cairo_draw = true;
                }
            }
            drop(st);
            if gl {
                gl_area.queue_render();
            } else if cairo_draw {
                area.queue_draw();
            }
            glib::ControlFlow::Continue
        });
        *self.timer.borrow_mut() = Some(id);
    }
}

impl Default for AnimatedBackground {
    fn default() -> Self {
        Self::new()
    }
}

fn render_surface(st: &mut AnimState) {
    let Some(spec) = st.spec else {
        return;
    };
    let Ok(cr) = cairo::Context::new(&st.surface) else {
        return;
    };
    draw_scene(&cr, SURF_W as f64, SURF_H as f64, spec, st.phase);
    st.surface.flush();
}

fn hex_rgb_f32(hex: &str) -> (f32, f32, f32) {
    let h = hex.trim_start_matches('#');
    let parse = |i: usize| {
        if h.len() >= i + 2 {
            u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0
        } else {
            0.0
        }
    };
    (parse(0), parse(2), parse(4))
}

fn draw_scene(cr: &cairo::Context, w: f64, h: f64, spec: AnimatedSpec, phase: f64) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let (br, bg, bb) = hex_rgb_f32(spec.base);
    cr.set_operator(cairo::Operator::Source);
    cr.set_source_rgb(br as f64, bg as f64, bb as f64);
    let _ = cr.paint();
    cr.set_operator(cairo::Operator::Add);

    // (cx, cy, ax, ay, faz, rx, ry, alfa): tümü tek periyotta kapalı döngü.
    const BLOBS: [(f64, f64, f64, f64, f64, f64, f64, f64); 4] = [
        (0.18, 0.22, 0.14, 0.12, 0.0, 0.58, 0.68, 0.30),
        (0.82, 0.20, 0.12, 0.13, 1.7, 0.54, 0.64, 0.27),
        (0.72, 0.78, 0.14, 0.11, 3.1, 0.60, 0.66, 0.25),
        (0.20, 0.82, 0.12, 0.12, 4.6, 0.52, 0.60, 0.23),
    ];
    let tau = std::f64::consts::TAU;
    let a = phase * tau;
    for (i, color) in spec.blobs.iter().enumerate() {
        let (r, g, b) = hex_rgb_f32(color);
        let (cx, cy, ax, ay, ph, rx, ry, alpha) = BLOBS[i];
        let x = (cx + ax * (a + ph).sin() + ax * 0.45 * (2.0 * a + ph * 0.7).sin()) * w;
        let y = (cy + ay * (a + ph + 1.1).cos() + ay * 0.40 * (2.0 * a + ph * 1.3).cos()) * h;
        let rx = rx * w * (1.0 + 0.06 * (a + ph).sin());
        let ry = ry * h * (1.0 + 0.06 * (a + ph).cos());
        let grad = cairo::RadialGradient::new(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
        grad.add_color_stop_rgba(0.0, r as f64, g as f64, b as f64, alpha);
        grad.add_color_stop_rgba(0.45, r as f64, g as f64, b as f64, alpha * 0.42);
        grad.add_color_stop_rgba(1.0, r as f64, g as f64, b as f64, 0.0);
        let _ = cr.save();
        cr.translate(x, y);
        cr.scale(rx, ry);
        let _ = cr.set_source(&grad);
        let _ = cr.paint();
        let _ = cr.restore();
    }
    cr.set_operator(cairo::Operator::Over);
}

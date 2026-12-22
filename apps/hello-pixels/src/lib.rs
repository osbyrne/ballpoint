//! Interactive animated framebuffer app compiled to zero-authority Wasm.
//!
//! Move the pointer to guide the glow, click to emit ripples, and press 1/2/3
//! or Space to cycle color palettes.

use std::sync::Mutex;

use ballpoint_sdk::{
    BufferHandle, KEY_CODE_SPACE, KEY_DOWN, POINTER_DOWN, POINTER_MOVE, set_tab_title,
};

const MAX_W: u32 = 360;
const MAX_H: u32 = 220;

#[derive(Clone, Copy)]
struct Ripple {
    x: f32,
    y: f32,
    age: f32,
}

struct App {
    buf: Option<BufferHandle>,
    w: u32,
    h: u32,
    pixels: Vec<u8>,
    time: f32,
    pointer_x: f32,
    pointer_y: f32,
    pointer_active: bool,
    palette: usize,
    ripples: Vec<Ripple>,
}

impl App {
    const fn new() -> Self {
        Self {
            buf: None,
            w: 0,
            h: 0,
            pixels: Vec::new(),
            time: 0.0,
            pointer_x: 0.5,
            pointer_y: 0.5,
            pointer_active: false,
            palette: 0,
            ripples: Vec::new(),
        }
    }

    fn ensure_buffer(&mut self, view_w: u32, view_h: u32) {
        let aspect = (view_w.max(1) as f32) / (view_h.max(1) as f32);
        let (target_w, target_h) = if aspect >= (MAX_W as f32 / MAX_H as f32) {
            (MAX_W, ((MAX_W as f32 / aspect).round() as u32).clamp(120, MAX_H))
        } else {
            (((MAX_H as f32 * aspect).round() as u32).clamp(160, MAX_W), MAX_H)
        };

        if self.w == target_w && self.h == target_h && self.buf.is_some() {
            return;
        }
        if let Some(old) = self.buf.take() {
            old.destroy();
        }
        self.w = target_w;
        self.h = target_h;
        self.pixels.resize((target_w * target_h * 4) as usize, 255);
        self.buf = BufferHandle::create(target_w, target_h);
    }

    fn render(&mut self, view_w: u32, view_h: u32, dt_ms: u32) {
        self.ensure_buffer(view_w, view_h);
        let dt = (dt_ms as f32 / 1000.0).clamp(0.0, 0.1);
        self.time += dt;

        for r in &mut self.ripples {
            r.age += dt;
        }
        self.ripples.retain(|r| r.age < 2.2);

        let w = self.w;
        let h = self.h;
        let wf = w as f32;
        let hf = h as f32;
        let aspect = wf / hf;
        let t = self.time;

        let palettes: [([f32; 3], [f32; 3], [f32; 3]); 3] = [
            // Indigo / Cyan / Coral
            ([18.0, 22.0, 42.0], [56.0, 189.0, 248.0], [251.0, 113.0, 133.0]),
            // Emerald / Mint / Gold
            ([12.0, 28.0, 24.0], [52.0, 211.0, 153.0], [250.0, 204.0, 21.0]),
            // Obsidian / Violet / Amber
            ([24.0, 16.0, 38.0], [167.0, 139.0, 250.0], [251.0, 146.0, 60.0]),
        ];
        let (base, mid, hi) = palettes[self.palette % palettes.len()];

        // Precompute 1D wave components to keep per-frame fuel usage tiny.
        let mut sin_x = [0.0f32; MAX_W as usize];
        let mut u_vals = [0.0f32; MAX_W as usize];
        for x in 0..w as usize {
            let u = x as f32 / wf;
            u_vals[x] = u;
            sin_x[x] = (u * 7.0 + t * 1.4).sin();
        }

        let (glow_u, glow_v, glow_strength, glow_r2) = if self.pointer_active {
            (self.pointer_x, self.pointer_y, 0.85f32, 0.28f32 * 0.28f32)
        } else {
            (
                0.5 + 0.24 * (t * 0.8).cos(),
                0.5 + 0.18 * (t * 1.1).sin(),
                0.72f32,
                0.26f32 * 0.26f32,
            )
        };
        let inv_glow_r2 = 1.0 / glow_r2;

        // Precompute ripple ring bounds (avoid sqrt outside the thin ring band).
        let mut ripple_params = [(0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32); 12];
        let ripple_count = self.ripples.len().min(12);
        for (i, rip) in self.ripples.iter().take(ripple_count).enumerate() {
            let radius = rip.age * 0.55;
            let band = 0.028f32;
            let min_r = (radius - band).max(0.0);
            let max_r = radius + band;
            let fade = (1.0 - rip.age / 2.2).clamp(0.0, 1.0);
            ripple_params[i] = (rip.x, rip.y, radius, min_r * min_r, max_r * max_r, fade);
        }

        for y in 0..h {
            let v = y as f32 / hf;
            let w2 = (v * 6.0 - t * 1.1).cos();
            let y_grid = y % 20 == 0;
            let dv_glow = v - glow_v;
            let dv_glow2 = dv_glow * dv_glow;

            for x in 0..w {
                let u = u_vals[x as usize];
                let w1 = sin_x[x as usize];
                let wave = ((w1 + w2) * 0.25 + 0.5).clamp(0.0, 1.0);

                // Smooth radial glow without sqrt.
                let du = (u - glow_u) * aspect;
                let d2 = du * du + dv_glow2;
                let glow = if d2 < glow_r2 {
                    let k = 1.0 - d2 * inv_glow_r2;
                    k * k * glow_strength
                } else {
                    0.0
                };

                // Click ripples (only compute sqrt inside the thin ring annulus).
                let mut ring = 0.0f32;
                for &(rx, ry, radius, min_r2, max_r2, fade) in &ripple_params[..ripple_count] {
                    let rdv = v - ry;
                    let rdv2 = rdv * rdv;
                    if rdv2 > max_r2 {
                        continue;
                    }
                    let rdu = (u - rx) * aspect;
                    let rd2 = rdu * rdu + rdv2;
                    if rd2 >= min_r2 && rd2 <= max_r2 {
                        let rd = rd2.sqrt();
                        let band = (1.0 - ((rd - radius).abs() / 0.028)).clamp(0.0, 1.0);
                        ring += band * fade;
                    }
                }
                if ring > 1.0 {
                    ring = 1.0;
                }

                let grid = if y_grid || x % 20 == 0 { 0.05 } else { 0.0 };
                let hi_mix = glow + ring * 0.9;

                let r = base[0] + (mid[0] - base[0]) * wave * 0.72 + (hi[0] - mid[0]) * hi_mix + grid * 180.0;
                let g = base[1] + (mid[1] - base[1]) * wave * 0.72 + (hi[1] - mid[1]) * hi_mix + grid * 200.0;
                let b = base[2] + (mid[2] - base[2]) * wave * 0.72 + (hi[2] - mid[2]) * hi_mix + grid * 230.0;

                let idx = ((y * w + x) * 4) as usize;
                self.pixels[idx] = r.clamp(0.0, 255.0) as u8;
                self.pixels[idx + 1] = g.clamp(0.0, 255.0) as u8;
                self.pixels[idx + 2] = b.clamp(0.0, 255.0) as u8;
                self.pixels[idx + 3] = 255;
            }
        }

        if let Some(buf) = self.buf {
            buf.write_all(&self.pixels);
            buf.present();
        }
    }
}

static STATE: Mutex<App> = Mutex::new(App::new());

#[unsafe(no_mangle)]
pub extern "C" fn bp_init(width: u32, height: u32) {
    set_tab_title("Hello Pixels");
    if let Ok(mut app) = STATE.lock() {
        app.ensure_buffer(width, height);
        app.ripples.push(Ripple { x: 0.5, y: 0.5, age: 0.15 });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_frame(width: u32, height: u32, dt_ms: u32) {
    if let Ok(mut app) = STATE.lock() {
        app.render(width, height, dt_ms);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_pointer(kind: u32, x: f32, y: f32, _button: u32) {
    if let Ok(mut app) = STATE.lock() {
        let px = x.clamp(0.0, 1.0);
        let py = y.clamp(0.0, 1.0);
        app.pointer_x = px;
        app.pointer_y = py;
        app.pointer_active = true;
        if kind == POINTER_DOWN {
            if app.ripples.len() >= 12 {
                app.ripples.remove(0);
            }
            app.ripples.push(Ripple {
                x: px,
                y: py,
                age: 0.0,
            });
        } else if kind == POINTER_MOVE {
            // Pointer tracked smoothly in next frame.
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_key(kind: u32, code: u32, ch: u32) {
    if kind != KEY_DOWN {
        return;
    }
    if let Ok(mut app) = STATE.lock() {
        if code == KEY_CODE_SPACE {
            app.palette = (app.palette + 1) % 3;
        } else if let Some(c) = char::from_u32(ch) {
            match c {
                '1' => app.palette = 0,
                '2' => app.palette = 1,
                '3' => app.palette = 2,
                ' ' => app.palette = (app.palette + 1) % 3,
                _ => {}
            }
        }
    }
}

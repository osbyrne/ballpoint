//! Interactive zero-authority drawing pad compiled to Wasm.
//!
//! Click and drag to paint, click the top color swatches (or press 1-6) to pick
//! a color, and press C to clear the canvas.

use std::sync::Mutex;

use ballpoint_sdk::{
    BufferHandle, KEY_DOWN, POINTER_DOWN, POINTER_MOVE, POINTER_UP, set_tab_title,
};

const CANVAS_W: u32 = 480;
const CANVAS_H: u32 = 300;
const TOOLBAR_H: u32 = 28;

const SWATCHES: [[u8; 4]; 6] = [
    [248, 250, 252, 255], // Chalk white
    [56, 189, 248, 255],  // Sky cyan
    [251, 113, 133, 255], // Coral
    [52, 211, 153, 255],  // Mint
    [250, 204, 21, 255],  // Amber
    [167, 139, 250, 255], // Violet
];

struct PaintApp {
    buf: Option<BufferHandle>,
    pixels: Vec<u8>,
    drawing: bool,
    last_pos: Option<(i32, i32)>,
    color_idx: usize,
    brush_radius: i32,
    dirty: bool,
}

impl PaintApp {
    const fn new() -> Self {
        Self {
            buf: None,
            pixels: Vec::new(),
            drawing: false,
            last_pos: None,
            color_idx: 1,
            brush_radius: 4,
            dirty: true,
        }
    }

    fn init_canvas(&mut self) {
        if self.buf.is_none() {
            self.pixels = vec![0u8; (CANVAS_W * CANVAS_H * 4) as usize];
            self.buf = BufferHandle::create(CANVAS_W, CANVAS_H);
            self.clear_canvas();
            // Draw a welcoming starter wave so the canvas isn't blank on first load.
            for i in 0..160 {
                let t = i as f32 / 159.0;
                let x = (80.0 + t * 320.0) as i32;
                let y = (165.0 + (t * 8.0).sin() * 36.0) as i32;
                self.stamp_circle(x, y, 4, SWATCHES[1]);
            }
            self.dirty = true;
        }
    }

    fn clear_canvas(&mut self) {
        for y in 0..CANVAS_H {
            for x in 0..CANVAS_W {
                let idx = ((y * CANVAS_W + x) * 4) as usize;
                let is_dot = y >= TOOLBAR_H && x % 16 == 0 && y % 16 == 0;
                let col = if is_dot {
                    [42, 47, 62, 255]
                } else {
                    [20, 23, 32, 255]
                };
                self.pixels[idx..idx + 4].copy_from_slice(&col);
            }
        }
        self.draw_toolbar();
        self.dirty = true;
    }

    fn draw_toolbar(&mut self) {
        for y in 0..TOOLBAR_H {
            for x in 0..CANVAS_W {
                let idx = ((y * CANVAS_W + x) * 4) as usize;
                let col = if y == TOOLBAR_H - 1 {
                    [52, 58, 76, 255]
                } else {
                    [28, 32, 44, 255]
                };
                self.pixels[idx..idx + 4].copy_from_slice(&col);
            }
        }

        for (i, swatch) in SWATCHES.iter().enumerate() {
            let x0: u32 = 12 + (i as u32) * 32;
            let y0: u32 = 5;
            let size: u32 = 18;
            let selected = i == self.color_idx;
            for y in y0.saturating_sub(2)..(y0 + size + 2).min(TOOLBAR_H - 1) {
                for x in x0.saturating_sub(2)..(x0 + size + 2).min(CANVAS_W) {
                    let inside = x >= x0 && x < x0 + size && y >= y0 && y < y0 + size;
                    let idx = ((y * CANVAS_W + x) * 4) as usize;
                    if inside {
                        self.pixels[idx..idx + 4].copy_from_slice(swatch);
                    } else if selected {
                        self.pixels[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
    }

    fn stamp_circle(&mut self, cx: i32, cy: i32, r: i32, color: [u8; 4]) {
        let r2 = r * r;
        for dy in -r..=r {
            let y = cy + dy;
            if y < TOOLBAR_H as i32 || y >= CANVAS_H as i32 {
                continue;
            }
            for dx in -r..=r {
                if dx * dx + dy * dy > r2 {
                    continue;
                }
                let x = cx + dx;
                if x < 0 || x >= CANVAS_W as i32 {
                    continue;
                }
                let idx = ((y as u32 * CANVAS_W + x as u32) * 4) as usize;
                self.pixels[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }

    fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        let color = SWATCHES[self.color_idx];
        let r = self.brush_radius;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = (x0 as f32 + (x1 - x0) as f32 * t) as i32;
            let y = (y0 as f32 + (y1 - y0) as f32 * t) as i32;
            self.stamp_circle(x, y, r, color);
        }
        self.dirty = true;
    }

    fn present_if_dirty(&mut self) {
        self.init_canvas();
        if !self.dirty {
            return;
        }
        if let Some(buf) = self.buf {
            buf.write_all(&self.pixels);
            buf.present();
            self.dirty = false;
        }
    }
}

static APP: Mutex<PaintApp> = Mutex::new(PaintApp::new());

#[unsafe(no_mangle)]
pub extern "C" fn bp_init(_width: u32, _height: u32) {
    set_tab_title("Paint Pad");
    if let Ok(mut app) = APP.lock() {
        app.init_canvas();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_frame(_width: u32, _height: u32, _dt_ms: u32) {
    if let Ok(mut app) = APP.lock() {
        app.present_if_dirty();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_pointer(kind: u32, nx: f32, ny: f32, _button: u32) {
    if let Ok(mut app) = APP.lock() {
        app.init_canvas();
        let px = (nx.clamp(0.0, 1.0) * (CANVAS_W as f32 - 1.0)) as i32;
        let py = (ny.clamp(0.0, 1.0) * (CANVAS_H as f32 - 1.0)) as i32;
        match kind {
            POINTER_DOWN => {
                if py < TOOLBAR_H as i32 {
                    for i in 0..SWATCHES.len() {
                        let x0 = 10 + (i as i32) * 32;
                        if px >= x0 && px <= x0 + 22 {
                            app.color_idx = i;
                            app.draw_toolbar();
                            app.dirty = true;
                            return;
                        }
                    }
                    return;
                }
                app.drawing = true;
                app.last_pos = Some((px, py));
                app.draw_line(px, py, px, py);
            }
            POINTER_MOVE => {
                if app.drawing {
                    if let Some((lx, ly)) = app.last_pos {
                        app.draw_line(lx, ly, px, py);
                    }
                    app.last_pos = Some((px, py));
                }
            }
            POINTER_UP => {
                app.drawing = false;
                app.last_pos = None;
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_key(kind: u32, _code: u32, ch: u32) {
    if kind != KEY_DOWN {
        return;
    }
    if let Ok(mut app) = APP.lock() {
        app.init_canvas();
        if let Some(c) = char::from_u32(ch) {
            match c {
                '1'..='6' => {
                    app.color_idx = (c as usize) - ('1' as usize);
                    app.draw_toolbar();
                    app.dirty = true;
                }
                'c' | 'C' => app.clear_canvas(),
                '+' | '=' => app.brush_radius = (app.brush_radius + 1).min(16),
                '-' => app.brush_radius = (app.brush_radius - 1).max(1),
                _ => {}
            }
        }
    }
}

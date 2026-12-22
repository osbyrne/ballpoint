//! Ballpoint browser shell compiled as a zero-authority WebAssembly app.
//!
//! Runs inside native Ballpoint (recursive Wasm containers) or inside Chrome's
//! WebAssembly + Canvas host, spawning and compositing child Wasm sandboxes
//! through the host's `ballpoint::sandbox_*` capabilities.

mod font;

use std::sync::Mutex;

use ballpoint_sdk::{
    BufferHandle, KEY_DOWN, POINTER_DOWN, POINTER_MOVE, POINTER_UP, SandboxHandle,
    nesting_depth, set_tab_title,
};

const MAX_W: u32 = 640;
const MAX_H: u32 = 420;
const TAB_BAR_H: u32 = 24;
const TOOLBAR_H: u32 = 24;
const CHROME_H: u32 = TAB_BAR_H + TOOLBAR_H;
const BORDER_PX: u32 = 2;

#[derive(Clone, Copy)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

impl Rect {
    fn contains(self, px: u32, py: u32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

struct ShellTab {
    label: String,
    target: Option<String>,
    sandbox: Option<SandboxHandle>,
    error: Option<String>,
    info_line: String,
}

impl ShellTab {
    fn new_blank() -> Self {
        Self {
            label: "New tab".to_string(),
            target: None,
            sandbox: None,
            error: None,
            info_line: String::new(),
        }
    }

    fn close_sandbox(&mut self) {
        if let Some(sb) = self.sandbox.take() {
            sb.destroy();
        }
    }
}

struct ShellApp {
    buf: Option<BufferHandle>,
    w: u32,
    h: u32,
    pixels: Vec<u8>,
    depth: u32,
    tabs: Vec<ShellTab>,
    active_idx: usize,
    pointer_in_viewport: bool,
    pointer_down_in_viewport: bool,
    chrome_dirty: bool,
    frame_counter: u64,
}

impl ShellApp {
    const fn new() -> Self {
        Self {
            buf: None,
            w: 0,
            h: 0,
            pixels: Vec::new(),
            depth: 0,
            tabs: Vec::new(),
            active_idx: 0,
            pointer_in_viewport: false,
            pointer_down_in_viewport: false,
            chrome_dirty: true,
            frame_counter: 0,
        }
    }

    fn init(&mut self, view_w: u32, view_h: u32) {
        self.depth = nesting_depth();
        if self.depth == 0 {
            set_tab_title("Ballpoint (Wasm)");
        } else {
            let title = format!("Ballpoint (depth {})", self.depth);
            set_tab_title(&title);
        }
        if self.tabs.is_empty() {
            self.tabs.push(ShellTab::new_blank());
            self.active_idx = 0;
        }
        self.ensure_buffer(view_w, view_h);
        self.chrome_dirty = true;
    }

    fn ensure_buffer(&mut self, view_w: u32, view_h: u32) {
        let aspect = (view_w.max(1) as f32) / (view_h.max(1) as f32);
        let (target_w, target_h) = if aspect >= (MAX_W as f32 / MAX_H as f32) {
            (MAX_W, ((MAX_W as f32 / aspect).round() as u32).clamp(180, MAX_H))
        } else {
            (((MAX_H as f32 * aspect).round() as u32).clamp(240, MAX_W), MAX_H)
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
        self.chrome_dirty = true;
    }

    fn viewport_rect(&self) -> Rect {
        let x = BORDER_PX;
        let y = CHROME_H + BORDER_PX;
        let w = self.w.saturating_sub(BORDER_PX * 2).max(1);
        let h = self.h.saturating_sub(CHROME_H + BORDER_PX * 2).max(1);
        Rect { x, y, w, h }
    }

    fn accent_color(&self) -> [u8; 4] {
        const PALETTE: [[u8; 4]; 6] = [
            [56, 189, 248, 255],  // cyan (depth 0)
            [52, 211, 153, 255],  // emerald (depth 1)
            [167, 139, 250, 255], // violet (depth 2)
            [251, 191, 36, 255],  // amber (depth 3)
            [251, 113, 133, 255], // coral (depth 4)
            [96, 165, 250, 255],  // blue (depth 5)
        ];
        PALETTE[(self.depth as usize) % PALETTE.len()]
    }

    fn launch_in_active(&mut self, target: &str, display_label: &str) {
        if self.tabs.is_empty() {
            self.tabs.push(ShellTab::new_blank());
            self.active_idx = 0;
        }
        let tab = &mut self.tabs[self.active_idx];
        tab.close_sandbox();
        tab.error = None;
        tab.info_line.clear();
        tab.target = Some(target.to_string());
        tab.label = display_label.to_string();

        match SandboxHandle::spawn(target) {
            Some(sb) => {
                tab.sandbox = Some(sb);
            }
            None => {
                tab.error = Some(if target == "self" {
                    format!("Max nesting depth reached (depth {})", self.depth)
                } else {
                    format!("Could not load {display_label}")
                });
            }
        }
        self.chrome_dirty = true;
    }

    fn reset_active_to_home(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_idx) {
            tab.close_sandbox();
            tab.label = "New tab".to_string();
            tab.target = None;
            tab.error = None;
            tab.info_line.clear();
            self.chrome_dirty = true;
        }
    }

    fn open_new_tab(&mut self) {
        if self.tabs.len() >= 5 {
            return;
        }
        self.tabs.push(ShellTab::new_blank());
        self.active_idx = self.tabs.len() - 1;
        self.chrome_dirty = true;
    }

    fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let mut removed = self.tabs.remove(idx);
        removed.close_sandbox();
        if self.tabs.is_empty() {
            self.tabs.push(ShellTab::new_blank());
            self.active_idx = 0;
        } else if self.active_idx >= self.tabs.len() {
            self.active_idx = self.tabs.len() - 1;
        }
        self.chrome_dirty = true;
    }

    fn tab_rects(&self) -> (Vec<(Rect, Rect)>, Rect) {
        let mut x = 6u32;
        let mut rects = Vec::new();
        let max_tab_w = 104u32;
        for _ in 0..self.tabs.len() {
            let tab_r = Rect {
                x,
                y: 4,
                w: max_tab_w,
                h: TAB_BAR_H - 6,
            };
            let close_r = Rect {
                x: x + max_tab_w - 14,
                y: 5,
                w: 12,
                h: TAB_BAR_H - 8,
            };
            rects.push((tab_r, close_r));
            x += max_tab_w + 4;
        }
        let plus_r = Rect {
            x,
            y: 4,
            w: 18,
            h: TAB_BAR_H - 6,
        };
        (rects, plus_r)
    }

    fn toolbar_buttons(&self) -> [(Rect, &'static str, &'static str); 4] {
        let y = TAB_BAR_H + 4;
        let h = TOOLBAR_H - 8;
        [
            (Rect { x: 6, y, w: 92, h }, "Nest Ballpoint", "self"),
            (Rect { x: 102, y, w: 80, h }, "Hello Pixels", "hellopixels"),
            (Rect { x: 186, y, w: 66, h }, "Paint Pad", "paintpad"),
            (Rect { x: 256, y, w: 42, h }, "Home", "home"),
        ]
    }

    fn home_cards(&self) -> [(Rect, &'static str, &'static str, &'static str); 3] {
        let vp = self.viewport_rect();
        let pad = 14u32;
        let gap = 10u32;
        let total_w = vp.w.saturating_sub(pad * 2).min(460);
        let card_w = (total_w.saturating_sub(gap * 2)) / 3;
        let card_h = 74u32.min(vp.h.saturating_sub(48));
        let start_x = vp.x + (vp.w.saturating_sub(total_w)) / 2;
        let start_y = vp.y + (vp.h.saturating_sub(card_h)) / 2 + 12;

        [
            (
                Rect {
                    x: start_x,
                    y: start_y,
                    w: card_w,
                    h: card_h,
                },
                "Nest Ballpoint",
                "Recursive container",
                "self",
            ),
            (
                Rect {
                    x: start_x + card_w + gap,
                    y: start_y,
                    w: card_w,
                    h: card_h,
                },
                "Hello Pixels",
                "Animated waves",
                "hellopixels",
            ),
            (
                Rect {
                    x: start_x + (card_w + gap) * 2,
                    y: start_y,
                    w: card_w,
                    h: card_h,
                },
                "Paint Pad",
                "Drawing canvas",
                "paintpad",
            ),
        ]
    }

    fn handle_pointer(&mut self, kind: u32, nx: f32, ny: f32, button: u32) {
        if self.w == 0 || self.h == 0 {
            return;
        }
        let px = ((nx.clamp(0.0, 1.0)) * (self.w.saturating_sub(1) as f32)) as u32;
        let py = ((ny.clamp(0.0, 1.0)) * (self.h.saturating_sub(1) as f32)) as u32;
        let vp = self.viewport_rect();
        let in_vp = vp.contains(px, py);
        self.pointer_in_viewport = in_vp;

        if kind == POINTER_DOWN {
            // 1. Tab bar clicks
            if py < TAB_BAR_H {
                let (tab_rects, plus_r) = self.tab_rects();
                if plus_r.contains(px, py) {
                    self.open_new_tab();
                    return;
                }
                for (i, (tab_r, close_r)) in tab_rects.into_iter().enumerate() {
                    if close_r.contains(px, py) && self.tabs.len() > 1 {
                        self.close_tab(i);
                        return;
                    }
                    if tab_r.contains(px, py) {
                        self.active_idx = i;
                        self.chrome_dirty = true;
                        return;
                    }
                }
                return;
            }

            // 2. Toolbar clicks
            if py < CHROME_H {
                for (r, label, target) in self.toolbar_buttons() {
                    if r.contains(px, py) {
                        if target == "home" {
                            self.reset_active_to_home();
                        } else {
                            self.launch_in_active(target, label);
                        }
                        return;
                    }
                }
                return;
            }

            // 3. Home launcher card clicks (when active tab has no running sandbox)
            let has_sandbox = self
                .tabs
                .get(self.active_idx)
                .and_then(|t| t.sandbox)
                .is_some();
            if !has_sandbox {
                for (r, label, _desc, target) in self.home_cards() {
                    if r.contains(px, py) {
                        self.launch_in_active(target, label);
                        return;
                    }
                }
                return;
            }

            self.pointer_down_in_viewport = in_vp;
        } else if kind == POINTER_UP {
            let was_down = self.pointer_down_in_viewport;
            self.pointer_down_in_viewport = false;
            if !in_vp && !was_down {
                return;
            }
        } else if kind == POINTER_MOVE && !in_vp && !self.pointer_down_in_viewport {
            return;
        }

        // Forward normalized pointer coordinates inside the viewport to the active child sandbox.
        if let Some(sb) = self.tabs.get(self.active_idx).and_then(|t| t.sandbox) {
            let cx = ((px.saturating_sub(vp.x)) as f32 / (vp.w.max(1) as f32)).clamp(0.0, 1.0);
            let cy = ((py.saturating_sub(vp.y)) as f32 / (vp.h.max(1) as f32)).clamp(0.0, 1.0);
            sb.send_pointer(kind, cx, cy, button);
        }
    }

    fn handle_key(&mut self, kind: u32, code: u32, codepoint: u32) {
        if let Some(sb) = self.tabs.get(self.active_idx).and_then(|t| t.sandbox) {
            sb.send_key(kind, code, codepoint);
            return;
        }
        if kind != KEY_DOWN {
            return;
        }
        if let Some(c) = char::from_u32(codepoint) {
            match c {
                '1' => self.launch_in_active("self", "Nest Ballpoint"),
                '2' => self.launch_in_active("hellopixels", "Hello Pixels"),
                '3' => self.launch_in_active("paintpad", "Paint Pad"),
                _ => {}
            }
        }
    }

    fn render(&mut self, view_w: u32, view_h: u32, dt_ms: u32) {
        self.ensure_buffer(view_w, view_h);
        if self.tabs.is_empty() {
            self.tabs.push(ShellTab::new_blank());
        }
        self.frame_counter = self.frame_counter.wrapping_add(1);

        let vp = self.viewport_rect();
        let active_sb = self.tabs[self.active_idx].sandbox;

        // Tick child sandbox if active.
        if let Some(sb) = active_sb {
            let ok = sb.tick_frame(vp.w, vp.h, dt_ms);
            if !ok {
                let tab = &mut self.tabs[self.active_idx];
                tab.error = Some("Child container trapped".to_string());
                tab.close_sandbox();
                self.chrome_dirty = true;
            } else if self.frame_counter % 15 == 1 {
                let mut info_buf = [0u8; 128];
                if let Some(raw) = sb.read_info(&mut info_buf) {
                    let mut parts = raw.split('|');
                    let title = parts.next().unwrap_or("Wasm");
                    let hash = parts.next().unwrap_or("");
                    let us = parts.next().unwrap_or("0");
                    let short_hash = &hash[..6.min(hash.len())];
                    let tab = &mut self.tabs[self.active_idx];
                    if !title.is_empty() {
                        tab.label = title.to_string();
                    }
                    tab.info_line = format!("{short_hash} · {us}us");
                    self.chrome_dirty = true;
                }
            }
        }

        let needs_present = self.chrome_dirty || active_sb.is_some();
        if !needs_present {
            return;
        }

        if self.chrome_dirty {
            self.draw_chrome(vp);
            self.chrome_dirty = false;
        }

        if let Some(buf) = self.buf {
            buf.write_all(&self.pixels);
            if let Some(sb) = self.tabs[self.active_idx].sandbox {
                sb.blit_into(buf, vp.x, vp.y, vp.w, vp.h);
            }
            buf.present();
        }
    }

    fn draw_chrome(&mut self, vp: Rect) {
        let accent = self.accent_color();
        let bg = [13, 15, 22, 255];
        let bar_bg = [18, 21, 32, 255];
        let tab_idle = [23, 27, 40, 255];
        let tab_active = [33, 39, 58, 255];
        let border = [38, 44, 64, 255];
        let text_hi = [240, 244, 252, 255];
        let text_dim = [148, 158, 180, 255];

        self.fill_rect(Rect { x: 0, y: 0, w: self.w, h: self.h }, bg);

        // Top tab bar background
        self.fill_rect(Rect { x: 0, y: 0, w: self.w, h: TAB_BAR_H }, bar_bg);
        self.fill_rect(Rect { x: 0, y: TAB_BAR_H - 1, w: self.w, h: 1 }, border);

        // Tabs + plus button
        let (tab_rects, plus_r) = self.tab_rects();
        for (i, (tab_r, _close_r)) in tab_rects.into_iter().enumerate() {
            let is_active = i == self.active_idx;
            self.fill_rect(tab_r, if is_active { tab_active } else { tab_idle });
            self.stroke_rect(tab_r, if is_active { accent } else { border });
            let dot_color = if self.tabs[i].sandbox.is_some() {
                [52, 211, 153, 255]
            } else {
                text_dim
            };
            self.fill_rect(
                Rect {
                    x: tab_r.x + 5,
                    y: tab_r.y + 6,
                    w: 4,
                    h: 4,
                },
                dot_color,
            );
            let label = truncate(&self.tabs[i].label, 12);
            self.draw_text(
                tab_r.x + 13,
                tab_r.y + 5,
                &label,
                if is_active { text_hi } else { text_dim },
            );
            if self.tabs.len() > 1 {
                self.draw_text(tab_r.x + tab_r.w - 11, tab_r.y + 5, "x", text_dim);
            }
        }
        self.fill_rect(plus_r, tab_idle);
        self.stroke_rect(plus_r, border);
        self.draw_text(plus_r.x + 6, plus_r.y + 5, "+", text_hi);

        // Depth badge right-aligned in tab bar
        let depth_str = format!("Depth {}", self.depth);
        let badge_w = (depth_str.len() as u32) * 6 + 12;
        if self.w > badge_w + 8 {
            let badge_r = Rect {
                x: self.w - badge_w - 6,
                y: 4,
                w: badge_w,
                h: TAB_BAR_H - 8,
            };
            self.fill_rect(badge_r, [20, 26, 40, 255]);
            self.stroke_rect(badge_r, accent);
            self.draw_text(badge_r.x + 6, badge_r.y + 4, &depth_str, accent);
        }

        // Toolbar row
        self.fill_rect(
            Rect {
                x: 0,
                y: TAB_BAR_H,
                w: self.w,
                h: TOOLBAR_H,
            },
            [15, 18, 28, 255],
        );
        self.fill_rect(Rect { x: 0, y: CHROME_H - 1, w: self.w, h: 1 }, border);

        for (r, label, target) in self.toolbar_buttons() {
            let is_nest = target == "self";
            self.fill_rect(r, if is_nest { [22, 34, 48, 255] } else { tab_idle });
            self.stroke_rect(r, if is_nest { accent } else { border });
            self.draw_text(r.x + 5, r.y + 5, label, if is_nest { accent } else { text_hi });
        }

        // Right-aligned live child telemetry in toolbar
        let info = self.tabs[self.active_idx].info_line.clone();
        if !info.is_empty() {
            let tw = (info.len() as u32) * 6;
            if self.w > tw + 310 {
                self.draw_text(self.w - tw - 8, TAB_BAR_H + 9, &info, text_dim);
            }
        }

        // Accent frame around the viewport so each recursion layer is visually clear
        self.stroke_rect(
            Rect {
                x: vp.x.saturating_sub(1),
                y: vp.y.saturating_sub(1),
                w: vp.w + 2,
                h: vp.h + 2,
            },
            accent,
        );

        // If no active child sandbox, draw the New Tab launcher
        if self.tabs[self.active_idx].sandbox.is_none() {
            self.fill_rect(vp, [11, 13, 20, 255]);
            let heading = format!("Ballpoint container · Depth {}", self.depth);
            let hw = (heading.len() as u32) * 6;
            let hx = vp.x + vp.w.saturating_sub(hw) / 2;
            let hy = vp.y + 18;
            self.draw_text(hx, hy, &heading, text_hi);

            let sub = "Click a card to launch an isolated Wasm sandbox";
            let sw = (sub.len() as u32) * 6;
            let sx = vp.x + vp.w.saturating_sub(sw) / 2;
            self.draw_text(sx, hy + 14, sub, text_dim);

            if let Some(err) = self.tabs[self.active_idx].error.clone() {
                let ew = (err.len() as u32) * 6;
                let ex = vp.x + vp.w.saturating_sub(ew) / 2;
                self.draw_text(ex, hy + 28, &err, [251, 113, 133, 255]);
            }

            for (card_r, title, desc, target) in self.home_cards() {
                let is_nest = target == "self";
                self.fill_rect(card_r, [19, 23, 35, 255]);
                self.stroke_rect(card_r, if is_nest { accent } else { border });
                self.fill_rect(
                    Rect {
                        x: card_r.x + 8,
                        y: card_r.y + 10,
                        w: 6,
                        h: 6,
                    },
                    if is_nest { accent } else { [52, 211, 153, 255] },
                );
                let max_chars = ((card_r.w.saturating_sub(16)) / 6) as usize;
                self.draw_text(
                    card_r.x + 8,
                    card_r.y + 26,
                    &truncate(title, max_chars),
                    text_hi,
                );
                self.draw_text(
                    card_r.x + 8,
                    card_r.y + 42,
                    &truncate(desc, max_chars),
                    text_dim,
                );
            }
        }
    }

    fn fill_rect(&mut self, r: Rect, color: [u8; 4]) {
        let x0 = r.x.min(self.w);
        let y0 = r.y.min(self.h);
        let x1 = r.x.saturating_add(r.w).min(self.w);
        let y1 = r.y.saturating_add(r.h).min(self.h);
        for y in y0..y1 {
            let row = (y * self.w) as usize;
            for x in x0..x1 {
                let idx = (row + x as usize) * 4;
                self.pixels[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }

    fn stroke_rect(&mut self, r: Rect, color: [u8; 4]) {
        if r.w == 0 || r.h == 0 {
            return;
        }
        self.fill_rect(Rect { x: r.x, y: r.y, w: r.w, h: 1 }, color);
        self.fill_rect(
            Rect {
                x: r.x,
                y: r.y + r.h - 1,
                w: r.w,
                h: 1,
            },
            color,
        );
        self.fill_rect(Rect { x: r.x, y: r.y, w: 1, h: r.h }, color);
        self.fill_rect(
            Rect {
                x: r.x + r.w - 1,
                y: r.y,
                w: 1,
                h: r.h,
            },
            color,
        );
    }

    fn draw_text(&mut self, mut x: u32, y: u32, text: &str, color: [u8; 4]) {
        for ch in text.chars() {
            if x + 5 >= self.w {
                break;
            }
            let bits = font::glyph(ch);
            for (row, &mask) in bits.iter().enumerate() {
                let py = y + row as u32;
                if py >= self.h {
                    continue;
                }
                for col in 0..5u32 {
                    if (mask & (1 << (4 - col))) != 0 {
                        let px = x + col;
                        if px < self.w {
                            let idx = ((py * self.w + px) * 4) as usize;
                            self.pixels[idx..idx + 4].copy_from_slice(&color);
                        }
                    }
                }
            }
            x += 6;
        }
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else if max_chars > 1 {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('.');
        out
    } else {
        String::new()
    }
}

static STATE: Mutex<ShellApp> = Mutex::new(ShellApp::new());

#[unsafe(no_mangle)]
pub extern "C" fn bp_init(width: u32, height: u32) {
    if let Ok(mut app) = STATE.lock() {
        app.init(width, height);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_frame(width: u32, height: u32, dt_ms: u32) {
    if let Ok(mut app) = STATE.lock() {
        app.render(width, height, dt_ms);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_pointer(kind: u32, x: f32, y: f32, button: u32) {
    if let Ok(mut app) = STATE.lock() {
        app.handle_pointer(kind, x, y, button);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bp_key(kind: u32, code: u32, codepoint: u32) {
    if let Ok(mut app) = STATE.lock() {
        app.handle_key(kind, code, codepoint);
    }
}

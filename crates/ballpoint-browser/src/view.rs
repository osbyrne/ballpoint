//! Rune UI for the Ballpoint browser shell: tabs, URL bar, framebuffer viewport, and inspector.

use ballpoint_core::PointerEventKind;
use rune::tok::{self, radius, space, type_};
use rune::{
    Align, Color, Cursor, Cx, Drag, El, FileDialogOptions, ImageFilter, Key, KeyEvent, Phase,
    SurfaceFit, TextStyle, Tx, col, el, row, spacer, text, text_input,
};

use crate::state::{BrowserState, Tab, TabContent};

const CAPTION: TextStyle = TextStyle::new(11.5, 450.0);
const BADGE: TextStyle = TextStyle::new(11.0, 550.0);

fn bg_shell() -> Color { Color::srgb_u8(13, 15, 22) }
fn bg_chrome() -> Color { Color::srgb_u8(19, 22, 31) }
fn bg_card() -> Color { Color::srgb_u8(26, 30, 42) }
fn bg_card_hover() -> Color { Color::srgb_u8(34, 39, 54) }
fn bg_input() -> Color { Color::srgb_u8(14, 17, 25) }
fn border_subtle() -> Color { Color::srgb_u8(42, 47, 64) }
fn border_strong() -> Color { Color::srgb_u8(64, 72, 96) }
fn text_primary() -> Color { Color::srgb_u8(240, 244, 252) }
fn text_muted() -> Color { Color::srgb_u8(148, 158, 180) }
fn text_dim() -> Color { Color::srgb_u8(106, 116, 138) }
fn accent_cyan() -> Color { Color::srgb_u8(56, 189, 248) }
fn accent_emerald() -> Color { Color::srgb_u8(52, 211, 153) }
fn accent_amber() -> Color { Color::srgb_u8(251, 191, 36) }
fn accent_coral() -> Color { Color::srgb_u8(251, 113, 133) }

fn h_divider() -> El {
    el().w_full().h(1.0).fill(border_subtle())
}

fn v_divider() -> El {
    el().w(1.0).h_full().fill(border_subtle())
}

pub fn view(s: &BrowserState, _cx: &mut Cx<BrowserState>) -> El {
    let mut main_body = row().grow(1.0).min_h(0.0).min_w(0.0).w_full();
    main_body = main_body.child(viewport(s));
    if s.inspector_open {
        main_body = main_body.child(v_divider()).child(inspector_drawer(s));
    }

    col()
        .w_full()
        .h_full()
        .fill(bg_shell())
        .child(tab_strip(s))
        .child(h_divider())
        .child(nav_bar(s))
        .child(h_divider())
        .child(main_body)
        .on_drop_files(|s: &mut BrowserState, files, _| {
            if let Some(first) = files.first() {
                s.open_local_path(first);
            }
        })
}

fn tab_strip(s: &BrowserState) -> El {
    let mut strip = row()
        .key("tab-strip")
        .w_full()
        .h(38.0)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .fill(bg_shell());

    for (i, tab) in s.tabs.iter().enumerate() {
        strip = strip.child(tab_pill(tab, i, i == s.active_idx));
    }

    let add_tab = el()
        .key("new-tab-btn")
        .role("button")
        .label("New tab")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(26.0, 26.0)
        .center()
        .radius(radius::SM)
        .fill(Color::TRANSPARENT)
        .hover(bg_card_hover())
        .on_press(|s: &mut BrowserState, tx: &mut Tx| {
            s.open_new_tab();
            tx.focus("url-input", false);
        })
        .child(text("+").font(type_::BODY).color(text_muted()));

    let sandbox_pill = row()
        .key("sandbox-pill")
        .px(9.0)
        .py(3.0)
        .gap(6.0)
        .items_center()
        .radius(999.0)
        .fill(bg_chrome())
        .border(1.0, border_subtle())
        .child(el().size(6.0, 6.0).radius(3.0).fill(accent_emerald()))
        .child(
            text("Zero-authority Wasm")
                .font(BADGE)
                .color(text_muted()),
        );

    strip.child(add_tab).child(spacer()).child(sandbox_pill)
}

fn tab_pill(tab: &Tab, index: usize, active: bool) -> El {
    let dot_color = if tab.is_running() {
        accent_emerald()
    } else if tab.is_error() {
        accent_coral()
    } else {
        text_dim()
    };

    let close_btn = el()
        .key(format!("tab-close-{}", tab.id))
        .role("button")
        .label(format!("Close {}", tab.title))
        .cursor(Cursor::Pointer)
        .size(18.0, 18.0)
        .center()
        .radius(4.0)
        .hover(Color::srgba_u8(255, 255, 255, 30))
        .on_press(move |s: &mut BrowserState| s.close_tab(index))
        .child(text("x").font(CAPTION).color(text_dim()));

    row()
        .key(format!("tab-{}", tab.id))
        .role("tab")
        .label(tab.title.clone())
        .cursor(Cursor::Pointer)
        .h(28.0)
        .min_w(110.0)
        .max_w(220.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(radius::SM)
        .fill(if active { bg_card() } else { Color::TRANSPARENT })
        .hover(if active { bg_card() } else { bg_chrome() })
        .border(
            1.0,
            if active {
                border_strong()
            } else {
                Color::TRANSPARENT
            },
        )
        .on_press(move |s: &mut BrowserState| s.select_tab(index))
        .child(el().size(7.0, 7.0).radius(3.5).fill(dot_color))
        .child(
            text(tab.title.as_str())
                .font(type_::LABEL)
                .color(if active {
                    text_primary()
                } else {
                    text_muted()
                })
                .grow(1.0)
                .truncate(),
        )
        .child(close_btn)
}

fn nav_bar(s: &BrowserState) -> El {
    let active = s.active_tab();

    let reload_btn = el()
        .key("reload-btn")
        .role("button")
        .label("Reload tab")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(10.0)
        .center()
        .radius(radius::SM)
        .fill(bg_card())
        .hover(bg_card_hover())
        .border(1.0, border_subtle())
        .on_press(|s: &mut BrowserState| s.reload_active())
        .child(text("Reload").font(CAPTION).color(text_primary()));

    let url_field = text_input(&s.url_bar, type_::BODY)
        .key("url-input")
        .label("Wasm path or URL")
        .placeholder(
            "https://..., ballpoint.osbyrne.workers.dev/examples/paintpad.wasm, local path, or blake3:<hash>",
            text_dim(),
        )
        .align_y(Align::Center)
        .grow(1.0)
        .min_w(0.0)
        .h(30.0)
        .px(10.0)
        .radius(radius::SM)
        .fill(bg_input())
        .border(1.0, border_subtle())
        .color(text_primary())
        .on_edit(|s: &mut BrowserState| &mut s.url_bar)
        .on_submit(|s: &mut BrowserState, tx: &mut Tx| {
            s.submit_url_bar();
            tx.focus("wasm-viewport", false);
        });

    let load_btn = el()
        .key("load-btn")
        .role("button")
        .label("Load module")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(radius::SM)
        .fill(accent_cyan().alpha(0.18))
        .hover(accent_cyan().alpha(0.28))
        .border(1.0, accent_cyan().alpha(0.5))
        .on_press(|s: &mut BrowserState, tx: &mut Tx| {
            s.submit_url_bar();
            tx.focus("wasm-viewport", false);
        })
        .child(text("Load").font(type_::LABEL).color(accent_cyan()));

    let open_btn = el()
        .key("open-file-btn")
        .role("button")
        .label("Open local Wasm file")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(10.0)
        .center()
        .radius(radius::SM)
        .fill(bg_card())
        .hover(bg_card_hover())
        .border(1.0, border_subtle())
        .on_press(|_: &mut BrowserState, tx: &mut Tx| {
            let opts = FileDialogOptions {
                title: "Open WebAssembly App (.wasm)".into(),
                ..Default::default()
            };
            tx.open_files(opts, |s: &mut BrowserState, res, _| match res {
                Ok(Some(files)) => {
                    if let Some(first) = files.first() {
                        s.open_local_path(first);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    s.status_notice = Some(format!("File picker error: {err}"));
                }
            });
        })
        .child(text("Open...").font(CAPTION).color(text_primary()));

    let badge_label = match (active.short_hash(), active.cache_hit()) {
        (Some(hash), Some(true)) => format!("blake3:{hash} · cached"),
        (Some(hash), Some(false)) => format!("blake3:{hash} · new"),
        _ => "Inspector".to_string(),
    };

    let inspector_btn = row()
        .key("inspector-toggle")
        .role("button")
        .label("Toggle capability inspector")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .radius(radius::SM)
        .fill(if s.inspector_open {
            accent_emerald().alpha(0.18)
        } else {
            bg_card()
        })
        .hover(bg_card_hover())
        .border(
            1.0,
            if s.inspector_open {
                accent_emerald().alpha(0.6)
            } else {
                border_subtle()
            },
        )
        .on_press(|s: &mut BrowserState| s.inspector_open = !s.inspector_open)
        .child(
            text(badge_label.as_str())
                .font(BADGE)
                .color(if active.is_running() {
                    accent_emerald()
                } else {
                    text_muted()
                }),
        );

    row()
        .key("nav-bar")
        .w_full()
        .h(44.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .fill(bg_chrome())
        .child(reload_btn)
        .child(url_field)
        .child(load_btn)
        .child(open_btn)
        .child(inspector_btn)
}

fn viewport(s: &BrowserState) -> El {
    let tab = s.active_tab();
    match &tab.content {
        TabContent::NewTab => new_tab_view(s),
        TabContent::Running { pixels, .. } => el()
            .key("wasm-viewport")
            .label(format!("WebAssembly viewport: {}", tab.title))
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .h_full()
            .fill(Color::srgb_u8(8, 10, 14))
            .pixels_fit(pixels, SurfaceFit::Stretch)
            .image_filter(ImageFilter::Linear)
            .on_layout(|s: &mut BrowserState, rect: [f32; 4]| {
                let w = rect[2].round().max(64.0) as u32;
                let h = rect[3].round().max(64.0) as u32;
                s.viewport_size = (w, h);
            })
            .on_pointer_move_local(|s: &mut BrowserState, ev, _| {
                s.send_pointer_to_active(PointerEventKind::Move, ev.x, ev.y, ev.w, ev.h);
            })
            .on_drag(|s: &mut BrowserState, drag: &mut Drag, tx: &mut Tx| {
                let kind = match drag.phase {
                    Phase::Down => {
                        tx.focus("wasm-viewport", false);
                        PointerEventKind::Down
                    }
                    Phase::Move => PointerEventKind::Move,
                    Phase::Up => PointerEventKind::Up,
                };
                s.send_pointer_to_active(kind, drag.x, drag.y, drag.w, drag.h);
            })
            .on_key(|s: &mut BrowserState, ev: &KeyEvent, _| s.send_key_to_active(ev)),
        TabContent::Error {
            headline,
            detail,
            inspection,
        } => error_view(headline, detail, inspection.as_ref()),
    }
}

fn new_tab_view(s: &BrowserState) -> El {
    let header = col()
        .gap(6.0)
        .child(text("Ballpoint").font(type_::TITLE).color(text_primary()))
        .child(
            text("Minimal Rust + Rune shell for zero-authority WebAssembly framebuffer apps.")
                .font(type_::BODY)
                .color(text_muted()),
        );

    let how_to = col()
        .w_full()
        .padding(space::S3)
        .gap(6.0)
        .radius(radius::MD)
        .fill(bg_chrome())
        .border(1.0, border_subtle())
        .child(
            text("Load any remote or local .wasm binary")
                .font(type_::LABEL)
                .color(text_primary()),
        )
        .child(
            text("Paste a URL (ballpoint.osbyrne.workers.dev/examples/paintpad.wasm), a local path (/path/to/app.wasm), or a cached blake3:<hash> into the URL bar above, click Open..., or drag a .wasm file onto this window.")
                .font(CAPTION)
                .color(text_muted())
                .wrap(),
        );

    let mut demo_section = col().w_full().gap(8.0);
    if !s.demos.is_empty() {
        demo_section = demo_section.child(
            text("Compiled local demos")
                .font(type_::LABEL)
                .color(text_muted()),
        );
        let mut cards = row().w_full().min_w(0.0).gap(12.0);
        for (idx, demo) in s.demos.iter().enumerate() {
            let path = demo.path.clone();
            let path_display = demo.path.display().to_string();
            let card = col()
                .key(format!("demo-card-{idx}"))
                .role("button")
                .label(format!("Launch {}", demo.name))
                .focusable(true)
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .min_w(0.0)
                .padding(space::S3)
                .gap(6.0)
                .radius(radius::MD)
                .fill(bg_card())
                .hover(bg_card_hover())
                .border(1.0, border_subtle())
                .on_press(move |s: &mut BrowserState, tx: &mut Tx| {
                    s.open_local_path(&path);
                    tx.focus("wasm-viewport", false);
                })
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(el().size(8.0, 8.0).radius(4.0).fill(accent_cyan()))
                        .child(
                            text(demo.name.as_str())
                                .font(type_::LABEL)
                                .color(text_primary()),
                        ),
                )
                .child(
                    text(demo.description.as_str())
                        .font(CAPTION)
                        .color(text_muted())
                        .wrap(),
                )
                .child(
                    text(path_display.as_str())
                        .font(CAPTION)
                        .color(text_dim())
                        .truncate_middle(),
                );
            cards = cards.child(card);
        }
        demo_section = demo_section.child(cards);
    }

    let shortcuts = row()
        .w_full()
        .gap(16.0)
        .child(shortcut_hint("Cmd+T", "New tab"))
        .child(shortcut_hint("Cmd+W", "Close tab"))
        .child(shortcut_hint("Cmd+L", "Focus URL"))
        .child(shortcut_hint("Cmd+R", "Reload .wasm"))
        .child(shortcut_hint("Cmd+I", "Inspector"));

    let mut content = col()
        .w(680.0)
        .max_w_full()
        .gap(18.0)
        .child(header)
        .child(how_to)
        .child(demo_section)
        .child(shortcuts);

    #[cfg(target_os = "macos")]
    if std::env::current_exe().is_ok_and(|exe| exe.with_file_name("mac-app-updater").is_file()) {
        let label = s.updates.label();
        content = content.child(
            el().key("app-updates")
                .role("button")
                .label(label.clone())
                .focusable(true)
                .cursor(Cursor::Pointer)
                .h(30.0)
                .px(10.0)
                .center()
                .radius(radius::SM)
                .fill(bg_card())
                .hover(bg_card_hover())
                .on_press(|s: &mut BrowserState, _: &mut Tx| s.updates.start())
                .child(text(label).font(CAPTION).color(text_primary())),
        );
    }

    if let Some(notice) = &s.status_notice {
        content = content.child(text(notice.as_str()).font(CAPTION).color(accent_amber()));
    }

    col()
        .key("newtab-viewport")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .padding(32.0)
        .center()
        .fill(bg_shell())
        .child(content)
}

fn shortcut_hint(keys: &str, label: &str) -> El {
    row()
        .gap(6.0)
        .items_center()
        .child(
            el()
                .px(6.0)
                .py(2.0)
                .radius(4.0)
                .fill(bg_chrome())
                .border(1.0, border_subtle())
                .child(text(keys).font(BADGE).color(text_primary())),
        )
        .child(text(label).font(CAPTION).color(text_dim()))
}

fn error_view(
    headline: &str,
    detail: &str,
    inspection: Option<&ballpoint_core::ModuleInspection>,
) -> El {
    let mut card = col()
        .w(660.0)
        .max_w_full()
        .padding(20.0)
        .gap(12.0)
        .radius(radius::MD)
        .fill(bg_chrome())
        .border(1.0, accent_coral().alpha(0.5))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(el().size(10.0, 10.0).radius(5.0).fill(accent_coral()))
                .child(text(headline).font(type_::TITLE).color(text_primary())),
        )
        .child(text(detail).font(type_::BODY).color(text_muted()).wrap());

    if let Some(info) = inspection {
        let imports = if info.imports.is_empty() {
            "(none)".to_string()
        } else {
            info.imports.join(", ")
        };
        let exports = if info.exports.is_empty() {
            "(none)".to_string()
        } else {
            info.exports.join(", ")
        };
        card = card.child(
            col()
                .padding(10.0)
                .gap(4.0)
                .radius(radius::SM)
                .fill(bg_input())
                .border(1.0, border_subtle())
                .child(
                    text("Module inspection")
                        .font(type_::LABEL)
                        .color(text_primary()),
                )
                .child(
                    text(format!("Imports: {imports}").as_str())
                        .font(CAPTION)
                        .color(text_muted())
                        .wrap(),
                )
                .child(
                    text(format!("Exports: {exports}").as_str())
                        .font(CAPTION)
                        .color(text_muted())
                        .wrap(),
                ),
        );
    }

    let retry = el()
        .key("error-reload-btn")
        .role("button")
        .label("Reload module")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .self_start()
        .px(12.0)
        .py(6.0)
        .radius(radius::SM)
        .fill(bg_card())
        .hover(bg_card_hover())
        .border(1.0, border_subtle())
        .on_press(|s: &mut BrowserState| s.reload_active())
        .child(text("Reload").font(type_::LABEL).color(text_primary()));

    col()
        .key("error-viewport")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .padding(32.0)
        .center()
        .fill(bg_shell())
        .child(card.child(retry))
}

fn inspector_drawer(s: &BrowserState) -> El {
    let tab = s.active_tab();
    let mut panel = col()
        .key("inspector-drawer")
        .w(300.0)
        .h_full()
        .min_h(0.0)
        .padding(14.0)
        .gap(12.0)
        .fill(bg_chrome())
        .child(
            row()
                .items_center()
                .child(
                    text("Sandbox inspector")
                        .font(type_::LABEL)
                        .color(text_primary()),
                )
                .child(spacer())
                .child(
                    el()
                        .key("inspector-close")
                        .role("button")
                        .label("Close inspector")
                        .cursor(Cursor::Pointer)
                        .px(6.0)
                        .py(2.0)
                        .radius(4.0)
                        .hover(bg_card_hover())
                        .on_press(|s: &mut BrowserState| s.inspector_open = false)
                        .child(text("x").font(CAPTION).color(text_muted())),
                ),
        );

    match &tab.content {
        TabContent::Running { session, .. } => {
            let art = session.artifact();
            let caps = session.capabilities();
            let m = session.metrics();
            let info = session.inspection();

            panel = panel
                .child(inspector_section(
                    "Content identity",
                    vec![
                        ("Blake3", art.short_hash().to_string(), accent_cyan()),
                        (
                            "Local cache",
                            if art.cache_hit {
                                "Cached (deduplicated)".to_string()
                            } else {
                                "Stored (new hash)".to_string()
                            },
                            accent_emerald(),
                        ),
                        (
                            "Binary size",
                            format!("{} kB", (art.bytes.len() + 512) / 1024),
                            text_primary(),
                        ),
                    ],
                ))
                .child(inspector_section(
                    "Granted capabilities",
                    vec![
                        (
                            "Framebuffer",
                            "Allow (buffer handles)".to_string(),
                            accent_emerald(),
                        ),
                        (
                            "Input events",
                            "Allow (pointer, key)".to_string(),
                            accent_emerald(),
                        ),
                        (
                            "Containers",
                            caps.containers.to_string(),
                            if caps.containers == "none" {
                                accent_coral()
                            } else {
                                accent_cyan()
                            },
                        ),
                        ("Filesystem", caps.filesystem.to_string(), accent_coral()),
                        ("Network", caps.network.to_string(), accent_coral()),
                    ],
                ))
                .child(inspector_section(
                    "Live resource telemetry",
                    vec![
                        ("Frames", m.frame_count.to_string(), text_primary()),
                        (
                            "Last frame",
                            format!("{} us", m.last_frame_us),
                            text_primary(),
                        ),
                        (
                            "Fuel used",
                            format!(
                                "{}k / {}m",
                                m.last_fuel_used / 1_000,
                                caps.fuel_per_frame / 1_000_000
                            ),
                            text_primary(),
                        ),
                        (
                            "Linear memory",
                            format!(
                                "{} kB / {} MB",
                                m.linear_memory_bytes / 1024,
                                caps.max_memory_mb
                            ),
                            text_primary(),
                        ),
                        (
                            "Host buffers",
                            format!("{} ({} kB)", m.live_buffers, m.host_buffer_bytes / 1024),
                            text_primary(),
                        ),
                    ],
                ))
                .child(
                    col()
                        .gap(4.0)
                        .padding(10.0)
                        .radius(radius::SM)
                        .fill(bg_input())
                        .border(1.0, border_subtle())
                        .child(text("Exports").font(CAPTION).color(text_dim()))
                        .child(
                            text(info.exports.join(", ").as_str())
                                .font(CAPTION)
                                .color(text_muted())
                                .wrap(),
                        ),
                );
        }
        TabContent::NewTab => {
            panel = panel.child(
                text("Load a local .wasm app to inspect its Blake3 hash, capability boundaries, and fuel/memory telemetry.")
                    .font(CAPTION)
                    .color(text_muted())
                    .wrap(),
            );
        }
        TabContent::Error { headline, .. } => {
            panel = panel.child(
                text(format!("Active tab stopped: {headline}").as_str())
                    .font(CAPTION)
                    .color(accent_coral())
                    .wrap(),
            );
        }
    }

    let _ = tok::theme(true);
    panel
}

fn inspector_section(title: &str, rows: Vec<(&str, String, Color)>) -> El {
    let mut box_el = col()
        .gap(5.0)
        .padding(10.0)
        .radius(radius::SM)
        .fill(bg_input())
        .border(1.0, border_subtle())
        .child(text(title).font(CAPTION).color(text_dim()));

    for (k, v, val_color) in rows {
        box_el = box_el.child(
            row()
                .items_center()
                .gap(8.0)
                .child(text(k).font(CAPTION).color(text_muted()))
                .child(spacer())
                .child(text(v.as_str()).font(CAPTION).color(val_color)),
        );
    }
    box_el
}

pub fn on_global_key(s: &mut BrowserState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if let Key::Command(c) = ev.key {
        match c {
            't' => {
                s.open_new_tab();
                tx.focus("url-input", false);
                return true;
            }
            'w' => {
                s.close_tab(s.active_idx);
                return true;
            }
            'l' => {
                tx.focus("url-input", false);
                return true;
            }
            'r' => {
                s.reload_active();
                return true;
            }
            'i' => {
                s.inspector_open = !s.inspector_open;
                return true;
            }
            '1'..='9' => {
                let idx = (c as usize) - ('1' as usize);
                s.select_tab(idx);
                return true;
            }
            _ => {}
        }
    }
    false
}

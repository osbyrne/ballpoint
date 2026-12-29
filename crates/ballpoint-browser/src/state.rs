//! Browser tab state, URL resolution, local demo discovery, and Wasm session management.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ballpoint_core::{
    BallpointEngine, BallpointUrl, ContentStore, HostError, KeyEventKind, ModuleInspection,
    PointerEventKind, ResourceBudget, WasmTabSession,
};
use rune::{Key, KeyEvent, Pixels, TextEdit};

#[derive(Clone, Debug)]
pub struct DemoEntry {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
}

pub enum TabContent {
    NewTab,
    Running {
        session: WasmTabSession,
        pixels: Pixels,
        spare: Vec<u8>,
    },
    Error {
        headline: String,
        detail: String,
        inspection: Option<ModuleInspection>,
    },
}

pub struct Tab {
    pub id: u64,
    pub url_input: String,
    pub target: BallpointUrl,
    pub title: String,
    pub content: TabContent,
}

impl Tab {
    fn new_blank(id: u64) -> Self {
        Self {
            id,
            url_input: String::new(),
            target: BallpointUrl::NewTab,
            title: "New Tab".to_string(),
            content: TabContent::NewTab,
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self.content, TabContent::Running { .. })
    }

    pub fn is_error(&self) -> bool {
        matches!(self.content, TabContent::Error { .. })
    }

    pub fn short_hash(&self) -> Option<&str> {
        match &self.content {
            TabContent::Running { session, .. } => Some(session.artifact().short_hash()),
            _ => None,
        }
    }

    pub fn cache_hit(&self) -> Option<bool> {
        match &self.content {
            TabContent::Running { session, .. } => Some(session.artifact().cache_hit),
            _ => None,
        }
    }
}

pub struct BrowserState {
    pub engine: Option<Arc<BallpointEngine>>,
    pub store: Option<ContentStore>,
    pub engine_error: Option<String>,
    pub tabs: Vec<Tab>,
    pub active_idx: usize,
    pub next_tab_id: u64,
    pub url_bar: TextEdit,
    pub inspector_open: bool,
    pub viewport_size: (u32, u32),
    pub demos: Vec<DemoEntry>,
    #[cfg(target_os = "macos")]
    pub updates: crate::updates::Updates,
    pub status_notice: Option<String>,
}

impl BrowserState {
    pub fn new() -> Self {
        let (engine, engine_error) = match BallpointEngine::new() {
            Ok(e) => (Some(Arc::new(e)), None),
            Err(err) => (None, Some(err.to_string())),
        };
        let store = ContentStore::open_default().ok();
        let demos = discover_local_demos();

        let mut state = Self {
            engine,
            store,
            engine_error,
            tabs: vec![Tab::new_blank(1)],
            active_idx: 0,
            next_tab_id: 2,
            url_bar: TextEdit::new(""),
            inspector_open: false,
            viewport_size: (960, 560),
            demos,
            #[cfg(target_os = "macos")]
            updates: Default::default(),
            status_notice: None,
        };

        // Optional CLI positional `.wasm` path (skip Rune's own `--flag` args).
        if let Some(arg_path) = first_wasm_cli_arg() {
            state.navigate_active(&arg_path);
        }

        state
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active_idx]
    }

    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_idx]
    }

    pub fn sync_url_bar_from_active(&mut self) {
        let value = self.active_tab().url_input.clone();
        self.url_bar = TextEdit::new(value);
    }

    pub fn open_new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(Tab::new_blank(id));
        self.active_idx = self.tabs.len() - 1;
        self.sync_url_bar_from_active();
        self.status_notice = None;
    }

    pub fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_idx = index;
            self.sync_url_bar_from_active();
            self.status_notice = None;
        }
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            let id = self.next_tab_id;
            self.next_tab_id += 1;
            self.tabs[0] = Tab::new_blank(id);
            self.active_idx = 0;
            self.sync_url_bar_from_active();
            return;
        }
        self.tabs.remove(index);
        if self.active_idx >= self.tabs.len() {
            self.active_idx = self.tabs.len() - 1;
        }
        self.sync_url_bar_from_active();
    }

    pub fn submit_url_bar(&mut self) {
        let raw = self.url_bar.text.clone();
        self.navigate_active(&raw);
    }

    pub fn reload_active(&mut self) {
        let raw = self.active_tab().url_input.clone();
        if !raw.trim().is_empty() {
            self.navigate_active(&raw);
        }
    }

    pub fn open_local_path(&mut self, path: &Path) {
        let display = path.display().to_string();
        self.navigate_active(&display);
    }

    pub fn navigate_active(&mut self, raw: &str) {
        let trimmed = raw.trim();
        self.status_notice = None;

        let target = match BallpointUrl::parse(trimmed) {
            Ok(t) => t,
            Err(err) => {
                let tab = self.active_tab_mut();
                tab.url_input = trimmed.to_string();
                tab.title = "Invalid URL".to_string();
                tab.content = TabContent::Error {
                    headline: "Could not parse URL".to_string(),
                    detail: err.to_string(),
                    inspection: None,
                };
                self.sync_url_bar_from_active();
                return;
            }
        };

        if target == BallpointUrl::NewTab {
            let tab = self.active_tab_mut();
            tab.url_input.clear();
            tab.target = BallpointUrl::NewTab;
            tab.title = "New Tab".to_string();
            tab.content = TabContent::NewTab;
            self.sync_url_bar_from_active();
            return;
        }

        let Some(engine) = self.engine.clone() else {
            let msg = self
                .engine_error
                .clone()
                .unwrap_or_else(|| "Wasm runtime failed to initialize".to_string());
            let tab = self.active_tab_mut();
            tab.url_input = target.display_string();
            tab.target = target;
            tab.title = "Runtime Error".to_string();
            tab.content = TabContent::Error {
                headline: "Wasmtime engine unavailable".to_string(),
                detail: msg,
                inspection: None,
            };
            self.sync_url_bar_from_active();
            return;
        };

        let store = match &self.store {
            Some(s) => s.clone(),
            None => match ContentStore::open_default() {
                Ok(s) => {
                    self.store = Some(s.clone());
                    s
                }
                Err(err) => {
                    let tab = self.active_tab_mut();
                    tab.url_input = target.display_string();
                    tab.target = target;
                    tab.title = "Cache Error".to_string();
                    tab.content = TabContent::Error {
                        headline: "Content store unavailable".to_string(),
                        detail: err.to_string(),
                        inspection: None,
                    };
                    self.sync_url_bar_from_active();
                    return;
                }
            },
        };

        let artifact = match &target {
            BallpointUrl::LocalFile(path) => store.load_local_file(path),
            BallpointUrl::RemoteUrl(url) => store.load_remote_url(url),
            BallpointUrl::ContentHash(hash) => store.load_by_hash(hash),
            BallpointUrl::NewTab => unreachable!(),
        };

        let artifact = match artifact {
            Ok(a) => a,
            Err(err) => {
                let tab = self.active_tab_mut();
                tab.url_input = target.display_string();
                tab.title = target.default_title();
                tab.target = target;
                tab.content = TabContent::Error {
                    headline: "Failed to load WebAssembly module".to_string(),
                    detail: err.to_string(),
                    inspection: None,
                };
                self.sync_url_bar_from_active();
                return;
            }
        };

        let inspection_fallback = engine.inspect(&artifact.bytes).ok();
        let budget = ResourceBudget::default();

        match engine.launch(artifact, Some(&store), budget) {
            Ok(mut session) => {
                let (vw, vh) = self.viewport_size;
                let pixels = Pixels::new();
                let mut spare = Vec::new();
                if let Err(err) = session.tick_frame(vw, vh, 16) {
                    let tab = self.active_tab_mut();
                    tab.url_input = target.display_string();
                    tab.title = target.default_title();
                    tab.target = target;
                    tab.content = TabContent::Error {
                        headline: "Sandbox trapped on initial frame".to_string(),
                        detail: err.to_string(),
                        inspection: Some(session.inspection().clone()),
                    };
                    self.sync_url_bar_from_active();
                    return;
                }
                if let Some((w, h, rgba)) = session.take_presented_frame(&mut spare) {
                    spare = pixels.replace(w, h, rgba);
                }

                let title = session
                    .title()
                    .map(str::to_string)
                    .unwrap_or_else(|| target.default_title());
                let tab = self.active_tab_mut();
                tab.url_input = target.display_string();
                tab.target = target;
                tab.title = title;
                tab.content = TabContent::Running {
                    session,
                    pixels,
                    spare,
                };
            }
            Err(err) => {
                let headline = match &err {
                    HostError::UnsupportedImports { .. } => {
                        "Blocked by zero-authority sandbox"
                    }
                    HostError::MissingEntrypoint { .. } => {
                        "Valid Wasm, but missing Ballpoint framebuffer entrypoint"
                    }
                    _ => "Could not start WebAssembly module",
                };
                let tab = self.active_tab_mut();
                tab.url_input = target.display_string();
                tab.title = target.default_title();
                tab.target = target;
                tab.content = TabContent::Error {
                    headline: headline.to_string(),
                    detail: err.to_string(),
                    inspection: inspection_fallback,
                };
            }
        }

        self.sync_url_bar_from_active();
    }

    /// Tick the active tab's Wasm session for the current frame.
    pub fn tick_active(&mut self, dt_secs: f64) -> bool {
        let dt_ms = ((dt_secs * 1000.0).round() as u32).clamp(1, 100);
        let (vw, vh) = self.viewport_size;
        let tab = self.active_tab_mut();
        let TabContent::Running {
            session,
            pixels,
            spare,
        } = &mut tab.content
        else {
            return false;
        };

        match session.tick_frame(vw, vh, dt_ms) {
            Ok(()) => {
                if let Some(new_title) = session.title() {
                    if tab.title != new_title {
                        tab.title = new_title.to_string();
                    }
                }
                if let Some((w, h, rgba)) = session.take_presented_frame(spare) {
                    *spare = pixels.replace(w, h, rgba);
                }
                true
            }
            Err(err) => {
                let inspection = session.inspection().clone();
                tab.content = TabContent::Error {
                    headline: "Sandbox trapped during execution".to_string(),
                    detail: err.to_string(),
                    inspection: Some(inspection),
                };
                true
            }
        }
    }

    pub fn send_pointer_to_active(
        &mut self,
        kind: PointerEventKind,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let nx = if w > 0.0 { (x / w).clamp(0.0, 1.0) } else { 0.0 };
        let ny = if h > 0.0 { (y / h).clamp(0.0, 1.0) } else { 0.0 };
        let tab = self.active_tab_mut();
        let TabContent::Running {
            session,
            pixels,
            spare,
        } = &mut tab.content
        else {
            return;
        };
        if let Err(err) = session.send_pointer(kind, nx, ny, 0) {
            let inspection = session.inspection().clone();
            tab.content = TabContent::Error {
                headline: "Sandbox trapped during pointer event".to_string(),
                detail: err.to_string(),
                inspection: Some(inspection),
            };
            return;
        }
        if let Some((bw, bh, rgba)) = session.take_presented_frame(spare) {
            *spare = pixels.replace(bw, bh, rgba);
        }
    }

    pub fn send_key_to_active(&mut self, ev: &KeyEvent) -> bool {
        let (code, ch) = map_key_event(&ev.key);
        if code == 0 && ch == 0 {
            return false;
        }
        let tab = self.active_tab_mut();
        let TabContent::Running {
            session,
            pixels,
            spare,
        } = &mut tab.content
        else {
            return false;
        };
        if let Err(err) = session.send_key(KeyEventKind::Down, code, ch) {
            let inspection = session.inspection().clone();
            tab.content = TabContent::Error {
                headline: "Sandbox trapped during key event".to_string(),
                detail: err.to_string(),
                inspection: Some(inspection),
            };
            return true;
        }
        if let Some((bw, bh, rgba)) = session.take_presented_frame(spare) {
            *spare = pixels.replace(bw, bh, rgba);
        }
        true
    }
}

fn map_key_event(key: &Key) -> (u32, u32) {
    match key {
        Key::Enter => (1, 0),
        Key::Escape => (2, 0),
        Key::Backspace => (3, 0),
        Key::Left => (5, 0),
        Key::Right => (6, 0),
        Key::Up => (7, 0),
        Key::Down => (8, 0),
        Key::Text(s) => {
            if let Some(c) = s.chars().next() {
                if c == ' ' {
                    (4, ' ' as u32)
                } else {
                    (0, c as u32)
                }
            } else {
                (0, 0)
            }
        }
        _ => (0, 0),
    }
}

fn first_wasm_cli_arg() -> Option<String> {
    let mut skip_next = false;
    for arg in std::env::args().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg.starts_with('-') {
            if matches!(
                arg.as_str(),
                "--snap"
                    | "--tree"
                    | "--scene"
                    | "--size"
                    | "--scale"
                    | "--at"
                    | "--script"
                    | "--out"
                    | "--theme"
                    | "--frames"
            ) {
                skip_next = true;
            }
            continue;
        }
        if arg.ends_with(".wasm")
            || arg.starts_with("file://")
            || arg.starts_with("https://")
            || arg.starts_with("http://")
            || arg.starts_with("blake3:")
        {
            return Some(arg);
        }
    }
    None
}

pub fn discover_local_demos() -> Vec<DemoEntry> {
    let candidates = [
        (
            "Ballpoint (recursive)",
            "Ballpoint browser compiled to Wasm; nest containers inside containers up to depth 8",
            "ballpoint_shell.wasm",
        ),
        (
            "Hello Pixels",
            "Animated wave canvas with cursor glow, click ripples, and palettes (1-3 / Space)",
            "hello_pixels.wasm",
        ),
        (
            "Paint Pad",
            "Stateful drawing pad with color swatches (1-6), click-and-drag brush, and clear (C)",
            "paint_pad.wasm",
        ),
    ];

    let mut search_dirs = Vec::new();
    // When running from a packaged macOS `.app` bundle, look inside Contents/Resources/demos first.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(macos_dir) = exe.parent() {
            if let Some(contents_dir) = macos_dir.parent() {
                search_dirs.push(contents_dir.join("Resources").join("demos"));
            }
        }
    }
    search_dirs.push(PathBuf::from("apps/target/wasm32-unknown-unknown/release"));
    search_dirs.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/target/wasm32-unknown-unknown/release"),
    );

    let mut out = Vec::new();
    for (name, description, filename) in candidates {
        for dir in &search_dirs {
            let full = dir.join(filename);
            if full.exists() {
                let canonical = full.canonicalize().unwrap_or(full);
                out.push(DemoEntry {
                    name: name.to_string(),
                    description: description.to_string(),
                    path: canonical,
                });
                break;
            }
        }
    }
    out
}

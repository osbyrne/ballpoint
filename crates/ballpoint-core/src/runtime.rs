//! Zero-authority Wasmtime runtime and minimal framebuffer/compositor host ABI.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use thiserror::Error;
use wasmtime::{
    Caller, Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, TypedFunc,
};

use crate::store::{ContentStore, LoadedArtifact};
use crate::url::BallpointUrl;

/// Maximum recursive nesting depth for child sandboxes.
pub const DEFAULT_MAX_SANDBOX_DEPTH: u32 = 8;
/// Maximum simultaneous child sandboxes per tab.
pub const DEFAULT_MAX_SANDBOX_CHILDREN: usize = 8;

/// Pointer event type delivered to guest `bp_pointer(kind, x, y, button)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PointerEventKind {
    Move = 0,
    Down = 1,
    Up = 2,
}

/// Key event type delivered to guest `bp_key(kind, code, codepoint)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum KeyEventKind {
    Down = 0,
    Up = 1,
}

/// Resource limits enforced on a single Ballpoint tab sandbox.
#[derive(Debug, Clone, Copy)]
pub struct ResourceBudget {
    /// Maximum Wasm linear memory in bytes.
    pub max_linear_memory_bytes: usize,
    /// Maximum host-allocated RGBA pixel buffer memory in bytes.
    pub max_host_buffer_bytes: usize,
    /// Maximum number of live buffer handles simultaneously.
    pub max_buffers: usize,
    /// Fuel granted per frame or input callback.
    pub fuel_per_tick: u64,
}

impl Default for ResourceBudget {
    fn default() -> Self {
        Self {
            max_linear_memory_bytes: 32 * 1024 * 1024,
            max_host_buffer_bytes: 32 * 1024 * 1024,
            max_buffers: 16,
            fuel_per_tick: 250_000_000,
        }
    }
}

/// Summary of capabilities granted to a tab (for transparent UI inspection).
#[derive(Debug, Clone)]
pub struct CapabilitySummary {
    pub framebuffer: bool,
    pub input: bool,
    pub containers: &'static str,
    pub filesystem: &'static str,
    pub network: &'static str,
    pub max_memory_mb: usize,
    pub max_buffer_mb: usize,
    pub fuel_per_frame: u64,
}

impl CapabilitySummary {
    pub fn from_budget(budget: ResourceBudget) -> Self {
        Self::from_budget_and_imports(budget, false)
    }

    pub fn from_budget_and_imports(budget: ResourceBudget, uses_containers: bool) -> Self {
        Self {
            framebuffer: true,
            input: true,
            containers: if uses_containers {
                "allow (max depth 8)"
            } else {
                "none"
            },
            filesystem: "none",
            network: "none",
            max_memory_mb: budget.max_linear_memory_bytes / (1024 * 1024),
            max_buffer_mb: budget.max_host_buffer_bytes / (1024 * 1024),
            fuel_per_frame: budget.fuel_per_tick,
        }
    }
}

/// Diagnostic inspection of a `.wasm` binary's imports and exports.
#[derive(Debug, Clone)]
pub struct ModuleInspection {
    pub imports: Vec<String>,
    pub exports: Vec<String>,
}

/// Live per-tab execution metrics shown in the browser inspector.
#[derive(Debug, Clone, Default)]
pub struct TabMetrics {
    pub frame_count: u64,
    pub last_frame_us: u64,
    pub last_fuel_used: u64,
    pub linear_memory_bytes: usize,
    pub host_buffer_bytes: usize,
    pub live_buffers: usize,
}

#[derive(Debug, Error)]
pub enum HostError {
    #[error("failed to compile Wasm module: {0}")]
    Compile(String),
    #[error("module requests disallowed or unsupported imports: {unsupported:?} (all imports: {all_imports:?})")]
    UnsupportedImports {
        unsupported: Vec<String>,
        all_imports: Vec<String>,
    },
    #[error("module is valid WebAssembly but does not export `bp_frame(i32, i32, i32)` (exports: {exports:?})")]
    MissingEntrypoint { exports: Vec<String> },
    #[error("failed to instantiate Wasm module: {0}")]
    Instantiate(String),
    #[error("sandbox trapped during `{stage}`: {detail}")]
    Trap { stage: &'static str, detail: String },
}

#[derive(Debug, Clone)]
struct HostBuffer {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct CompositeState {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct TabHostState {
    limits: StoreLimits,
    budget: ResourceBudget,
    engine: BallpointEngine,
    store_cache: Option<ContentStore>,
    self_artifact: LoadedArtifact,
    depth: u32,
    max_depth: u32,
    next_buffer_id: i32,
    buffers: HashMap<i32, HostBuffer>,
    host_buffer_bytes: usize,
    presented_buffer_id: Option<i32>,
    presented_composite: Option<CompositeState>,
    pending_composite: Option<CompositeState>,
    dirty: bool,
    title: Option<String>,
    next_sandbox_id: i32,
    children: HashMap<i32, WasmTabSession>,
}

impl TabHostState {
    fn new(
        budget: ResourceBudget,
        engine: BallpointEngine,
        store_cache: Option<ContentStore>,
        self_artifact: LoadedArtifact,
        depth: u32,
    ) -> Self {
        let limits = StoreLimitsBuilder::new()
            .memory_size(budget.max_linear_memory_bytes)
            .memories(2)
            .tables(4)
            .instances(2)
            .build();
        Self {
            limits,
            budget,
            engine,
            store_cache,
            self_artifact,
            depth,
            max_depth: DEFAULT_MAX_SANDBOX_DEPTH,
            next_buffer_id: 1,
            buffers: HashMap::new(),
            host_buffer_bytes: 0,
            presented_buffer_id: None,
            presented_composite: None,
            pending_composite: None,
            dirty: false,
            title: None,
            next_sandbox_id: 1,
            children: HashMap::new(),
        }
    }

    fn spawn_child(&mut self, target: &str) -> i32 {
        if self.depth >= self.max_depth {
            return -10;
        }
        if self.children.len() >= DEFAULT_MAX_SANDBOX_CHILDREN {
            return -11;
        }
        let Some(artifact) = self.resolve_child_artifact(target.trim()) else {
            return -12;
        };
        let Ok(session) = self.engine.launch_with_depth(
            artifact,
            self.store_cache.as_ref(),
            self.budget,
            self.depth + 1,
        ) else {
            return -13;
        };
        let id = self.next_sandbox_id;
        self.next_sandbox_id = self.next_sandbox_id.saturating_add(1);
        self.children.insert(id, session);
        id
    }

    fn resolve_child_artifact(&self, target: &str) -> Option<LoadedArtifact> {
        if target.is_empty() || target == "self" || target == "ballpoint" || target == "ballpoint.wasm" {
            return Some(self.self_artifact.clone());
        }

        // Map friendly aliases to local/remote filenames.
        let alias_files: Option<(&str, &str)> = match target {
            "hello-pixels" | "hellopixels" | "hello_pixels" | "hello_pixels.wasm" | "hellopixels.wasm" => {
                Some(("hello_pixels.wasm", "hellopixels.wasm"))
            }
            "paint-pad" | "paintpad" | "paint_pad" | "paint_pad.wasm" | "paintpad.wasm" => {
                Some(("paint_pad.wasm", "paintpad.wasm"))
            }
            "ballpoint-shell" | "ballpoint_shell" | "ballpoint_shell.wasm" => {
                return Some(self.self_artifact.clone());
            }
            _ => None,
        };

        if let Some((local_name, web_name)) = alias_files {
            // 1. Check sibling of parent artifact if it came from a local path.
            let parent_src = &self.self_artifact.source_label;
            if !parent_src.starts_with("http://") && !parent_src.starts_with("https://") {
                if let Some(parent_dir) = Path::new(parent_src).parent() {
                    for candidate in [parent_dir.join(local_name), parent_dir.join(web_name)] {
                        if candidate.exists() {
                            if let Some(loaded) = load_artifact_from_path(&candidate, self.store_cache.as_ref()) {
                                return Some(loaded);
                            }
                        }
                    }
                }
            } else if let Some(slash) = parent_src.rfind('/') {
                // 2. Check sibling URL if parent came from HTTP/HTTPS.
                let remote_url = format!("{}/{}", &parent_src[..slash], web_name);
                if let Some(store) = &self.store_cache {
                    if let Ok(loaded) = store.load_remote_url(&remote_url) {
                        return Some(loaded);
                    }
                }
            }

            // 3. Check standard workspace/release demo directories.
            for dir in candidate_demo_dirs() {
                for name in [local_name, web_name] {
                    let path = dir.join(name);
                    if path.exists() {
                        if let Some(loaded) = load_artifact_from_path(&path, self.store_cache.as_ref()) {
                            return Some(loaded);
                        }
                    }
                }
            }
            return None;
        }

        // General URL / path / blake3:<hash> resolution.
        let parsed = BallpointUrl::parse(target).ok()?;
        match parsed {
            BallpointUrl::NewTab => None,
            BallpointUrl::LocalFile(path) => load_artifact_from_path(&path, self.store_cache.as_ref()),
            BallpointUrl::ContentHash(hash) => self.store_cache.as_ref()?.load_by_hash(&hash).ok(),
            BallpointUrl::RemoteUrl(url) => self.store_cache.as_ref()?.load_remote_url(&url).ok(),
        }
    }

    fn create_buffer(&mut self, width: u32, height: u32) -> i32 {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return -1;
        }
        if self.buffers.len() >= self.budget.max_buffers {
            return -2;
        }
        let Some(byte_len) = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
        else {
            return -1;
        };
        if self.host_buffer_bytes.saturating_add(byte_len) > self.budget.max_host_buffer_bytes {
            return -3;
        }
        let id = self.next_buffer_id;
        self.next_buffer_id = self.next_buffer_id.saturating_add(1);
        self.buffers.insert(
            id,
            HostBuffer {
                width,
                height,
                rgba: vec![0u8; byte_len],
            },
        );
        self.host_buffer_bytes += byte_len;
        id
    }

    fn destroy_buffer(&mut self, buffer_id: i32) {
        if let Some(buf) = self.buffers.remove(&buffer_id) {
            self.host_buffer_bytes = self.host_buffer_bytes.saturating_sub(buf.rgba.len());
            if self.presented_buffer_id == Some(buffer_id) {
                self.presented_buffer_id = None;
            }
        }
    }
}

/// Shared Wasmtime engine configured for deterministic, fuel-metered execution.
#[derive(Clone)]
pub struct BallpointEngine {
    engine: Engine,
    engine_tag: String,
}

impl BallpointEngine {
    pub fn new() -> Result<Self, HostError> {
        let mut config = Config::new();
        config.consume_fuel(true);
        config.cranelift_nan_canonicalization(true);
        let engine = Engine::new(&config).map_err(|e| HostError::Compile(e.to_string()))?;
        let engine_tag = format!("wt29-{}-{}", std::env::consts::ARCH, std::env::consts::OS);
        Ok(Self { engine, engine_tag })
    }

    /// Inspect a `.wasm` binary's imports and exports without executing it.
    pub fn inspect(&self, bytes: &[u8]) -> Result<ModuleInspection, HostError> {
        let module = Module::new(&self.engine, bytes).map_err(|e| HostError::Compile(e.to_string()))?;
        Ok(inspect_module(&module))
    }

    /// Compile (or load cached AOT artifact for) a Wasm module and instantiate an isolated tab sandbox.
    pub fn launch(
        &self,
        artifact: LoadedArtifact,
        store: Option<&ContentStore>,
        budget: ResourceBudget,
    ) -> Result<WasmTabSession, HostError> {
        self.launch_with_depth(artifact, store, budget, 0)
    }

    pub fn launch_with_depth(
        &self,
        artifact: LoadedArtifact,
        store: Option<&ContentStore>,
        budget: ResourceBudget,
        depth: u32,
    ) -> Result<WasmTabSession, HostError> {
        let module = self.compile_or_load_aot(&artifact, store)?;
        let inspection = inspect_module(&module);

        let mut uses_containers = false;
        let unsupported: Vec<String> = module
            .imports()
            .filter_map(|imp| {
                let is_sandbox = imp.module() == "ballpoint"
                    && matches!(
                        imp.name(),
                        "sandbox_depth"
                            | "sandbox_spawn"
                            | "sandbox_destroy"
                            | "sandbox_frame"
                            | "sandbox_pointer"
                            | "sandbox_key"
                            | "sandbox_blit"
                            | "sandbox_info"
                    );
                if is_sandbox {
                    uses_containers = true;
                }
                let allowed = is_sandbox
                    || (imp.module() == "ballpoint"
                        && matches!(
                            imp.name(),
                            "buffer_create"
                                | "buffer_write"
                                | "buffer_destroy"
                                | "present"
                                | "composite_begin"
                                | "composite_blit"
                                | "composite_commit"
                                | "set_title"
                        ));
                if allowed {
                    None
                } else {
                    Some(format!("{}::{}", imp.module(), imp.name()))
                }
            })
            .collect();

        if !unsupported.is_empty() {
            return Err(HostError::UnsupportedImports {
                unsupported,
                all_imports: inspection.imports,
            });
        }

        let mut wasm_store = Store::new(
            &self.engine,
            TabHostState::new(
                budget,
                self.clone(),
                store.cloned(),
                artifact.clone(),
                depth,
            ),
        );
        wasm_store.limiter(|state| &mut state.limits);
        wasm_store
            .set_fuel(budget.fuel_per_tick)
            .map_err(|e| HostError::Instantiate(e.to_string()))?;

        let linker = build_linker(&self.engine)?;
        let instance = linker
            .instantiate(&mut wasm_store, &module)
            .map_err(|e| HostError::Instantiate(e.to_string()))?;

        let memory = instance.get_memory(&mut wasm_store, "memory");
        let bp_frame = instance
            .get_typed_func::<(u32, u32, u32), ()>(&mut wasm_store, "bp_frame")
            .map_err(|_| HostError::MissingEntrypoint {
                exports: inspection.exports.clone(),
            })?;
        let bp_init = instance
            .get_typed_func::<(u32, u32), ()>(&mut wasm_store, "bp_init")
            .ok();
        let bp_pointer = instance
            .get_typed_func::<(u32, f32, f32, u32), ()>(&mut wasm_store, "bp_pointer")
            .ok();
        let bp_key = instance
            .get_typed_func::<(u32, u32, u32), ()>(&mut wasm_store, "bp_key")
            .ok();

        Ok(WasmTabSession {
            artifact,
            budget,
            capabilities: CapabilitySummary::from_budget_and_imports(budget, uses_containers),
            inspection,
            store: wasm_store,
            _instance: instance,
            memory,
            bp_init,
            bp_frame,
            bp_pointer,
            bp_key,
            initialized: false,
            metrics: TabMetrics::default(),
        })
    }

    fn compile_or_load_aot(
        &self,
        artifact: &LoadedArtifact,
        cache: Option<&ContentStore>,
    ) -> Result<Module, HostError> {
        if let Some(cache) = cache {
            let aot_path = cache.aot_path(&artifact.hash, &self.engine_tag);
            if aot_path.exists() {
                if let Ok(precompiled) = fs::read(&aot_path) {
                    // Safety: the `.cwasm` file lives in our local cache keyed by BLAKE3 + engine tag,
                    // and Wasmtime validates its header/ISA compatibility before accepting it.
                    if let Ok(module) = unsafe { Module::deserialize(&self.engine, &precompiled) } {
                        return Ok(module);
                    }
                }
            }
            let module = Module::new(&self.engine, &artifact.bytes)
                .map_err(|e| HostError::Compile(e.to_string()))?;
            if let Ok(serialized) = module.serialize() {
                let tmp = aot_path.with_extension("cwasm.tmp");
                if fs::write(&tmp, &serialized).is_ok() {
                    let _ = fs::rename(&tmp, &aot_path);
                }
            }
            Ok(module)
        } else {
            Module::new(&self.engine, &artifact.bytes).map_err(|e| HostError::Compile(e.to_string()))
        }
    }
}

fn inspect_module(module: &Module) -> ModuleInspection {
    let imports = module
        .imports()
        .map(|i| format!("{}::{}", i.module(), i.name()))
        .collect();
    let exports = module.exports().map(|e| e.name().to_string()).collect();
    ModuleInspection { imports, exports }
}

fn build_linker(engine: &Engine) -> Result<Linker<TabHostState>, HostError> {
    let mut linker = Linker::new(engine);

    linker
        .func_wrap(
            "ballpoint",
            "buffer_create",
            |mut caller: Caller<'_, TabHostState>, width: u32, height: u32| -> i32 {
                caller.data_mut().create_buffer(width, height)
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "buffer_write",
            |mut caller: Caller<'_, TabHostState>,
             buffer_id: i32,
             src_ptr: u32,
             src_len: u32,
             dst_x: u32,
             dst_y: u32,
             w: u32,
             h: u32|
             -> i32 {
                let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) else {
                    return -1;
                };
                let Some(expected_len) = (w as usize)
                    .checked_mul(h as usize)
                    .and_then(|px| px.checked_mul(4))
                else {
                    return -2;
                };
                if (src_len as usize) < expected_len {
                    return -3;
                }
                let start = src_ptr as usize;
                let Some(end) = start.checked_add(expected_len) else {
                    return -4;
                };
                let (mem_data, host) = mem.data_and_store_mut(&mut caller);
                if end > mem_data.len() {
                    return -4;
                }
                let Some(buf) = host.buffers.get_mut(&buffer_id) else {
                    return -5;
                };
                let Some(max_x) = dst_x.checked_add(w) else {
                    return -6;
                };
                let Some(max_y) = dst_y.checked_add(h) else {
                    return -6;
                };
                if max_x > buf.width || max_y > buf.height {
                    return -6;
                }

                let src = &mem_data[start..end];
                if dst_x == 0 && dst_y == 0 && w == buf.width && h == buf.height {
                    buf.rgba.copy_from_slice(src);
                } else {
                    let row_bytes = (w as usize) * 4;
                    let stride = (buf.width as usize) * 4;
                    for row in 0..(h as usize) {
                        let dst_off = ((dst_y as usize + row) * stride) + (dst_x as usize) * 4;
                        let src_off = row * row_bytes;
                        buf.rgba[dst_off..dst_off + row_bytes]
                            .copy_from_slice(&src[src_off..src_off + row_bytes]);
                    }
                }
                0
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "buffer_destroy",
            |mut caller: Caller<'_, TabHostState>, buffer_id: i32| {
                caller.data_mut().destroy_buffer(buffer_id);
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "present",
            |mut caller: Caller<'_, TabHostState>, buffer_id: i32| -> i32 {
                let host = caller.data_mut();
                if host.buffers.contains_key(&buffer_id) {
                    host.presented_buffer_id = Some(buffer_id);
                    host.presented_composite = None;
                    host.dirty = true;
                    0
                } else {
                    -1
                }
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "composite_begin",
            |mut caller: Caller<'_, TabHostState>, width: u32, height: u32| -> i32 {
                if width == 0 || height == 0 || width > 8192 || height > 8192 {
                    return -1;
                }
                let Some(byte_len) = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|px| px.checked_mul(4))
                else {
                    return -1;
                };
                let host = caller.data_mut();
                if byte_len > host.budget.max_host_buffer_bytes {
                    return -3;
                }
                host.pending_composite = Some(CompositeState {
                    width,
                    height,
                    rgba: vec![0u8; byte_len],
                });
                0
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "composite_blit",
            |mut caller: Caller<'_, TabHostState>,
             buffer_id: i32,
             dst_x: i32,
             dst_y: i32|
             -> i32 {
                let host = caller.data_mut();
                let Some(src) = host.buffers.get(&buffer_id) else {
                    return -1;
                };
                let (src_w, src_h) = (src.width as i32, src.height as i32);
                let src_rgba = src.rgba.clone();
                let Some(dst) = host.pending_composite.as_mut() else {
                    return -2;
                };
                let (dst_w, dst_h) = (dst.width as i32, dst.height as i32);
                for sy in 0..src_h {
                    let dy = dst_y + sy;
                    if dy < 0 || dy >= dst_h {
                        continue;
                    }
                    for sx in 0..src_w {
                        let dx = dst_x + sx;
                        if dx < 0 || dx >= dst_w {
                            continue;
                        }
                        let si = ((sy * src_w + sx) * 4) as usize;
                        let di = ((dy * dst_w + dx) * 4) as usize;
                        dst.rgba[di..di + 4].copy_from_slice(&src_rgba[si..si + 4]);
                    }
                }
                0
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "composite_commit",
            |mut caller: Caller<'_, TabHostState>| -> i32 {
                let host = caller.data_mut();
                if let Some(comp) = host.pending_composite.take() {
                    host.presented_composite = Some(comp);
                    host.presented_buffer_id = None;
                    host.dirty = true;
                    0
                } else {
                    -1
                }
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "set_title",
            |mut caller: Caller<'_, TabHostState>, ptr: u32, len: u32| {
                let len = (len as usize).min(128);
                let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) else {
                    return;
                };
                let start = ptr as usize;
                let Some(end) = start.checked_add(len) else {
                    return;
                };
                let (data, host) = mem.data_and_store_mut(&mut caller);
                if end <= data.len() {
                    if let Ok(title) = std::str::from_utf8(&data[start..end]) {
                        let clean = title.trim();
                        if !clean.is_empty() {
                            host.title = Some(clean.to_string());
                        }
                    }
                }
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_depth",
            |caller: Caller<'_, TabHostState>| -> u32 { caller.data().depth },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_spawn",
            |mut caller: Caller<'_, TabHostState>, ptr: u32, len: u32| -> i32 {
                let len = (len as usize).min(1024);
                let target = if len == 0 {
                    String::new()
                } else {
                    let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) else {
                        return -1;
                    };
                    let start = ptr as usize;
                    let Some(end) = start.checked_add(len) else {
                        return -2;
                    };
                    let data = mem.data(&caller);
                    if end > data.len() {
                        return -2;
                    }
                    let Ok(s) = std::str::from_utf8(&data[start..end]) else {
                        return -3;
                    };
                    s.to_string()
                };
                caller.data_mut().spawn_child(&target)
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_destroy",
            |mut caller: Caller<'_, TabHostState>, sandbox_id: i32| {
                caller.data_mut().children.remove(&sandbox_id);
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_frame",
            |mut caller: Caller<'_, TabHostState>,
             sandbox_id: i32,
             width: u32,
             height: u32,
             dt_ms: u32|
             -> i32 {
                let Some(child) = caller.data_mut().children.get_mut(&sandbox_id) else {
                    return -1;
                };
                match child.tick_frame(width, height, dt_ms) {
                    Ok(()) => 0,
                    Err(_) => -2,
                }
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_pointer",
            |mut caller: Caller<'_, TabHostState>,
             sandbox_id: i32,
             kind: u32,
             x: f32,
             y: f32,
             button: u32|
             -> i32 {
                let Some(child) = caller.data_mut().children.get_mut(&sandbox_id) else {
                    return -1;
                };
                let ev_kind = match kind {
                    1 => PointerEventKind::Down,
                    2 => PointerEventKind::Up,
                    _ => PointerEventKind::Move,
                };
                match child.send_pointer(ev_kind, x, y, button) {
                    Ok(()) => 0,
                    Err(_) => -2,
                }
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_key",
            |mut caller: Caller<'_, TabHostState>,
             sandbox_id: i32,
             kind: u32,
             code: u32,
             codepoint: u32|
             -> i32 {
                let Some(child) = caller.data_mut().children.get_mut(&sandbox_id) else {
                    return -1;
                };
                let ev_kind = if kind == 1 {
                    KeyEventKind::Up
                } else {
                    KeyEventKind::Down
                };
                match child.send_key(ev_kind, code, codepoint) {
                    Ok(()) => 0,
                    Err(_) => -2,
                }
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_blit",
            |mut caller: Caller<'_, TabHostState>,
             sandbox_id: i32,
             dst_buf_id: i32,
             dst_x: u32,
             dst_y: u32,
             dst_w: u32,
             dst_h: u32|
             -> i32 {
                if dst_w == 0 || dst_h == 0 {
                    return 0;
                }
                let host = caller.data_mut();
                let (src_w, src_h, src_rgba) = {
                    let Some(child) = host.children.get(&sandbox_id) else {
                        return -1;
                    };
                    let Some((w, h, rgba)) = child.presented_frame() else {
                        return 1;
                    };
                    (w, h, rgba.to_vec())
                };
                let Some(dst) = host.buffers.get_mut(&dst_buf_id) else {
                    return -2;
                };
                let max_x = dst_x.saturating_add(dst_w).min(dst.width);
                let max_y = dst_y.saturating_add(dst_h).min(dst.height);
                if dst_x >= dst.width || dst_y >= dst.height || max_x <= dst_x || max_y <= dst_y {
                    return -3;
                }
                let src_w_usize = src_w as usize;
                let dst_stride = dst.width as usize;
                let dw = dst_w as usize;
                let dh = dst_h as usize;
                for y in (dst_y as usize)..(max_y as usize) {
                    let sy = ((y - dst_y as usize) * (src_h as usize)) / dh;
                    let src_row = sy * src_w_usize;
                    let dst_row = y * dst_stride;
                    for x in (dst_x as usize)..(max_x as usize) {
                        let sx = ((x - dst_x as usize) * src_w_usize) / dw;
                        let si = (src_row + sx) * 4;
                        let di = (dst_row + x) * 4;
                        dst.rgba[di..di + 4].copy_from_slice(&src_rgba[si..si + 4]);
                    }
                }
                0
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    linker
        .func_wrap(
            "ballpoint",
            "sandbox_info",
            |mut caller: Caller<'_, TabHostState>,
             sandbox_id: i32,
             out_ptr: u32,
             out_len: u32|
             -> i32 {
                let info = {
                    let Some(child) = caller.data().children.get(&sandbox_id) else {
                        return -1;
                    };
                    let title = child.title().unwrap_or("Wasm app");
                    let hash = child.artifact().short_hash();
                    let m = child.metrics();
                    let depth = child.depth();
                    format!(
                        "{title}|{hash}|{}|{}|{}|{depth}",
                        m.last_frame_us,
                        m.last_fuel_used / 1_000,
                        m.linear_memory_bytes / 1024,
                    )
                };
                let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) else {
                    return -2;
                };
                let bytes = info.as_bytes();
                let copy_len = bytes.len().min(out_len as usize);
                let start = out_ptr as usize;
                let Some(end) = start.checked_add(copy_len) else {
                    return -3;
                };
                let data = mem.data_mut(&mut caller);
                if end > data.len() {
                    return -3;
                }
                data[start..end].copy_from_slice(&bytes[..copy_len]);
                copy_len as i32
            },
        )
        .map_err(|e| HostError::Instantiate(e.to_string()))?;

    Ok(linker)
}

/// An active, isolated Wasm application running inside a Ballpoint tab.
pub struct WasmTabSession {
    artifact: LoadedArtifact,
    budget: ResourceBudget,
    capabilities: CapabilitySummary,
    inspection: ModuleInspection,
    store: Store<TabHostState>,
    _instance: Instance,
    memory: Option<Memory>,
    bp_init: Option<TypedFunc<(u32, u32), ()>>,
    bp_frame: TypedFunc<(u32, u32, u32), ()>,
    bp_pointer: Option<TypedFunc<(u32, f32, f32, u32), ()>>,
    bp_key: Option<TypedFunc<(u32, u32, u32), ()>>,
    initialized: bool,
    metrics: TabMetrics,
}

impl WasmTabSession {
    pub fn artifact(&self) -> &LoadedArtifact {
        &self.artifact
    }

    pub fn capabilities(&self) -> &CapabilitySummary {
        &self.capabilities
    }

    pub fn inspection(&self) -> &ModuleInspection {
        &self.inspection
    }

    pub fn metrics(&self) -> &TabMetrics {
        &self.metrics
    }

    pub fn title(&self) -> Option<&str> {
        self.store.data().title.as_deref()
    }

    pub fn depth(&self) -> u32 {
        self.store.data().depth
    }

    /// Borrow the latest presented RGBA frame without clearing `dirty`.
    pub fn presented_frame(&self) -> Option<(u32, u32, &[u8])> {
        let host = self.store.data();
        if let Some(comp) = &host.presented_composite {
            return Some((comp.width, comp.height, &comp.rgba));
        }
        let id = host.presented_buffer_id?;
        let buf = host.buffers.get(&id)?;
        Some((buf.width, buf.height, &buf.rgba))
    }

    /// Run `bp_init` once (if exported) and then `bp_frame(width, height, dt_ms)`.
    pub fn tick_frame(&mut self, width: u32, height: u32, dt_ms: u32) -> Result<(), HostError> {
        let width = width.max(1);
        let height = height.max(1);

        if !self.initialized {
            self.initialized = true;
            if self.bp_init.is_some() {
                self.refuel("bp_init")?;
                if let Some(init) = &self.bp_init {
                    init.call(&mut self.store, (width, height))
                        .map_err(|e| format_trap("bp_init", e, self.budget.fuel_per_tick))?;
                }
            }
        }

        self.refuel("bp_frame")?;
        let t0 = Instant::now();
        self.bp_frame
            .call(&mut self.store, (width, height, dt_ms))
            .map_err(|e| format_trap("bp_frame", e, self.budget.fuel_per_tick))?;
        let elapsed_us = t0.elapsed().as_micros() as u64;
        let remaining = self.store.get_fuel().unwrap_or(0);
        let fuel_used = self.budget.fuel_per_tick.saturating_sub(remaining);

        self.metrics.frame_count = self.metrics.frame_count.saturating_add(1);
        self.metrics.last_frame_us = elapsed_us;
        self.metrics.last_fuel_used = fuel_used;
        self.refresh_memory_metrics();
        Ok(())
    }

    /// Deliver a pointer event to `bp_pointer` if the guest exports it.
    pub fn send_pointer(
        &mut self,
        kind: PointerEventKind,
        x: f32,
        y: f32,
        button: u32,
    ) -> Result<(), HostError> {
        if self.bp_pointer.is_none() {
            return Ok(());
        }
        self.refuel("bp_pointer")?;
        if let Some(func) = &self.bp_pointer {
            func.call(&mut self.store, (kind as u32, x, y, button))
                .map_err(|e| format_trap("bp_pointer", e, self.budget.fuel_per_tick))?;
        }
        self.refresh_memory_metrics();
        Ok(())
    }

    /// Deliver a key event to `bp_key` if the guest exports it.
    pub fn send_key(
        &mut self,
        kind: KeyEventKind,
        code: u32,
        codepoint: u32,
    ) -> Result<(), HostError> {
        if self.bp_key.is_none() {
            return Ok(());
        }
        self.refuel("bp_key")?;
        if let Some(func) = &self.bp_key {
            func.call(&mut self.store, (kind as u32, code, codepoint))
                .map_err(|e| format_trap("bp_key", e, self.budget.fuel_per_tick))?;
        }
        self.refresh_memory_metrics();
        Ok(())
    }

    /// Copy out the latest presented RGBA frame if dirty, reusing `spare` to avoid reallocations.
    pub fn take_presented_frame(&mut self, spare: &mut Vec<u8>) -> Option<(u32, u32, Vec<u8>)> {
        let host = self.store.data_mut();
        if !host.dirty {
            return None;
        }
        host.dirty = false;

        if let Some(comp) = &host.presented_composite {
            let mut out = std::mem::take(spare);
            out.clear();
            out.extend_from_slice(&comp.rgba);
            return Some((comp.width, comp.height, out));
        }

        let id = host.presented_buffer_id?;
        let buf = host.buffers.get(&id)?;
        let mut out = std::mem::take(spare);
        out.clear();
        out.extend_from_slice(&buf.rgba);
        Some((buf.width, buf.height, out))
    }

    fn refuel(&mut self, stage: &'static str) -> Result<(), HostError> {
        self.store
            .set_fuel(self.budget.fuel_per_tick)
            .map_err(|e| HostError::Trap {
                stage,
                detail: e.to_string(),
            })
    }

    fn refresh_memory_metrics(&mut self) {
        self.metrics.linear_memory_bytes = self
            .memory
            .map(|m| m.data_size(&self.store))
            .unwrap_or(0);
        let data = self.store.data();
        self.metrics.host_buffer_bytes = data.host_buffer_bytes;
        self.metrics.live_buffers = data.buffers.len();
    }
}

fn format_trap(stage: &'static str, err: wasmtime::Error, fuel_budget: u64) -> HostError {
    let detail = if let Some(trap) = err.downcast_ref::<wasmtime::Trap>() {
        match trap {
            wasmtime::Trap::OutOfFuel => format!(
                "Out of fuel: exceeded the per-frame budget ({}M instructions). {err:#}",
                fuel_budget / 1_000_000
            ),
            other => format!("{other} ({err:#})"),
        }
    } else {
        format!("{err:#}")
    };
    HostError::Trap { stage, detail }
}

fn load_artifact_from_path(path: &Path, store: Option<&ContentStore>) -> Option<LoadedArtifact> {
    if let Some(store) = store {
        if let Ok(loaded) = store.load_local_file(path) {
            return Some(loaded);
        }
    }
    let bytes = fs::read(path).ok()?;
    let hash = blake3::hash(&bytes).to_hex().to_string();
    Some(LoadedArtifact {
        hash,
        bytes,
        cache_hit: false,
        source_label: path.display().to_string(),
    })
}

fn candidate_demo_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("apps/target/wasm32-unknown-unknown/release"));
        dirs.push(cwd.join("apps/target/wasm32-unknown-unknown/debug"));
        dirs.push(cwd.join("site/public/examples"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("apps"));
            dirs.push(parent.join("../Resources/apps"));
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artifact(bytes: Vec<u8>) -> LoadedArtifact {
        let hash = blake3::hash(&bytes).to_hex().to_string();
        LoadedArtifact {
            hash,
            bytes,
            cache_hit: false,
            source_label: "test.wasm".to_string(),
        }
    }

    #[test]
    fn rejects_module_with_ambient_wasi_import() {
        let wat = r#"
            (module
                (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
                (func (export "bp_frame") (param i32 i32 i32))
            )
        "#;
        let engine = BallpointEngine::new().unwrap();
        let err = engine
            .launch(artifact(wat.as_bytes().to_vec()), None, ResourceBudget::default())
            .err()
            .unwrap();
        assert!(matches!(err, HostError::UnsupportedImports { .. }));
    }

    #[test]
    fn traps_infinite_loop_via_fuel_budget() {
        let wat = r#"
            (module
                (memory (export "memory") 1)
                (func (export "bp_frame") (param i32 i32 i32)
                    (loop $l (br $l))
                )
            )
        "#;
        let engine = BallpointEngine::new().unwrap();
        let budget = ResourceBudget {
            fuel_per_tick: 10_000,
            ..Default::default()
        };
        let mut session = engine
            .launch(artifact(wat.as_bytes().to_vec()), None, budget)
            .unwrap();
        let err = session.tick_frame(64, 64, 16).unwrap_err();
        assert!(matches!(err, HostError::Trap { stage: "bp_frame", .. }));
    }

    #[test]
    fn creates_writes_and_presents_pixel_buffer() {
        let wat = r#"
            (module
                (import "ballpoint" "buffer_create" (func $create (param i32 i32) (result i32)))
                (import "ballpoint" "buffer_write" (func $write (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
                (import "ballpoint" "present" (func $present (param i32) (result i32)))
                (memory (export "memory") 1)
                (data (i32.const 0) "\ff\00\80\ff\00\ff\00\ff\00\00\ff\ff\ff\ff\00\ff")
                (func (export "bp_frame") (param i32 i32 i32)
                    (local $id i32)
                    (local.set $id (call $create (i32.const 2) (i32.const 2)))
                    (drop (call $write (local.get $id) (i32.const 0) (i32.const 16) (i32.const 0) (i32.const 0) (i32.const 2) (i32.const 2)))
                    (drop (call $present (local.get $id)))
                )
            )
        "#;
        let engine = BallpointEngine::new().unwrap();
        let mut session = engine
            .launch(artifact(wat.as_bytes().to_vec()), None, ResourceBudget::default())
            .unwrap();
        session.tick_frame(2, 2, 16).unwrap();

        let mut spare = Vec::new();
        let (w, h, rgba) = session.take_presented_frame(&mut spare).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[0..4], &[0xff, 0x00, 0x80, 0xff]);
        assert_eq!(&rgba[12..16], &[0xff, 0xff, 0x00, 0xff]);
    }

    #[test]
    fn spawns_and_blits_recursive_child_sandbox() {
        let wat = r#"
            (module
                (import "ballpoint" "buffer_create" (func $create (param i32 i32) (result i32)))
                (import "ballpoint" "buffer_write" (func $write (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
                (import "ballpoint" "present" (func $present (param i32) (result i32)))
                (import "ballpoint" "sandbox_depth" (func $depth (result i32)))
                (import "ballpoint" "sandbox_spawn" (func $spawn (param i32 i32) (result i32)))
                (import "ballpoint" "sandbox_frame" (func $sframe (param i32 i32 i32 i32) (result i32)))
                (import "ballpoint" "sandbox_blit" (func $sblit (param i32 i32 i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (data (i32.const 0) "self")
                (data (i32.const 16) "\00\ff\40\ff")
                (func (export "bp_frame") (param i32 i32 i32)
                    (local $buf i32)
                    (local $child i32)
                    (local.set $buf (call $create (i32.const 1) (i32.const 1)))
                    (if (i32.eq (call $depth) (i32.const 0))
                        (then
                            (local.set $child (call $spawn (i32.const 0) (i32.const 4)))
                            (drop (call $sframe (local.get $child) (i32.const 1) (i32.const 1) (i32.const 16)))
                            (drop (call $sblit (local.get $child) (local.get $buf) (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 1)))
                        )
                        (else
                            (drop (call $write (local.get $buf) (i32.const 16) (i32.const 4) (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 1)))
                        )
                    )
                    (drop (call $present (local.get $buf)))
                )
            )
        "#;
        let engine = BallpointEngine::new().unwrap();
        let mut session = engine
            .launch(artifact(wat.as_bytes().to_vec()), None, ResourceBudget::default())
            .unwrap();
        assert_eq!(session.capabilities().containers, "allow (max depth 8)");
        session.tick_frame(1, 1, 16).unwrap();

        let mut spare = Vec::new();
        let (w, h, rgba) = session.take_presented_frame(&mut spare).unwrap();
        assert_eq!((w, h), (1, 1));
        assert_eq!(&rgba[0..4], &[0x00, 0xff, 0x40, 0xff]);
    }
}

//! Minimal Rust SDK for Ballpoint WebAssembly framebuffer applications.
//!
//! Apps built against `ballpoint-sdk` compile cleanly to `wasm32-unknown-unknown`
//! with zero ambient OS, filesystem, or network imports.

#![no_std]

pub const POINTER_MOVE: u32 = 0;
pub const POINTER_DOWN: u32 = 1;
pub const POINTER_UP: u32 = 2;

pub const KEY_DOWN: u32 = 0;
pub const KEY_UP: u32 = 1;

pub const KEY_CODE_UNKNOWN: u32 = 0;
pub const KEY_CODE_ENTER: u32 = 1;
pub const KEY_CODE_ESCAPE: u32 = 2;
pub const KEY_CODE_BACKSPACE: u32 = 3;
pub const KEY_CODE_SPACE: u32 = 4;
pub const KEY_CODE_LEFT: u32 = 5;
pub const KEY_CODE_RIGHT: u32 = 6;
pub const KEY_CODE_UP: u32 = 7;
pub const KEY_CODE_DOWN: u32 = 8;

#[link(wasm_import_module = "ballpoint")]
unsafe extern "C" {
    fn buffer_create(width: u32, height: u32) -> i32;
    fn buffer_write(
        buffer_id: i32,
        src_ptr: u32,
        src_len: u32,
        dst_x: u32,
        dst_y: u32,
        w: u32,
        h: u32,
    ) -> i32;
    fn buffer_destroy(buffer_id: i32);
    fn present(buffer_id: i32) -> i32;
    fn set_title(ptr: u32, len: u32);
    fn sandbox_depth() -> u32;
    fn sandbox_spawn(ptr: u32, len: u32) -> i32;
    fn sandbox_destroy(sandbox_id: i32);
    fn sandbox_frame(sandbox_id: i32, width: u32, height: u32, dt_ms: u32) -> i32;
    fn sandbox_pointer(sandbox_id: i32, kind: u32, x: f32, y: f32, button: u32) -> i32;
    fn sandbox_key(sandbox_id: i32, kind: u32, code: u32, codepoint: u32) -> i32;
    fn sandbox_blit(
        sandbox_id: i32,
        dst_buf_id: i32,
        dst_x: u32,
        dst_y: u32,
        dst_w: u32,
        dst_h: u32,
    ) -> i32;
    fn sandbox_info(sandbox_id: i32, out_ptr: u32, out_len: u32) -> i32;
}

/// An owned handle to a host-managed RGBA pixel buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferHandle {
    id: i32,
    width: u32,
    height: u32,
}

impl BufferHandle {
    /// Request a new RGBA pixel buffer from the host (subject to tab memory quota).
    pub fn create(width: u32, height: u32) -> Option<Self> {
        let id = unsafe { buffer_create(width, height) };
        if id < 0 {
            None
        } else {
            Some(Self { id, width, height })
        }
    }

    pub const fn id(&self) -> i32 {
        self.id
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Write a rectangular RGBA region into the host buffer.
    pub fn write_region(&self, x: u32, y: u32, w: u32, h: u32, rgba: &[u8]) -> bool {
        let rc = unsafe {
            buffer_write(
                self.id,
                rgba.as_ptr() as u32,
                rgba.len() as u32,
                x,
                y,
                w,
                h,
            )
        };
        rc == 0
    }

    /// Upload a full frame of tightly packed RGBA8 pixels.
    pub fn write_all(&self, rgba: &[u8]) -> bool {
        self.write_region(0, 0, self.width, self.height, rgba)
    }

    /// Present this buffer as the active frame for the tab.
    pub fn present(&self) -> bool {
        unsafe { present(self.id) == 0 }
    }

    /// Release this buffer back to the host.
    pub fn destroy(self) {
        unsafe { buffer_destroy(self.id) };
    }
}

/// Update the tab's title in the Ballpoint shell.
pub fn set_tab_title(title: &str) {
    unsafe { set_title(title.as_ptr() as u32, title.len() as u32) };
}

/// Return this container's nesting depth (`0` = top-level tab, `1` = inside Ballpoint, etc.).
pub fn nesting_depth() -> u32 {
    unsafe { sandbox_depth() }
}

/// An owned handle to a nested zero-authority Wasm container managed by the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SandboxHandle {
    id: i32,
}

impl SandboxHandle {
    /// Spawn a child Wasm container from an alias (`"self"`, `"hellopixels"`, `"paintpad"`)
    /// or a URL/path/`blake3:<hash>`. Returns `None` if depth limit or load fails.
    pub fn spawn(target: &str) -> Option<Self> {
        let id = unsafe { sandbox_spawn(target.as_ptr() as u32, target.len() as u32) };
        if id < 0 { None } else { Some(Self { id }) }
    }

    pub const fn id(&self) -> i32 {
        self.id
    }

    /// Tick one frame of the child container at the given viewport dimensions.
    pub fn tick_frame(&self, width: u32, height: u32, dt_ms: u32) -> bool {
        unsafe { sandbox_frame(self.id, width, height, dt_ms) == 0 }
    }

    /// Forward a normalized pointer event (`x`, `y` in `0.0..=1.0`) to the child container.
    pub fn send_pointer(&self, kind: u32, x: f32, y: f32, button: u32) -> bool {
        unsafe { sandbox_pointer(self.id, kind, x, y, button) == 0 }
    }

    /// Forward a key event to the child container.
    pub fn send_key(&self, kind: u32, code: u32, codepoint: u32) -> bool {
        unsafe { sandbox_key(self.id, kind, code, codepoint) == 0 }
    }

    /// Ask the host to blit and scale the child's presented framebuffer into `dst`.
    pub fn blit_into(&self, dst: BufferHandle, x: u32, y: u32, w: u32, h: u32) -> bool {
        unsafe { sandbox_blit(self.id, dst.id(), x, y, w, h) == 0 }
    }

    /// Read compact `title|hash|frame_us|fuel_k|mem_kb|depth` telemetry into `buf`.
    pub fn read_info<'a>(&self, buf: &'a mut [u8]) -> Option<&'a str> {
        let n = unsafe { sandbox_info(self.id, buf.as_mut_ptr() as u32, buf.len() as u32) };
        if n <= 0 {
            return None;
        }
        core::str::from_utf8(&buf[..(n as usize)]).ok()
    }

    /// Destroy the child container and free its host resources.
    pub fn destroy(self) {
        unsafe { sandbox_destroy(self.id) };
    }
}

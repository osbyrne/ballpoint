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

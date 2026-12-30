/**
 * Ballpoint WebAssembly + Canvas 2D host runtime for Chrome / Safari / Firefox.
 *
 * Implements the exact `ballpoint` host ABI (opaque RGBA buffers, presentation,
 * raw pointer/key input, and recursive `sandbox_*` containers up to depth 8)
 * using native browser WebAssembly.Instance + Canvas 2D.
 */

const ALLOWED_IMPORTS = new Set([
  "buffer_create",
  "buffer_write",
  "buffer_destroy",
  "present",
  "composite_begin",
  "composite_blit",
  "composite_commit",
  "set_title",
  "sandbox_depth",
  "sandbox_spawn",
  "sandbox_destroy",
  "sandbox_frame",
  "sandbox_pointer",
  "sandbox_key",
  "sandbox_blit",
  "sandbox_info",
]);

const MAX_SANDBOX_DEPTH = 8;
const MAX_SANDBOX_CHILDREN = 8;
const MAX_BUFFERS = 16;

interface HostBuffer {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
}

interface CachedModule {
  url: string;
  hash: string;
  sizeBytes: number;
  module: WebAssembly.Module;
}

interface WasmExports {
  memory?: WebAssembly.Memory;
  bp_init?: (w: number, h: number) => void;
  bp_frame: (w: number, h: number, dtMs: number) => void;
  bp_pointer?: (kind: number, x: number, y: number, button: number) => void;
  bp_key?: (kind: number, code: number, codepoint: number) => void;
}

export interface WebSessionMetrics {
  title: string;
  frameUs: number;
  memoryKb: number;
  liveBuffers: number;
  depth: number;
  hash: string;
  sizeKb: number;
}

const moduleCache = new Map<string, CachedModule>();
const encoder = new TextEncoder();
const decoder = new TextDecoder();

function aliasToUrl(target: string, selfUrl: string): string {
  const clean = target.trim();
  if (
    clean === "" ||
    clean === "self" ||
    clean === "ballpoint" ||
    clean === "ballpoint.wasm" ||
    clean === "ballpoint_shell.wasm"
  ) {
    return selfUrl;
  }
  if (
    clean === "hellopixels" ||
    clean === "hello-pixels" ||
    clean === "hello_pixels.wasm" ||
    clean === "hellopixels.wasm"
  ) {
    return "/ballpoint/examples/hellopixels.wasm";
  }
  if (
    clean === "paintpad" ||
    clean === "paint-pad" ||
    clean === "paint_pad.wasm" ||
    clean === "paintpad.wasm"
  ) {
    return "/ballpoint/examples/paintpad.wasm";
  }
  return clean;
}

async function shortHashHex(bytes: ArrayBuffer): Promise<string> {
  if (typeof crypto !== "undefined" && crypto.subtle) {
    const digest = await crypto.subtle.digest("SHA-256", bytes);
    return Array.from(new Uint8Array(digest).slice(0, 6))
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
  }
  return "webwasm00000";
}

export async function preloadWasmModule(url: string): Promise<CachedModule> {
  const existing = moduleCache.get(url);
  if (existing) return existing;

  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`Failed to fetch ${url} (${res.status})`);
  }
  const bytes = await res.arrayBuffer();
  const module = await WebAssembly.compile(bytes);

  // Enforce the exact same zero-authority import allowlist as ballpoint-core.
  const unsupported: string[] = [];
  for (const imp of WebAssembly.Module.imports(module)) {
    if (imp.module !== "ballpoint" || !ALLOWED_IMPORTS.has(imp.name)) {
      unsupported.push(`${imp.module}::${imp.name}`);
    }
  }
  if (unsupported.length > 0) {
    throw new Error(`Blocked disallowed imports: ${unsupported.join(", ")}`);
  }

  const entry: CachedModule = {
    url,
    hash: await shortHashHex(bytes),
    sizeBytes: bytes.byteLength,
    module,
  };
  moduleCache.set(url, entry);
  return entry;
}

export async function preloadAllExamples(): Promise<void> {
  await Promise.allSettled([
    preloadWasmModule("/ballpoint/examples/ballpoint.wasm"),
    preloadWasmModule("/ballpoint/examples/hellopixels.wasm"),
    preloadWasmModule("/ballpoint/examples/paintpad.wasm"),
  ]);
}

export class WebTabSession {
  readonly cached: CachedModule;
  readonly depth: number;
  private readonly buffers = new Map<number, HostBuffer>();
  private readonly children = new Map<number, WebTabSession>();
  private nextBufferId = 1;
  private nextSandboxId = 1;
  private presentedBufferId: number | null = null;
  private dirty = false;
  private initialized = false;
  private title = "Wasm app";
  private lastFrameUs = 0;
  private exports!: WasmExports;

  constructor(cached: CachedModule, depth = 0) {
    this.cached = cached;
    this.depth = depth;

    const imports: WebAssembly.Imports = {
      ballpoint: {
        buffer_create: (width: number, height: number): number => {
          if (width <= 0 || height <= 0 || width > 4096 || height > 4096) return -1;
          if (this.buffers.size >= MAX_BUFFERS) return -2;
          const id = this.nextBufferId++;
          this.buffers.set(id, {
            width,
            height,
            rgba: new Uint8ClampedArray(width * height * 4),
          });
          return id;
        },
        buffer_write: (
          bufferId: number,
          srcPtr: number,
          srcLen: number,
          dstX: number,
          dstY: number,
          w: number,
          h: number,
        ): number => {
          const mem = this.exports.memory;
          if (!mem) return -1;
          const buf = this.buffers.get(bufferId);
          if (!buf) return -5;
          const expectedLen = w * h * 4;
          if (srcLen < expectedLen) return -3;
          if (dstX + w > buf.width || dstY + h > buf.height) return -6;

          const src = new Uint8Array(mem.buffer, srcPtr, expectedLen);
          if (dstX === 0 && dstY === 0 && w === buf.width && h === buf.height) {
            buf.rgba.set(src);
          } else {
            const rowBytes = w * 4;
            const stride = buf.width * 4;
            for (let row = 0; row < h; row++) {
              const dstOff = (dstY + row) * stride + dstX * 4;
              const srcOff = row * rowBytes;
              buf.rgba.set(src.subarray(srcOff, srcOff + rowBytes), dstOff);
            }
          }
          return 0;
        },
        buffer_destroy: (bufferId: number): void => {
          this.buffers.delete(bufferId);
          if (this.presentedBufferId === bufferId) {
            this.presentedBufferId = null;
          }
        },
        present: (bufferId: number): number => {
          if (!this.buffers.has(bufferId)) return -1;
          this.presentedBufferId = bufferId;
          this.dirty = true;
          return 0;
        },
        composite_begin: () => -1,
        composite_blit: () => -1,
        composite_commit: () => -1,
        set_title: (ptr: number, len: number): void => {
          const mem = this.exports.memory;
          if (!mem) return;
          const slice = new Uint8Array(mem.buffer, ptr, Math.min(len, 128));
          const text = decoder.decode(slice).trim();
          if (text) this.title = text;
        },
        sandbox_depth: (): number => this.depth,
        sandbox_spawn: (ptr: number, len: number): number => {
          if (this.depth >= MAX_SANDBOX_DEPTH) return -10;
          if (this.children.size >= MAX_SANDBOX_CHILDREN) return -11;
          let target = "";
          if (len > 0 && this.exports.memory) {
            const slice = new Uint8Array(this.exports.memory.buffer, ptr, Math.min(len, 1024));
            target = decoder.decode(slice);
          }
          const url = aliasToUrl(target, this.cached.url);
          const childMod = moduleCache.get(url);
          if (!childMod) return -12;
          try {
            const child = new WebTabSession(childMod, this.depth + 1);
            const id = this.nextSandboxId++;
            this.children.set(id, child);
            return id;
          } catch {
            return -13;
          }
        },
        sandbox_destroy: (sandboxId: number): void => {
          const child = this.children.get(sandboxId);
          if (child) {
            child.destroy();
            this.children.delete(sandboxId);
          }
        },
        sandbox_frame: (sandboxId: number, w: number, h: number, dtMs: number): number => {
          const child = this.children.get(sandboxId);
          if (!child) return -1;
          try {
            child.tickFrame(w, h, dtMs);
            return 0;
          } catch {
            return -2;
          }
        },
        sandbox_pointer: (
          sandboxId: number,
          kind: number,
          x: number,
          y: number,
          button: number,
        ): number => {
          const child = this.children.get(sandboxId);
          if (!child) return -1;
          child.sendPointer(kind, x, y, button);
          return 0;
        },
        sandbox_key: (
          sandboxId: number,
          kind: number,
          code: number,
          codepoint: number,
        ): number => {
          const child = this.children.get(sandboxId);
          if (!child) return -1;
          child.sendKey(kind, code, codepoint);
          return 0;
        },
        sandbox_blit: (
          sandboxId: number,
          dstBufId: number,
          dstX: number,
          dstY: number,
          dstW: number,
          dstH: number,
        ): number => {
          if (dstW <= 0 || dstH <= 0) return 0;
          const child = this.children.get(sandboxId);
          if (!child) return -1;
          const src = child.presentedFrame();
          if (!src) return 1;
          const dst = this.buffers.get(dstBufId);
          if (!dst) return -2;

          const maxX = Math.min(dstX + dstW, dst.width);
          const maxY = Math.min(dstY + dstH, dst.height);
          if (dstX >= dst.width || dstY >= dst.height || maxX <= dstX || maxY <= dstY) {
            return -3;
          }

          const srcW = src.width;
          const srcH = src.height;
          const srcRgba = src.rgba;
          const dstRgba = dst.rgba;
          const dstStride = dst.width;
          for (let y = dstY; y < maxY; y++) {
            const sy = Math.floor(((y - dstY) * srcH) / dstH);
            const srcRow = sy * srcW;
            const dstRow = y * dstStride;
            for (let x = dstX; x < maxX; x++) {
              const sx = Math.floor(((x - dstX) * srcW) / dstW);
              const si = (srcRow + sx) * 4;
              const di = (dstRow + x) * 4;
              dstRgba[di] = srcRgba[si]!;
              dstRgba[di + 1] = srcRgba[si + 1]!;
              dstRgba[di + 2] = srcRgba[si + 2]!;
              dstRgba[di + 3] = srcRgba[si + 3]!;
            }
          }
          return 0;
        },
        sandbox_info: (sandboxId: number, outPtr: number, outLen: number): number => {
          const child = this.children.get(sandboxId);
          if (!child) return -1;
          const mem = this.exports.memory;
          if (!mem) return -2;
          const m = child.metrics();
          const line = `${m.title}|${m.hash}|${Math.round(m.frameUs)}|0|${m.memoryKb}|${m.depth}`;
          const bytes = encoder.encode(line);
          const copyLen = Math.min(bytes.length, outLen);
          new Uint8Array(mem.buffer, outPtr, copyLen).set(bytes.subarray(0, copyLen));
          return copyLen;
        },
      },
    };

    const instance = new WebAssembly.Instance(cached.module, imports);
    this.exports = instance.exports as unknown as WasmExports;
    if (typeof this.exports.bp_frame !== "function") {
      throw new Error("Module does not export bp_frame");
    }
  }

  tickFrame(width: number, height: number, dtMs: number): void {
    const w = Math.max(1, Math.round(width));
    const h = Math.max(1, Math.round(height));
    if (!this.initialized) {
      this.initialized = true;
      this.exports.bp_init?.(w, h);
    }
    const t0 = performance.now();
    this.exports.bp_frame(w, h, Math.max(1, Math.round(dtMs)));
    this.lastFrameUs = Math.round((performance.now() - t0) * 1000);
  }

  sendPointer(kind: number, x: number, y: number, button: number): void {
    this.exports.bp_pointer?.(kind, x, y, button);
  }

  sendKey(kind: number, code: number, codepoint: number): void {
    this.exports.bp_key?.(kind, code, codepoint);
  }

  presentedFrame(): HostBuffer | null {
    if (this.presentedBufferId === null) return null;
    return this.buffers.get(this.presentedBufferId) ?? null;
  }

  takePresentedFrame(): HostBuffer | null {
    if (!this.dirty) return null;
    this.dirty = false;
    return this.presentedFrame();
  }

  metrics(): WebSessionMetrics {
    const memBytes = this.exports.memory?.buffer.byteLength ?? 0;
    return {
      title: this.title,
      frameUs: this.lastFrameUs,
      memoryKb: Math.round(memBytes / 1024),
      liveBuffers: this.buffers.size,
      depth: this.depth,
      hash: this.cached.hash,
      sizeKb: Math.max(1, Math.round(this.cached.sizeBytes / 1024)),
    };
  }

  destroy(): void {
    for (const child of this.children.values()) {
      child.destroy();
    }
    this.children.clear();
    this.buffers.clear();
  }
}

function mapKeyCode(key: string): number {
  switch (key) {
    case "Enter":
      return 1;
    case "Escape":
      return 2;
    case "Backspace":
      return 3;
    case " ":
      return 4;
    case "ArrowLeft":
      return 5;
    case "ArrowRight":
      return 6;
    case "ArrowUp":
      return 7;
    case "ArrowDown":
      return 8;
    default:
      return 0;
  }
}

export class BallpointCanvasController {
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private imageData: ImageData | null = null;
  private session: WebTabSession | null = null;
  private currentUrl: string | null = null;
  private rafId: number | null = null;
  private lastTick = 0;
  private boundCleanup: (() => void) | null = null;

  attach(canvas: HTMLCanvasElement | null, wasmUrl: string | null): void {
    if (!canvas || !wasmUrl) {
      this.detach();
      return;
    }
    if (this.canvas === canvas && this.currentUrl === wasmUrl && this.session) {
      return;
    }
    this.detach();
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.currentUrl = wasmUrl;

    const getNorm = (ev: PointerEvent): [number, number] => {
      const rect = canvas.getBoundingClientRect();
      const x = rect.width > 0 ? (ev.clientX - rect.left) / rect.width : 0;
      const y = rect.height > 0 ? (ev.clientY - rect.top) / rect.height : 0;
      return [Math.max(0, Math.min(1, x)), Math.max(0, Math.min(1, y))];
    };

    const dispatchKey = (key: string, kind: number) => {
      const code = mapKeyCode(key);
      const cp = key.length === 1 ? key.codePointAt(0) ?? 0 : 0;
      this.session?.sendKey(kind, code, cp);
    };

    const onMove = (ev: PointerEvent) => {
      const [x, y] = getNorm(ev);
      this.session?.sendPointer(0, x, y, Math.max(0, ev.button));
    };
    const onDown = (ev: PointerEvent) => {
      canvas.focus({ preventScroll: true });
      try {
        canvas.setPointerCapture(ev.pointerId);
      } catch {
        // Ignore capture failures on synthetic or unsupported pointer events.
      }
      const [x, y] = getNorm(ev);
      this.session?.sendPointer(1, x, y, Math.max(0, ev.button));
    };
    const onUpOrCancel = (ev: PointerEvent) => {
      try {
        if (canvas.hasPointerCapture(ev.pointerId)) {
          canvas.releasePointerCapture(ev.pointerId);
        }
      } catch {
        // Ignore capture release failures.
      }
      const [x, y] = getNorm(ev);
      this.session?.sendPointer(2, x, y, Math.max(0, ev.button));
    };
    const onKeyDown = (ev: KeyboardEvent) => {
      const code = mapKeyCode(ev.key);
      if (code === 4) ev.preventDefault();
      dispatchKey(ev.key, 0);
    };
    const onKeyUp = (ev: KeyboardEvent) => {
      dispatchKey(ev.key, 1);
    };
    const onCustomKey = (ev: Event) => {
      const detail = (ev as CustomEvent<{ key?: string }>).detail;
      if (!detail?.key) return;
      dispatchKey(detail.key, 0);
      dispatchKey(detail.key, 1);
    };
    const onCustomReset = () => {
      if (!this.session) return;
      const cached = this.session.cached;
      this.session.destroy();
      this.session = new WebTabSession(cached, 0);
      this.lastTick = performance.now();
    };

    canvas.addEventListener("pointermove", onMove);
    canvas.addEventListener("pointerdown", onDown);
    canvas.addEventListener("pointerup", onUpOrCancel);
    canvas.addEventListener("pointercancel", onUpOrCancel);
    canvas.addEventListener("keydown", onKeyDown);
    canvas.addEventListener("keyup", onKeyUp);
    canvas.addEventListener("ballpoint:key", onCustomKey);
    canvas.addEventListener("ballpoint:reset", onCustomReset);
    this.boundCleanup = () => {
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointerup", onUpOrCancel);
      canvas.removeEventListener("pointercancel", onUpOrCancel);
      canvas.removeEventListener("keydown", onKeyDown);
      canvas.removeEventListener("keyup", onKeyUp);
      canvas.removeEventListener("ballpoint:key", onCustomKey);
      canvas.removeEventListener("ballpoint:reset", onCustomReset);
    };

    if (this.ctx) {
      this.ctx.fillStyle = "#0b0d14";
      this.ctx.fillRect(0, 0, canvas.width || 640, canvas.height || 420);
    }

    const targetUrl = wasmUrl;
    void (async () => {
      try {
        await preloadAllExamples();
        const cached = await preloadWasmModule(targetUrl);
        if (this.canvas !== canvas || this.currentUrl !== targetUrl) return;
        this.session = new WebTabSession(cached, 0);
        this.lastTick = performance.now();
        this.startLoop();
      } catch {
        // Keep canvas cleanly blank if module loading fails offline.
      }
    })();
  }

  private startLoop(): void {
    const step = (now: number) => {
      if (!this.session || !this.canvas || !this.ctx) return;
      const dtMs = Math.min(100, Math.max(1, now - this.lastTick));
      this.lastTick = now;

      const rect = this.canvas.getBoundingClientRect();
      const viewW = rect.width > 0 ? Math.max(1, Math.round(rect.width)) : 640;
      const viewH = rect.height > 0 ? Math.max(1, Math.round(rect.height)) : 420;

      this.session.tickFrame(viewW, viewH, dtMs);
      const frame = this.session.takePresentedFrame();
      if (frame) {
        if (this.canvas.width !== frame.width || this.canvas.height !== frame.height) {
          this.canvas.width = frame.width;
          this.canvas.height = frame.height;
          this.imageData = this.ctx.createImageData(frame.width, frame.height);
        }
        if (this.imageData) {
          this.imageData.data.set(frame.rgba);
          this.ctx.putImageData(this.imageData, 0, 0);
        }
      }

      this.rafId = requestAnimationFrame(step);
    };
    this.rafId = requestAnimationFrame(step);
  }

  detach(): void {
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
    this.boundCleanup?.();
    this.boundCleanup = null;
    this.session?.destroy();
    this.session = null;
    this.canvas = null;
    this.ctx = null;
    this.imageData = null;
    this.currentUrl = null;
  }
}

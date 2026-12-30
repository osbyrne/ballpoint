import { describe, expect, it } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { preloadAllExamples, preloadWasmModule, WebTabSession } from "./ballpointHost.ts";

describe("Ballpoint Chrome Wasm + Canvas host", () => {
  it("runs Ballpoint recursively and launches Hello Pixels & Paint Pad inside nested containers", async () => {
    const publicDir = join(import.meta.dir, "../public");
    const originalFetch = globalThis.fetch;

    // Serve real built `.wasm` artifacts from site/public/examples/.
    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.pathname : input.url;
      const bytes = readFileSync(join(publicDir, url.slice("/ballpoint".length)));
      return new Response(bytes, { status: 200 });
    }) as typeof fetch;

    try {
      await preloadAllExamples();
      const ballpointMod = await preloadWasmModule("/ballpoint/examples/ballpoint.wasm");
      const session = new WebTabSession(ballpointMod, 0);

      // Frame 1 at depth 0 (New tab launcher)
      session.tickFrame(640, 420, 16);
      const frame0 = session.takePresentedFrame();
      expect(frame0).not.toBeNull();
      expect(frame0!.width).toBe(640);
      const frame0Snapshot = frame0!.rgba.slice();
      expect(session.metrics().title).toBe("Ballpoint (Wasm)");

      // Click "Nest Ballpoint" toolbar button at depth 0 -> spawns depth 1
      session.sendPointer(1, 0.08, 0.085, 0);
      session.tickFrame(640, 420, 16);
      const frame1 = session.takePresentedFrame();
      expect(frame1).not.toBeNull();
      const frame1Snapshot = frame1!.rgba.slice();

      // Press '1' forwarded into depth 1 -> spawns depth 2
      session.sendKey(0, 0, "1".codePointAt(0)!);
      session.tickFrame(640, 420, 16);
      const frame2 = session.takePresentedFrame();
      expect(frame2).not.toBeNull();
      const frame2Snapshot = frame2!.rgba.slice();

      // Press '2' forwarded into depth 2 -> spawns Hello Pixels inside depth 2
      session.sendKey(0, 0, "2".codePointAt(0)!);
      session.tickFrame(640, 420, 16);
      session.tickFrame(640, 420, 16);
      const frameHello = session.takePresentedFrame();
      expect(frameHello).not.toBeNull();

      // Verify pixels actually changed between depth 0 -> depth 1 -> depth 2 -> Hello Pixels
      const countDiffs = (a: Uint8ClampedArray, b: Uint8ClampedArray) => {
        let n = 0;
        for (let i = 0; i < a.length; i += 4) {
          if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2]) n++;
        }
        return n;
      };
      expect(countDiffs(frame0Snapshot, frame1Snapshot)).toBeGreaterThan(5_000);
      expect(countDiffs(frame1Snapshot, frame2Snapshot)).toBeGreaterThan(5_000);
      expect(countDiffs(frame2Snapshot, frameHello!.rgba)).toBeGreaterThan(50_000);

      // Click "Paint Pad" toolbar button at depth 0 -> launches Paint Pad cleanly
      const frameHelloSnapshot = frameHello!.rgba.slice();
      session.sendPointer(1, 0.34, 0.085, 0);
      session.tickFrame(640, 420, 16);
      const framePaint = session.takePresentedFrame();
      expect(framePaint).not.toBeNull();
      expect(countDiffs(frameHelloSnapshot, framePaint!.rgba)).toBeGreaterThan(50_000);

      // Mobile viewport dimensions at 32/21 aspect ratio still produce full crisp 640x420 shell buffer
      const mobileSession = new WebTabSession(ballpointMod, 0);
      mobileSession.tickFrame(358, 235, 16);
      const mobileFrame = mobileSession.takePresentedFrame();
      expect(mobileFrame).not.toBeNull();
      expect(mobileFrame!.width).toBe(640);
      expect(mobileFrame!.height).toBe(420);
      mobileSession.destroy();

      session.destroy();
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});

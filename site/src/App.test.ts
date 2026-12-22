import { describe, expect, it, mock } from "bun:test";
import { Effect } from "effect";
import { HtmlServer } from "effect/ui/html";

// StyleX compiles at build time via @stylexjs/unplugin; stub runtime helpers under raw `bun test`.
mock.module("@stylexjs/stylex", () => ({
  create: <T extends Record<string, unknown>>(styles: T): T => styles,
  attrs: () => ({ class: "sx" }),
}));

describe("Ballpoint landing page", () => {
  it("renders home overview via Effect UI", async () => {
    const { App } = await import("./App.ts");
    const { html } = await Effect.runPromise(
      HtmlServer.renderToHtml(App, { initialPath: "/" }),
    );
    expect(html).toContain("An app browser built from the framebuffer up.");
    expect(html).toContain("/icon.png");
    expect(html).toContain("Hello Pixels");
    expect(html).toContain("Paint Pad");
    expect(html).toContain("Sandbox inspector");
    expect(html).toContain("Exokernel stack, top to bottom");
    expect(html).toContain("/examples");
  });

  it("renders /examples directory with direct wasm package links", async () => {
    const { App } = await import("./App.ts");
    const { html } = await Effect.runPromise(
      HtmlServer.renderToHtml(App, { initialPath: "/examples" }),
    );
    expect(html).toContain("Example Wasm packages");
    expect(html).toContain("/examples/paintpad.wasm");
    expect(html).toContain("ballpoint.osbyrne.workers.dev/examples/paintpad.wasm");
    expect(html).toContain("/examples/hellopixels.wasm");
    expect(html).toContain("ballpoint.osbyrne.workers.dev/examples/hellopixels.wasm");
  });
});

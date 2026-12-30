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
      HtmlServer.renderToHtml(App, { initialPath: "/ballpoint/" }),
    );
    expect(html).toContain("An app browser built from the framebuffer up.");
    expect(html).toContain('href="https://github.com/osbyrne/ballpoint/releases/latest/download/Ballpoint-macos-arm64.dmg"');
    expect(html).toContain('href="nix-app-store://install?flake=github%3Aosbyrne%2Fballpoint&amp;name=Ballpoint"');
    expect(html).toContain("Download with Nix App Store");
    expect(html).not.toContain("Rust + Rune + zero-authority WebAssembly");
    expect(html).toContain("/ballpoint/icon.png");
    expect(html).toContain("Ballpoint (recursive)");
    expect(html).toContain("/ballpoint/examples/ballpoint.wasm");
    expect(html).toContain("Hello Pixels");
    expect(html).toContain("Paint Pad");
    expect(html).toContain("Sandbox inspector");
    expect(html).toContain("Exokernel stack, top to bottom");
    expect(html).toContain("/ballpoint/examples");
    expect(html).toContain('aria-controls="primary-nav"');
    expect(html).toContain('aria-expanded="false"');
    expect(html).toContain('data-ballpoint-tabs="true"');
    expect(html).toContain("Nest Ballpoint");
    expect(html).toContain("Reset");
  });

  it("renders /examples directory with direct wasm package links", async () => {
    const { App } = await import("./App.ts");
    const { html } = await Effect.runPromise(
      HtmlServer.renderToHtml(App, { initialPath: "/ballpoint/examples" }),
    );
    expect(html).toContain("Example Wasm packages");
    expect(html).toContain("/ballpoint/examples/ballpoint.wasm");
    expect(html).toContain("osbyrne.me/ballpoint/examples/ballpoint.wasm");
    expect(html).toContain("/ballpoint/examples/paintpad.wasm");
    expect(html).toContain("osbyrne.me/ballpoint/examples/paintpad.wasm");
    expect(html).toContain("/ballpoint/examples/hellopixels.wasm");
    expect(html).toContain("osbyrne.me/ballpoint/examples/hellopixels.wasm");
  });
});

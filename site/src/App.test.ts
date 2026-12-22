import { describe, expect, it, mock } from "bun:test";
import { Effect } from "effect";
import { HtmlServer } from "effect/ui/html";

// StyleX compiles at build time via @stylexjs/unplugin; stub runtime helpers under raw `bun test`.
mock.module("@stylexjs/stylex", () => ({
  create: <T extends Record<string, unknown>>(styles: T): T => styles,
  attrs: () => ({ class: "sx" }),
}));

describe("Ballpoint landing page", () => {
  it("renders hero, interactive preview, architecture explorer, and quickstart via Effect UI", async () => {
    const { App } = await import("./App.ts");
    const { html } = await Effect.runPromise(HtmlServer.renderToHtml(App, {}));
    expect(html).toContain("An app browser built from the framebuffer up.");
    expect(html).toContain("Hello Pixels");
    expect(html).toContain("Paint Pad");
    expect(html).toContain("Sandbox inspector");
    expect(html).toContain("Exokernel stack, top to bottom");
    expect(html).toContain("package-macos.sh");
  });
});

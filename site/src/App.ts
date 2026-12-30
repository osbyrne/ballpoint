import * as stylex from "@stylexjs/stylex";
import { Command, UiSchema } from "effect/ui";
import { Html } from "effect/ui/html";
import { Effect, Schema } from "effect";

const TabId = Schema.Literals(["ballpoint", "hello", "paint", "blocked"]);
type TabId = typeof TabId.Type;

const LayerId = Schema.Literals(["apps", "modules", "host", "os"]);
type LayerId = typeof LayerId.Type;

const PageId = Schema.Literals(["home", "examples"]);
type PageId = typeof PageId.Type;

const Props = Schema.Struct({
  initialPath: Schema.String,
});

const Model = Schema.Struct({
  page: PageId,
  activeTab: TabId,
  inspectorOpen: Schema.Boolean,
  activeLayer: LayerId,
  copiedCommand: Schema.NullOr(Schema.String),
  menuOpen: Schema.Boolean,
});

const Message = UiSchema.TaggedEnum({
  Navigate: { page: PageId },
  SelectTab: { tab: TabId },
  ToggleInspector: {},
  SelectLayer: { layer: LayerId },
  CopyCommand: { id: Schema.String, text: Schema.String },
  CopiedAck: { id: Schema.String },
  ToggleMenu: {},
  CloseMenu: {},
  SendCanvasKey: { key: Schema.String },
  ResetCanvas: {},
  CanvasActionAck: {},
});

const PushHistory = Command.make(
  "PushHistory",
  { args: { path: Schema.String } },
  ({ path }) =>
    Effect.sync(() => {
      if (typeof window !== "undefined" && window.location.pathname !== path) {
        window.history.pushState(null, "", path);
        window.scrollTo({ top: 0 });
      }
    }).pipe(Effect.as(Message.Navigate({ page: path.startsWith("/ballpoint/examples") ? "examples" : "home" }))),
);

interface ExamplePackage {
  readonly id: string;
  readonly name: string;
  readonly filename: string;
  readonly path: string;
  readonly displayUrl: string;
  readonly size: string;
  readonly summary: string;
  readonly controls: string;
  readonly exports: string;
}

const EXAMPLE_PACKAGES: ReadonlyArray<ExamplePackage> = [
  {
    id: "ballpoint",
    name: "Ballpoint (recursive)",
    filename: "ballpoint.wasm",
    path: "/ballpoint/examples/ballpoint.wasm",
    displayUrl: "osbyrne.me/ballpoint/examples/ballpoint.wasm",
    size: "51 kB",
    summary:
      "Ballpoint itself compiled to WebAssembly. Spawns isolated child Wasm containers recursively inside itself up to depth 8.",
    controls:
      "Click Nest Ballpoint to recurse, or launch Hello Pixels and Paint Pad inside nested tabs.",
    exports: "memory, bp_init, bp_frame, bp_pointer, bp_key",
  },
  {
    id: "paintpad",
    name: "Paint Pad",
    filename: "paintpad.wasm",
    path: "/ballpoint/examples/paintpad.wasm",
    displayUrl: "osbyrne.me/ballpoint/examples/paintpad.wasm",
    size: "28 kB",
    summary:
      "Stateful zero-authority drawing pad rendered into an opaque host pixel buffer. Uploads frames only when dirty.",
    controls: "Click and drag to paint, click swatches or press 1-6 for color, +/- for brush size, C to clear.",
    exports: "memory, bp_init, bp_frame, bp_pointer, bp_key",
  },
  {
    id: "hellopixels",
    name: "Hello Pixels",
    filename: "hellopixels.wasm",
    path: "/ballpoint/examples/hellopixels.wasm",
    displayUrl: "osbyrne.me/ballpoint/examples/hellopixels.wasm",
    size: "28 kB",
    summary:
      "Animated procedural wave framebuffer running in pure WebAssembly with pointer tracking and expanding click ripples.",
    controls: "Move pointer to guide the glow, click to spawn ripples, press 1-3 or Space to cycle palettes.",
    exports: "memory, bp_init, bp_frame, bp_pointer, bp_key",
  },
];

const CopyToClipboard = Command.make(
  "CopyToClipboard",
  { args: { id: Schema.String, text: Schema.String } },
  ({ id, text }) =>
    Effect.tryPromise(() => navigator.clipboard.writeText(text)).pipe(
      Effect.match({
        onSuccess: () => Message.CopiedAck({ id }),
        onFailure: () => Message.CopiedAck({ id }),
      }),
    ),
);

const DispatchCanvasKey = Command.make(
  "DispatchCanvasKey",
  { args: { key: Schema.String } },
  ({ key }) =>
    Effect.sync(() => {
      if (typeof document === "undefined") return;
      const canvas = document.querySelector<HTMLCanvasElement>("canvas[data-ballpoint-wasm]");
      canvas?.dispatchEvent(new CustomEvent("ballpoint:key", { detail: { key } }));
    }).pipe(Effect.as(Message.CanvasActionAck())),
);

const DispatchCanvasReset = Command.make(
  "DispatchCanvasReset",
  { args: {} },
  () =>
    Effect.sync(() => {
      if (typeof document === "undefined") return;
      const canvas = document.querySelector<HTMLCanvasElement>("canvas[data-ballpoint-wasm]");
      canvas?.dispatchEvent(new CustomEvent("ballpoint:reset"));
    }).pipe(Effect.as(Message.CanvasActionAck())),
);

interface CanvasControl {
  readonly id: string;
  readonly label: string;
  readonly kind: "key" | "reset";
  readonly key?: string;
}

interface DemoTabInfo {
  readonly id: TabId;
  readonly title: string;
  readonly url: string;
  readonly wasmUrl: string | null;
  readonly hash: string;
  readonly cacheLabel: string;
  readonly size: string;
  readonly frameUs: string;
  readonly fuel: string;
  readonly memory: string;
  readonly containers: string;
  readonly status: "running" | "blocked";
  readonly headline: string;
  readonly caption: string;
  readonly touchHint: string;
  readonly controls: ReadonlyArray<CanvasControl>;
}

const DEMO_TABS: ReadonlyArray<DemoTabInfo> = [
  {
    id: "ballpoint",
    title: "Ballpoint (recursive)",
    url: "osbyrne.me/ballpoint/examples/ballpoint.wasm",
    wasmUrl: "/ballpoint/examples/ballpoint.wasm",
    hash: "recursive",
    cacheLabel: "Live in Chrome Wasm + Canvas",
    size: "51 kB",
    frameUs: "Live",
    fuel: "Host-metered",
    memory: "Isolated store",
    containers: "Allow (max depth 8)",
    status: "running",
    headline: "Ballpoint running inside Chrome, with recursive Wasm containers",
    caption:
      "Click Nest Ballpoint to spawn Ballpoint inside Ballpoint, or launch Hello Pixels and Paint Pad inside a nested container.",
    touchHint: "Tap cards or controls to nest containers",
    controls: [
      { id: "nest", label: "Nest Ballpoint", kind: "key", key: "1" },
      { id: "hello", label: "Hello Pixels", kind: "key", key: "2" },
      { id: "paint", label: "Paint Pad", kind: "key", key: "3" },
      { id: "reset", label: "Reset", kind: "reset" },
    ],
  },
  {
    id: "hello",
    title: "Hello Pixels",
    url: "osbyrne.me/ballpoint/examples/hellopixels.wasm",
    wasmUrl: "/ballpoint/examples/hellopixels.wasm",
    hash: "aa07134ac929",
    cacheLabel: "Live in Chrome Wasm + Canvas",
    size: "28 kB",
    frameUs: "Live",
    fuel: "22.9m / 250m",
    memory: "1,408 kB / 32 MB",
    containers: "none",
    status: "running",
    headline: "Animated wave shader rendered in zero-authority Wasm",
    caption:
      "Pointer moves guide the glow, clicks spawn ripples, and keys 1-3 cycle palettes. Zero filesystem or network imports exist in the binary.",
    touchHint: "Drag to guide glow, tap for ripples",
    controls: [{ id: "palette", label: "Next palette", kind: "key", key: " " }],
  },
  {
    id: "paint",
    title: "Paint Pad",
    url: "osbyrne.me/ballpoint/examples/paintpad.wasm",
    wasmUrl: "/ballpoint/examples/paintpad.wasm",
    hash: "2aeac39e2e46",
    cacheLabel: "Live in Chrome Wasm + Canvas",
    size: "28 kB",
    frameUs: "Live",
    fuel: "1.8m / 250m",
    memory: "1,152 kB / 32 MB",
    containers: "none",
    status: "running",
    headline: "Stateful drawing canvas with opaque buffer handles",
    caption:
      "Only uploads pixels when dirty. Swatches, strokes, and canvas clearing all run inside isolated Wasm linear memory.",
    touchHint: "Drag to draw, tap top swatches for color",
    controls: [
      { id: "smaller", label: "Brush -", kind: "key", key: "-" },
      { id: "larger", label: "Brush +", kind: "key", key: "+" },
      { id: "clear", label: "Clear", kind: "key", key: "c" },
    ],
  },
  {
    id: "blocked",
    title: "untrusted_cli.wasm",
    url: "/Users/dev/downloads/untrusted_cli.wasm",
    wasmUrl: null,
    hash: "blocked",
    cacheLabel: "Rejected before start",
    size: "144 kB",
    frameUs: "0 us",
    fuel: "0 / 250m",
    memory: "0 kB / 32 MB",
    containers: "none",
    status: "blocked",
    headline: "Blocked by zero-authority sandbox",
    caption:
      "Requested ambient import wasi_snapshot_preview1::fd_write. Ballpoint inspects imports before instantiation and denies undelegated authority.",
    touchHint: "",
    controls: [],
  },
];

interface ArchLayer {
  readonly id: LayerId;
  readonly name: string;
  readonly subtitle: string;
  readonly trust: string;
  readonly summary: string;
  readonly contract: string;
}

const ARCH_LAYERS: ReadonlyArray<ArchLayer> = [
  {
    id: "apps",
    name: "WebAssembly apps",
    subtitle: "Untrusted, per-tab isolated sandboxes",
    trust: "Zero ambient authority",
    summary:
      "Any local .wasm binary, file:// URL, or blake3:<hash> address launches inside its own Wasmtime store with strict linear memory, host buffer, and per-frame fuel caps.",
    contract: `#[unsafe(no_mangle)]
pub extern "C" fn bp_frame(w: u32, h: u32, dt_ms: u32) {
    buf.write_all(&pixels);
    buf.present();
}`,
  },
  {
    id: "modules",
    name: "Content-addressed Wasm modules",
    subtitle: "Wayland-style surfaces, 2D drawing, widgets, fonts",
    trust: "Verified by Blake3 hash, deduplicated on disk",
    summary:
      "Instead of baking thirty million lines of legacy browser code into the host, higher-level protocols live above the core as cached, swappable Wasm modules.",
    contract: `interface surface {
  resource wl-surface {
    attach: func(buf: borrow<pixel-buffer>);
    damage: func(area: rect);
    commit: func();
  }
}`,
  },
  {
    id: "host",
    name: "Minimal Rust + Rune host",
    subtitle: "Opaque buffer handles, presentation, raw input",
    trust: "Small, auditable trusted computing base",
    summary:
      "The host enforces object capabilities, resource budgets, and local AOT caching, then blits presented buffers straight onto the GPU via Rune and wgpu.",
    contract: `ballpoint::buffer_create(w, h) -> i32
ballpoint::buffer_write(id, ptr, len, x, y, w, h)
ballpoint::present(id)
ballpoint::composite_blit(id, dst_x, dst_y)`,
  },
  {
    id: "os",
    name: "Long-term microkernel path",
    subtitle: "Same Wasm surface modules, bare-metal display underneath",
    trust: "Hardware-enforced capability boundaries",
    summary:
      "Today the Rust host hands a desktop window to the root Wasm environment. Tomorrow a bare-metal microkernel hands the exact same interface a real display device.",
    contract: `Day 1:  macOS / Linux window -> Rune -> Ballpoint ABI -> Wasm apps
Day 100: Bare-metal microkernel -> GPU buffer handle -> Same Wasm apps`,
  },
];

const QUICKSTART_CMD = `git clone https://github.com/osbyrne/ballpoint && cd ballpoint
cargo build --manifest-path apps/Cargo.toml --target wasm32-unknown-unknown --release
./scripts/package-macos.sh && open ~/Applications/Ballpoint.app`;

const cx = (attrs: { readonly class?: string | undefined }) => attrs.class;

export const App = Html.component({
  name: "BallpointLanding",
  props: Props,
  model: Model,
  message: Message,
}).make({
  init: ($) => ({
    page: $.props.initialPath.startsWith("/ballpoint/examples") ? ("examples" as const) : ("home" as const),
    activeTab: "ballpoint" as const,
    inspectorOpen: true,
    activeLayer: "host" as const,
    copiedCommand: null,
    menuOpen: false,
  }),
  update: {
    Navigate: ($, { page }) => {
      const nextPath = page === "examples" ? "/ballpoint/examples" : "/ballpoint/";
      if ($.model.page === page) {
        return $.evolve({ menuOpen: false });
      }
      return $.evolve({ page, menuOpen: false }).run(PushHistory.make({ path: nextPath }));
    },
    SelectTab: ($, { tab }) => $.evolve({ activeTab: tab }),
    ToggleInspector: ($) => $.evolve({ inspectorOpen: (open) => !open }),
    SelectLayer: ($, { layer }) => $.evolve({ activeLayer: layer }),
    CopyCommand: ($, { id, text }) =>
      $.evolve({ copiedCommand: id }).run(CopyToClipboard.make({ id, text })),
    CopiedAck: ($, { id }) => $.evolve({ copiedCommand: id }),
    ToggleMenu: ($) => $.evolve({ menuOpen: (open) => !open }),
    CloseMenu: ($) => $.evolve({ menuOpen: false }),
    SendCanvasKey: ($, { key }) => $.evolve({}).run(DispatchCanvasKey.make({ key })),
    ResetCanvas: ($) => $.evolve({}).run(DispatchCanvasReset.make({})),
    CanvasActionAck: ($) => $.model,
  },
  view: (h, model) => {
    const activeTab = DEMO_TABS.find((t) => t.id === model.activeTab) ?? DEMO_TABS[0]!;
    const activeLayer = ARCH_LAYERS.find((l) => l.id === model.activeLayer) ?? ARCH_LAYERS[2]!;

    const examplesView = h.section.class(cx(stylex.attrs(styles.hero))).children(
      h.div.class(cx(stylex.attrs(styles.pill))).children(
        h.span.class(cx(stylex.attrs(styles.dotCyan))),
        h.span("Zero-authority WebAssembly examples"),
      ),
      h.h1.class(cx(stylex.attrs(styles.heroTitle))).children(
        "Example Wasm packages",
      ),
      h.p.class(cx(stylex.attrs(styles.heroSub))).children(
        "Paste any URL below directly into Ballpoint's address bar to fetch, hash with Blake3, cache locally, and run inside a zero-authority framebuffer sandbox.",
      ),
      h.div.class(cx(stylex.attrs(styles.grid2))).children(
        ...EXAMPLE_PACKAGES.map((pkg) =>
          h.article.key(pkg.id).class(cx(stylex.attrs(styles.card))).children(
            h.div.class(cx(stylex.attrs(styles.kvRow))).children(
              h.div.class(cx(stylex.attrs(styles.brand))).children(
                h.span.class(cx(stylex.attrs(styles.dotEmerald))),
                h.h2.class(cx(stylex.attrs(styles.cardTitle))).children(pkg.name),
              ),
              h.span.class(cx(stylex.attrs(styles.pill))).children(pkg.size),
            ),
            h.p.class(cx(stylex.attrs(styles.cardText))).children(pkg.summary),
            h.div.class(cx(stylex.attrs(styles.codeBlock))).children(
              h.code(pkg.displayUrl),
            ),
            h.p.class(cx(stylex.attrs(styles.cardText))).children(pkg.controls),
            h.div.class(cx(stylex.attrs(styles.kvRow))).children(
              h.span.class(cx(stylex.attrs(styles.dim))).children(`Exports: ${pkg.exports}`),
            ),
            h.div.class(cx(stylex.attrs(styles.ctaRow))).children(
              h.button
                .attr("type", "button")
                .class(cx(stylex.attrs(styles.primaryBtn)))
                .on("click", Message.CopyCommand({ id: pkg.id, text: pkg.displayUrl }))
                .children(
                  model.copiedCommand === pkg.id ? "Copied URL" : "Copy Ballpoint URL",
                ),
              h.a
                .attr("href", pkg.path)
                .class(cx(stylex.attrs(styles.secondaryBtn)))
                .children(`Direct link (${pkg.filename})`),
            ),
          ),
        ),
      ),
      h.div.class(cx(stylex.attrs(styles.ctaRow))).children(
        h.a
          .attr("href", "/ballpoint/")
          .class(cx(stylex.attrs(styles.secondaryBtn)))
          .on("click", () => Message.Navigate({ page: "home" }), { preventDefault: true })
          .children("Back to overview"),
      ),
    );

    return h.div.class(cx(stylex.attrs(styles.page))).children(
      // Top navigation
      h.header.class(cx(stylex.attrs(styles.nav))).children(
        h.div.class(cx(stylex.attrs(styles.container, styles.navInner))).children(
          h.div.class(cx(stylex.attrs(styles.navTopRow))).children(
            h.a
              .attr("href", "/ballpoint/")
              .class(cx(stylex.attrs(styles.brand)))
              .on("click", () => Message.Navigate({ page: "home" }), { preventDefault: true })
              .children(
                h.img
                  .attr("src", "/ballpoint/icon.png")
                  .attr("alt", "")
                  .attr("width", "30")
                  .attr("height", "30")
                  .class(cx(stylex.attrs(styles.brandMark))),
                h.span("Ballpoint"),
              ),
            h.button
              .attr("type", "button")
              .attr("aria-expanded", model.menuOpen ? "true" : "false")
              .attr("aria-controls", "primary-nav")
              .attr("aria-label", model.menuOpen ? "Close navigation menu" : "Open navigation menu")
              .class(cx(stylex.attrs(styles.menuBtn)))
              .on("click", Message.ToggleMenu())
              .children(model.menuOpen ? "Close" : "Menu"),
          ),
          h.nav
            .attr("id", "primary-nav")
            .attr("aria-label", "Primary")
            .class(cx(stylex.attrs(styles.navLinks, model.menuOpen && styles.navLinksOpen)))
            .children(
              h.a
                .attr("href", "/ballpoint/examples")
                .class(
                  cx(
                    stylex.attrs(
                      styles.navLink,
                      model.page === "examples" && styles.navLinkActive,
                    ),
                  ),
                )
                .on("click", () => Message.Navigate({ page: "examples" }), { preventDefault: true })
                .children("Examples"),
              h.a
                .attr("href", "/ballpoint/#preview")
                .class(cx(stylex.attrs(styles.navLink)))
                .on("click", Message.CloseMenu())
                .children("Preview"),
              h.a
                .attr("href", "/ballpoint/#principles")
                .class(cx(stylex.attrs(styles.navLink)))
                .on("click", Message.CloseMenu())
                .children("Principles"),
              h.a
                .attr("href", "/ballpoint/#architecture")
                .class(cx(stylex.attrs(styles.navLink)))
                .on("click", Message.CloseMenu())
                .children("Architecture"),
              h.a
                .attr("href", "/ballpoint/#quickstart")
                .class(cx(stylex.attrs(styles.navLink)))
                .on("click", Message.CloseMenu())
                .children("Quick start"),
            ),
        ),
      ),

      // Main content
      h.main.attr("id", "top").class(cx(stylex.attrs(styles.container))).children(
        ...(model.page === "examples"
          ? [examplesView]
          : [
        // Hero
        h.section.class(cx(stylex.attrs(styles.hero))).children(
          h.h1.class(cx(stylex.attrs(styles.heroTitle))).children(
            "An app browser built from the framebuffer up.",
          ),
          h.p.class(cx(stylex.attrs(styles.heroSub))).children(
            "Ballpoint drops thirty years of browser cruft. It keeps a tiny Rust host that grants explicit capabilities, caches modules by Blake3 hash, and lets UI protocols evolve in WebAssembly.",
          ),
          h.div.class(cx(stylex.attrs(styles.ctaRow))).children(
            h.a
              .attr("href", "https://github.com/osbyrne/ballpoint/releases/latest/download/Ballpoint-macos-arm64.dmg")
              .class(cx(stylex.attrs(styles.primaryBtn)))
              .children("Download for macOS (Apple silicon)"),
            h.a
              .attr("href", "nix-app-store://install?flake=github%3Aosbyrne%2Fballpoint&name=Ballpoint")
              .class(cx(stylex.attrs(styles.secondaryBtn)))
              .children("Download with Nix App Store"),
          ),
        ),

        // Interactive Browser Preview
        h.section.attr("id", "preview").class(cx(stylex.attrs(styles.windowFrame))).children(
          h.div.class(cx(stylex.attrs(styles.tabStrip))).children(
            h.div
              .attr("data-ballpoint-tabs", "true")
              .class(cx(stylex.attrs(styles.tabsGroup)))
              .children(
                ...DEMO_TABS.map((tab) =>
                  h.button
                    .key(tab.id)
                    .attr("type", "button")
                    .class(
                      cx(
                        stylex.attrs(
                          styles.tabBtn,
                          tab.id === model.activeTab && styles.tabBtnActive,
                        ),
                      ),
                    )
                    .on("click", Message.SelectTab({ tab: tab.id }))
                    .children(
                      h.span.class(
                        cx(
                          stylex.attrs(
                            tab.status === "blocked" ? styles.dotCoral : styles.dotEmerald,
                          ),
                        ),
                      ),
                      h.span(tab.title),
                    ),
                ),
              ),
            h.div.class(cx(stylex.attrs(styles.pill, styles.tabStripPill))).children(
              h.span.class(cx(stylex.attrs(styles.dotEmerald))),
              h.span("Zero-authority Wasm"),
            ),
          ),

          h.div.class(cx(stylex.attrs(styles.urlBar))).children(
            h.div.class(cx(stylex.attrs(styles.urlInputFake))).children(activeTab.url),
            h.button
              .attr("type", "button")
              .attr("aria-expanded", model.inspectorOpen ? "true" : "false")
              .class(cx(stylex.attrs(styles.inspectorToggle)))
              .on("click", Message.ToggleInspector())
              .children(
                activeTab.status === "blocked"
                  ? model.inspectorOpen
                    ? "Hide inspector"
                    : "Show inspector"
                  : `blake3:${activeTab.hash} · ${model.inspectorOpen ? "Hide inspector" : "Inspector"}`,
              ),
          ),

          h.div
            .class(
              cx(
                stylex.attrs(
                  styles.windowBody,
                  model.inspectorOpen && styles.windowBodySplit,
                ),
              ),
            )
            .children(
              // Viewport stage
              h.div
                .class(
                  cx(
                    stylex.attrs(
                      styles.viewportStage,
                      model.activeTab !== "blocked" && styles.stageCanvas,
                      model.activeTab === "blocked" && styles.stageBlocked,
                    ),
                  ),
                )
                .children(
                  ...(activeTab.status === "blocked"
                    ? [
                        h.div.class(cx(stylex.attrs(styles.blockedCard))).children(
                          h.div.class(cx(stylex.attrs(styles.brand))).children(
                            h.span.class(cx(stylex.attrs(styles.dotCoral))),
                            h.span(activeTab.headline),
                          ),
                          h.p.class(cx(stylex.attrs(styles.cardText))).children(activeTab.caption),
                        ),
                      ]
                    : [
                        h.canvas
                          .attr("data-ballpoint-wasm", activeTab.wasmUrl ?? "")
                          .attr("tabindex", "0")
                          .attr("aria-label", activeTab.headline)
                          .class(cx(stylex.attrs(styles.liveCanvas))),
                        h.div.class(cx(stylex.attrs(styles.canvasBar))).children(
                          h.span.class(cx(stylex.attrs(styles.canvasHint))).children(activeTab.touchHint),
                          h.div.class(cx(stylex.attrs(styles.canvasControls))).children(
                            ...activeTab.controls.map((ctrl) =>
                              h.button
                                .key(`${activeTab.id}-${ctrl.id}`)
                                .attr("type", "button")
                                .class(cx(stylex.attrs(styles.canvasCtrlBtn)))
                                .on(
                                  "click",
                                  ctrl.kind === "reset"
                                    ? Message.ResetCanvas()
                                    : Message.SendCanvasKey({ key: ctrl.key ?? "" }),
                                )
                                .children(ctrl.label),
                            ),
                          ),
                        ),
                      ]),
                ),

              // Sandbox inspector drawer
              ...(model.inspectorOpen
                ? [
                    h.aside.class(cx(stylex.attrs(styles.inspectorPane))).children(
                      h.strong("Sandbox inspector"),
                      h.div.class(cx(stylex.attrs(styles.inspectorGrid))).children(
                        h.div.class(cx(stylex.attrs(styles.inspectorBox))).children(
                          h.span.class(cx(stylex.attrs(styles.dim))).children("Content identity"),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Blake3"),
                            h.span.class(cx(stylex.attrs(styles.cyanText, styles.kvValue))).children(
                              activeTab.hash,
                            ),
                          ),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Local cache"),
                            h.span
                              .class(
                                cx(
                                  stylex.attrs(
                                    model.activeTab === "blocked"
                                      ? styles.coralText
                                      : styles.emeraldText,
                                    styles.kvValue,
                                  ),
                                ),
                              )
                              .children(activeTab.cacheLabel),
                          ),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Binary size"),
                            h.span.class(cx(stylex.attrs(styles.kvValue))).children(activeTab.size),
                          ),
                        ),
                        h.div.class(cx(stylex.attrs(styles.inspectorBox))).children(
                          h.span.class(cx(stylex.attrs(styles.dim))).children("Granted capabilities"),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Framebuffer"),
                            h.span
                              .class(
                                cx(
                                  stylex.attrs(
                                    model.activeTab === "blocked"
                                      ? styles.coralText
                                      : styles.emeraldText,
                                    styles.kvValue,
                                  ),
                                ),
                              )
                              .children(
                                activeTab.status === "blocked" ? "Denied" : "Allow (buffer handles)",
                              ),
                          ),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Containers"),
                            h.span
                              .class(
                                cx(
                                  stylex.attrs(
                                    model.activeTab === "ballpoint"
                                      ? styles.cyanText
                                      : styles.coralText,
                                    styles.kvValue,
                                  ),
                                ),
                              )
                              .children(activeTab.containers),
                          ),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Filesystem"),
                            h.span.class(cx(stylex.attrs(styles.coralText, styles.kvValue))).children(
                              "none",
                            ),
                          ),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Network"),
                            h.span.class(cx(stylex.attrs(styles.coralText, styles.kvValue))).children(
                              "none",
                            ),
                          ),
                        ),
                        h.div.class(cx(stylex.attrs(styles.inspectorBox))).children(
                          h.span.class(cx(stylex.attrs(styles.dim))).children("Live telemetry"),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Fuel"),
                            h.span.class(cx(stylex.attrs(styles.kvValue))).children(activeTab.fuel),
                          ),
                          h.div.class(cx(stylex.attrs(styles.kvRow))).children(
                            h.span.class(cx(stylex.attrs(styles.muted))).children("Linear memory"),
                            h.span.class(cx(stylex.attrs(styles.kvValue))).children(
                              activeTab.memory,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ]
                : []),
            ),
        ),

        // Core principles
        h.section.attr("id", "principles").class(cx(stylex.attrs(styles.section))).children(
          h.h2.class(cx(stylex.attrs(styles.sectionTitle))).children("Built around three constraints"),
          h.p.class(cx(stylex.attrs(styles.sectionLead))).children(
            "Instead of bolting sandboxes onto legacy runtimes, Ballpoint makes isolation, deduplication, and minimal host interfaces the default.",
          ),
          h.div.class(cx(stylex.attrs(styles.grid3))).children(
            h.article.class(cx(stylex.attrs(styles.card))).children(
              h.h3.class(cx(stylex.attrs(styles.cardTitle))).children("Object capabilities by default"),
              h.p.class(cx(stylex.attrs(styles.cardText))).children(
                "Every tab starts with zero ambient authority. No filesystem, no network sockets, and no hidden host hooks; every resource is an explicit, bounded capability.",
              ),
            ),
            h.article.class(cx(stylex.attrs(styles.card))).children(
              h.h3.class(cx(stylex.attrs(styles.cardTitle))).children("Content-addressed AOT cache"),
              h.p.class(cx(stylex.attrs(styles.cardText))).children(
                "Every .wasm binary is hashed with Blake3, deduplicated locally, and ahead-of-time compiled once so repeat launches and shared UI modules start instantaneously.",
              ),
            ),
            h.article.class(cx(stylex.attrs(styles.card))).children(
              h.h3.class(cx(stylex.attrs(styles.cardTitle))).children("Minimal core, modular protocols"),
              h.p.class(cx(stylex.attrs(styles.cardText))).children(
                "The host exposes opaque pixel buffers, presentation, and raw input. Wayland-style compositors, widget toolkits, and document viewers ship as cached Wasm modules.",
              ),
            ),
          ),
        ),

        // Interactive architecture explorer
        h.section.attr("id", "architecture").class(cx(stylex.attrs(styles.section))).children(
          h.h2.class(cx(stylex.attrs(styles.sectionTitle))).children("Exokernel stack, top to bottom"),
          h.p.class(cx(stylex.attrs(styles.sectionLead))).children(
            "Select a layer to inspect its trust boundary and interface contract.",
          ),
          h.div.class(cx(stylex.attrs(styles.archGrid))).children(
            h.div.class(cx(stylex.attrs(styles.layerList))).children(
              ...ARCH_LAYERS.map((layer) =>
                h.button
                  .key(layer.id)
                  .attr("type", "button")
                  .class(
                    cx(
                      stylex.attrs(
                        styles.layerButton,
                        layer.id === model.activeLayer && styles.layerButtonActive,
                      ),
                    ),
                  )
                  .on("click", Message.SelectLayer({ layer: layer.id }))
                  .children(
                    h.strong(layer.name),
                    h.span.class(cx(stylex.attrs(styles.muted))).children(layer.subtitle),
                  ),
              ),
            ),
            h.div.class(cx(stylex.attrs(styles.layerDetail))).children(
              h.div.class(cx(stylex.attrs(styles.pill))).children(
                h.span.class(cx(stylex.attrs(styles.dotCyan))),
                h.span(activeLayer.trust),
              ),
              h.h3.class(cx(stylex.attrs(styles.cardTitle))).children(activeLayer.name),
              h.p.class(cx(stylex.attrs(styles.cardText))).children(activeLayer.summary),
              h.pre.class(cx(stylex.attrs(styles.codeBlock))).children(
                h.code(activeLayer.contract),
              ),
            ),
          ),
        ),

        // Quick start
        h.section.attr("id", "quickstart").class(cx(stylex.attrs(styles.section))).children(
          h.h2.class(cx(stylex.attrs(styles.sectionTitle))).children("Run Ballpoint locally"),
          h.p.class(cx(stylex.attrs(styles.sectionLead))).children(
            "Build the sample 28 kB WebAssembly framebuffer apps and launch the native macOS bundle, or download the signed .dmg from GitHub Releases on every tagged build.",
          ),
          h.pre.class(cx(stylex.attrs(styles.codeBlock))).children(h.code(QUICKSTART_CMD)),
          h.div.class(cx(stylex.attrs(styles.ctaRow))).children(
            h.button
              .attr("type", "button")
              .class(cx(stylex.attrs(styles.primaryBtn)))
              .on("click", Message.CopyCommand({ id: "quick", text: QUICKSTART_CMD }))
              .children(
                model.copiedCommand === "quick" ? "Copied to clipboard" : "Copy quick start",
              ),
          ),
        ),
      ]),
      ),

      // Footer
      h.footer.class(cx(stylex.attrs(styles.footer))).children(
        h.div.class(cx(stylex.attrs(styles.container, styles.footerInner))).children(
          h.span("Ballpoint · Rust, Rune, Wasmtime, Blake3"),
          h.span("Landing page built with Bun, Effect, Effect UI, StyleX, and Alchemy"),
        ),
      ),
    );
  },
});

export const styles = stylex.create({
  page: {
    minHeight: "100vh",
    backgroundColor: "#0d0f16",
    backgroundImage:
      "radial-gradient(ellipse 80% 50% at 50% -10%, rgba(56, 189, 248, 0.14), transparent 60%), radial-gradient(ellipse 60% 40% at 85% 15%, rgba(52, 211, 153, 0.08), transparent 55%)",
    color: "#f0f4fc",
    display: "flex",
    flexDirection: "column",
  },
  container: {
    width: "100%",
    maxWidth: "1060px",
    marginInline: "auto",
    paddingInline: {
      default: "24px",
      "@media (max-width: 640px)": "16px",
    },
  },
  nav: {
    width: "100%",
  },
  navInner: {
    display: "flex",
    flexDirection: {
      default: "row",
      "@media (max-width: 720px)": "column",
    },
    alignItems: {
      default: "center",
      "@media (max-width: 720px)": "stretch",
    },
    justifyContent: "space-between",
    paddingBlock: {
      default: "24px",
      "@media (max-width: 720px)": "14px",
    },
    gap: {
      default: "16px",
      "@media (max-width: 720px)": "0px",
    },
  },
  navTopRow: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "12px",
    width: {
      default: "auto",
      "@media (max-width: 720px)": "100%",
    },
  },
  brand: {
    display: "flex",
    alignItems: "center",
    gap: "10px",
    fontWeight: 600,
    fontSize: "16px",
    letterSpacing: "-0.01em",
    minWidth: 0,
  },
  brandMark: {
    width: "30px",
    height: "30px",
    display: "block",
    flexShrink: 0,
  },
  menuBtn: {
    display: {
      default: "none",
      "@media (max-width: 720px)": "inline-flex",
    },
    alignItems: "center",
    justifyContent: "center",
    minHeight: "38px",
    paddingBlock: "7px",
    paddingInline: "14px",
    borderRadius: "9px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#2a2f40",
    backgroundColor: {
      default: "#141824",
      ":hover": "#1c2233",
    },
    color: "#e2e8f0",
    fontSize: "14px",
    fontWeight: 500,
    cursor: "pointer",
  },
  navLinks: {
    display: {
      default: "flex",
      "@media (max-width: 720px)": "none",
    },
    flexDirection: {
      default: "row",
      "@media (max-width: 720px)": "column",
    },
    alignItems: {
      default: "center",
      "@media (max-width: 720px)": "stretch",
    },
    gap: {
      default: "20px",
      "@media (max-width: 720px)": "4px",
    },
    width: {
      default: "auto",
      "@media (max-width: 720px)": "100%",
    },
    marginTop: {
      default: "0px",
      "@media (max-width: 720px)": "12px",
    },
    paddingTop: {
      default: "0px",
      "@media (max-width: 720px)": "10px",
    },
    borderTopWidth: {
      default: "0px",
      "@media (max-width: 720px)": "1px",
    },
    borderTopStyle: "solid",
    borderTopColor: "#232838",
    fontSize: {
      default: "14px",
      "@media (max-width: 720px)": "15px",
    },
    color: "#949eb4",
  },
  navLinksOpen: {
    display: {
      default: "flex",
      "@media (max-width: 720px)": "flex",
    },
  },
  navLink: {
    color: {
      default: "#949eb4",
      ":hover": "#f0f4fc",
    },
    backgroundColor: {
      default: "transparent",
      "@media (max-width: 720px)": {
        default: "transparent",
        ":hover": "#161a26",
      },
    },
    paddingBlock: {
      default: "0px",
      "@media (max-width: 720px)": "10px",
    },
    paddingInline: {
      default: "0px",
      "@media (max-width: 720px)": "12px",
    },
    borderRadius: {
      default: "0px",
      "@media (max-width: 720px)": "8px",
    },
    transitionProperty: "color, background-color",
    transitionDuration: "140ms",
  },
  navLinkActive: {
    color: "#38bdf8",
    fontWeight: 600,
  },
  hero: {
    paddingTop: {
      default: "80px",
      "@media (max-width: 640px)": "28px",
    },
    paddingBottom: {
      default: "56px",
      "@media (max-width: 640px)": "28px",
    },
    display: "flex",
    flexDirection: "column",
    alignItems: "flex-start",
    gap: {
      default: "22px",
      "@media (max-width: 640px)": "16px",
    },
  },
  pill: {
    display: "inline-flex",
    alignItems: "center",
    gap: "8px",
    paddingBlock: "5px",
    paddingInline: "12px",
    borderRadius: "999px",
    backgroundColor: "#141824",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#2a2f40",
    fontSize: "13px",
    color: "#949eb4",
    maxWidth: "100%",
    flexShrink: 0,
  },
  tabStripPill: {
    display: {
      default: "inline-flex",
      "@media (max-width: 768px)": "none",
    },
  },
  dotEmerald: {
    width: "7px",
    height: "7px",
    borderRadius: "999px",
    backgroundColor: "#34d399",
    display: "inline-block",
    flexShrink: 0,
  },
  dotCyan: {
    width: "7px",
    height: "7px",
    borderRadius: "999px",
    backgroundColor: "#38bdf8",
    display: "inline-block",
    flexShrink: 0,
  },
  dotCoral: {
    width: "7px",
    height: "7px",
    borderRadius: "999px",
    backgroundColor: "#fb7185",
    display: "inline-block",
    flexShrink: 0,
  },
  heroTitle: {
    margin: 0,
    fontSize: "clamp(1.95rem, 5.2vw, 3.75rem)",
    lineHeight: 1.08,
    letterSpacing: "-0.03em",
    fontWeight: 700,
    maxWidth: "820px",
    color: "#f8fafc",
  },
  heroSub: {
    margin: 0,
    fontSize: "clamp(0.975rem, 2vw, 1.18rem)",
    lineHeight: 1.6,
    color: "#949eb4",
    maxWidth: "660px",
  },
  ctaRow: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: "12px",
    paddingTop: "6px",
    width: {
      default: "auto",
      "@media (max-width: 640px)": "100%",
    },
  },
  primaryBtn: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    textAlign: "center",
    gap: "8px",
    minHeight: "44px",
    width: {
      default: "auto",
      "@media (max-width: 640px)": "100%",
    },
    maxWidth: "100%",
    paddingBlock: "11px",
    paddingInline: "18px",
    borderRadius: "10px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "rgba(56, 189, 248, 0.55)",
    backgroundColor: {
      default: "rgba(56, 189, 248, 0.16)",
      ":hover": "rgba(56, 189, 248, 0.25)",
    },
    color: "#7dd3fc",
    fontSize: "14px",
    fontWeight: 600,
    cursor: "pointer",
    transitionProperty: "background-color, border-color",
    transitionDuration: "140ms",
  },
  secondaryBtn: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    textAlign: "center",
    gap: "8px",
    minHeight: "44px",
    width: {
      default: "auto",
      "@media (max-width: 640px)": "100%",
    },
    maxWidth: "100%",
    paddingBlock: "11px",
    paddingInline: "16px",
    borderRadius: "10px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#2a2f40",
    backgroundColor: {
      default: "#161a26",
      ":hover": "#1f2536",
    },
    color: "#e2e8f0",
    fontSize: "14px",
    fontWeight: 500,
    cursor: "pointer",
    transitionProperty: "background-color",
    transitionDuration: "140ms",
  },
  windowFrame: {
    marginTop: "12px",
    width: "100%",
    minWidth: 0,
    scrollMarginTop: "16px",
    borderRadius: {
      default: "14px",
      "@media (max-width: 640px)": "12px",
    },
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#2a2f40",
    backgroundColor: "#131620",
    overflow: "hidden",
    boxShadow: "0 24px 64px rgba(0, 0, 0, 0.48)",
  },
  tabStrip: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "8px",
    paddingBlock: "8px",
    paddingInline: {
      default: "12px",
      "@media (max-width: 640px)": "8px",
    },
    backgroundColor: "#0e111a",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: "#232838",
    flexWrap: "wrap",
  },
  tabsGroup: {
    display: "flex",
    alignItems: "center",
    gap: "6px",
    minWidth: 0,
    width: {
      default: "auto",
      "@media (max-width: 768px)": "100%",
    },
    flexWrap: "wrap",
  },
  tabBtn: {
    display: "inline-flex",
    alignItems: "center",
    gap: "8px",
    minHeight: {
      default: "auto",
      "@media (max-width: 768px)": "36px",
    },
    maxWidth: "100%",
    minWidth: 0,
    paddingBlock: "6px",
    paddingInline: {
      default: "12px",
      "@media (max-width: 640px)": "10px",
    },
    borderRadius: "7px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "transparent",
    backgroundColor: {
      default: "transparent",
      ":hover": "#161a26",
    },
    color: "#949eb4",
    fontSize: {
      default: "13px",
      "@media (max-width: 640px)": "12.5px",
    },
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
    cursor: "pointer",
  },
  tabBtnActive: {
    borderColor: "#3e4660",
    backgroundColor: "#1c2130",
    color: "#f0f4fc",
  },
  urlBar: {
    display: "flex",
    alignItems: "center",
    gap: "8px",
    paddingBlock: "8px",
    paddingInline: {
      default: "12px",
      "@media (max-width: 640px)": "8px",
    },
    backgroundColor: "#131620",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: "#232838",
    flexWrap: "wrap",
  },
  urlInputFake: {
    flex: "1 1 180px",
    minWidth: 0,
    maxWidth: "100%",
    paddingBlock: "7px",
    paddingInline: "12px",
    borderRadius: "7px",
    backgroundColor: "#0d0f16",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#252b3d",
    color: "#cbd5e1",
    fontSize: "12.5px",
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  inspectorToggle: {
    minHeight: "34px",
    width: {
      default: "auto",
      "@media (max-width: 520px)": "100%",
    },
    maxWidth: "100%",
    paddingBlock: "6px",
    paddingInline: "10px",
    borderRadius: "7px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "rgba(52, 211, 153, 0.45)",
    backgroundColor: {
      default: "rgba(52, 211, 153, 0.12)",
      ":hover": "rgba(52, 211, 153, 0.2)",
    },
    color: "#34d399",
    fontSize: "12px",
    fontWeight: 500,
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
    cursor: "pointer",
  },
  windowBody: {
    display: "grid",
    gridTemplateColumns: "minmax(0, 1fr)",
    minHeight: {
      default: "420px",
      "@media (max-width: 860px)": "auto",
    },
  },
  windowBodySplit: {
    gridTemplateColumns: {
      default: "minmax(0, 1fr) 290px",
      "@media (max-width: 860px)": "minmax(0, 1fr)",
    },
  },
  viewportStage: {
    minWidth: 0,
    padding: {
      default: "28px",
      "@media (max-width: 640px)": "16px",
    },
    display: "flex",
    flexDirection: "column",
    justifyContent: "space-between",
    gap: "20px",
    position: "relative",
    overflow: "hidden",
  },
  stageCanvas: {
    padding: 0,
    gap: 0,
    backgroundColor: "#0b0d14",
  },
  liveCanvas: {
    width: "100%",
    flex: {
      default: "1 1 auto",
      "@media (max-width: 860px)": "0 0 auto",
    },
    height: {
      default: "100%",
      "@media (max-width: 860px)": "auto",
    },
    minHeight: {
      default: "380px",
      "@media (max-width: 860px)": "0px",
    },
    aspectRatio: {
      default: "auto",
      "@media (max-width: 860px)": "32 / 21",
    },
    display: "block",
    cursor: "default",
    outline: "none",
    touchAction: "none",
  },
  canvasBar: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "8px",
    paddingBlock: "8px",
    paddingInline: {
      default: "12px",
      "@media (max-width: 640px)": "10px",
    },
    backgroundColor: "#0e111a",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: "#232838",
    flexShrink: 0,
  },
  canvasHint: {
    fontSize: "12px",
    color: "#7f8aa3",
    lineHeight: 1.4,
  },
  canvasControls: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    width: {
      default: "auto",
      "@media (max-width: 640px)": "100%",
    },
    gap: "6px",
  },
  canvasCtrlBtn: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    flex: {
      default: "0 0 auto",
      "@media (max-width: 640px)": "1 1 auto",
    },
    minHeight: {
      default: "30px",
      "@media (max-width: 640px)": "34px",
    },
    paddingBlock: "5px",
    paddingInline: "10px",
    borderRadius: "7px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#2a2f40",
    backgroundColor: {
      default: "#161a26",
      ":hover": "#22283b",
    },
    color: "#dbe4f3",
    fontSize: "12px",
    fontWeight: 500,
    whiteSpace: "nowrap",
    cursor: "pointer",
  },
  stageBlocked: {
    backgroundColor: "#0e1017",
    justifyContent: "center",
    alignItems: "center",
    minHeight: {
      default: "420px",
      "@media (max-width: 860px)": "240px",
    },
  },
  blockedCard: {
    width: "100%",
    maxWidth: "460px",
    padding: "20px",
    borderRadius: "10px",
    backgroundColor: "#141824",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "rgba(251, 113, 133, 0.45)",
    display: "flex",
    flexDirection: "column",
    gap: "10px",
  },
  inspectorPane: {
    minWidth: 0,
    borderLeftWidth: {
      default: "1px",
      "@media (max-width: 860px)": "0px",
    },
    borderLeftStyle: "solid",
    borderLeftColor: "#232838",
    borderTopWidth: {
      default: "0px",
      "@media (max-width: 860px)": "1px",
    },
    borderTopStyle: "solid",
    borderTopColor: "#232838",
    backgroundColor: "#11141e",
    padding: {
      default: "16px",
      "@media (max-width: 640px)": "12px",
    },
    display: "flex",
    flexDirection: "column",
    gap: "12px",
    fontSize: "12.5px",
  },
  inspectorGrid: {
    display: {
      default: "flex",
      "@media (max-width: 860px)": "grid",
    },
    flexDirection: "column",
    gridTemplateColumns: {
      default: "none",
      "@media (max-width: 860px)": "repeat(auto-fit, minmax(min(100%, 210px), 1fr))",
      "@media (max-width: 520px)": "minmax(0, 1fr)",
    },
    gap: "10px",
  },
  inspectorBox: {
    minWidth: 0,
    padding: "10px",
    borderRadius: "8px",
    backgroundColor: "#0d0f16",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#232838",
    display: "flex",
    flexDirection: "column",
    gap: "6px",
  },
  kvRow: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "8px",
    minWidth: 0,
    flexWrap: "wrap",
  },
  kvValue: {
    marginLeft: "auto",
    textAlign: "right",
    minWidth: 0,
    overflowWrap: "anywhere",
  },
  section: {
    paddingBlock: {
      default: "56px",
      "@media (max-width: 640px)": "36px",
    },
    scrollMarginTop: "16px",
    display: "flex",
    flexDirection: "column",
    gap: {
      default: "24px",
      "@media (max-width: 640px)": "18px",
    },
  },
  sectionTitle: {
    margin: 0,
    fontSize: "clamp(1.45rem, 3vw, 2rem)",
    letterSpacing: "-0.025em",
    fontWeight: 650,
    color: "#f8fafc",
  },
  sectionLead: {
    margin: 0,
    fontSize: "15.5px",
    lineHeight: 1.6,
    color: "#949eb4",
    maxWidth: "640px",
  },
  grid2: {
    width: "100%",
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(auto-fit, minmax(min(100%, 320px), 1fr))",
      "@media (max-width: 640px)": "minmax(0, 1fr)",
    },
    gap: "18px",
  },
  grid3: {
    width: "100%",
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(auto-fit, minmax(min(100%, 220px), 1fr))",
      "@media (max-width: 640px)": "minmax(0, 1fr)",
    },
    gap: "16px",
  },
  card: {
    minWidth: 0,
    padding: {
      default: "22px",
      "@media (max-width: 640px)": "18px",
    },
    borderRadius: "12px",
    backgroundColor: "#131620",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#232838",
    display: "flex",
    flexDirection: "column",
    gap: "10px",
  },
  cardTitle: {
    margin: 0,
    fontSize: "16px",
    fontWeight: 600,
    color: "#f0f4fc",
  },
  cardText: {
    margin: 0,
    fontSize: "14px",
    lineHeight: 1.55,
    color: "#949eb4",
  },
  archGrid: {
    width: "100%",
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(auto-fit, minmax(min(100%, 300px), 1fr))",
      "@media (max-width: 768px)": "minmax(0, 1fr)",
    },
    gap: "18px",
    alignItems: "start",
  },
  layerList: {
    minWidth: 0,
    display: "flex",
    flexDirection: "column",
    gap: "10px",
  },
  layerButton: {
    width: "100%",
    minWidth: 0,
    textAlign: "left",
    paddingBlock: {
      default: "16px",
      "@media (max-width: 640px)": "14px",
    },
    paddingInline: {
      default: "18px",
      "@media (max-width: 640px)": "16px",
    },
    borderRadius: "10px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#232838",
    backgroundColor: {
      default: "#131620",
      ":hover": "#181c29",
    },
    cursor: "pointer",
    display: "flex",
    flexDirection: "column",
    gap: "4px",
  },
  layerButtonActive: {
    borderColor: "rgba(56, 189, 248, 0.55)",
    backgroundColor: "#172031",
  },
  layerDetail: {
    minWidth: 0,
    padding: {
      default: "22px",
      "@media (max-width: 640px)": "18px",
    },
    borderRadius: "12px",
    backgroundColor: "#131620",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#2a2f40",
    display: "flex",
    flexDirection: "column",
    gap: "14px",
  },
  codeBlock: {
    margin: 0,
    width: "100%",
    maxWidth: "100%",
    minWidth: 0,
    paddingBlock: {
      default: "14px",
      "@media (max-width: 640px)": "12px",
    },
    paddingInline: {
      default: "16px",
      "@media (max-width: 640px)": "14px",
    },
    borderRadius: "9px",
    backgroundColor: "#0b0d13",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "#232838",
    fontSize: {
      default: "13px",
      "@media (max-width: 640px)": "12px",
    },
    lineHeight: 1.55,
    color: "#cbd5e1",
    whiteSpace: "pre-wrap",
    overflowWrap: "anywhere",
    wordBreak: "break-word",
    overflowX: "hidden",
  },
  muted: {
    color: "#949eb4",
  },
  dim: {
    color: "#6b7690",
  },
  emeraldText: {
    color: "#34d399",
  },
  cyanText: {
    color: "#38bdf8",
  },
  coralText: {
    color: "#fb7185",
  },
  footer: {
    marginTop: "auto",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: "#232838",
    paddingTop: "24px",
    paddingBottom: "max(24px, env(safe-area-inset-bottom))",
    color: "#6b7690",
    fontSize: "13.5px",
    lineHeight: 1.5,
  },
  footerInner: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "12px",
  },
});

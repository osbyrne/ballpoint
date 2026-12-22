<img src="assets/icon.png" width="64" height="64" alt="Ballpoint">

# ballpoint

A minimal Rust + [Rune](https://github.com/anomalyco/rune) browser shell for zero-authority WebAssembly framebuffer applications.

## Architecture (v0.1)

- **`crates/ballpoint-core`**: Minimal trusted host runtime built on Wasmtime + BLAKE3 content-addressed caching (`.wasm` + AOT `.cwasm`), enforcing per-tab memory limits, per-frame fuel budgets, and zero ambient OS/filesystem/network imports.
- **`crates/ballpoint-sdk`**: Tiny `#![no_std]` Rust SDK wrapping the `ballpoint` host ABI (`buffer_create`, `buffer_write`, `buffer_destroy`, `present`, `set_title`).
- **`crates/ballpoint-browser`**: Native GPU-rendered Rune browser shell with tabs, URL bar (local `.wasm` paths, `file://`, and `blake3:<hash>`), drag-and-drop file loading, live framebuffer viewport, and a Sandbox & Capability Inspector.
- **`apps/`**: Zero-authority sample Wasm apps (`hello-pixels`, `paint-pad`) compiled to `wasm32-unknown-unknown`.
- **`site/`**: Landing page built with Bun, Effect, Effect UI (`effect/ui/html`), StyleX (`@stylexjs/stylex`), and Alchemy (`@alchemy.run/cloudflare`) for IaC, deployed automatically on every push via [deploy-site.yml](.github/workflows/deploy-site.yml).
- **`wit/ballpoint.wit`**: Formal Exokernel interface spec showing the minimal core ABI and optional Wayland-style surface module boundary.

## Quick start

1. Build the sample Wasm apps:

```sh
cargo build --manifest-path apps/Cargo.toml --target wasm32-unknown-unknown --release
```

2. Run Ballpoint:

```sh
cargo run -p ballpoint-browser
```

You can also pass a local `.wasm` path directly:

```sh
cargo run -p ballpoint-browser -- apps/target/wasm32-unknown-unknown/release/hello_pixels.wasm
```

3. Run tests:

```sh
cargo test --workspace
```

4. Package as a macOS app (`~/Applications/Ballpoint.app`) or `.dmg`:

```sh
./scripts/package-macos.sh
open ~/Applications/Ballpoint.app

# Build a compressed DMG (with /Applications drag link and SHA-256 checksum)
./scripts/package-macos.sh --dmg dist/Ballpoint-0.1.0-macos-arm64.dmg
```

Pushing a version tag (for example `v0.1.0`) triggers [release-macos.yml](.github/workflows/release-macos.yml) on GitHub Actions to build, verify, and attach `Ballpoint-<version>-macos-arm64.dmg` (plus `.sha256`) to the GitHub Release.

5. Headless snapshot verification (powered by Rune):

```sh
cargo run -p ballpoint-browser -- --scene newtab --snap newtab.png --scale 2
cargo run -p ballpoint-browser -- --scene inspector --snap inspector.png --scale 2
cargo run -p ballpoint-browser -- --scene paint --snap paint.png --scale 2
```

## Shortcuts

- `Cmd+T`: New tab
- `Cmd+W`: Close tab
- `Cmd+L`: Focus URL bar
- `Cmd+R`: Reload active `.wasm` binary from disk
- `Cmd+I`: Toggle Sandbox Inspector
- `Cmd+1`..`Cmd+9`: Switch tabs

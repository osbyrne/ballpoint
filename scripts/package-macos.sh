#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="Ballpoint"
BUNDLE_ID="dev.ballpoint.browser"
INSTALL_DIR="${INSTALL_DIR:-$HOME/Applications}"
CODESIGN_IDENTITY="${CODESIGN_IDENTITY:--}"
DMG_OUT="${DMG_OUT:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dmg)
      DMG_OUT="$2"
      shift 2
      ;;
    --install-dir)
      INSTALL_DIR="$2"
      shift 2
      ;;
    --version)
      VERSION="$2"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      echo "Usage: $0 [--dmg <output.dmg>] [--install-dir <dir>] [--version <ver>]" >&2
      exit 1
      ;;
  esac
done

if [[ -z "${VERSION:-}" ]]; then
  VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$ROOT_DIR/Cargo.toml" | head -n 1)"
fi
VERSION="${VERSION#v}"
VERSION="${VERSION:-0.1.0}"

APP_DIR="$INSTALL_DIR/$APP_NAME.app"

echo "[1/5] Building sample Wasm apps..."
cargo build --manifest-path "$ROOT_DIR/apps/Cargo.toml" --target wasm32-unknown-unknown --release

echo "[2/5] Building Ballpoint release binary..."
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p ballpoint-browser --release

BIN_PATH="$ROOT_DIR/target/release/ballpoint"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Expected release binary at $BIN_PATH" >&2
  exit 1
fi

echo "[3/5] Generating macOS app icon (.icns)..."
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

BASE_PNG="$WORK_DIR/icon-1024.png"
if command -v rsvg-convert >/dev/null 2>&1; then
  rsvg-convert -w 1024 -h 1024 "$ROOT_DIR/assets/icon.svg" -o "$BASE_PNG"
else
  qlmanage -t -s 1024 -o "$WORK_DIR" "$ROOT_DIR/assets/icon.svg" >/dev/null 2>&1 || true
  if [[ -f "$WORK_DIR/icon.svg.png" ]]; then
    mv "$WORK_DIR/icon.svg.png" "$BASE_PNG"
  fi
fi

# Fallback for headless macOS CI runners where QuickLook may not render SVGs.
if [[ ! -f "$BASE_PNG" ]] && command -v swift >/dev/null 2>&1; then
  swift - "$BASE_PNG" <<'SWIFT'
import AppKit
import Foundation

let outPath = CommandLine.arguments[1]
let size = NSSize(width: 1024, height: 1024)
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: Int(size.width),
    pixelsHigh: Int(size.height),
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)

let rect = NSRect(origin: .zero, size: size)
let path = NSBezierPath(roundedRect: rect, xRadius: 224, yRadius: 224)
NSColor(srgbRed: 220.0 / 255.0, green: 38.0 / 255.0, blue: 38.0 / 255.0, alpha: 1.0).setFill()
path.fill()

let font = NSFont.systemFont(ofSize: 512, weight: .semibold)
let attrs: [NSAttributedString.Key: Any] = [
    .font: font,
    .foregroundColor: NSColor.white,
]
let glyph = NSAttributedString(string: "B", attributes: attrs)
let textSize = glyph.size()
let textOrigin = NSPoint(
    x: (size.width - textSize.width) / 2.0,
    y: (size.height - textSize.height) / 2.0
)
glyph.draw(at: textOrigin)

NSGraphicsContext.restoreGraphicsState()
let png = rep.representation(using: .png, properties: [:])!
try png.write(to: URL(fileURLWithPath: outPath))
SWIFT
fi

ICON_PLIST_ENTRY=""
if [[ -f "$BASE_PNG" ]]; then
  ICONSET="$WORK_DIR/Ballpoint.iconset"
  mkdir -p "$ICONSET"
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$BASE_PNG" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$BASE_PNG" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$WORK_DIR/Ballpoint.icns"
  ICON_PLIST_ENTRY="  <key>CFBundleIconFile</key>
  <string>Ballpoint</string>"
fi

echo "[4/5] Assembling $APP_DIR (version $VERSION)..."
mkdir -p "$INSTALL_DIR"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/demos"

cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/ballpoint"
chmod +x "$APP_DIR/Contents/MacOS/ballpoint"

if [[ -f "$WORK_DIR/Ballpoint.icns" ]]; then
  cp "$WORK_DIR/Ballpoint.icns" "$APP_DIR/Contents/Resources/Ballpoint.icns"
fi

for wasm in "$ROOT_DIR"/apps/target/wasm32-unknown-unknown/release/*.wasm; do
  if [[ -f "$wasm" ]]; then
    cp "$wasm" "$APP_DIR/Contents/Resources/demos/"
  fi
done

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>$APP_NAME</string>
  <key>CFBundleExecutable</key>
  <string>ballpoint</string>
  <key>CFBundleIdentifier</key>
  <string>$BUNDLE_ID</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$APP_NAME</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$VERSION</string>
  <key>CFBundleVersion</key>
  <string>$VERSION</string>
$ICON_PLIST_ENTRY
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>WebAssembly Binary</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>wasm</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
EOF

plutil -lint "$APP_DIR/Contents/Info.plist" >/dev/null

echo "[5/5] Signing $APP_DIR..."
codesign --force --deep --sign "$CODESIGN_IDENTITY" "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"

echo "Packaged app: $APP_DIR"

if [[ -n "$DMG_OUT" ]]; then
  echo "Creating DMG at $DMG_OUT..."
  mkdir -p "$(dirname "$DMG_OUT")"
  rm -f "$DMG_OUT"
  DMG_STAGE="$WORK_DIR/dmg-stage"
  mkdir -p "$DMG_STAGE"
  cp -R "$APP_DIR" "$DMG_STAGE/"
  ln -s /Applications "$DMG_STAGE/Applications"

  hdiutil create \
    -volname "$APP_NAME" \
    -srcfolder "$DMG_STAGE" \
    -ov \
    -format UDZO \
    "$DMG_OUT" >/dev/null

  (cd "$(dirname "$DMG_OUT")" && shasum -a 256 "$(basename "$DMG_OUT")") > "${DMG_OUT}.sha256"
  echo "Packaged DMG: $DMG_OUT"
  cat "${DMG_OUT}.sha256"
fi

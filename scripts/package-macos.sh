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

echo "[3/5] Generating macOS app icon (.icon -> Assets.car + .icns)..."
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

ICON_BUNDLE="$ROOT_DIR/assets/Ballpoint.icon"
ICON_PNG="$ROOT_DIR/assets/icon.png"
COMPILED_ICON_DIR="$WORK_DIR/compiled-icon"
ICON_PLIST_ENTRY=""

# Prefer compiling the native Liquid Glass Icon Composer bundle (.icon) via actool
# (available on Xcode 26+ / macOS 26+). Produces both Assets.car and Ballpoint.icns.
if [[ -d "$ICON_BUNDLE" ]] && command -v xcrun >/dev/null 2>&1; then
  mkdir -p "$COMPILED_ICON_DIR"
  if xcrun actool "$ICON_BUNDLE" \
    --compile "$COMPILED_ICON_DIR" \
    --platform macosx \
    --minimum-deployment-target 13.0 \
    --target-device mac \
    --app-icon Ballpoint \
    --output-partial-info-plist "$WORK_DIR/icon-partial.plist" >/dev/null 2>&1; then
    if [[ -f "$COMPILED_ICON_DIR/Assets.car" ]]; then
      cp "$COMPILED_ICON_DIR/Assets.car" "$WORK_DIR/Assets.car"
    fi
    if [[ -f "$COMPILED_ICON_DIR/Ballpoint.icns" ]]; then
      cp "$COMPILED_ICON_DIR/Ballpoint.icns" "$WORK_DIR/Ballpoint.icns"
    fi
  fi
fi

# Fallback (e.g. older Xcode / CI runners): build Ballpoint.icns from the rendered PNG.
if [[ ! -f "$WORK_DIR/Ballpoint.icns" && -f "$ICON_PNG" ]]; then
  ICONSET="$WORK_DIR/Ballpoint.iconset"
  mkdir -p "$ICONSET"
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ICON_PNG" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$ICON_PNG" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$WORK_DIR/Ballpoint.icns"
fi

if [[ -f "$WORK_DIR/Ballpoint.icns" ]]; then
  ICON_PLIST_ENTRY="  <key>CFBundleIconFile</key>
  <string>Ballpoint</string>"
fi
if [[ -f "$WORK_DIR/Assets.car" ]]; then
  if [[ -n "$ICON_PLIST_ENTRY" ]]; then
    ICON_PLIST_ENTRY="${ICON_PLIST_ENTRY}
"
  fi
  ICON_PLIST_ENTRY="${ICON_PLIST_ENTRY}  <key>CFBundleIconName</key>
  <string>Ballpoint</string>"
fi

echo "[4/5] Assembling $APP_DIR (version $VERSION)..."
mkdir -p "$INSTALL_DIR"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/demos"

cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/ballpoint"
chmod +x "$APP_DIR/Contents/MacOS/ballpoint"
cp "$ROOT_DIR/update-ed25519.pub" "$APP_DIR/Contents/Resources/"
helper="$APP_DIR/Contents/MacOS/mac-app-updater"
rev=$(sed -n 's|^source = "git+https://github.com/osbyrne/mac-app-updater.*#\([a-f0-9]*\)"$|\1|p' "$ROOT_DIR/Cargo.lock")
[[ "$rev" =~ ^[a-f0-9]{40}$ ]] || { echo "Missing updater revision" >&2; exit 1; }
if command -v blood >/dev/null; then
  src=$(cargo metadata --locked --format-version 1 --manifest-path "$ROOT_DIR/Cargo.toml" --filter-platform aarch64-apple-darwin |
    python3 -c 'import json,sys,pathlib; print(next(pathlib.Path(p["manifest_path"]).parents[2] for p in json.load(sys.stdin)["packages"] if p["name"]=="app-updater"))')
  (cd "$src" && blood build mac_app_updater.main --release --emit exe -o "$WORK_DIR/mac-app-updater")
  install -m755 "$WORK_DIR/mac-app-updater" "$helper"
else
  pkg=$(nix build --no-link --print-out-paths "github:osbyrne/mac-app-updater/$rev")
  install -m755 "$pkg/bin/mac-app-updater" "$helper"
fi
codesign --force --sign "$CODESIGN_IDENTITY" "$helper"

if [[ -f "$WORK_DIR/Assets.car" ]]; then
  cp "$WORK_DIR/Assets.car" "$APP_DIR/Contents/Resources/Assets.car"
fi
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

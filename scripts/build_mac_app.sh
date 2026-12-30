#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
APP_NAME="Chrono-98"
BIN_NAME="chrono-98"
BUNDLE_ID="app.${BIN_NAME}"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/${APP_NAME}.app"
BIN_PATH="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/$BIN_NAME"
CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
RUSTUP_DIR="${RUSTUP_HOME:-$HOME/.rustup}"

cd "$ROOT_DIR"

# Rust panic locations retain absolute paths even in stripped dependencies.
# Cargo's encoded flags keep paths with spaces intact, including the checkout.
if [[ -n "${RUSTFLAGS:-}" && -z "${CARGO_ENCODED_RUSTFLAGS:-}" ]]; then
    read -r -a flags <<< "$RUSTFLAGS"
    CARGO_ENCODED_RUSTFLAGS="$(IFS=$'\x1f'; printf '%s' "${flags[*]}")"
fi
for mapping in "$HOME=/build" "$CARGO_DIR=/cargo" "$RUSTUP_DIR=/rustup" "$ROOT_DIR=/src"; do
    CARGO_ENCODED_RUSTFLAGS="${CARGO_ENCODED_RUSTFLAGS:+$CARGO_ENCODED_RUSTFLAGS$'\x1f'}--remap-path-prefix=$mapping"
done
export CARGO_ENCODED_RUSTFLAGS

echo "==> Building release binary for macOS..."
cargo build --locked --release

# Refuse to package a binary which still contains local build paths.
if LC_ALL=C grep -aFq -e "$HOME/" -e "$CARGO_DIR/" -e "$RUSTUP_DIR/" -e "$ROOT_DIR/" "$BIN_PATH"; then
    echo "Local paths found in the executable. Aborting packaging." >&2
    exit 1
elif [[ $? -ne 1 ]]; then
    echo "Could not check the executable for local paths." >&2
    exit 1
fi

echo "==> Assembling ${APP_DIR}..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp -X "$BIN_PATH" "$APP_DIR/Contents/MacOS/$BIN_NAME"
chmod +x "$APP_DIR/Contents/MacOS/$BIN_NAME"
cp -X LICENSE THIRD_PARTY.md "$APP_DIR/Contents/Resources/"

if [ -f "$ROOT_DIR/assets/AppIcon.icns" ]; then
    cp -X "$ROOT_DIR/assets/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"
fi

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleExecutable</key>
    <string>${BIN_NAME}</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>${APP_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

# Seal the assembled local bundle, including the icon and Info.plist.
codesign --force --sign - --timestamp=none "$APP_DIR"
codesign --verify --strict "$APP_DIR"

echo "==> Built: $APP_DIR"
echo "    Launch with: open \"$APP_DIR\""

#!/usr/bin/env bash
# Build a Universal (arm64 + x86_64) macOS .app bundle, zip and dmg in dist/.
set -euo pipefail
cd "$(dirname "$0")/.."

APP_NAME="SSDP 设备搜索"
BIN_NAME="ssdp-device-search"
BUNDLE_ID="com.personal.ssdp-device-search"
VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
ARM_TARGET="aarch64-apple-darwin"
X86_TARGET="x86_64-apple-darwin"
DIST_DIR="dist"
APP_DIR="$DIST_DIR/$APP_NAME.app"
ZIP_PATH="$DIST_DIR/SSDP-Device-Search-macos-universal.zip"
DMG_PATH="$DIST_DIR/SSDP-Device-Search-macos-universal.dmg"

for tool in cargo rustup lipo iconutil codesign ditto hdiutil; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "缺少构建工具：$tool（请安装 Xcode Command Line Tools 与 Rust 工具链）" >&2
        exit 1
    fi
done

rustup target add "$ARM_TARGET" "$X86_TARGET" >/dev/null
cargo test --locked
cargo build --release --locked --target "$ARM_TARGET"
cargo build --release --locked --target "$X86_TARGET"

mkdir -p "$DIST_DIR"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

lipo -create \
    "target/$ARM_TARGET/release/$BIN_NAME" \
    "target/$X86_TARGET/release/$BIN_NAME" \
    -output "$APP_DIR/Contents/MacOS/$BIN_NAME"
chmod +x "$APP_DIR/Contents/MacOS/$BIN_NAME"

cp assets/AppIcon.icns "$APP_DIR/Contents/Resources/AppIcon.icns"
printf 'APPL????' > "$APP_DIR/Contents/PkgInfo"

cat > "$APP_DIR/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>$BIN_NAME</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSLocalNetworkUsageDescription</key>
    <string>用于在局域网内搜索支持 SSDP 的设备并读取设备名称。</string>
</dict>
</plist>
PLIST

# Ad-hoc signature: enough for local use; it is not Developer ID signed or notarized.
codesign --force --deep --sign - "$APP_DIR" >/dev/null

rm -f "$ZIP_PATH" "$DMG_PATH"
ditto -c -k --keepParent "$APP_DIR" "$ZIP_PATH"

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
cp -R "$APP_DIR" "$STAGE_DIR/"
ln -s /Applications "$STAGE_DIR/Applications"
hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE_DIR" -ov -format UDZO "$DMG_PATH" >/dev/null

echo
echo "macOS 构建完成："
echo "  $APP_DIR ($(lipo -archs "$APP_DIR/Contents/MacOS/$BIN_NAME"))"
echo "  $ZIP_PATH"
echo "  $DMG_PATH"

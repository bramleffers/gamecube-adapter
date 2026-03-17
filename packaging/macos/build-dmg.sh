#!/bin/bash
# build-dmg.sh — Create a macOS DMG installer for Skilzz GC Driver
#
# Usage:
#   ./packaging/macos/build-dmg.sh <universal-binary> <version>
#
# Example:
#   ./packaging/macos/build-dmg.sh skilzz_gc_driver-1.1.0-macos-universal 1.1.0
#
# Output:
#   Skilzz-GC-Driver-<version>.dmg

set -euo pipefail

BINARY="${1:?Usage: $0 <universal-binary> <version>}"
VERSION="${2:?Usage: $0 <universal-binary> <version>}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"

APP_NAME="Skilzz GC Driver"
BUNDLE_NAME="${APP_NAME}.app"
DMG_NAME="Skilzz-GC-Driver-${VERSION}.dmg"
STAGING_DIR="$(mktemp -d)"

echo "=== Building macOS DMG installer ==="
echo "Binary:  ${BINARY}"
echo "Version: ${VERSION}"
echo "Output:  ${DMG_NAME}"
echo ""

# ── 1. Create .app bundle ────────────────────────────────────────────────────
echo "Creating ${BUNDLE_NAME}..."
APP_DIR="${STAGING_DIR}/${BUNDLE_NAME}"
mkdir -p "${APP_DIR}/Contents/MacOS"
mkdir -p "${APP_DIR}/Contents/Resources"

# Copy Info.plist with version substituted
sed "s/VERSION_PLACEHOLDER/${VERSION}/g" "${SCRIPT_DIR}/Info.plist" \
    > "${APP_DIR}/Contents/Info.plist"

# Copy the universal binary
cp "${BINARY}" "${APP_DIR}/Contents/MacOS/skilzz_gc_driver"
chmod +x "${APP_DIR}/Contents/MacOS/skilzz_gc_driver"

# Copy the launcher script (opens --gui by default from Finder)
cp "${SCRIPT_DIR}/launcher" "${APP_DIR}/Contents/MacOS/launcher"
chmod +x "${APP_DIR}/Contents/MacOS/launcher"

# Generate app icon from the controller PNG (if sips is available)
if command -v sips &>/dev/null && [ -f "${REPO_DIR}/rust/assets/gc_controller.png" ]; then
    echo "Generating app icon..."
    ICONSET_DIR="$(mktemp -d)/AppIcon.iconset"
    mkdir -p "${ICONSET_DIR}"
    SRC="${REPO_DIR}/rust/assets/gc_controller.png"
    for SIZE in 16 32 64 128 256 512; do
        sips -z ${SIZE} ${SIZE} "${SRC}" --out "${ICONSET_DIR}/icon_${SIZE}x${SIZE}.png" &>/dev/null 2>&1 || true
        DOUBLE=$((SIZE * 2))
        sips -z ${DOUBLE} ${DOUBLE} "${SRC}" --out "${ICONSET_DIR}/icon_${SIZE}x${SIZE}@2x.png" &>/dev/null 2>&1 || true
    done
    if command -v iconutil &>/dev/null; then
        iconutil -c icns "${ICONSET_DIR}" -o "${APP_DIR}/Contents/Resources/AppIcon.icns" 2>/dev/null || true
    fi
fi

# Write PkgInfo
echo -n "APPLSKGC" > "${APP_DIR}/Contents/PkgInfo"

# Ad-hoc sign the bundle so macOS doesn't complain
codesign -f -s - --deep "${APP_DIR}" 2>/dev/null || true

echo "  ${BUNDLE_NAME} created."

# ── 2. Stage DMG contents ────────────────────────────────────────────────────
echo "Staging DMG contents..."
DMG_STAGE="${STAGING_DIR}/dmg"
mkdir -p "${DMG_STAGE}"

# Copy the .app bundle
cp -R "${APP_DIR}" "${DMG_STAGE}/"

# Add Applications symlink (drag-to-install)
ln -s /Applications "${DMG_STAGE}/Applications"

# Also include the bare CLI binary for terminal users
cp "${BINARY}" "${DMG_STAGE}/skilzz_gc_driver"
chmod +x "${DMG_STAGE}/skilzz_gc_driver"

# Add a README
cat > "${DMG_STAGE}/README.txt" << 'EOF'
Skilzz GC Driver — GameCube USB Adapter Driver

INSTALL:
  Drag "Skilzz GC Driver.app" to the Applications folder.

GUI MODE (Finder):
  Double-click "Skilzz GC Driver" in Applications.

CLI MODE (Terminal):
  Copy skilzz_gc_driver to /usr/local/bin or run directly:
    ./skilzz_gc_driver           # normal mode (virtual gamepad)
    ./skilzz_gc_driver --gui     # GUI visualizer
    ./skilzz_gc_driver --test    # raw HID debug output

PERMISSIONS:
  The virtual gamepad requires Input Monitoring permission:
  System Settings → Privacy & Security → Input Monitoring
  → add Skilzz GC Driver (or Terminal if using CLI)

  Without this, the driver falls back to GUI-only mode.
EOF

# ── 3. Create DMG ─────────────────────────────────────────────────────────────
echo "Creating DMG..."
hdiutil create -volname "${APP_NAME}" \
    -srcfolder "${DMG_STAGE}" \
    -ov -format UDZO \
    "${DMG_NAME}" 2>/dev/null

# ── 4. Cleanup ────────────────────────────────────────────────────────────────
rm -rf "${STAGING_DIR}"

echo ""
echo "=== Done ==="
ls -lh "${DMG_NAME}"
echo "SHA256: $(shasum -a 256 "${DMG_NAME}" | cut -d' ' -f1)"

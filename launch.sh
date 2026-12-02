#!/usr/bin/env bash
# launch.sh — Start the Skilzz GameCube driver on Linux or macOS.
# Keep this terminal open while you play. Ctrl-C to stop.

set -e
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EXE="$SCRIPT_DIR/rust/target/release/skilzz_gc_driver"

# ── Build if needed ───────────────────────────────────────────────────────────
if [ ! -f "$EXE" ]; then
    echo "[..] Binary not found — building (this takes ~1 min on first run)..."
    (cd "$SCRIPT_DIR/rust" && cargo build --release)
fi

# ── Linux: check uinput access ────────────────────────────────────────────────
if [ "$(uname)" = "Linux" ]; then
    if [ ! -w /dev/uinput ]; then
        echo ""
        echo "[!!] /dev/uinput is not writable by your user."
        echo "     Fix once with:"
        echo "       sudo usermod -aG input \$USER"
        echo "       echo 'KERNEL==\"uinput\", GROUP=\"input\", MODE=\"0660\"' \\"
        echo "         | sudo tee /etc/udev/rules.d/99-uinput.rules"
        echo "       sudo udevadm control --reload-rules && sudo udevadm trigger"
        echo "     Then log out and back in, and re-run this script."
        echo ""
        exit 1
    fi
    # Ensure uinput module is loaded
    if ! lsmod | grep -q "^uinput"; then
        echo "[..] Loading uinput kernel module..."
        sudo modprobe uinput
    fi
fi

# ── macOS: check permissions ─────────────────────────────────────────────────
if [ "$(uname)" = "Darwin" ]; then
    echo "[..] macOS detected — virtual gamepad uses IOKit IOHIDUserDevice."
    echo "     If virtual gamepad creation fails, grant Input Monitoring permission:"
    echo "     System Settings → Privacy & Security → Input Monitoring → add Terminal"
    echo ""
fi

echo ""
echo "============================================"
echo "  Skilzz GameCube Driver  |  $(uname) mode"
echo "============================================"
echo ""
echo "Plug in your GameCube USB Adapter and launch your game."
echo "Keep this terminal open while you play.  Ctrl-C to stop."
echo ""

"$EXE" "$@"

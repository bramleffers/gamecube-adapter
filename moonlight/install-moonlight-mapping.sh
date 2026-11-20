#!/usr/bin/env bash
# install-moonlight-mapping.sh: let Moonlight on macOS use the Skilzz GameCube adapter
# directly, without the driver.
#
# Installs a LaunchAgent that sets two variables in the login (launchd) environment at
# every login. Apps opened from the Dock or Finder afterwards inherit them:
#   SDL_GAMECONTROLLERCONFIG  the adapter mapping from gc-adapter.sdlmap
#   SDL_JOYSTICK_MFI=0        without this, Apple's GameController layer claims the
#                             adapter and SDL never lists it as a joystick
# Both only affect apps built on SDL. Quit and reopen Moonlight after installing.
#
# Do not run skilzz_gc_driver while Moonlight uses the adapter: the driver opens it
# exclusively.
#
# Usage:  bash moonlight/install-moonlight-mapping.sh            install / update
#         bash moonlight/install-moonlight-mapping.sh --uninstall
set -euo pipefail

LABEL="nl.bramleffers.gc-adapter-moonlight"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DOMAIN="gui/$(id -u)"

if [ "$(uname)" != "Darwin" ]; then
    echo "[!!] macOS only." >&2
    exit 1
fi

if [ "${1:-}" = "--uninstall" ]; then
    launchctl bootout "$DOMAIN/$LABEL" 2>/dev/null || true
    rm -f "$PLIST"
    launchctl unsetenv SDL_GAMECONTROLLERCONFIG
    launchctl unsetenv SDL_JOYSTICK_MFI
    echo "[OK] Removed. Quit and reopen Moonlight."
    exit 0
fi

# First non-comment, non-empty line of the mapping file.
MAP="$(grep -v '^[[:space:]]*#' "$DIR/gc-adapter.sdlmap" | grep -m1 -v '^[[:space:]]*$')"
case "$MAP" in
    *,platform:*) ;;
    *) echo "[!!] No mapping line found in gc-adapter.sdlmap" >&2; exit 1 ;;
esac
# The mapping is plain ASCII; escape the XML specials anyway.
MAP_XML="$(printf '%s' "$MAP" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g')"

mkdir -p "$HOME/Library/LaunchAgents"
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>$LABEL</string>
    <key>ProgramArguments</key>
    <array>
        <string>/bin/launchctl</string>
        <string>setenv</string>
        <string>SDL_GAMECONTROLLERCONFIG</string>
        <string>$MAP_XML</string>
        <string>SDL_JOYSTICK_MFI</string>
        <string>0</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
EOF
plutil -lint "$PLIST" >/dev/null

# (Re)load: RunAtLoad applies it right away as well as at every login.
launchctl bootout "$DOMAIN/$LABEL" 2>/dev/null || true
launchctl bootstrap "$DOMAIN" "$PLIST"
sleep 1

if [ "$(launchctl getenv SDL_JOYSTICK_MFI)" = "0" ] &&
   [ "$(launchctl getenv SDL_GAMECONTROLLERCONFIG)" = "$MAP" ]; then
    echo "[OK] Installed $PLIST"
    echo "     Quit and reopen Moonlight; its log should show:"
    echo "     Gamepad 0 (player 0) is: GameCube Adapter (Skilzz)"
else
    echo "[!!] LaunchAgent loaded but the environment is not set; check: launchctl print $DOMAIN/$LABEL" >&2
    exit 1
fi

#!/bin/sh
# Installs Lucarne, a small macOS app that previews windows above the Dock.
#   curl -fsSL https://lucarne.toevenstay.com/install.sh | sh
#
# What it does: downloads the latest release from GitHub, checks its SHA-256,
# copies Lucarne.app to /Applications (or ~/Applications) and opens it. No sudo.
# To uninstall, quit Lucarne and move the app to the Trash.
set -eu

fail() {
    echo "Lucarne: $1" >&2
    exit 1
}

main() {
    base="${LUCARNE_URL:-https://github.com/ToEvenStay/lucarne/releases/latest/download}"

    [ "$(uname -s)" = Darwin ] || fail "this installer is for macOS."
    [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ] ||
        fail "an Apple Silicon Mac (M1 or later) is required."
    version=$(sw_vers -productVersion)
    major=${version%%.*}
    rest=${version#*.}
    minor=${rest%%.*}
    if [ "$major" -lt 14 ] || { [ "$major" -eq 14 ] && [ "$minor" -lt 4 ]; }; then
        fail "macOS 14.4 or later is required (this Mac runs $version)."
    fi

    tmp=$(mktemp -d)
    trap 'hdiutil detach -quiet "$tmp/image" 2>/dev/null || true; rm -rf "$tmp"' EXIT

    echo "Downloading Lucarne..."
    curl -fsSL "$base/Lucarne.dmg" -o "$tmp/Lucarne.dmg" || fail "download failed."
    curl -fsSL "$base/Lucarne.dmg.sha256" -o "$tmp/Lucarne.dmg.sha256" || fail "download failed."
    (cd "$tmp" && shasum -a 256 -c Lucarne.dmg.sha256 >/dev/null 2>&1) ||
        fail "the downloaded file is damaged (checksum mismatch). Please try again."

    mkdir "$tmp/image"
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/image" "$tmp/Lucarne.dmg" ||
        fail "could not open the disk image."

    dir="${LUCARNE_DIR:-/Applications}"
    if [ ! -w "$dir" ]; then
        dir="$HOME/Applications"
        mkdir -p "$dir"
    fi

    # Copy next to the old version first, so a failed copy never leaves you without the app.
    rm -rf "$dir/.Lucarne.new"
    ditto "$tmp/image/Lucarne.app" "$dir/.Lucarne.new" || fail "could not copy to $dir."
    pkill -f "^$dir/Lucarne.app/Contents/MacOS/lucarne" 2>/dev/null || true
    # Without a paid certificate, macOS ties permissions to one exact version and would
    # keep a dead entry for the old one. Clear it, for Lucarne only, so the new one can ask.
    if [ -d "$dir/Lucarne.app" ]; then
        tccutil reset Accessibility com.toevenstay.lucarne >/dev/null 2>&1 || true
        tccutil reset ScreenCapture com.toevenstay.lucarne >/dev/null 2>&1 || true
        tccutil reset AppleEvents com.toevenstay.lucarne >/dev/null 2>&1 || true
    fi
    rm -rf "$dir/Lucarne.app"
    mv "$dir/.Lucarne.new" "$dir/Lucarne.app"

    echo "Installed in $dir/Lucarne.app"
    [ -n "${LUCARNE_NO_OPEN:-}" ] || open "$dir/Lucarne.app"
}

# Everything runs from here, so a download cut halfway executes nothing.
main

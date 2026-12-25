#!/bin/bash
# Fetches the official SDL3.framework (macOS, arm64 and x86_64) from
# libsdl-org's GitHub releases into third_party/, for rlml-sdl's
# feature `window`. Takes the newest stable 3.x release (even minor).
set -euo pipefail
cd "$(dirname "$0")/../.."
dest=third_party
if [ -d "$dest/SDL3.framework" ]; then
    echo "$dest/SDL3.framework is there already"
    exit 0
fi
url="$(curl -fsSL "https://api.github.com/repos/libsdl-org/SDL/releases?per_page=50" |
    grep -o 'https://[^"]*/SDL3-3\.[0-9]*[02468]\.[0-9]*\.dmg' | head -n1 || true)"
[ -n "$url" ] || { echo "no SDL3 .dmg release found" >&2; exit 1; }
echo "$url"
tmp="$(mktemp -d)"
trap 'hdiutil detach -quiet "$tmp/mnt" 2>/dev/null || true; rm -rf "$tmp"' EXIT
curl -fL --progress-bar -o "$tmp/sdl.dmg" "$url"
hdiutil attach -nobrowse -readonly -quiet -mountpoint "$tmp/mnt" "$tmp/sdl.dmg"
src="$(find "$tmp/mnt" -maxdepth 4 -type d -name SDL3.framework -path '*macos*' | head -n1)"
[ -n "$src" ] || { echo "no macOS SDL3.framework in the disk image" >&2; exit 1; }
mkdir -p "$dest"
cp -R "$src" "$dest/"
echo "$dest/SDL3.framework"

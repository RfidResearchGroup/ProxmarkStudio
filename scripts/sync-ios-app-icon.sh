#!/usr/bin/env bash
# `tauri ios init` regenerates src-tauri/gen/apple from cargo-mobile2's template,
# so the generated AppIcon catalog always starts with the Tauri CLI's placeholder
# icons. `src-tauri/icons/ios` is only consumed when `tauri icon` runs against an
# already generated project, so copy the real icons into the catalog here.
#
# Run after `pnpm tauri ios init` and before `pnpm tauri ios build`.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
src="$root/src-tauri/icons/ios"
dest="$root/src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset"

if [ ! -d "$src" ]; then
  echo "error: source icons not found at $src" >&2
  exit 1
fi
if [ ! -d "$dest" ]; then
  echo "error: generated asset catalog not found at $dest" >&2
  echo "       run 'pnpm tauri ios init' first" >&2
  exit 1
fi

copied=0
missing=0
for f in "$src"/*.png; do
  name="$(basename "$f")"
  if [ ! -f "$dest/$name" ]; then
    echo "warning: $name has no counterpart in the generated catalog" >&2
    missing=$((missing + 1))
    continue
  fi
  cp "$f" "$dest/$name"
  copied=$((copied + 1))
done

# App Store Connect rejects icons with an alpha channel, and the upload failure
# only appears after the whole build, so check it here instead.
alpha_found=0
for f in "$dest"/*.png; do
  if [ "$(sips -g hasAlpha "$f" 2>/dev/null | awk '/hasAlpha/{print $2}')" = "yes" ]; then
    echo "error: $(basename "$f") has an alpha channel; App Store Connect will reject it" >&2
    alpha_found=$((alpha_found + 1))
  fi
done

if [ "$missing" -gt 0 ] || [ "$alpha_found" -gt 0 ]; then
  echo "error: icon sync incomplete ($missing missing, $alpha_found with alpha)" >&2
  exit 1
fi

echo "Synced $copied iOS app icons into the generated asset catalog (all opaque)."

#!/usr/bin/env bash
# Export the Godot client for one platform into dist/ as a ready-to-play archive (M2 slice 6).
#
#   scripts/package-client.sh linux|windows|macos [GODOT]
#
# Needs: the Godot 4.5 editor (GODOT, default `godot` on PATH) with its 4.5 export templates
# installed, and the platform's Godot extension and server built with `cargo build --profile dist
# -p mftr-gdext -p mftr-server` (for another OS, put its library into client/bin/ and its server
# into dist/server/<platform>/ yourself; CI does that). Rust's cargo runs mftr-tools on the packs.
set -euo pipefail

platform="${1:?usage: $0 linux|windows|macos [GODOT]}"
godot="${2:-${GODOT:-godot}}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

case "$platform" in
  linux)   preset="Linux";   lib="libmftr_gdext.so";    out="dist/client/linux/mftr.x86_64" ;;
  windows) preset="Windows"; lib="mftr_gdext.dll";      out="dist/client/windows/mftr.exe" ;;
  macos)   preset="macOS";   lib="libmftr_gdext.dylib"; out="dist/client/macos/mftr.zip" ;;
  *) echo "unknown platform $platform" >&2; exit 2 ;;
esac

# The server the game starts for Play vs bots (13 §9) ships beside the game's executable. Linux's
# and macOS's have the same name, so target/dist's is only taken for the OS this runs on.
server="mftr-server"
[ "$platform" = windows ] && server="mftr-server.exe"
case "$(uname -s)" in
  Linux) host=linux ;;
  Darwin) host=macos ;;
  *) host=windows ;;
esac
server_from="dist/server/$platform/$server"
[ -f "$server_from" ] || { [ "$host" = "$platform" ] && server_from="target/dist/$server"; }
[ -f "$server_from" ] || { echo "missing dist/server/$platform/$server (build mftr-server with --profile dist)" >&2; exit 1; }

mkdir -p client/bin "$(dirname "$out")"
if [ -f "target/dist/$lib" ]; then
  cp "target/dist/$lib" client/bin/
fi
[ -f "client/bin/$lib" ] || { echo "missing client/bin/$lib (build mftr-gdext with --profile dist)" >&2; exit 1; }

# The first headless run imports the project (creates client/.godot), then export.
"$godot" --headless --path client --import >/dev/null 2>&1 || true
"$godot" --headless --path client --export-release "$preset" "../$out"

# The champion packs (A3, A4): the client reads them from `art/` next to the executable through
# mftr-pack, never as Godot resources, so they ship as plain files beside the game: every
# `export/` folder of the shared library, the champions, the lane minions, the jungle monsters, the map
# props and the items (models, clips, VFX, sounds; the client renders item icons from the item
# models), and the item icons' SVG fallbacks.
# The champion creator's bases (doc 20, 22) ship too: the creator forges champions from them.
copy_packs() {
  local dest="$1"
  rm -rf "$dest"
  for d in art/audio/*/export art/library/*/export art/champions/*/export art/champions/old/*/export art/minions/*/export art/monsters/*/export art/shopkeepers/*/export art/props/*/export art/items/*/export art/items/icons art/creator/*/export; do
    [ -d "$d" ] || continue
    mkdir -p "$dest/${d#art/}"
    cp -R "$d/." "$dest/${d#art/}/"
  done
  [ -f "$dest/library/biped/export/biped_library.glb" ] || { echo "packs missing from $dest" >&2; exit 1; }
  [ -f "$dest/audio/game/export/game.sfx.ron" ] || { echo "the sound banks are missing from $dest" >&2; exit 1; }
  # The official champions' recipes (doc 22): the game forges the redesigns from them (the
  # hand-made originals in champions/old ship only for the clips, effects and sounds they lend).
  for f in art/champions/*/*.champion.ron; do
    case "$f" in art/champions/examples/*|art/champions/neo/*|art/champions/_template/*) continue ;; esac
    mkdir -p "$dest/$(dirname "${f#art/}")"
    cp "$f" "$dest/${f#art/}"
  done
  [ -f "$dest/champions/rook/rook.champion.ron" ] || { echo "recipes missing from $dest" >&2; exit 1; }
  # Every pack the repo exports ships (the rigs are references for authoring, not the game's): a
  # new kind of pack left off the list above fails here instead of shipping placeholders.
  for d in art/*/*/export art/champions/old/*/export; do
    case "$d" in art/rigs/*) continue ;; esac
    [ -d "$dest/${d#art/}" ] || { echo "$d is not packaged: add it to copy_packs" >&2; exit 1; }
  done
  # The sounds without the headers they all share, a third of their bytes (doc 26 §4). Only in this
  # copy: the repository's stay ordinary .ogg files.
  cargo run -q --release --locked -p mftr-tools -- sfx shorten "$dest"
}
# Copied artifacts lose their executable bit; the server needs it.
copy_server() {
  cp "$server_from" "$1/$server"
  chmod 755 "$1/$server"
}
case "$platform" in
  macos)
    # Into the app bundle: unpack the export, add Contents/Resources/art and the server beside
    # the game in Contents/MacOS, pack it again.
    tmp="$(mktemp -d)"
    (cd "$tmp" && unzip -q "$root/$out")
    app="$(cd "$tmp" && ls -d ./*.app | head -1)"
    [ -n "$app" ] || { echo "no .app in $out" >&2; exit 1; }
    copy_packs "$tmp/$app/Contents/Resources/art"
    copy_server "$tmp/$app/Contents/MacOS"
    rm -f "$out"
    (cd "$tmp" && zip -qry "$root/$out" .)
    rm -rf "$tmp"
    ;;
  *)
    copy_packs "$(dirname "$out")/art"
    copy_server "$(dirname "$out")"
    ;;
esac

version="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
archive="dist/mftr-client-$version-$platform"
case "$platform" in
  macos) cp "$out" "$archive.zip"; echo "$archive.zip" ;;
  windows) (cd "$(dirname "$out")" && zip -qr "$root/$archive.zip" .); echo "$archive.zip" ;;
  *) tar -C "$(dirname "$out")" -czf "$archive.tar.gz" .; echo "$archive.tar.gz" ;;
esac

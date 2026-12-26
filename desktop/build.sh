#!/usr/bin/env bash
# Builds the desktop app for the system it runs on: desktop/build.sh outdir
# TEST=<public key> builds a version that checks itself and updates from this computer; VERSION overrides the version.
set -euo pipefail
cd "$(dirname "$0")/.."; mkdir -p "$1"; OUT=$(cd "$1" && pwd)
V=${VERSION:-$(sed -n 's/^version = "\([^"]*\)".*/\1/p' app/web/Cargo.toml | head -1 | tr -d -)}
[[ $V =~ ^([0-9]+\.[0-9]+\.[0-9]+)([a-z]?)$ ]] || { echo "bad version $V"; exit 1; }
# the updater and the installers want numbers only: 1.3.3a is 1.3.3+1 for them, which is newer than 1.3.3 and older than 1.3.4
[ -z "${BASH_REMATCH[2]}" ] || V="${BASH_REMATCH[1]}+$(( $(printf '%d' "'${BASH_REMATCH[2]}") - 96 ))"
CLI="npx -y @tauri-apps/cli@2.13.1"
[ -f desktop/web/index.html ] || node desktop/web.mjs desktop/web
[ -f desktop/icons/icon.ico ] || (cd desktop && $CLI icon ../icons/icon-v3-512.png -o icons >/dev/null)
CONF="{\"version\":\"$V\"}"; FEAT=()
[ -z "${TEST:-}" ] || { FEAT=(--features selftest); CONF="{\"version\":\"$V\",\"plugins\":{\"updater\":{\"pubkey\":\"$TEST\",\"dangerousInsecureTransportProtocol\":true,\"endpoints\":[\"http://127.0.0.1:8123/latest.json\"]}}}"; }
echo "$CONF" > desktop/target-conf.json
case $(uname -s) in
  Linux) B=(--bundles appimage,deb); T=release;;
  Darwin) B=(--bundles app,dmg --target universal-apple-darwin); T=universal-apple-darwin/release;;
  *) B=(--bundles nsis); T=release;;
esac
rm -rf "desktop/target/$T/bundle"
(cd desktop && $CLI build --ci --config target-conf.json "${B[@]}" ${FEAT[@]+"${FEAT[@]}"}); rm desktop/target-conf.json
D=desktop/target/$T/bundle
case $(uname -s) in
  Linux) cp $D/appimage/*.AppImage "$OUT/ninedarter-linux.AppImage"; cp $D/deb/*.deb "$OUT/ninedarter-linux.deb";;
  Darwin) cp $D/dmg/*.dmg "$OUT/ninedarter-mac.dmg"; COPYFILE_DISABLE=1 tar -C $D/macos -czf "$OUT/ninedarter-mac.app.tar.gz" ninedarter.app;;
  *) cp $D/nsis/*-setup.exe "$OUT/ninedarter-windows-setup.exe";;
esac
ls -l "$OUT"

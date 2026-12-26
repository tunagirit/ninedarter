#!/usr/bin/env bash
# CI, on each system: builds the app (unsigned, in out/), then builds two test versions and lets the old one update itself to the new one.
set -euo pipefail
cd "$(dirname "$0")/.."; mkdir -p shots out
if [ "$(uname -s)" = Linux ]; then
  sudo apt-get update -qq; sudo apt-get install -y -qq libwebkit2gtk-4.1-dev librsvg2-dev libfuse2 xvfb patchelf imagemagick xdg-utils gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad >/dev/null
fi
rustup update stable --no-self-update >/dev/null; rustup default stable; rustc --version
[ "$(uname -s)" != Darwin ] || rustup target add x86_64-apple-darwin aarch64-apple-darwin
bash desktop/build.sh out
cp desktop/Cargo.lock out/Cargo.lock.txt
node desktop/sign.mjs key test.key > test.pub
# over the new start of the numbers: 0.99.0 has to be newer than 1.3.4
B=$(sed -n 's/^version = "\([0-9.]*\).*/\1/p' app/web/Cargo.toml | head -1)
TEST=$(cat test.pub) VERSION=$B bash desktop/build.sh t/old
TEST=$(cat test.pub) VERSION=0.99.0 bash desktop/build.sh t/new
node desktop/sign.mjs manifest test.key 0.99.0 http://127.0.0.1:8123/ t/new
if [ "$(uname -s)" = Linux ]; then
  printf '#!/bin/sh\nexec sudo "$@"\n' > pk; sudo install -m755 pk /usr/local/bin/pkexec # nobody is there to type a password
  R=0; xvfb-run -a -s "-screen 0 1280x900x24" node desktop/test/run.mjs appimage || R=1
  xvfb-run -a -s "-screen 0 1280x900x24" node desktop/test/run.mjs deb || R=1; exit $R
fi
node desktop/test/run.mjs

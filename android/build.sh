#!/usr/bin/env bash
# Builds the unsigned APK with the plain Android tools (no Gradle, no libraries): android/build.sh out.apk
# TEST=http://host/ builds a test version that may load updates from there; VERSION overrides the version.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "${1:-ninedarter-unsigned.apk}"); W=$(mktemp -d); S=${ANDROID_HOME:?}
BT=$(ls -d "$S"/build-tools/3[5-9].* | grep -v rc | sort -V | tail -1); JAR=$(ls -d "$S"/platforms/android-35/android.jar)
V=${VERSION:-$(sed -n 's/^version = "\([^"]*\)".*/\1/p' app/web/Cargo.toml | head -1 | tr -d -)}
[[ $V =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)([a-z]?)$ ]] || { echo "bad version $V"; exit 1; }
L=0; [ -z "${BASH_REMATCH[4]}" ] || L=$(( $(printf '%d' "'${BASH_REMATCH[4]}") - 96 ))
CODE=$(( ((BASH_REMATCH[1] * 100 + BASH_REMATCH[2]) * 100 + BASH_REMATCH[3]) * 30 + L ))
[ "${BASH_REMATCH[1]}" -gt 0 ] || CODE=$((CODE + 600000)) # the numbers started again at 0.1.0 after 1.3.4, but Android never installs a smaller code
cp -r android "$W/a"; mkdir -p "$W/assets" "$W/gen" "$W/cls"
node desktop/web.mjs "$W/assets/www"
mkdir -p "$W/a/res/drawable-nodpi"; cp icons/maskable-v3-512.png "$W/a/res/drawable-nodpi/icon.png"
DBG=
if [ -n "${TEST:-}" ]; then
  sed -i "s#FROM = \"[^\"]*\"#FROM = \"$TEST\"#" "$W"/a/src/com/renstek/ninedarter/Updater.java
  sed -i 's/usesCleartextTraffic="false"/usesCleartextTraffic="true"/' "$W/a/AndroidManifest.xml"; DBG=--debug-mode
fi
"$BT/aapt2" compile --dir "$W/a/res" -o "$W/res.zip"
"$BT/aapt2" link $DBG -I "$JAR" --manifest "$W/a/AndroidManifest.xml" -A "$W/assets" --java "$W/gen" --min-sdk-version 21 --target-sdk-version 35 --version-code $CODE --version-name "$V" -o "$W/app.apk" "$W/res.zip"
javac -nowarn --release 11 -cp "$JAR" -d "$W/cls" $(find "$W/a/src" "$W/gen" -name '*.java')
"$BT/d8" --release --min-api 21 --lib "$JAR" --output "$W" $(find "$W/cls" -name '*.class')
(cd "$W" && zip -q app.apk classes.dex)
"$BT/zipalign" -f 4 "$W/app.apk" "$OUT"
rm -rf "$W"; echo "$OUT version $V code $CODE $(stat -c %s "$OUT") bytes"

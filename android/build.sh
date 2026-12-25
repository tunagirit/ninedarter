#!/usr/bin/env bash
# Builds the unsigned APK with the plain Android tools (no Gradle, no libraries): android/build.sh out.apk
# TEST=http://host/ builds a test version that may load updates from there; VERSION overrides the version.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "${1:-ninedarter-unsigned.apk}"); W=$(mktemp -d); S=${ANDROID_HOME:?}
BT=$(ls -d "$S"/build-tools/3[5-9].* | grep -v rc | sort -V | tail -1); JAR=$(ls -d "$S"/platforms/android-35/android.jar)
V=${VERSION:-$(sed -n "s/^export const VERSION = '\(.*\)';/\1/p" js/main.js)}
[[ $V =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)([a-z]?)$ ]] || { echo "bad version $V"; exit 1; }
L=0; [ -z "${BASH_REMATCH[4]}" ] || L=$(( $(printf '%d' "'${BASH_REMATCH[4]}") - 96 ))
CODE=$(( ((BASH_REMATCH[1] * 100 + BASH_REMATCH[2]) * 100 + BASH_REMATCH[3]) * 30 + L ))
cp -r android "$W/a"; mkdir -p "$W/assets/www" "$W/gen" "$W/cls"
cp -r index.html manifest.webmanifest css js icons vendor "$W/assets/www/"
cp icons/maskable-v3-512.png "$W/a/res/drawable-nodpi/icon.png" 2>/dev/null || { mkdir -p "$W/a/res/drawable-nodpi"; cp icons/maskable-v3-512.png "$W/a/res/drawable-nodpi/icon.png"; }
DBG=
if [ -n "${TEST:-}" ]; then
  sed -i "s#FROM = \"[^\"]*\"#FROM = \"$TEST\"#" "$W"/a/src/com/renstek/ninedarter/Updater.java
  sed -i 's/usesCleartextTraffic="false"/usesCleartextTraffic="true"/' "$W/a/AndroidManifest.xml"; DBG=--debug-mode
  sed -i "s/VERSION = '.*'/VERSION = '$V'/" "$W/assets/www/js/main.js"
fi
"$BT/aapt2" compile --dir "$W/a/res" -o "$W/res.zip"
"$BT/aapt2" link $DBG -I "$JAR" --manifest "$W/a/AndroidManifest.xml" -A "$W/assets" --java "$W/gen" --min-sdk-version 26 --target-sdk-version 35 --version-code $CODE --version-name "$V" -o "$W/app.apk" "$W/res.zip"
javac -nowarn --release 11 -cp "$JAR" -d "$W/cls" $(find "$W/a/src" "$W/gen" -name '*.java')
"$BT/d8" --release --min-api 26 --lib "$JAR" --output "$W" $(find "$W/cls" -name '*.class')
(cd "$W" && zip -q app.apk classes.dex)
"$BT/zipalign" -f 4 "$W/app.apk" "$OUT"
rm -rf "$W"; echo "$OUT version $V code $CODE $(stat -c %s "$OUT") bytes"

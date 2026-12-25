#!/usr/bin/env bash
# CI: builds a test version, runs it on an emulated phone and lets it update itself to a newer one.
set -euo pipefail
cd "$(dirname "$0")/../.."; mkdir -p shots srv; S=$ANDROID_HOME; export PATH="$S/platform-tools:$S/emulator:$S/cmdline-tools/latest/bin:$PATH"
BT=$(ls -d "$S"/build-tools/3[5-9].* | grep -v rc | sort -V | tail -1)
openssl req -x509 -newkey rsa:2048 -nodes -keyout t.key -out t.crt -days 30 -subj /CN=test 2>/dev/null
V=$(sed -n "s/^export const VERSION = '\(.*\)';/\1/p" js/main.js)
TEST=http://10.0.2.2:8000/ bash android/build.sh old.apk; TEST=http://10.0.2.2:8000/ VERSION=9.0.0 bash android/build.sh new.apk
node android/sign.mjs old.apk old-s.apk t.key t.crt; node android/sign.mjs new.apk srv/ninedarter.apk t.key t.crt
"$BT/apksigner" verify --verbose --print-certs srv/ninedarter.apk; "$BT/aapt2" dump badging old-s.apk | grep -E "^package|sdkVersion|targetSdk|uses-permission|label="
(cd srv && python3 -m http.server 8000 >/dev/null 2>&1) &
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules >/dev/null; sudo udevadm control --reload-rules; sudo udevadm trigger --name-match=kvm
export ANDROID_AVD_HOME="$HOME/avd"; mkdir -p "$ANDROID_AVD_HOME"
IMG="system-images;android-35;google_apis;x86_64"; sdkmanager --install emulator "$IMG" < /dev/null >/dev/null
echo no | avdmanager create avd -n p -k "$IMG" -d pixel_6 >/dev/null
emulator -avd p -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -camera-back emulated -memory 4096 >shots/emu.txt 2>&1 &
EMU=$!
for i in $(seq 140); do
  kill -0 $EMU 2>/dev/null || { echo "the emulator stopped"; tail -30 shots/emu.txt; exit 1; }
  [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 3
done
[ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ] || { tail -30 shots/emu.txt; exit 1; }
adb shell settings put global window_animation_scale 0; adb shell settings put global transition_animation_scale 0
adb install old-s.apk; adb logcat -c
R=0; WANT=$V node android/test/phone.mjs || R=$?
adb logcat -d | grep -E "ninedarter|chromium|AndroidRuntime" | tail -150 > shots/log.txt || true
exit $R

#!/usr/bin/env bash
# Trial: does the app work on Android 5, 6 and 7? The page in the last web engines those phones can get, the app itself on emulated phones.
set -uo pipefail
S=$ANDROID_HOME; export PATH="$S/platform-tools:$S/emulator:$S/cmdline-tools/latest/bin:$PATH"; BT=$(ls -d "$S"/build-tools/3[5-9].* | grep -v rc | sort -V | tail -1)
node desktop/web.mjs site/ninedarter; (cd site && python3 -m http.server 8080 >/dev/null 2>&1) &
engine() { # NAME POSITION
  B=https://commondatastorage.googleapis.com/chromium-browser-snapshots/Linux_x64; mkdir -p e/$1
  for i in $(seq 0 80); do for p in $(($2 + i)) $(($2 - i)); do curl -fsSLo e/$1.zip $B/$p/chrome-linux.zip && break 2; done; done
  unzip -q e/$1.zip -d e/$1 && node android/test/old.mjs $1 "$PWD/e/$1/chrome-linux/chrome" $3 > e/$1.txt 2>&1 || echo "failed" >> e/$1.txt
}
engine android5 920003 9301 & P1=$!; engine android6 1036826 9302 & P2=$!; engine android7 1204232 9303 & P3=$!
bash android/build.sh old.apk; openssl req -x509 -newkey rsa:2048 -nodes -keyout t.key -out t.crt -days 30 -subj /CN=test 2>/dev/null; openssl pkcs8 -topk8 -nocrypt -in t.key -outform DER -out t.pk8
"$BT/apksigner" sign --key t.pk8 --cert t.crt --min-sdk-version 21 --out old-s.apk old.apk
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules >/dev/null; sudo udevadm control --reload-rules; sudo udevadm trigger --name-match=kvm
export ANDROID_AVD_HOME="$HOME/avd"; mkdir -p "$ANDROID_AVD_HOME"
wait $P1 $P2 $P3; for f in e/*.txt; do echo "=== page, ${f#e/}"; cut -c1-300 $f; done
for A in 21 23 25; do
  echo "=== phone, Android API $A"; IMG="system-images;android-$A;google_apis;x86_64"; sdkmanager --install emulator "$IMG" </dev/null >/dev/null 2>&1 || { echo "FAIL no image"; continue; }
  echo no | avdmanager create avd -f -n a$A -k "$IMG" -d "Nexus 5" >/dev/null; emulator -avd a$A -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -memory 2048 >shots/emu$A.txt 2>&1 & E=$!
  for i in $(seq 80); do [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 3; done; sleep 8
  echo "Android $(adb shell getprop ro.build.version.release | tr -d '\r')"; adb shell dumpsys package com.google.android.webview com.android.webview | grep -m2 -E "versionName" | tr -d '\r'
  for i in 1 2 3; do adb install -r old-s.apk 2>&1 | tail -1 | tee i.txt; grep -q Success i.txt && break; sleep 8; done
  adb logcat -c; adb shell am start -W -n com.renstek.ninedarter/.MainActivity | tr -d '\r' | grep -E "Status|Error"; sleep 6; adb exec-out screencap -p > shots/api$A-1.png; sleep 14; adb exec-out screencap -p > shots/api$A-2.png
  adb shell ps | grep -q com.renstek.ninedarter && echo "ok   app is running" || echo "FAIL app is not running"
  adb logcat -d | tr -d '\r' | grep -E "AndroidRuntime|FATAL|VerifyError|NoSuchMethod|chromium.*(CONSOLE|ERROR)|ninedarter.*(rror|xception)" | cut -c1-260 | head -25
  adb emu kill >/dev/null; for i in $(seq 20); do kill -0 $E 2>/dev/null || break; sleep 1; done; kill -9 $E 2>/dev/null; sleep 3
done
exit 0

#!/usr/bin/env bash
# CI: Android 5, 6 and 7. The page in the last web engines those phones can get, and the app on emulated phones with the engine they came with:
# there it must install, start, say what to update, and reach the servers it needs. Newest engines on such phones are not covered.
set -uo pipefail
cd "$(dirname "$0")/../.."; mkdir -p shots e
S=$ANDROID_HOME; export PATH="$S/platform-tools:$S/emulator:$S/cmdline-tools/latest/bin:$PATH"; BT=$(ls -d "$S"/build-tools/3[5-9].* | grep -v rc | sort -V | tail -1); JAR="$S/platforms/android-35/android.jar"
node desktop/web.mjs site/ninedarter; (cd site && exec python3 -m http.server 8080 >/dev/null 2>&1) &
WEB=$!; PIDS=()
engine() { # NAME POSITION PORT
  B=https://commondatastorage.googleapis.com/chromium-browser-snapshots/Linux_x64; mkdir -p e/$1
  for i in $(seq 0 80); do for p in $(($2 + i)) $(($2 - i)); do curl -fsSLo e/$1.zip $B/$p/chrome-linux.zip && break 2; done; done
  unzip -q e/$1.zip -d e/$1 && node android/test/old.mjs $1 "$PWD/e/$1/chrome-linux/chrome" $3 > e/$1.txt 2>&1 || echo "FAIL $1" >> e/$1.txt
}
phone() { # API CONSOLE-PORT
  A=$1; D=emulator-$2; O=e/api$A.txt; exec >"$O" 2>&1
  a() { adb -s $D "$@"; }; ok() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fi; }
  IMG="system-images;android-$A;google_apis;x86_64"
  echo no | avdmanager create avd -f -n a$A -k "$IMG" -d "Nexus 5" >/dev/null; emulator -avd a$A -port $2 -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -memory 2048 >shots/emu$A.txt 2>&1 &
  for i in $(seq 100); do [ "$(a shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 3; done
  P=; for i in $(seq 30); do N=$(a shell ps | tr -d "\r" | awk '$NF=="system_server"{print $2}'); if [ -n "$N" ] && [ "$N" = "$P" ]; then K=$((K+1)); else K=0; fi; P=$N; [ "$K" -ge 6 ] && break; sleep 5; done; echo "     system process $P"
  echo "Android $(a shell getprop ro.build.version.release | tr -d '\r')"
  for i in 1 2 3; do a install -r old-s.apk 2>&1 | tail -1 | tee e/i$A.txt; grep -q Success e/i$A.txt && break; sleep 8; done
  grep -q Success e/i$A.txt; ok "installs with our own signature" $?
  for i in $(seq 20); do a shell ping -c 1 -W 2 github.com 2>&1 | grep -q "bytes from\|1 packets" && break; sleep 3; done
  a push probe.dex /data/local/tmp/probe.dex >/dev/null 2>&1; a push android/res/raw/roots.txt /data/local/tmp/roots.pem >/dev/null 2>&1
  a shell "CLASSPATH=/data/local/tmp/probe.dex app_process /system/bin com.renstek.ninedarter.Probe" | tr -d '\r' | cut -c1-200
  a logcat -c; a shell am start -W -n com.renstek.ninedarter/.MainActivity | tr -d '\r' | grep -E "Status|Error"; sleep 15; a exec-out screencap -p > shots/api$A.png
  a shell ps | grep -q com.renstek.ninedarter; ok "app is running" $?
  a logcat -d | tr -d '\r' | grep -E "ActivityManager.*ninedarter|AndroidRuntime.*(ninedarter|Caused)" | cut -c1-220 | tail -8
  for i in 1 2 3; do a shell uiautomator dump /sdcard/u.xml >/dev/null 2>&1; a shell cat /sdcard/u.xml | grep -qiE "too old|needs " && break; sleep 4; done; a shell cat /sdcard/u.xml | tr -d '\r' | grep -oE '(text|content-desc)="[^"]{3,}"' | sort -u | head -8 | tee e/t$A.txt
  grep -qiE "too old|needs (Chrome|Android)" e/t$A.txt; R=$?; if [ $A = 21 ]; then echo "     see the picture: Android 5.0 does not tell what a page says"; else ok "says what to update" $R; fi
  ! a logcat -d | tr -d '\r' | grep -E "Process: com.renstek|VerifyError.*renstek|NoSuchMethodError" -A8 | cut -c1-240 | grep . ; ok "no crash" $?
  a emu kill >/dev/null
}
engine android5 920003 9301 & PIDS+=($!); engine android6 1036826 9302 & PIDS+=($!); engine android7 1204232 9303 & PIDS+=($!)
# the servers the app talks to outside the web view (updates), with the certificates of the phone
mkdir -p pr/com/renstek/ninedarter; cat > pr/Probe.java <<'J'
package com.renstek.ninedarter;
public class Probe { public static void main(String[] a) { for (String u : new String[] { "https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter.apk", "https://github.com/tunagirit/ninedarter" })
  try { java.net.HttpURLConnection c = Roots.open(u, Roots.needed() ? new java.io.FileInputStream("/data/local/tmp/roots.pem") : null); int r = c.getResponseCode(); System.out.println((r == 200 ? "ok   " : "FAIL ") + r + " " + c.getContentLength() + " bytes " + c.getURL().getHost()); }
  catch (Throwable e) { System.out.println("FAIL " + u + " " + e); }
  for (String u : new String[] { "https://expired.badssl.com/", "https://self-signed.badssl.com/", "https://wrong.host.badssl.com/" })
  try { Roots.open(u, new java.io.FileInputStream("/data/local/tmp/roots.pem")).getResponseCode(); System.out.println("FAIL accepted " + u); }
  catch (Throwable e) { System.out.println((e instanceof javax.net.ssl.SSLException || e instanceof java.io.IOException && String.valueOf(e.getMessage()).contains("ostname") ? "ok   refused " : "     no answer ") + u); }
  System.exit(0); } }
J
printf 'package com.renstek.ninedarter; class Files { static void copy(java.io.InputStream i, java.io.OutputStream o) throws java.io.IOException { byte[] b = new byte[65536]; int n; while ((n = i.read(b)) > 0) o.write(b, 0, n); } }' > pr/Files.java
javac -nowarn --release 11 -cp "$JAR" -d pr pr/Probe.java pr/Files.java android/src/com/renstek/ninedarter/Roots.java && "$BT/d8" --min-api 21 --lib "$JAR" --output pr $(find pr -name '*.class') && mv pr/classes.dex probe.dex
bash android/build.sh old.apk; openssl req -x509 -newkey rsa:2048 -nodes -keyout t.key -out t.crt -days 30 -subj /CN=test 2>/dev/null
node android/sign.mjs old.apk old-s.apk t.key t.crt; { "$BT/apksigner" verify --verbose old-s.apk && echo "ok   signature for Android 5 and newer" || echo "FAIL signature"; } > e/sign.txt 2>&1
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules >/dev/null; sudo udevadm control --reload-rules; sudo udevadm trigger --name-match=kvm
export ANDROID_AVD_HOME="$HOME/avd"; mkdir -p "$ANDROID_AVD_HOME"
sdkmanager --install emulator "system-images;android-21;google_apis;x86_64" "system-images;android-23;google_apis;x86_64" "system-images;android-25;google_apis;x86_64" </dev/null >/dev/null 2>&1
adb start-server >/dev/null 2>&1
for p in "${PIDS[@]}"; do wait $p; done
for p in "21 5554" "23 5556" "25 5558"; do (phone $p) & wait $!; done # one after the other: two at once made the emulated Android itself crash
kill $WEB; for f in e/*.txt; do case $f in e/i*|e/t*) ;; *) echo "=== ${f#e/}"; cut -c1-300 $f;; esac; done
! grep -hE "^FAIL" e/*.txt >/dev/null

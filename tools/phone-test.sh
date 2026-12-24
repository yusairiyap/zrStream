#!/bin/bash
# The real app on an Android emulator, connected to a pretend computer on this machine: scans a
# code, plays its sound, and then lends it the microphone. CI runs this on every pull request.
# Usage: tools/phone-test.sh app.apk path/to/pretend
set -uo pipefail
APK=$1 PRETEND=$2
OUT=${OUT:-phone-test}
mkdir -p "$OUT"
adb install -r "$APK" || exit 1
for p in RECORD_AUDIO POST_NOTIFICATIONS; do adb shell pm grant com.zr.zrstream android.permission.$p; done

mkfifo "$OUT/typed"
"$PRETEND" "Studio PC" pc - none < "$OUT/typed" > "$OUT/pc.log" 2>&1 &
pc=$!
exec 3> "$OUT/typed"
trap 'kill $pc; rm -f "$OUT/typed"' EXIT
picture() { adb exec-out screencap -p > "$OUT/$1.png"; }
fail() {
    echo "FAILED: $1"
    picture failed
    cat "$OUT/pc.log"
    adb logcat -d | grep -iE "zrstream|AndroidRuntime|AAudio" | tail -150
    exit 1
}
until_says() { for _ in $(seq "$2"); do grep -q "$1" "$OUT/pc.log" && return; sleep 1; done; fail "never said: $1"; }

until_says "^link" 20
# Inside the emulator this machine is 10.0.2.2.
link=$(sed -n 's/^link //p' "$OUT/pc.log" | sed 's/h=[^&]*/h=10.0.2.2/')
adb shell am start -W -a android.intent.action.VIEW -d "'$link'" com.zr.zrstream
until_says "^sends to .*: playing" 60
echo "ok: the phone plays the computer's sound"
sleep 3
picture playing

echo mic >&3
yes=
for _ in $(seq 30); do
    adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1
    # text="Yes" ... bounds="[x1,y1][x2,y2]"
    yes=$(adb exec-out cat /sdcard/ui.xml | tr '>' '\n' | sed -n 's/.*text="Yes".*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]".*/\1 \2 \3 \4/p' | head -1)
    [ -n "$yes" ] && break
    sleep 1
done
[ -n "$yes" ] || fail "no question about the microphone"
picture question
read -r a b c d <<< "$yes"
adb shell input tap $(((a + c) / 2)) $(((b + d) / 2))
until_says "^hears .*: playing" 40
echo "ok: the computer hears the phone's microphone"

adb shell input keyevent KEYCODE_HOME
sleep 5
adb shell dumpsys activity services com.zr.zrstream | grep -q "isForeground=true" || fail "it does not go on in the background"
tail -2 "$OUT/pc.log" | grep -q playing || fail "sound stopped in the background"
echo "ok: it goes on in the background"
adb logcat -d | grep -E "FATAL EXCEPTION|JNI DETECTED" && fail "it crashed"
exit 0

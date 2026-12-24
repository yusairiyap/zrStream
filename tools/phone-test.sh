#!/bin/bash
# The real app on an Android emulator, connected to a pretend computer on this machine: scans a
# code, plays its sound, lends it the microphone, and sends what another app plays. CI runs this
# on every pull request. Usage: tools/phone-test.sh app.apk path/to/pretend tone.apk
set -uo pipefail
APK=$1 PRETEND=$2 TONE=$3
OUT=${OUT:-phone-test}
mkdir -p "$OUT"
adb install -r "$APK" && adb install -r "$TONE" || exit 1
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
# Waits for a line, only among those after the last `from_here`.
since=1
from_here() { since=$(($(wc -l < "$OUT/pc.log") + 1)); }
until_says() { for _ in $(seq "$2"); do tail -n +"$since" "$OUT/pc.log" | grep -qE "$1" && return; sleep 1; done; fail "never said: $1"; }
# Taps the first button with one of these words, if it shows up in time.
tap() {
    local at= said=
    for _ in $(seq "$2"); do
        # Without a new one, the old one would be read again.
        adb shell rm -f /sdcard/ui.xml
        said=$(adb shell uiautomator dump /sdcard/ui.xml 2>&1)
        # text="Yes" ... bounds="[x1,y1][x2,y2]"
        at=$(adb exec-out cat /sdcard/ui.xml 2> /dev/null | tr '>' '\n' | sed -nE 's/.*text="('"$1"')".*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\2 \3 \4 \5/p' | head -1)
        [ -n "$at" ] && break
        sleep 1
    done
    if [ -z "$at" ]; then
        echo "looking for $1: $said"
        adb exec-out cat /sdcard/ui.xml | tr '>' '\n' | grep -oE 'text="[^"]+"' | head -40
        return 1
    fi
    picture "${3:-tap}"
    read -r a b c d <<< "$at"
    adb shell input tap $(((a + c) / 2)) $(((b + d) / 2))
}

until_says "^link" 20
# The code another phone scans, from the welcome.
adb shell am start -W -n com.zr.zrstream/.MainActivity > /dev/null
tap "Let[^\"]*go" 30 welcome && tap Next 20 what-first || fail "no welcome"
sleep 1
adb shell input swipe 300 1200 300 200 300
tap "My code" 20 find || fail "no code to show"
sleep 1
adb shell input swipe 300 1200 300 200 300
sleep 1
picture code
adb shell pidof com.zr.zrstream > /dev/null || fail "showing the code crashed it"
echo "ok: it shows its code"

# Inside the emulator this machine is 10.0.2.2.
link=$(sed -n 's/^link //p' "$OUT/pc.log" | sed 's/h=[^&]*/h=10.0.2.2/')
adb shell am start -W -a android.intent.action.VIEW -d "'$link'" com.zr.zrstream
until_says "^sends to .*: playing" 60
echo "ok: the phone plays the computer's sound"
sleep 3
picture playing

echo mic >&3
tap Yes 30 question || fail "no question about the microphone"
until_says "^hears .*: playing" 40
echo "ok: the computer hears the phone's microphone"

adb shell input keyevent KEYCODE_HOME
sleep 5
adb shell dumpsys activity services com.zr.zrstream | grep -q "isForeground=true" || fail "it does not go on in the background"
tail -2 "$OUT/pc.log" | grep -q playing || fail "sound stopped in the background"
echo "ok: it goes on in the background"

# What another app plays, which goes through Android's own question first.
from_here
echo system >&3
adb shell am start -W -n com.zr.zrstream/.MainActivity > /dev/null
tap Yes 30 question-2 || fail "no question about what the phone plays"
tap "Start now|Start|Start recording|Share screen" 20 android-asks || echo "Android did not ask"
sleep 2
from_here
adb shell am start -W -n com.zr.tone/.Tone > /dev/null
until_says "^loud" 20
echo "ok: the computer hears what another app plays"
from_here
adb shell am start -W -n com.zr.tone/.Tone --ez private true > /dev/null
until_says "^trouble: The app that plays keeps" 25
adb shell am start -W -n com.zr.zrstream/.MainActivity > /dev/null
sleep 2
picture private
from_here
adb shell am start -W -n com.zr.tone/.Tone > /dev/null
until_says "^loud" 20
sleep 3
tail -n +"$since" "$OUT/pc.log" | tac | sed "/^hears/q" | grep -q "^trouble" && fail "it still complains"
echo "ok: it says when an app keeps its sound to itself"
adb logcat -d | grep -E "FATAL EXCEPTION|JNI DETECTED" && fail "it crashed"
exit 0

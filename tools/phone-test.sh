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

# A slow emulator says that its own home screen does not respond, on top of our app. Ours is
# looked for in the log at the end.
adb shell settings put global hide_error_dialogs 1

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
    echo "--- who plays and who listens"
    adb shell dumpsys activity activities | grep -i resumed | head -5
    adb shell dumpsys audio | grep -iE "AudioPlaybackConfiguration|AudioRecordingConfiguration|rec (start|stop|update)" | tail -30
    adb shell cmd media_session volume --stream 3 --get
    adb shell dumpsys media.audio_flinger | grep -iE "submix|Volume|Output thread|Active|yes" | head -60
    adb shell dumpsys media.audio_policy | grep -iE "submix|mix type|route flags" | head -20
    adb logcat -d | grep -iE "AudioRecord|AudioTrack|AudioFlinger|AudioPolicy|APM_|submix|com.zr.tone" | tail -80
    exit 1
}
# Waits for a line, only among those after the last `from_here`.
since=1
from_here() { since=$(($(wc -l < "$OUT/pc.log") + 1)); }
until_says() { for _ in $(seq "$2"); do tail -n +"$since" "$OUT/pc.log" | grep -qE "$1" && return; sleep 1; done; fail "never said: $1"; }
# Where a text in the last look at the screen is: left, top, right, bottom.
where() {
    # text="Yes" ... bounds="[x1,y1][x2,y2]"
    adb exec-out cat /sdcard/ui.xml 2> /dev/null | tr '>' '\n' | sed -nE 's/.*text="('"$1"')".*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\2 \3 \4 \5/p' | head -1
}
press() { adb shell input tap $((($1 + $3) / 2)) $((($2 + $4) / 2)); }
# Taps the first button with one of these words, if it shows up in time.
tap() {
    local at= said= other=
    for _ in $(seq "$2"); do
        # Without a new one, the old one would be read again.
        adb shell rm -f /sdcard/ui.xml
        said=$(adb shell uiautomator dump /sdcard/ui.xml 2>&1)
        at=$(where "$1")
        [ -n "$at" ] && break
        # One that was there before they were hidden.
        other=$(where "[^\"]*isn't responding")
        if [ -n "$other" ]; then
            adb exec-out cat /sdcard/ui.xml | grep "zrStream isn" > /dev/null && fail "the app does not respond"
            echo "another app does not respond, going on"
            other=$(where Wait)
            [ -n "$other" ] && press $other
        fi
        sleep 1
    done
    if [ -z "$at" ]; then
        echo "looking for $1: $said"
        adb exec-out cat /sdcard/ui.xml | tr '>' '\n' | grep -oE 'text="[^"]+"' | head -40
        # It waits for a second without changes. This tells who does not grant it one.
        timeout 5 adb shell uiautomator events | cut -c1-250 | tail -20
        return 1
    fi
    picture "${3:-tap}"
    press $at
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

# There is nothing to scan, and this emulator may not know how. The app has to survive both. Here,
# as once sound flows the screen is seldom still enough to be read.
was=$(adb shell pidof com.zr.zrstream)
tap "Scan code" 5 scan || { adb shell input swipe 300 500 300 1200 300; tap "Scan code" 15 scan; } || fail "no button to scan"
sleep 6
picture scanning
[ "$(adb shell pidof com.zr.zrstream)" = "$was" ] || fail "scanning crashed it"
adb shell dumpsys window | grep mCurrentFocus | grep -q com.zr.zrstream || adb shell input keyevent KEYCODE_BACK
echo "ok: it opens the scanner"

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

# The end of the welcome, which leaves with what is chosen there.
tap More 20 level && tap Done 20 done || fail "the welcome does not end"
sleep 1
tap Record 10 record || { adb shell input swipe 300 1200 300 600 300; tap Record 20 record; } || fail "no button to record"
sleep 4
tap "[0-9]:[0-9]+" 20 recording || fail "it does not record"
sleep 3
picture saved
wav="$OUT/recorded.wav"
adb exec-out "cat /sdcard/Music/zrStream/*to*Studio*PC.wav" > "$wav"
size=$(stat -c %s "$wav") said=$(od -An -tu4 -j40 -N4 "$wav" | tr -d ' ')
adb shell ls -l /sdcard/Music/zrStream
[ "$size" -gt 100000 ] && [ "$said" = $((size - 44)) ] || fail "the recording is not whole: $size bytes, it says $said"
# Android knows how long it is, so players do too.
for _ in $(seq 10); do
    list=$(adb shell content query --uri content://media/external/audio/media --projection _display_name:duration)
    echo "$list" | grep -qE "Studio PC.*duration=[1-9]" && break
    sleep 1
done
echo "$list" | grep -qE "Studio PC.*duration=[1-9]" || fail "Android does not know the recording: $list"
echo "ok: it records to a file"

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
# In Kotlin, in Rust, or stuck. Only ours: apps that come with the emulator crash now and then.
adb logcat -d | grep -E "Process: com\.zr\.zrstream,|>>> com\.zr\.zrstream <<<|ANR in com\.zr\.zrstream" && fail "it crashed"
exit 0

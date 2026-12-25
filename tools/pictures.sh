#!/bin/bash
# Takes the pictures of both apps and draws docs/banner.png from them. Linux, no real devices:
# the PC app runs on a hidden screen with made-up sound devices, connected to a pretend phone.
# Pictures land in target/pictures. Needs what tools/setup.sh installs, and node with playwright.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$PWD/target/pictures
mkdir -p "$OUT"
HOME_DIR=$(mktemp -d)
started=()
trap 'kill "${started[@]}" 2>/dev/null; rm -rf "$HOME_DIR"' EXIT

[ "${1:-}" = banner ] || {
    SHOTS=$OUT tools/gw -PnoCore :app:testDebugUnitTest --rerun-tasks > "$OUT/android.log" 2>&1
    cargo build -q -p zrstream --features demo
    cargo build -q -p zrstream-core --features demo --example pretend

    # So that the address in the pictures looks like home. Without root it is the real one.
    IP=192.168.1.20
    ip addr show 2>/dev/null | grep -q $IP || { ip link add wlan0 type dummy && ip addr add $IP/24 dev wlan0 && ip link set wlan0 up; } 2>/dev/null ||
        IP=$(hostname -I | cut -d' ' -f1)

    export DISPLAY=:9
    Xvfb :9 -screen 0 2480x1740x24 > /dev/null 2>&1 &
    started+=($!)
    sleep 1
    echo '{"level":"more","mic_speaker":"CABLE Input (VB-Audio)","look":{"pc":{"mood":2,"seen_welcome":true}}}' > "$HOME_DIR/zrstream.json"
    GPUI_X11_SCALE_FACTOR=2 ZRSTREAM_HOME=$HOME_DIR target/debug/zrstream > "$OUT/pc.log" 2>&1 &
    started+=($!)
    sleep 4
    target/debug/examples/pretend "Pixel 10" phone $IP headset < /dev/null > "$OUT/pretend.log" 2>&1 &
    started+=($!)
    sleep 3
    # Yes, let it in.
    xdotool mousemove 1288 1130 click 1
    sleep 1
    xdotool mousemove 2479 1739
    sleep 12
    import -window root "$OUT/pc.png"
}
cat > "$HOME_DIR/draw.js" <<JS
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1600, height: 960 }, deviceScaleFactor: 2 });
  await p.goto('file://$PWD/docs/banner.html', { waitUntil: 'networkidle' });
  await p.screenshot({ path: '$PWD/docs/banner.png', omitBackground: true });
  await b.close();
})();
JS
node "$HOME_DIR/draw.js"
echo "docs/banner.png"

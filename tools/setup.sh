#!/bin/bash
# Installs what a cloud session needs to build everything here. Safe to run again: it skips
# what is there. Needs dl.google.com to be allowed in the environment's network settings.
set -euo pipefail
export ANDROID_HOME=${ANDROID_HOME:-/opt/android}
NDK=$(sed -n 's/.*ndkVersion = "\(.*\)"/\1/p' "$(dirname "$0")/../android/app/build.gradle.kts")
MANAGER=$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager
if [ ! -x "$MANAGER" ]; then
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    curl -fsSL --retry 3 -o "$tmp/tools.zip" "https://dl.google.com/android/repository/commandlinetools-linux-17093898_latest.zip"
    unzip -q "$tmp/tools.zip" -d "$tmp"
    mkdir -p "$ANDROID_HOME/cmdline-tools"
    mv "$tmp/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
fi
# `yes` is cut off when the manager is done, which pipefail would call a failure.
(yes || true) | "$MANAGER" --licenses > /dev/null
[ -d "$ANDROID_HOME/ndk/$NDK" ] && [ -d "$ANDROID_HOME/platforms/android-37.2" ] && [ -d "$ANDROID_HOME/build-tools/36.0.0" ] ||
    "$MANAGER" "ndk;$NDK" "platforms;android-37.2" "build-tools;36.0.0" > /dev/null
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android x86_64-pc-windows-gnu
command -v cargo-ndk > /dev/null || cargo install cargo-ndk --locked
apt-get install -y -q libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev libwayland-dev libfontconfig-dev \
    libssl-dev libasound2-dev mingw-w64 mesa-vulkan-drivers xvfb xdotool imagemagick > /dev/null
echo "Ready. Android SDK in $ANDROID_HOME"

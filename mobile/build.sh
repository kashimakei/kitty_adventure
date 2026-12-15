#!/usr/bin/env bash
# Build Kitty Adventure.
#   ./build.sh desktop   run it in a window
#   ./build.sh web       build dist/ (serve it with: python3 -m http.server -d dist 8000)
#   ./build.sh android   build a debug APK with Gradle (needs the Android SDK, NDK and cargo-ndk;
#                        see README.md)
#   ./build.sh install   build the debug APK, install it on the phone connected over adb and start it
#   ./build.sh itch      release builds for itch.io in target/itch/: html5, linux and windows (the
#                        last needs MinGW-w64), each a folder for butler and a zip
#   ./build.sh assets    just stage the art and sounds from ../assets
# ABIS=arm64-v8a ./build.sh android   builds for 64-bit ARM phones only, which is quicker.
set -euo pipefail
cd "$(dirname "$0")"

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
APK=android/app/build/outputs/apk/debug/kitty-adventure-debug.apk
APP_ID=com.kashimakei.kittyadventure
ITCH=target/itch
# The oldest glibc the Linux build may need: Ubuntu 22.04, Debian 12, the Steam Deck
GLIBC_FLOOR=2.34

stage_assets() {
    rm -rf assets
    mkdir -p assets/sounds
    for character in kitty dog eagle squirrel snake crow friends items foliage; do
        mkdir -p "assets/$character"
        cp ../assets/"$character"/*.png ../assets/"$character"/anchors.json "assets/$character/"
    done
    # The helpers and clues, once their art is in
    for extra in helpers clues; do
        if [ -f ../assets/"$extra"/anchors.json ]; then
            mkdir -p "assets/$extra"
            cp ../assets/"$extra"/*.png ../assets/"$extra"/anchors.json "assets/$extra/"
        fi
    done
    cp ../assets/Background_lvl1.png assets/background.png
    mkdir -p assets/parallax
    cp ../assets/parallax/*.png assets/parallax/
    cp ../assets/meow.wav ../assets/meow2.wav ../assets/hiss.wav ../assets/crunch.wav ../assets/BGM.ogg assets/sounds/
}

# The browser version in folder $2 around the game's wasm $1: index.html (which loads
# kitty.wasm with the version on, so browsers don't keep an old one), the JS glue and the assets.
web_bundle() {
    local version
    version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
    rm -rf "$2"
    mkdir -p "$2"
    sed "s|load(\"kitty.wasm\")|load(\"kitty.wasm?v=$version\")|" web/index.html > "$2/index.html"
    cp web/mq_js_bundle.js "$2/"
    cp "$1" "$2/kitty.wasm"
    cp -r assets/* "$2/"
}

# Fail if the Linux binary $1 needs a newer glibc than GLIBC_FLOOR, as calling a function glibc
# has since re-versioned does (see platform::angle_of).
check_glibc() {
    local newest
    newest=$(objdump -T "$1" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
    if [ "$(printf '%s\n%s\n' "$newest" "$GLIBC_FLOOR" | sort -V | tail -1)" != "$GLIBC_FLOOR" ]; then
        echo "The Linux build needs glibc $newest, newer than $GLIBC_FLOOR, because of:" >&2
        objdump -T "$1" | grep -E "GLIBC_${newest//./\\.}([) ]|\$)" >&2 || true
        exit 1
    fi
    echo "The Linux build needs glibc $newest or newer"
}

# Tells the itch app which file to start: .itch.toml for executable $1.
itch_toml() {
    printf '[[actions]]\nname = "play"\npath = "%s"\n' "$1"
}

# Release builds for itch.io, without the playtest unlock-all, in target/itch/: html5/ (index.html
# at its root, as itch wants), linux/ and windows/ (the game, its assets/ and .itch.toml), ready
# for `butler push`, and a zip of each for uploading by hand.
build_itch() {
    stage_assets
    local version root
    version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
    root=$(cd .. && pwd)
    # Their own target folder, so these flags don't rebuild the everyday builds; and paths in
    # panic messages start "cargo/" and "kitty_adventure/" instead of this computer's folders.
    # (Flags separated by \x1f, as cargo wants for flags that may hold spaces.)
    export CARGO_TARGET_DIR=target/itch-build
    unset RUSTFLAGS
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME/.cargo/registry/src=cargo"$'\x1f'"--remap-path-prefix=$root=kitty_adventure"
    local release=(cargo build --release --no-default-features)
    rm -rf "$ITCH"
    mkdir -p "$ITCH"

    "${release[@]}" --target wasm32-unknown-unknown
    web_bundle "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/kitty.wasm" "$ITCH/html5"

    "${release[@]}"
    mkdir -p "$ITCH/linux"
    strip -o "$ITCH/linux/kitty-adventure" "$CARGO_TARGET_DIR/release/kitty"
    cp -r assets "$ITCH/linux/assets"
    itch_toml kitty-adventure > "$ITCH/linux/.itch.toml"
    check_glibc "$ITCH/linux/kitty-adventure"

    # Rust's own linker for Windows is MinGW-w64's gcc
    if command -v x86_64-w64-mingw32-gcc > /dev/null && rustup target list --installed | grep -qx x86_64-pc-windows-gnu; then
        "${release[@]}" --target x86_64-pc-windows-gnu
        mkdir -p "$ITCH/windows"
        cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/kitty.exe" "$ITCH/windows/KittyAdventure.exe"
        cp -r assets "$ITCH/windows/assets"
        itch_toml KittyAdventure.exe > "$ITCH/windows/.itch.toml"
    else
        echo "Skipped Windows: it needs MinGW-w64 (sudo apt install gcc-mingw-w64-x86-64) and" \
            "rustup target add x86_64-pc-windows-gnu" >&2
    fi

    for platform in html5 linux windows; do
        if [ -d "$ITCH/$platform" ]; then
            (cd "$ITCH/$platform" && zip -qr "../kitty-adventure-$version-$platform.zip" .)
        fi
    done
    echo "Built $version for itch.io in mobile/$ITCH:"
    (cd "$ITCH" && du -sh -- */ *.zip)
}

# Gradle builds the game library with cargo-ndk (android/app/build.gradle.kts), packages it
# with mobile/assets and the Java glue, and signs the APK with the SDK's debug key.
build_apk() {
    stage_assets
    local gradle_args=(assembleDebug)
    if [ -n "${ABIS:-}" ]; then
        gradle_args+=("-PrustAbis=$ABIS")
    fi
    (cd android && ./gradlew "${gradle_args[@]}")
    echo "Built mobile/$APK ($(du -h "$APK" | cut -f1))"
}

case "${1:-web}" in
    assets)
        stage_assets ;;
    desktop)
        stage_assets
        cargo run --release ;;
    web)
        stage_assets
        cargo build --release --target wasm32-unknown-unknown
        web_bundle target/wasm32-unknown-unknown/release/kitty.wasm dist
        echo "Built dist/ ($(du -sh dist | cut -f1)); serve with: python3 -m http.server -d dist 8000" ;;
    android)
        build_apk ;;
    itch)
        build_itch ;;
    install)
        build_apk
        adb="$ANDROID_HOME/platform-tools/adb"
        "$adb" install -r "$APK"
        "$adb" shell am start -n "$APP_ID/.MainActivity" ;;
    *)
        echo "usage: $0 [desktop|web|android|install|itch|assets]" >&2
        exit 1 ;;
esac

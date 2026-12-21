#!/bin/sh
set -eu
test "$1" = "$WORKER_TARGET"
mkdir -p /tmp/home
cp -R /opt/cargo /tmp/cargo
cp /opt/seed/Cargo.lock Cargo.lock
export HOME=/tmp/home CARGO_HOME=/tmp/cargo CARGO_NET_OFFLINE=true
case "$1" in
 linux) exec cargo build --locked --offline --release --target x86_64-unknown-linux-gnu ;;
 windows) exec cargo build --locked --offline --release --target x86_64-pc-windows-gnu ;;
 android) ;;
 *) exit 2 ;;
esac
export PATH="/sdk/tools:/sdk/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=aarch64-linux-android26-clang
export CC_aarch64_linux_android=aarch64-linux-android26-clang
export AR_aarch64_linux_android=llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export JAVA_TOOL_OPTIONS="-Duser.home=/tmp/home"
id=$(awk -F '"' '/applicationId "/ {print $2}' android/app/build.gradle)
echo "$id" | grep -Eq '^org\.ruistudio\.generated\.[a-z][a-z0-9_]*$'
sed "s/<manifest /<manifest package=\"$id\" /" android/app/src/main/AndroidManifest.xml > /tmp/AndroidManifest.xml
aapt2 link -I /sdk/platform/android.jar --manifest /tmp/AndroidManifest.xml \
  --min-sdk-version 26 --target-sdk-version 34 --version-code 1 --version-name 1.0 -o /tmp/base.apk
cargo build --locked --offline --release --target aarch64-linux-android --lib
mkdir -p /tmp/lib/arm64-v8a android/app/build/outputs/apk/debug
cp target/aarch64-linux-android/release/librui_android_app.so /tmp/lib/arm64-v8a/
(cd /tmp && zip -0 base.apk lib/arm64-v8a/librui_android_app.so)
zipalign -P 16 -f 4 /tmp/base.apk /tmp/aligned.apk
keytool -genkeypair -keystore /tmp/debug.p12 -alias debug -keyalg RSA -keysize 2048 \
  -validity 365 -dname "CN=RUI Debug" -storepass android
out=android/app/build/outputs/apk/debug/app-debug.apk
apksigner sign --ks /tmp/debug.p12 --ks-pass pass:android --out "$out" /tmp/aligned.apk
apksigner verify "$out"

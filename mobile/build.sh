#!/usr/bin/env bash
# Builds the APK for ARM64, x86 and x64, without Android Studio or Gradle:
#
#     ./build.sh                 the three architectures in one file
#     ./build.sh x86_64          a single one, faster, for testing
#
# Settings, as environment variables or in mobile/local.env (never committed):
#   ANDROID_HOME             Android SDK with NDK r30, build-tools 36 and platform 36
#   JAVA_HOME                JDK 21
#   NDK, BUILD_TOOLS, ANDROID_JAR   only if they are not inside ANDROID_HOME
#   KEYSTORE                 signature of the app, created on the first run
#   KEYSTORE_PASSWORD_FILE   text file with its password
#   OUTPUT                   where to put the APK
set -euo pipefail
cd "$(dirname "$0")"
if [ -f local.env ]; then . ./local.env; fi

MIN_SDK=26
TARGET_SDK=36
SDK="${ANDROID_HOME:-}"
NDK="${NDK:-$SDK/ndk/30.0.16248370}"
BUILD_TOOLS="${BUILD_TOOLS:-$SDK/build-tools/36.0.0}"
ANDROID_JAR="${ANDROID_JAR:-$SDK/platforms/android-36/android.jar}"
TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
KEYSTORE="${KEYSTORE:-$HOME/.buckme/buckme.p12}"
KEYSTORE_PASSWORD_FILE="${KEYSTORE_PASSWORD_FILE:-$HOME/.buckme/password.txt}"
EXE=
java_bin="${JAVA_HOME:+$JAVA_HOME/bin}"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
        # the Android tools only understand C:/... paths
        TARGET_DIR="$(cygpath -m "$TARGET_DIR")" KEYSTORE="$(cygpath -m "$KEYSTORE")"
        KEYSTORE_PASSWORD_FILE="$(cygpath -m "$KEYSTORE_PASSWORD_FILE")"
        if [ -n "$java_bin" ]; then java_bin="$(cygpath -u "$java_bin")"; fi
        EXE=.exe
        ;;
esac
OUTPUT="${OUTPUT:-$TARGET_DIR/BuckMe.apk}"
if [ -n "$java_bin" ]; then export PATH="$java_bin:$PATH"; fi
for path in "$NDK" "$BUILD_TOOLS" "$ANDROID_JAR"; do
    [ -e "$path" ] || { echo "not found: $path (see the settings at the top of build.sh)"; exit 1; }
done
LLVM="$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin)"

WORK="$TARGET_DIR/apk"
rm -rf "$WORK"
mkdir -p "$WORK/classes" "$WORK/dex" "$WORK/res" "$WORK/java" "$WORK/assets"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' ../core/Cargo.toml | head -1)"
# Android only installs over the app when this number grows
BUILD_NUMBER="${BUCKME_BUILD:-$(sh ../build-number.sh)}"
export BUCKME_BUILD="$BUILD_NUMBER"

for abi in ${1:-arm64-v8a x86 x86_64}; do
    case $abi in
        arm64-v8a) target=aarch64-linux-android ;;
        x86) target=i686-linux-android ;;
        x86_64) target=x86_64-linux-android ;;
        *) echo "unknown architecture: $abi"; exit 1 ;;
    esac
    echo "== core for $abi"
    name="${target//-/_}"
    upper="$(echo "$name" | tr '[:lower:]' '[:upper:]')"
    export "CC_$name=$LLVM/clang$EXE" "AR_$name=$LLVM/llvm-ar$EXE" "CFLAGS_$name=--target=$target$MIN_SDK"
    export "CARGO_TARGET_${upper}_LINKER=$LLVM/clang$EXE"
    # 16 KB pages: new phones require them
    export "CARGO_TARGET_${upper}_RUSTFLAGS=-Clink-arg=--target=$target$MIN_SDK -Clink-arg=-Wl,-z,max-page-size=16384"
    cargo build --release --lib --target "$target"
    mkdir -p "$WORK/lib/$abi"
    cp "$TARGET_DIR/$target/release/libbuckme.so" "$WORK/lib/$abi/"
done

echo "== screens and window"
"$BUILD_TOOLS/aapt2" compile --dir android/res -o "$WORK/res/res.zip"
cp -r ui "$WORK/assets/ui"
"$BUILD_TOOLS/aapt2" link -o "$WORK/base.apk" -I "$ANDROID_JAR" --manifest android/AndroidManifest.xml --java "$WORK/java" \
    --min-sdk-version $MIN_SDK --target-sdk-version $TARGET_SDK --version-code "$BUILD_NUMBER" --version-name "$VERSION" "$WORK/res/res.zip"
javac -encoding UTF-8 -Xlint:-options -source 11 -target 11 -classpath "$ANDROID_JAR" -d "$WORK/classes" android/java/br/buckme/app/*.java
java -cp "$BUILD_TOOLS/lib/d8.jar" com.android.tools.r8.D8 --release --min-api $MIN_SDK --lib "$ANDROID_JAR" --output "$WORK/dex" "$WORK"/classes/br/buckme/app/*.class
# with jar instead of aapt2: on Windows it writes "ui\\index.html" and Android cannot find it
jar --update --file "$WORK/base.apk" --no-manifest -C "$WORK" assets -C "$WORK/dex" classes.dex
# not compressed: Android loads the core straight from inside the APK
jar --update --file "$WORK/base.apk" --no-manifest --no-compress -C "$WORK" lib
packed="$(jar --list --file "$WORK/base.apk")"
for file in $(cd ui && find . -type f | sed 's|^\./||'); do
    grep -qxF "assets/ui/$file" <<< "$packed" || { echo "missing from the APK: $file"; exit 1; }
done
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$WORK/base.apk" "$WORK/aligned.apk"

if [ ! -f "$KEYSTORE" ]; then
    # never writes over a password that may belong to a lost key
    [ ! -e "$KEYSTORE_PASSWORD_FILE" ] || { echo "there is a password but no key in $KEYSTORE"; exit 1; }
    echo "== creating the signature of the app"
    mkdir -p "$(dirname "$KEYSTORE")" "$(dirname "$KEYSTORE_PASSWORD_FILE")"
    head -c 24 /dev/urandom | base64 | tr -d '/+=\n' > "$KEYSTORE_PASSWORD_FILE"
    keytool -genkeypair -keystore "$KEYSTORE" -storetype PKCS12 -alias buckme -keyalg RSA -keysize 3072 -validity 14600 \
        -dname "CN=BuckMe" -storepass:file "$KEYSTORE_PASSWORD_FILE" 2>/dev/null
    echo "Keep $KEYSTORE and its password safe: without them a new version does not install over the old one."
fi
mkdir -p "$(dirname "$OUTPUT")"
java -jar "$BUILD_TOOLS/lib/apksigner.jar" sign --ks "$KEYSTORE" --ks-pass "file:$KEYSTORE_PASSWORD_FILE" --out "$OUTPUT" "$WORK/aligned.apk"
rm -f "$OUTPUT.idsig"
java -jar "$BUILD_TOOLS/lib/apksigner.jar" verify "$OUTPUT"
"$BUILD_TOOLS/zipalign" -c -P 16 4 "$OUTPUT"
echo "done: $OUTPUT ($(($(wc -c < "$OUTPUT") / 1024 / 1024)) MB, version $VERSION, build $BUILD_NUMBER)"

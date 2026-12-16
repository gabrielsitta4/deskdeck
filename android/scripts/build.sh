#!/bin/sh
set -e
cd "$(dirname "$0")/.."
HOST=${1:?usage: build.sh <pc-address>}
CONFIG=${DESKDECK_CONFIG:-$HOME/.config/deskdeck/deck.toml}
SDK=${ANDROID_SDK:-$HOME/Android/Sdk}
BT=$SDK/build-tools/android-13
JAR=$SDK/platforms/android-13/android.jar
KEY=$HOME/.config/deskdeck/android
VERSION=$(sed -n 's/.*android:versionCode="\([0-9]*\)".*/\1/p' AndroidManifest.xml)
PORT=$(sed -n 's/^port *= *\([0-9]*\).*/\1/p' "$CONFIG")
SECRET=$(sed -n 's/^key *= *"\(.*\)".*/\1/p' "$CONFIG")
[ -n "$PORT" ] && [ -n "$SECRET" ] || { echo "port or key missing in $CONFIG" >&2; exit 1; }
if [ ! -f "$KEY/key.jks" ]; then
    mkdir -p "$KEY"
    head -c 24 /dev/urandom | base64 > "$KEY/storepass"
    chmod 600 "$KEY/storepass"
    keytool -genkeypair -keystore "$KEY/key.jks" -storepass:file "$KEY/storepass" -alias k -keyalg RSA -keysize 2048 -validity 10000 -dname CN=deskdeck >/dev/null
fi
rm -rf build dist
mkdir -p build/gen/com/deskdeck/panel build/classes dist
printf 'package com.deskdeck.panel;\n\nfinal class Panel {\n    static final String URL = "http://%s:%s/?key=%s";\n}\n' "$HOST" "$PORT" "$SECRET" > build/gen/com/deskdeck/panel/Panel.java
"$BT/aapt2" compile --dir res -o build/res.zip
"$BT/aapt2" link -I "$JAR" --manifest AndroidManifest.xml -o build/unsigned.apk --java build/gen build/res.zip
javac -nowarn -source 8 -target 8 -classpath "$JAR" -d build/classes $(find src build/gen -name '*.java')
"$BT/d8" --min-api 28 --lib "$JAR" --output build $(find build/classes -name '*.class')
(cd build && zip -q unsigned.apk classes.dex)
"$BT/zipalign" -f 4 build/unsigned.apk build/aligned.apk
"$BT/apksigner" sign --ks "$KEY/key.jks" --ks-pass "file:$KEY/storepass" --ks-key-alias k --v4-signing-enabled false --out "dist/deskdeck-v$VERSION.apk" build/aligned.apk
ls dist

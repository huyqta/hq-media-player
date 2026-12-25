#!/bin/sh
# Builds "HQ Media Player.app" for Apple Silicon and Intel and zips it into dist/.
# Run from the repository root on macOS.
set -eu

export MACOSX_DEPLOYMENT_TARGET=11.0
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$target"
  cargo build --release --package hq-app --target "$target"
done

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
app="dist/HQ Media Player.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
lipo -create -output "$app/Contents/MacOS/hq-media-player" \
  target/aarch64-apple-darwin/release/hq-media-player \
  target/x86_64-apple-darwin/release/hq-media-player
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
./packaging/macos/tools.sh "$app/Contents/Resources/tools"
# Ad-hoc signature: no developer identity, but Apple Silicon refuses to run
# a bundle without any signature.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
lipo -info "$app/Contents/MacOS/hq-media-player"
# The archive keeps the executable bit, which an artifact upload would lose.
ditto -c -k --keepParent "$app" dist/hq-media-player-macos.zip

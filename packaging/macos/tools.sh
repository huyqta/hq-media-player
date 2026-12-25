#!/bin/sh
# Downloads yt-dlp and a universal Deno into a folder, checking the checksums.
# Run from the repository root on macOS.
set -eu
. packaging/tools.env
folder=$1
mkdir -p "$folder"
work=$(mktemp -d)

release=https://github.com/yt-dlp/yt-dlp/releases/download/$YTDLP_VERSION
curl -sSfL -o "$folder/yt-dlp" "$release/yt-dlp_macos"
echo "$YTDLP_MACOS_SHA256  $folder/yt-dlp" | shasum -a 256 -c -
chmod +x "$folder/yt-dlp"

# Arguments: npm platform name, expected integrity.
fetch_deno() {
  url=https://registry.npmjs.org/@deno/$1/-/$1-$DENO_VERSION.tgz
  curl -sSfL -o "$work/$1.tgz" "$url"
  integrity=sha512-$(openssl dgst -sha512 -binary "$work/$1.tgz" | openssl base64 -A)
  [ "$integrity" = "$2" ] || { echo "Deno checksum is $integrity" >&2; exit 1; }
  mkdir "$work/$1"
  tar -xzf "$work/$1.tgz" -C "$work/$1"
}
fetch_deno darwin-arm64 "$DENO_DARWIN_ARM64"
fetch_deno darwin-x64 "$DENO_DARWIN_X64"
lipo -create -output "$folder/deno" \
  "$work/darwin-arm64/package/deno" "$work/darwin-x64/package/deno"
chmod +x "$folder/deno"
rm -rf "$work"

curl -sSfL -o "$folder/yt-dlp-licenses.txt" \
  "https://raw.githubusercontent.com/yt-dlp/yt-dlp/$YTDLP_VERSION/THIRD_PARTY_LICENSES.txt"
cp packaging/THIRD_PARTY.md "$folder/"

"$folder/yt-dlp" --version
"$folder/deno" --version

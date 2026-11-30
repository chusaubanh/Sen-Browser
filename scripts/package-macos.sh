#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != Darwin ]]; then
  echo 'Build on macOS with the Xcode command-line tools.' >&2
  exit 1
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
version="$(awk -F '"' '/^version[[:space:]]*=/ { print $2; exit }' Cargo.toml)"
build_number="${GITHUB_RUN_NUMBER:-1}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$build_number" =~ ^[0-9]+$ ]]

work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
app="$work/image/Sen Browser.app"
contents="$app/Contents"
executable="$contents/MacOS/SenBrowser"
mkdir -p "$contents/MacOS" "$contents/Resources" dist/macos
cp macos/Info.plist "$contents/Info.plist"
cp macos/start.html assets/sen.svg LICENSE "$contents/Resources/"
plutil -replace CFBundleShortVersionString -string "$version" "$contents/Info.plist"
plutil -replace CFBundleVersion -string "$build_number" "$contents/Info.plist"
plutil -lint "$contents/Info.plist"

sdk="$(xcrun --sdk macosx --show-sdk-path)"
for architecture in arm64 x86_64; do
  xcrun swiftc -sdk "$sdk" -target "$architecture-apple-macos13.0" \
    -swift-version 5 -parse-as-library -O -framework AppKit -framework WebKit \
    macos/main.swift macos/SenBrowser.swift -o "$work/SenBrowser-$architecture"
done
xcrun lipo -create "$work/SenBrowser-arm64" "$work/SenBrowser-x86_64" -output "$executable"
xcrun lipo -verify_arch arm64 x86_64 "$executable"
xcrun otool -L "$executable" | grep -F '/System/Library/Frameworks/WebKit.framework/'
codesign --force --sign - "$app"
codesign --verify --strict --all-architectures "$app"
"$executable" --smoke-test

ln -s /Applications "$work/image/Applications"
name="SenBrowser-macOS-$version-universal"
hdiutil create -ov -format UDZO -volname 'Sen Browser' -srcfolder "$work/image" "dist/macos/$name.dmg"
hdiutil verify "dist/macos/$name.dmg"
( cd dist/macos && shasum -a 256 "$name.dmg" > "$name.dmg.sha256" )

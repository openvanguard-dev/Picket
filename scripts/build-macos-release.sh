#!/usr/bin/env bash
# Builds a universal (Apple Silicon + Intel) Picket release into dist/:
#   Picket_<version>_universal.dmg, picket-<version>-macos-universal.tar.gz, SHA256SUMS
#
# Signing and notarization happen only when these are set (otherwise the build is unsigned):
#   APPLE_SIGNING_IDENTITY   e.g. "Developer ID Application: Your Org (TEAMID)"
#   APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD   base64 .p12 and its password (CI only;
#                            locally the identity must already be in your keychain)
#   APPLE_API_KEY, APPLE_API_ISSUER, APPLE_API_KEY_PATH   App Store Connect API key, for notarization
set -euo pipefail
cd "$(dirname "$0")/.."

# CI passes missing secrets as empty strings; drop them so Tauri doesn't try to sign.
for v in APPLE_SIGNING_IDENTITY APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH; do
  [[ -n "${!v:-}" ]] || unset "$v"
done

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
APP_DIR=apps/picket-app
BIN_DIR=$APP_DIR/src-tauri/binaries
DIST=dist
rm -rf "$DIST" && mkdir -p "$DIST" "$BIN_DIR"

echo "==> picket CLI $VERSION (universal)"
for t in "${TARGETS[@]}"; do
  rustup target add "$t" >/dev/null
  cargo build --release --locked -p picket --target "$t"
done
lipo -create -output "$BIN_DIR/picket-universal-apple-darwin" \
  "target/aarch64-apple-darwin/release/picket" "target/x86_64-apple-darwin/release/picket"
# Tauri builds each architecture separately and looks for a sidecar per target triple.
for t in "${TARGETS[@]}"; do cp "target/$t/release/picket" "$BIN_DIR/picket-$t"; done

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "==> signing the CLI"
  for f in "$BIN_DIR"/picket-*; do
    codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$f"
  done
fi

echo "==> Picket.app (universal, CLI bundled)"
(cd "$APP_DIR" && pnpm install --frozen-lockfile && pnpm tauri build \
  --target universal-apple-darwin --config src-tauri/tauri.release.conf.json --bundles app)

echo "==> disk image"
# Plain hdiutil instead of Tauri's Finder-scripted DMG: no Automation permission needed.
APP=target/universal-apple-darwin/release/bundle/macos/Picket.app
DMG="$DIST/Picket_${VERSION}_universal.dmg"
DMG_STAGE=$(mktemp -d)
cp -R "$APP" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"
hdiutil create -volname "Picket $VERSION" -srcfolder "$DMG_STAGE" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
rm -rf "$DMG_STAGE"
if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$DMG"
  if [[ -n "${APPLE_API_KEY:-}" ]]; then
    echo "==> notarizing the disk image"
    xcrun notarytool submit "$DMG" --key "$APPLE_API_KEY_PATH" \
      --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
    xcrun stapler staple "$DMG"
  fi
fi

echo "==> standalone CLI tarball"
STAGE=$(mktemp -d)
cp "$BIN_DIR/picket-universal-apple-darwin" "$STAGE/picket"
cp LICENSE "$STAGE/"
if [[ -n "${APPLE_SIGNING_IDENTITY:-}" && -n "${APPLE_API_KEY:-}" ]]; then
  echo "==> notarizing the CLI"
  (cd "$STAGE" && ditto -c -k picket picket.zip)
  xcrun notarytool submit "$STAGE/picket.zip" --key "$APPLE_API_KEY_PATH" \
    --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
  rm "$STAGE/picket.zip"
fi
tar -C "$STAGE" -czf "$DIST/picket-$VERSION-macos-universal.tar.gz" picket LICENSE
rm -rf "$STAGE"

(cd "$DIST" && shasum -a 256 * > SHA256SUMS)
echo "==> done"; ls -lh "$DIST"

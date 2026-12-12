#!/usr/bin/env bash
set -euo pipefail

app="$1"
version="$2"
out="$3"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
entitlements="$root/desktop/Entitlements.plist"
name="Speechify-$version-mac-arm64"
mkdir -p "$out"

if [ -n "${MACOS_CERTIFICATE_P12:-}" ]; then
  work="$(mktemp -d)"
  keychain="$work/signing.keychain-db"
  keychain_password="$(openssl rand -hex 16)"
  searched=()
  while IFS= read -r line; do
    line="${line#"${line%%[![:space:]]*}"}"
    line="${line#\"}"
    line="${line%\"}"
    if [ -n "$line" ]; then searched+=("$line"); fi
  done < <(security list-keychains -d user)
  cleanup() {
    security list-keychains -d user -s ${searched[@]+"${searched[@]}"}
    security delete-keychain "$keychain" 2>/dev/null || true
    rm -rf "$work"
  }
  trap cleanup EXIT
  printf '%s' "$MACOS_CERTIFICATE_P12" | base64 --decode > "$work/signing.p12"
  security create-keychain -p "$keychain_password" "$keychain"
  security set-keychain-settings "$keychain"
  security unlock-keychain -p "$keychain_password" "$keychain"
  security import "$work/signing.p12" -k "$keychain" -f pkcs12 -P "${MACOS_CERTIFICATE_PASSWORD:-}" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
  # codesign finds the private key only in keychains on the search list, even with --keychain.
  security list-keychains -d user -s "$keychain" ${searched[@]+"${searched[@]}"}
  # Self-signed, so not "valid" to the system: list all identities, not just -v.
  identity="$(security find-identity -p codesigning "$keychain" | awk '/^ *1\)/ { print $2; exit }')"
  if [ -z "$identity" ]; then
    echo "MACOS_CERTIFICATE_P12 holds no code signing identity." >&2
    exit 1
  fi
  codesign --force --deep --sign "$identity" --keychain "$keychain" --entitlements "$entitlements" "$app"
  requirement="$(codesign -d -r- "$app" 2>&1)"
  case "$requirement" in
    *"certificate root = H"*) ;;
    *)
      echo "Unexpected designated requirement: $requirement" >&2
      exit 1
      ;;
  esac
elif [ "${REQUIRE_SIGNING:-}" = 1 ]; then
  echo "MACOS_CERTIFICATE_P12 is not set. A release signed ad hoc would make every user allow Accessibility again." >&2
  exit 1
else
  echo "::warning::No signing certificate: signing ad hoc. Accessibility access will not survive updating to this build."
  codesign --force --deep --sign - --entitlements "$entitlements" "$app"
fi
codesign --verify --deep --strict --verbose=2 "$app"
codesign -d -r- "$app" 2>&1 | tail -n 1

stage="$(mktemp -d)"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -volname Speechify -srcfolder "$stage" -ov -format UDZO "$out/$name.dmg"
rm -rf "$stage"

if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  COPYFILE_DISABLE=1 tar -czf "$out/$name.app.tar.gz" -C "$(dirname "$app")" "$(basename "$app")"
  (cd "$root" && npx tauri signer sign "$out/$name.app.tar.gz" >/dev/null)
  test -s "$out/$name.app.tar.gz.sig"
elif [ "${REQUIRE_SIGNING:-}" = 1 ]; then
  echo "TAURI_SIGNING_PRIVATE_KEY is not set, so this release could not be installed as an update." >&2
  exit 1
fi
ls -l "$out"

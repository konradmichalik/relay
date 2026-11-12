#!/bin/sh
# Builds the relay CLI and puts it where `bundle.externalBin` in app/src-tauri/tauri.conf.json
# expects it, so the app bundle carries it as Contents/MacOS/relay-cli for "Install command line
# tool" (concept §14). `npm run tauri -- build` runs this as its beforeBundleCommand and passes the
# target triple and profile; by hand it builds a release CLI for the host.
#
#   scripts/bundle-cli.sh                                   # host, release
#   TAURI_ENV_TARGET_TRIPLE=universal-apple-darwin scripts/bundle-cli.sh
set -eu

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
host=$(rustc -vV | sed -n 's/^host: //p')
triple=${TAURI_ENV_TARGET_TRIPLE:-$host}
target_dir=${CARGO_TARGET_DIR:-$root/target}
profile=release
if [ "${TAURI_ENV_DEBUG:-false}" = true ]; then
  profile=debug
fi
out="$root/target/sidecar/relay-cli-$triple"

# Prints the path of the relay binary built for $1.
build() {
  for_triple=$1
  set -- --locked --package relay-cli --manifest-path "$root/Cargo.toml"
  if [ "$profile" = release ]; then
    set -- "$@" --release
  fi
  if [ "$for_triple" = "$host" ]; then
    cargo build "$@" >&2
    echo "$target_dir/$profile/relay"
  else
    cargo build "$@" --target "$for_triple" >&2
    echo "$target_dir/$for_triple/$profile/relay"
  fi
}

mkdir -p "$(dirname -- "$out")"
if [ "$triple" = universal-apple-darwin ]; then
  arm=$(build aarch64-apple-darwin)
  intel=$(build x86_64-apple-darwin)
  lipo -create -output "$out.tmp" "$arm" "$intel"
else
  cp "$(build "$triple")" "$out.tmp"
fi
chmod 755 "$out.tmp"
mv -f "$out.tmp" "$out"
echo "bundle-cli: $out" >&2

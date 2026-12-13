#!/bin/sh
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET="$ROOT/src-tauri/gen/android/app/src/main"

if [ ! -d "$TARGET" ]; then
  echo "Android project not initialized; skipping brand assets."
  exit 0
fi

ICON_SOURCE="$ROOT/src-tauri/icons/android"
if [ -d "$ICON_SOURCE" ]; then
  cp -R "$ICON_SOURCE"/. "$TARGET/res/"
fi

mkdir -p "$TARGET/java/app/funddesk/mobile"
cp "$ROOT/scripts/android/MainActivity.kt" "$TARGET/java/app/funddesk/mobile/MainActivity.kt"

echo "FundDesk Android shell assets synced."

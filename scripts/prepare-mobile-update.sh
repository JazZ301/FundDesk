#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DIST="$ROOT/dist"
OUT="$ROOT/release/mobile-update/android"
BASE_URL="https://fund.52310.cn/mobile-update/android"
MIN_BINARY_VERSION=$(node -p "require('$ROOT/src-tauri/tauri.android.conf.json').version")
VERSION=""
SEQUENCE=""
NOTES="Android 界面资源更新。"
BUILD=0

usage() {
  cat <<'EOF'
Usage: scripts/prepare-mobile-update.sh --version 1.1.1 --sequence 1 [options]

Options:
  --version VERSION          Display version embedded in the OTA manifest
  --sequence NUMBER          Monotonic update sequence; must increase on every publish
  --min-binary-version VER   Minimum Android shell version, default: tauri.android.conf.json
  --dist DIR                 Frontend build directory, default: dist
  --out DIR                  Output directory, default: release/mobile-update/android
  --base-url URL             Public directory containing latest.json and the bundle
  --notes TEXT               Release notes shown in the app
  --notes-file FILE          Read release notes from a UTF-8 file
  --build                    Run `pnpm build:mobile` before packaging
  -h, --help                 Show this help

Signing:
  Set TAURI_SIGNING_PRIVATE_KEY to the minisign private-key content, or
  set TAURI_SIGNING_PRIVATE_KEY_PATH (default: ~/.tauri/funddesk.key).
  Optional password: TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:-}"; shift 2 ;;
    --sequence) SEQUENCE="${2:-}"; shift 2 ;;
    --min-binary-version) MIN_BINARY_VERSION="${2:-}"; shift 2 ;;
    --dist) DIST="${2:-}"; shift 2 ;;
    --out) OUT="${2:-}"; shift 2 ;;
    --base-url) BASE_URL="${2:-}"; shift 2 ;;
    --notes) NOTES="${2:-}"; shift 2 ;;
    --notes-file) NOTES=$(cat "${2:-}"); shift 2 ;;
    --build) BUILD=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [ -z "$VERSION" ] || [ -z "$SEQUENCE" ]; then
  echo "Both --version and --sequence are required." >&2
  usage >&2
  exit 2
fi
case "$SEQUENCE" in
  ''|*[!0-9]*) echo "--sequence must be a positive integer." >&2; exit 2 ;;
esac
if [ "$SEQUENCE" -le 0 ]; then
  echo "--sequence must be a positive integer." >&2
  exit 2
fi

if [ "$BUILD" -eq 1 ]; then
  (cd "$ROOT" && pnpm build:mobile)
fi
if [ ! -s "$DIST/index.html" ]; then
  echo "Missing $DIST/index.html; build the mobile frontend first or pass --build." >&2
  exit 1
fi

mkdir -p "$OUT"
BUNDLE_NAME="FundDesk-mobile-$VERSION.tar.gz"
BUNDLE="$OUT/$BUNDLE_NAME"
tar -czf "$BUNDLE" -C "$DIST" .

if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  (cd "$ROOT" && pnpm tauri signer sign -p "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" "$BUNDLE")
else
  KEY="${TAURI_SIGNING_PRIVATE_KEY_PATH:-$HOME/.tauri/funddesk.key}"
  if [ ! -f "$KEY" ]; then
    echo "Missing signing key: $KEY" >&2
    echo "Set TAURI_SIGNING_PRIVATE_KEY or TAURI_SIGNING_PRIVATE_KEY_PATH." >&2
    exit 1
  fi
  (cd "$ROOT" && \
    TAURI_SIGNING_PRIVATE_KEY_PATH="$KEY" \
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" \
    pnpm tauri signer sign "$BUNDLE")
fi
if [ ! -s "$BUNDLE.sig" ]; then
  echo "Signing did not produce $BUNDLE.sig" >&2
  exit 1
fi

SIGNATURE=$(cat "$BUNDLE.sig")
BASE_URL=${BASE_URL%/}
URL="$BASE_URL/$BUNDLE_NAME"
if [ "$(uname -s)" = "Darwin" ]; then
  SIZE=$(stat -f%z "$BUNDLE")
else
  SIZE=$(stat -c%s "$BUNDLE")
fi
PUB_DATE=$(date -u +"%Y-%m-%dT%H:%M:%SZ")
MANIFEST="$OUT/latest.json"

jq -n \
  --arg version "$VERSION" \
  --argjson sequence "$SEQUENCE" \
  --arg url "$URL" \
  --arg signature "$SIGNATURE" \
  --arg min_binary_version "$MIN_BINARY_VERSION" \
  --arg notes "$NOTES" \
  --arg pub_date "$PUB_DATE" \
  --argjson bundle_size "$SIZE" \
  '{
    version: $version,
    sequence: $sequence,
    url: $url,
    signature: $signature,
    min_binary_version: $min_binary_version,
    notes: $notes,
    pub_date: $pub_date,
    mandatory: false,
    bundle_size: $bundle_size
  }' > "$MANIFEST"

if command -v sha256sum >/dev/null 2>&1; then
  (cd "$OUT" && sha256sum "$BUNDLE_NAME" > SHA256SUMS.txt)
else
  (cd "$OUT" && shasum -a 256 "$BUNDLE_NAME" > SHA256SUMS.txt)
fi

echo "Bundle:          $BUNDLE"
echo "Signature:       $BUNDLE.sig"
echo "Manifest:        $MANIFEST"
echo "Bundle size:     $SIZE bytes"
echo "Public URL:      $URL"
echo
echo "Upload latest.json, $BUNDLE_NAME and $BUNDLE_NAME.sig to: $BASE_URL"

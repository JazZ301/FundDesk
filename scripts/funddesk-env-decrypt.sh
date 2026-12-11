#!/bin/sh
set -e

if [ -z "$1" ]; then
  echo "usage: $0 funddesk-env-YYYY-MM-DD.bundle [output.tar.gz]" >&2
  exit 1
fi

BUNDLE=$1
OUT=${2:-funddesk-env-restored.tar.gz}
KEY=${FUNDDESK_ENV_KEY:-$HOME/.funddesk-backup/private.pem}
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

if [ ! -f "$KEY" ]; then
  echo "private key not found: $KEY" >&2
  exit 2
fi

tar xf "$BUNDLE" -C "$TMP"
openssl pkeyutl -decrypt -inkey "$KEY" -in "$TMP/key.enc" -out "$TMP/key.hex" \
  -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256
openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 -pass file:"$TMP/key.hex" \
  -in "$TMP/env.tar.gz.enc" -out "$OUT"

echo "restored: $OUT"
tar tzf "$OUT"
echo "restore to server root: sudo tar xzf $OUT -C /"

#!/bin/sh
set -e
umask 077

STAMP=$(date +%Y-%m-%d)
DEST=/www/backup/funddesk
PUB=/etc/funddesk/env-backup-public.pem

if [ ! -f "$PUB" ]; then
  echo "missing public key: $PUB"
  exit 2
fi

mkdir -p "$DEST"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

{
  find /www/wwwroot -maxdepth 6 \
    \( -name node_modules -o -name vendor -o -name .git -o -name dist -o -name target \) -prune -o \
    -type f \( -name '.env' -o -name '*.env' \) -print
  echo /www/wwwroot/fund.52310.cn/secrets.env
  echo /www/wwwroot/fund.52310.cn/token.txt
  echo /etc/funddesk/mail.env
  echo /etc/funddesk/alert.env
  echo /etc/funddesk/db.cnf
} | sort -u | while IFS= read -r file; do
  if [ -f "$file" ]; then
    printf '%s\n' "$file"
  fi
done > "$TMP/files.txt"

if [ ! -s "$TMP/files.txt" ]; then
  echo "no env files found"
  exit 3
fi

while IFS= read -r file; do
  printf '%s\t%s\t%s\t%s\n' \
    "$file" \
    "$(stat -c '%s' "$file")" \
    "$(stat -c '%a' "$file")" \
    "$(sha256sum "$file" | cut -d' ' -f1)"
done < "$TMP/files.txt" > "$TMP/MANIFEST.txt"

sed 's#^/##' "$TMP/files.txt" > "$TMP/relfiles.txt"
tar cf "$TMP/env.tar" -C / -T "$TMP/relfiles.txt"
tar rf "$TMP/env.tar" -C "$TMP" MANIFEST.txt
gzip -9 "$TMP/env.tar"

openssl rand -hex 32 > "$TMP/key.hex"
openssl pkeyutl -encrypt -pubin -inkey "$PUB" \
  -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256 \
  -in "$TMP/key.hex" -out "$TMP/key.enc"
openssl enc -aes-256-cbc -pbkdf2 -iter 200000 -salt \
  -in "$TMP/env.tar.gz" -out "$TMP/env.tar.gz.enc" -pass file:"$TMP/key.hex"

cat > "$TMP/README.txt" <<EOF
FundDesk ENV backup $STAMP

This bundle contains encrypted environment and credential files:
- key.enc          AES key encrypted with the FundDesk backup public key
- env.tar.gz.enc   AES-256-CBC encrypted tar.gz of env files
- MANIFEST.txt is inside env.tar.gz

Decrypt on the trusted machine that holds the private key:
  sh funddesk-env-decrypt.sh funddesk-env-$STAMP.bundle

Public key SHA-256:
$(openssl pkey -pubin -in "$PUB" -outform DER | sha256sum | cut -d' ' -f1)
EOF

tar cf "$DEST/funddesk-env-$STAMP.bundle" -C "$TMP" README.txt key.enc env.tar.gz.enc
chmod 600 "$DEST/funddesk-env-$STAMP.bundle"
find "$DEST" -name "funddesk-env-*.bundle" -mtime +30 -delete

echo "env backup: $DEST/funddesk-env-$STAMP.bundle"
wc -l < "$TMP/files.txt" | xargs printf 'env files: %s\n'
du -h "$DEST/funddesk-env-$STAMP.bundle" | cut -f1 | xargs printf 'bundle: %s\n'

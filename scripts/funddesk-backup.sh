#!/bin/sh
set -e
BASE=/www/wwwroot/fund.52310.cn
DEST=/www/backup/funddesk
mkdir -p "$DEST"
STAMP=$(date +%Y-%m-%d)
cd "$BASE"
FILES="data/board.json data/board.backup.json"
[ -d data/restore-points ] && FILES="$FILES data/restore-points"
tar czf "$DEST/funddesk-$STAMP.tgz" $FILES
mysqldump --defaults-extra-file=/etc/funddesk/db.cnf --single-transaction --quick --no-tablespaces funddesk | gzip > "$DEST/funddesk-db-$STAMP.sql.gz"
# 本地保留最近 30 天；更旧的备份在每日备份时清理。
find "$DEST" -name "funddesk-*.tgz" -mtime +30 -delete
find "$DEST" -name "funddesk-db-*.sql.gz" -mtime +30 -delete
find "$DEST" -name "funddesk-env-*.bundle" -mtime +30 -delete

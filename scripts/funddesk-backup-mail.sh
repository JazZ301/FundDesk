#!/bin/sh
set -e
STAMP=$(date +%Y-%m-%d)
BASE=/www/wwwroot/fund.52310.cn
DUMP=/www/backup/funddesk/funddesk-db-$STAMP.sql.gz
if [ ! -f "$DUMP" ]; then
  "$BASE/backup.sh"
fi
/usr/local/bin/funddesk-env-backup.sh || echo "ENV backup failed, continuing without it" >&2
exec python3 /usr/local/bin/funddesk-backup-mail.py

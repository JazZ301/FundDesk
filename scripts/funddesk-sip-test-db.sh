#!/bin/sh
set -eu

LABEL="com.funddesk.sip-mariadb"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
ENV_FILE="$HOME/.config/funddesk/sip-test.env"
SOCKET="/tmp/funddesk-sip.sock"
MYSQL_BIN="/opt/homebrew/bin/mariadb"
MYSQLADMIN_BIN="/opt/homebrew/bin/mariadb-admin"

domain="gui/$(id -u)"

load_env() {
  if [ ! -f "$ENV_FILE" ]; then
    echo "Missing $ENV_FILE" >&2
    exit 1
  fi
  set -a
  # shellcheck disable=SC1090
  . "$ENV_FILE"
  set +a
}

status() {
  if launchctl print "$domain/$LABEL" >/dev/null 2>&1; then
    echo "launchd: loaded"
  else
    echo "launchd: stopped"
  fi
  if [ -S "$SOCKET" ]; then
    load_env
    MYSQL_PWD="$FUNDDESK_SIP_TEST_PASSWORD" "$MYSQLADMIN_BIN" \
      -h "$FUNDDESK_SIP_TEST_HOST" -P "$FUNDDESK_SIP_TEST_PORT" \
      -u "$FUNDDESK_SIP_TEST_USER" ping
  fi
}

start() {
  launchctl print "$domain/$LABEL" >/dev/null 2>&1 && return 0
  launchctl bootstrap "$domain" "$PLIST"
  i=0
  while [ "$i" -lt 30 ]; do
    [ -S "$SOCKET" ] && return 0
    sleep 0.5
    i=$((i + 1))
  done
  echo "MariaDB socket did not appear." >&2
  exit 1
}

stop() {
  launchctl bootout "$domain/$LABEL"
}

connect() {
  load_env
  MYSQL_PWD="$FUNDDESK_SIP_TEST_PASSWORD" "$MYSQL_BIN" \
    -h "$FUNDDESK_SIP_TEST_HOST" -P "$FUNDDESK_SIP_TEST_PORT" \
    -u "$FUNDDESK_SIP_TEST_USER" "$FUNDDESK_SIP_TEST_DB" "$@"
}

case "${1:-status}" in
  start) start ;;
  stop) stop ;;
  status) status ;;
  connect) shift; connect "$@" ;;
  *)
    echo "Usage: $0 {start|stop|status|connect [mysql args...]}" >&2
    exit 2
    ;;
esac

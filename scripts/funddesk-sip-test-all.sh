#!/bin/sh
# 一键跑完定投相关测试：默认单测 + 需要本机测试库的数据库集成测试。
#
# 默认 `cargo test` 会跳过带 #[ignore] 的数据库集成测试（需要 MariaDB 测试库
# funddesk_sip_test），历史上因此出现过"单测全绿但集成链路没跑"的情况。
# 本脚本只连本机测试库，绝不连正式库。
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

ENV_FILE="$HOME/.config/funddesk/sip-test.env"
if [ ! -f "$ENV_FILE" ]; then
  echo "缺少 $ENV_FILE，无法连接本机测试库。" >&2
  exit 1
fi
set -a
# shellcheck disable=SC1090
. "$ENV_FILE"
set +a

if [ "${FUNDDESK_SIP_TEST_DB:-}" != "funddesk_sip_test" ]; then
  echo "测试库名必须是 funddesk_sip_test，当前为 ${FUNDDESK_SIP_TEST_DB:-<空>}。" >&2
  exit 1
fi

FUNDDESK_SIP_TEST_MYSQL_URL="mysql://${FUNDDESK_SIP_TEST_USER}:${FUNDDESK_SIP_TEST_PASSWORD}@${FUNDDESK_SIP_TEST_HOST}:${FUNDDESK_SIP_TEST_PORT}/${FUNDDESK_SIP_TEST_DB}"
export FUNDDESK_SIP_TEST_MYSQL_URL

echo "== 1/3 工作区单测（不含 #[ignore]）=="
cargo test --workspace --locked

echo "== 2/3 桌面端单测 =="
(cd src-tauri && cargo test --locked)

echo "== 3/3 定投数据库集成测试（#[ignore]，单线程）=="
cargo test -p funddesk-webserve --locked -- --ignored --test-threads=1

echo "全部通过。"

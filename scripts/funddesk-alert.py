#!/usr/bin/env python3
"""FundDesk 服务器告警：CPU、内存、磁盘、服务、5xx、MySQL、Redis、OOM、备份。"""

import glob
import json
import os
import re
import shutil
import subprocess
import time
import urllib.request
from datetime import datetime, timedelta

STATE = "/var/lib/funddesk-alert/state.json"
ENV = "/etc/funddesk/alert.env"
ACCESS_LOG = "/www/wwwlogs/fund.52310.cn.log"
HEALTH_URL = "http://127.0.0.1:8788/healthz"
BOARD_URL = "https://fund.52310.cn/"

CPU_THRESHOLD = 60.0
CPU_RECOVER = 40.0
MEM_THRESHOLD = 88.0
MEM_RECOVER = 80.0
DISK_THRESHOLD = 85.0
SUSTAIN = 3
COOLDOWN = 1800
DISK_COOLDOWN = 6 * 3600
HTTP_5XX_THRESHOLD = 10
BACKUP_DIR = "/www/backup/funddesk"


def load_env():
    values = {}
    if os.path.exists(ENV):
        for line in open(ENV, encoding="utf-8"):
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                key, value = line.split("=", 1)
                values[key.strip()] = value.strip()
    return values


WEBHOOK = load_env().get("FEISHU_WEBHOOK", os.environ.get("FEISHU_WEBHOOK", ""))


def read_state():
    try:
        return json.load(open(STATE, encoding="utf-8"))
    except Exception:
        return {}


def save_state(state):
    os.makedirs(os.path.dirname(STATE), exist_ok=True)
    temp = STATE + ".tmp"
    with open(temp, "w", encoding="utf-8") as handle:
        json.dump(state, handle)
    os.replace(temp, STATE)


def cpu_sample():
    fields = open("/proc/stat").readline().split()[1:]
    values = [int(value) for value in fields]
    total = sum(values)
    idle = values[3] + (values[4] if len(values) > 4 else 0)
    return total, idle


def memory():
    info = {}
    for line in open("/proc/meminfo"):
        key, value = line.split(":", 1)
        info[key] = int(value.strip().split()[0])
    total = info.get("MemTotal", 0) // 1024
    available = info.get("MemAvailable", 0) // 1024
    return total, available


def disk_used_percent():
    usage = shutil.disk_usage("/")
    return 100.0 * usage.used / usage.total, usage


def service_active():
    try:
        result = subprocess.run(
            ["systemctl", "is-active", "funddesk-web"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            universal_newlines=True,
            timeout=5,
        )
        active = result.stdout.strip() == "active"
    except Exception:
        active = False
    health = False
    try:
        with urllib.request.urlopen(HEALTH_URL, timeout=3) as response:
            body = response.read().decode("utf-8", "replace")
            health = response.status == 200 and '"ok":true' in body.replace(" ", "")
    except Exception:
        health = False
    return active, health


def command_ok(args, timeout=5):
    try:
        result = subprocess.run(
            args,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            universal_newlines=True,
            timeout=timeout,
        )
        return result.returncode == 0
    except Exception:
        return False


def oom_kills(seconds=300):
    try:
        output = subprocess.check_output(
            ["dmesg", "-T"], stderr=subprocess.DEVNULL, timeout=5
        ).decode("utf-8", "replace")
    except Exception:
        return 0, ""
    cutoff = datetime.now() - timedelta(seconds=seconds)
    count = 0
    last = ""
    pattern = re.compile(r"^\[(\w{3} \w{3}\s+\d+ \d{2}:\d{2}:\d{2} \d{4})\]")
    for line in output.splitlines():
        if "Out of memory: Killed process" not in line:
            continue
        match = pattern.match(line)
        if not match:
            continue
        try:
            stamp = datetime.strptime(match.group(1), "%a %b %d %H:%M:%S %Y")
        except ValueError:
            continue
        if stamp >= cutoff:
            count += 1
            last = line
    return count, last


def count_5xx():
    if not os.path.exists(ACCESS_LOG):
        return 0
    cutoff = datetime.now() - timedelta(seconds=60)
    count = 0
    try:
        result = subprocess.run(
            ["tail", "-n", "4000", ACCESS_LOG],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            universal_newlines=True,
            timeout=5,
        )
    except Exception:
        return 0
    pattern = re.compile(
        r"\[(\d{2}/\w{3}/\d{4}:\d{2}:\d{2}:\d{2})[^\]]*\] \"[^\"]*\" (\d{3}) "
    )
    for line in result.stdout.splitlines():
        match = pattern.search(line)
        if not match:
            continue
        try:
            stamp = datetime.strptime(match.group(1), "%d/%b/%Y:%H:%M:%S")
        except ValueError:
            continue
        if stamp >= cutoff and int(match.group(2)) >= 500:
            count += 1
    return count


def backup_age_hours():
    files = glob.glob(os.path.join(BACKUP_DIR, "funddesk-db-*.sql.gz"))
    if not files:
        return None
    newest = max(os.path.getmtime(path) for path in files)
    return (time.time() - newest) / 3600.0


def send_card(title, template, lines, note=None, button=True):
    if not WEBHOOK:
        print("missing FEISHU_WEBHOOK")
        return False
    elements = [
        {"tag": "div", "text": {"tag": "lark_md", "content": "\n".join(lines)}}
    ]
    if button:
        elements.append(
            {
                "tag": "action",
                "actions": [
                    {
                        "tag": "button",
                        "text": {"tag": "plain_text", "content": "打开基金看板"},
                        "url": BOARD_URL,
                        "type": "danger" if template in ("red", "orange") else "primary",
                    }
                ],
            }
        )
    if note:
        elements.append(
            {"tag": "note", "elements": [{"tag": "plain_text", "content": note}]}
        )
    card = {
        "config": {"wide_screen_mode": True},
        "header": {
            "template": template,
            "title": {"tag": "plain_text", "content": title},
        },
        "elements": elements,
    }
    payload = json.dumps(
        {"msg_type": "interactive", "card": card}, ensure_ascii=False
    ).encode("utf-8")
    request = urllib.request.Request(
        WEBHOOK, data=payload, headers={"Content-Type": "application/json"}
    )
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            body = response.read().decode("utf-8", "replace")
            print(body)
            return response.status == 200
    except Exception as error:
        print("send failed: %s" % error)
        return False


def alert_once(state, key, title, template, lines, cooldown=COOLDOWN, note=None):
    now = time.time()
    if now - state.get("last_" + key, 0) < cooldown:
        return
    if send_card(title, template, lines, note):
        state["last_" + key] = now
        state["alerted_" + key] = True


def recover_once(state, key, title, lines, note=None):
    if not state.get("alerted_" + key):
        return
    if send_card(title, "green", lines, note):
        state["alerted_" + key] = False


def now_text():
    return time.strftime("%Y-%m-%d %H:%M:%S")


def main():
    total, idle = cpu_sample()
    total_memory, available = memory()
    load1 = os.getloadavg()[0]
    cores = os.cpu_count() or 1
    now = time.time()
    host = os.uname().nodename
    memory_used = 100.0 * (total_memory - available) / total_memory if total_memory else 0
    disk_percent, disk = disk_used_percent()
    active, health = service_active()
    errors_5xx = count_5xx()
    db_ok = command_ok(
        ["mysqladmin", "--defaults-extra-file=/etc/funddesk/db.cnf", "ping"]
    )
    redis_ok = command_ok(["redis-cli", "ping"])
    oom_count, oom_last = oom_kills()
    backup_age = backup_age_hours()
    backup_text = (
        ("%.1f 小时前" % backup_age) if backup_age is not None else "不存在"
    )

    if "--test" in os.sys.argv:
        lines = [
            "**状态**：✅ Webhook 已连通",
            "**主机**：%s" % host,
            "**CPU 负载**：%.2f / %d 核" % (load1, cores),
            "**内存**：%d/%d MB（%.1f%%）"
            % (total_memory - available, total_memory, memory_used),
            "**磁盘**：%.1f%%" % disk_percent,
            "**服务**：%s，健康检查 %s"
            % ("active" if active else "inactive", "ok" if health else "failed"),
            "**最近 60 秒 5xx**：%d 次" % errors_5xx,
            "**MySQL / Redis**：%s / %s"
            % ("ok" if db_ok else "failed", "ok" if redis_ok else "failed"),
            "**最近 OOM**：%d 次" % oom_count,
            "**最近备份**：%s" % backup_text,
        ]
        ok = send_card(
            "🔵 FundDesk 通知测试",
            "blue",
            lines,
            note="卡片配色：🔴 红色=紧急，🟠 橙色=警告，🟢 绿色=恢复，🔵 蓝色=常规。",
        )
        raise SystemExit(0 if ok else 1)

    if "--test-style" in os.sys.argv:
        samples = [
            (
                "🔴 FundDesk 紧急告警 · 样式测试",
                "red",
                [
                    "**示例指标**：CPU 使用率 96.4%",
                    "**主机**：%s" % host,
                    "**时间**：%s" % now_text(),
                ],
                "红色用于：CPU/内存/OOM/服务/MySQL 等紧急故障。",
            ),
            (
                "🟠 FundDesk 警告 · 样式测试",
                "orange",
                [
                    "**示例指标**：根分区已用 88.2%",
                    "**主机**：%s" % host,
                    "**时间**：%s" % now_text(),
                ],
                "橙色用于：磁盘、5xx、Redis、备份超时等需要关注的警告。",
            ),
            (
                "🟢 FundDesk 已恢复 · 样式测试",
                "green",
                [
                    "**示例指标**：CPU 已降至 23.1%",
                    "**主机**：%s" % host,
                    "**时间**：%s" % now_text(),
                ],
                "绿色用于：指标回到正常范围、服务恢复。",
            ),
            (
                "🔵 FundDesk 日常通知 · 样式测试",
                "blue",
                [
                    "**示例消息**：每日备份已发送",
                    "**主机**：%s" % host,
                    "**时间**：%s" % now_text(),
                ],
                "蓝色用于：测试、日常信息类通知。",
            ),
        ]
        ok = True
        for title, template, lines, note in samples:
            ok = send_card(title, template, lines, note) and ok
            time.sleep(0.4)
        raise SystemExit(0 if ok else 1)

    state = read_state()
    previous = state.get("cpu")
    if not previous:
        state["cpu"] = [total, idle, now]
        save_state(state)
        return

    delta_total = total - previous[0]
    delta_idle = idle - previous[1]
    busy = 0.0 if delta_total <= 0 else 100.0 * (1.0 - float(delta_idle) / float(delta_total))
    state["cpu"] = [total, idle, now]

    cpu_high = state.get("cpu_high", 0) + 1 if busy > CPU_THRESHOLD else 0
    state["cpu_high"] = cpu_high
    if cpu_high >= SUSTAIN:
        alert_once(
            state,
            "cpu",
            "🔴 FundDesk 紧急告警 · CPU 持续偏高",
            "red",
            [
                "**主机**：%s" % host,
                "**CPU 使用率**：%.1f%%（连续 %d 分钟 > %.0f%%）"
                % (busy, cpu_high, CPU_THRESHOLD),
                "**1 分钟负载**：%.2f / %d 核" % (load1, cores),
                "**内存**：%d/%d MB（%.1f%%）"
                % (total_memory - available, total_memory, memory_used),
                "**时间**：%s" % now_text(),
            ],
            note="阈值 60%，连续 3 分钟；30 分钟内不重复提醒。",
        )
    elif busy < CPU_RECOVER:
        recover_once(
            state,
            "cpu",
            "🟢 FundDesk 已恢复 · CPU 回落",
            [
                "**主机**：%s" % host,
                "**CPU 使用率**：%.1f%%" % busy,
                "**1 分钟负载**：%.2f / %d 核" % (load1, cores),
                "**时间**：%s" % now_text(),
            ],
            note="CPU 已低于 40%。",
        )

    mem_high = state.get("mem_high", 0) + 1 if memory_used > MEM_THRESHOLD else 0
    state["mem_high"] = mem_high
    if mem_high >= SUSTAIN:
        alert_once(
            state,
            "mem",
            "🔴 FundDesk 紧急告警 · 内存不足",
            "red",
            [
                "**主机**：%s" % host,
                "**内存已用**：%.1f%%（%d/%d MB，可用 %d MB）"
                % (memory_used, total_memory - available, total_memory, available),
                "**连续超过阈值**：%d 分钟（阈值 %.0f%%）"
                % (mem_high, MEM_THRESHOLD),
                "**时间**：%s" % now_text(),
            ],
            note="内存不足可能导致 MySQL 或 Web 被 OOM 杀死。",
        )
    elif memory_used < MEM_RECOVER:
        recover_once(
            state,
            "mem",
            "🟢 FundDesk 已恢复 · 内存回落",
            [
                "**主机**：%s" % host,
                "**内存已用**：%.1f%%（可用 %d MB）" % (memory_used, available),
                "**时间**：%s" % now_text(),
            ],
            note="内存已低于 80%。",
        )

    if disk_percent > DISK_THRESHOLD:
        alert_once(
            state,
            "disk",
            "🟠 FundDesk 警告 · 磁盘空间不足",
            "orange",
            [
                "**主机**：%s" % host,
                "**根分区已用**：%.1f%%" % disk_percent,
                "**容量**：%d/%d GB，剩余 %d GB"
                % (
                    disk.used // (1024**3),
                    disk.total // (1024**3),
                    disk.free // (1024**3),
                ),
                "**时间**：%s" % now_text(),
            ],
            DISK_COOLDOWN,
            note="阈值 85%，请及时清理旧备份或日志。",
        )
    elif state.get("alerted_disk") and disk_percent < DISK_THRESHOLD - 2:
        recover_once(
            state,
            "disk",
            "🟢 FundDesk 已恢复 · 磁盘空间回落",
            [
                "**主机**：%s" % host,
                "**根分区已用**：%.1f%%" % disk_percent,
                "**剩余**：%d GB" % (disk.free // (1024**3)),
                "**时间**：%s" % now_text(),
            ],
        )

    service_fail = state.get("service_fail", 0)
    if not active or not health:
        service_fail += 1
    else:
        service_fail = 0
    state["service_fail"] = service_fail
    if service_fail >= SUSTAIN:
        alert_once(
            state,
            "service",
            "🔴 FundDesk 紧急告警 · 服务不可用",
            "red",
            [
                "**主机**：%s" % host,
                "**systemd**：%s" % ("active" if active else "inactive"),
                "**健康检查**：%s" % ("ok" if health else "failed"),
                "**连续异常**：%d 分钟" % service_fail,
                "**时间**：%s" % now_text(),
            ],
            note="连续 3 分钟 systemd 或 /healthz 异常。",
        )
    elif state.get("alerted_service") and active and health:
        recover_once(
            state,
            "service",
            "🟢 FundDesk 已恢复 · 服务可用",
            [
                "**主机**：%s" % host,
                "**systemd**：active",
                "**健康检查**：ok",
                "**时间**：%s" % now_text(),
            ],
        )

    if errors_5xx >= HTTP_5XX_THRESHOLD:
        alert_once(
            state,
            "http5xx",
            "🟠 FundDesk 警告 · 5xx 激增",
            "orange",
            [
                "**主机**：%s" % host,
                "**最近 60 秒 5xx**：%d 次" % errors_5xx,
                "**时间**：%s" % now_text(),
            ],
            note="阈值 10 次/分钟，请检查 Nginx 与 funddesk-web 日志。",
        )

    db_fail = state.get("db_fail", 0) + 1 if not db_ok else 0
    state["db_fail"] = db_fail
    if db_fail >= SUSTAIN:
        alert_once(
            state,
            "db",
            "🔴 FundDesk 紧急告警 · MySQL 不可用",
            "red",
            [
                "**主机**：%s" % host,
                "**MySQL ping**：failed",
                "**连续失败**：%d 分钟" % db_fail,
                "**时间**：%s" % now_text(),
            ],
            note="看板写入与恢复会受影响，请检查 mysqld 与磁盘/内存。",
        )
    elif state.get("alerted_db") and db_ok:
        recover_once(
            state,
            "db",
            "🟢 FundDesk 已恢复 · MySQL 可用",
            [
                "**主机**：%s" % host,
                "**MySQL ping**：ok",
                "**时间**：%s" % now_text(),
            ],
        )

    redis_fail = state.get("redis_fail", 0) + 1 if not redis_ok else 0
    state["redis_fail"] = redis_fail
    if redis_fail >= 5:
        alert_once(
            state,
            "redis",
            "🟠 FundDesk 警告 · Redis 不可用",
            "orange",
            [
                "**主机**：%s" % host,
                "**Redis ping**：failed",
                "**连续失败**：%d 分钟" % redis_fail,
                "**时间**：%s" % now_text(),
            ],
            note="看板会回退 MySQL，响应会变慢。",
        )
    elif state.get("alerted_redis") and redis_ok:
        recover_once(
            state,
            "redis",
            "🟢 FundDesk 已恢复 · Redis 可用",
            [
                "**主机**：%s" % host,
                "**Redis ping**：ok",
                "**时间**：%s" % now_text(),
            ],
        )

    if oom_count > 0:
        alert_once(
            state,
            "oom",
            "🔴 FundDesk 紧急告警 · 发生 OOM",
            "red",
            [
                "**主机**：%s" % host,
                "**最近 5 分钟 OOM**：%d 次" % oom_count,
                "**内存已用**：%.1f%%（%d/%d MB）"
                % (memory_used, total_memory - available, total_memory),
                "**最近记录**：%s" % oom_last[-240:],
                "**时间**：%s" % now_text(),
            ],
            note="请检查 funddesk-web / mysqld 内存占用与系统 swap。",
        )

    if backup_age is None or backup_age > 36:
        alert_once(
            state,
            "backup",
            "🟠 FundDesk 警告 · 备份超时",
            "orange",
            [
                "**主机**：%s" % host,
                "**最近数据库备份**：%s" % backup_text,
                "**时间**：%s" % now_text(),
            ],
            12 * 3600,
            note="每天 03:20 备份、03:30 邮件；阈值 36 小时。",
        )
    elif state.get("alerted_backup"):
        recover_once(
            state,
            "backup",
            "🟢 FundDesk 已恢复 · 备份正常",
            [
                "**主机**：%s" % host,
                "**最近数据库备份**：%s" % backup_text,
                "**时间**：%s" % now_text(),
            ],
        )

    save_state(state)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""把 FundDesk 每日备份作为附件发送到邮箱。"""

import hashlib
import imaplib
import os
import smtplib
import ssl
import subprocess
import sys
import time
from datetime import date
from email.header import decode_header, make_header
from email.mime.application import MIMEApplication
from email.mime.multipart import MIMEMultipart
from email.mime.text import MIMEText
from email.parser import BytesParser
from email.utils import formatdate

imaplib.Commands["ID"] = ("AUTH",)

BACKUP_DIR = "/www/backup/funddesk"
BASE_DIR = "/www/wwwroot/fund.52310.cn"
ENV_FILE = "/etc/funddesk/mail.env"
MAIL_KEEP = 30


def load_env(path):
    values = {}
    if not os.path.exists(path):
        return values
    for line in open(path, encoding="utf-8"):
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        values[key.strip()] = value.strip()
    return values


def human_size(size):
    if size >= 1024 * 1024:
        return "%.1f MB" % (size / 1024.0 / 1024.0)
    return "%.0f KB" % (size / 1024.0)


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def row_count():
    try:
        result = subprocess.run(
            [
                "mysql",
                "--defaults-extra-file=/etc/funddesk/db.cnf",
                "-N",
                "-e",
                "SELECT COUNT(*), COALESCE(SUM(board_bytes), 0) FROM funddesk.web_users",
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            universal_newlines=True,
            timeout=10,
        )
        if result.returncode == 0:
            users, board_bytes = result.stdout.strip().split("\t")
            return int(users), int(board_bytes)
    except Exception:
        pass
    return None, None


def ensure_backup():
    stamp = date.today().isoformat()
    dump = os.path.join(BACKUP_DIR, "funddesk-db-%s.sql.gz" % stamp)
    if os.path.exists(dump):
        return stamp, dump
    subprocess.run([os.path.join(BASE_DIR, "backup.sh")], check=False, timeout=300)
    return stamp, dump


def build_message(env, stamp, dump, archive, dry_run):
    sender = env.get("SMTP_USER", "")
    recipient = env.get("MAIL_TO", sender)
    message = MIMEMultipart()
    message["From"] = "%s <%s>" % (env.get("MAIL_FROM_NAME", "FundDesk Backup"), sender)
    message["To"] = recipient
    message["Date"] = formatdate(localtime=True)

    users, board_bytes = row_count()
    details = [
        "FundDesk 每日备份",
        "",
        "日期：%s" % stamp,
        "主机：%s" % os.uname().nodename,
        "数据库：funddesk",
    ]
    if users is not None:
        details.append("用户数：%d" % users)
        details.append("看板总大小：%s" % human_size(board_bytes))
    details.append("")
    details.append("附件：")

    attachments = []
    has_dump = bool(dump and os.path.exists(dump))
    env_bundle = os.path.join(BACKUP_DIR, "funddesk-env-%s.bundle" % stamp)
    if has_dump:
        attachments.append(dump)
    if archive and os.path.exists(archive):
        attachments.append(archive)
    if os.path.exists(env_bundle):
        attachments.append(env_bundle)
    for path in attachments:
        details.append(
            "- %s（%s，SHA-256 %s）"
            % (os.path.basename(path), human_size(os.path.getsize(path)), sha256(path))
        )
    if not dry_run and not has_dump:
        details.append("（未找到今日数据库备份，请检查 backup.sh）")
    details.append(
        "环境变量备份：%s"
        % ("已附加（公钥加密）" if os.path.exists(env_bundle) else "未找到")
    )
    details.append("")
    details.append("此邮件由 fund.52310.cn 自动发送，请勿直接回复。")
    message["Subject"] = (
        "[FundDesk] 每日备份 %s" % stamp
        if has_dump
        else "[FundDesk] 备份失败 %s" % stamp
    )
    message.attach(MIMEText("\n".join(details), "plain", "utf-8"))

    for path in attachments:
        with open(path, "rb") as handle:
            part = MIMEApplication(handle.read(), Name=os.path.basename(path))
        part["Content-Disposition"] = (
            'attachment; filename="%s"' % os.path.basename(path)
        )
        message.attach(part)
    return message, attachments


def send_smtp(message, env):
    host = env.get("SMTP_HOST", "smtp.163.com")
    port = int(env.get("SMTP_PORT", "465"))
    user = env.get("SMTP_USER", "")
    password = env.get("SMTP_PASS", "")
    recipient = env.get("MAIL_TO", user)
    if not user or not password:
        print("missing SMTP_USER or SMTP_PASS in %s" % ENV_FILE)
        return 2
    context = ssl.create_default_context()
    with smtplib.SMTP_SSL(host, port, timeout=30, context=context) as client:
        client.login(user, password)
        client.sendmail(user, [item.strip() for item in recipient.split(",") if item.strip()], message.as_string())
    return 0


def imap_login(env):
    user = env.get("SMTP_USER", "")
    password = env.get("SMTP_PASS", "")
    if not user or not password:
        raise RuntimeError("missing SMTP_USER or SMTP_PASS in %s" % ENV_FILE)
    client = imaplib.IMAP4_SSL(
        "imap.163.com", 993, ssl_context=ssl.create_default_context()
    )
    client.login(user, password)
    # 163 对部分客户端要求 ID；失败不影响后续命令。
    try:
        client._simple_command(
            "ID", '("name" "FundDesk" "version" "1.0" "vendor" "funddesk")'
        )
    except Exception:
        pass
    return client


def append_to_folder(message, env):
    folder = env.get("MAIL_FOLDER", "fund").strip() or "fund"
    quoted = '"%s"' % folder
    client = imap_login(env)
    try:
        typ, _ = client.append(
            quoted,
            "(\\Seen)",
            imaplib.Time2Internaldate(time.time()),
            message.as_bytes(),
        )
        if typ != "OK":
            try:
                client.create(quoted)
            except Exception:
                pass
            typ, _ = client.append(
                quoted,
                "(\\Seen)",
                imaplib.Time2Internaldate(time.time()),
                message.as_bytes(),
            )
        if typ != "OK":
            raise RuntimeError("IMAP append returned %s" % typ)
        try:
            cleanup_folder(client, quoted, int(env.get("MAIL_KEEP", MAIL_KEEP)))
        except Exception as error:
            print("cleanup failed: %s" % error)
    finally:
        try:
            client.logout()
        except Exception:
            pass
    return folder


def cleanup_remote(env):
    folder = env.get("MAIL_FOLDER", "fund").strip() or "fund"
    client = imap_login(env)
    try:
        cleanup_folder(
            client, '"%s"' % folder, int(env.get("MAIL_KEEP", MAIL_KEEP))
        )
    finally:
        try:
            client.logout()
        except Exception:
            pass


def decode_subject(header):
    if not header:
        return ""
    header = str(header)
    try:
        return str(make_header(decode_header(header)))
    except Exception:
        return header


def cleanup_folder(client, quoted, keep):
    typ, data = client.select(quoted, readonly=False)
    if typ != "OK":
        raise RuntimeError("IMAP select %s returned %s" % (quoted, typ))
    typ, data = client.search(None, "ALL")
    ids = data[0].split() if data and data[0] else []
    backups = []
    for msg_id in ids:
        typ, parts = client.fetch(
            msg_id, "(BODY.PEEK[HEADER.FIELDS (SUBJECT)])"
        )
        if typ != "OK":
            continue
        subject = ""
        for part in parts or []:
            if not isinstance(part, tuple):
                continue
            try:
                parsed = BytesParser().parsebytes(part[1])
                subject = decode_subject(parsed.get("Subject", ""))
            except Exception:
                continue
        if "[FundDesk]" in subject and "每日备份" in subject:
            backups.append(msg_id)
    if len(backups) <= keep:
        print("cleanup: %d backups, keep all" % len(backups))
        client.close()
        return 0
    remove = backups[: len(backups) - keep]
    typ, _ = client.store(
        ",".join(item.decode("ascii") for item in remove), "+FLAGS", "(\\Deleted)"
    )
    if typ != "OK":
        raise RuntimeError("IMAP store returned %s" % typ)
    client.expunge()
    print(
        "cleanup: %d backups, deleted %d, kept %d"
        % (len(backups), len(remove), keep)
    )
    client.close()
    return len(remove)


def deliver(message, env):
    user = env.get("SMTP_USER", "").strip()
    recipient = env.get("MAIL_TO", user).strip()
    if recipient.lower() == user.lower():
        try:
            folder = append_to_folder(message, env)
            print("mail appended to folder %s" % folder)
            return 0
        except Exception as error:
            print("imap append failed: %s; falling back to SMTP" % error)
    code = send_smtp(message, env)
    if code == 0:
        try:
            cleanup_remote(env)
        except Exception as error:
            print("cleanup after SMTP failed: %s" % error)
    return code


def main():
    env = load_env(ENV_FILE)
    dry_run = "--dry-run" in sys.argv
    test = "--test" in sys.argv
    stamp, dump = ensure_backup()
    archive = os.path.join(BACKUP_DIR, "funddesk-%s.tgz" % stamp)

    if test:
        sender = env.get("SMTP_USER", "")
        recipient = env.get("MAIL_TO", sender)
        message = MIMEMultipart()
        message["From"] = "%s <%s>" % (env.get("MAIL_FROM_NAME", "FundDesk Backup"), sender)
        message["To"] = recipient
        message["Date"] = formatdate(localtime=True)
        message["Subject"] = "[FundDesk] 备份邮件测试 %s" % time.strftime("%Y-%m-%d %H:%M:%S")
        message.attach(
            MIMEText(
                "这是一封 FundDesk 备份邮件测试。\n主机：%s\n收件人：%s"
                % (os.uname().nodename, recipient),
                "plain",
                "utf-8",
            )
        )
    else:
        message, _attachments = build_message(env, stamp, dump, archive, dry_run)

    if dry_run:
        path = "/tmp/funddesk-backup-mail.eml"
        with open(path, "wb") as handle:
            handle.write(message.as_bytes())
        print("dry-run wrote %s (%s)" % (path, human_size(os.path.getsize(path))))
        return 0

    code = deliver(message, env)
    if code == 0:
        print("mail handled for %s" % env.get("MAIL_TO", env.get("SMTP_USER", "")))
    return code


if __name__ == "__main__":
    sys.exit(main())

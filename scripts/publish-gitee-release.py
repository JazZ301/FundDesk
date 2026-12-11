#!/usr/bin/env python3
"""Create/update a Gitee release and upload built installers.

The access token is read from GITEE_TOKEN and is never printed. Existing
attachments with the same filename are skipped so the workflow is re-runnable.
"""

from __future__ import annotations

import argparse
import os
import sys
import time
from pathlib import Path

import requests

API = "https://gitee.com/api/v5"


class GiteeError(RuntimeError):
    pass


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--owner", required=True)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--notes-file", required=True)
    parser.add_argument("--assets-dir", required=True)
    parser.add_argument("--target-commitish", default="master")
    args = parser.parse_args()

    token = os.environ.get("GITEE_TOKEN", "").strip()
    if not token:
        raise GiteeError("GITEE_TOKEN is empty")
    notes_path = Path(args.notes_file)
    if not notes_path.is_file():
        raise GiteeError(f"release notes not found: {notes_path}")
    assets_dir = Path(args.assets_dir)
    if not assets_dir.is_dir():
        raise GiteeError(f"assets directory not found: {assets_dir}")
    assets = sorted(path for path in assets_dir.iterdir() if path.is_file())
    if not assets:
        raise GiteeError(f"no release assets found in {assets_dir}")

    session = requests.Session()
    base = f"{API}/repos/{args.owner}/{args.repo}"
    common = {"access_token": token}

    def call(method: str, path: str, **kwargs):
        params = dict(common)
        params.update(kwargs.pop("params", {}))
        try:
            response = session.request(
                method, f"{base}{path}", params=params, timeout=(30, 900), **kwargs
            )
        except requests.RequestException as error:
            message = str(error).replace(token, "***")
            raise GiteeError(f"{method} {path} failed: {message}") from error
        if response.status_code >= 400:
            body = response.text[:500].replace(token, "***")
            raise GiteeError(f"{method} {path} -> HTTP {response.status_code}: {body}")
        if not response.content:
            return None
        return response.json()

    release = None
    try:
        release = call("GET", f"/releases/tags/{args.tag}")
    except GiteeError as error:
        if "HTTP 404" not in str(error):
            raise
        releases = call("GET", "/releases", params={"per_page": 100}) or []
        release = next(
            (item for item in releases if item.get("tag_name") == args.tag), None
        )

    notes = notes_path.read_text(encoding="utf-8")
    payload = {
        "tag_name": args.tag,
        "name": args.name,
        "body": notes,
        "target_commitish": args.target_commitish,
        "prerelease": False,
    }
    if release:
        release_id = release.get("id") or release.get("release_id")
        if not release_id:
            raise GiteeError("existing release has no id")
        # Gitee requires tag_name on PATCH for an existing release.
        update = payload
        release = call("PATCH", f"/releases/{release_id}", json=update)
        print(f"updated Gitee release {args.tag}")
    else:
        release = call("POST", "/releases", json=payload)
        release_id = release.get("id") or release.get("release_id")
        if not release_id:
            raise GiteeError("created release has no id")
        print(f"created Gitee release {args.tag}")

    existing = release.get("attach_files") or []
    if not isinstance(existing, list):
        existing = []
    if not existing:
        existing = call("GET", f"/releases/{release_id}/attach_files") or []
    existing_names = {
        str(item.get("name"))
        for item in existing
        if isinstance(item, dict) and item.get("name")
    }

    uploaded = 0
    for asset in assets:
        if asset.name in existing_names:
            print(f"skip existing attachment: {asset.name}")
            continue
        last_error = None
        for attempt in range(3):
            try:
                with asset.open("rb") as handle:
                    call(
                        "POST",
                        f"/releases/{release_id}/attach_files",
                        files={
                            "file": (asset.name, handle, "application/octet-stream")
                        },
                    )
                last_error = None
                break
            except GiteeError as error:
                last_error = error
                print(
                    f"upload failed ({attempt + 1}/3): {asset.name}: {error}",
                    file=sys.stderr,
                )
                time.sleep(5 * (attempt + 1))
                current = call("GET", f"/releases/{release_id}/attach_files") or []
                existing_names = {
                    str(item.get("name"))
                    for item in current
                    if isinstance(item, dict) and item.get("name")
                }
                if asset.name in existing_names:
                    last_error = None
                    break
        if last_error is not None:
            raise last_error
        uploaded += 1
        print(f"uploaded: {asset.name}")

    print(f"done: {uploaded} uploaded, {len(existing_names)} already present")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except GiteeError as error:
        print(f"error: {error}", file=sys.stderr)
        raise SystemExit(1)

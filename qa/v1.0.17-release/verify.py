import base64
import concurrent.futures
import hashlib
import json
from pathlib import Path
import plistlib
import subprocess
import tarfile
import tempfile
import time
import urllib.error
import urllib.request

root = "https://api.github.com/repos/JazZ301/FundDesk"
tag = "v1.0.17"
version = tag[1:]
repository = "JazZ301/FundDesk"
destination = Path("release") / tag


def read(url):
    request = urllib.request.Request(
        url, headers={"User-Agent": "FundDesk-release-verifier"}
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


for attempt in range(80):
    try:
        release = json.loads(read(f"{root}/releases/tags/{tag}?t={int(time.time())}"))
        if not release["draft"] and not release["prerelease"]:
            break
    except (urllib.error.URLError, TimeoutError):
        pass
    time.sleep(20)
else:
    raise RuntimeError("Public release unavailable")

expected = {
    f"FundDesk-{version}-macOS-universal.dmg",
    f"FundDesk-{version}-macOS-universal.app.tar.gz",
    f"FundDesk-{version}-macOS-universal.app.tar.gz.sig",
    f"FundDesk-{version}-Windows-x64-setup.exe",
    f"FundDesk-{version}-Windows-x64-setup.exe.sig",
    "latest.json",
    "latest-cn.json",
    "latest-cn-v1.0.1.json",
    "SHA256SUMS.txt",
}
assets = {asset["name"]: asset for asset in release["assets"]}
assert set(assets) == expected
destination.mkdir(parents=True, exist_ok=True)


def download(asset):
    data = read(asset["browser_download_url"])
    assert len(data) == asset["size"]
    if asset.get("digest"):
        assert asset["digest"] == "sha256:" + hashlib.sha256(data).hexdigest()
    (destination / asset["name"]).write_bytes(data)


with concurrent.futures.ThreadPoolExecutor(max_workers=5) as pool:
    list(pool.map(download, assets.values()))

entries = {}
for line in (destination / "SHA256SUMS.txt").read_text().splitlines():
    digest, name = line.split("  ", 1)
    assert name in expected and name not in entries
    assert hashlib.sha256((destination / name).read_bytes()).hexdigest() == digest
    entries[name] = digest
assert set(entries) == expected - {"SHA256SUMS.txt"}

for filename in ("latest.json", "latest-cn.json", "latest-cn-v1.0.1.json"):
    manifest = json.loads((destination / filename).read_bytes())
    assert manifest["version"] == version
    assert set(manifest["platforms"]) == {
        "darwin-aarch64",
        "darwin-x86_64",
        "windows-x86_64",
    }
    for platform, value in manifest["platforms"].items():
        suffix = (
            "Windows-x64-setup.exe"
            if platform.startswith("windows")
            else "macOS-universal.app.tar.gz"
        )
        name = f"FundDesk-{version}-{suffix}"
        url = f"https://github.com/{repository}/releases/download/{tag}/{name}"
        if filename != "latest.json":
            url = f"https://ghfast.top/{url}"
        assert value["url"] == url
        assert value["signature"] == (
            destination / (name + ".sig")
        ).read_text().strip()
        assert f"version:{version}" in base64.b64decode(
            value["signature"], validate=True
        ).decode()

with tarfile.open(
    destination / f"FundDesk-{version}-macOS-universal.app.tar.gz"
) as archive:
    plist, = [
        member
        for member in archive.getmembers()
        if member.name.endswith(".app/Contents/Info.plist")
    ]
    metadata = plistlib.load(archive.extractfile(plist))
    assert metadata["CFBundleShortVersionString"] == version

config = json.loads(Path("src-tauri/tauri.conf.json").read_text())
public_key_text = base64.b64decode(config["plugins"]["updater"]["pubkey"]).decode()
with tempfile.TemporaryDirectory() as directory:
    directory = Path(directory)
    public_key = directory / "funddesk.pub"
    public_key.write_text(public_key_text)
    for name in (
        f"FundDesk-{version}-macOS-universal.app.tar.gz",
        f"FundDesk-{version}-Windows-x64-setup.exe",
    ):
        signature = base64.b64decode(
            (destination / (name + ".sig")).read_text().strip(), validate=True
        )
        signature_path = directory / (name + ".minisig")
        signature_path.write_bytes(signature)
        subprocess.run(
            [
                "minisign",
                "-Vm",
                str(destination / name),
                "-p",
                str(public_key),
                "-x",
                str(signature_path),
            ],
            check=True,
        )

subprocess.run(
    ["hdiutil", "verify", str(destination / f"FundDesk-{version}-macOS-universal.dmg")],
    check=True,
)
latest = json.loads(read(f"{root}/releases/latest?t={int(time.time())}"))
assert latest["tag_name"] == tag
print(release["html_url"])
print("Verified 9 public assets, 8 SHA-256 entries, updater signatures and manifests")
for name, digest in entries.items():
    if name.endswith((".dmg", "-setup.exe")):
        print(digest, name)

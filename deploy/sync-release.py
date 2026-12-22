"""Run via a timer as the gh user. Keep the destination directory private to the writer."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

repository = os.environ.get("NEWPC_RELEASE_REPO") or os.environ.get("GH_REPO", "")
if not re.fullmatch(r"[A-Za-z0-9-]+/[A-Za-z0-9_-][A-Za-z0-9_.-]*", repository):
    sys.exit("Set NEWPC_RELEASE_REPO to owner/repo")
repo = f"repos/{repository}/releases"
target = Path(sys.argv[1])


def api(path, accept="application/vnd.github+json"):
    return subprocess.check_output(
        ["gh", "api", repo + path, "-H", "Accept: " + accept], timeout=90
    )


release = json.loads(api("/latest"))
tag = release["tag_name"]
if release["draft"] or release["prerelease"] or not re.fullmatch(
    r"v[0-9]+[.][0-9]+[.][0-9]+-build[.][0-9]+[.][0-9]+", tag
):
    raise ValueError("Invalid release")
asset = next(a for a in release["assets"] if a["name"] == "NewPC.exe")
meta = dict(tag=tag, digest=asset["digest"], size=asset["size"])
if not 0 < meta["size"] <= 16 * 1024 * 1024:
    raise ValueError("Invalid size")


def valid(data):
    return (data.startswith(b"MZ") and len(data) == meta["size"]
            and "sha256:" + hashlib.sha256(data).hexdigest() == meta["digest"])


def publish(path, data):
    if path.exists() and path.read_bytes() == data:
        return
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        f.write(data)
        os.fchmod(f.fileno(), 0o644)
    os.replace(f.name, path)


def mirror(data):
    if len(sys.argv) > 2:
        site = Path(sys.argv[2])
        page = (site / "index.html").read_text(encoding="utf8")
        page = re.sub(r'(<span id="newpc-version">)[^<]*', r'\g<1>' + tag, page)
        page = re.sub(r'(<code id="newpc-hash">)[^<]*', r'\g<1>' + meta["digest"][7:], page)
        publish(site / "download/NewPCSetup.exe", data)
        publish(site / "index.html", page.encode())


if target.exists():
    try:
        old = json.loads(target.read_bytes())
        if all(old[k] == v for k, v in meta.items()) and valid(base64.b64decode(old["bytes"])):
            mirror(base64.b64decode(old["bytes"]))
            sys.exit(0)
    except (ValueError, KeyError, TypeError):
        pass
data = api("/assets/" + str(int(asset["id"])), "application/octet-stream")
if not valid(data):
    raise ValueError("Release checksum mismatch")
publish(target, json.dumps(dict(meta, bytes=base64.b64encode(data).decode())).encode())
mirror(data)
print(tag, meta["digest"])

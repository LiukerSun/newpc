"""Build a compact search index from Microsoft's WinGet community source."""
import json
import shutil
import sqlite3
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

SOURCE = "https://cdn.winget.microsoft.com/cache/source.msix"
QUERY = """
SELECT i.id, n.name, mk.moniker
FROM manifest m
JOIN ids i ON m.id = i.rowid
JOIN names n ON m.name = n.rowid
LEFT JOIN monikers mk ON m.moniker = mk.rowid
GROUP BY i.id
"""


def read_index(directory):
    archive = directory / "source.msix"
    with urllib.request.urlopen(SOURCE, timeout=45) as response, archive.open("wb") as out:
        if not response.url.startswith("https://"):
            raise ValueError("HTTPS required")
        while block := response.read(1024 * 1024):
            if out.tell() + len(block) > 96 * 1024 * 1024:
                raise ValueError("Archive too large")
            out.write(block)
    database = directory / "index.db"
    with zipfile.ZipFile(archive) as package:
        info = package.getinfo("Public/index.db")
        if info.file_size > 512 * 1024 * 1024:
            raise ValueError("Index too large")
        with package.open(info) as src, database.open("wb") as dst:
            shutil.copyfileobj(src, dst)
    db = sqlite3.connect(database.as_uri() + "?mode=ro&immutable=1", uri=True)
    try:
        db.execute("PRAGMA trusted_schema=OFF")
        db.row_factory = sqlite3.Row
        return [dict(row) for row in db.execute(QUERY)]
    finally:
        db.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        rows = read_index(Path(temp).resolve())
        if len(rows) < 1000:
            raise ValueError("Incomplete WinGet index")
        json.dump(rows, sys.stdout, separators=(",", ":"))

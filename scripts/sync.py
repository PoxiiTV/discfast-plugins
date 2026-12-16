"""Builds the catalog DiscFast reads: Yapfast's registry plus DiscFast's own entries.

    python scripts/sync.py            # fetches github.com/yapfast/plugins and rebuilds
    python scripts/sync.py <folder>   # uses a local copy of Yapfast's registry instead
    python scripts/sync.py --push     # also pulls first, and commits and pushes a change:
                                      # what the mini PC runs every day

Yapfast's `plugins/` and `icons/` are copied as they are (their entries pin their own
repositories), DiscFast's come from `discfast/`, and `index.json` lists both. An entry of
ours with the same id as one of Yapfast's wins.
"""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UPSTREAM = "https://github.com/yapfast/plugins"
OURS = ROOT / "discfast"


def read_json(path, default):
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else default


def rebuild(upstream: Path):
    index = read_json(upstream / "index.json", {"api": 1, "plugins": [], "delisted": []})
    ours = sorted((OURS / "plugins").glob("*.json"))
    our_ids = [entry.stem for entry in ours]

    for folder in ("plugins", "icons"):
        target = ROOT / folder
        if target.exists():
            shutil.rmtree(target)
        target.mkdir()
        for file in (upstream / folder).glob("*"):
            if file.is_file() and file.stem not in our_ids:
                shutil.copy2(file, target / file.name)
        for file in (OURS / folder).glob("*"):
            if file.is_file():
                shutil.copy2(file, target / file.name)

    plugins = sorted(set(index.get("plugins", [])) | set(our_ids))
    delisted = [d for d in index.get("delisted", []) if d.get("id") not in our_ids]
    delisted += read_json(OURS / "delisted.json", [])
    merged = {"api": index.get("api", 1), "plugins": plugins, "delisted": delisted}
    (ROOT / "index.json").write_text(json.dumps(merged, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{len(plugins)} entries ({len(our_ids)} of DiscFast's), {len(delisted)} delisted")


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def main():
    args = [arg for arg in sys.argv[1:] if arg != "--push"]
    push = "--push" in sys.argv
    if push:
        git("pull", "--quiet", "--rebase")
    if args:
        rebuild(Path(args[0]))
    else:
        with tempfile.TemporaryDirectory() as temp:
            subprocess.run(["git", "clone", "--quiet", "--depth", "1", UPSTREAM, temp], check=True)
            rebuild(Path(temp))
    if push:
        git("add", "-A", "plugins", "icons", "index.json")
        if not git("diff", "--cached", "--name-only").strip():
            print("Sin cambios")
            return
        git("commit", "--quiet", "-m", "chore: sincroniza el catálogo con Yapfast")
        git("push", "--quiet")
        print("Subido")


if __name__ == "__main__":
    main()

"""Writes a table a native speaker can check a locale's translations in, and takes the filled table back.

    python scripts/i18n_review.py he-IL                    # -> target/i18n/he-IL.review.csv, every text
    python scripts/i18n_review.py he-IL --since v1.2.5     # only what is new or was changed after that tag
    python scripts/i18n_review.py --all --since v1.2.5     # one table per locale
    python scripts/i18n_review.py he-IL --take filled.csv  # -> target/i18n/he-IL.corrections.json

The locale files are filed under ids, which say nothing to a reader. The table has the English beside the translation, and an empty
column "correct" for a better one; whoever checks it fills only the rows that are wrong. It opens in Excel, LibreOffice and Google
Sheets, and may come back from them with ";" or a tab between the columns.

--take writes only the rows with something in "correct" that differs from the translation. It changes no locale file: that is
scripts/i18n_merge.py's work, which checks the placeholders of each:

    python scripts/i18n_merge.py he-IL target/i18n/he-IL.corrections.json --replace
"""
import argparse
import csv
import io
import json
import pathlib
import subprocess
import sys

sys.stdout.reconfigure(encoding="utf-8")

ROOT = pathlib.Path(__file__).resolve().parent.parent
LOC = ROOT / "crates" / "rf-app" / "locales"
OUT = ROOT / "target" / "i18n"
COLUMNS = ["id", "english", "translation", "correct", "note"]
# a filled table is about 1 MB; one far larger is not one of ours
MAX_BYTES = 16 * 1024 * 1024


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def at(tag, name):
    """A locale file as it was at `tag` (None: it was not there yet)."""
    r = subprocess.run(["git", "show", f"{tag}:crates/rf-app/locales/{name}.json"], cwd=ROOT, capture_output=True)
    return json.loads(r.stdout.decode("utf-8")) if r.returncode == 0 else None


def rows(source, data, before=None):
    """The table's rows. `before`: (id -> English, id -> translation) of an earlier version, whose unchanged texts are left out."""
    out = []
    for e in source:
        now = data.get(e["id"], "")
        if before and before[0].get(e["id"]) == e["en"] and before[1].get(e["id"]) == now:
            continue
        out.append([e["id"], e["en"], now, "", e.get("note", "")])
    return out


def write(code, table):
    OUT.mkdir(parents=True, exist_ok=True)
    out = OUT / f"{code}.review.csv"
    # (with a byte order mark: without it Excel reads the file in the system's old code page)
    with out.open("w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow(COLUMNS)
        w.writerows(table)
    print(f"{code}: {len(table)} texts -> {out}")


def corrections(text):
    """id -> the better translation, from a filled table. Raises ValueError when it is not such a table."""
    text = text.lstrip("\ufeff")
    head = text.split("\n", 1)[0]
    delimiter = max(",;\t", key=head.count)
    reader = csv.DictReader(io.StringIO(text, newline=""), delimiter=delimiter)
    if not {"id", "translation", "correct"} <= set(reader.fieldnames or []):
        raise ValueError('no columns "id", "translation" and "correct" in the first line')
    out = {}
    for row in reader:
        key = (row["id"] or "").strip()
        # (a cell's line break may come back as Windows' one)
        better = (row["correct"] or "").replace("\r\n", "\n")
        if key and better.strip() and better != (row["translation"] or "").replace("\r\n", "\n"):
            out[key] = better
    return out


def take(code, path):
    if path.stat().st_size > MAX_BYTES:
        raise ValueError("too large to be a review table")
    found = corrections(path.read_text(encoding="utf-8"))
    OUT.mkdir(parents=True, exist_ok=True)
    out = OUT / f"{code}.corrections.json"
    out.write_text(json.dumps(found, ensure_ascii=False, indent=1), encoding="utf-8", newline="\n")
    print(f"{code}: {len(found)} corrections -> {out}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("code", nargs="?")
    p.add_argument("--all", action="store_true")
    p.add_argument("--since", metavar="TAG")
    p.add_argument("--take", metavar="FILE", type=pathlib.Path)
    a = p.parse_args()
    if bool(a.code) == a.all or (a.take and (a.all or a.since)):
        p.error("give one locale, or --all; --take goes with one locale alone")
    codes = sorted(f.stem for f in LOC.glob("*.json") if not f.name.startswith("_"))
    if a.code and a.code not in codes:
        sys.exit(f"{a.code}: no locale file (there are: {' '.join(codes)})")
    if a.take:
        try:
            take(a.code, a.take)
        except (OSError, ValueError, csv.Error) as e:
            sys.exit(f"{a.take}: {e}")
        return
    source = load(LOC / "_source.json")
    was = None
    if a.since:
        old = at(a.since, "_source")
        if old is None:
            sys.exit(f"{a.since}: no such version here, or it had no translations")
        was = {e["id"]: e["en"] for e in old}
    for code in codes if a.all else [a.code]:
        write(code, rows(source, load(LOC / f"{code}.json"), (was, at(a.since, code) or {}) if a.since else None))


if __name__ == "__main__":
    main()

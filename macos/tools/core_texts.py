#!/usr/bin/env python3
"""The shared crates' own texts (rf-core, rf-archive: archive errors, file operations…) in every
language of the Mac app, for build.sh to put in the app as core-texts.json.

Those crates write their messages in English and pass them through `tr::tr`; the app sets the
translator (rf-mac `set_core_texts`, issue 1225). The translations are the Windows app's own
(crates/rf-app/locales, filed under the id of the Turkish text the English names), so both apps say
the same thing; Turkish comes from the same list.

Usage: core_texts.py <repo root> <mac Localization dir> > core-texts.json
"""
import glob, json, os, re, sys

root, macloc = sys.argv[1], sys.argv[2]
texts = set()
for crate in ("rf-core", "rf-archive"):
    for f in glob.glob(os.path.join(root, "crates", crate, "src", "**", "*.rs"), recursive=True):
        for m in re.finditer(r'\b(?:tr\(\s*(?:T!\(\s*)?|T!\(\s*)"((?:[^"\\]|\\.)*)"', open(f, encoding="utf-8").read()):
            texts.add(json.loads('"' + m.group(1) + '"'))
locales = os.path.join(root, "crates", "rf-app", "locales")
entries = json.load(open(os.path.join(locales, "_source.json"), encoding="utf-8"))
source = {e["key"]: e for e in entries}
# a text is written as its English: the entry whose English it is (where several Turkish texts share one English, the one
# KEYS in i18n_en.rs gives the plain English, as the Windows app does); a Turkish text still names its own entry
keys = {}
table = open(os.path.join(root, "crates", "rf-app", "src", "i18n_en.rs"), encoding="utf-8").read()
if "pub const KEYS" in table:
    for k, tr in re.findall(r'\(("(?:[^"\\]|\\.)*"), ("(?:[^"\\]|\\.)*")\)', table[table.index("pub const KEYS"):]):
        keys[json.loads(k)] = json.loads(tr)
for e in entries:
    if not e["key"].startswith(("@", "en:")):
        source.setdefault(e["en"], e)
for k, tr in keys.items():
    if tr in source:
        source[k] = source[tr]
win = {os.path.basename(f)[:-5]: f for f in glob.glob(os.path.join(locales, "*.json")) if not f.endswith("_source.json")}
special = {"es": "es-ES", "sr": "sr-Cyrl"}

def windows_file(mac):
    if mac in win: return win[mac]
    if mac in special: return win.get(special[mac])
    return next((win[k] for k in win if k.split("-")[0] == mac), None)

out = {"en": {t: source[t]["en"] for t in texts if t in source and source[t].get("en")}}
out["tr"] = {t: source[t]["tr"] for t in texts if t in source and source[t].get("tr")}
for f in sorted(glob.glob(os.path.join(macloc, "*.json"))):
    mac = os.path.basename(f)[:-5]
    if mac == "tr": continue
    w = windows_file(mac)
    if not w: continue
    loc = json.load(open(w, encoding="utf-8"))
    # a text not translated yet falls back to English: better than Turkish for everyone else
    out[mac] = {t: loc.get(source[t]["id"]) or en for t, en in out["en"].items()}
json.dump(out, sys.stdout, ensure_ascii=False, separators=(",", ":"))

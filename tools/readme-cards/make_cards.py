"""Makes the two speed cards of the README's "How fast" section: docs/readme/compare-speed.png (opening folders) and
docs/readme/copy-speed.png (copying), 1920 x 1080, in the green of the icon.

The cards were first drawn for the upstream project, in its orange, with its folder and bolt logo and its name; the numbers
are still the ones it measured (rustyfiles 1.0.7, before the rename). Here they are drawn again as HTML, with the logo
(crates/rf-app/assets/rusty-explorer.svg), the name and the colours of Rusty Explorer, and screenshot by headless Chrome.
Change a number below and run the script again.

    python tools/readme-cards/make_cards.py --sans <folder with instrument-sans-latin-{400,500,600}-normal.woff2>

Fonts: Bricolage Grotesque and Doto come from crates/rf-app/assets/fonts; Instrument Sans (OFL) from Google Fonts or
the npm package @fontsource/instrument-sans (its files/ folder). Needs Chrome or Edge.
"""

import argparse
import html
import os
import shutil
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
FONTS = os.path.join(ROOT, "crates", "rf-app", "assets", "fonts")
LOGO = os.path.join(ROOT, "crates", "rf-app", "assets", "rusty-explorer.svg")
OUT = os.path.join(ROOT, "docs", "readme")
NAME = "Rusty Explorer"
REPO = "github.com/Vatthanachai/rusty-explorer"

# The colours: the icon's green on the cards' near black; the rest as the upstream cards had them.
CSS = """
@font-face { font-family: Bricolage; src: url("{bricolage}") format("opentype"); font-weight: 600; }
@font-face { font-family: Doto; src: url("{doto}") format("truetype"); font-weight: 900; }
@font-face { font-family: Sans; src: url("{sans}/instrument-sans-latin-400-normal.woff2") format("woff2"); font-weight: 400; }
@font-face { font-family: Sans; src: url("{sans}/instrument-sans-latin-500-normal.woff2") format("woff2"); font-weight: 500; }
@font-face { font-family: Sans; src: url("{sans}/instrument-sans-latin-600-normal.woff2") format("woff2"); font-weight: 600; }
:root { --green: #22c55e; --ink: #f2f0ec; --text: #d9d7d4; --dim: #8f8e93; --faint: #6b6a70; --track: #161519; --bar: #4a4850; }
* { margin: 0; box-sizing: border-box; }
html, body { width: 1920px; height: 1080px; overflow: hidden; }
body {
  position: relative; color: var(--ink); font-family: Sans; font-weight: 400; letter-spacing: .45px;
  background:
    radial-gradient(1000px 900px at 1920px 0px, rgba(34,197,94,.20), rgba(34,197,94,.07) 45%, rgba(34,197,94,0) 75%),
    radial-gradient(700px 360px at 0px 900px, rgba(34,197,94,.07), rgba(34,197,94,0) 80%),
    radial-gradient(circle at 12.5px 12.5px, rgba(255,255,255,.035) 1.5px, transparent 1.8px) 0 0 / 24px 24px,
    #050505;
}
.abs { position: absolute; }
.head { left: 84px; top: 78px; display: flex; align-items: center; gap: 16px; }
.head svg { width: 56px; height: 56px; margin: -2px; }
.head span { font-family: Bricolage; font-weight: 600; font-size: 34px; letter-spacing: 0; }
.head svg { filter: drop-shadow(0 0 1px rgba(255,255,255,.25)); }
.g { color: var(--green); }
h1 { left: 84px; top: 146px; font-family: Bricolage; font-weight: 600; font-size: 80px; letter-spacing: -0.6px; white-space: nowrap; }
.sub { left: 84px; top: 248px; font-size: 28px; color: var(--dim); white-space: nowrap; }
.cap { font-family: Sans; font-weight: 600; font-size: 20px; letter-spacing: .3px; color: var(--faint); text-transform: uppercase; white-space: nowrap; }
.track { height: 12px; border-radius: 6px; background: var(--track); overflow: hidden; }
.fill { height: 100%; border-radius: 6px; background: var(--bar); min-width: 16px; }
.fill.us { background: var(--green); }
.lab { font-size: 26px; color: var(--text); white-space: nowrap; }
.lab.us { font-family: Bricolage; font-weight: 600; color: var(--ink); }
.val { font-size: 26px; font-weight: 500; color: var(--ink); text-align: right; white-space: nowrap; }
.val.us { color: var(--green); }
.mem { font-size: 22px; color: var(--dim); text-align: right; }
.note { left: 84px; top: 930px; font-size: 20px; line-height: 28px; color: #5f5e63; white-space: nowrap; }
.foot { left: 84px; top: 1024px; font-family: Bricolage; font-weight: 600; font-size: 28px; }
.free { right: 85px; top: 1026px; font-size: 26px; font-weight: 500; color: #55545a; }
.panel { border-radius: 28px; background: rgba(255,255,255,.035); border: 1.5px solid rgba(255,255,255,.07); }
.doto { font-family: Doto; font-weight: 900; color: var(--green); line-height: 1; }
"""


def esc(s):
    return html.escape(s, quote=False)


def page(body, sans):
    url = lambda p: "file:///" + p.replace("\\", "/")
    css = (CSS.replace("{bricolage}", url(os.path.join(FONTS, "BricolageGrotesque96pt-SemiBold.otf")))
           .replace("{doto}", url(os.path.join(FONTS, "Doto-Black.ttf")))
           .replace("{sans}", url(os.path.abspath(sans))))
    with open(LOGO, encoding="utf-8") as f:
        logo = f.read().split("-->", 1)[-1]
    head = f'<div class="abs head">{logo}<span>Rusty <span class="g">Explorer</span></span></div>'
    foot = f'<div class="abs foot">{REPO}</div><div class="abs free">Free · open source</div>'
    return f"<!doctype html><html><head><meta charset='utf-8'><style>{css}</style></head><body>{head}{body}{foot}</body></html>"


def bar_rows(rows, top, step, x_bar, w_bar, x_val, mem=False):
    """Label, bar and value per row; the bar's length is the value over the longest one."""
    longest = max(r[1] for r in rows if r[1])
    out = []
    for i, r in enumerate(rows):
        name, value, shown = r[0], r[1], r[2]
        us = name == NAME
        cls = " us" if us else ""
        y = top + i * step
        out.append(f'<div class="abs lab{cls}" style="left:84px;top:{y - 17}px">{esc(name)}</div>')
        if value is None:
            out.append(f'<div class="abs lab" style="left:{x_bar}px;top:{y - 17}px;color:var(--dim)">{esc(shown)}</div>')
            continue
        width = round(100 * value / longest, 2)
        out.append(f'<div class="abs track" style="left:{x_bar}px;top:{y - 5}px;width:{w_bar}px"><div class="fill{cls}" style="width:{width}%"></div></div>')
        out.append(f'<div class="abs val{cls}" style="right:{1920 - x_val}px;top:{y - 17}px">{shown}</div>')
        if mem:
            out.append(f'<div class="abs mem" style="right:{1920 - 1143}px;top:{y - 14}px">{r[3]}</div>')
    return "".join(out)


def compare_card():
    empty = [(NAME, 57, "57 ms"), ("Arke", 95, "95 ms"), ("Sigma", 346, "346 ms <sup style='font-size:18px'>†</sup>"),
             ("Files", 471, "471 ms"), ("File Explorer", 973, "973 ms")]
    big = [(NAME, 105, "105 ms", "52 MB"), ("Arke", 107, "107 ms", "51 MB"), ("File Explorer", 1150, "1.15 s", "87 MB"),
           ("Files", 3660, "3.66 s", "301 MB"), ("Sigma", None, "can't be told which folder to open", "")]
    ops = [("11", "copying 10,000 small files"), ("8", "extracting a ZIP of 10,000 files"), ("100", "20,000 files to the Recycle Bin")]
    b = [
        '<h1 class="abs">Opens folders <span class="g">11× faster</span> than File Explorer</h1>',
        '<div class="abs sub">Each app as it\'s used every day: running in the background. Time until the folder is on screen and settled.</div>',
        '<div class="abs cap" style="left:84px;top:312px">Opening an empty folder</div>',
        bar_rows(empty, 368, 44, 314, 681, 1143),
        '<div class="abs cap" style="left:84px;top:588px">Opening a folder of 100,000 files &nbsp;·&nbsp; and memory with it open</div>',
        bar_rows(big, 644, 44, 314, 581, 1043, mem=True),
        f'<div class="abs" style="left:84px;top:848px;font-size:22px;color:var(--text);white-space:nowrap">Started from scratch instead: &nbsp;{NAME} 211 ms &nbsp;·&nbsp; Arke 358 ms &nbsp;·&nbsp; File Explorer 1.15 s</div>',
        '<div class="abs panel" style="left:1221px;top:305px;width:619px;height:559px"></div>',
        '<div class="abs cap" style="left:1264px;top:346px">File operations</div>',
        '<div class="abs" style="left:1264px;top:382px;font-size:26px;line-height:34px;color:var(--text)">Against Windows\' own engine, the one<br>File Explorer and Files use.</div>',
    ]
    for i, (n, what) in enumerate(ops):
        y = 527 + i * 120
        b.append(f'<div class="abs doto" style="left:1260px;top:{y - 44}px;font-size:88px">{n}<span style="font-family:Bricolage;font-weight:600;font-size:40px;margin-left:22px;vertical-align:14px">×</span></div>')
        b.append(f'<div class="abs" style="left:1479px;top:{y - 32}px;font-family:Bricolage;font-weight:600;font-size:30px">faster</div>')
        b.append(f'<div class="abs" style="left:1479px;top:{y + 6}px;font-size:22px;color:var(--text)">{what}</div>')
    b.append(f'<div class="abs note">One PC (Ryzen 7 9800X3D, 32 GB, NVMe SSD, Windows 11), {NAME} 1.0.7 (then named rustyfiles), Files 4.3, Arke 0.11, Sigma; median of 3 runs, lower is better.<br>'
             'Kept running in the background (File Explorer is part of Windows). Memory: the window\'s own process. † Sigma opens no new window while it runs: its own start.</div>')
    return "".join(b)


def copy_card():
    cols = [
        ("10,000 small files · 40 MB", [(NAME, 1.02, "1.02 s"), ("robocopy /MT:16", 1.02, "1.02 s"), ("FastCopy", 5.08, "5.08 s"),
                                        ("TeraCopy", 5.32, "5.32 s"), ("File Explorer", 17.0, "17.0 s")]),
        ("150 photos and clips · 3.3 GB", [(NAME, 0.70, "0.70 s"), ("robocopy /MT:16", 0.82, "0.82 s"), ("FastCopy", 0.98, "0.98 s"),
                                           ("TeraCopy", 3.02, "3.02 s"), ("File Explorer", 1.32, "1.32 s")]),
        ("One file · 4.3 GB", [(NAME, 1.53, "1.53 s"), ("robocopy /MT:16", 1.66, "1.66 s"), ("FastCopy", 1.35, "1.35 s"),
                               ("TeraCopy", 3.41, "3.41 s"), ("File Explorer", 1.92, "1.92 s")]),
    ]
    b = [
        '<h1 class="abs">Copies small files <span class="g">up to 16× faster</span> than File Explorer</h1>',
        '<div class="abs sub">From one NVMe SSD to another. Time until each tool says it\'s done. Lower is better.</div>',
    ]
    for c, (title, rows) in enumerate(cols):
        x = 84 + c * 607
        longest = max(r[1] for r in rows)
        b.append(f'<div class="abs cap" style="left:{x}px;top:323px">{esc(title)}</div>')
        for i, (name, value, shown) in enumerate(rows):
            us = " us" if name == NAME else ""
            y = 381 + i * 66
            b.append(f'<div class="abs lab{us}" style="left:{x}px;top:{y - 17}px">{esc(name)}</div>')
            b.append(f'<div class="abs val{us}" style="left:{x}px;width:537px;top:{y - 17}px">{shown}</div>')
            b.append(f'<div class="abs track" style="left:{x}px;top:{y + 19}px;width:537px;height:10px"><div class="fill{us}" style="width:{round(100 * value / longest, 2)}%"></div></div>')
    b.append('<div class="abs panel" style="left:57px;top:695px;width:1806px;height:129px;border-radius:24px"></div>')
    b.append('<div class="abs cap" style="left:84px;top:717px">10,000 small files to a DRAM-less SSD (WD Blue SN5000)</div>')
    items = [(NAME, "3.90 s", True), ("robocopy /MT:16", "2.00 s", False), ("TeraCopy", "17.4 s", False),
             ("FastCopy", "32.5 s", False), ("File Explorer", "44.9 s", False)]
    row = "".join(
        f'<span style="margin-right:56px"><span class="lab{" us" if us else ""}">{esc(n)}</span>'
        f'<span class="val{" us" if us else ""}" style="margin-left:12px">{v}</span></span>'
        for n, v, us in items)
    b.append(f'<div class="abs" style="left:84px;top:758px;display:flex;white-space:nowrap">{row}</div>')
    b.append(f'<div class="abs note">One PC (Ryzen 7 9800X3D, 32 GB, Windows 11), {NAME} 1.0.7 (then named rustyfiles), FastCopy 5.12, TeraCopy; median of 3 runs. File Explorer and Files use Windows\' engine.<br>'
             'On a DRAM-less exFAT drive robocopy is still ahead with small files: that\'s next on our list.</div>')
    return "".join(b)


def browser():
    for p in (r"C:\Program Files\Google\Chrome\Application\chrome.exe",
              r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
              r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"):
        if os.path.exists(p):
            return p
    raise SystemExit("Chrome or Edge is needed")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sans", required=True, help="folder with instrument-sans-latin-{400,500,600}-normal.woff2")
    ap.add_argument("--out", default=OUT)
    args = ap.parse_args()
    exe = browser()
    work = tempfile.mkdtemp(prefix="rf-cards-")
    try:
        for name, body in (("compare-speed", compare_card()), ("copy-speed", copy_card())):
            src = os.path.join(work, name + ".html")
            with open(src, "w", encoding="utf-8") as f:
                f.write(page(body, args.sans))
            out = os.path.abspath(os.path.join(args.out, name + ".png"))
            subprocess.run([exe, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
                            f"--user-data-dir={os.path.join(work, 'profile')}", "--allow-file-access-from-files",
                            "--virtual-time-budget=3000", "--window-size=1920,1080", f"--screenshot={out}",
                            "file:///" + src.replace("\\", "/")], check=True, capture_output=True)
            print("wrote", out)
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()

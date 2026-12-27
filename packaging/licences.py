#!/usr/bin/env python3
"""Writes assets/Licences.html: every component AO ships, where it comes from, and the licence it came with.
Run from the project folder after changing dependencies: python3 packaging/licences.py"""
import html, json, os, pathlib, re, subprocess

def meta(target):
    return json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], check=True, capture_output=True).stdout)
crates = {}
for target in ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"):
    m = meta(target); ours = set(m["workspace_members"])
    by = {p["id"]: p for p in m["packages"]}; nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
    seen, todo = set(), list(ours)
    while todo:
        i = todo.pop()
        if i in seen: continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    crates.update({(by[i]["name"], by[i]["version"]): by[i] for i in seen - ours})
texts, missing, mpl = {}, [], []
def add(name, body): texts.setdefault(re.sub(r"[ \t]+\n", "\n", body.replace("\r\n", "\n")).strip(), []).append(name)
for (n, v), p in sorted(crates.items()):
    d = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(d.iterdir()) if f.is_file() and re.match(r"(?i)(licen[cs]e|copying|notice|unlicense|copyright)", f.name)]
    if p.get("license_file"): files += [d / p["license_file"]]
    files = list(dict.fromkeys(f.resolve() for f in files if f.exists()))
    for f in files: add(f"{n} {v}", f.read_text(errors="replace"))
    # The MPL 2.0 text ships with only one crate, so the others that use it are named there.
    if not files:
        missing.append((f"{n} {v}", p["license"], ", ".join(re.sub(r" *<[^>]*>", "", x) for x in p["authors"]) or "its contributors"))
        if p["license"] == "MPL-2.0": mpl.append(f"{n} {v}")
for t in [t for t in texts if t.lower().startswith("mozilla public license version 2.0")][:1]: texts[t] += mpl; mpl = []
assert not mpl, "no copy of the MPL 2.0 text was found"
root = pathlib.Path("assets/fonts")
for f, n in (("OFL-Archivo.txt", "Archivo"), ("OFL-Inter.txt", "Inter"), ("OFL-JetBrainsMono.txt", "JetBrains Mono")): add(n + " (typeface)", (root / f).read_text())
e = html.escape
rows = "".join(f'<tr><td><a href="{e(p["repository"] or p["homepage"] or "https://crates.io/crates/" + n)}">{e(n)}</a></td><td>{e(v)}</td><td>{e(p["license"] or "see below")}</td></tr>' for (n, v), p in sorted(crates.items()))
body = "".join(f"<details><summary>{e(', '.join(dict.fromkeys(ns)))}</summary><pre>{e(t)}</pre></details>" for t, ns in sorted(texts.items(), key=lambda x: (-len(x[1]), x[1][0])))
gap = "<h2>Named without a text</h2><p>These components name their licence but carry no copy of it. The texts are above, under other components.</p><table>" + "".join(f"<tr><td>{e(a)}</td><td>{e(b)}</td><td>Copyright {e(c)}</td></tr>" for a, b, c in missing) + "</table>" if missing else ""
pathlib.Path("assets/Licences.html").write_text(f"""<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Aural Overdrive: licences</title>
<style>:root{{color-scheme:dark}}body{{background:#0b0a0e;color:#F4F3F0;font:16px/1.55 Inter,system-ui,sans-serif;max-width:860px;margin:60px auto;padding:0 24px}}h1{{font-size:34px;line-height:1.1}}a{{color:inherit}}table{{width:100%;border-collapse:collapse;font-size:14px}}td{{padding:6px 12px 6px 0;border-bottom:1px solid #ffffff14}}summary{{cursor:pointer;padding:10px 0;border-bottom:1px solid #ffffff14;font-size:14px}}pre{{white-space:pre-wrap;font:12px/1.5 ui-monospace,Menlo,Consolas,monospace;color:#f4f3f0b8;padding:14px 0}}</style>
<h1>What Aural Overdrive is made with</h1><p>Aural Overdrive itself is free software under the GNU General Public License, version 3. It is built from the {len(crates)} open source components below, each under its own licence. Components under the MPL 2.0 are used unchanged; their source is at the linked address.</p>
<table>{rows}</table><h2>Licence texts</h2>{body}{gap}</html>""")
print(len(crates), "components,", len(texts), "different texts,", len(missing), "without a text of their own")

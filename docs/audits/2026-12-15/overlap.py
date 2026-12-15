#!/usr/bin/env python3
"""Files that two PRs of one PR wave both edit, from the tickets' `Files:` lines.

Run from the repository root:
    python3 -I docs/audits/2026-12-15/overlap.py            # one line per shared file
    python3 -I docs/audits/2026-12-15/overlap.py --hunks    # and what each ticket says it edits

It reads the `Files:` paragraph of every ticket in
`docs/tickets/audit-fix-NN-*/` (and the Files cell of the README row, for a
path the ticket abridges). The text in round brackets after a path is taken as
the hunk. A path that does not exist at the base commit is marked `new`. A
path the ticket names only to say "not edited" or "run only" is left out.
Close-out files (CHANGELOG.md, README.md, ARCHITECTURE.md, AGENTS.md, docs/)
are left out: every close-out edits them, each adds its own lines.
Python 3 standard library only.
"""
import re, sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WAVES = {"A": ["01", "02"], "B": ["03", "04", "05"], "C": ["06", "07", "08", "09"], "D": ["10", "11", "12"]}
ITEM = re.compile(r"\*{0,2}`([A-Za-z0-9_.{},*/-]+)`\*{0,2}(?:\s*\(((?:[^()]|\([^()]*\))*)\))?")
EXT = re.compile(r"\.(rs|mjs|cjs|js|ts|json|toml|lock|sh|ps1|tsv|lua|html|css|java|kts|yml|xml|md|patch|py)$")
SKIP = re.compile(r"^(CHANGELOG|README|ARCHITECTURE|AGENTS)\.md$|^docs/")

def expand(p):
    m = re.search(r"\{([^}]*)\}", p)
    if not m:
        return [p]
    return [x for a in m.group(1).split(",") for x in expand(p[:m.start()] + a.strip() + p[m.end():])]

def items(text):
    for m in ITEM.finditer(text):
        after = text[m.end(1):m.end() + 40]
        sentence = re.split(r"\.(?:\s|$)", text[m.end():], maxsplit=1)[0]
        if re.search(r"NOT edited|not edited|run only", after) or "are not edited" in sentence:
            continue                # named to say that the ticket does not edit it
        for p in expand(m.group(1)):
            if EXT.search(p) and ("/" in p or p in ("Cargo.toml", "Cargo.lock", "build.lua", "install.sh", "install.ps1")) \
                    and not SKIP.search(p) and "*" not in p:
                yield p, " ".join((m.group(2) or "").split())

edits = defaultdict(lambda: defaultdict(dict))   # path -> PR -> ticket -> hunk
for d in sorted((ROOT / "docs/tickets").glob("audit-fix-[0-9][0-9]-*")):
    nn = d.name.split("-")[2]
    rows = {m.group(1): l for l in (d / "README.md").read_text().splitlines()
            for m in [re.match(r"\| (\d\d) \| ", l)] if m and len(l.split(" | ")) >= 6}
    for f in sorted(d.glob("[0-9][0-9]-*.md")):
        t = f.name[:2]
        m = re.search(r"^\*{0,2}Files\b.*?(?=\n\s*\n|\n- \[|\Z)", f.read_text(), flags=re.M | re.S)
        for src in (m.group(0) if m else "", " | ".join(rows.get(t, "").split(" | ")[5:])):
            for p, hunk in items(src):
                if not edits[p][nn].get(t):
                    edits[p][nn][t] = hunk

hunks = "--hunks" in sys.argv
for wave, prs in WAVES.items():
    shared = {p: {nn: e[nn] for nn in prs if nn in e} for p, e in edits.items()}
    shared = {p: e for p, e in shared.items() if len(e) > 1}
    print(f"## Wave {wave} ({', '.join(prs)}): {len(shared)} shared files")
    for p in sorted(shared):
        new = "" if (ROOT / p).exists() else " (new)"
        print(f"{p}{new}: " + " | ".join(f"PR {nn}: {','.join(sorted(ts))}" for nn, ts in sorted(shared[p].items())))
        if hunks:
            for nn, ts in sorted(shared[p].items()):
                for t, h in sorted(ts.items()):
                    print(f"    {nn}/{t}: {h or '(no hunk named)'}")

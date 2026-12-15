#!/usr/bin/env python3
"""Global coverage check of the audit-fix plan (12 PRs).

Run from the repository root:  python3 -I docs/audits/2026-12-15/coverage.py

Reads `all-bugs.tsv`, the bug lists of `ROOT-CAUSE-PLAN.md` (foundations,
singletons, #227, duplicate ledger) and the Findings column of every
`docs/tickets/audit-fix-NN-*/README.md`. It checks that:

- each of the 355 distinct open bugs is in exactly one ticket of one PR,
  is named in that ticket's file and in that PR's spec;
- a merged duplicate is in the same ticket as its primary;
- the 3 bugs fixed by #227, their 3 duplicates and the 2 heading rows are
  in no ticket;
- each bug is in a PR that owns its foundation (F1-F12, or the singletons);
- the severity split of each PR is the sum of its old PRs in section 4 of
  the plan, with the maintainer's two corrections (A5-1 low, S9-3 medium),
  and the "Coverage" line of each README and the count line of each spec
  say the same numbers;
- there are 7 critical bugs in total.

Exit 0 when all hold; exit 1 and one line per problem otherwise.
Python 3 standard library only.
"""
import csv, re, sys
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SEVS = ("critical", "high", "medium", "low")
# The maintainer's corrections to the TSV's severities.
CORRECTED = {"A1/A5/A5-1": "low", "A1/S9/S9-3": "medium"}
EXPECT = dict(rows=394, open=355, critical=7, fixed=3, dups=34, headings=2)
# New PR -> the foundations it may take bugs from ("S" = the 12 singletons).
OWNS = {"01": "F1 F2 F3 F5", "02": "F4", "03": "F1 F2", "04": "F3", "05": "F4 F12", "06": "F5",
        "07": "F7 F8", "08": "F6", "09": "F6", "10": "F9", "11": "F10", "12": "F11 S"}
# New PR -> (bugs, C, H, M, L): the sum of its old PRs in section 4, after the two corrections.
SPLIT = {"01": (27, 5, 3, 12, 7), "02": (19, 2, 7, 8, 2), "03": (37, 0, 3, 25, 9),
         "04": (24, 0, 2, 17, 5), "05": (25, 0, 2, 23, 0), "06": (32, 0, 2, 20, 10),
         "07": (33, 0, 2, 18, 13), "08": (15, 0, 5, 10, 0), "09": (40, 0, 9, 25, 6),
         "10": (43, 0, 1, 28, 14), "11": (31, 0, 2, 20, 9), "12": (29, 0, 0, 21, 8)}

rows = {f"{r['audit']}/{r['report']}/{r['id']}": r for r in
        csv.DictReader((HERE / "all-bugs.tsv").open(), delimiter="\t", quoting=csv.QUOTE_NONE)}
sev = {k: CORRECTED.get(k, r["severity"]) for k, r in rows.items()}
problems = []

# --- what the plan says ----------------------------------------------------
TICK = re.compile(r"`((?:A1|B1|B2)/[^/`\s]+/[^/`\s]+)`")
plan = (HERE / "ROOT-CAUSE-PLAN.md").read_text()
sec3a = plan.split("### 3A. Bugs")[1].split("### 3B. Performance")[0]
strip_dups = lambda s: re.sub(r"\*?\(\+dups? [^)]+\)\*?", "", s)
fixed = [TICK.findall(strip_dups(l))[0] for l in
         sec3a.split("#### Already Fixed")[1].split("- **In-review")[0].splitlines()
         if l.strip().startswith("- `")]
sec2 = plan.split("## 2. The 12 Foundations")[1].split("## 3. Built on the Foundations")[0]
parts = re.split(r"^### (F\d+) — ", sec2, flags=re.M)
owner = {}                         # bug id -> "F1".."F12" or "S"
for i in range(1, len(parts), 2):
    for l in parts[i + 1].split("- **IDs closed")[1].split("- **Property test")[0].splitlines()[1:]:
        for k in TICK.findall(strip_dups(l)):
            owner[k] = parts[i]
for l in sec3a.split("#### The 12 True Singletons")[1].split("#### Reconciled")[0].splitlines():
    if l.startswith("| `"):
        owner[TICK.findall(l)[0]] = "S"
ledger = sec3a.split("#### Reconciled Duplicate Ledger")[1]
dups = {}
for l in ledger.splitlines():
    if l.startswith("| `"):
        c = [x.strip() for x in l.strip("|").split("|")]
        for j in (0, 3):
            if j + 1 < len(c) and TICK.search(c[j]):
                dups[TICK.search(c[j]).group(1)] = TICK.search(c[j + 1]).group(1)
headings = [k for k, r in rows.items() if not r["severity"]]
open_bugs = set(rows) - set(fixed) - set(dups) - set(headings)

for name, got in (("rows", len(rows)), ("open", len(open_bugs)), ("fixed", len(fixed)),
                  ("dups", len(dups)), ("headings", len(headings))):
    if got != EXPECT[name]:
        problems.append(f"expected {EXPECT[name]} {name}, the TSV and the plan give {got}")
for d, p in dups.items():
    if p not in open_bugs and p not in fixed:
        problems.append(f"duplicate {d}: its primary {p} is not a canonical bug")
if set(owner) != open_bugs:
    problems.append(f"the plan's foundation and singleton lists differ from the open bugs: "
                    f"{sorted(set(owner) ^ open_bugs)}")

# --- what the tickets say --------------------------------------------------
LOOSE = re.compile(r"(?:A1|B1|B2)/[A-Za-z0-9]+/[A-Za-z0-9_-]+")
named = lambda k, text: re.search(re.escape(k) + r"(?![A-Za-z0-9_-])", text) is not None
where = defaultdict(list)          # bug id -> [(PR, ticket)]
claims = {}                        # PR -> {"README": (bugs, C, H, M, L), "spec": ...}
CLAIM = re.compile(r"(\d+)\s+distinct(?:\s+bugs)?\s*[:(]\s*(\d+)\s+critical,\s+(\d+)\s+high,\s+(\d+)\s+medium,\s+(\d+)\s+low")
tickets = Counter()                # PR -> ticket rows
for d in sorted((ROOT / "docs/tickets").glob("audit-fix-[0-9][0-9]-*")):
    nn = d.name.split("-")[2]
    spec = next((ROOT / "docs/specs").glob(f"audit-fix-{nn}-*.md")).read_text()
    readme = (d / "README.md").read_text()
    claims[nn] = {n: tuple(map(int, m.groups())) for n, t in (("README", readme), ("spec", spec))
                  for m in [CLAIM.search(t)] if m}
    if "README" not in claims[nn]:
        problems.append(f"PR {nn}: the README has no Coverage line with the severity split")
    for l in readme.splitlines():
        m = re.match(r"\| (\d\d) \| ", l)
        if not m:
            continue
        cells = l.split(" | ")
        if len(cells) < 6:
            continue                # a wave or lane table, not the ticket table
        tickets[nn] += 1
        f = d / next((x.name for x in d.glob(f"{m.group(1)}-*.md")), "?")
        text = f.read_text() if f.is_file() else ""
        if not text:
            problems.append(f"PR {nn} ticket {m.group(1)}: no ticket file")
        for k in dict.fromkeys(LOOSE.findall(cells[2])):
            where[k].append((nn, m.group(1)))
            if k not in rows:
                problems.append(f"PR {nn} ticket {m.group(1)}: {k} is not a row of all-bugs.tsv")
            else:
                if not named(k, text):
                    problems.append(f"PR {nn} ticket {m.group(1)}: {k} is in the README but not in {f.name}")
                if not named(k, spec):
                    problems.append(f"PR {nn}: {k} is in ticket {m.group(1)} but not in the spec")
                o = owner.get(dups.get(k, k))
                if o and o not in OWNS[nn].split():
                    problems.append(f"PR {nn} ticket {m.group(1)}: {k} belongs to {o}, which PR {nn} does not own")

for k in sorted(open_bugs):
    if len(where[k]) != 1:
        problems.append(f"open bug {k} ({sev[k]}) is in {len(where[k])} tickets: {where[k]}")
for k in fixed:
    if where.get(k):
        problems.append(f"{k} is fixed by #227 but is planned in {where[k]}")
for k in headings:
    if where.get(k):
        problems.append(f"{k} is a heading row, not a bug, but is in {where[k]}")
for d, p in dups.items():
    if p in fixed:
        if where.get(d):
            problems.append(f"duplicate {d} of the #227 bug {p} is planned in {where[d]}")
    elif where.get(d) and where[d] != where.get(p):
        problems.append(f"duplicate {d} is in {where[d]}, its primary {p} in {where.get(p)}")
    elif not where.get(d):
        problems.append(f"duplicate {d} is not named beside its primary {p} {where.get(p)}")

# --- the table -------------------------------------------------------------
print(f"all-bugs.tsv: {len(rows)} rows = {len(open_bugs)} open bugs + {len(fixed)} fixed by #227 "
      f"+ {len(dups)} merged duplicates + {len(headings)} heading rows")
print("| PR | Tickets | Bugs | C | H | M | L | Duplicates beside a primary |")
print("|---|---:|---:|---:|---:|---:|---:|---:|")
total = Counter()
for nn in sorted(tickets):
    mine = [k for k in open_bugs if [w[0] for w in where[k]] == [nn]]
    c = Counter(sev[k] for k in mine)
    nd = sum(1 for d in dups if where.get(d) and where[d][0][0] == nn)
    total.update(c); total["bugs"] += len(mine); total["tickets"] += tickets[nn]; total["dups"] += nd
    got = (len(mine), *(c[s] for s in SEVS))
    if got != SPLIT[nn]:
        problems.append(f"PR {nn}: the tickets hold {got} (bugs, C, H, M, L), section 4 gives {SPLIT[nn]}")
    for n, claim in claims[nn].items():
        if claim != got:
            problems.append(f"PR {nn}: its {n} says {claim} (bugs, C, H, M, L), the tickets hold {got}")
    print(f"| {nn} | {tickets[nn]} | {len(mine)} | " + " | ".join(str(c[s]) for s in SEVS) + f" | {nd} |")
print(f"| all | {total['tickets']} | {total['bugs']} | " + " | ".join(str(total[s]) for s in SEVS)
      + f" | {total['dups']} |")
if total["critical"] != EXPECT["critical"]:
    problems.append(f"expected {EXPECT['critical']} critical bugs, the tickets hold {total['critical']}")
if len(tickets) != 12:
    problems.append(f"expected 12 ticket folders, found {len(tickets)}")
for p in problems:
    print("PROBLEM:", p)
said = sum(len(v) for v in claims.values())
print(f"OK: every open bug is in exactly one ticket of one PR; {said} count lines of READMEs and specs agree"
      if not problems else f"{len(problems)} problems")
sys.exit(1 if problems else 0)

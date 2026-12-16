# Audit 2026-12-15

Two audits by 35 agents, collected in issue #228: 394 rows, 355 distinct
open bugs after #227.

- [all-bugs.tsv](all-bugs.tsv): one row per finding (audit, report, id,
  severity, likelihood, effort, known, where, title, root cause).
- [ROOT-CAUSE-PLAN.md](ROOT-CAUSE-PLAN.md): the twelve foundations the bugs
  share, and the first PR sequence. The fix plan that replaced its sequence
  is [docs/tickets/audit-fix/README.md](../../tickets/audit-fix/README.md).
- [coverage.py](coverage.py): checks that every open bug is in exactly one
  ticket. Run it from the repository root with `python3 -I`.
- [overlap.py](overlap.py): lists the files two PRs of one wave both edit.

`$SP` in the plan and the tickets names the audit's local scratch folder,
which held the agents' full reports and repro scripts. It is not committed.
Each ticket's red test is the repro that stays.

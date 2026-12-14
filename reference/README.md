# Durable reference artifacts

Copied 2026-12-05 from volatile `/tmp/srp-ref/`, `/tmp/srp-ref-report.md` and `/tmp/srp-matrix/`. These files are the source-of-truth facts for the 1:1 rewrite; `/tmp` copies may disappear.

- **Source jar (not copied):** `/tmp/srp-ref/SRParasites-1.10.9.jar`, SHA-256 `91051446401d0a7f346f53fc5f3f07658d4b8b36d22f19f4dfefae511a52f37b` (SRP 1.10.9, Forge 1.12.2).
- `spec/` — recovered JSON facts (`blocks`, `items`, `entities`, `recipes`, `loot`, `advancements`, `structures`, `portability-matrix`), `goal-taxonomy.json`/`.md`, generated `goal-table.rs`, and the two notes.
- `registry/` — recovered id lists, counts and lang value maps (`*.txt`, `counts.tsv`).
- `parity/` — current-vs-reference matrix, id mapping, gap reports and baseline CSVs from `/tmp/srp-matrix/`.
- `srp-ref-report.md` — reference workstream report.

**Excluded deliberately:** the 112 MB jar, decompiled Java classes and extracted assets. They remain only in the volatile extraction; spec facts and id lists are what the rewrite consumes.

**Clean-room statement:** behavior data here (goal taxonomy/table, attributes, recipes, loot, ids) consists of derived facts from decompilation, not copied Java source. Reimplementation is clean-room against these facts. Modrinth marks the project `LicenseRef-All-Rights-Reserved` while the jar bundles MIT licenses; converted game assets need explicit permission before shipping.

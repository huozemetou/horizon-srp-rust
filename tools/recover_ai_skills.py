#!/usr/bin/env python3
"""Recover EntityAISkill rows per registered entity (SRP 1.10.9 corpus).

Replays the class hierarchy like the reference does: constructors root -> leaf,
then initEntityAI leaf -> root while a class calls super. Writes
reference/spec/entity-skills.json. Run with --check to verify.
"""
from __future__ import annotations

import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORPUS = Path(os.path.expanduser("~/.cache/srp-ref/decompiled"))
SPEC = ROOT / "reference/spec/entities.json"
OUT = ROOT / "reference/spec/entity-skills.json"

HEADER = r"\n    (?:public|protected|private)[^\n{;]*\([^;{]*\)\s*(?:throws [\w., ]+)?\{"


def main() -> None:
    check = "--check" in sys.argv[1:]
    classes: dict[str, dict] = {}
    for path in CORPUS.rglob("*.java"):
        src = path.read_text(encoding="utf-8", errors="replace")
        m = __import__("re").search(r"class (\w+)(?:<[^>]*>)?(?:\s+extends\s+([\w.]+))?", src)
        if not m:
            continue
        name, sup = m.group(1), (m.group(2) or "").rsplit(".", 1)[-1]
        headers = [(h.start(), h.group(0)) for h in __import__("re").finditer(HEADER, src)]
        ctor: list[str] = []
        init: list[str] = []
        for occ in __import__("re").finditer(r"new EntityAISkill\(", src):
            method = ""
            for start, text in headers:
                if start > occ.start():
                    break
                method = text
            depth = 1
            i = occ.end()
            while i < len(src) and depth:
                depth += {"(": 1, ")": -1}.get(src[i], 0)
                i += 1
            args = " ".join(src[occ.end():i - 1].split())
            line_start = src.rfind("\n", 0, occ.start()) + 1
            priorities = __import__("re").findall(
                r"func_75776_a\((\d+),", src[line_start:occ.start()]
            )
            priority = priorities[-1] if priorities else "-1"
            row = f"{priority}|{args}"
            if name + "(" in method:
                ctor.append(row)
            elif "func_184651_r" in method:
                init.append(row)
        classes[name] = {
            "extends": sup,
            "ctor": ctor,
            "init": init,
        }

    entities = json.loads(SPEC.read_text(encoding="utf-8"))["entities"]
    rows: dict[str, list[str]] = {}
    for e in entities:
        cls = (e.get("java_class") or "").rsplit(".", 1)[-1]
        if not cls or cls not in classes:
            continue
        chain = []
        cur = cls
        seen = set()
        while cur and cur in classes and cur not in seen:
            chain.append(cur)
            seen.add(cur)
            cur = classes[cur]["extends"]
        collected: list[str] = []
        for name in reversed(chain):
            collected.extend(classes[name]["ctor"])
        for name in chain:
            info = classes[name]
            collected.extend(info["init"])
            src_has_init = bool(info["init"])
            if src_has_init:
                # Stop at an override that does not call super.
                source = "".join(
                    p.read_text(encoding="utf-8", errors="replace")
                    for p in CORPUS.rglob(name + ".java")
                )
                if "super.func_184651_r" not in source:
                    break
        if collected:
            rows[e["id"]] = collected

    spec = {
        "schema": 1,
        "generator": "tools/recover_ai_skills.py",
        "corpus": "SRP 1.10.9 decompiled (outside the repo)",
        "entities_with_skill": len(rows),
        "rows": rows,
    }
    text = json.dumps(spec, indent=2, sort_keys=True) + "\n"
    if check:
        if not OUT.is_file() or OUT.read_text(encoding="utf-8") != text:
            print("entity-skills.json is stale", file=sys.stderr)
            raise SystemExit(1)
        print("ok")
        return
    OUT.write_text(text, encoding="utf-8")
    print("entities_with_skill", len(rows), "rows", sum(len(v) for v in rows.values()))


if __name__ == "__main__":
    main()

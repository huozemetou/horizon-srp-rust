#!/usr/bin/env python3
"""Recover SRP 1.10.9 block/item properties from the decompiled Java corpus.

Deterministic, clean-room extraction: parses SRPBlocks.java registrations
(:502-854), the SRP block class constructors/setters, SRPItems.java
registrations (:368-787) and the SRP item class constructors, and fills only
Java-evidenced values into reference/spec/blocks.json and items.json.

Rows, their order and the {value,status,source} record shape are preserved:
existing values are corrected in place and new fields are appended.

Usage:
  python3 tools/recover_block_item_properties.py           # write spec
  python3 tools/recover_block_item_properties.py --check   # exit 1 if stale
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "reference" / "spec"
JAR = ROOT / "reference" / "SRParasites-1.10.9.jar"
DECOMP = (
    Path.home()
    / ".cache"
    / "srp-ref"
    / "decompiled"
    / "com"
    / "dhanantry"
    / "scapeandrunparasites"
)
SRP_BLOCKS = DECOMP / "init" / "SRPBlocks.java"
SRP_ITEMS = DECOMP / "init" / "SRPItems.java"
SRP_CONFIG = DECOMP / "util" / "config" / "SRPConfig.java"

# 1.12 Block defaults (Block.java field initialisers).
DEFAULT_HARDNESS = 5.0
DEFAULT_RESISTANCE = 10.0
DEFAULT_SOUND = "SoundType.field_185851_d"
DEFAULT_FRICTION = 0.6

# Materials whose blocks need the right tool to drop (Material.isToolNotRequired false).
TOOL_MATERIALS = {
    "Material.field_151576_e",  # ROCK
    "Material.field_151573_f",  # IRON
    "Material.field_151574_g",  # ANVIL
}

# Vanilla SoundType srg field -> vanilla block whose sounds it is.
SOUND_BLOCKS = {
    "SoundType.field_185848_a": "minecraft:oak_planks",  # WOOD
    "SoundType.field_185849_b": "minecraft:sand",  # SAND
    "SoundType.field_185850_c": "minecraft:grass_block",  # GRASS
    "SoundType.field_185851_d": "minecraft:stone",  # STONE
    "SoundType.field_185852_e": "minecraft:iron_block",  # METAL
    "SoundType.field_185853_f": "minecraft:glass",  # GLASS
    "SoundType.field_185854_g": "minecraft:white_wool",  # WOOL
    "SoundType.field_185855_h": "minecraft:anvil",  # ANVIL
    "SoundType.field_185856_i": "minecraft:snow_block",  # SNOW
    "SoundType.field_185857_j": "minecraft:ladder",  # LADDER
    "SoundType.field_185858_k": "minecraft:short_grass",  # PLANT
    "SoundType.field_185859_l": "minecraft:slime_block",  # SLIME
}

# SRP custom SoundType -> nearest vanilla block (no 1:1 sound set in Horizon).
SRP_SOUND_BLOCKS = {
    "SRPSoundTypes.FLESH": "minecraft:slime_block",
    "SRPSoundTypes.FLESH_LIGHT": "minecraft:honey_block",
    "SRPSoundTypes.HEART": "minecraft:slime_block",
    "SRPSoundTypes.PURIFIER": "minecraft:iron_block",
    "SRPSoundTypes.LURE": "minecraft:amethyst_block",
    "SRPSoundTypes.BECKON": "minecraft:sculk",
    "SRPSoundTypes.SOIL": "minecraft:gravel",
    "SRPSoundTypes.VOMIT": "minecraft:slime_block",
    "SRPSoundTypes.TUNNEL": "minecraft:gravel",
}

# Potion srg field -> vanilla effect id (only fields the corpus uses).
POTION_EFFECTS = {
    "MobEffects.field_76422_e": "minecraft:jump_boost",
    "MobEffects.field_76424_c": "minecraft:speed",
    "MobEffects.field_76421_d": "minecraft:slowness",
    "MobEffects.field_76431_k": "minecraft:nausea",
    "MobEffects.field_76438_s": "minecraft:hunger",
    "MobEffects.field_76419_f": "minecraft:haste",
}

STRUCTURAL_KINDS = ("stairs", "slabhalf", "slabdouble", "wallstairs")


# --------------------------------------------------------------------------
# Java text helpers
# --------------------------------------------------------------------------


def split_args(s: str) -> list[str]:
    out: list[str] = []
    depth = 0
    cur = ""
    instr = False
    esc = False
    for c in s:
        if instr:
            cur += c
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                instr = False
            continue
        if c == '"':
            instr = True
            cur += c
        elif c in "([{":
            depth += 1
            cur += c
        elif c in ")]}":
            depth -= 1
            cur += c
        elif c == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += c
    if cur.strip():
        out.append(cur.strip())
    return out


def match_brace(text: str, start: int) -> int:
    depth = 0
    i = start
    instr = esc = linecom = blockcom = False
    while i < len(text):
        c = text[i]
        n = text[i + 1] if i + 1 < len(text) else ""
        if linecom:
            if c == "\n":
                linecom = False
        elif blockcom:
            if c == "*" and n == "/":
                blockcom = False
                i += 1
        elif instr:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                instr = False
        else:
            if c == "/" and n == "/":
                linecom = True
                i += 1
            elif c == "/" and n == "*":
                blockcom = True
                i += 1
            elif c == '"':
                instr = True
            elif c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    return i
        i += 1
    return -1


def match_paren(text: str, start: int) -> int:
    depth = 0
    i = start
    instr = esc = False
    while i < len(text):
        c = text[i]
        if instr:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                instr = False
        else:
            if c == '"':
                instr = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    return i
        i += 1
    return -1


def strip_casts(expr: str) -> str:
    e = expr.strip()
    while e.startswith("("):
        depth = 0
        end = None
        for i, c in enumerate(e):
            if c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    end = i
                    break
        if end is None:
            break
        inside = e[1:end]
        rest = e[end + 1 :].strip()
        if re.fullmatch(r"[\w.$\[\]]+", inside) and rest:
            e = rest
        else:
            break
    return e


# --------------------------------------------------------------------------
# Java class model
# --------------------------------------------------------------------------


class JavaClass:
    def __init__(self, path: Path):
        self.path = path
        self.text = path.read_text(encoding="utf-8", errors="replace")
        cls = [
            (m.start(), m.group(1), m.group(2) or "")
            for m in re.finditer(
                r"\bclass\s+(\w+)(?:\s+extends\s+([\w.]+))?", self.text
            )
        ]
        self.name = cls[0][1] if cls else path.stem
        self.declared = [(name, ext.split(".")[-1]) for _, name, ext in cls]
        self.extends_by_class = dict(self.declared)
        self.ctors_by_class: dict[str, list[dict]] = {}
        declared_names = {name for name, _ in self.declared}
        for m in re.finditer(
            r"(public|protected|private)\s+(\w+)\s*\(([^)]*)\)\s*\{", self.text
        ):
            cname = m.group(2)
            if cname not in declared_names:
                continue
            owner = self.declared[0][0]
            for pos, name, _ext in cls:
                if pos < m.start():
                    owner = name
            params = []
            for p in split_args(m.group(3)):
                p = re.sub(r"@\w+(\([^)]*\))?", "", p).strip()
                toks = p.split()
                if len(toks) >= 2:
                    params.append(toks[-1])
                elif toks:
                    params.append(toks[0])
            bstart = m.end() - 1
            bend = match_brace(self.text, bstart)
            self.ctors_by_class.setdefault(owner, []).append(
                {"params": params, "body": self.text[bstart : bend + 1]}
            )
        self.fields: dict[str, str] = {}
        for fm in re.finditer(
            r"(?:^|\n)\s*(?:public\s+|private\s+|protected\s+)?(?:static\s+)?(?:final\s+)?"
            r"[\w<>\[\].]+\s+(\w+)\s*=\s*([^;]+);",
            self.text,
        ):
            self.fields.setdefault(fm.group(1), fm.group(2).strip())
        self.methods: dict[str, list[dict]] = {}
        for mm in re.finditer(r"\b(\w+)\s*\(([^;{}]*)\)\s*\{", self.text):
            name = mm.group(1)
            if name in (
                "if",
                "for",
                "while",
                "switch",
                "catch",
                "synchronized",
                "try",
            ):
                continue
            bstart = mm.end() - 1
            bend = match_brace(self.text, bstart)
            if bend < 0:
                continue
            params = []
            for p in split_args(mm.group(2)):
                p = re.sub(r"@\w+(\([^)]*\))?", "", p).strip()
                toks = p.split()
                if len(toks) >= 2:
                    params.append(toks[-1])
                elif toks:
                    params.append(toks[0])
            self.methods.setdefault(name, []).append(
                {"params": params, "body": self.text[bstart : bend + 1]}
            )

    def source(self) -> str:
        try:
            rel = self.path.relative_to(DECOMP)
        except ValueError:
            rel = Path(self.path.name)
        return "/" + rel.as_posix()


CLASSES: dict[str, JavaClass] = {}
for _p in sorted(DECOMP.rglob("*.java")):
    _c = JavaClass(_p)
    for _name, _ext in _c.declared:
        CLASSES.setdefault(_name, _c)
        CLASSES[_name].extends_by_class.setdefault(_name, _ext)


# --------------------------------------------------------------------------
# Expression evaluator (Java subset: literals, identifiers, + - * /)
# --------------------------------------------------------------------------


class Tok:
    def __init__(self, s: str):
        self.s = s
        self.i = 0

    def ws(self) -> None:
        while self.i < len(self.s) and self.s[self.i].isspace():
            self.i += 1

    def take(self):
        self.ws()
        if self.i >= len(self.s):
            return None
        c = self.s[self.i]
        if c in "+-*/.,":
            self.i += 1
            return ("op", c)
        if c == '"':
            j = self.i + 1
            out = ""
            while j < len(self.s):
                if self.s[j] == "\\":
                    out += self.s[j + 1]
                    j += 2
                    continue
                if self.s[j] == '"':
                    break
                out += self.s[j]
                j += 1
            self.i = j + 1
            return ("str", out)
        if c.isdigit():
            m = re.match(r"\d+(?:\.\d+)?[fFdDlL]?", self.s[self.i :])
            self.i += m.end()
            return ("num", m.group(0))
        if c.isalpha() or c in "_$":
            m = re.match(r"[A-Za-z_$][\w$]*", self.s[self.i :])
            self.i += m.end()
            return ("id", m.group(0))
        self.i += 1
        return ("op", c)


class Evaluator:
    def __init__(self, text: str, env: dict):
        self.t = Tok(text)
        self.env = env
        self.look = None

    def peek(self):
        if self.look is None:
            self.look = self.t.take()
        return self.look

    def pop(self):
        v = self.peek()
        self.look = None
        return v

    def atom(self):
        tok = self.pop()
        if tok is None:
            raise ValueError("eof")
        if tok == ("op", "-"):
            v = self.atom()
            return -v if isinstance(v, (int, float)) else f"-{v}"
        if tok == ("op", "+"):
            return self.atom()
        kind, val = tok
        if kind == "str":
            return val
        if kind == "num":
            v = val.rstrip("fFdDlL")
            return float(v) if "." in v else int(v)
        if kind == "id":
            if val in ("true", "false"):
                return val == "true"
            if val == "null":
                return None
            if val == "new":
                typ = self.pop()[1]
                name = ""
                while self.peek() == ("op", "."):
                    self.pop()
                    name += "." + self.pop()[1]
                args = ""
                if self.peek() == ("op", "("):
                    self.pop()
                    depth = 1
                    cur = ""
                    while depth:
                        q = self.pop()
                        if q is None:
                            break
                        if q == ("op", "("):
                            depth += 1
                        elif q == ("op", ")"):
                            depth -= 1
                            if depth == 0:
                                break
                        cur += str(q[1])
                    args = cur
                return "new " + typ + name + "(" + args + ")"
            path = val
            while self.peek() == ("op", "."):
                self.pop()
                nxt = self.pop()
                if nxt and nxt[0] == "id":
                    path += "." + nxt[1]
                else:
                    break
            if path in self.env:
                return self.env[path]
            return path
        if tok == ("op", "("):
            inner = self.expr()
            if self.peek() == ("op", ")"):
                self.pop()
                return inner
            raise ValueError("paren")
        raise ValueError(str(tok))

    def term(self):
        v = self.atom()
        while True:
            p = self.peek()
            if p in (("op", "*"), ("op", "/")):
                op = self.pop()
                r = self.atom()
                if isinstance(v, (int, float)) and isinstance(r, (int, float)):
                    v = v * r if op[1] == "*" else v / r
                else:
                    v = f"{v}{op[1]}{r}"
            else:
                break
        return v

    def expr(self):
        v = self.term()
        while True:
            p = self.peek()
            if p in (("op", "+"), ("op", "-")):
                op = self.pop()
                r = self.term()
                if isinstance(v, (int, float)) and isinstance(r, (int, float)):
                    v = v + r if op[1] == "+" else v - r
                elif op[1] == "+" and isinstance(v, str) and isinstance(r, str):
                    v = v + r
                else:
                    v = f"{v}{op[1]}{r}"
            else:
                break
        p = self.peek()
        if p and p[0] == "op" and p[1] in "=!<>":
            op = self.pop()[1]
            if op in ("=", "!") and self.peek() == ("op", "="):
                self.pop()
                op += "="
            r = self.term()
            if op == "==":
                v = v == r
            elif op == "!=":
                v = v != r
            else:
                try:
                    v = {">": v > r, "<": v < r, ">=": v >= r, "<=": v <= r}[op]
                except Exception:
                    v = f"{v}{op}{r}"
        if self.peek() == ("op", "?"):
            self.pop()
            a = self.expr()
            if self.peek() == ("op", ":"):
                self.pop()
            b = self.expr()
            if v is True:
                return a
            if v is False:
                return b
            return f"{v}?{a}:{b}"
        return v


def eval_expr(text, env: dict):
    if not isinstance(text, str):
        return text
    try:
        return Evaluator(strip_casts(text), env).expr()
    except Exception:
        return strip_casts(text)


# --------------------------------------------------------------------------
# Constructor-chain interpreter
# --------------------------------------------------------------------------

SETTERS = {
    "func_149711_c": "hardness",
    "func_149752_b": "resistance",
    "func_149715_a": "light_level",
    "func_149672_a": "sound",
    "func_149713_g": "light_opacity",
    "func_149675_a": "tick_random",
    "func_149647_a": "creative_tab",
    "func_149722_s": "unbreakable",
    "setHarvestLevel": "harvest",
    "func_149663_c": "translation_key",
    "setHardness": "hardness",
    "setResistance": "resistance",
    "setLightLevel": "light_level",
    "setSoundType": "sound",
    "setLightOpacity": "light_opacity",
    "setTickRandomly": "tick_random",
    "setCreativeTab": "creative_tab",
    "setBlockUnbreakable": "unbreakable",
    "func_77625_d": "max_stack",
    "func_77656_e": "max_damage",
    "func_77848_i": "always_edible",
    "setContainerItem": "container_item",
}


def new_facts() -> dict:
    return {"_prov": {}}


def record(facts: dict, key, value, source: str) -> None:
    facts[key] = value
    facts["_prov"][key] = source


def conditional_ranges(body: str) -> list[tuple[int, int, str, bool]]:
    ranges = []
    for m in re.finditer(r"\bif\s*\(", body):
        par = body.index("(", m.end() - 1)
        pend = match_paren(body, par)
        cond = body[par + 1 : pend]
        j = pend + 1
        while j < len(body) and body[j].isspace():
            j += 1
        if j < len(body) and body[j] == "{":
            end = match_brace(body, j)
        else:
            end = body.find(";", j)
        ranges.append((j, end, cond, False))
        k = end + 1
        while k < len(body) and body[k].isspace():
            k += 1
        if body.startswith("else", k):
            k += 4
            while k < len(body) and body[k].isspace():
                k += 1
            if k < len(body) and body[k] == "{":
                eend = match_brace(body, k)
            else:
                eend = body.find(";", k)
            ranges.append((k, eend, cond, True))
    return ranges


def process_body(
    cls: JavaClass,
    clsname: str,
    body: str,
    local: dict,
    facts: dict,
    depth: int,
    refs: dict | None,
) -> None:
    src = cls.source()
    conds = conditional_ranges(body)

    def active(pos: int) -> bool:
        for start, end, cond, negated in conds:
            if start <= pos <= end:
                v = eval_expr(cond, local)
                if negated:
                    if v is True:
                        return False
                elif v is False:
                    return False
        return True

    tokens = []
    for m in re.finditer(r"(?:this\.)?([A-Za-z_]\w*)\s*\(", body):
        name = m.group(1)
        if name in ("if", "for", "while", "switch", "catch", "return", "new"):
            continue
        pre = body[: m.start()].rstrip()
        if pre.endswith(".") and not pre.endswith("this."):
            continue
        par = body.index("(", m.start())
        end = match_paren(body, par)
        tokens.append((m.start(), "call", name, body[par + 1 : end]))
    for m in re.finditer(r"(?:this\.)?(\w+)\s*=\s*([^;]+);", body):
        pre = body[: m.start()].rstrip()
        if pre.endswith(".") and not pre.endswith("this."):
            continue
        tokens.append((m.start(), "assign", m.group(1), m.group(2)))
    tokens.sort()
    for pos, kind, name, argtext in tokens:
        if not active(pos):
            continue
        if kind == "assign":
            v = eval_expr(argtext, local)
            if name == "field_149784_t":
                record(facts, "light", v, src)
            elif name == "field_149765_bK":
                record(facts, "friction", v, src)
            elif name == "field_149783_u":
                record(facts, "tick_random", v, src)
            elif name == "field_77777_bU":
                record(facts, "max_stack", v, src)
            else:
                facts.setdefault("_fields", {})[name] = v
            continue
        if name in ("this", "super"):
            sub_args = split_args(argtext)
            if name == "this":
                resolve_ctor(clsname, sub_args, local, facts, depth + 1, refs)
            else:
                sup = cls.extends_by_class.get(clsname, "")
                if sup in CLASSES:
                    resolve_ctor(sup, sub_args, local, facts, depth + 1, refs)
                else:
                    record(facts, "root", sup, src)
                    vals = [eval_expr(a, local) for a in sub_args]
                    record(facts, "root_args", vals, src)
                    for v in vals:
                        if isinstance(v, str) and "Material" in v:
                            facts.setdefault("material", v)
                            facts["_prov"].setdefault("material", src)
                        elif (
                            isinstance(v, str)
                            and refs
                            and v in refs
                            and refs[v].get("material")
                        ):
                            facts.setdefault("material", refs[v]["material"])
                            facts["_prov"].setdefault(
                                "material", refs[v]["_prov"].get("material", src)
                            )
        elif name == "setRegistryName":
            sub_args = split_args(argtext)
            vals = [eval_expr(a, local) for a in sub_args]
            rn = vals[-1]
            if isinstance(rn, str) and rn.startswith("new ResourceLocation("):
                inner = rn[len("new ResourceLocation(") :].rstrip(")")
                rn = eval_expr(split_args(inner)[-1], local)
            record(facts, "registry_name", rn, src)
        elif name in SETTERS:
            key = SETTERS[name]
            sub_args = split_args(argtext)
            vals = [eval_expr(a, local) for a in sub_args]
            if key == "harvest":
                record(
                    facts,
                    "harvest",
                    (vals[0], vals[1] if len(vals) > 1 else None),
                    src,
                )
            elif key == "light_level":
                record(facts, "light_level", vals[0], src)
            elif key == "sound" and vals and not isinstance(vals[0], bool):
                record(facts, "sound", vals[0], src)
            elif key in (
                "hardness",
                "resistance",
                "light_opacity",
                "friction",
                "tick_random",
                "sound",
                "max_stack",
                "max_damage",
                "always_edible",
                "container_item",
            ):
                if vals:
                    record(facts, key, vals[0], src)
            elif key == "unbreakable":
                record(facts, "hardness", -1, src)
        elif name == "setToolStats":
            sub_args = split_args(argtext)
            vals = [eval_expr(a, local) for a in sub_args]
            record(facts, "harvest", (vals[0], vals[1] if len(vals) > 1 else None), src)
        elif name in cls.methods and depth < 12:
            sub_args = split_args(argtext)
            for meth in cls.methods[name]:
                if len(meth["params"]) == len(sub_args):
                    meth_local = dict(local)
                    for p, a in zip(meth["params"], sub_args):
                        meth_local[p] = eval_expr(a, local)
                    process_body(
                        cls, clsname, meth["body"], meth_local, facts, depth + 1, refs
                    )
                    break


def resolve_ctor(
    clsname: str,
    args: list[str],
    env: dict,
    facts: dict,
    depth: int = 0,
    refs: dict | None = None,
) -> None:
    if depth > 24 or clsname not in CLASSES:
        return
    cls = CLASSES[clsname]
    ctor = None
    for c in cls.ctors_by_class.get(clsname, []):
        if len(c["params"]) == len(args):
            ctor = c
            break
    if ctor is None:
        return
    local = dict(env)
    for p, a in zip(ctor["params"], args):
        local[p] = eval_expr(a, env)
    process_body(cls, clsname, ctor["body"], local, facts, depth, refs)


def instance_facts(classname: str, args: list[str], refs: dict | None) -> dict:
    facts = new_facts()
    resolve_ctor(classname.split(".")[-1], args, {}, facts, 0, refs)
    return facts


# --------------------------------------------------------------------------
# SRPBlocks.java registrations
# --------------------------------------------------------------------------


def parse_registrations(path: Path, start: int, end: int) -> list[dict]:
    lines = path.read_text(encoding="utf-8").splitlines()
    buf = "\n".join(lines[start - 1 : end])
    regs = []
    for m in re.finditer(r"(\w+)\s*=\s*new\s+([\w.]+)\s*\(", buf):
        var = m.group(1)
        cls = m.group(2)
        par = buf.index("(", m.end() - 1)
        pend = match_paren(buf, par)
        expr = buf[par + 1 : pend]
        j = pend + 1
        chain = []
        while True:
            cm = re.match(r"\s*\.\s*(\w+)\s*\(", buf[j:])
            if not cm:
                break
            cp = buf.index("(", j + cm.end() - 1)
            cend = match_paren(buf, cp)
            chain.append((cm.group(1), buf[cp + 1 : cend]))
            j = cend + 1
        regs.append(
            {"var": var, "class": cls, "args": split_args(expr), "chain": chain}
        )
    return regs


def static_env(path: Path) -> dict:
    env: dict = {}
    for m in re.finditer(r"(\w+)\s*=\s*([^;]+);", path.read_text(encoding="utf-8")):
        name, rhs = m.group(1), m.group(2).strip()
        if re.fullmatch(r"[\w.]+", rhs) or re.match(
            r"new\s+(MaterialLiquid|Material)\s*\(", rhs
        ):
            env[name] = rhs
    return env


def apply_chain(facts: dict, chain: list[tuple[str, str]], env: dict) -> None:
    for name, argtext in chain:
        if name in SETTERS:
            key = SETTERS[name]
            vals = [eval_expr(a, env) for a in split_args(argtext)]
            if key == "light_level":
                record(facts, "light_level", vals[0], "SRPBlocks.java")
            elif key in (
                "hardness",
                "resistance",
                "friction",
                "tick_random",
                "sound",
                "max_stack",
            ):
                record(facts, key, vals[0], "SRPBlocks.java")
            elif key == "harvest":
                record(facts, "harvest", (vals[0], vals[1]), "SRPBlocks.java")


def block_instances() -> dict[str, dict]:
    env = static_env(SRP_BLOCKS)
    regs = parse_registrations(SRP_BLOCKS, 502, 854)
    instances: dict[str, dict] = {}
    for r in regs:
        args = [eval_expr(a, env) for a in r["args"]]
        facts = instance_facts(r["class"], args, None)
        apply_chain(facts, r["chain"], env)
        facts["_class"] = r["class"].split(".")[-1]
        instances[r["var"]] = facts
    text = SRP_BLOCKS.read_text(encoding="utf-8")
    for m in re.finditer(
        r"(?:\(\([\w.]+\))?(\w+)(?:\))?\.(setHarvestLevel|func_149752_b|func_149711_c|func_149672_a)\s*\(([^;]*)\)\s*;",
        text,
    ):
        var, name, argtext = m.group(1), m.group(2), m.group(3)
        facts = instances.get(var)
        if facts is None:
            continue
        vals = [eval_expr(a, env) for a in split_args(argtext)]
        if name == "setHarvestLevel":
            record(facts, "harvest", (vals[0], vals[1]), "SRPBlocks.java")
        elif name == "func_149752_b":
            record(facts, "resistance", vals[0], "SRPBlocks.java")
        elif name == "func_149711_c":
            record(facts, "hardness", vals[0], "SRPBlocks.java")
        elif name == "func_149672_a":
            record(facts, "sound", vals[0], "SRPBlocks.java")
    # second pass: fill material for stairs/walls from their model block
    resolved = {}
    for var, facts in instances.items():
        resolved[var] = facts
    for var, facts in instances.items():
        if facts.get("material"):
            continue
        args = next(
            (r["args"] for r in regs if r["var"] == var),
            [],
        )
        for a in args:
            for token in re.findall(r"[A-Za-z_]\w*", a):
                if token in resolved and resolved[token].get("material"):
                    facts["material"] = resolved[token]["material"]
                    facts["_prov"]["material"] = resolved[token]["_prov"].get(
                        "material", "SRPBlocks.java"
                    )
                    break
            if facts.get("material"):
                break
    return instances


def blockstate_variants() -> dict[str, set[str]]:
    out: dict[str, set[str]] = {}
    if not JAR.is_file():
        return out
    with zipfile.ZipFile(JAR) as z:
        for name in z.namelist():
            if not name.startswith("assets/srparasites/blockstates/"):
                continue
            if not name.endswith(".json"):
                continue
            base = name.rsplit("/", 1)[-1][:-5]
            try:
                data = json.loads(z.read(name))
            except Exception:
                continue
            vals: set[str] = set()
            keys: set[str] = set()
            for selector in data.get("variants") or {}:
                for clause in selector.split(","):
                    if "=" in clause:
                        k, v = clause.split("=", 1)
                        keys.add(k)
                        vals.add(v)
            for part in data.get("multipart") or []:
                when = part.get("when") or {}
                if isinstance(when, dict):
                    for k, v in when.items():
                        keys.add(k)
                        vals.add(str(v).lower())
            out[base] = {norm(v) for v in vals} | {norm(k) for k in keys}
    return out


def norm(s: str) -> str:
    return s.replace("_", "").lower()


def map_block_ids(spec_ids: list[str], instances: dict[str, dict]) -> dict[str, str]:
    names: dict[str, str] = {}
    for var, facts in instances.items():
        rn = facts.get("registry_name")
        if isinstance(rn, str):
            names.setdefault(rn, var)
    variants = blockstate_variants()
    norm_variants = {norm(k): v for k, v in variants.items()}
    bases = sorted(names, key=len, reverse=True)
    allnorm = {norm(x) for x in names}
    mapped: dict[str, str] = {}
    for sid in spec_ids:
        if sid in names:
            mapped[sid] = names[sid]
            continue
        found = None
        for b in bases:
            if norm(sid) == norm(b):
                found = b
                break
            if not norm(sid).startswith(norm(b)):
                continue
            rest = norm(sid)[len(norm(b)) :]
            vv = norm_variants.get(norm(b), set())
            if rest in vv:
                found = b
                break
            for kind in STRUCTURAL_KINDS:
                stem = rest[: -len(kind)] if rest.endswith(kind) else ""
                if stem and norm(b) + stem in allnorm:
                    found = b
                    break
            if found:
                break
        if not found:
            for kind in STRUCTURAL_KINDS:
                if not norm(sid).endswith(kind):
                    continue
                stem = norm(sid)[: -len(kind)]
                for b in bases:
                    if not norm(b).endswith(kind):
                        continue
                    bpre = norm(b)[: -len(kind)]
                    if stem.startswith(bpre):
                        var = stem[len(bpre) :]
                        if var and var in norm_variants.get(norm(b), set()):
                            found = b
                            break
                if found:
                    break
        if found:
            mapped[sid] = names[found]
    return mapped


# --------------------------------------------------------------------------
# Shapes / state light
# --------------------------------------------------------------------------


def axis_box(expr: str, env: dict):
    m = re.search(r"new\s+AxisAlignedBB\s*\((.*)\)", expr, re.DOTALL)
    if not m:
        return None
    args = split_args(m.group(1))
    if len(args) != 6:
        return None
    vals = [eval_expr(a, env) for a in args]
    if not all(isinstance(v, (int, float)) for v in vals):
        return None
    return [round(float(v), 6) for v in vals]


def class_const_env(cls: JavaClass) -> dict:
    env = {}
    for name, expr in cls.fields.items():
        v = axis_box(expr, env)
        if v is not None:
            env[name] = v
        else:
            simple = eval_expr(expr, env)
            if isinstance(simple, (int, float, str, bool)):
                env[name] = simple
    return env


def recover_shapes(cls: JavaClass) -> tuple[dict | None, dict | None]:
    env = class_const_env(cls)
    outline = collision = None
    for meth, target in (("func_185496_a", "outline"), ("func_180646_a", "collision")):
        boxes = set()
        ok = False
        for method in cls.methods.get(meth, []):
            body = method["body"]
            returns = re.findall(r"return\s+([^;]+);", body)
            if not returns:
                continue
            ok = True
            for r in returns:
                r = r.strip()
                if r in ("field_185506_k", "Block.NULL_AABB"):
                    boxes.add(())
                    continue
                v = env.get(r)
                if isinstance(v, list):
                    boxes.add(tuple(v))
                    continue
                b = axis_box(r, env)
                if b is not None:
                    boxes.add(tuple(b))
                else:
                    ok = False
        if ok and len(boxes) == 1:
            box = list(next(iter(boxes)))
            table = {"default": [box] if box else []}
            if target == "outline":
                outline = table
            else:
                collision = table
    return outline, collision


def recover_state_light(cls: JavaClass) -> dict | None:
    env = class_const_env(cls)
    for method in cls.methods.get("getLightValue", []) + cls.methods.get(
        "func_149748_c", []
    ):
        body = method["body"]
        m = re.search(
            r"func_177229_b\s*\(\s*(?:\(IProperty\))?(\w+)\s*\)\s*(!=\s*false\s*)?\?\s*([^:;]+)\s*:\s*([^;]+);",
            body,
        )
        if not m:
            continue
        prop_field, _neg, a, b = m.groups()
        decl = cls.fields.get(prop_field, "")
        pm = re.search(
            r'func_177716_a\s*\(\s*(?:\([^)]*\))?\s*"([^"]+)"', decl
        ) or re.search(r'func_177709_a\s*\(\s*(?:\([^)]*\))?\s*"([^"]+)"', decl)
        if not pm:
            continue
        av = eval_expr(a, env)
        bv = eval_expr(b, env)
        if not isinstance(av, int) or not isinstance(bv, int):
            continue
        return {
            "properties": [pm.group(1)],
            "values": {"true": av},
            "default": bv,
        }
    return None


# --------------------------------------------------------------------------
# Spec record helpers
# --------------------------------------------------------------------------


def rec(value, status="recovered", source=None):
    d = {"value": value, "status": status}
    if source:
        d["source"] = source
    return d


def set_value(row: dict, key: str, value, source: str | None) -> None:
    row[key] = rec(value, "recovered", source)


def to_float(v):
    if isinstance(v, bool):
        return None
    if isinstance(v, (int, float)):
        return round(float(v), 6)
    return None


def effective_block_facts(facts: dict) -> dict:
    """Apply 1.12 defaults only where the Java chain reaches plain Block."""
    out = {}
    root = facts.get("root")
    prov = facts.get("_prov", {})
    if "hardness" in facts:
        out["hardness"] = to_float(facts["hardness"])
    elif root == "Block":
        out["hardness"] = DEFAULT_HARDNESS
    if "resistance" in facts:
        out["resistance"] = to_float(facts["resistance"])
    elif root == "Block":
        out["resistance"] = DEFAULT_RESISTANCE
    light = facts.get("light")
    if light is None and "light_level" in facts:
        try:
            light = int(15 * float(facts["light_level"]))
        except (TypeError, ValueError):
            light = None
    if light is None:
        light = 0
    out["light"] = int(light)
    if "sound" in facts:
        out["sound"] = facts["sound"]
    elif root == "Block":
        out["sound"] = DEFAULT_SOUND
    out["tick_random"] = bool(facts.get("tick_random", False))
    out["friction"] = to_float(facts.get("friction", DEFAULT_FRICTION))
    out["material"] = facts.get("material")
    out["harvest"] = facts.get("harvest")
    out["light_opacity"] = facts.get("light_opacity")
    out["_prov"] = prov
    return out


# --------------------------------------------------------------------------
# Items
# --------------------------------------------------------------------------


def build_const_env() -> dict:
    env: dict = {}
    if SRP_CONFIG.is_file():
        for m in re.finditer(
            r"\b(\w+)\s*=\s*(-?\d+(?:\.\d+)?f?|true|false|\"[^\"]*\")\s*;",
            SRP_CONFIG.read_text(encoding="utf-8"),
        ):
            env[m.group(1)] = eval_expr(m.group(2), {})
    for name, value in list(env.items()):
        env.setdefault("SRPConfig." + name, value)
    return env


def parse_material_defs(const_env: dict) -> dict:
    mats: dict[str, dict] = {}
    for cls in CLASSES.values():
        text = cls.text
        for m in re.finditer(
            r"(\w+)\s*=\s*EnumHelper\.add(Tool|Armor)Material\s*\(", text
        ):
            name, kind = m.group(1), m.group(2)
            par = text.index("(", m.end() - 1)
            pend = match_paren(text, par)
            args = split_args(text[par + 1 : pend])
            vals = []
            for a in args:
                arr = re.match(
                    r"new\s+int\s*\[\s*\]\s*\{(.*)\}", strip_casts(a).strip(), re.DOTALL
                )
                if arr:
                    vals.append(
                        [eval_expr(x, const_env) for x in split_args(arr.group(1))]
                    )
                else:
                    vals.append(eval_expr(a, const_env))
            mats[name] = {"kind": kind, "args": vals}
    return mats


def material_for(expr) -> str | None:
    if not isinstance(expr, str):
        return None
    return expr.split(",")[0].strip().split(".")[-1]


def item_instances(const_env: dict) -> dict[str, dict]:
    text = SRP_ITEMS.read_text(encoding="utf-8")
    lines = text.splitlines()
    buf = "\n".join(lines[367:787])
    regs = []
    for m in re.finditer(
        r"(\w+)\s*=\s*(?:SRPItems\.)?(?:new\s+([\w.]+)|(makeModule))\s*\(", buf
    ):
        var = m.group(1)
        cls = m.group(2) or "ItemModule"
        par = buf.index("(", m.end() - 1)
        pend = match_paren(buf, par)
        regs.append({"var": var, "class": cls, "args": split_args(buf[par + 1 : pend])})
    instances: dict[str, dict] = {}
    for r in regs:
        facts = instance_facts(
            r["class"], [eval_expr(a, const_env) for a in r["args"]], None
        )
        facts["_class"] = r["class"].split(".")[-1]
        facts["_var"] = r["var"]
        strs = [
            eval_expr(a, const_env)
            for a in r["args"]
            if isinstance(eval_expr(a, const_env), str)
        ]
        facts["_str_name"] = strs[0] if strs else None
        instances[r["var"]] = facts
    return instances


def map_item_ids(spec_ids: list[str], instances: dict[str, dict]) -> dict[str, str]:
    aliases: dict[str, str] = {}
    for var, facts in instances.items():
        for key in (facts.get("registry_name"), facts.get("_str_name"), var):
            if isinstance(key, str):
                aliases.setdefault(key, var)
    mapped = {}
    for sid in spec_ids:
        if sid in aliases:
            mapped[sid] = aliases[sid]
    return mapped


# --------------------------------------------------------------------------
# Recovery
# --------------------------------------------------------------------------


def recover_blocks(blocks_doc: dict) -> tuple[dict[str, dict], list[str]]:
    instances = block_instances()
    ids = [e["id"] for e in blocks_doc["blocks"]]
    mapped = map_block_ids(ids, instances)
    out: dict[str, dict] = {}
    unmapped = [i for i in ids if i not in mapped]
    for sid, var in mapped.items():
        facts = instances[var]
        eff = effective_block_facts(facts)
        entry = {
            "material": eff.get("material"),
            "hardness": eff.get("hardness"),
            "resistance": eff.get("resistance"),
            "light": eff.get("light"),
            "sound": eff.get("sound"),
            "harvest": eff.get("harvest"),
            "tick_random": eff.get("tick_random"),
            "friction": eff.get("friction"),
            "light_opacity": eff.get("light_opacity"),
            "shapes": None,
            "collision_shapes": None,
            "state_light": None,
            "source": facts["_prov"].get("hardness")
            or facts["_prov"].get("registry_name")
            or "SRPBlocks.java:502-854",
            "instance": var,
        }
        cls = CLASSES.get(facts["_class"])
        if cls is not None:
            shapes, collision = recover_shapes(cls)
            entry["shapes"] = shapes
            entry["collision_shapes"] = collision
            entry["state_light"] = recover_state_light(cls)
        out[sid] = entry
    return out, unmapped


def parse_armor_tables(const_env: dict) -> dict:
    mats = parse_material_defs(const_env)
    return mats


def item_entry(facts: dict, materials: dict, const_env: dict) -> dict:
    out: dict = {}
    root = facts.get("root")
    root_args = facts.get("root_args") or []
    # max stack
    stack = facts.get("max_stack")
    if stack is None:
        if root in (
            "ItemArmor",
            "ItemTool",
            "ItemSword",
            "ItemHoe",
            "ItemAxe",
            "ItemPickaxe",
            "ItemShovel",
            "ItemBow",
            "ItemRecord",
        ):
            stack = 1
        else:
            stack = 64
    if isinstance(stack, (int, float)):
        out["stack_size"] = int(stack)
    # tool class + harvest level
    if root in (
        "ItemTool",
        "ItemSword",
        "ItemHoe",
        "ItemAxe",
        "ItemPickaxe",
        "ItemShovel",
        "ItemBow",
    ):
        out["tool"] = root
    mat_name = material_for(root_args[0]) if root_args else None
    mat = materials.get(mat_name or "", {})
    if mat.get("kind") == "Tool":
        vals = mat["args"]
        if len(vals) >= 2 and isinstance(vals[1], (int, float)):
            out["harvest_level"] = int(vals[1])
        if len(vals) >= 3 and isinstance(vals[2], (int, float)):
            out["max_damage"] = int(vals[2])
        if len(vals) >= 4:
            out["mining_speed"] = to_float(vals[3])
        if len(vals) >= 5:
            out["attack_damage_material"] = to_float(vals[4])
    elif mat.get("kind") == "Armor":
        vals = mat["args"]
        if len(vals) >= 3 and isinstance(vals[2], (int, float)):
            out["max_damage"] = int(vals[2])
        defense = vals[3] if len(vals) > 3 and isinstance(vals[3], list) else None
        slot = root_args[2] if len(root_args) > 2 else None
        if isinstance(slot, str):
            out["equip_slot"] = {
                "EntityEquipmentSlot.HEAD": "head",
                "EntityEquipmentSlot.CHEST": "chest",
                "EntityEquipmentSlot.LEGS": "legs",
                "EntityEquipmentSlot.FEET": "feet",
            }.get(slot)
        if defense and out.get("equip_slot"):
            idx = {"feet": 0, "legs": 1, "chest": 2, "head": 3}[out["equip_slot"]]
            if idx < len(defense):
                out["armor"] = defense[idx]
        if len(vals) > 6:
            out["armor_toughness"] = to_float(vals[6])
    if isinstance(facts.get("max_damage"), (int, float)) and not isinstance(
        facts["max_damage"], bool
    ):
        out["max_damage"] = int(facts["max_damage"])
    # food from ItemFood root args
    if root == "ItemFood" and len(root_args) >= 2:
        out["food"] = {
            "nutrition": int(root_args[0])
            if isinstance(root_args[0], (int, float))
            else 0,
            "saturation": to_float(root_args[1]) or 0.0,
            "can_always_eat": bool(root_args[2]) if len(root_args) > 2 else False,
        }
    cls = CLASSES.get(facts.get("_class", ""))
    if cls is not None:
        env = class_const_env(cls)
        hunger = env.get("HUNGER")
        saturation = env.get("SATURATION")
        for methods in cls.methods.values():
            for method in methods:
                body = method["body"]
                am = re.search(r"func_75122_a\s*\(([^)]*)\)", body)
                if am and hunger is None:
                    parts = split_args(am.group(1))
                    if len(parts) >= 2:
                        hunger = eval_expr(parts[0], env)
                        saturation = eval_expr(parts[1], env)
        if isinstance(hunger, (int, float)):
            out.setdefault(
                "food",
                {
                    "nutrition": int(hunger),
                    "saturation": to_float(saturation) or 0.0,
                    "can_always_eat": bool(
                        facts.get("always_edible", env.get("alwaysEdible", False))
                    ),
                },
            )
        # consumable timing / animation
        use_ticks = None
        for method in cls.methods.get("func_77626_a", []):
            body = method["body"]
            m = re.search(r"return\s+([^;]+);", body)
            if m:
                v = eval_expr(m.group(1), env)
                if isinstance(v, (int, float)):
                    use_ticks = int(v)
                    break
        animation = None
        for method in cls.methods.get("func_77661_b", []):
            body = method["body"]
            m = re.search(r"return\s+EnumAction\.(\w+)", body)
            if m:
                animation = m.group(1).lower()
                break
        if use_ticks is not None and animation:
            out["consume"] = {"ticks": use_ticks, "animation": animation}
        # effects: only what eating/drinking applies (func_77654_b), never on-hit debuffs
        effects = []
        finish_methods = cls.methods.get("func_77654_b", []) + cls.methods.get(
            "onItemUseFinish", []
        )
        for method in finish_methods:
            body = method["body"]
            for em in re.finditer(r"new\s+PotionEffect\s*\(", body):
                    par = body.index("(", em.end() - 1)
                    pend = match_paren(body, par)
                    args = split_args(body[par + 1 : pend])
                    if len(args) < 2:
                        continue
                    potion = eval_expr(args[0], env)
                    dur = eval_expr(args[1], env)
                    amp = eval_expr(args[2], env) if len(args) > 2 else 0
                    eff = POTION_EFFECTS.get(potion)
                    if (
                        eff
                        and isinstance(dur, (int, float))
                        and isinstance(amp, (int, float))
                    ):
                        effects.append(
                            {
                                "id": eff,
                                "duration": int(dur),
                                "amplifier": int(amp),
                            }
                        )
        if effects:
            out["effects"] = effects
        # attack modifiers (instance fields assigned by the constructor)
        inst = facts.get("_fields", {})
        attack = inst.get("attackDamage", env.get("attackDamage"))
        speed = inst.get("attackSpeed", env.get("attackSpeed"))
        if isinstance(attack, (int, float)):
            out["attack_damage"] = to_float(attack)
        if isinstance(speed, (int, float)):
            out["attack_speed"] = to_float(speed)
    return out


# --------------------------------------------------------------------------
# Spec update
# --------------------------------------------------------------------------


def no_item_block(block_id: str) -> bool:
    return block_id == "deadblood" or bool(
        re.search(r"(_slab_double|slabdouble)$", block_id)
    )


def update_blocks(doc: dict, recovered: dict[str, dict]) -> None:
    for row in doc["blocks"]:
        entry = recovered.get(row["id"])
        if entry is None:
            continue
        src = entry["source"]
        if entry["material"]:
            set_value(row, "template_material", entry["material"], src)
        if entry["hardness"] is not None:
            set_value(row, "hardness", entry["hardness"], src)
        if entry["resistance"] is not None:
            set_value(row, "resistance", entry["resistance"], src)
        if entry["light"] is not None:
            set_value(row, "light", entry["light"], src)
        if entry["sound"] is not None:
            set_value(row, "sound", entry["sound"], src)
        if entry["harvest"]:
            tool, level = entry["harvest"]
            set_value(row, "tool", tool, src)
            if level is not None:
                set_value(row, "harvest_level", int(level), src)
        row["friction"] = rec(entry["friction"], "recovered", src)
        row["random_ticks"] = rec(entry["tick_random"], "recovered", src)
        requires_tool = bool(entry["harvest"]) or entry["material"] in TOOL_MATERIALS
        row["requires_tool"] = rec(requires_tool, "recovered", src)
        if entry["shapes"] is not None:
            row["shapes"] = rec(entry["shapes"], "recovered", src)
        if entry["collision_shapes"] is not None:
            row["collision_shapes"] = rec(entry["collision_shapes"], "recovered", src)
        if entry["state_light"] is not None:
            row["state_light"] = rec(entry["state_light"], "recovered", src)
        if entry["light_opacity"] is not None:
            row["light_opacity"] = rec(int(entry["light_opacity"]), "recovered", src)
        if not no_item_block(row["id"]):
            set_value(row, "stack_size", 64, src)


def update_items(doc: dict, recovered: dict[str, dict]) -> None:
    for row in doc["items"]:
        entry = recovered.get(row["id"])
        if entry is None:
            continue
        src = entry.get("source", "SRPItems.java:368-787")
        if entry.get("stack_size") is not None:
            set_value(row, "stack_size", entry["stack_size"], src)
        for key in (
            "tool",
            "harvest_level",
            "max_damage",
            "food",
            "consume",
            "effects",
            "equip_slot",
            "armor",
            "armor_toughness",
            "attack_damage",
            "attack_speed",
            "mining_speed",
            "attack_damage_material",
        ):
            if entry.get(key) is not None:
                set_value(row, key, entry[key], src)


def load(name: str) -> dict:
    return json.loads((SPEC / name).read_text(encoding="utf-8"))


def dump(name: str, doc: dict) -> str:
    return json.dumps(doc, ensure_ascii=False, indent=2) + "\n"


def recover() -> tuple[dict, dict, dict, dict, list[str]]:
    blocks_doc = load("blocks.json")
    items_doc = load("items.json")
    block_facts, unmapped_blocks = recover_blocks(blocks_doc)
    const_env = build_const_env()
    materials = parse_armor_tables(const_env)
    instances = item_instances(const_env)
    ids = [e["id"] for e in items_doc["items"]]
    mapped = map_item_ids(ids, instances)
    item_facts = {}
    for sid, var in mapped.items():
        facts = instances[var]
        entry = item_entry(facts, materials, const_env)
        entry["source"] = facts["_prov"].get("registry_name") or "SRPItems.java:368-787"
        item_facts[sid] = entry
    return blocks_doc, items_doc, block_facts, item_facts, unmapped_blocks


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--check", action="store_true", help="fail if spec is stale")
    args = ap.parse_args()
    if not DECOMP.is_dir():
        print(f"corpus missing: {DECOMP}", file=sys.stderr)
        return 2
    blocks_doc, items_doc, block_facts, item_facts, unmapped = recover()
    update_blocks(blocks_doc, block_facts)
    update_items(items_doc, item_facts)
    texts = {
        "blocks.json": dump("blocks.json", blocks_doc),
        "items.json": dump("items.json", items_doc),
    }
    if args.check:
        stale = []
        for name, text in texts.items():
            if (SPEC / name).read_text(encoding="utf-8") != text:
                stale.append(name)
        if stale:
            print("stale spec: " + ", ".join(stale))
            return 1
        print("spec up to date")
        return 0
    for name, text in texts.items():
        (SPEC / name).write_text(text, encoding="utf-8")
    print(
        json.dumps(
            {
                "blocks_mapped": len(block_facts),
                "blocks_unmapped": unmapped,
                "items_mapped": len(item_facts),
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

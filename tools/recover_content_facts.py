#!/usr/bin/env python3
"""Recover SRP 1.10.9 content facts into durable reference/spec + data extracts.

Reads (in order): durable reference/ (spec, registry), then volatile /tmp/srp-ref
(jar + CFR-decompiled Java) only for facts not yet durably recorded. Writes only
reference/spec/*.json, reference/assets/{recipes,advancements,loot_tables} and
reference/structures/*.nbt. Derived facts, not copied Java source.
"""
from __future__ import annotations
import gzip, json, re, shutil, struct, zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REF = ROOT / "reference"
SPEC = REF / "spec"
VOL = Path("/tmp/srp-ref")
JAR = VOL / "SRParasites-1.10.9.jar"
DECOMP = VOL / "decompiled" / "com" / "dhanantry" / "scapeandrunparasites"

# ---- minimal NBT reader (named root compound; 1.12.2 structure NBT) ----
class NBT:
    def __init__(self, data: bytes):
        self.d = data; self.i = 0
    def u1(self): v = self.d[self.i]; self.i += 1; return v
    def u2(self): v = struct.unpack_from(">H", self.d, self.i)[0]; self.i += 2; return v
    def i4(self): v = struct.unpack_from(">i", self.d, self.i)[0]; self.i += 4; return v
    def i8(self): v = struct.unpack_from(">q", self.d, self.i)[0]; self.i += 8; return v
    def f4(self): v = struct.unpack_from(">f", self.d, self.i)[0]; self.i += 4; return v
    def f8(self): v = struct.unpack_from(">d", self.d, self.i)[0]; self.i += 8; return v
    def s(self):
        n = self.u2(); v = self.d[self.i:self.i+n].decode("utf-8", "replace"); self.i += n; return v
    def payload(self, t):
        if t == 1: return self.u1()
        if t == 2:
            v = struct.unpack_from(">h", self.d, self.i)[0]; self.i += 2; return v
        if t == 3: return self.i4()
        if t == 4: return self.i8()
        if t == 5: return self.f4()
        if t == 6: return self.f8()
        if t == 7:
            n = self.i4(); v = self.d[self.i:self.i+n]; self.i += n; return list(v)
        if t == 8: return self.s()
        if t == 9:
            et = self.u1(); n = self.i4(); return [self.payload(et) for _ in range(n)]
        if t == 10:
            out = {}
            while True:
                it = self.u1()
                if it == 0: break
                k = self.s(); out[k] = self.payload(it)
            return out
        if t == 11:
            n = self.i4(); return [self.i4() for _ in range(n)]
        if t == 12:
            n = self.i4(); return [self.i8() for _ in range(n)]
        raise ValueError(f"unknown NBT tag {t} at {self.i}")
    def root(self):
        t = self.u1()
        if t != 10: raise ValueError("root is not compound")
        self.s()
        return self.payload(10)

def load(name): return json.loads((SPEC / name).read_text(encoding="utf-8"))
def save(name, obj): (SPEC / name).write_text(json.dumps(obj, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
def java(rel):
    p = DECOMP / rel
    return p.read_text(encoding="utf-8", errors="replace") if p.exists() else ""

def jar_assets():
    """Copy the reference data JSON + structure NBTs out of the jar into durable reference/."""
    if not JAR.exists(): return False
    prefixes = {
        "assets/srparasites/recipes/": REF / "assets" / "recipes",
        "assets/srparasites/advancements/": REF / "assets" / "advancements",
        "assets/srparasites/loot_tables/": REF / "assets" / "loot_tables",
        "assets/srparasites/structures/": REF / "structures",
    }
    with zipfile.ZipFile(JAR) as z:
        for n in z.namelist():
            for pref, out in prefixes.items():
                if n.startswith(pref) and not n.endswith("/"):
                    dst = out / Path(n).name
                    dst.parent.mkdir(parents=True, exist_ok=True)
                    b = z.read(n)
                    if not dst.exists() or dst.read_bytes() != b: dst.write_bytes(b)
    return True

def recover_recipes():
    doc = load("recipes.json")
    raw = [
        ['InfuserFurnaceJEIRecipe.java:28-31 wraps InfuserFurnaceRecipe.smeltIn/infuseIn -> ingredients, infusedOut/bottleOut -> outputs'],
        ['SRPBrewingJEIRecipe.java:20,26-29 constructor(inputs, reagents, output); getIngredients sets two input lists and one output'],
        ['CommonProxy.java:210 InfuseRecipes.instance().add(new ItemStack(Items.field_151042_j), new ItemStack(SRPItems.DEADBLOOD_FLUID), new ItemStack(SRPItems.semiorganicingot))',
         'InfuseRecipes.java:18-19 add(base, reagent, result) -> map.put(Key(base,reagent), result)'],
        ['InfuserFurnaceRecipes.java:18-20 add(recipe); :22-31 find(smelt, infuse)'],
        ['SRPInfuserFurnaceRecipeInit.java:24 iron_ingot(Items.field_151042_j) + deadblood_fluid -> semiorganic_ingot + glass_bottle(Items.field_151069_bo), cookTime=200',
         'SRPInfuserFurnaceRecipeInit.java:25 InfestedSand + deadblood_fluid -> InfestedGlass + glass_bottle, cookTime=200',
         'SRPInfuserFurnaceRecipeInit.java:26-32 seven addGlassSwap(base16 -> tintedGlass2, cookTime=200): CookedFlesh->BloodyGlass, InfestedTerracotta->AshenGlass, PolandSkinBlock->SepiaGlass, HarleskinnBlock->HarlequinnGlass, Blocks.field_150432_aD->ShroudedGlass, ResidueBlock->MoodyGlass, gothShroom->ShadeGlass',
         'SRPInfuserFurnaceRecipeInit.java:20 addGlassSwap(InfestedGlass32 + y16 -> x32, cookTime=200)'],
        ['InfuserFurnaceRecipe.java:10-21 fields smeltIn, infuseIn, infusedOut, bottleOut, cookTime'],
        ['Recipe.java:22,25,58 alveolar_fluid + from BaseToFearRecipe -> potion(srparasites:fear); :128 ingredient Items.field_151145_ak; :133 output Items.field_151068_bn with fear'],
        ['Recipe.java:59,89-107 potion(fear) + Items.field_151016_H -> splash_potion(Items.field_185155_bH) with fear'],
        ['Recipe.java:60,65-85 splash_potion(fear) + Items.field_185157_bK -> lingering_potion(Items.field_185156_bI) with fear'],
        ['Recipe.java:61,176-209 potion(input) + diseased_sponge -> srparasites:deadblood_fluid, water/awkward gate'],
        ['Recipe.java:62,139-172 potion(input) + thornshade_berry -> thornshade_decanter, water/awkward gate'],
    ]
    for i, row in enumerate(doc["recipes"]):
        src = (row.get("source") or "").rsplit("/", 1)[-1].replace(".java", "")
        stem = re.sub(r"[^A-Za-z0-9_]+", "_", src).lower()
        row["id"] = "srparasites:" + stem + (f"_{i+1}" if stem == "recipe" else "")
        row["recovered_facts"] = raw[i]
        row["status"] = "recovered_java_facts" if row["recovered_facts"] else "unrecovered"
        row["loader_json"] = None
    doc["source_note"] = ("Recipe classes are Java bytecode (CFR 0.152 decompiled facts), not data JSON. "
                          "283 vanilla-style crafting recipe JSONs exist under assets/srparasites/recipes/ and are copied "
                          "durably to reference/assets/recipes/; none of the 11 custom recipe classes has a matching data JSON.")
    doc["jar_recipe_count"] = len(list((REF / "assets" / "recipes").glob("*.json")))
    save("recipes.json", doc)

def recover_loot():
    doc = load("loot.json")
    jar_path = REF / "assets" / "loot_tables" / "lodo.json"
    lodo = json.loads(jar_path.read_text()) if jar_path.exists() else None
    cfg = java("util/config/SRPConfigMobs.java")
    arrays = re.findall(r"new\s+String\[\]\s*\{(.*?)\}", cfg, re.S)
    entries = []
    for body in arrays:
        for s in re.findall(r'"([a-z0-9_]+:[a-z0-9_]+;(?:\d+\.?\d*);\d+(?:;(?:true|false))?)"', body):
            parts = s.split(";")
            entries.append({
                "raw": s, "namespace": parts[0].split(":")[0], "item": parts[0].split(":")[1],
                "weight": float(parts[1]) if "." in parts[1] else int(parts[1]),
                "count": int(parts[2]), "flag": parts[3] if len(parts) > 3 else None,
                "flag_meaning": ("roll independently" if len(parts) > 3 and parts[3] == "true"
                                 else "choose one among false-flagged entries" if len(parts) > 3 else None),
                "source": "SRPConfigMobs String[] loot spec",
                "status": "recovered",
                "pools": None, "entries": None,
            })
    if cfg:
        doc["config_loot_entries"] = entries
        doc["config_loot_entry_count"] = len(entries)
    doc["config_entry_count_note"] = ("151 four-field item entries + 10 three-field mob entries = 161; "
                                       "flag semantics recovered from SRPEventHandlerBus.java:1931-1955.")
    for row in doc["tables"]:
        cls = row.get("java_class", "")
        if cls == "LootHooks" and lodo:
            row["pools"] = lodo.get("pools")
            row["entries"] = [e for p in lodo.get("pools", []) for e in p.get("entries", [])]
            row["status"] = "recovered_from_jar_json"
            row["id"] = "srparasites:lodo"
            row["data_path"] = "assets/srparasites/loot_tables/lodo.json"
        else:
            row["status"] = "recovered_java_feature_no_loot_json"
            row["note"] = f"{cls} is a container/gui/tile/block feature; loot arrays are config-driven, recorded in config_loot_entries."
    save("loot.json", doc)

def recover_advancements():
    doc = load("advancements.json")
    for row in doc["advancements"]:
        ident = row["id"].split(":", 1)[1]
        p = REF / "assets" / "advancements" / f"{ident}.json"
        if not p.exists(): continue
        j = json.loads(p.read_text(encoding="utf-8"))
        row["parent"] = j.get("parent")
        row["display"] = j.get("display")
        row["criteria"] = j.get("criteria")
        row["requirements"] = j.get("requirements")
        row["trigger"] = {"value": next(iter(j.get("criteria", {}).values()), {}).get("trigger"), "status": "recovered"}
        row["title"] = (j.get("display") or {}).get("title")
        row["description"] = (j.get("display") or {}).get("description")
        row["status"] = "recovered_from_jar_json"
        row["data_path"] = f"assets/srparasites/advancements/{ident}.json"
    save("advancements.json", doc)

def recover_structures():
    doc = load("structures.json")
    for row in doc["structures"]:
        src = row.get("source_path", "")
        p = REF / "structures" / Path(src).name
        if not p.exists(): continue
        root = NBT(gzip.decompress(p.read_bytes())).root()
        size = root.get("size") or []
        palette = []
        for e in (root.get("palette") or []):
            if isinstance(e, dict):
                palette.append({"Name": e.get("Name", ""), "Properties": e.get("Properties", {})})
        ents = []
        for e in (root.get("entities") or []):
            if isinstance(e, dict):
                ents.append({"id": e.get("id", ""), "nbt_keys": sorted(e.keys())})
        row["size"] = {"value": size, "status": "recovered"}
        row["palette"] = {"value": palette, "status": "recovered"}
        row["entities"] = {"value": ents, "status": "recovered"}
        row["blocks_count"] = len(root.get("blocks") or [])
        row["nbt_root_keys"] = sorted(root.keys())
        row["status"] = "recovered_nbt"
    save("structures.json", doc)

def main():
    jar_ok = jar_assets()
    recover_recipes(); recover_loot(); recover_advancements(); recover_structures()
    print(json.dumps({"jar_available": jar_ok, "recipes": len(load("recipes.json")["recipes"]),
                      "loot_entries": load("loot.json")["config_loot_entry_count"],
                      "advancements": len(load("advancements.json")["advancements"]),
                      "structures": len(load("structures.json")["structures"])}, indent=2))

if __name__ == "__main__":
    main()

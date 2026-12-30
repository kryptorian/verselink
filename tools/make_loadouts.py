# Makes web/ships/loadouts.js: python3 make_loadouts.py <folder with one json file per ship> <list.js> <loadouts.js>
# For each ship: how many guns, missile racks, tools and turrets it has as standard, and on which area
# of the ship. Only counts and areas are kept; names, sizes and everything else are dropped.
# Files: https://api.star-citizen.wiki/api/vehicles/<slug>?include=ports, one per ship (credit: api.star-citizen.wiki)
import glob, json, re, sys
from collections import Counter

src, listing, out = sys.argv[1:4]
MAKERS = set("aegs aegis anvl anvil aopoa xian argo banu cnou co consolidated outland crus crusader drak drake espr esperia gama gatac glsn grey greys market grin greycat krig kruger misc intergalactic mrai mirai orig origin rsi roberts space industries tmbl tumbril vncl vanduul".split())
ROMAN = {"i": "1", "ii": "2", "iii": "3", "iv": "4", "v": "5"}
def words(s):
    s = re.sub(r"['’.]", "", str(s or "").lower()).replace("_", " ").replace("ā", "a").replace("é", "e")
    s = re.sub(r"\bmk ?([ivx]+|\d)\b", lambda m: "mk" + ROMAN.get(m[1], m[1]), s)
    return tuple(w for w in re.split(r"[^a-z0-9]+", s) if w and w not in MAKERS)

GUN = {"WeaponGun", "WeaponMounted"}
TOOL = {"WeaponMining", "SalvageHead", "TractorBeam", "TowingBeam", "SalvageModifier"}
RACK = {"MissileLauncher", "BombLauncher", "GroundVehicleMissileLauncher"}
def leaf(p):
    """What a port carries, through its gimbals and turrets: (guns, tools, racks)."""
    e = p.get("equipped_item") or {}
    t = e.get("type") or p.get("type")
    if not p.get("equipped_item") and p.get("type") in GUN | TOOL | RACK: return (0, 0, 0)
    if t in GUN: return (1, 0, 0)
    if t in TOOL: return (0, 1, 0)
    if t in RACK: return (0, 0, 1)
    if t in ("WeaponDefensive", "Missile", "Bomb"): return (0, 0, 0)
    sub = [leaf(c) for c in p.get("ports") or []]
    return tuple(map(sum, zip(*sub))) if sub else (0, 0, 0)

def area(n, turret, kind=""):
    n = n.lower()
    has = lambda *w: any(x in n for x in w)
    if turret:
        if has("rear", "back", "tail") and not has("left", "right", "top", "upper", "bottom", "lower"): return "tail"
        if has("top", "upper", "bridge", "dorsal", "spine"): return "top"
        if has("nose", "chin"): return "chin" if has("lower", "chin", "bottom") else "nose"
        if has("bottom", "lower", "belly", "ball"): return "bottom"
        if has("left"): return "left"
        if has("right"): return "right"
        if has("front", "forward"): return "nose"
        return "top"
    if kind == "m" and has("top_") and not has("wing"): return "top"
    if has("wingtip", "wing_tip"): return "tip"
    if has("nose", "cheek", "front", "railgun"): return "nose"
    if has("wing", "engine", "pylon"): return "wing"
    if has("chin"): return "chin"
    if has("body"): return "body"
    if has("spin", "top") and not has("left", "right"): return "top"
    if has("tail", "rear"): return "body" if kind == "m" else "tail"
    if has("bottom", "belly") and not has("left", "right"): return "chin"
    if has("bay", "torpedo", "bomb"): return "bottom"
    if has("left", "right"): return "wing"
    return None

def fit(v):
    c, turrets, sides = Counter(), [], {}
    for p in v["ports"]:
        e = p.get("equipped_item") or {}
        t, st, n = p.get("type"), str(e.get("sub_type") or p.get("sub_type")), p["name"]
        if t in ("WeaponDefensive",) or re.search("camera|scanner", n): continue
        g, u, r = leaf(p)
        if not g + u + r: continue
        manned = t in ("TurretBase", "WeaponMount") or "Manned" in st
        # A turret is something that turns by itself; a gimbal under a pilot's gun is not one.
        if (g and (manned or st in ("BallTurret", "TopTurret", "BottomTurret", "PDCTurret", "Unmanned") or re.search("turret|pd[ct]_|mountedgun", n.lower()))) and not re.search("turret_pilot", n):
            turrets.append(("t" if manned else "r", area(n, True) if not re.search(r"pd[ct]_\d", n.lower()) else ("side"), g))
            c["m", area(n, False) or "bottom"] += r
            continue
        for k, q, spare in (("g", g, "nose"), ("u", u, "top" if "turret" in n else "nose"), ("m", r, "bottom")):
            if q:
                a = area(n, False, k) or spare
                c[k, a] += q
                side = re.search("left|right", n.lower())
                if a == "wing" and side: sides.setdefault(k, set()).add(side[0])
    # One tool on one side of the ship stays on that side.
    for k, a in [("u", "wing"), ("g", "wing")]:
        if c[k, a] == 1 and len(sides.get(k, ())) == 1: c[k, sides[k].copy().pop()] += c.pop((k, a))
    order = "gumtr"
    parts = [f"{k}.{a}{n}" for (k, a), n in sorted(c.items(), key=lambda x: (order.index(x[0][0]), -x[1])) if n]
    return " ".join(parts + [f"{k}.{a}{g}" for k, a, g in turrets])

EDITION = re.compile(r" (Best In Show|Carbon|Talus|Pirate|Solstice|Liberator|Collector'?s?) Edition$| Emerald$| Vindicator$")
ALIAS = {"Crusader Ares Inferno": "Ares Star Fighter Inferno", "Crusader Ares Ion": "Ares Star Fighter Ion", "Drake Dragonfly Black": "Dragonfly", "Gatac Hyūn": "Hyun", "Origin 600i Explorer": "600i", "Origin 85X": "85X Limited", "Origin M50": "M50 Interceptor", "Tumbril Nova Tank": "Nova", "Anvil Ballista Dunestalker": "HM6 Ballista", "Anvil Ballista Snowblind": "HM6 Ballista", "Anvil F7C-M Super Hornet Heartseeker Mk I": "F7C-M Hornet Heartseeker Mk I", "Aegis Retaliator Bomber": "Retaliator"}
have = {}
for f in glob.glob(src + "/*.json"):
    d = json.load(open(f))["data"]
    for v in d if isinstance(d, list) else [d]:
        for key in (v.get("name"), v.get("game_name")):
            k = frozenset(words(key))
            if k and v.get("ports") and (k not in have or len(v["class_name"]) < len(have[k]["class_name"])): have[k] = v
def find(name):
    for n in (name, ALIAS.get(name, name), EDITION.sub("", name)):
        if frozenset(words(n)) in have: return have[frozenset(words(n))]
rows, missing, used = [], [], set()
for name, concept in re.findall(r'\["([^"]+)", "\w+", [^\]]*?, (\d)\]', open(listing).read()):
    v = find(name)
    if v: rows.append((name, fit(v))); used.add(v["slug"])
    else: missing.append((name, concept))
if len(sys.argv) > 4: json.dump({"rows": rows, "missing": missing, "slugs": sorted(used)}, open(sys.argv[4], "w"))
open(out, "w").write("// Each ship's standard weapons: how many, and on which area of the ship (read by mounts.js readFit).\n// g guns, u tools (mining, salvage, tractor), m missile racks, with how many; t manned and r remote\n// turrets, one entry each, with how many guns it has. Counts: api.star-citizen.wiki, Dec 2026.\n// Made by tools/make_loadouts.py. A ship that isn't here has no weapons drawn from the list.\nexport const FITS = {\n"
    + "".join(f"  {json.dumps(n, ensure_ascii=False)}: {json.dumps(f)},\n" for n, f in rows) + "};\n")
print(len(rows), "ships;", len(missing), "without data")

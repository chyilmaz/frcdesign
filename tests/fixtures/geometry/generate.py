#!/usr/bin/env python3
"""Writes the geometry fixtures. Standard library only; the CAD kernel is not used.

  python3 tests/fixtures/geometry/generate.py          write the files
  python3 tests/fixtures/geometry/generate.py --check  compare with the files in Git

Expected values come from formulas, so that a kernel is not tested against itself. Units: millimetre, degree.
"""
import hashlib
import json
import math
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
QUARTER = 1 - math.pi / 4  # area that a fillet of radius 1 removes from a square corner


def box(size, at=(0, 0, 0)):
    return {"type": "box", "size": list(size), "at": list(at)}


def cylinder(r, h, at=(0, 0, 0)):
    return {"type": "cylinder", "r": r, "h": h, "at": list(at)}


# --- single solids -----------------------------------------------------------------------------------------------

def solids():
    pi = math.pi
    holes = [[10, 10, 2.5], [90, 10, 2.5], [90, 50, 2.5], [10, 50, 2.5]]
    plate = 100 * 60 * 6
    drilled = plate - 4 * pi * 2.5**2 * 6
    return [
        {"id": "box", "build": [box([100, 60, 6])], "volume": plate, "faces": 6, "edges": 12},
        {"id": "cylinder", "build": [cylinder(10, 30)], "volume": pi * 100 * 30, "faces": 3, "edges": 3},
        {"id": "drilled-plate", "build": [box([100, 60, 6])] + [{"op": "cut", **cylinder(r, 6, (x, y, 0))} for x, y, r in holes],
         "volume": drilled, "faces": 10, "edges": 24},
        {"id": "tube", "build": [box([50.8, 25.4, 300]), {"op": "cut", **box([50.8 - 6.35, 25.4 - 6.35, 300], (3.175, 3.175, 0))}],
         "volume": (50.8 * 25.4 - 44.45 * 19.05) * 300, "faces": 10, "edges": 24},
        {"id": "union", "build": [box([40, 40, 10]), {"op": "union", **box([40, 40, 10], (20, 20, 5))}],
         "volume": 2 * 16000 - 20 * 20 * 5, "faces": 12, "edges": 30},
        {"id": "common", "build": [box([40, 40, 10]), {"op": "common", **cylinder(15, 10)}],
         "volume": pi * 15**2 / 4 * 10, "faces": 5, "edges": 9},
        {"id": "fillet", "build": [box([100, 60, 6]), {"op": "fillet", "edges": "vertical", "value": 5}],
         "volume": plate - 4 * QUARTER * 25 * 6, "faces": 10, "edges": 24},
        {"id": "chamfer", "build": [box([100, 60, 6]), {"op": "chamfer", "edges": "vertical", "value": 5}],
         "volume": plate - 4 * 12.5 * 6, "faces": 10, "edges": 24},
        {"id": "fillet-too-large", "build": [box([100, 60, 6]), {"op": "fillet", "edges": "vertical", "value": 40}],
         "error": True},
    ]


# --- dimension and topology changes ------------------------------------------------------------------------------

def references():
    """One plate, three edges that a user selected, and changes of the plate.

    An edge is named by the two faces that meet there. `kept` gives the middle of the edge, `split` gives the middles of
    all pieces, `lost` means that the edge does not exist any more. A lost edge must be reported, never replaced.
    """
    w, t = 60, 6

    def variant(name, length=100, hole=(20, 20, 4), notch=None):
        volume = length * w * t
        corner, rim, side = [length, w, t / 2], None, [[length / 2, 0, t]]
        if hole:
            volume -= math.pi * hole[2]**2 * t
            rim = [hole[0], hole[1], t]
        if notch:
            (x0, y0), (x1, y1) = notch
            volume -= (x1 - x0) * (y1 - y0) * t
            if x1 == length and y1 == w:
                corner = None
            if y0 == 0:
                side = [[x0 / 2, 0, t], [(x1 + length) / 2, 0, t]]
        ref = {
            "corner": {"status": "kept", "at": [corner]} if corner else {"status": "lost"},
            "rim": {"status": "kept", "at": [rim]} if rim else {"status": "lost"},
            "side": {"status": "split" if len(side) > 1 else "kept", "at": side},
        }
        out = {"id": name, "size": [length, w, t], "hole": hole, "notch": notch, "volume": volume, "references": ref}
        if corner:
            out["volume_after_fillet"] = volume - QUARTER * 25 * t
        return out

    return {
        "edges": {"corner": ["base.x1", "base.y1"], "rim": ["hole.side", "base.z1"], "side": ["base.y0", "base.z1"]},
        "fillet": {"edge": "corner", "value": 5},
        "variants": [
            variant("start"),
            variant("longer", length=140),
            variant("shorter", length=80),
            variant("hole-moved", hole=(50, 30, 4)),
            variant("hole-removed", hole=None),
            variant("side-notch", notch=((40, 0), (60, 10))),
            variant("corner-notch", notch=((90, 50), (100, 60))),
            variant("longer-and-notch", length=140, notch=((40, 0), (60, 10))),
        ],
    }


# --- patterns, mirror, merged faces ------------------------------------------------------------------------------

def at(*middles):
    """State of a reference from the middles of all its edges"""
    return {"status": ["lost", "kept", "split"][min(len(middles), 2)], "at": [list(m) for m in middles]}


def add(name, shape):
    return {"do": "add", "name": name, "shape": shape}


def cut(name, shape):
    return {"do": "cut", "name": name, "shape": shape}


MERGE = {"do": "merge"}


def pattern():
    """Plate with holes. Each hole has its own name, so that the others keep theirs when the number changes."""
    size, r = (200, 60, 6), 8
    t = size[2]

    def variant(name, holes, overlap=None, merged=False):
        volume, faces = math.prod(size) - len(holes) * math.pi * r**2 * t, 6 + len(holes)
        rim = {n: at((x, y, t)) for n, (x, y) in holes.items()}
        wall = at()
        if overlap:  # hole 2 is in the +x direction of hole 1
            half = math.acos(overlap / 2 / r)
            volume += r**2 * (2 * half - math.sin(2 * half)) * t
            (x, y), rest = holes[1], math.pi - half
            rim[1] = at((x - r * math.sin(rest) / rest, y, t))
            if merged:
                rim[2] = at((x + overlap + r * math.sin(rest) / rest, y, t))
            else:  # the kernel divides the open wall of hole 2 at the line where each cylinder starts, in the +x direction
                faces += 1
                far = r * math.sin(rest / 2) / (rest / 2)
                rim[2] = at(*((x + overlap + far * math.cos(rest / 2), y + s * far * math.sin(rest / 2), t) for s in (-1, 1)))
            wall = at(*((x + overlap / 2, y + s * r * math.sin(half), t / 2) for s in (-1, 1)))
        steps = [add("base", box(size))] + [cut(f"hole.{n}", cylinder(r, t, (*p, 0))) for n, p in holes.items()] + merged * [MERGE]
        return {"id": name, "steps": steps, "volume": volume, "faces": faces,
                "references": {**{f"rim-{n}": rim.get(n, at()) for n in (1, 2, 3)}, "wall": wall}}

    def line(count, step=30):
        return {i + 1: (30 + step * i, 30) for i in range(count)}

    circle = {i + 1: (100 + 20 * math.cos(math.radians(60 * i)), 30 + 20 * math.sin(math.radians(60 * i))) for i in range(6)}
    return {
        "id": "pattern",
        "edges": {**{f"rim-{n}": [f"hole.{n}.side", "base.z1"] for n in (1, 2, 3)}, "wall": ["hole.1.side", "hole.2.side"]},
        "variants": [
            variant("start", line(3)),
            variant("more", line(5)),
            variant("fewer", line(2)),
            variant("one-left-out", {n: p for n, p in line(4).items() if n != 2}),
            variant("wider", line(3, 45)),
            variant("circle", circle),
            variant("holes-meet", line(2, 12), overlap=12),
            variant("holes-meet-merged", line(2, 12), overlap=12, merged=True),
        ],
    }


def mirror():
    """Half a plate with a hole and its mirrored copy. Names of the copy start with the name of the mirror."""
    w, t, r = 60, 6, 4

    def variant(name, half=50, hole=(20, 20), merged=True, gap=0):
        steps = [add("base", box([half, w, t])), cut("hole", cylinder(r, t, (*hole, 0))),
                 {"do": "mirror", "name": "copy", "at": [half + gap / 2, 0, 0], "normal": [1, 0, 0]}] + merged * [MERGE]
        if gap:
            return {"id": name, "steps": steps, "error": True}
        middle = at((half, 0, t))
        return {"id": name, "steps": steps, "volume": 2 * (half * w - math.pi * r**2) * t, "faces": 8 if merged else 12, "references": {
            "corner": at((2 * half, w, t / 2)),
            "rim": at((*hole, t)),
            "copy-rim": at((2 * half - hole[0], hole[1], t)),
            "seam": at() if merged else at((half, w / 2, t)),
            "side": middle if merged else at((half / 2, 0, t)),
            "copy-side": middle if merged else at((1.5 * half, 0, t)),
        }}

    return {
        "id": "mirror",
        "edges": {"corner": ["copy.base.x0", "copy.base.y1"], "rim": ["hole.side", "base.z1"], "copy-rim": ["copy.hole.side", "copy.base.z1"],
                  "seam": ["base.z1", "copy.base.z1"], "side": ["base.y0", "base.z1"], "copy-side": ["copy.base.y0", "copy.base.z1"]},
        "variants": [
            variant("not-merged", merged=False),
            variant("merged"),
            variant("longer", half=70),
            variant("hole-moved", hole=(30, 40)),
            variant("two-bodies", gap=10),
        ],
    }


def merge():
    """Plate with a second plate beside it. Both plates share faces when their thickness is equal."""
    a, b, w, t = 100, 40, 60, 6

    def variant(name, thick=t, slot=False, merged=True):
        steps = [add("base", box([a, w, t])), add("rib", box([b, w, thick], (a, 0, 0)))] + merged * [MERGE]
        steps += slot * [cut("slot", box([20, 10, max(t, thick)], (60, 0, 0)))]
        flush = merged and thick == t
        end = a + b if flush else a
        side = at((30, 0, t), ((80 + end) / 2, 0, t)) if slot else at((end / 2, 0, t))
        faces = 10 if not merged else 6 if flush else 8
        return {"id": name, "steps": steps, "volume": (a * t + b * thick) * w - slot * 20 * 10 * t, "faces": faces + 4 * slot, "references": {
            "side": side,
            "rib-side": side if flush else at((a + b / 2, 0, thick)),
            "end": at((a + b, w / 2, thick)),
            "step": at((a, w / 2, t)) if thick > t else at(),
        }}

    return {
        "id": "merge",
        "edges": {"side": ["base.y0", "base.z1"], "rib-side": ["rib.y0", "rib.z1"], "end": ["rib.x1", "rib.z1"], "step": ["rib.x0", "base.z1"]},
        "variants": [
            variant("not-merged", merged=False),
            variant("flush"),
            variant("thicker", thick=10),
            variant("flush-slot", slot=True),
            variant("thicker-slot", thick=10, slot=True),
        ],
    }


# --- assemblies --------------------------------------------------------------------------------------------------

def use(name, product, at, turn=0):
    return {"name": name, "product": product, "at": list(at), "turn": turn}


def assembly():
    """Two levels, repeated parts, turned instances, a name with letters outside ASCII."""
    corners = [(0, 0, 0), (300, 0, 90), (300, 300, 180), (0, 300, 270)]
    return {
        "root": "Robot",
        "products": {
            "Rail": {"shape": [box([300, 25, 50])]},
            "Plate": {"shape": [box([80, 80, 6])]},
            "Block": {"shape": [box([20, 20, 30])]},
            "Şase": {"children": [use("Rail front", "Rail", (0, 0, 0)), use("Rail back", "Rail", (0, 275, 0)),
                                  use("Rail left", "Rail", (25, 25, 50), 90)]},
            "Module": {"children": [use("Plate", "Plate", (0, 0, 0)), use("Block A", "Block", (0, 0, 6)),
                                    use("Block B", "Block", (60, 60, 6))]},
            "Robot": {"children": [use("Frame", "Şase", (0, 0, 0))] +
                      [use(f"Module {i + 1}", "Module", (x, y, 50), a) for i, (x, y, a) in enumerate(corners)]},
        },
    }


def robot():
    """550 instances of 12 different parts in 50 stations, similar in size to a complete robot."""
    products = {}
    for k in range(4):
        length = 80 + 20 * k
        holes = [[10, 10, 2.5], [length - 10, 10, 2.5], [length - 10, 30, 2.5], [10, 30, 2.5], [length / 2, 20, 11]]
        products[f"Plate {k + 1}"] = {"shape": [box([length, 40, 6])] + [{"op": "cut", **cylinder(r, 6, (x, y, 0))} for x, y, r in holes]}
        products[f"Tube {k + 1}"] = {"shape": [box([length, 25.4, 25.4]), {"op": "cut", **box([length, 19.05, 19.05], (0, 3.175, 3.175))}]}
        products[f"Spacer {k + 1}"] = {"shape": [cylinder(6 + k, 20), {"op": "cut", **cylinder(2.5, 20)}]}
        products[f"Station {k + 1}"] = {"children": [
            use("Plate lower", f"Plate {k + 1}", (0, 0, 0)), use("Plate upper", f"Plate {k + 1}", (0, 0, 26)),
            use("Tube", f"Tube {k + 1}", (0, 50, 0))] +
            [use(f"Spacer {i + 1}", f"Spacer {k + 1}", (10 + 9 * (i % 4), 90 + 25 * (i // 4), 0)) for i in range(8)]}
    products["Robot"] = {"children": [use(f"Station {i + 1:02}", f"Station {i % 4 + 1}", (200 * (i % 10), 200 * (i // 10), 0), 90 * (i % 4))
                                      for i in range(50)]}
    return {"root": "Robot", "products": products}


def rotate(v, turn):
    x, y, z = v
    c, s = {0: (1, 0), 90: (0, 1), 180: (-1, 0), 270: (0, -1)}[turn % 360]
    return [c * x - s * y, s * x + c * y, z]


def shape_volume(build):
    def one(s):
        return math.prod(s["size"]) if s["type"] == "box" else math.pi * s["r"]**2 * s["h"]
    return one(build[0]) - sum(one(s) for s in build[1:])  # assemblies use only complete cuts


def leaves(doc):
    """Every part in the assembly with path, position of its origin, turn and volume."""
    out = []

    def walk(product, path, at, turn):
        p = doc["products"][product]
        if "shape" in p:
            out.append({"path": path, "product": product, "at": at, "turn": turn, "volume": shape_volume(p["shape"])})
        for c in p.get("children", []):
            walk(c["product"], path + [c["name"]], [a + b for a, b in zip(at, rotate(c["at"], turn))], (turn + c["turn"]) % 360)
    walk(doc["root"], [], [0, 0, 0], 0)
    return out


def with_expected(doc):
    found = leaves(doc)
    parts = sum("shape" in p for p in doc["products"].values())
    return {**doc, "expected": {"instances": len(found), "parts": parts, "volume": math.fsum(x["volume"] for x in found), "leaves": found}}


# --- STEP file without a kernel ----------------------------------------------------------------------------------

def step_text(s):
    out, wide = "", ""
    for ch in s + "\0":
        if ord(ch) > 126:
            wide += f"{ord(ch):04X}"
            continue
        if wide:
            out, wide = out + f"\\X2\\{wide}\\X0\\", ""
        out += "" if ch == "\0" else ch.replace("'", "''").replace("\\", "\\\\")
    return "'" + out + "'"


class Step:
    """Smallest AP214 writer for boxes in nested assemblies. It is an input that no CAD kernel has made."""

    def __init__(self):
        self.lines = []

    def add(self, text):
        self.lines.append(text)
        return f"#{len(self.lines)}"

    def point(self, v):
        return self.add("CARTESIAN_POINT('',(" + ",".join(f"{float(x)!r}" for x in v) + "))")

    def direction(self, v):
        return self.add("DIRECTION('',(" + ",".join(f"{float(x)!r}" for x in v) + "))")

    def axes(self, at, z=(0, 0, 1), x=(1, 0, 0)):
        return self.add(f"AXIS2_PLACEMENT_3D('',{self.point(at)},{self.direction(z)},{self.direction(x)})")

    def solid(self, name, size):
        corner = [(i & 1, i >> 1 & 1, i >> 2 & 1) for i in range(8)]
        points = [[c * s for c, s in zip(k, size)] for k in corner]
        vertex = [self.add(f"VERTEX_POINT('',{self.point(p)})") for p in points]
        edge = {}
        for a in range(8):
            for bit in range(3):
                b = a | 1 << bit
                if b != a:
                    d = [float(i == bit) for i in range(3)]
                    line = self.add(f"LINE('',{self.point(points[a])},{self.add(f'VECTOR({chr(39)}{chr(39)},{self.direction(d)},1.0)')})")
                    edge[a, b] = self.add(f"EDGE_CURVE('',{vertex[a]},{vertex[b]},{line},.T.)")
        # Corners of each face, counter-clockwise when seen from outside
        faces = [((-1, 0, 0), (0, 4, 6, 2)), ((1, 0, 0), (1, 3, 7, 5)), ((0, -1, 0), (0, 1, 5, 4)),
                 ((0, 1, 0), (2, 6, 7, 3)), ((0, 0, -1), (0, 2, 3, 1)), ((0, 0, 1), (4, 5, 7, 6))]
        made = []
        for normal, ring in faces:
            use_ = [self.add(f"ORIENTED_EDGE('',*,*,{edge[min(a, b), max(a, b)]},{'.T.' if a < b else '.F.'})")
                    for a, b in zip(ring, ring[1:] + ring[:1])]
            bound = self.add(f"FACE_OUTER_BOUND('',{self.add('EDGE_LOOP(' + repr('') + ',(' + ','.join(use_) + '))')},.T.)")
            x = (0, 1, 0) if normal[0] else (1, 0, 0)
            plane = self.add(f"PLANE('',{self.axes(points[ring[0]], normal, x)})")
            made.append(self.add(f"ADVANCED_FACE('',({bound}),{plane},.T.)"))
        return self.add(f"MANIFOLD_SOLID_BREP({step_text(name)},{self.add('CLOSED_SHELL(' + repr('') + ',(' + ','.join(made) + '))')})")

    def write(self, doc):
        app = self.add("APPLICATION_CONTEXT('automotive design')")
        self.add(f"APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2010,{app})")
        pc = self.add(f"PRODUCT_CONTEXT('',{app},'mechanical')")
        pdc = self.add(f"PRODUCT_DEFINITION_CONTEXT('part definition',{app},'design')")
        mm = self.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))")
        rad = self.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")
        sr = self.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())")
        tol = self.add(f"UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),{mm},'distance_accuracy_value','')")
        ctx = self.add(f"(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT(({tol}))"
                       f"GLOBAL_UNIT_ASSIGNED_CONTEXT(({mm},{rad},{sr}))REPRESENTATION_CONTEXT('',''))")
        made = {}
        for name, p in doc["products"].items():  # children come before parents in the document
            label = step_text(name)
            product = self.add(f"PRODUCT({label},{label},'',({pc}))")
            self.add(f"PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,({product}))")
            pd = self.add(f"PRODUCT_DEFINITION('design','',{self.add(f'PRODUCT_DEFINITION_FORMATION({chr(39)}{chr(39)},{chr(39)}{chr(39)},{product})')},{pdc})")
            pds = self.add(f"PRODUCT_DEFINITION_SHAPE('','',{pd})")
            origin = self.axes((0, 0, 0))
            if "shape" in p:
                body = self.solid(name, p["shape"][0]["size"])
                rep = self.add(f"ADVANCED_BREP_SHAPE_REPRESENTATION({label},({origin},{body}),{ctx})")
            else:
                places = [self.axes(c["at"], x=rotate((1, 0, 0), c["turn"])) for c in p["children"]]
                rep = self.add(f"SHAPE_REPRESENTATION({label},({','.join([origin] + places)}),{ctx})")
            self.add(f"SHAPE_DEFINITION_REPRESENTATION({pds},{rep})")
            made[name] = pd, rep, origin
            for i, (c, place) in enumerate(zip(p.get("children", []), places if "children" in p else [])):
                cpd, crep, corigin = made[c["product"]]
                nauo = self.add(f"NEXT_ASSEMBLY_USAGE_OCCURRENCE('{len(self.lines)}',{step_text(c['name'])},'',{pd},{cpd},$)")
                shape = self.add(f"PRODUCT_DEFINITION_SHAPE('','',{nauo})")
                move = self.add(f"ITEM_DEFINED_TRANSFORMATION('','',{corigin},{place})")
                rel = self.add(f"(REPRESENTATION_RELATIONSHIP('','',{crep},{rep})"
                               f"REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({move})SHAPE_REPRESENTATION_RELATIONSHIP())")
                self.add(f"CONTEXT_DEPENDENT_SHAPE_REPRESENTATION({rel},{shape})")
        head = ("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('FRCDesign test fixture'),'2;1');\n"
                "FILE_NAME('assembly.step','2026-01-01T00:00:00',(''),(''),'generate.py','','');\n"
                "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n")
        return head + "".join(f"#{i}={t};\n" for i, t in enumerate(self.lines, 1)) + "ENDSEC;\nEND-ISO-10303-21;\n"


# --- output ------------------------------------------------------------------------------------------------------

def tidy(v):
    if isinstance(v, float):
        return int(v) if v == int(v) else round(v, 9)
    if isinstance(v, dict):
        return {k: tidy(x) for k, x in v.items()}
    return [tidy(x) for x in v] if isinstance(v, (list, tuple)) else v


def render():
    small = with_expected(assembly())
    files = {name: json.dumps(tidy(v), ensure_ascii=False, indent=1) + "\n" for name, v in
             {"solids.json": solids(), "references.json": references(), "features.json": [pattern(), mirror(), merge()],
              "assembly.json": small, "robot.json": with_expected(robot())}.items()}
    files["assembly.step"] = Step().write(small)
    files["SHA256SUMS"] = "".join(f"{hashlib.sha256(t.encode()).hexdigest()}  {n}\n" for n, t in sorted(files.items()))
    return files


def main():
    files = render()
    if "--check" in sys.argv[1:]:
        wrong = [n for n, t in files.items() if not (HERE / n).exists() or (HERE / n).read_bytes() != t.encode()]
        print("different: " + ", ".join(wrong) if wrong else f"{len(files)} files are up to date")
        return 1 if wrong else 0
    for n, t in files.items():
        (HERE / n).write_bytes(t.encode())
    print(files["SHA256SUMS"], end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())

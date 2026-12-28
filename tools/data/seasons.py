#!/usr/bin/env python3
"""Converts the season research file into data/seasons/seasons.json: seasons.py <research seasons.json>

Only the limits that the application checks are taken over. A limit with a condition that the check does not know is left
out and stays in the notes. Breakers and wires were read separately and stay as they are in the present file.
"""

import json
import sys
from pathlib import Path

TARGET = Path(__file__).resolve().parents[2] / "data/seasons/seasons.json"
LIMITS = {
    "weight": "maxWeight", "perimeter": "framePerimeter", "start_height": "startingHeight", "extension": "horizontalExtension",
    "height": "matchHeight", "drive_motors": "motorLimit",
}
# These heights apply only at one place or time of the match
CONDITIONAL = {(2010, "height"), (2019, "height")}


def main():
    known = {s["year"]: s for s in json.loads(TARGET.read_text())}
    out = []
    for s in json.loads(Path(sys.argv[1]).read_text())["seasons"]:
        old, links = known.get(s["year"], {}), s["links"]
        new = {"year": s["year"], "game": s["game"], "source": links["manual"] or links["gamePage"], "retrieved": s["verified"]}
        notes = [s["notes"]] if s.get("notes") else []
        for ours, theirs in LIMITS.items():
            limit = s["limits"].get(theirs)
            if not limit:
                continue
            if limit.get("note"):
                notes.append(f"{limit['rule']}: {limit['note']}")
            wrong_kind = ours == "drive_motors" and limit["unit"] != "propulsion motors"
            if limit["value"] is not None and not wrong_kind and (s["year"], ours) not in CONDITIONAL:
                new[ours] = {"value": limit["value"], "unit": "" if ours == "drive_motors" else limit["unit"], "rule": limit["rule"]}
        for key in ("bumper_zone_in", "breaker", "wires", "wire_rule"):
            if key in old:
                new[key] = old[key]
        if s["fieldSize"]:
            new["field_m"] = [s["fieldSize"]["lengthMm"] / 1000, s["fieldSize"]["widthMm"] / 1000]
        for ours, theirs in {"manual": "manual", "manual_html": "manualHtml", "drawings": "fieldDrawings"}.items():
            if links.get(theirs):
                new[ours] = links[theirs]
        if s.get("announced"):
            a = s["announced"]
            new["final"] = False
            notes = [a["note"], *notes, *(c["text"] for c in a.get("previewChanges", []))]
        new["notes"] = notes
        out.append(new)
    TARGET.write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n")
    print(len(out), "seasons")


main()

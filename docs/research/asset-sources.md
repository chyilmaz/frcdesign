# Asset sources and licences

Review date: 2026-12-28. This is a technical summary, not legal advice. "Not found" means that the page did not exist or
had no relevant text. It is **not** a permission.

| Source | Content | What the terms say | Redistribution in packs |
|---|---|---|---|
| WestCoast Products | STEP on product pages | Reproduction needs written permission | No |
| AndyMark | STEP on product pages | Copying and distribution without permission are forbidden; `robots.txt` limits automated AI use | No |
| REV Robotics | STEP, Onshape | Terms page not found | No, until permission |
| Thrifty Bot | STEP, Onshape | No relevant text found | No, until permission |
| Swerve Drive Specialties | STEP | No relevant text found | No, until permission |
| goBILDA | STEP | Terms page not found | No, until permission |
| CTR Electronics | STEP, documents | Store content can be copied only to place an order | No |
| Onshape public documents | FRCDesignLib, MKCad, team robots | Public documents of free accounts have a broad licence to other users. Automated access is forbidden | Case by case; no automated export |
| FIRST playing field | Onshape, STEP | No licence text found on the page | No, until clear |
| AdvantageScopeAssets | Field and robot models | Licence not recognised | No, until clear |
| ReCalc | Motors, gears, belts, wheels as data | MIT | Yes, with notice |
| WPILib | AprilTag positions | BSD | Yes, with notice |
| Own parametric parts | Tubes, plates, gears, pulleys, simplified shapes | Ours | Yes |

## Consequences

1. Public packs contain only the last three rows and entries with written permission.
2. The catalogue can contain facts: part number, dimensions measured by us, weight with source, link.
3. The user adds a vendor file by drag and drop. The file stays on that computer.
4. A team may exchange vendor files only within the permission of the maker. The application does not upload them
   without a clear question.
5. Permission requests go to the makers before phase 3. They support teams, so an agreement is possible.

## Metadata of one asset

Required: `id`, `name`, `maker`, `partNumber`, `category`, `sourceUrl`, `licence`, `retrieved`, `units`, `files` with
SHA-256.

Optional, `unknown` when missing: `massGrams` with source, `centreOfMass`, `inertia`, `material`, `holes`, `axes`,
`ports`, `ratings`, `legalSeasons`, `replacedBy`.

## Pack

```
pack.json        name, version, format version, entries, licence notices
data/            catalogue entries
meshes/          display levels
colliders/       simplified shapes
```

- Files are stored by their SHA-256. Two versions share the files that did not change.
- A pack index lists names, versions, sizes and hashes, and is signed.
- Downloads are resumable and are checked before use.
- A project keeps the versions in `assets.lock.json`. An update of a pack never changes a project without a question.
- Cleanup shows size and last use, and does not remove files that a known project needs.

## Sources

[WCP terms](https://wcproducts.com/policies/terms-of-service) ·
[AndyMark terms](https://andymark.com/policies/terms-of-service) ·
[Onshape terms](https://www.onshape.com/en/legal/terms-of-use) ·
[FIRST playing field](https://www.firstinspires.org/resources/library/frc/playing-field) ·
[ReCalc](https://github.com/tervay/recalc)

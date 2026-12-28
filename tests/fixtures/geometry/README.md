# Geometry fixtures

Made by `generate.py` with the Python standard library. No CAD kernel, vendor file or network is used. Licence:
Apache-2.0, as the rest of the repository.

```sh
python3 generate.py          # write all files
python3 generate.py --check  # fail if a file differs from the script
```

| File | Content | Expected values |
|---|---|---|
| `solids.json` | 9 cases: box, cylinder, drilled plate, tube, union, common, fillet, chamfer, impossible fillet | Volume, number of faces and edges, or an error |
| `references.json` | One plate with a hole, 3 edge references, 8 variants | State of each reference: kept, split or lost |
| `features.json` | Plate with a hole pattern (8 variants), half a plate with a mirrored copy (5), two plates with merged faces (5) | Volume, number of faces and state of 4 to 6 references, or an error |
| `assembly.json` | Nested assembly, 15 instances of 3 parts, turned instances, a name with `Ş` | Path, volume and centre of each instance |
| `assembly.step` | The same assembly, written by the script and not by OCCT | As `assembly.json` |
| `robot.json` | 550 instances of 12 parts in 50 stations | As `assembly.json` |
| `SHA256SUMS` | SHA-256 of all files above | |

All dimensions are parameters in the JSON files and in `generate.py`. Units are millimetres and degrees. Change the
script, not the files. A new `SHA256SUMS` belongs to the same commit.

# Validation of the existing application

Status: **resolved on 2026-12-28**. Subject: "FRC Tasarım" 0.0.1, commit `d4f3e94`.

With the vendor files, all tests pass: **777 of 777 unit tests and 90 of 90 browser tests** (31 files, no repeated tests). So
every failure and skip in sections 2 and 3 had one cause, the missing vendor files, and no code defect. Source: the ZIP file
from the shared Drive, 2,386,832,578 bytes, SHA-256
`8e127dbfac139901d22e27d64bef09b3cfec8df36109b1737b25c1b412fdb899`, 16,112 entries, undamaged. The original was not changed.

The packaged application was also started and used. Measurements are in the [comparison](comparison.md#3-speed-and-memory).
Defects that were seen:

- The STEP export has one invalid solid for each SPARK MAX (10 of 2,469 solids in a 99-part robot). The vendor file read alone
  is valid. Cause not found.
- The robot of the wizard collides with its own bumper in one position. The application reports it.
- The FRC example robot opens with 9 errors.

Sections 1 to 4 below are the earlier record.

This document is only about the existing application. Results of FRCDesign are in [phase-1.md](phase-1.md). The two are
never combined into one result.

## 1. Completeness of the source

| Source | Content | Check |
|---|---|---|
| Git bundle in `frc-tasarim-yedek` | Complete source with history and tests; no vendor CAD | Reference |
| Shared Drive, macOS folder | Packaged application, upload not finished | 246 of 246 common files have the same SHA-256 as the bundle |
| Shared Drive, Windows folder | Packaged application, upload not finished | 246 of 246 common files have the same SHA-256 as the bundle |
| Shared Drive, `FRC-Tasarim-Mac.zip` (2,386,832,578 bytes) | Packaged application in one file | Only its file list was read. 246 of 246 common files have the same CRC-32 and size as the bundle |

The packages contain no tests, no desktop shell source and no development files. The bundle is therefore the only
complete source for them. No difference was found between the packages and the bundle.

Vendor data on 2026-12-28:

| Data | Expected | Drive folders | ZIP file list |
|---|---:|---:|---:|
| Vendor STEP files named by the catalogue | 615 | 117 | 615 |
| Files in `library/cache` | 3,894 | 3,894 on Windows, not complete on macOS | 3,894 |

A complete file list does not prove that the ZIP file is undamaged. That needs the download.

## 2. Test results

Environment: macOS 27.2.1, Apple M4, Node 26.14, clean copy, no vendor files. Two runs gave the same result.

| Suite | Total | Passed | Failed | Skipped |
|---|---:|---:|---:|---:|
| Unit (`vitest run`) | 777 | 468 | 34 | 275 |
| Browser (Playwright), 7 of 31 files | 20 | 13 | 7 | 0 |

The other 24 browser test files were not run.

## 3. Classification

Classes: 1 missing vendor file · 2 code defect · 3 environment · 4 unsupported platform · 5 skipped on purpose · 6 unknown.

The class describes the **observed direct cause**. It does not say that the test passes when the file exists. That is
proven only by a run with the files. Until then all 309 unit tests and 7 browser tests stay open.

### 3.1 Failed unit tests: 34, all class 1

Every failure is the same error, thrown at `src/templates/kit.ts:82`: "Bu şablonun parçası kütüphanede yok" (the part of
this template is not in the library).

| File | Failed | Part in the error |
|---|---:|---|
| `src/model/edit.test.ts` | 27 | 14 bearing, 6 goBILDA side channel, 4 NEO with MAXPlanetary, 3 `REV-21-3005` |
| `src/sim/sim.test.ts` | 6 | 5 `REV-21-3005`, 1 bearing |
| `src/check/ground.test.ts` | 1 | bearing |

### 3.2 Skipped unit tests: 275, all class 1

| Group | Tests | Evidence |
|---|---:|---|
| Setup of the file stops with the error of 3.1, so the runner reports its tests as skipped | 116 | `export.test.ts` 68 (`beforeAll`, line 28); `workCheck.test.ts` 48 (`beforeAll`, line 28); both name `REV-21-3005` |
| `skipIf` looks for a cache file of a vendor part | 157 | Table below |
| `skipIf` looks for a vendor STEP file | 2 | `scripts/neo.test.ts`: `REV-21-1650-V1.1.STEP`, `REV-21-1651.STEP` |

The first group is not a deliberate skip. It is a hidden failure: the runner counts 34 failed tests, but 5 failed files.

| Guard file in `library/cache` | Tests | Files |
|---|---:|---|
| `REV-21-3005.json` | 116 | `templates` 30, `fits` 25, `custom` 16, `custom.dista` 6, `custom.icte` 6, `lesson` 6, `saha` 6, `denetim` 5, `driveShapes` 5, `drives` 4, `rebuilt` 3, `ground` 1, `collide.hiz` 1, `why` 1, `i18n` 1 |
| `NI-roboRIO-2.json` | 18 | `wiring` 15, `wiring/alt` 2, `lighten` 1 |
| `SDS-MK4I-NEO.gorsel.json` | 15 | `swerve` |
| `am-2538.gorsel.json` | 4 | `teker` |
| `WCP-0581.json` | 2 | `design` |
| `TTB-0350.json`, `am-4626.json` | 1 each | `thrifty`, `gobek` |

Sum: 116 + 157 + 2 = 275.

### 3.3 Failed browser tests: 7, all class 1

| Test | Evidence |
|---|---|
| `araclar:47`, `dosya:5`, `gorunum:24`, `gorunum:57` | Error of 3.1 with `REV-21-3005` |
| `ilk-kullanim:9` | The page shows the error of 3.1 for `REV-21-3005`. The wizard stays open and covers the button that the test clicks |
| `kayit:87` | The test waits for part `TTB-0370`. `server/library.ts:57` leaves out every part without a STEP file |
| `yapici:117` | The test looks for "REV Control Hub" (`REV-31-1595`), which is left out for the same reason |

### 3.4 Defects of the test suite

These are defects of the tests, not proven defects of the application:

- **Guard and library do not check the same file.** Tests look for `library/cache/<part>.json`. The library lists a part only
  if its STEP file exists too. With the cache but without the STEP files, the tests start and then fail.
- 34 tests and the setup of 2 files have no guard.

## 4. How to finish

Condition: the owner says that the Drive upload is complete. Vendor files are not downloaded before that.

1. Use the ZIP file as the source. It is one file with a known size and it has the complete file list.
2. Unpack only these paths into a local directory outside every repository:

   | Path | Files | Size | Reason |
   |---|---:|---:|---|
   | `library/cache/*.json` | 1,280 | 24 MB | Geometry and display data |
   | `library/cache/<id>.glb` | 640 | 82 MB | Required by `server/library.ts:63` |
   | `library/cache/<id>.yakin.glb` | only the wheels in `teker.test.ts` | small | Compared by that test |
   | `library/vendor/**` | 615 | 4.1 GB | Required by `server/library.ts:57` |

3. Record the SHA-256 of the ZIP file and compare the CRC-32 of each unpacked file with the file list.
4. Link the two directories into the clean copy. Do not copy them into Git.
5. Run all unit tests and all 31 browser test files. Store the JSON report.
6. Classify each remaining failure again. A test that fails with the files present is class 2, 3 or 6.
7. Update this document. The item is closed when every test has passed or has a proven class.

Not needed: `node_modules`, Electron files, `library/cache/*.hazir`, `orta` and `uzak` meshes.

## 5. Effect on FRCDesign

None on phase 1. Before behaviour is ported from the existing application, the tests that describe it must have a proven
result. This applies to templates, wizard, fit suggestions, joint check, wiring, export and replacement of parts.

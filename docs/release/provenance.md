# Provenance and permission checklist

- State: **published on 2026-12-30 by a decision of the project owner.** Section 1 stays open; it blocks each port of code from the
  existing application.
- Date: 2026-12-30

This document lists what is known and what must be proven. It makes no claim about ownership and is not legal advice.
"Reported" means that a person said it and no document was seen.

## 1. Existing application

| # | Question | Known | Needed | State |
|---|---|---|---|---|
| 1.1 | Who owns the repository `frc-tasarim-yedek`? | Access was given to this project | Name of the account owner, confirmed by that person | Open |
| 1.2 | Who wrote the code? | The history has two author names: `kuzeytoprak` (77 commits) and `tkuzey` (26 commits, including the first two) | Real person behind each name | Open |
| 1.3 | Are the two names the same person? | **Not established.** Similar names prove nothing | Written statement from each account | Open |
| 1.4 | Who owns the copyright? | Not known. Possible owners: each author, a team, a school, an employer | Statement of each author, also about the rights of others | Open |
| 1.5 | Is there code from other people or from generators? | Not examined line by line | Statement of the authors; examination of each ported file | Open |
| 1.6 | Is there a licence? | **No** licence file for the application and no licence entry in `package.json`. The only one, `data/recalc/LICENSE.txt` (MIT), covers the ReCalc data | See section 3 | Open |

## 2. FRCDesign

| # | Question | Known | Needed | State |
|---|---|---|---|---|
| 2.1 | Who owns the repository? | GitHub account `chyilmaz`; commits under the name `tomtesal` | Confirmation that both belong to the project owner | Open |
| 2.2 | Who owns the copyright? | Not written down. The placeholder in the appendix of `LICENSE` is the original text | Name for a `NOTICE` file | Open |
| 2.3 | What does `LICENSE` cover? | Apache-2.0, for the content of this repository | It cannot cover code or data of others without their permission | Known |
| 2.4 | Is there code from the existing application? | **None.** On 2026-12-30 each long line of all versions was compared with the 22,878 long lines of that application. Only a few short usual lines and the lists of public npm packages are the same. A test script calls that application from outside | Check each pull request that ports code | Known |

Stiffness and yield strength in `materials.rs` are typical published values for 6061-T6, 7075-T6 and 5052-H32 (ASM data on
data sheets of [Protolabs](https://Protolabs.com/media/iw0mfa0k/datasheet-sm-aluminum5052-h32.pdf) and
[Aerospace Metals](https://www.aerospacemetals.com/wp-content/uploads/2023/06/Aluminum-6061-T6-6061-T651.pdf)), of ASTM A36
([UC Davis](https://sokocalo.engr.ucdavis.edu/~jeremic/Classes/ENG104/MofM_material_properties.pdf)), and the minimum of
[AMS 4928](https://saemobilus.sae.org/content/AMS4928/) for titanium.

## 3. Permission for transferred code

The project owner reported on 2026-12-28 that the author agrees to Apache-2.0
([record 0003](../decisions/0003-licence.md)). A document was not seen, and it is not clear which author name the agreement
covers.

Needed from **each** author before code is ported, or at the latest before it is published:

- [ ] Name, account name and contact
- [ ] Repository and commit up to which the permission is valid
- [ ] Statement that the person wrote the code or may license it
- [ ] Permission to use, change and publish it under Apache-2.0
- [ ] Name for the notice
- [ ] Date, and signature or a message from the author's own account
- [ ] If an author is a minor, a school or a team is involved: who else must agree

The signed copy is kept outside the repository, because it contains private data. The repository records the date and the
covered commit.

## 4. Third-party software

| Group | Licences found | Condition | State |
|---|---|---|---|
| Open CASCADE 8.0.2 | LGPL-2.1 with the [OCCT exception](https://github.com/Open-Cascade-SAS/OCCT/blob/master/OCCT_LGPL_EXCEPTION.txt) | Notice, licence text, access to the source, and a user can replace the library | In the macOS prototype package; review open (D-12) |
| Rust, geometry process (88 crates) | MIT, Apache-2.0, ISC, Zlib, BSD, Unlicense, Unicode, CC0, CDLA-Permissive-2.0 | Notices | List made for the macOS prototype package |
| Rust, window (381 crates) | Mostly MIT and Apache-2.0; 5 MPL-2.0; 18 Unicode-3.0; BSD | Notices; source of changed MPL files | List made; 11 packages have no licence text in their download ([finding](../validation/phase-1.md#35-package)) |
| Page (npm) | MIT, Apache-2.0, ISC, BSD-3-Clause; 2 MPL-2.0 packages, build tools only | Notices | List made for the macOS prototype package |

The counts come from the package metadata of the prototypes and include build tools and other systems. The macOS package
contains 139 of the Rust and npm packages. The licence texts were collected by a script and not read by a person.

## 5. CAD and data

These have their own terms. Neither Apache-2.0 nor a permission of the application authors covers them.

| Material | Known | State |
|---|---|---|
| Manufacturer CAD | Most makers forbid redistribution or give no terms ([table](../research/asset-sources.md)) | Not in this repository; stays out |
| FIRST field CAD, public Onshape documents | Terms not found or case by case | Not used |
| Part data in the existing application | Has source addresses but no licence | Not ported until each source is examined |
| `data/library/components.json` | 243 components. Numbers were read on pages and drawings of the makers; each entry has its source, date and state (224 verified, 16 partial, 3 reference). A few numbers that no page gives were measured in the STEP file of the maker, and the entry says so: the flange of the WCP bearing, and the holes for the frame tubes and the upper plate of swerve modules. Screw heads come from public tables of ASME B18.3 at bolt shops. Shapes are our own: the outer dimensions, bores and screw holes are the documented ones, and the details inside of them (fins, rims, rollers, terminals, plates and motors of a swerve module, colours) are only for the picture (`crates/frc-engine/src/detail.rs`); no maker CAD | Facts with sources; terms of each page were not reviewed |
| `data/seasons/seasons.json` | Limits read in the game manuals of FIRST, with the address of the manual. Made by `tools/data/seasons.py`. 2027 has no limits | Facts with sources; no text or picture of a manual |
| `data/fields/*.json` | Sizes and places read in the game manual, the field drawings and the AprilTag layout; each entry names its source. Own simple shapes; no FIRST CAD | Facts with sources |
| KitBot 2026, `make/kitbot.rs` | Places and sizes measured in the drawings and the STEP file that FIRST publishes in its [library](https://www.firstinspires.org/resources/library/frc/kitbot); gear ratios, current limits and capacity from the build instructions and the example program there. All shapes are our own, simple ones; the files of FIRST are not in the repository. Mass, pieces in a second and losses of the launcher are usual values, not from FIRST | Facts with sources; terms of the files were not reviewed |
| `data/fonts/barlow-semibold.json` | Outlines of [Barlow](https://github.com/jpt/barlow) SemiBold for the text of the makers, made by `tools/build/font.py` | OFL-1.1; the licence text is in `data/fonts/Barlow-OFL.txt` and goes to the notices of a package |
| Grooves of belt pulleys, `BeltProfile::groove` | Pitch, pitch line, depth and radii of HTD 3M and 5M and of GT2 2M and 3M. Read in the [Gates manual](https://www.maxiparts.com.au/Documents/Supplier/Gates/light-power-and-precision-manual.pdf), at [Raydafon](https://www.raydafon-sprockets.com/industrial-htd2m-3m-3gt-5m-5gt-8m-8yu-8mgt-14m-14mgt-20m-aluminum-timing-belt-pulley.html) and in the number tables of [freecad.gears](https://github.com/looooo/freecad.gears/blob/master/freecad/gears/timinggear.py) (its program text was not used). The outline is our own arcs and lines | Facts with sources; the exact GT2 shape of Gates is not public |
| Chains and sprockets, `make/drive.rs` | Pitch, roller and plates of ANSI B29.1 no. 25 and 35 from the [Tsubaki catalogue](https://www.ustsubaki.com/pdf/tsubaki-roller-chain-catalog-compressed.pdf). The flanks of the teeth are straight | Facts with sources |
| Patterns in `app/ui/src/tags.ts` | Numbers of the tag family 36h11 from AprilRobotics, BSD-2-Clause | Used with its notice, which is in the file |
| ReCalc data | MIT, copyright 2026 Justin Tervay | Can be used with its notice |
| Shapes in `tests/fixtures` | Made by a script in this repository | Ours |

## 6. State at the publication

- [ ] All rows in sections 1 and 2 have an answer with a document
- [x] No code of the existing application is used, so no permission of section 3 is necessary yet
- [x] The notices in section 4 are part of the package, and OCCT can be replaced
- [x] The complete history has no manufacturer CAD and no secrets. Commits have the name and the mail address of the owner
- [x] The project owner asked for the publication

No public statement is made about ownership or licence of the existing application.

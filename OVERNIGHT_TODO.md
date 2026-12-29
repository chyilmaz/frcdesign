# Overnight to do

## Next, in this order

1. Measure the frame rate and use the packaged window by hand on an unlocked screen.
2. Windows: compiler, OCCT build, program, installer, all tests. Needs the start signal of the owner.
3. More exact own shapes for components; gaps: solenoid valve, cylinder, SPARK Lite, Radio V2.
4. Wire routes in 3D; strength of joints and frames; more lessons.
5. Drawing: angles, radii, tolerances and sections. Now it has the distances of straight edges and holes.
6. WPILib connection (D-07), team work (D-09).

## Blocked

| Subject | Needs |
|---|---|
| Installer without a warning on macOS | Apple developer account (D-08) |
| Tests with Anthropic, OpenAI and Gemini | API keys, which cost money |
| Port of code from the old application | Written permission of its authors |
| Public release | [Provenance checklist](docs/release/provenance.md) |

## Known limits

- Components are simple shapes. A clean search for overlaps does not prove that real parts fit.
- Screws go from the side that points up, and a nut is always added. Threaded holes get no screw.
- The reach is a search from 100 positions; with many joints it can miss the exact largest value.
- The strength is for one straight tube or bar. It does not count holes and pockets.
- The length of a wire is an estimate along the frame. The person can write the measured one.
- The simulation was not compared with a real robot.
- A small local model can write wrong sentences. The preview shows what really changes.
- No limits for season 2027 before the manual is published.

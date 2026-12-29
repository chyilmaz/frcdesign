# Overnight to do

## Next, in this order

1. Measure the frame rate and use the packaged window by hand on an unlocked screen.
2. Bridge for CTRE and REV motors in the simulation.
3. Closed chains, solving by dragging, wheels that turn in the picture of a drawn robot.
4. More exact own shapes for components; more lessons.
5. Drawing: angles, radii, tolerances and sections.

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
- Strength is for steady forces. Impacts, fatigue and buckling are not in it, and screws have no safety value.
- A wire without a free way has an estimated length and a warning.
- The simulation was not compared with a real robot.
- A small local model can write wrong sentences. The preview shows what really changes.
- No limits for season 2027 before the manual is published.

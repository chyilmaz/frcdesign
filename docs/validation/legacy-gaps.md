# What the existing application has and FRCDesign does not

Date: 2026-12-29. Two reviews of the source of both applications, function by function. Nobody operated each function by hand, so
"present" means that the code and its place in the window exist. Numbers for speed are in [comparison.md](comparison.md).

## Large gaps

| Area | Missing in FRCDesign |
|---|---|
| Mechanisms | Named positions ("start", "collect", "score"); pull a mechanism with the mouse; closed chains such as a four-bar linkage; stop at a collision; play a joint back and forth |
| Own library | Save a mechanism for other projects; own STEP file with name, maker and mass; pictures and filters in the library; drag from the library into the view |
| Mass | Additional masses; a weighed mass for a library component; infill of printed parts |
| Screws | Choice of the screw system, M3, M5, rivets, washers; no screw goes in a threaded hole |
| Rules | All rules of FTC; for FRC 2026: weight with bumpers (R408), size of the bumpers (R402), start overhang (R102), one direction (R106), list of motors (R501); typing limits of an unpublished season in the project |
| Will it work | A joint without a motor, wheels without a drive, the way of the game piece, parts below the floor during a movement, too thin plates |
| Wiring | FTC robots by hand, holes for cables cut into plates, a wire through a chosen part, slack for each wire, a wire that goes around the main breaker, a device without a power wire |
| Calculators | Values from the design and back into it; air drag, picture and table of a shot; current for each group of motors and the highest one before a brownout; more units |
| Strength | "Strengthen the weak places" with a wanted safety |
| Simulation | Rollers, shooter and way of the piece read from the drawn parts |
| Documents | Shopping list to print with lengths of tubes and belts, all drill sheets in one file, final checklist |
| Lesson | A whole robot in 7 chapters; here 10 steps to a chassis that drives |
| Library | 640 components, 243 here. The parts folder of the team brings the others on its computers |

## Added after this comparison

Replace a part; mirror, rows, circles, align, distribute and centre placed items; groups from a selection; lock; box selection; menu of
the right mouse button; exact place and angle; a magnet that also turns the part and goes to the next place with Tab; exploded
view; steps of the assembly in 3D; marks of the centre of mass; hidden side panels; measures of holes, edges and faces.

## Lost when a project of the existing application is opened

Belts, chains and ropes, named positions (they become notes), additional masses, routes of wires, closed chains.
The window shows the list.

## Found and repaired during this comparison

- Bumpers, game pieces and field elements counted for the frame perimeter and the weight, so a good robot failed R104.
- Batteries of the parts folder were not known as batteries, so the weight for R103 was 5.8 kg too high.
- An STL file of a robot with maker CAD had 3.5 GB; it has 0.5 GB now, and needs 2.4 s instead of 36 s.

## Found and still open

- The automatic wiring of an opened robot is worse: 29 wires instead of 54, and 12 of them without a route. The motors in the
  swerve modules of the parts folder are not known, so their controllers stay without a motor.
- "What fits" needs about 8 s for one tube with 776 candidates.
- The first search for collisions in all positions needs 7 to 17 s in a new process, and 0.1 to 0.6 s after that.
- One change of a tube with many holes needs 0.34 s, more than the 0.23 s of the existing application, which draws a simple shape.
- The search for items in the same place lists 301 pairs in a robot where the existing application lists none. Most are hubs in
  gears and wheels and screws; the existing application leaves out pressed parts and parts of one body.

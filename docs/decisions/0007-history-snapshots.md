# 0007: History with shared copies, and project format 3

- Status: provisionally accepted (built during the autonomous session of 2026-12-28; waits for the project owner)
- Date: 2026-12-28

## Context

The first document core kept a list of reversible edits for each command. Format 3 has features, sketches, nested
assemblies, joints, mechanisms, wires and notes. Each new kind of data would need its own reversible edit, and a wrong
inverse damages a project without a message.

## Options

| Option | For | Against |
|---|---|---|
| Reversible edits for each kind | Small steps; ready for merge | An inverse for each kind of change; hidden errors |
| Copy of the document for each step, unchanged entities are shared | Undo is exact by construction; one mechanism for undo, autosave and a proposal of the assistant | Changes must be found by comparison |

## Decision

A command makes a new document. The history keeps the document before each step, at most 500 steps. Entities that did not
change are shared in memory. A proposal of the assistant is a draft document, which becomes one step when it is accepted.

The project format is 3: `project.json` and one file for each part, assembly, mechanism, wire and note. Format 2 is read and changed to
format 3 after a copy to `.local/backup-format-2/`. This stays inside [0005](0005-project-format.md).

## Consequences

- Undo of any change needs 1.1 ms in the 569-item robot ([measurements](../validation/v0.1.0.md)).
- An earlier application that knows only format 2 refuses the project.
- Comparison and merge of versions (phase 6) must compare entities by ID. The stable IDs are still there.

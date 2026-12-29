# Work with Claude in FRCDesign

Claude Code, Claude Desktop and other programs that speak MCP can work in the project that is open in FRCDesign. You use
your own Claude account in Claude. FRCDesign needs no API key for this.

## Connect

1. Open FRCDesign. On macOS it must be in the folder *Applications*.
2. Open *Settings → Claude* and switch on **Claude may work in the open project**.
3. Press **Copy the prompt** and paste it into Claude Code. Claude Code runs the command, checks the connection, asks if it may
   work without a question for each step, and reads the map of the tools.
4. Start a new session as Claude Code says, and ask, for example: *Look at the robot in FRCDesign and tell me what is wrong.*

*Other ways to connect* on the same page has the plain command and the text for Claude Desktop (*Settings → Developer → Edit
Config*; if the file has `mcpServers` already, add only the `frcdesign` entry).

FRCDesign must be open while Claude works. The red bar then shows **Claude is editing** and what it does.

![A robot that a client made with calls only](../images/24-robot-by-mcp.png)

## How changes arrive

Choose it in the settings:

| Mode | Effect |
|---|---|
| Go into the project directly (normal) | Each call or batch is one step. New items are green for 5 seconds. *Undo* takes a step back |
| Ask me first | The changes wait as one proposal. You preview, accept or discard it |

You can work at the same time. Your edits are not lost: a call that comes during your edit runs again on the newer project. If
you change the project while a proposal waits, the proposal is not valid any more and Claude must make it again.

Claude can undo only its own steps.

![A proposal that waits](../images/25-mcp-proposal.png)

## What Claude can do

- Read the project, search the library, make plates and tubes, place and move components, build templates, change dimensions,
  make plates lighter, set mechanisms and wiring, check and simulate
- Many changes in one call (`batch`). They are one step, and nothing changes if one of them fails
- Pictures of the 3D view from any side; your view does not move
- Read what you have selected
- Undo, redo, save, and export to a path

It cannot run other programs, read your files, or open another project. It replaces a file only with the option `overwrite`.

### The map

Claude reads one file before it starts: `claude-guide.md` in the data directory, or the tool `guide`. It has the axes, the fast way
to work, which tool fits which wish, the commands with examples and all keys of the library. So Claude does not have to look for
them with many calls. FRCDesign writes the file again at each start.

## Security

- The connection is off until you switch it on. It works only on this computer.
- Each start has a new random key. It is in `mcp.json` in the data directory, which only your user can read. Programs that run
  as your user can read it too.
- The project data that Claude reads goes to its provider, as with every question to Claude.
- The tab **Log** shows every call.

## Problems

| Message | Solution |
|---|---|
| FRCDesign is not open | Start FRCDesign, then ask again. Claude needs no new start |
| The connection is off | Switch it on in the settings |
| The window did not answer in 20 s | Bring the window of FRCDesign to the front |
| Claude does not find FRCDesign after you moved it | Copy the text from the settings again. For Claude Code, first run `claude mcp remove --scope user frcdesign` |

If two windows of FRCDesign are open, Claude works in the one that started last or switched the connection on last.

## For developers

Claude starts `<program> mcp <data directory>`. This process speaks MCP over standard input and output and sends the calls to the
window over HTTP on 127.0.0.1. It supports the revision 2026-07-28 and, with `initialize`, 2025-11-25, 2025-06-18 and 2024-11-05.
Code: `crates/frc-app/src/mcp`. A new tool in `crates/frc-ai/src/tools.rs` is available without more work and stands in the map; add its name to `READ`
if it changes nothing.

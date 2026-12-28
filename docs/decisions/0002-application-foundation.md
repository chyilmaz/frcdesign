# 0002: Application foundation

- Status: accepted
- Date: 2026-12-28
- Proposal: D-02

## Context

The existing application runs TypeScript source through a development server inside Electron. Its project format,
geometry service and packaging must change for the scope in [0001](0001-cad-depth.md). The new application must run on
macOS and Windows for many years.

## Options

| Option | For | Against |
|---|---|---|
| Continue the existing application | First results are fastest | The main parts change anyway; old limits stay |
| Rust core, Tauri 2 shell, React and three.js interface | One core for all systems; useful interface code and logic can be ported | Two languages; two different web views |
| Native Rust interface | Most control of graphics | Trees, tables, forms and text are new work; no reuse of interface code |

## Decision

Rust core with a Tauri 2 shell. The interface uses React, TypeScript and three.js with WebGL 2.

## Consequences

- Engineering results come only from the Rust core. The interface shows them.
- The viewport is one module with a small interface. A native renderer can replace it if phase 1 shows that the frame
  rate is not sufficient.
- macOS and Windows are both built and started at every milestone.
- Logic from the existing application is ported with its tests, after its authors agree (D-03).
- Tauri 3 is not used before it has a stable release.

# Renderer evaluation

- State: **evaluation, phase 2**. No renderer is replaced in milestone 2.1.
- Date: 2026-12-28
- Decision owner: D-02 ([application foundation](../decisions/0002-application-foundation.md)) already allows replacing the
  viewport with a native renderer **if** phase 1 shows the frame rate is not sufficient. This document records the evidence
  and the recommendation; it does not change D-02.

Values are marked **measured** (on this project's hardware) or **expected** (from documents and experience). No renderer is
called faster than another without a reproducible measurement.

## 1. The question

The phase 1 viewport (three.js in WKWebView) was **measured** at a steady **72 fps** on a 144 Hz macOS display, with a
focused window and no load ([benchmark](../validation/phase-1-benchmarks.md#4-drawing)). The same scene takes about **1 ms
per image off screen**: the graphics work is not the limit. The page receives frames at half the display refresh. So:

- The old 60 fps target is **met** (72 ≥ 60).
- The 120 fps target is **not met**. The cause is **not proven**. An earlier version of this document said that no setting can
  change it, but none was tested. WebKit has a preference that keeps page updates near 60 frames per second.

The first question is therefore whether that preference is the cause. Only if it is not, the question is whether 120 fps
is worth leaving the web view.

## 2. Options

| Option | What it is | macOS | Windows | Picking | Instancing | Large assemblies | Maintenance |
|---|---|---|---|---|---|---|---|
| three.js + WKWebView (current) | WebGL 2 in the system web view | Works; **72 fps** (measured), cause open | WebView2 is Chromium; cap unknown, likely higher (expected) | GPU ray/CPU ray, working | Works (InstancedMesh) | Good to mid; WebGL 2 limits | Low; code exists |
| three.js + WebView2 only | Same engine, Chromium view | n/a | Expected full refresh; **not measured** | Same | Same | Same | Low |
| Native **wgpu** surface in Tauri | Rust renderer drawing to a child surface, bypassing the web view | Full refresh **expected** (Metal under wgpu) | Full refresh expected (DX12/Vulkan) | Own GPU-id or CPU pick (new) | Own instancing (new) | Best; modern API, compute | **High**; new renderer, UI overlay, text, gizmos |
| Native **Metal** directly | Apple-only renderer | Full refresh expected | **None**; second renderer needed for Windows | New | New | Best on macOS | High and macOS-only; rejected for a cross-platform product |
| three.js + WebGPU | WebGPU backend in the web view | WKWebView WebGPU is immature (expected) | Chromium WebGPU better (expected) | Same | Same | Better than WebGL 2 | Low-mid; depends on web-view WebGPU support |

Metal-only is rejected: Windows is a required platform (D-02), so a macOS-only renderer would need a second renderer
anyway, which is what wgpu avoids.

## 3. What 72 fps costs

- 72 fps is smooth. The cost is only against a **120 fps** goal, which is a comfort/motion-clarity target on
  high-refresh panels, not a correctness or engineering target. Mass, interference, rules and export do not depend on it.
- The measured click latency is 28 ms and startup is well within target; these do not improve by changing renderer.
- Therefore this is a **real but low-severity** limit for milestone 2.1, whose goal is correctness of the document and
  geometry lifecycle, not motion at 120 fps.

## 4. Recommendation

1. **Keep three.js + the system web view for milestone 2.1.** It is validated, it meets 60 fps, and replacing it now would
   put the renderer, picking, instancing, text and gizmos — none of them the milestone's purpose — on the critical path.
2. **Keep the renderer replaceable behind a narrow interface.** The viewport is already one module (`ui/src/view.ts`) with
   a small surface: `load(model)`, `highlight(node)`, `fit()`, `pick(x, y)`, `draw()`, resize. Phase 2 keeps this surface
   stable and documents it as the renderer boundary, so a native renderer can be dropped in later without touching the
   document core or the command system.
3. **First test the WebKit preference for page updates** in a small separate program. It is much less work than a renderer.
4. **Before committing to wgpu, build a small isolated prototype and measure.** The claim "native reaches 120 fps on this
   display" is **expected, not measured**. A throw-away wgpu window that draws the 550-instance robot and reports its
   on-screen frame rate on the same Mac is the only honest way to decide. Until that prototype shows a clear, reproducible
   win and the migration is justified, the working viewport is not replaced.
5. **Re-check WebView2 on Windows** when the Windows build happens (separately authorised): measure the on-screen frame
   rate there. If Chromium's WebView2 gives the full refresh, the limit is macOS-only and the case for a native renderer
   weakens further.

## 5. What this means for phase 2 code

- `view.ts` stays the single renderer module. Its public methods are the renderer interface; the document/command core
  never imports three.js and never assumes a specific renderer.
- No wgpu or Metal dependency is added in milestone 2.1.
- A `docs/research/renderer-evaluation.md` follow-up records the isolated wgpu measurement if and when it is built.

## 6. Open, measured vs expected

| Statement | Basis |
|---|---|
| The page gets 72 fps on a 144 Hz display | **Measured** |
| This is a fixed limit of WKWebView | **Not proven**; the WebKit preference is not tested |
| three.js renders this scene far above 120 fps off screen | **Measured** (about 1 ms for each image) |
| WebView2 (Windows) gives a higher on-screen rate | **Expected**; not measured |
| wgpu/Metal reaches 120 fps on this display | **Expected**; needs an isolated prototype |
| A native renderer costs significantly more to build and maintain | **Expected**, from the list in section 2 |

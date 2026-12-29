/** Buttons of the mouse in the 3D view, and the touchpad */
import { MOUSE } from "three";
import type { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { Mouse } from "./types";

type Way = "turn" | "move" | "near" | null;
type Held = Pick<PointerEvent, "button" | "ctrlKey" | "metaKey" | "shiftKey">;

/**
 * What a drag with this button does. The buttons of other programs are the ones of their help pages:
 * Onshape https://cad.onshape.com/help/Content/View/view_navigation_and_the_view_cube.htm,
 * Fusion https://help.autodesk.com/cloudhelp/ENU/Fusion-GetStarted/files/GUID-878489CD-3A23-4303-8450-C2F4F8E410B1.htm,
 * SolidWorks https://help.solidworks.com/2021/English/SolidWorks/sldworks/r_Middle_Mouse_Button.htm,
 * Blender https://docs.blender.org/manual/en/3.4/editors/3dview/navigate/navigation.html
 */
export function wayOf(buttons: string, e: Held): Way {
  const mod = e.ctrlKey || e.metaKey;
  const middle = e.button === 1;
  switch (buttons) {
    case "onshape": return e.button === 2 ? (mod ? "move" : "turn") : middle ? "move" : null;
    case "fusion": return !middle ? null : e.shiftKey ? (mod ? "near" : "turn") : "move";
    case "solidworks": return !middle ? null : mod ? "move" : e.shiftKey ? "near" : "turn";
    case "blender": return !middle ? null : e.shiftKey ? "move" : mod ? "near" : "turn";
    default: return middle ? "near" : (e.button === 2) === (mod || e.shiftKey) ? "turn" : "move";
  }
}

/** Stands before the controls and tells them what a button means now. Gives a function that takes other settings. */
export function follow(area: HTMLElement, controls: OrbitControls) {
  let now: Mouse = { buttons: "", pan_speed: 1, zoom_speed: 1, reverse: false, touchpad: false };
  area.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "touch") return;
    const way = wayOf(now.buttons, e);
    // The controls swap turning and moving while a key is held
    const swap = e.ctrlKey || e.metaKey || e.shiftKey;
    const action = way === null ? null : way === "near" ? MOUSE.DOLLY : (way === "turn") === swap ? MOUSE.PAN : MOUSE.ROTATE;
    controls.mouseButtons = { LEFT: action, MIDDLE: action, RIGHT: action };
    controls.zoomSpeed = now.zoom_speed;
  }, true);
  area.addEventListener("wheel", (e) => {
    controls.zoomSpeed = now.reverse ? -now.zoom_speed : now.zoom_speed;
    // A pinch comes as a wheel with Ctrl
    if (!now.touchpad || e.ctrlKey || !controls.enabled) return;
    e.preventDefault();
    e.stopPropagation();
    const unit = (e.deltaMode ? 16 : 1) * now.pan_speed;
    controls.pan(-e.deltaX * unit, -e.deltaY * unit);
  }, { capture: true, passive: false });
  return (mouse: Mouse) => {
    now = mouse;
    controls.panSpeed = mouse.pan_speed;
  };
}

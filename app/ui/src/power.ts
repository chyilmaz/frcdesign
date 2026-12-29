/** Low power mode: what the settings are in truth while it is on. The settings of the person stay for later. */
import type { Settings } from "./types";

/** By the name of the setting */
export const LOW: Record<string, unknown> = {
  "look.quality": "fast", "look.shadows": false, "look.corners": false, "look.motion": "off", "look.detail": "coarse", "look.resolution": 0.75, "look.pictures_s": 30,
  overlaps_auto: false,
};

export const effective = (x: Settings): Settings =>
  x.low_power ? { ...x, overlaps_auto: false, look: { ...x.look, quality: "fast", shadows: false, corners: false, motion: "off", detail: "coarse", resolution: 0.75, pictures_s: 30 } } : x;

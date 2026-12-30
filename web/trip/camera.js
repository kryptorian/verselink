// How the map of space is looked at: from straight above, or turned around its middle and leaned back.
// Nothing gets smaller further away, so distances in the plane stay comparable.

/** The furthest it leans back, in radians: nearly from the side, but the plane never becomes a line. */
export const SIDE = 1.31;

/** `bear`: turned around the middle, `tip`: leaned back from straight above (0), both in radians. */
export function camera(bear = 0, tip = 0) {
  const cb = Math.cos(bear), sb = Math.sin(bear), ct = Math.cos(tip), st = Math.sin(tip);
  return {
    bear, tip, flat: !bear && !tip,
    /** From x, y, z to the right (x), up (y) and towards you (d). */
    to(x, y, z = 0) { const w = x * sb + y * cb; return { x: x * cb - y * sb, y: w * ct + z * st, d: z * ct - w * st }; },
    /** The place of the plane that shows so far to the right and up. */
    plane(right, up) { const w = up / ct; return { x: right * cb + w * sb, y: w * cb - right * sb }; },
    /** For a canvas: from the map seen from above (down is positive) to this view of the plane. */
    matrix: [cb, -sb * ct, sb, cb * ct],
  };
}

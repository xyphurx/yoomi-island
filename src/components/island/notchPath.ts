/**
 * Symmetrical Floating Dynamic Island Capsule stage constants & integer pixel snapping.
 *
 * Replaces the legacy full-stage 920×640 Bezier clip-path notch with a tight,
 * GPU-composited 4-corner-rounded capsule container:
 * - Desktop states (mini / compact / full) float cleanly at `top: 6px`
 *   (leaving a crisp 6px breathing gap below MyDockFinder's 24px top bar).
 * - Fullscreen peek strip (`fullscreen-strip`) sits flush at `top: 0px` (`116 × 6` px).
 * - Width is always snapped to EVEN integer pixels (`Math.round(w / 2) * 2`) so
 *   `left: 50%; transform: translate3d(-50%, 0, 0)` lands left and right edges on
 *   exact integer logical pixels with zero 0.5px border/shadow asymmetry.
 */

export const STAGE_WIDTH = 920;
export const STAGE_HEIGHT = 640;
export const STAGE_CENTER_X = STAGE_WIDTH / 2;

export interface CapsuleGeom {
  top: number;
  w: number;
  h: number;
  r: number;
}

export interface SnappedCapsuleGeom {
  top: number;
  w: number;
  h: number;
  r: number;
}

export function snapCapsuleGeom(geom: CapsuleGeom): SnappedCapsuleGeom {
  const w = Math.max(24, Math.round(geom.w / 2) * 2);
  const h = Math.max(4, Math.round(geom.h));
  const top = Math.max(0, Math.round(geom.top));
  const r = Math.max(2, Math.min(Math.round(geom.r), Math.floor(h / 2)));
  return { top, w, h, r };
}

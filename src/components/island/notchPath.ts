/**
 * Symmetrical Floating Dynamic Island Capsule stage constants & integer pixel snapping.
 *
 * v3 Ultra-Light Resident Stage: 600 × 340 (65% smaller DWM surface; full workbench
 * and settings live in an independent on-demand Tauri window destroyed on close).
 */

export const STAGE_WIDTH = 600;
export const STAGE_HEIGHT = 340;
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

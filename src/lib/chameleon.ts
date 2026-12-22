import type { ResolvedTheme } from '../types/widget';

export type RgbTuple = [number, number, number];

export type PreviewWallpaperId = 'forest' | 'white' | 'midnight';

export interface PreviewWallpaperPreset {
  id: PreviewWallpaperId;
  label: string;
  rgb: RgbTuple;
}

export const PREVIEW_WALLPAPERS: readonly PreviewWallpaperPreset[] = [
  { id: 'forest', label: '森林绿', rgb: [44, 76, 64] },
  { id: 'white', label: '纯白底', rgb: [250, 252, 255] },
  { id: 'midnight', label: '深夜蓝', rgb: [16, 26, 48] },
] as const;

export const DEFAULT_BACKDROP_RGB: RgbTuple = [44, 72, 66];

export interface ChameleonPalette {
  resolvedTheme: ResolvedTheme;
  /** Human-readable fusion family shown in SettingsPanel */
  label: string;
  /** Live preview dot color for the segmented theme picker */
  swatch: string;
  /** CSS custom property map applied onto document.documentElement */
  vars: Record<string, string>;
}

const CHAMELEON_VAR_KEYS = [
  '--di-surface',
  '--di-surface-solid',
  '--di-wb-bg',
  '--di-wb-sidebar',
  '--di-card-bg',
  '--di-input-bg',
  '--di-text',
  '--di-text-dim',
  '--di-accent',
  '--di-on-accent',
  '--di-accent-soft',
  '--di-border',
  '--di-hover',
  '--di-active',
  '--di-rim-top',
  '--di-flow',
  '--di-gloss-top',
  '--di-gloss-bottom',
  '--di-shadow',
  '--di-strip-a',
  '--di-strip-b',
  '--di-strip-glow',
] as const;

export function rgbToHsl(r: number, g: number, b: number): { h: number; s: number; l: number } {
  const rn = Math.max(0, Math.min(255, r)) / 255;
  const gn = Math.max(0, Math.min(255, g)) / 255;
  const bn = Math.max(0, Math.min(255, b)) / 255;

  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  const d = max - min;

  if (d < 1e-5) {
    return { h: 204, s: 0, l };
  }

  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) {
    h = ((gn - bn) / d + (gn < bn ? 6 : 0)) * 60;
  } else if (max === gn) {
    h = ((bn - rn) / d + 2) * 60;
  } else {
    h = ((rn - gn) / d + 4) * 60;
  }

  return { h: (h + 360) % 360, s, l };
}

/**
 * Harmonic Cool-Fusion Palette Generator:
 * - White / near-white backgrounds -> Translucent Crisp Blue-White ("蓝白")
 * - Green / forest / mint / olive backgrounds -> Translucent Cyan-Blue ("青蓝")
 * - All other backgrounds -> Harmonic cool cyan-blue arc pull ("星海融合")
 */
export function computeChameleonPalette(r: number, g: number, b: number): ChameleonPalette {
  const { h: bgH, s: bgS, l: bgL } = rgbToHsl(r, g, b);

  // Case 1 — Bright / White / Near-White background -> "蓝白 (Translucent Crisp Blue-White)"
  if (bgL >= 0.72 && bgS < 0.22) {
    return {
      resolvedTheme: 'light',
      label: '冰透蓝白',
      swatch: '#2b7de9',
      vars: {
        '--di-surface': 'rgba(228, 242, 255, 0.76)',
        '--di-surface-solid': 'rgba(240, 248, 255, 0.94)',
        '--di-wb-bg': '#f3f8ff',
        '--di-wb-sidebar': '#e7f1fd',
        '--di-card-bg': 'rgba(216, 235, 255, 0.55)',
        '--di-input-bg': 'rgba(255, 255, 255, 0.78)',
        '--di-accent': '#2b7de9',
        '--di-on-accent': '#ffffff',
        '--di-accent-soft': 'rgba(43, 125, 233, 0.14)',
        '--di-text': '#132d4e',
        '--di-text-dim': 'rgba(28, 68, 118, 0.72)',
        '--di-border': 'rgba(72, 145, 235, 0.24)',
        '--di-hover': 'rgba(43, 125, 233, 0.09)',
        '--di-active': 'rgba(43, 125, 233, 0.16)',
        '--di-rim-top': 'rgba(255, 255, 255, 0.92)',
        '--di-flow': 'rgba(43, 125, 233, 0.44)',
        '--di-gloss-top': 'rgba(255, 255, 255, 0.34)',
        '--di-gloss-bottom': 'rgba(147, 197, 253, 0.12)',
        '--di-shadow': 'rgba(25, 65, 120, 0.14)',
        '--di-strip-a': '#60a5fa',
        '--di-strip-b': '#2b7de9',
        '--di-strip-glow': 'rgba(43, 125, 233, 0.44)',
      },
    };
  }

  // Case 2 — Green / Forest / Mint / Olive background -> "青蓝 (Translucent Cyan-Blue)"
  if (bgH >= 68 && bgH <= 178 && bgS >= 0.10) {
    const rawTargetH = 188 + (bgH - 120) * 0.22;
    const targetH = Math.round(Math.max(184, Math.min(202, rawTargetH)) * 10) / 10;

    if (bgL < 0.58) {
      const surfL = Math.round(16 + bgL * 18);
      const accentH = Math.round((targetH - 4) * 10) / 10;
      const rimH = Math.round((targetH - 6) * 10) / 10;
      return {
        resolvedTheme: 'dark',
        label: '森雾青蓝',
        swatch: `hsl(${accentH}, 90%, 70%)`,
        vars: {
          '--di-surface': `hsla(${targetH}, 46%, ${surfL}%, 0.70)`,
          '--di-surface-solid': `hsla(${targetH}, 44%, 18%, 0.94)`,
          '--di-wb-bg': `hsl(${targetH}, 42%, 13%)`,
          '--di-wb-sidebar': `hsl(${targetH}, 44%, 10.5%)`,
          '--di-card-bg': `hsla(${targetH}, 40%, 23%, 0.58)`,
          '--di-input-bg': `hsla(${targetH}, 45%, 13%, 0.66)`,
          '--di-accent': `hsl(${accentH}, 90%, 74%)`,
          '--di-on-accent': `hsl(${targetH}, 56%, 11%)`,
          '--di-accent-soft': `hsla(${targetH}, 85%, 68%, 0.16)`,
          '--di-text': `hsl(${targetH}, 60%, 94%)`,
          '--di-text-dim': `hsla(${targetH}, 58%, 80%, 0.76)`,
          '--di-border': `hsla(${accentH}, 72%, 72%, 0.26)`,
          '--di-hover': `hsla(${targetH}, 75%, 70%, 0.11)`,
          '--di-active': `hsla(${targetH}, 80%, 70%, 0.19)`,
          '--di-rim-top': `hsla(${rimH}, 85%, 86%, 0.30)`,
          '--di-flow': `hsla(${accentH}, 90%, 74%, 0.38)`,
          '--di-gloss-top': `hsla(${rimH}, 80%, 88%, 0.08)`,
          '--di-gloss-bottom': `hsla(${targetH}, 70%, 50%, 0.04)`,
          '--di-shadow': 'rgba(4, 20, 28, 0.38)',
          '--di-strip-a': `hsl(${rimH}, 88%, 72%)`,
          '--di-strip-b': `hsl(${Math.round(targetH + 6)}, 76%, 52%)`,
          '--di-strip-glow': `hsla(${accentH}, 88%, 68%, 0.52)`,
        },
      };
    }

    const accentH = Math.round((targetH + 4) * 10) / 10;
    const textH = Math.round((targetH + 8) * 10) / 10;
    return {
      resolvedTheme: 'light',
      label: '清透青蓝',
      swatch: `hsl(${accentH}, 78%, 42%)`,
      vars: {
        '--di-surface': `hsla(${targetH}, 62%, 93%, 0.76)`,
        '--di-surface-solid': `hsla(${targetH}, 58%, 96%, 0.94)`,
        '--di-wb-bg': `hsl(${targetH}, 52%, 95.5%)`,
        '--di-wb-sidebar': `hsl(${targetH}, 48%, 92%)`,
        '--di-card-bg': `hsla(${targetH}, 56%, 89%, 0.58)`,
        '--di-input-bg': `hsla(${targetH}, 60%, 98%, 0.78)`,
        '--di-accent': `hsl(${accentH}, 78%, 38%)`,
        '--di-on-accent': '#ffffff',
        '--di-accent-soft': `hsla(${accentH}, 78%, 40%, 0.14)`,
        '--di-text': `hsl(${textH}, 58%, 18%)`,
        '--di-text-dim': `hsla(${Math.round(targetH + 6)}, 48%, 28%, 0.74)`,
        '--di-border': `hsla(${targetH}, 58%, 45%, 0.22)`,
        '--di-hover': `hsla(${accentH}, 70%, 42%, 0.09)`,
        '--di-active': `hsla(${accentH}, 74%, 42%, 0.16)`,
        '--di-rim-top': 'rgba(255, 255, 255, 0.88)',
        '--di-flow': `hsla(${accentH}, 78%, 42%, 0.42)`,
        '--di-gloss-top': 'rgba(255, 255, 255, 0.30)',
        '--di-gloss-bottom': `hsla(${targetH}, 70%, 65%, 0.10)`,
        '--di-shadow': `hsla(${textH}, 55%, 18%, 0.15)`,
        '--di-strip-a': `hsl(${targetH}, 82%, 56%)`,
        '--di-strip-b': `hsl(${textH}, 74%, 42%)`,
        '--di-strip-glow': `hsla(${targetH}, 80%, 54%, 0.45)`,
      },
    };
  }

  // Case 3 — General Harmonic Blend toward Cool Cyan-Blue (204°)
  const anchorH = 204;
  let blendedH: number;
  let sat: number;

  if (bgS < 0.08) {
    blendedH = anchorH;
    sat = 32;
  } else if (bgH >= 32 && bgH < 68) {
    // Warm amber/gold: pair with cool desaturated slate-cyan frost instead of crossing olive-yellow
    blendedH = 208;
    sat = 30;
  } else if (bgH < 32) {
    // Coral/crimson: pull 40% via the cool twilight/rose-indigo arc (avoiding 90° yellow-green)
    const coolDelta = anchorH - 360 - bgH;
    blendedH = Math.round((bgH + coolDelta * 0.4 + 360) % 360);
    sat = Math.round(28 + Math.min(1, bgS) * 14);
  } else {
    // Shortest-arc 40% pull toward 204°
    const delta = ((anchorH - bgH + 540) % 360) - 180;
    blendedH = Math.round((bgH + delta * 0.4 + 360) % 360);
    sat = Math.round(28 + Math.min(1, bgS * 1.1) * 20); // 28%..48%
  }

  if (bgL >= 0.58) {
    return {
      resolvedTheme: 'light',
      label: '晴空融合',
      swatch: `hsl(${blendedH}, 76%, 48%)`,
      vars: {
        '--di-surface': `hsla(${blendedH}, ${Math.min(58, sat + 14)}%, 94%, 0.76)`,
        '--di-surface-solid': `hsla(${blendedH}, ${Math.min(54, sat + 10)}%, 97%, 0.94)`,
        '--di-wb-bg': `hsl(${blendedH}, ${Math.min(48, sat + 10)}%, 95.5%)`,
        '--di-wb-sidebar': `hsl(${blendedH}, ${Math.min(46, sat + 8)}%, 92%)`,
        '--di-card-bg': `hsla(${blendedH}, ${Math.min(52, sat + 10)}%, 90%, 0.56)`,
        '--di-input-bg': `hsla(${blendedH}, ${Math.min(50, sat + 8)}%, 99%, 0.78)`,
        '--di-accent': `hsl(${blendedH}, 76%, 44%)`,
        '--di-on-accent': '#ffffff',
        '--di-accent-soft': `hsla(${blendedH}, 76%, 46%, 0.14)`,
        '--di-text': `hsl(${blendedH}, 48%, 18%)`,
        '--di-text-dim': `hsla(${blendedH}, 38%, 30%, 0.74)`,
        '--di-border': `hsla(${blendedH}, 52%, 48%, 0.22)`,
        '--di-hover': `hsla(${blendedH}, 65%, 48%, 0.09)`,
        '--di-active': `hsla(${blendedH}, 70%, 48%, 0.16)`,
        '--di-rim-top': 'rgba(255, 255, 255, 0.90)',
        '--di-flow': `hsla(${blendedH}, 78%, 48%, 0.42)`,
        '--di-gloss-top': 'rgba(255, 255, 255, 0.30)',
        '--di-gloss-bottom': `hsla(${blendedH}, 65%, 70%, 0.10)`,
        '--di-shadow': `hsla(${blendedH}, 48%, 18%, 0.15)`,
        '--di-strip-a': `hsl(${blendedH}, 84%, 60%)`,
        '--di-strip-b': `hsl(${blendedH}, 74%, 45%)`,
        '--di-strip-glow': `hsla(${blendedH}, 82%, 56%, 0.46)`,
      },
    };
  }

  const surfL = Math.round(14 + bgL * 18);
  return {
    resolvedTheme: 'dark',
    label: '深海星蓝',
    swatch: `hsl(${blendedH}, 88%, 72%)`,
    vars: {
      '--di-surface': `hsla(${blendedH}, ${sat}%, ${surfL}%, 0.72)`,
      '--di-surface-solid': `hsla(${blendedH}, ${sat}%, ${Math.min(24, surfL + 3)}%, 0.94)`,
      '--di-wb-bg': `hsl(${blendedH}, ${sat}%, 12.5%)`,
      '--di-wb-sidebar': `hsl(${blendedH}, ${sat}%, 10%)`,
      '--di-card-bg': `hsla(${blendedH}, ${Math.max(24, sat - 4)}%, ${Math.min(28, surfL + 6)}%, 0.58)`,
      '--di-input-bg': `hsla(${blendedH}, ${sat}%, ${Math.max(10, surfL - 4)}%, 0.66)`,
      '--di-accent': `hsl(${blendedH}, 88%, 75%)`,
      '--di-on-accent': `hsl(${blendedH}, 52%, 11%)`,
      '--di-accent-soft': `hsla(${blendedH}, 84%, 70%, 0.16)`,
      '--di-text': `hsl(${blendedH}, 52%, 94%)`,
      '--di-text-dim': `hsla(${blendedH}, 50%, 80%, 0.76)`,
      '--di-border': `hsla(${blendedH}, 68%, 74%, 0.24)`,
      '--di-hover': `hsla(${blendedH}, 72%, 72%, 0.11)`,
      '--di-active': `hsla(${blendedH}, 78%, 72%, 0.19)`,
      '--di-rim-top': `hsla(${blendedH}, 80%, 88%, 0.26)`,
      '--di-flow': `hsla(${blendedH}, 88%, 74%, 0.36)`,
      '--di-gloss-top': `hsla(${blendedH}, 75%, 88%, 0.07)`,
      '--di-gloss-bottom': `hsla(${blendedH}, 65%, 52%, 0.03)`,
      '--di-shadow': 'rgba(4, 12, 26, 0.42)',
      '--di-strip-a': `hsl(${blendedH}, 88%, 74%)`,
      '--di-strip-b': `hsl(${blendedH}, 78%, 56%)`,
      '--di-strip-glow': `hsla(${blendedH}, 86%, 68%, 0.52)`,
    },
  };
}

export function applyChameleonPaletteToDocument(palette: ChameleonPalette): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.dataset.theme = palette.resolvedTheme;
  root.dataset.chameleon = 'true';
  for (const [key, val] of Object.entries(palette.vars)) {
    root.style.setProperty(key, val);
  }
  try {
    localStorage.setItem('yoomi_last_resolved_theme', palette.resolvedTheme);
  } catch {
    // Ignore storage errors
  }
}

export function clearChameleonPaletteFromDocument(): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  delete root.dataset.chameleon;
  for (const key of CHAMELEON_VAR_KEYS) {
    root.style.removeProperty(key);
  }
}

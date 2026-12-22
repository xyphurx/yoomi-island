import { useEffect, useMemo, useState } from 'react';
import type { ResolvedTheme } from '../types/widget';
import type { ThemeMode } from './tauriBridge';
import { getDesktopState, isTauriEnv, onBackdropColor } from './tauriBridge';
import {
  applyChameleonPaletteToDocument,
  clearChameleonPaletteFromDocument,
  computeChameleonPalette,
  DEFAULT_BACKDROP_RGB,
  type ChameleonPalette,
  type RgbTuple,
} from './chameleon';

function getSystemTheme(): ResolvedTheme {
  if (typeof window === 'undefined' || !window.matchMedia) return 'light';
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

export function resolveTheme(
  mode: ThemeMode,
  dayStartHour = 7,
  nightStartHour = 19,
  now: Date = new Date()
): ResolvedTheme {
  if (mode === 'light') return 'light';
  if (mode === 'dark') return 'dark';
  if (mode === 'system') return getSystemTheme();

  const hour = now.getHours();
  if (dayStartHour < nightStartHour) {
    return hour >= dayStartHour && hour < nightStartHour ? 'light' : 'dark';
  }
  return hour >= dayStartHour || hour < nightStartHour ? 'light' : 'dark';
}

export function applyThemeToDocument(theme: ResolvedTheme): void {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem('yoomi_last_resolved_theme', theme);
    } catch {
      // Ignore storage errors
    }
  }
}

export interface ThemeState {
  resolvedTheme: ResolvedTheme;
  chameleonPalette: ChameleonPalette;
  backdropRgb: RgbTuple;
}

export function useThemeController(
  mode: ThemeMode,
  dayStartHour = 7,
  nightStartHour = 19,
  previewBackdropRgb?: RgbTuple
): ThemeState {
  const inTauri = isTauriEnv();
  const [nativeBackdropRgb, setNativeBackdropRgb] = useState<RgbTuple>(DEFAULT_BACKDROP_RGB);

  // Subscribe to native Win32 GDI backdrop color sampling in Tauri
  useEffect(() => {
    if (!inTauri) return;
    let mounted = true;

    void getDesktopState().then((desktop) => {
      if (!mounted || !desktop?.backdropRgb) return;
      const [r, g, b] = desktop.backdropRgb;
      setNativeBackdropRgb([r, g, b]);
    });

    const unlisten = onBackdropColor((payload) => {
      if (!mounted) return;
      setNativeBackdropRgb([payload.r, payload.g, payload.b]);
    });

    return () => {
      mounted = false;
      unlisten();
    };
  }, [inTauri]);

  const effectiveRgb: RgbTuple = inTauri
    ? nativeBackdropRgb
    : (previewBackdropRgb ?? DEFAULT_BACKDROP_RGB);

  const chameleonPalette = useMemo(
    () => computeChameleonPalette(effectiveRgb[0], effectiveRgb[1], effectiveRgb[2]),
    [effectiveRgb[0], effectiveRgb[1], effectiveRgb[2]]
  );

  const [staticResolved, setStaticResolved] = useState<ResolvedTheme>(() =>
    resolveTheme(mode === 'chameleon' ? 'auto-time' : mode, dayStartHour, nightStartHour)
  );

  useEffect(() => {
    if (mode === 'chameleon') {
      applyChameleonPaletteToDocument(chameleonPalette);
      return undefined;
    }

    clearChameleonPaletteFromDocument();

    const sync = () => {
      const next = resolveTheme(mode, dayStartHour, nightStartHour);
      setStaticResolved(next);
      applyThemeToDocument(next);
    };

    sync();

    if (mode === 'auto-time') {
      const id = window.setInterval(sync, 60_000);
      return () => window.clearInterval(id);
    }

    if (mode === 'system' && typeof window !== 'undefined' && window.matchMedia) {
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      const onChange = () => sync();
      mq.addEventListener('change', onChange);
      return () => mq.removeEventListener('change', onChange);
    }

    return undefined;
  }, [mode, dayStartHour, nightStartHour, chameleonPalette]);

  return {
    resolvedTheme: mode === 'chameleon' ? chameleonPalette.resolvedTheme : staticResolved,
    chameleonPalette,
    backdropRgb: effectiveRgb,
  };
}

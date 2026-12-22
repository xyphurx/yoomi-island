export type ThemeMode = 'chameleon' | 'auto-time' | 'system' | 'light' | 'dark';

export interface AppSettings {
  themeMode: ThemeMode;
  dayStartHour: number;
  nightStartHour: number;
  fullscreenHide: boolean;
  autostart: boolean;
  notesDir: string;
  schemaVersion?: number;
}

export interface HitRect {
  x: number;
  y: number;
  width: number;
  height: number;
  interactive: boolean;
  pinned: boolean;
  expanded: boolean;
}

export interface DesktopState {
  isFullscreen: boolean;
  cursorX: number;
  cursorY: number;
  windowWidth: number;
  windowHeight: number;
  insideHitRect: boolean;
  backdropRgb?: [number, number, number];
}

export interface CursorPayload {
  x: number;
  y: number;
  insideHitRect: boolean;
  nearIsland?: boolean;
}

export interface BackdropColorPayload {
  r: number;
  g: number;
  b: number;
}

export interface FullscreenPayload {
  isFullscreen: boolean;
}

export interface TrayActionPayload {
  action: 'expand' | 'collapse' | 'open-settings' | string;
}

const SETTINGS_STORAGE_KEY = 'yoomi_island_settings_v1';
const CURRENT_SCHEMA_VERSION = 2;

export const DEFAULT_SETTINGS: AppSettings = {
  themeMode: 'chameleon',
  dayStartHour: 7,
  nightStartHour: 19,
  fullscreenHide: true,
  autostart: false,
  notesDir: '~/Documents/YoomiIsland/notes',
  schemaVersion: CURRENT_SCHEMA_VERSION,
};

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function readBrowserSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    const merged: AppSettings = {
      ...DEFAULT_SETTINGS,
      ...parsed,
    };
    if ((parsed.schemaVersion ?? 0) < CURRENT_SCHEMA_VERSION) {
      merged.themeMode = 'chameleon';
      merged.schemaVersion = CURRENT_SCHEMA_VERSION;
      writeBrowserSettings(merged);
    }
    return merged;
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

function writeBrowserSettings(settings: AppSettings): void {
  try {
    localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Ignore storage quota errors in preview mode
  }
}

export async function getSettings(): Promise<AppSettings> {
  if (!isTauriEnv()) {
    return readBrowserSettings();
  }
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const remote = await invoke<AppSettings>('get_settings');
    const merged: AppSettings = { ...DEFAULT_SETTINGS, ...remote };
    writeBrowserSettings(merged);
    return merged;
  } catch {
    return readBrowserSettings();
  }
}

export async function saveSettings(settings: AppSettings): Promise<void> {
  writeBrowserSettings(settings);
  if (!isTauriEnv()) return;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke<void>('save_settings', { settings });
  } catch (err) {
    console.warn('[yoomi] save_settings failed:', err);
  }
}

export async function setAutostart(enabled: boolean): Promise<boolean> {
  const current = readBrowserSettings();
  writeBrowserSettings({ ...current, autostart: enabled });
  if (!isTauriEnv()) return enabled;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    return await invoke<boolean>('set_autostart', { enabled });
  } catch (err) {
    console.warn('[yoomi] set_autostart failed:', err);
    return current.autostart;
  }
}

export async function setHitRect(rect: HitRect): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke<void>('set_hit_rect', { rect });
  } catch {
    // Silently ignore if backend not ready yet
  }
}

export async function getDesktopState(): Promise<DesktopState | null> {
  if (!isTauriEnv()) return null;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    return await invoke<DesktopState>('get_desktop_state');
  } catch {
    return null;
  }
}

export async function openNotesDir(): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke<void>('notes_open_dir');
  } catch (err) {
    console.warn('[yoomi] notes_open_dir failed:', err);
  }
}

function subscribeTauriEvent<T>(
  eventName: string,
  handler: (payload: T) => void
): () => void {
  if (!isTauriEnv()) {
    return () => {};
  }
  let active = true;
  let unlistenFn: (() => void) | null = null;

  void import('@tauri-apps/api/event')
    .then(({ listen }) =>
      listen<T>(eventName, (event) => {
        if (active) {
          handler(event.payload);
        }
      })
    )
    .then((unlisten) => {
      if (active) {
        unlistenFn = unlisten;
      } else {
        unlisten();
      }
    })
    .catch(() => {});

  return () => {
    active = false;
    if (unlistenFn) {
      unlistenFn();
      unlistenFn = null;
    }
  };
}

export function onCursorMove(handler: (payload: CursorPayload) => void): () => void {
  return subscribeTauriEvent<CursorPayload>('island:cursor', handler);
}

export function onBackdropColor(handler: (payload: BackdropColorPayload) => void): () => void {
  return subscribeTauriEvent<BackdropColorPayload>('island:backdrop-color', handler);
}

export function onFullscreenChanged(handler: (payload: FullscreenPayload) => void): () => void {
  return subscribeTauriEvent<FullscreenPayload>('island:fullscreen-changed', handler);
}

export function onOutsideClick(handler: () => void): () => void {
  return subscribeTauriEvent<Record<string, never>>('island:outside-click', () => {
    handler();
  });
}

export function onTrayAction(handler: (payload: TrayActionPayload) => void): () => void {
  return subscribeTauriEvent<TrayActionPayload>('island:tray-action', handler);
}

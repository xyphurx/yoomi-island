export type ThemeMode = 'chameleon' | 'auto-time' | 'system' | 'light' | 'dark';

export interface AppSettings {
  themeMode: ThemeMode;
  dayStartHour: number;
  nightStartHour: number;
  fullscreenHide: boolean;
  autostart: boolean;
  notesDir: string;
  aiBridgeEnabled: boolean;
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
  action: 'expand' | 'collapse' | 'open-settings' | 'open-workbench' | string;
}

export interface WorkbenchNavigatePayload {
  tab: string;
  noteId?: string | null;
}

export interface AiBridgeInfo {
  enabled: boolean;
  running: boolean;
  port: number;
  endpoint: string;
  cliPath: string;
  mcpConfigJson: string;
  antigravityConfigPath: string;
  antigravityConnected: boolean;
}

export interface AiNotifyPayload {
  message: string;
  mood?: 'happy' | 'love' | 'info';
  durationMs?: number;
}

export interface InjectedWorkbenchRoute {
  window?: string;
  tab?: string;
  noteId?: string | null;
}

declare global {
  interface Window {
    __YOOMI_WORKBENCH_ROUTE__?: InjectedWorkbenchRoute;
    __TAURI_INTERNALS__?: {
      metadata?: {
        currentWindow?: {
          label?: string;
        };
      };
    };
  }
}

const SETTINGS_STORAGE_KEY = 'yoomi_island_settings_v1';
const CURRENT_SCHEMA_VERSION = 2;

const BROWSER_SETTINGS_EVENT = 'yoomi:browser-settings-changed';
const BROWSER_OPEN_WORKBENCH_EVENT = 'yoomi:preview-open-workbench';
const BROWSER_AI_NOTIFY_EVENT = 'yoomi:preview-ai-notify';

let browserMockAntigravityConnected = false;

export const DEFAULT_SETTINGS: AppSettings = {
  themeMode: 'chameleon',
  dayStartHour: 7,
  nightStartHour: 19,
  fullscreenHide: true,
  autostart: false,
  notesDir: '~/Documents/YoomiIsland/notes',
  aiBridgeEnabled: true,
  schemaVersion: CURRENT_SCHEMA_VERSION,
};

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function isWorkbenchWindowMode(): boolean {
  if (typeof window === 'undefined') return false;
  if (window.__YOOMI_WORKBENCH_ROUTE__?.window === 'workbench') {
    return true;
  }
  if (new URLSearchParams(window.location.search).get('window') === 'workbench') {
    return true;
  }
  if (window.__TAURI_INTERNALS__?.metadata?.currentWindow?.label === 'workbench') {
    return true;
  }
  return false;
}

export function getInitialWorkbenchRoute(): { tab: string; noteId: string | null } {
  if (typeof window === 'undefined') {
    return { tab: 'notes', noteId: null };
  }
  const injected = window.__YOOMI_WORKBENCH_ROUTE__;
  const params = new URLSearchParams(window.location.search);

  const tab = injected?.tab?.trim() || params.get('tab')?.trim() || 'notes';
  const rawNoteId =
    injected?.noteId !== undefined ? injected.noteId : params.get('noteId');
  const noteId = typeof rawNoteId === 'string' && rawNoteId.trim() ? rawNoteId.trim() : null;

  return { tab, noteId };
}

export async function fetchWorkbenchRoute(): Promise<WorkbenchNavigatePayload | null> {
  if (!isTauriEnv()) return null;
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    return await invoke<WorkbenchNavigatePayload>('get_workbench_route');
  } catch {
    return null;
  }
}

function readBrowserSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    const parsed = JSON.parse(raw) as Partial<AppSettings>;
    const merged: AppSettings = {
      ...DEFAULT_SETTINGS,
      ...parsed,
      aiBridgeEnabled:
        typeof parsed.aiBridgeEnabled === 'boolean' ? parsed.aiBridgeEnabled : true,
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

function emitBrowserSettingsChanged(settings: AppSettings): void {
  if (typeof window === 'undefined' || isTauriEnv()) return;
  window.dispatchEvent(new CustomEvent<AppSettings>(BROWSER_SETTINGS_EVENT, { detail: settings }));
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
  emitBrowserSettingsChanged(settings);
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
  const next = { ...current, autostart: enabled };
  writeBrowserSettings(next);
  emitBrowserSettingsChanged(next);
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

function buildBrowserMockAiBridgeInfo(): AiBridgeInfo {
  const current = readBrowserSettings();
  const cliPath = 'C:\\Users\\<user>\\yoomi-island\\yoomi-cli.exe';
  const mcpConfigJson = JSON.stringify(
    {
      mcpServers: {
        'yoomi-island': {
          command: cliPath,
          args: ['mcp'],
        },
      },
    },
    null,
    2
  );
  return {
    enabled: current.aiBridgeEnabled,
    running: true,
    port: 17821,
    endpoint: 'http://127.0.0.1:17821',
    cliPath,
    mcpConfigJson,
    antigravityConfigPath: '~/.gemini/config/mcp_config.json',
    antigravityConnected: browserMockAntigravityConnected,
  };
}

export async function getAiBridgeInfo(): Promise<AiBridgeInfo> {
  if (!isTauriEnv()) {
    return buildBrowserMockAiBridgeInfo();
  }
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    return await invoke<AiBridgeInfo>('get_ai_bridge_info');
  } catch {
    return buildBrowserMockAiBridgeInfo();
  }
}

export async function configureAntigravityMcp(): Promise<AiBridgeInfo> {
  if (!isTauriEnv()) {
    browserMockAntigravityConnected = true;
    return buildBrowserMockAiBridgeInfo();
  }
  const { invoke } = await import('@tauri-apps/api/core');
  return await invoke<AiBridgeInfo>('configure_antigravity_mcp');
}

export async function testAiNotify(
  message?: string,
  mood?: 'happy' | 'love' | 'info'
): Promise<void> {
  const resolvedMessage = message ?? 'AI 已连通，小精灵随时待命 ✨';
  const resolvedMood = mood ?? 'love';

  if (!isTauriEnv()) {
    if (typeof window !== 'undefined') {
      window.dispatchEvent(
        new CustomEvent<AiNotifyPayload>(BROWSER_AI_NOTIFY_EVENT, {
          detail: {
            message: resolvedMessage,
            mood: resolvedMood,
            durationMs: 2800,
          },
        })
      );
    }
    return;
  }

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke<void>('test_ai_notify', {
      message: resolvedMessage,
      mood: resolvedMood,
    });
  } catch (err) {
    console.warn('[yoomi] test_ai_notify failed:', err);
  }
}

export async function openWorkbench(tab?: string, noteId?: string): Promise<void> {
  const resolvedTab = tab ?? 'notes';
  const resolvedNoteId = noteId ?? null;

  if (!isTauriEnv()) {
    if (typeof window !== 'undefined') {
      window.dispatchEvent(
        new CustomEvent<WorkbenchNavigatePayload>(BROWSER_OPEN_WORKBENCH_EVENT, {
          detail: { tab: resolvedTab, noteId: resolvedNoteId },
        })
      );
    }
    return;
  }

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke<void>('open_workbench', {
      tab: resolvedTab,
      noteId: resolvedNoteId,
    });
  } catch (err) {
    console.warn('[yoomi] open_workbench failed:', err);
  }
}

export function onBrowserPreviewOpenWorkbench(
  handler: (payload: WorkbenchNavigatePayload) => void
): () => void {
  if (typeof window === 'undefined' || isTauriEnv()) {
    return () => {};
  }
  const listener = (e: Event) => {
    const ce = e as CustomEvent<WorkbenchNavigatePayload>;
    if (ce.detail) handler(ce.detail);
  };
  window.addEventListener(BROWSER_OPEN_WORKBENCH_EVENT, listener);
  return () => window.removeEventListener(BROWSER_OPEN_WORKBENCH_EVENT, listener);
}

/* --------------------------------------------------------------------------
   Standalone Workbench Window Controls (@tauri-apps/api/window)
   -------------------------------------------------------------------------- */

export async function startCurrentWindowDragging(): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().startDragging();
  } catch {
    // Ignore if dragging rejected
  }
}

export async function minimizeCurrentWindow(): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().minimize();
  } catch (err) {
    console.warn('[yoomi] minimize failed:', err);
  }
}

export async function toggleMaximizeCurrentWindow(): Promise<boolean> {
  if (!isTauriEnv()) return false;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    const win = getCurrentWindow();
    await win.toggleMaximize();
    return await win.isMaximized();
  } catch (err) {
    console.warn('[yoomi] toggleMaximize failed:', err);
    return false;
  }
}

export async function closeCurrentWindow(): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().close();
  } catch (err) {
    console.warn('[yoomi] close window failed:', err);
  }
}

export async function isCurrentWindowMaximized(): Promise<boolean> {
  if (!isTauriEnv()) return false;
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    return await getCurrentWindow().isMaximized();
  } catch {
    return false;
  }
}

/* --------------------------------------------------------------------------
   Tauri Event Subscriptions
   -------------------------------------------------------------------------- */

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

export function onSettingsChanged(handler: (settings: AppSettings) => void): () => void {
  if (!isTauriEnv()) {
    if (typeof window === 'undefined') return () => {};
    const listener = (e: Event) => {
      const ce = e as CustomEvent<AppSettings>;
      if (ce.detail) handler({ ...DEFAULT_SETTINGS, ...ce.detail });
    };
    window.addEventListener(BROWSER_SETTINGS_EVENT, listener);
    return () => window.removeEventListener(BROWSER_SETTINGS_EVENT, listener);
  }
  return subscribeTauriEvent<AppSettings>('app:settings-changed', (remote) => {
    const merged: AppSettings = { ...DEFAULT_SETTINGS, ...remote };
    writeBrowserSettings(merged);
    handler(merged);
  });
}

export function onWorkbenchNavigate(
  handler: (payload: WorkbenchNavigatePayload) => void
): () => void {
  return subscribeTauriEvent<WorkbenchNavigatePayload>('workbench:navigate', handler);
}

export function onNotesChangedEvent(handler: () => void): () => void {
  return subscribeTauriEvent<unknown>('notes:changed', () => {
    handler();
  });
}

export function onAiNotify(handler: (payload: AiNotifyPayload) => void): () => void {
  if (!isTauriEnv()) {
    if (typeof window === 'undefined') return () => {};
    const listener = (e: Event) => {
      const ce = e as CustomEvent<AiNotifyPayload>;
      if (ce.detail) handler(ce.detail);
    };
    window.addEventListener(BROWSER_AI_NOTIFY_EVENT, listener);
    return () => window.removeEventListener(BROWSER_AI_NOTIFY_EVENT, listener);
  }
  return subscribeTauriEvent<AiNotifyPayload>('island:ai-notify', handler);
}

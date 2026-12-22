import { Component, lazy, Suspense, useCallback, useEffect, useState, type ReactNode } from 'react';
import type { IslandState } from './types/widget';
import type { AppSettings, ThemeMode } from './lib/tauriBridge';
import {
  DEFAULT_SETTINGS,
  getSettings,
  isTauriEnv,
  isWorkbenchWindowMode,
  onBrowserPreviewOpenWorkbench,
  onSettingsChanged,
  openWorkbench,
  saveSettings,
} from './lib/tauriBridge';
import {
  PREVIEW_WALLPAPERS,
  type PreviewWallpaperId,
} from './lib/chameleon';
import { useThemeController } from './lib/theme';
import { DynamicIsland } from './components/island/DynamicIsland';

// Lazy-loaded so the resident `main` island window never loads WorkbenchApp / SettingsPanel into RAM!
const WorkbenchApp = lazy(() => import('./components/workbench/WorkbenchApp'));

interface ErrorBoundaryState {
  error: Error | null;
}

class WorkbenchErrorBoundary extends Component<{ children: ReactNode }, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  render() {
    if (this.state.error) {
      return (
        <div className="wb-error-fallback" role="alert">
          <p className="wb-error-fallback__title">工作台加载遇到问题</p>
          <p className="wb-error-fallback__msg">{this.state.error.message}</p>
          <button
            type="button"
            className="wb-error-fallback__btn"
            onClick={() => {
              this.setState({ error: null });
              window.location.reload();
            }}
          >
            重新加载
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

function ResidentIslandHost({ inTauri }: { inTauri: boolean }) {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [previewWallpaper, setPreviewWallpaper] = useState<PreviewWallpaperId>('forest');
  const [previewFullscreen, setPreviewFullscreen] = useState(false);
  const [reportedState, setReportedState] = useState<IslandState>('mini');
  const [previewStateRequest, setPreviewStateRequest] = useState<{
    state: IslandState;
    seq: number;
  } | null>(null);

  const [previewWorkbench, setPreviewWorkbench] = useState<{
    open: boolean;
    tab: string;
    noteId: string | null;
    seq: number;
    maximized: boolean;
  }>({
    open: false,
    tab: 'notes',
    noteId: null,
    seq: 0,
    maximized: false,
  });

  const activeWallpaper =
    PREVIEW_WALLPAPERS.find((w) => w.id === previewWallpaper) ?? PREVIEW_WALLPAPERS[0];

  // Sync environment & preview wallpaper flags onto <html>
  useEffect(() => {
    document.documentElement.dataset.env = inTauri ? 'tauri' : 'browser';
    document.documentElement.dataset.window = 'island';
    if (!inTauri) {
      document.documentElement.dataset.wallpaper = previewWallpaper;
    } else {
      delete document.documentElement.dataset.wallpaper;
    }
  }, [inTauri, previewWallpaper]);

  // Hydrate persisted settings on startup + live sync from standalone Workbench window
  useEffect(() => {
    let mounted = true;
    void getSettings().then((loaded) => {
      if (mounted) setSettings(loaded);
    });
    const unlisten = onSettingsChanged((updated) => {
      if (mounted) setSettings(updated);
    });
    return () => {
      mounted = false;
      unlisten();
    };
  }, []);

  // Browser preview listener for `openWorkbench(tab, noteId)` calls
  useEffect(() => {
    if (inTauri) return;
    return onBrowserPreviewOpenWorkbench((payload) => {
      setPreviewWorkbench((prev) => ({
        open: true,
        tab: payload.tab || 'notes',
        noteId: payload.noteId ?? null,
        seq: prev.seq + 1,
        maximized: prev.maximized,
      }));
    });
  }, [inTauri]);

  const { resolvedTheme } = useThemeController(
    settings.themeMode,
    settings.dayStartHour,
    settings.nightStartHour,
    activeWallpaper.rgb
  );

  const handleUpdateSettings = useCallback((patch: Partial<AppSettings>) => {
    setSettings((prev) => {
      const next: AppSettings = { ...prev, ...patch };
      void saveSettings(next);
      return next;
    });
  }, []);

  const requestPreviewState = (state: IslandState) => {
    setPreviewStateRequest((prev) => ({ state, seq: (prev?.seq ?? 0) + 1 }));
  };

  const cyclePreviewTheme = (mode: ThemeMode) => {
    handleUpdateSettings({ themeMode: mode });
  };

  const handleSelectPreviewWallpaper = (id: PreviewWallpaperId) => {
    setPreviewWallpaper(id);
    if (settings.themeMode !== 'chameleon') {
      handleUpdateSettings({ themeMode: 'chameleon' });
    }
  };

  return (
    <>
      <DynamicIsland
        theme={resolvedTheme}
        settings={settings}
        previewFullscreen={previewFullscreen}
        previewStateRequest={previewStateRequest}
        onStateReport={setReportedState}
      />

      {/* Browser-only Floating Standalone Workbench Preview Frame */}
      {!inTauri && previewWorkbench.open && (
        <div className="wb-preview-backdrop" aria-label="独立工作台窗口预览">
          <div
            className={`wb-preview-window ${previewWorkbench.maximized ? 'is-maximized' : ''}`}
          >
            <WorkbenchErrorBoundary>
              <Suspense fallback={<div className="wb-boot-shell">正在打开工作台…</div>}>
                <WorkbenchApp
                  previewMode
                  previewTab={previewWorkbench.tab}
                  previewNoteId={previewWorkbench.noteId}
                  previewNavigateSeq={previewWorkbench.seq}
                  previewBackdropRgb={activeWallpaper.rgb}
                  previewMaximized={previewWorkbench.maximized}
                  onPreviewToggleMaximize={() =>
                    setPreviewWorkbench((prev) => ({ ...prev, maximized: !prev.maximized }))
                  }
                  onPreviewClose={() =>
                    setPreviewWorkbench((prev) => ({ ...prev, open: false }))
                  }
                />
              </Suspense>
            </WorkbenchErrorBoundary>
          </div>
        </div>
      )}

      {/* Browser-only Preview Simulator Pill — NEVER rendered inside Tauri */}
      {!inTauri && (
        <aside className="di-preview-pill" aria-label="浏览器预览控制条">
          <span className="di-preview-pill__label">背景测试</span>
          {PREVIEW_WALLPAPERS.map((wp) => (
            <button
              key={wp.id}
              type="button"
              className={`di-preview-pill__btn ${previewWallpaper === wp.id ? 'is-active' : ''}`}
              onClick={() => handleSelectPreviewWallpaper(wp.id)}
            >
              {wp.label}
            </button>
          ))}

          <span className="di-preview-pill__sep" />

          <button
            type="button"
            className={`di-preview-pill__btn ${settings.themeMode === 'chameleon' ? 'is-active' : ''}`}
            onClick={() => cyclePreviewTheme('chameleon')}
          >
            智能融合
          </button>
          <button
            type="button"
            className={`di-preview-pill__btn ${settings.themeMode === 'light' ? 'is-active' : ''}`}
            onClick={() => cyclePreviewTheme('light')}
          >
            白天
          </button>
          <button
            type="button"
            className={`di-preview-pill__btn ${settings.themeMode === 'dark' ? 'is-active' : ''}`}
            onClick={() => cyclePreviewTheme('dark')}
          >
            黑夜
          </button>

          <span className="di-preview-pill__sep" />

          <button
            type="button"
            className={`di-preview-pill__btn ${previewFullscreen ? 'is-active' : ''}`}
            onClick={() => setPreviewFullscreen((v) => !v)}
          >
            {previewFullscreen ? '退出全屏' : '模拟全屏'}
          </button>

          <span className="di-preview-pill__sep" />

          <button
            type="button"
            className={`di-preview-pill__btn ${reportedState === 'mini' ? 'is-active' : ''}`}
            onClick={() => {
              setPreviewFullscreen(false);
              requestPreviewState('mini');
            }}
          >
            迷你
          </button>
          <button
            type="button"
            className={`di-preview-pill__btn ${reportedState === 'compact' ? 'is-active' : ''}`}
            onClick={() => requestPreviewState('compact')}
          >
            紧凑
          </button>

          <span className="di-preview-pill__sep" />

          <button
            type="button"
            className={`di-preview-pill__btn ${
              previewWorkbench.open && previewWorkbench.tab !== 'settings' ? 'is-active' : ''
            }`}
            onClick={() => void openWorkbench('notes')}
          >
            独立工作台
          </button>
          <button
            type="button"
            className={`di-preview-pill__btn ${
              previewWorkbench.open && previewWorkbench.tab === 'settings' ? 'is-active' : ''
            }`}
            onClick={() => void openWorkbench('settings')}
          >
            独立设置
          </button>
        </aside>
      )}
    </>
  );
}

export function App() {
  const inTauri = isTauriEnv();
  const inWorkbenchWindow = isWorkbenchWindowMode();

  useEffect(() => {
    if (!inWorkbenchWindow) return;
    document.documentElement.dataset.env = inTauri ? 'tauri' : 'browser';
    document.documentElement.dataset.window = 'workbench';
  }, [inTauri, inWorkbenchWindow]);

  if (inWorkbenchWindow) {
    return (
      <WorkbenchErrorBoundary>
        <Suspense fallback={<div className="wb-boot-shell">正在打开工作台…</div>}>
          <WorkbenchApp />
        </Suspense>
      </WorkbenchErrorBoundary>
    );
  }

  return <ResidentIslandHost inTauri={inTauri} />;
}

export default App;

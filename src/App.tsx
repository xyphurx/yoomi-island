import { useCallback, useEffect, useState } from 'react';
import type { IslandState } from './types/widget';
import type { AppSettings, ThemeMode } from './lib/tauriBridge';
import {
  DEFAULT_SETTINGS,
  getSettings,
  isTauriEnv,
  saveSettings,
  setAutostart,
} from './lib/tauriBridge';
import {
  PREVIEW_WALLPAPERS,
  type PreviewWallpaperId,
} from './lib/chameleon';
import { useThemeController } from './lib/theme';
import { DynamicIsland } from './components/island/DynamicIsland';

export function App() {
  const inTauri = isTauriEnv();
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [previewWallpaper, setPreviewWallpaper] = useState<PreviewWallpaperId>('forest');
  const [previewFullscreen, setPreviewFullscreen] = useState(false);
  const [reportedState, setReportedState] = useState<IslandState>('mini');
  const [previewStateRequest, setPreviewStateRequest] = useState<{
    state: IslandState;
    seq: number;
  } | null>(null);

  const activeWallpaper =
    PREVIEW_WALLPAPERS.find((w) => w.id === previewWallpaper) ?? PREVIEW_WALLPAPERS[0];

  // Sync environment & preview wallpaper flags onto <html>
  useEffect(() => {
    document.documentElement.dataset.env = inTauri ? 'tauri' : 'browser';
    if (!inTauri) {
      document.documentElement.dataset.wallpaper = previewWallpaper;
    } else {
      delete document.documentElement.dataset.wallpaper;
    }
  }, [inTauri, previewWallpaper]);

  // Hydrate persisted settings on startup
  useEffect(() => {
    let mounted = true;
    void getSettings().then((loaded) => {
      if (mounted) setSettings(loaded);
    });
    return () => {
      mounted = false;
    };
  }, []);

  const { resolvedTheme, chameleonPalette } = useThemeController(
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

  const handleToggleAutostart = useCallback(async (enabled: boolean) => {
    const actual = await setAutostart(enabled);
    setSettings((prev) => ({ ...prev, autostart: actual }));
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
        chameleonLabel={chameleonPalette.label}
        chameleonSwatch={chameleonPalette.swatch}
        settings={settings}
        onUpdateSettings={handleUpdateSettings}
        onToggleAutostart={handleToggleAutostart}
        previewFullscreen={previewFullscreen}
        previewStateRequest={previewStateRequest}
        onStateReport={setReportedState}
      />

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
          <button
            type="button"
            className={`di-preview-pill__btn ${reportedState === 'full' ? 'is-active' : ''}`}
            onClick={() => requestPreviewState('full')}
          >
            工作台
          </button>
        </aside>
      )}
    </>
  );
}
export default App;

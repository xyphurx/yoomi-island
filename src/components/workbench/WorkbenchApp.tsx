import { Suspense, useCallback, useEffect, useRef, useState, type MouseEvent } from 'react';
import type { RgbTuple } from '../../lib/chameleon';
import {
  closeCurrentWindow,
  DEFAULT_SETTINGS,
  fetchWorkbenchRoute,
  getInitialWorkbenchRoute,
  getSettings,
  isCurrentWindowMaximized,
  isTauriEnv,
  minimizeCurrentWindow,
  onSettingsChanged,
  onWorkbenchNavigate,
  saveSettings,
  setAutostart,
  startCurrentWindowDragging,
  toggleMaximizeCurrentWindow,
  type AppSettings,
} from '../../lib/tauriBridge';
import { useThemeController } from '../../lib/theme';
import { getWidgetById, registeredWidgets } from '../../widgets/registry';
import { selectNoteById } from '../../widgets/notes/notesStore';
import { SettingsPanel } from '../island/SettingsPanel';
import '../../styles/workbench.css';

export interface WorkbenchAppProps {
  /** True when rendered inside the Browser Preview floating window simulator */
  previewMode?: boolean;
  previewTab?: string;
  previewNoteId?: string | null;
  previewNavigateSeq?: number;
  previewBackdropRgb?: RgbTuple;
  previewMaximized?: boolean;
  onPreviewToggleMaximize?: () => void;
  onPreviewClose?: () => void;
}

function normalizeWorkbenchTab(rawTab?: string | null): string {
  const fallbackTab = registeredWidgets[0]?.id ?? 'notes';
  const clean = rawTab?.trim();
  if (clean === 'settings' || (clean && getWidgetById(clean))) {
    return clean;
  }
  return fallbackTab;
}

function readInitialRoute(): { tab: string; noteId: string | null } {
  const initial = getInitialWorkbenchRoute();
  return {
    tab: normalizeWorkbenchTab(initial.tab),
    noteId: initial.noteId,
  };
}

function RailIcon({ name }: { name: string }) {
  if (name === 'notes') {
    return (
      <svg className="wb-rail__icon" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d="M3.5 2.75h9a1.25 1.25 0 0 1 1.25 1.25v6.44a1.25 1.25 0 0 1-.37.88l-2.06 2.06a1.25 1.25 0 0 1-.88.37H3.5A1.25 1.25 0 0 1 2.25 12.5V4A1.25 1.25 0 0 1 3.5 2.75Z"
          stroke="currentColor"
          strokeWidth="1.35"
        />
        <path
          d="M5.25 6h5.5M5.25 8.75h4M10 13.5V10.5a.75.75 0 0 1 .75-.75h3"
          stroke="currentColor"
          strokeWidth="1.3"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  if (name === 'settings') {
    return (
      <svg className="wb-rail__icon" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <circle cx="8" cy="8" r="2.2" stroke="currentColor" strokeWidth="1.35" />
        <path
          d="M8 2.25v1.4M8 12.35v1.4M2.25 8h1.4M12.35 8h1.4M3.93 3.93l1 1M11.07 11.07l1 1M12.07 3.93l-1 1M4.93 11.07l-1 1"
          stroke="currentColor"
          strokeWidth="1.35"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  return (
    <svg className="wb-rail__icon" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
      <rect x="9" y="2.5" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
      <rect x="2.5" y="9" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
      <rect x="9" y="9" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

export function WorkbenchApp({
  previewMode = false,
  previewTab,
  previewNoteId,
  previewNavigateSeq,
  previewBackdropRgb,
  previewMaximized = false,
  onPreviewToggleMaximize,
  onPreviewClose,
}: WorkbenchAppProps) {
  const inTauri = isTauriEnv();
  const initialRoute = readInitialRoute();
  const userSwitchedTabRef = useRef(false);

  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [activeTab, setActiveTab] = useState<string>(() =>
    previewMode && previewTab ? normalizeWorkbenchTab(previewTab) : initialRoute.tab
  );
  const [targetNoteId, setTargetNoteId] = useState<string | null>(() =>
    previewMode ? (previewNoteId ?? null) : initialRoute.noteId
  );
  const [nativeMaximized, setNativeMaximized] = useState(false);
  const [toast, setToast] = useState<{ message: string; mood: 'happy' | 'love' | 'info' } | null>(
    null
  );
  const toastTimerRef = useRef<number>(0);

  // Apply initial note selection on mount + backup Rust route fetch if init script was absent
  useEffect(() => {
    const firstNoteId = previewMode ? previewNoteId : initialRoute.noteId;
    if (firstNoteId) {
      selectNoteById(firstNoteId);
    }

    if (inTauri && !previewMode && !window.__YOOMI_WORKBENCH_ROUTE__) {
      let mounted = true;
      void fetchWorkbenchRoute().then((route) => {
        if (!mounted || !route || userSwitchedTabRef.current) return;
        if (route.tab) {
          setActiveTab(normalizeWorkbenchTab(route.tab));
        }
        if (route.noteId) {
          setTargetNoteId(route.noteId);
          selectNoteById(route.noteId);
        }
      });
      return () => {
        mounted = false;
      };
    }
    return undefined;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // React to browser preview navigation requests
  useEffect(() => {
    if (!previewMode) return;
    if (previewTab) {
      setActiveTab(previewTab);
    }
    if (previewNoteId) {
      setTargetNoteId(previewNoteId);
      selectNoteById(previewNoteId);
    }
  }, [previewMode, previewTab, previewNoteId, previewNavigateSeq]);

  // Hydrate settings + subscribe to cross-window settings updates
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

  // Subscribe to native Tauri "workbench:navigate" events when already open
  useEffect(() => {
    if (!inTauri || previewMode) return;
    const unlisten = onWorkbenchNavigate((payload) => {
      if (payload.tab) {
        const validTab =
          payload.tab === 'settings' || getWidgetById(payload.tab)
            ? payload.tab
            : (registeredWidgets[0]?.id ?? 'notes');
        setActiveTab(validTab);
      }
      if (payload.noteId) {
        setTargetNoteId(payload.noteId);
        selectNoteById(payload.noteId);
      }
    });
    return unlisten;
  }, [inTauri, previewMode]);

  // Track native maximized state for titlebar icon & border framing
  useEffect(() => {
    if (!inTauri || previewMode) return;
    let mounted = true;
    const syncMax = () => {
      void isCurrentWindowMaximized().then((m) => {
        if (mounted) setNativeMaximized(m);
      });
    };
    syncMax();
    window.addEventListener('resize', syncMax);
    return () => {
      mounted = false;
      window.removeEventListener('resize', syncMax);
    };
  }, [inTauri, previewMode]);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    };
  }, []);

  const { resolvedTheme, chameleonPalette } = useThemeController(
    settings.themeMode,
    settings.dayStartHour,
    settings.nightStartHour,
    previewBackdropRgb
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

  const handleNotify = useCallback(
    (message: string, mood: 'happy' | 'love' | 'info' = 'happy') => {
      if (toastTimerRef.current) {
        window.clearTimeout(toastTimerRef.current);
      }
      setToast({ message, mood });
      toastTimerRef.current = window.setTimeout(() => {
        toastTimerRef.current = 0;
        setToast(null);
      }, 2100);
    },
    []
  );

  const handleTitlebarMouseDown = (e: MouseEvent<HTMLElement>) => {
    if (previewMode || !inTauri || e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest('[data-no-drag="true"]')) return;
    if (e.detail === 2) {
      void toggleMaximizeCurrentWindow().then(setNativeMaximized);
      return;
    }
    void startCurrentWindowDragging();
  };

  const handleMinimize = () => {
    if (previewMode) {
      onPreviewClose?.();
      return;
    }
    void minimizeCurrentWindow();
  };

  const handleToggleMaximize = () => {
    if (previewMode) {
      onPreviewToggleMaximize?.();
      return;
    }
    void toggleMaximizeCurrentWindow().then(setNativeMaximized);
  };

  const handleClose = () => {
    if (previewMode) {
      onPreviewClose?.();
      return;
    }
    void closeCurrentWindow();
  };

  const isMaximized = previewMode ? previewMaximized : nativeMaximized;
  const isChameleon = settings.themeMode === 'chameleon';
  const activeWidget = activeTab === 'settings' ? undefined : getWidgetById(activeTab);
  const subtitle = activeTab === 'settings' ? '偏好设置' : `工作台 · ${activeWidget?.name ?? '模块'}`;

  return (
    <div
      className={[
        'wb-shell',
        previewMode ? 'wb-shell--framed' : '',
        isMaximized ? 'wb-shell--maximized' : '',
      ]
        .filter(Boolean)
        .join(' ')}
    >
      {/* Custom Frameless Drag Titlebar */}
      <header
        className="wb-titlebar"
        data-tauri-drag-region
        onMouseDown={handleTitlebarMouseDown}
      >
        <div className="wb-titlebar__brand">
          <span className="wb-titlebar__badge" aria-hidden="true">
            <svg className="wb-titlebar__pet-svg" viewBox="-26 -14 52 28" fill="none">
              <rect x="-15" y="-10" width="9" height="14" rx="4.5" fill="var(--di-accent)" />
              <rect x="6" y="-10" width="9" height="14" rx="4.5" fill="var(--di-accent)" />
              <path
                d="M -2.6 8.2 Q 0 10.6 2.6 8.2"
                stroke="var(--di-text)"
                strokeWidth="1.6"
                strokeLinecap="round"
              />
            </svg>
          </span>
          <span className="wb-titlebar__title">Yoomi Island</span>
          <span className="wb-titlebar__sep" aria-hidden="true">/</span>
          <span className="wb-titlebar__sub">{subtitle}</span>
        </div>

        <div
          className="wb-titlebar__right"
          data-tauri-drag-region="false"
          data-no-drag="true"
        >
          <span className="wb-theme-chip">
            {isChameleon ? (
              <>
                <span
                  className="wb-theme-chip__dot"
                  style={{ backgroundColor: chameleonPalette.swatch }}
                  aria-hidden="true"
                />
                {`智能融合 · ${chameleonPalette.label}`}
              </>
            ) : (
              <span>{resolvedTheme === 'light' ? '☀ 晴空冰蓝 · 白天' : '☾ 静谧夜蓝 · 黑夜'}</span>
            )}
          </span>

          <div className="wb-win-controls">
            <button
              type="button"
              className="wb-win-btn"
              title="最小化"
              aria-label="最小化窗口"
              onClick={handleMinimize}
            >
              <svg viewBox="0 0 12 12" fill="none" aria-hidden="true">
                <path d="M2 6h8" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
              </svg>
            </button>

            <button
              type="button"
              className="wb-win-btn"
              title={isMaximized ? '向下还原' : '最大化'}
              aria-label={isMaximized ? '向下还原窗口' : '最大化窗口'}
              onClick={handleToggleMaximize}
            >
              {isMaximized ? (
                <svg viewBox="0 0 12 12" fill="none" aria-hidden="true">
                  <rect x="2" y="3.5" width="6.5" height="6.5" rx="1" stroke="currentColor" strokeWidth="1.2" />
                  <path
                    d="M4 3.5V2.5a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 .5.5v5a.5.5 0 0 1-.5.5H8.5"
                    stroke="currentColor"
                    strokeWidth="1.2"
                  />
                </svg>
              ) : (
                <svg viewBox="0 0 12 12" fill="none" aria-hidden="true">
                  <rect x="2.2" y="2.2" width="7.6" height="7.6" rx="1.2" stroke="currentColor" strokeWidth="1.25" />
                </svg>
              )}
            </button>

            <button
              type="button"
              className="wb-win-btn wb-win-btn--close"
              title="关闭并释放工作台内存"
              aria-label="关闭窗口"
              onClick={handleClose}
            >
              <svg viewBox="0 0 12 12" fill="none" aria-hidden="true">
                <path
                  d="M2.5 2.5l7 7M9.5 2.5l-7 7"
                  stroke="currentColor"
                  strokeWidth="1.35"
                  strokeLinecap="round"
                />
              </svg>
            </button>
          </div>
        </div>
      </header>

      {/* Left Navigation Rail + Active Module / Settings */}
      <div className="wb-body">
        <aside className="wb-rail" aria-label="工作台导航栏">
          <div className="wb-rail__group">
            <div className="wb-rail__section-label">功能模块</div>
            {registeredWidgets.map((widget) => {
              const active = activeTab === widget.id;
              const Badge = widget.RailBadge;
              return (
                <button
                  key={widget.id}
                  type="button"
                  className={`wb-rail__item ${active ? 'is-active' : ''}`}
                  onClick={() => {
                    userSwitchedTabRef.current = true;
                    setActiveTab(widget.id);
                  }}
                >
                  <RailIcon name={widget.icon} />
                  <span className="wb-rail__label">{widget.name}</span>
                  {Badge && <Badge theme={resolvedTheme} />}
                </button>
              );
            })}
          </div>

          <div className="wb-rail__bottom">
            <p className="wb-rail__ext-note">
              模块化工作台 · 随时可扩展新组件
              <br />
              关闭窗口即彻底释放内存
            </p>
            <div className="wb-rail__divider" />
            <button
              type="button"
              className={`wb-rail__item ${activeTab === 'settings' ? 'is-active' : ''}`}
              onClick={() => {
                userSwitchedTabRef.current = true;
                setActiveTab('settings');
              }}
            >
              <RailIcon name="settings" />
              <span className="wb-rail__label">偏好设置</span>
            </button>
          </div>
        </aside>

        <main className="wb-main">
          <Suspense fallback={<div className="wb-loading">正在加载模块…</div>}>
            {activeTab === 'settings' ? (
              <SettingsPanel
                islandState="full"
                theme={resolvedTheme}
                chameleonLabel={chameleonPalette.label}
                chameleonSwatch={chameleonPalette.swatch}
                settings={settings}
                onUpdateSettings={handleUpdateSettings}
                onToggleAutostart={handleToggleAutostart}
                onNotify={handleNotify}
              />
            ) : activeWidget ? (
              <activeWidget.FullView
                islandState="full"
                theme={resolvedTheme}
                selectedNoteId={targetNoteId}
                onRequestState={() => {}}
                onNotify={handleNotify}
              />
            ) : null}
          </Suspense>

          <div className={`wb-toast ${toast ? 'is-visible' : ''}`} role="status">
            {toast && (
              <>
                <span className={`di-mini-toast__dot di-mini-toast__dot--${toast.mood}`} />
                <span>{toast.message}</span>
              </>
            )}
          </div>
        </main>
      </div>
    </div>
  );
}

export default WorkbenchApp;

import { useCallback, useEffect, useState } from 'react';
import type { PanelSizeMode, ResolvedTheme } from '../../types/widget';
import type { AiBridgeInfo, AppSettings, ThemeMode } from '../../lib/tauriBridge';
import {
  configureAntigravityMcp,
  getAiBridgeInfo,
  isTauriEnv,
  openNotesDir,
  testAiNotify,
} from '../../lib/tauriBridge';
import { copyTextToClipboard } from '../../widgets/notes/notesUtils';
import { registeredWidgets } from '../../widgets/registry';

interface SettingsPanelProps {
  islandState: PanelSizeMode;
  theme: ResolvedTheme;
  chameleonLabel: string;
  chameleonSwatch: string;
  settings: AppSettings;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onToggleAutostart: (enabled: boolean) => Promise<void>;
  onNotify: (message: string, mood?: 'happy' | 'love' | 'info') => void;
}

const WEEKDAYS = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];

const THEME_OPTIONS: Array<{ mode: ThemeMode; label: string }> = [
  { mode: 'chameleon', label: '智能融合' },
  { mode: 'auto-time', label: '按时间' },
  { mode: 'light', label: '白天' },
  { mode: 'dark', label: '黑夜' },
];

const AI_MCP_TOOL_CHIPS = [
  'yoomi_notify',
  'yoomi_notes_list',
  'yoomi_notes_save',
  'yoomi_notes_delete',
  'yoomi_island_control',
  'yoomi_set_theme',
  'yoomi_get_state',
  'yoomi_get_schema',
] as const;

function formatLiveClock(date: Date): { datePart: string; timePart: string } {
  const month = date.getMonth() + 1;
  const day = date.getDate();
  const weekday = WEEKDAYS[date.getDay()];
  const hh = String(date.getHours()).padStart(2, '0');
  const mm = String(date.getMinutes()).padStart(2, '0');
  return {
    datePart: `${month}月${day}日 · ${weekday}`,
    timePart: `${hh}:${mm}`,
  };
}

export function SettingsPanel({
  islandState,
  theme,
  chameleonLabel,
  chameleonSwatch,
  settings,
  onUpdateSettings,
  onToggleAutostart,
  onNotify,
}: SettingsPanelProps) {
  const [now, setNow] = useState<Date>(() => new Date());
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [aiInfo, setAiInfo] = useState<AiBridgeInfo | null>(null);
  const [mcpBusy, setMcpBusy] = useState(false);
  const inTauri = isTauriEnv();

  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 10_000);
    return () => window.clearInterval(id);
  }, []);

  const refreshAiInfo = useCallback(async () => {
    const loaded = await getAiBridgeInfo();
    setAiInfo(loaded);
  }, []);

  useEffect(() => {
    void refreshAiInfo();
  }, [refreshAiInfo, settings.aiBridgeEnabled]);

  const { datePart, timePart } = formatLiveClock(now);
  const isFull = islandState === 'full';
  const isChameleon = settings.themeMode === 'chameleon';
  const bridgeActive = Boolean(settings.aiBridgeEnabled && (aiInfo?.running ?? true));

  const handleOpenDir = async () => {
    if (!inTauri) {
      onNotify('桌面端可一键打开本地目录', 'info');
      return;
    }
    await openNotesDir();
    onNotify('已打开便签目录', 'happy');
  };

  const handleAutostartClick = async () => {
    if (autostartBusy) return;
    setAutostartBusy(true);
    try {
      await onToggleAutostart(!settings.autostart);
    } finally {
      setAutostartBusy(false);
    }
  };

  const handleConfigureAntigravity = async () => {
    if (mcpBusy) return;
    setMcpBusy(true);
    try {
      const updated = await configureAntigravityMcp();
      setAiInfo(updated);
      onNotify('已接入 Antigravity MCP 配置 ✓', 'love');
    } catch (err) {
      const msg = err instanceof Error ? err.message : '写入 MCP 配置失败';
      onNotify(msg, 'info');
    } finally {
      setMcpBusy(false);
    }
  };

  const handleCopyMcpConfig = async () => {
    const info = aiInfo ?? (await getAiBridgeInfo());
    setAiInfo(info);
    const ok = await copyTextToClipboard(info.mcpConfigJson);
    if (ok) {
      onNotify('已复制标准 MCP JSON 配置 ✓', 'happy');
    } else {
      onNotify('复制失败，请检查剪贴板权限', 'info');
    }
  };

  const handleTestAiNotify = async () => {
    if (!settings.aiBridgeEnabled) {
      onNotify('请先开启本地 AI / MCP 调用开关', 'info');
      return;
    }
    await testAiNotify('AI 已连通，小精灵随时待命 ✨', 'love');
    onNotify('已向顶部灵动胶囊发送 AI 问候 ✨', 'love');
  };

  return (
    <div className={`di-settings ${isFull ? 'di-settings--full' : 'di-settings--compact'}`}>
      {/* Live date/clock hero strip */}
      <div className="di-settings__hero">
        <div className="di-settings__clock-row">
          <span className="di-settings__date">{datePart}</span>
          <span className="di-settings__dot" aria-hidden="true">·</span>
          <span className="di-settings__time">{timePart}</span>
        </div>
        <span className="di-settings__theme-chip">
          {isChameleon ? (
            <>
              <span
                className="di-settings__live-dot"
                style={{ backgroundColor: chameleonSwatch }}
                aria-hidden="true"
              />
              {`智能融合 · ${chameleonLabel}`}
            </>
          ) : (
            <>
              <span className="di-settings__theme-icon" aria-hidden="true">
                {theme === 'light' ? '☀' : '☾'}
              </span>
              {theme === 'light' ? '晴空冰蓝 · 白天' : '静谧夜蓝 · 黑夜'}
            </>
          )}
        </span>
      </div>

      <div className="di-settings__grid">
        {/* AI & MCP Local Control Bridge Card (spans full width in 2-col workbench grid) */}
        <section className="di-settings__card di-settings__card--wide">
          <div className="di-settings__card-head">
            <h3 className="di-settings__title">AI 与 MCP 接入</h3>
            <span className={`di-ai-status ${bridgeActive ? 'is-running' : 'is-paused'}`}>
              <span className="di-ai-status__dot" aria-hidden="true" />
              {bridgeActive
                ? `运行中 · 127.0.0.1:${aiInfo?.port ?? 17821}`
                : '已暂停'}
            </span>
          </div>

          <label className="di-switch-row">
            <div className="di-switch-row__text">
              <span className="di-switch-row__label">允许本地 AI / MCP 调用</span>
              <span className="di-switch-row__desc">
                仅监听本机 127.0.0.1 + 随机令牌，支持 Antigravity / Claude / Cursor 与命令行调用
              </span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.aiBridgeEnabled}
              className={`di-switch ${settings.aiBridgeEnabled ? 'is-on' : ''}`}
              onClick={() => {
                const next = !settings.aiBridgeEnabled;
                onUpdateSettings({ aiBridgeEnabled: next });
                onNotify(next ? '已开启本地 AI / MCP 调用' : '已暂停本地 AI / MCP 调用', 'info');
              }}
            >
              <span className="di-switch__thumb" />
            </button>
          </label>

          <div className="di-ai-connect-box">
            <div className="di-ai-connect-box__meta">
              <span
                className={`di-ai-badge ${
                  aiInfo?.antigravityConnected ? 'is-connected' : 'is-pending'
                }`}
              >
                {aiInfo?.antigravityConnected ? 'Antigravity 已接入' : '未配置'}
              </span>
              <code
                className="di-ai-path"
                title={aiInfo?.antigravityConfigPath ?? '~/.gemini/config/mcp_config.json'}
              >
                ~/.gemini/config/mcp_config.json
              </code>
            </div>

            <div className="di-ai-connect-box__actions">
              <button
                type="button"
                disabled={mcpBusy}
                className="di-btn di-btn--primary"
                onClick={() => void handleConfigureAntigravity()}
              >
                {aiInfo?.antigravityConnected ? '重新同步 Antigravity' : '一键接入 Antigravity'}
              </button>
              <button
                type="button"
                className="di-btn di-btn--soft"
                onClick={() => void handleCopyMcpConfig()}
              >
                复制 MCP 配置
              </button>
              <button
                type="button"
                className="di-btn di-btn--soft"
                onClick={() => void handleTestAiNotify()}
              >
                测试小精灵联动
              </button>
            </div>
          </div>

          <div className="di-ai-tools-row">
            <span className="di-ai-tools-row__label">开放工具</span>
            <div className="di-ai-tools-row__chips">
              {AI_MCP_TOOL_CHIPS.map((toolName) => (
                <code key={toolName} className="di-ai-tool-chip">
                  {toolName}
                </code>
              ))}
            </div>
          </div>
        </section>

        {/* Appearance / Theme */}
        <section className="di-settings__card">
          <div className="di-settings__card-head">
            <h3 className="di-settings__title">外观主题</h3>
            <span className="di-settings__hint">
              {settings.themeMode === 'chameleon'
                ? '随桌面背景色彩实时谐波融合'
                : settings.themeMode === 'auto-time'
                  ? `${String(settings.dayStartHour).padStart(2, '0')}:00–${String(settings.nightStartHour).padStart(2, '0')}:00 白天`
                  : settings.themeMode === 'system'
                    ? '随系统明暗自动切换'
                    : settings.themeMode === 'light'
                      ? '固定白天晴空蓝'
                      : '固定黑夜深海蓝'}
            </span>
          </div>
          <div className="di-segmented" role="radiogroup" aria-label="外观主题模式">
            {THEME_OPTIONS.map((opt) => {
              const active = settings.themeMode === opt.mode;
              return (
                <button
                  key={opt.mode}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  className={`di-segmented__btn ${active ? 'is-active' : ''}`}
                  onClick={() => {
                    onUpdateSettings({ themeMode: opt.mode });
                    onNotify(`主题已切换为「${opt.label}」`, 'happy');
                  }}
                >
                  {opt.mode === 'chameleon' && (
                    <span
                      className="di-segmented__dot"
                      style={{ backgroundColor: chameleonSwatch }}
                      aria-hidden="true"
                    />
                  )}
                  <span>{opt.label}</span>
                </button>
              );
            })}
          </div>
        </section>

        {/* Desktop Behavior */}
        <section className="di-settings__card">
          <div className="di-settings__card-head">
            <h3 className="di-settings__title">桌面交互</h3>
            <span className="di-settings__hint">轻盈不打扰</span>
          </div>

          <div className="di-settings__rows">
            <label className="di-switch-row">
              <div className="di-switch-row__text">
                <span className="di-switch-row__label">全屏缩为柔光色带</span>
                <span className="di-switch-row__desc">
                  全屏视频或游戏时化为一抹柔光隐于顶边，悬停即现
                </span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={settings.fullscreenHide}
                className={`di-switch ${settings.fullscreenHide ? 'is-on' : ''}`}
                onClick={() => {
                  const next = !settings.fullscreenHide;
                  onUpdateSettings({ fullscreenHide: next });
                  onNotify(next ? '已开启全屏柔光色带' : '已关闭全屏自动收起', 'info');
                }}
              >
                <span className="di-switch__thumb" />
              </button>
            </label>

            <label className="di-switch-row">
              <div className="di-switch-row__text">
                <span className="di-switch-row__label">
                  开机自启动
                  {!inTauri && <span className="di-pill-tag">预览模拟</span>}
                </span>
                <span className="di-switch-row__desc">
                  登录 Windows 时自动在屏幕顶部常驻灵动胶囊
                </span>
              </div>
              <button
                type="button"
                role="switch"
                disabled={autostartBusy}
                aria-checked={settings.autostart}
                className={`di-switch ${settings.autostart ? 'is-on' : ''}`}
                onClick={() => void handleAutostartClick()}
              >
                <span className="di-switch__thumb" />
              </button>
            </label>
          </div>
        </section>

        {/* Notes Storage Path */}
        <section className="di-settings__card">
          <div className="di-settings__card-head">
            <h3 className="di-settings__title">便签本地存储</h3>
            <span className="di-settings__hint">纯 Markdown 文件</span>
          </div>
          <div className="di-path-row">
            <code className="di-path-code" title={settings.notesDir}>
              {settings.notesDir}
            </code>
            <button
              type="button"
              className="di-btn di-btn--soft"
              onClick={() => void handleOpenDir()}
            >
              打开目录
            </button>
          </div>
        </section>

        {/* Extensible Widget Registry Overview */}
        <section className="di-settings__card">
          <div className="di-settings__card-head">
            <h3 className="di-settings__title">已注册模块</h3>
            <span className="di-settings__hint">{registeredWidgets.length} 个扩展</span>
          </div>
          <div className="di-modules-list">
            {registeredWidgets.map((widget) => (
              <div key={widget.id} className="di-module-item">
                <div className="di-module-item__meta">
                  <span className="di-module-item__badge">#{widget.order}</span>
                  <div>
                    <div className="di-module-item__name">{widget.name}</div>
                    <div className="di-module-item__id">widgets/{widget.id}</div>
                  </div>
                </div>
                <span className="di-module-item__status">已启用</span>
              </div>
            ))}
          </div>
          {isFull && (
            <p className="di-settings__arch-note">
              按需独立窗口架构：关闭此工作台窗口即彻底销毁并释放其内存，桌面顶部的 Yoomi 灵动胶囊始终保持超轻常驻；新增模块放入{' '}
              <code>src/widgets/&lt;name&gt;/</code> 并在 <code>registry.ts</code> 注册即可自动接入。
            </p>
          )}
        </section>
      </div>
    </div>
  );
}

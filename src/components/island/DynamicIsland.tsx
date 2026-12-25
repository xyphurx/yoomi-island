import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import type { IslandState, PetMood, ResolvedTheme } from '../../types/widget';
import type { AppSettings, HitRect } from '../../lib/tauriBridge';
import {
  getDesktopState,
  isTauriEnv,
  onAiNotify,
  onCursorMove,
  onFullscreenChanged,
  onOutsideClick,
  onTrayAction,
  openWorkbench,
  setHitRect,
} from '../../lib/tauriBridge';
import { getWidgetById, registeredWidgets } from '../../widgets/registry';
import { ensureNotesLoaded } from '../../widgets/notes/notesStore';
import {
  snapCapsuleGeom,
  STAGE_CENTER_X,
  type CapsuleGeom,
} from './notchPath';
import { YoomiPet, type CursorSignal } from './YoomiPet';

interface DynamicIslandProps {
  theme: ResolvedTheme;
  settings: AppSettings;
  /** Browser-only preview hooks (undefined inside Tauri). */
  previewFullscreen?: boolean;
  previewStateRequest?: { state: IslandState; seq: number } | null;
  onStateReport?: (state: IslandState) => void;
}

function getTargetGeom(
  state: IslandState,
  miniHovered: boolean,
  hasMiniToast = false
): CapsuleGeom {
  switch (state) {
    case 'fullscreen-strip':
      return { top: 0, w: 116, h: 6, r: 3 };
    case 'mini':
      if (hasMiniToast) {
        return miniHovered
          ? { top: 6, w: 244, h: 42, r: 21 }
          : { top: 6, w: 236, h: 40, r: 20 };
      }
      return miniHovered
        ? { top: 6, w: 180, h: 42, r: 21 }
        : { top: 6, w: 168, h: 40, r: 20 };
    case 'compact':
      return { top: 6, w: 548, h: 296, r: 24 };
  }
}

function computeHitRect(
  state: IslandState,
  pinned: boolean,
  hasMiniToast = false
): HitRect {
  switch (state) {
    case 'fullscreen-strip':
      return {
        x: 226,
        y: 0,
        width: 148,
        height: 14,
        interactive: true,
        pinned: false,
        expanded: false,
      };
    case 'mini':
      if (hasMiniToast) {
        return {
          x: 174,
          y: 0,
          width: 252,
          height: 52,
          interactive: true,
          pinned,
          expanded: false,
        };
      }
      return {
        x: 204,
        y: 0,
        width: 192,
        height: 52,
        interactive: true,
        pinned,
        expanded: false,
      };
    case 'compact':
      return {
        x: 18,
        y: 0,
        width: 564,
        height: 312,
        interactive: true,
        pinned,
        expanded: true,
      };
  }
}

function isCursorNearCapsule(x: number, y: number, geom: CapsuleGeom, threshold = 240): boolean {
  const dx = Math.max(0, Math.abs(x - STAGE_CENTER_X) - geom.w / 2);
  const dy = y < geom.top ? geom.top - y : Math.max(0, y - (geom.top + geom.h));
  return dx * dx + dy * dy <= threshold * threshold;
}

function NavIcon({ name }: { name: string }) {
  if (name === 'notes') {
    return (
      <svg className="di-nav__icon" viewBox="0 0 16 16" fill="none" aria-hidden="true">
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
  return (
    <svg className="di-nav__icon" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
      <rect x="9" y="2.5" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
      <rect x="2.5" y="9" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
      <rect x="9" y="9" width="4.5" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    </svg>
  );
}

export function DynamicIsland({
  theme,
  settings,
  previewFullscreen = false,
  previewStateRequest = null,
  onStateReport,
}: DynamicIslandProps) {
  const inTauri = isTauriEnv();
  const defaultTab = registeredWidgets[0]?.id ?? 'notes';

  const [islandState, setIslandState] = useState<IslandState>('mini');
  const [activeTab, setActiveTab] = useState<string>(defaultTab);
  const [pinned, setPinned] = useState(false);
  const [isMiniHovered, setIsMiniHovered] = useState(false);
  const [isHeaderPetHovered, setIsHeaderPetHovered] = useState(false);
  const [nativeFullscreen, setNativeFullscreen] = useState(false);

  const [petMood, setPetMood] = useState<PetMood>('idle');
  const [toast, setToast] = useState<{ message: string; mood: 'happy' | 'love' | 'info' } | null>(
    null
  );

  const isFullscreen = inTauri ? nativeFullscreen : previewFullscreen;
  const isExpanded = islandState === 'compact';
  const hasMiniToast = islandState === 'mini' && toast !== null;

  // Refs for single GPU-accelerated floating capsule & radial rim glow
  const stageRef = useRef<HTMLDivElement | null>(null);
  const capsuleRef = useRef<HTMLDivElement | null>(null);
  const glowRef = useRef<HTMLDivElement | null>(null);

  // Latest state refs for timers & event listeners
  const stateRef = useRef<IslandState>(islandState);
  const pinnedRef = useRef(pinned);
  const hoveredRef = useRef(isMiniHovered);
  const toastActiveRef = useRef(toast !== null);
  const fullscreenRef = useRef(isFullscreen);
  const fullscreenHideRef = useRef(settings.fullscreenHide);
  const retractTimerRef = useRef<number>(0);
  const notifyTimerRef = useRef<number>(0);

  stateRef.current = islandState;
  pinnedRef.current = pinned;
  hoveredRef.current = isMiniHovered;
  toastActiveRef.current = toast !== null;
  fullscreenRef.current = isFullscreen;
  fullscreenHideRef.current = settings.fullscreenHide;

  // Shared zero-rerender cursor signal
  const cursorSignal = useMemo<CursorSignal>(
    () => ({
      x: STAGE_CENTER_X,
      y: 26,
      active: false,
      nearIsland: false,
      listeners: new Set(),
    }),
    []
  );

  // Pre-warm notes store shortly after startup so first Mini -> Compact click has zero fetch/mount stutter
  useEffect(() => {
    const id = window.setTimeout(() => {
      void ensureNotesLoaded();
    }, 60);
    return () => window.clearTimeout(id);
  }, []);

  // Sliding-pill nav refs (widgets only — Settings now opens in standalone Workbench window!)
  const navTabRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [pillStyle, setPillStyle] = useState<{ x: number; width: number; ready: boolean }>({
    x: 0,
    width: 0,
    ready: false,
  });

  const navTabs = useMemo(
    () => registeredWidgets.map((w) => ({ id: w.id, label: w.name, icon: w.icon })),
    []
  );

  const clearRetractTimer = useCallback(() => {
    if (retractTimerRef.current) {
      window.clearTimeout(retractTimerRef.current);
      retractTimerRef.current = 0;
    }
  }, []);

  const scheduleFullscreenRetract = useCallback(() => {
    clearRetractTimer();
    if (!fullscreenRef.current || !fullscreenHideRef.current) return;
    retractTimerRef.current = window.setTimeout(() => {
      retractTimerRef.current = 0;
      if (
        stateRef.current === 'mini' &&
        !hoveredRef.current &&
        fullscreenRef.current &&
        fullscreenHideRef.current
      ) {
        setIslandState('fullscreen-strip');
      }
    }, 420);
  }, [clearRetractTimer]);

  const handleRequestState = useCallback(
    (next: IslandState) => {
      clearRetractTimer();
      setIsMiniHovered(false);
      setIsHeaderPetHovered(false);
      setIslandState(next);
    },
    [clearRetractTimer]
  );

  const collapseToRest = useCallback(() => {
    const next: IslandState =
      fullscreenRef.current && fullscreenHideRef.current ? 'fullscreen-strip' : 'mini';
    handleRequestState(next);
  }, [handleRequestState]);

  const handleOpenWorkbenchAndCollapse = useCallback(
    (tab?: string, noteId?: string) => {
      void openWorkbench(tab ?? activeTab, noteId);
      collapseToRest();
    },
    [activeTab, collapseToRest]
  );

  const handleNotify = useCallback(
    (
      message: string,
      mood: 'happy' | 'love' | 'info' = 'happy',
      durationMs?: number
    ) => {
      if (notifyTimerRef.current) {
        window.clearTimeout(notifyTimerRef.current);
      }
      const clampedDuration = Math.max(1500, Math.min(6000, durationMs ?? 2100));
      setToast({ message, mood });
      setPetMood(mood);
      notifyTimerRef.current = window.setTimeout(() => {
        notifyTimerRef.current = 0;
        setToast(null);
        setPetMood('idle');
        if (
          stateRef.current === 'mini' &&
          !hoveredRef.current &&
          fullscreenRef.current &&
          fullscreenHideRef.current
        ) {
          scheduleFullscreenRetract();
        }
      }, clampedDuration);
    },
    [scheduleFullscreenRetract]
  );

  // Live AI / MCP notification reaction ("island:ai-notify")
  useEffect(() => {
    return onAiNotify((payload) => {
      const msg = payload.message?.trim();
      if (!msg) return;
      const mood =
        payload.mood === 'love' || payload.mood === 'info' || payload.mood === 'happy'
          ? payload.mood
          : 'happy';
      const duration = payload.durationMs ?? 2800;

      if (stateRef.current === 'fullscreen-strip') {
        clearRetractTimer();
        setIslandState('mini');
      }
      handleNotify(msg, mood, duration);
    });
  }, [clearRetractTimer, handleNotify]);

  useEffect(() => {
    onStateReport?.(islandState);
  }, [islandState, onStateReport]);

  // Honor browser simulator state changes
  useEffect(() => {
    if (!previewStateRequest) return;
    handleRequestState(previewStateRequest.state);
  }, [previewStateRequest, handleRequestState]);

  // Report HitRect to Rust whenever state, pin, or mini-toast width changes
  useEffect(() => {
    if (!inTauri) return;
    void setHitRect(computeHitRect(islandState, pinned, hasMiniToast));
  }, [inTauri, islandState, pinned, hasMiniToast]);

  // React to fullscreen status & fullscreenHide toggle
  useEffect(() => {
    clearRetractTimer();
    if (isFullscreen && settings.fullscreenHide) {
      if (stateRef.current === 'mini' && !hoveredRef.current && !toastActiveRef.current) {
        setIslandState('fullscreen-strip');
      } else if (stateRef.current === 'compact' && !pinnedRef.current) {
        setIslandState('fullscreen-strip');
      }
    } else if (stateRef.current === 'fullscreen-strip') {
      setIslandState('mini');
    }
  }, [isFullscreen, settings.fullscreenHide, clearRetractTimer]);

  // Update cursor radial rim highlight + notify YoomiPet + handle strip hover in Tauri
  const updateCursorVisuals = useCallback(
    (
      x: number,
      y: number,
      active: boolean,
      insideHitRect?: boolean,
      explicitNearIsland?: boolean
    ) => {
      const curGeom = getTargetGeom(
        stateRef.current,
        hoveredRef.current,
        stateRef.current === 'mini' && toastActiveRef.current
      );
      const near =
        active &&
        (typeof explicitNearIsland === 'boolean'
          ? explicitNearIsland && isCursorNearCapsule(x, y, curGeom, 260)
          : isCursorNearCapsule(x, y, curGeom, 240));

      cursorSignal.x = x;
      cursorSignal.y = y;
      cursorSignal.active = active;
      cursorSignal.nearIsland = near;
      cursorSignal.listeners.forEach((fn) => fn());

      const glowEl = glowRef.current;
      if (glowEl) {
        const showGlow = active && isCursorNearCapsule(x, y, curGeom, 140);
        if (showGlow) {
          const localX = x - (STAGE_CENTER_X - curGeom.w / 2);
          const localY = y - curGeom.top;
          glowEl.style.setProperty('--glow-x', `${Math.round(localX)}px`);
          glowEl.style.setProperty('--glow-y', `${Math.round(localY)}px`);
        }
        glowEl.classList.toggle('is-active', showGlow);
      }

      if (inTauri && insideHitRect !== undefined) {
        if (stateRef.current === 'fullscreen-strip' && insideHitRect) {
          clearRetractTimer();
          setIsMiniHovered(true);
          setIslandState('mini');
        } else if (stateRef.current === 'mini') {
          if (insideHitRect) {
            clearRetractTimer();
            if (!hoveredRef.current) setIsMiniHovered(true);
          } else if (hoveredRef.current) {
            setIsMiniHovered(false);
            if (fullscreenRef.current && fullscreenHideRef.current) {
              scheduleFullscreenRetract();
            }
          }
        }
      }
    },
    [cursorSignal, inTauri, clearRetractTimer, scheduleFullscreenRetract]
  );

  // Tauri native event bridge
  useEffect(() => {
    if (!inTauri) return;

    void getDesktopState().then((desktop) => {
      if (!desktop) return;
      setNativeFullscreen(desktop.isFullscreen);
      updateCursorVisuals(
        desktop.cursorX,
        desktop.cursorY,
        true,
        desktop.insideHitRect
      );
    });

    const unlistenCursor = onCursorMove((payload) => {
      updateCursorVisuals(
        payload.x,
        payload.y,
        true,
        payload.insideHitRect,
        payload.nearIsland
      );
    });

    const unlistenFullscreen = onFullscreenChanged((payload) => {
      setNativeFullscreen(payload.isFullscreen);
    });

    const unlistenOutside = onOutsideClick(() => {
      if (stateRef.current === 'compact' && !pinnedRef.current) {
        collapseToRest();
      }
    });

    const unlistenTray = onTrayAction((payload) => {
      if (payload.action === 'expand') {
        handleRequestState('compact');
      } else if (payload.action === 'collapse') {
        collapseToRest();
      } else if (payload.action === 'open-settings') {
        void openWorkbench('settings');
      } else if (payload.action === 'open-workbench') {
        void openWorkbench('notes');
      }
    });

    return () => {
      unlistenCursor();
      unlistenFullscreen();
      unlistenOutside();
      unlistenTray();
    };
  }, [inTauri, handleRequestState, collapseToRest, updateCursorVisuals]);

  // Browser fallback cursor tracking & outside-click collapse
  useEffect(() => {
    if (inTauri) return;

    const handleMouseMove = (e: MouseEvent) => {
      const stageEl = stageRef.current;
      if (!stageEl) return;
      const rect = stageEl.getBoundingClientRect();
      updateCursorVisuals(e.clientX - rect.left, e.clientY - rect.top, true);
    };

    const handleMouseLeave = () => {
      updateCursorVisuals(STAGE_CENTER_X, 26, false, false, false);
    };

    const handlePointerDown = (e: PointerEvent) => {
      if (stateRef.current !== 'compact' || pinnedRef.current) {
        return;
      }
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (capsuleRef.current?.contains(target)) return;
      if (target.closest('.di-preview-pill') || target.closest('.wb-preview-backdrop')) return;
      collapseToRest();
    };

    window.addEventListener('mousemove', handleMouseMove, { passive: true });
    document.addEventListener('mouseleave', handleMouseLeave);
    window.addEventListener('pointerdown', handlePointerDown);

    return () => {
      window.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseleave', handleMouseLeave);
      window.removeEventListener('pointerdown', handlePointerDown);
    };
  }, [inTauri, collapseToRest, updateCursorVisuals]);

  // Escape collapses expanded unpinned island
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && stateRef.current === 'compact' && !pinnedRef.current) {
        collapseToRest();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [collapseToRest]);

  // Cleanup timers on unmount
  useEffect(() => {
    return () => {
      clearRetractTimer();
      if (notifyTimerRef.current) window.clearTimeout(notifyTimerRef.current);
    };
  }, [clearRetractTimer]);

  // Damped spring morph engine on ONE tight integer-snapped .di-capsule container (0% idle CPU)
  const springRef = useRef({
    top: 6,
    w: 168,
    h: 40,
    r: 20,
    vtop: 0,
    vw: 0,
    vh: 0,
    vr: 0,
    lastW: -1,
    lastH: -1,
    lastTop: -1,
    lastR: -1,
    target: getTargetGeom('mini', false),
    rafId: 0,
    lastTs: 0,
  });

  const applyCapsuleFrame = useCallback((top: number, w: number, h: number, r: number) => {
    const el = capsuleRef.current;
    if (!el) return;
    const snapped = snapCapsuleGeom({ top, w, h, r });
    const s = springRef.current;

    if (snapped.w !== s.lastW) {
      el.style.width = `${snapped.w}px`;
      s.lastW = snapped.w;
    }
    if (snapped.h !== s.lastH) {
      el.style.height = `${snapped.h}px`;
      s.lastH = snapped.h;
    }
    if (snapped.top !== s.lastTop) {
      el.style.top = `${snapped.top}px`;
      s.lastTop = snapped.top;
    }
    if (snapped.r !== s.lastR) {
      el.style.borderRadius = `${snapped.r}px`;
      s.lastR = snapped.r;
    }
  }, []);

  useEffect(() => {
    const s = springRef.current;
    s.target = getTargetGeom(islandState, isMiniHovered, hasMiniToast);

    const stiffness = islandState === 'fullscreen-strip' ? 250 : 300;
    const damping = islandState === 'fullscreen-strip' ? 26 : 26.5;

    const step = (now: number) => {
      const dt = Math.min(0.032, Math.max(0.001, (now - s.lastTs) / 1000));
      s.lastTs = now;

      const atop = (s.target.top - s.top) * stiffness - s.vtop * damping;
      const aw = (s.target.w - s.w) * stiffness - s.vw * damping;
      const ah = (s.target.h - s.h) * stiffness - s.vh * damping;
      const ar = (s.target.r - s.r) * stiffness - s.vr * damping;

      s.vtop += atop * dt;
      s.vw += aw * dt;
      s.vh += ah * dt;
      s.vr += ar * dt;

      s.top += s.vtop * dt;
      s.w += s.vw * dt;
      s.h += s.vh * dt;
      s.r += s.vr * dt;

      const settled =
        Math.abs(s.target.top - s.top) < 0.08 &&
        Math.abs(s.target.w - s.w) < 0.12 &&
        Math.abs(s.target.h - s.h) < 0.12 &&
        Math.abs(s.target.r - s.r) < 0.08 &&
        Math.abs(s.vw) < 0.3 &&
        Math.abs(s.vh) < 0.3;

      if (settled) {
        s.top = s.target.top;
        s.w = s.target.w;
        s.h = s.target.h;
        s.r = s.target.r;
        s.vtop = 0;
        s.vw = 0;
        s.vh = 0;
        s.vr = 0;
        applyCapsuleFrame(s.top, s.w, s.h, s.r);
        s.rafId = 0;
        return;
      }

      applyCapsuleFrame(s.top, s.w, s.h, s.r);
      s.rafId = window.requestAnimationFrame(step);
    };

    if (s.rafId === 0) {
      s.lastTs = performance.now();
      s.rafId = window.requestAnimationFrame(step);
    }
  }, [islandState, isMiniHovered, hasMiniToast, applyCapsuleFrame]);

  // Initial synchronous geometry paint on mount
  useLayoutEffect(() => {
    const s = springRef.current;
    applyCapsuleFrame(s.top, s.w, s.h, s.r);
    return () => {
      if (s.rafId !== 0) {
        window.cancelAnimationFrame(s.rafId);
        s.rafId = 0;
      }
    };
  }, [applyCapsuleFrame]);

  // Measure sliding nav pill position once on mount and whenever tab/badge resizes
  useLayoutEffect(() => {
    const btn = navTabRefs.current[activeTab];
    if (!btn) return;
    const syncPill = () => {
      setPillStyle({
        x: btn.offsetLeft,
        width: btn.offsetWidth,
        ready: true,
      });
    };
    syncPill();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(syncPill);
    ro.observe(btn);
    if (btn.parentElement) ro.observe(btn.parentElement);
    return () => ro.disconnect();
  }, [activeTab, navTabs.length]);

  const activeWidget = getWidgetById(activeTab) ?? registeredWidgets[0];

  const handleStripEnter = () => {
    clearRetractTimer();
    setIsMiniHovered(true);
    setIslandState('mini');
  };

  const handleMiniEnter = () => {
    clearRetractTimer();
    setIsMiniHovered(true);
  };

  const handleMiniLeave = () => {
    setIsMiniHovered(false);
    if (isFullscreen && settings.fullscreenHide) {
      scheduleFullscreenRetract();
    }
  };

  return (
    <div ref={stageRef} className="di-stage" data-state={islandState}>
      {/* Thin top-edge hover capture pad for fullscreen-strip */}
      {islandState === 'fullscreen-strip' && (
        <button
          type="button"
          className="di-strip-hitbox"
          aria-label="唤醒 Yoomi Island"
          onPointerEnter={handleStripEnter}
          onClick={handleStripEnter}
        />
      )}

      {/* Single GPU-accelerated, even-integer-snapped Floating Dynamic Island Capsule */}
      <div
        ref={capsuleRef}
        className="di-capsule"
        style={{
          pointerEvents: islandState === 'fullscreen-strip' ? 'none' : 'auto',
        }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          const tag = (e.target as HTMLElement | null)?.tagName;
          if (tag === 'TEXTAREA' || tag === 'INPUT' || tag === 'A') return;
          const startX = e.screenX;
          const startY = e.screenY;
          let started = false;
          const onMove = (ev: PointerEvent) => {
            if (started) return;
            if (Math.abs(ev.screenX - startX) >= 5 || Math.abs(ev.screenY - startY) >= 5) {
              started = true;
              cleanup();
              (window as unknown as { __yoomiSuppressClickUntil?: number }).__yoomiSuppressClickUntil =
                Date.now() + 300;
              void import('@tauri-apps/api/window')
                .then(({ getCurrentWindow }) => getCurrentWindow().startDragging())
                .catch(() => {});
            }
          };
          const cleanup = () => {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', cleanup);
            window.removeEventListener('pointercancel', cleanup);
          };
          window.addEventListener('pointermove', onMove);
          window.addEventListener('pointerup', cleanup);
          window.addEventListener('pointercancel', cleanup);
        }}
      >
        {/* Fullscreen soft color strip fill (pure opacity transition, 0% filter repaint) */}
        <div className="di-capsule__strip" aria-hidden="true" />

        {/* Cursor-tracking specular border rim glow */}
        <div ref={glowRef} className="di-capsule__glow" aria-hidden="true" />

        {/* Mini Capsule View — strictly visibility:hidden when islandState !== 'mini' (zero ghosting!) */}
        <button
          type="button"
          className={`di-mini-hit ${islandState === 'mini' ? 'is-visible' : 'is-hidden'}`}
          aria-label="打开 Yoomi Island 面板"
          tabIndex={islandState === 'mini' ? 0 : -1}
          inert={islandState !== 'mini'}
          onPointerEnter={handleMiniEnter}
          onPointerLeave={handleMiniLeave}
          onClick={() => {
            const until =
              (window as unknown as { __yoomiSuppressClickUntil?: number })
                .__yoomiSuppressClickUntil ?? 0;
            if (Date.now() < until) return;
            handleRequestState('compact');
          }}
        >
          <span className={`di-mini-pet-wrap ${toast ? 'is-hidden' : ''}`}>
            <YoomiPet
              cursorSignal={cursorSignal}
              anchorX={STAGE_CENTER_X}
              anchorY={26}
              isHovered={isMiniHovered}
              mood={petMood}
              paused={islandState !== 'mini'}
            />
          </span>
          <span className={`di-mini-toast ${toast ? 'is-visible' : ''}`}>
            {toast && (
              <>
                <span className={`di-mini-toast__dot di-mini-toast__dot--${toast.mood}`} />
                <span className="di-mini-toast__text">{toast.message}</span>
              </>
            )}
          </span>
        </button>

        {/* Pre-mounted Compact Panel (548 × 296) */}
        <div
          className={`di-panel ${isExpanded ? 'is-expanded' : 'is-collapsed'}`}
          inert={!isExpanded}
        >
          <header className="di-header">
            {/* Left column: Clickable compact YoomiPet to collapse back to mini */}
            <div className="di-header__left">
              <button
                type="button"
                className="di-header__pet-btn"
                title="收起为小精灵"
                aria-label="收起为小精灵"
                onPointerEnter={() => setIsHeaderPetHovered(true)}
                onPointerLeave={() => setIsHeaderPetHovered(false)}
                onClick={collapseToRest}
              >
                <YoomiPet
                  cursorSignal={cursorSignal}
                  anchorX={STAGE_CENTER_X - 235}
                  anchorY={30}
                  isHovered={isHeaderPetHovered}
                  mood={petMood}
                  compact
                  paused={!isExpanded}
                />
              </button>
            </div>

            {/* Center column: Mathematically centered widget tabs (no Settings tab inside island) */}
            <nav className="di-nav" aria-label="灵动岛快捷模块导航">
              <div
                className="di-nav__pill"
                style={{
                  transform: `translate3d(${pillStyle.x}px, 0, 0)`,
                  width: `${pillStyle.width}px`,
                  opacity: pillStyle.ready ? 1 : 0,
                }}
              />
              {navTabs.map((tab) => {
                const active = activeTab === tab.id;
                const widgetMod = getWidgetById(tab.id);
                const Badge = widgetMod?.MiniBadge;
                return (
                  <button
                    key={tab.id}
                    ref={(el) => {
                      navTabRefs.current[tab.id] = el;
                    }}
                    type="button"
                    className={`di-nav__tab ${active ? 'is-active' : ''}`}
                    onClick={() => setActiveTab(tab.id)}
                  >
                    <NavIcon name={tab.icon} />
                    <span>{tab.label}</span>
                    {Badge && <Badge theme={theme} />}
                  </button>
                );
              })}
            </nav>

            {/* Right column: Pin toggle, Open Standalone Workbench, Open Settings */}
            <div className="di-header__actions">
              <button
                type="button"
                className={`di-icon-btn ${pinned ? 'is-pinned' : ''}`}
                title={pinned ? '已锁定（点击外部不收起）' : '锁定面板'}
                aria-label={pinned ? '取消锁定面板' : '锁定面板'}
                aria-pressed={pinned}
                onClick={() => {
                  const next = !pinned;
                  setPinned(next);
                  handleNotify(next ? '已锁定面板' : '已取消锁定', next ? 'love' : 'info');
                }}
              >
                <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path
                    d="M9.8 2.6 13.4 6.2 11.8 7.8 10.6 7.4 8.2 9.8 8.6 11.4 7.4 12.6 5.1 10.3 2.6 12.8 3.2 12.2 5.7 9.7 3.4 7.4 4.6 6.2 6.2 6.6 8.6 4.2 8.2 3 9.8 2.6Z"
                    stroke="currentColor"
                    strokeWidth="1.25"
                    strokeLinejoin="round"
                    fill={pinned ? 'currentColor' : 'none'}
                    fillOpacity={pinned ? '0.18' : '0'}
                  />
                </svg>
              </button>

              <button
                type="button"
                className="di-icon-btn"
                title="打开工作台"
                aria-label="打开工作台"
                onClick={() => handleOpenWorkbenchAndCollapse(activeTab)}
              >
                <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path
                    d="M6.25 3.25H3.75A1.25 1.25 0 0 0 2.5 4.5v7.75a1.25 1.25 0 0 0 1.25 1.25h7.75a1.25 1.25 0 0 0 1.25-1.25V9.75"
                    stroke="currentColor"
                    strokeWidth="1.35"
                    strokeLinecap="round"
                  />
                  <path
                    d="M9.25 2.5h4.25v4.25M13.25 2.75 7.5 8.5"
                    stroke="currentColor"
                    strokeWidth="1.35"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                </svg>
              </button>

              <button
                type="button"
                className="di-icon-btn"
                title="设置"
                aria-label="打开偏好设置"
                onClick={() => handleOpenWorkbenchAndCollapse('settings')}
              >
                <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <circle cx="8" cy="8" r="2.15" stroke="currentColor" strokeWidth="1.35" />
                  <path
                    d="M8 2.25v1.35M8 12.4v1.35M2.25 8h1.35M12.4 8h1.35M3.93 3.93l.96.96M11.11 11.11l.96.96M12.07 3.93l-.96.96M4.89 11.11l-.96.96"
                    stroke="currentColor"
                    strokeWidth="1.35"
                    strokeLinecap="round"
                  />
                </svg>
              </button>
            </div>
          </header>

          <main className="di-body">
            {activeWidget && (
              <activeWidget.CompactView
                islandState={islandState}
                theme={theme}
                onRequestState={handleRequestState}
                onOpenWorkbench={handleOpenWorkbenchAndCollapse}
                onNotify={handleNotify}
              />
            )}

            {/* Subtle floating toast inside compact panel */}
            <div className={`di-panel-toast ${toast ? 'is-visible' : ''}`} role="status">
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
    </div>
  );
}

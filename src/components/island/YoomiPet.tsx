import { useEffect, useRef } from 'react';
import type { PetMood } from '../../types/widget';

export interface CursorSignal {
  x: number;
  y: number;
  active: boolean;
  nearIsland: boolean;
  listeners: Set<() => void>;
}

interface YoomiPetProps {
  cursorSignal: CursorSignal;
  anchorX: number;
  anchorY: number;
  isHovered: boolean;
  mood: PetMood;
  compact?: boolean;
  paused?: boolean;
}

// 100% mirror-symmetric integer geometry around x = 0
const EYE_WIDTH = 14;
const EYE_BASE_HEIGHT = 20;
const EYE_RADIUS = 6;
const EYE_LEFT_CX = -15;
const EYE_RIGHT_CX = 15;
const EYE_BASE_CY = -2;

const MAX_GAZE_X = 4.5;
const MAX_GAZE_Y = 2.4;

export function YoomiPet({
  cursorSignal,
  anchorX,
  anchorY,
  isHovered,
  mood,
  compact = false,
  paused = false,
}: YoomiPetProps) {
  const leftEyeRef = useRef<SVGRectElement | null>(null);
  const rightEyeRef = useRef<SVGRectElement | null>(null);
  const mouthGroupRef = useRef<SVGGElement | null>(null);
  const anchorRef = useRef({ x: anchorX, y: anchorY });
  const affectionateRef = useRef(isHovered || mood === 'love');

  anchorRef.current = { x: anchorX, y: anchorY };
  const isAffectionate = isHovered || mood === 'love';
  const isHappy = !isAffectionate && mood === 'happy';
  affectionateRef.current = isAffectionate;

  useEffect(() => {
    let gx = 0;
    let gy = 0;
    let rafId = 0;
    let lastTs = 0;

    // Blink animation state
    let blinkTimerId = 0;
    let blinkPhase: 'idle' | 'closing' | 'hold' | 'opening' = 'idle';
    let blinkProgress = 0;
    let doubleBlinkPending = false;

    const applyGeometry = (blinkScale: number) => {
      const leftEl = leftEyeRef.current;
      const rightEl = rightEyeRef.current;
      const mouthEl = mouthGroupRef.current;
      if (!leftEl || !rightEl) return;

      // Strictly identical dimensions, corner radius, and Y coordinate for both eyes
      const eyeH = Math.max(2.2, EYE_BASE_HEIGHT * blinkScale);
      const eyeRx = Math.min(EYE_RADIUS, eyeH / 2);
      const eyeY = EYE_BASE_CY + gy - eyeH / 2;

      const lx = EYE_LEFT_CX + gx - EYE_WIDTH / 2;
      const rx = EYE_RIGHT_CX + gx - EYE_WIDTH / 2;

      const hStr = eyeH.toFixed(2);
      const rxStr = eyeRx.toFixed(2);
      const yStr = eyeY.toFixed(2);

      leftEl.setAttribute('x', lx.toFixed(2));
      leftEl.setAttribute('y', yStr);
      leftEl.setAttribute('height', hStr);
      leftEl.setAttribute('rx', rxStr);

      rightEl.setAttribute('x', rx.toFixed(2));
      rightEl.setAttribute('y', yStr);
      rightEl.setAttribute('height', hStr);
      rightEl.setAttribute('rx', rxStr);

      if (mouthEl) {
        // Track eyes at 0.92x horizontally so smile ALWAYS stays centered right between the two eyes
        const mx = affectionateRef.current ? 0 : gx * 0.92;
        const my = affectionateRef.current ? 0 : gy * 0.65;
        mouthEl.setAttribute('transform', `translate(${mx.toFixed(2)} ${my.toFixed(2)})`);
      }
    };

    if (paused) {
      applyGeometry(1);
      return undefined;
    }

    const startLoop = () => {
      if (rafId !== 0) return;
      lastTs = performance.now();
      rafId = window.requestAnimationFrame(tick);
    };

    const scheduleNextBlink = (delayMs?: number) => {
      window.clearTimeout(blinkTimerId);
      const nextDelay = delayMs ?? 3000 + Math.random() * 3100;
      blinkTimerId = window.setTimeout(() => {
        if (!affectionateRef.current) {
          blinkPhase = 'closing';
          blinkProgress = 0;
          doubleBlinkPending = delayMs === undefined && Math.random() < 0.22;
          startLoop();
        } else {
          scheduleNextBlink();
        }
      }, nextDelay);
    };

    const tick = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTs) / 1000));
      lastTs = now;

      let targetGx = 0;
      let targetGy = 0;
      // When cursor leaves proximity (nearIsland === false), smoothly return gaze to (0, 0) dead-center
      if (cursorSignal.active && cursorSignal.nearIsland && !affectionateRef.current) {
        const dx = cursorSignal.x - anchorRef.current.x;
        const dy = cursorSignal.y - anchorRef.current.y;
        const rawGx = Math.tanh(dx / 180) * MAX_GAZE_X;
        const rawGy = Math.tanh(dy / 140) * MAX_GAZE_Y;
        targetGx = Math.max(-MAX_GAZE_X, Math.min(MAX_GAZE_X, rawGx));
        targetGy = Math.max(-MAX_GAZE_Y, Math.min(MAX_GAZE_Y, rawGy));
      }

      const factor = 1 - Math.exp(-dt * 14);
      gx += (targetGx - gx) * factor;
      gy += (targetGy - gy) * factor;

      // Advance natural blink curve
      let blinkScale = 1;
      if (blinkPhase === 'closing') {
        blinkProgress += dt / 0.072;
        if (blinkProgress >= 1) {
          blinkProgress = 0;
          blinkPhase = 'hold';
          blinkScale = 0.1;
        } else {
          const eased = 1 - Math.pow(1 - blinkProgress, 2);
          blinkScale = 1 - eased * 0.9;
        }
      } else if (blinkPhase === 'hold') {
        blinkProgress += dt / 0.036;
        blinkScale = 0.1;
        if (blinkProgress >= 1) {
          blinkProgress = 0;
          blinkPhase = 'opening';
        }
      } else if (blinkPhase === 'opening') {
        blinkProgress += dt / 0.105;
        if (blinkProgress >= 1) {
          blinkProgress = 0;
          blinkPhase = 'idle';
          blinkScale = 1;
          if (doubleBlinkPending) {
            doubleBlinkPending = false;
            scheduleNextBlink(150);
          } else {
            scheduleNextBlink();
          }
        } else {
          const eased = 1 - Math.pow(1 - blinkProgress, 3);
          blinkScale = 0.1 + eased * 0.9;
        }
      }

      applyGeometry(blinkScale);

      const gazeSettled =
        Math.abs(targetGx - gx) < 0.02 && Math.abs(targetGy - gy) < 0.02;
      if (gazeSettled && blinkPhase === 'idle') {
        gx = targetGx;
        gy = targetGy;
        applyGeometry(1);
        rafId = 0;
        return;
      }

      rafId = window.requestAnimationFrame(tick);
    };

    const onCursorWake = () => {
      startLoop();
    };

    cursorSignal.listeners.add(onCursorWake);
    applyGeometry(1);
    scheduleNextBlink(2400 + Math.random() * 2000);

    return () => {
      cursorSignal.listeners.delete(onCursorWake);
      window.clearTimeout(blinkTimerId);
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
      }
    };
  }, [cursorSignal, paused]);

  // Wake gaze centering smoothly when hover/affectionate state changes
  useEffect(() => {
    if (paused) return;
    cursorSignal.listeners.forEach((fn) => fn());
  }, [isAffectionate, cursorSignal, paused]);

  const mouthPath = isAffectionate
    ? 'M -3.6 13.4 Q 0 17.6 3.6 13.4'
    : isHappy
      ? 'M -4.2 13.2 Q 0 17.2 4.2 13.2'
      : 'M -3.5 13.5 Q 0 15.9 3.5 13.5';

  return (
    <svg
      className={[
        'di-pet',
        compact ? 'di-pet--compact' : '',
        isAffectionate ? 'di-pet--love' : '',
        isHappy ? 'di-pet--happy' : '',
      ]
        .filter(Boolean)
        .join(' ')}
      viewBox="-60 -24 120 48"
      aria-hidden="true"
    >
      {/* Twin mirror-symmetric tracking eyes */}
      <g className="di-pet__eyes">
        <rect
          ref={leftEyeRef}
          className="di-pet__eye"
          x={EYE_LEFT_CX - EYE_WIDTH / 2}
          y={EYE_BASE_CY - EYE_BASE_HEIGHT / 2}
          width={EYE_WIDTH}
          height={EYE_BASE_HEIGHT}
          rx={EYE_RADIUS}
        />
        <rect
          ref={rightEyeRef}
          className="di-pet__eye"
          x={EYE_RIGHT_CX - EYE_WIDTH / 2}
          y={EYE_BASE_CY - EYE_BASE_HEIGHT / 2}
          width={EYE_WIDTH}
          height={EYE_BASE_HEIGHT}
          rx={EYE_RADIUS}
        />
      </g>

      {/* Affectionate heart + rosy blush */}
      <g className="di-pet__affection">
        <path
          className="di-pet__heart"
          d="M 0 7.3672 C -13.644 0.242 -6.822 -10.37 0 -3.2448 C 6.822 -10.37 13.644 0.242 0 7.3672 Z"
        />
        <ellipse className="di-pet__blush" cx="-19" cy="9" rx="4.4" ry="2.4" />
        <ellipse className="di-pet__blush" cx="19" cy="9" rx="4.4" ry="2.4" />
      </g>

      {/* Centered curved smile */}
      <g ref={mouthGroupRef}>
        <path className="di-pet__mouth" d={mouthPath} />
      </g>
    </svg>
  );
}

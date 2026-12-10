import { useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import { CARD_W, snapCard, type Guide, type Rect } from './geometry';

export interface CardDragState {
  draggingId: string | null;
  guideV: Guide | null;
  guideH: Guide | null;
}

/** Card position drags: the title bar is the handle, alignment guides beat the grid, positions clamp to the content origin. */
export function useCardDrag(opts: {
  positions: Record<string, { x: number; y: number }>;
  cardHeight: number;
  gridOn: boolean;
  othersOf: (id: string) => Rect[];
  move: (id: string, x: number, y: number) => void;
}) {
  const [state, setState] = useState<CardDragState>({ draggingId: null, guideV: null, guideH: null });
  const live = useRef(opts);
  live.current = opts;

  const onHeadDown = (e: ReactPointerEvent, id: string) => {
    if (e.button !== 0) return;
    const start = live.current.positions[id];
    if (!start) return;
    e.preventDefault();
    const sx = e.clientX, sy = e.clientY;
    setState({ draggingId: id, guideV: null, guideH: null });
    const move = (ev: PointerEvent) => {
      const want = { x: Math.max(0, start.x + ev.clientX - sx), y: Math.max(0, start.y + ev.clientY - sy) };
      const s = snapCard(want.x, want.y, CARD_W, live.current.cardHeight, live.current.othersOf(id), live.current.gridOn);
      live.current.move(id, Math.max(0, s.x), Math.max(0, s.y));
      setState({ draggingId: id, guideV: s.guideV, guideH: s.guideH });
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      setState({ draggingId: null, guideV: null, guideH: null });
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
  };

  return { ...state, onHeadDown };
}

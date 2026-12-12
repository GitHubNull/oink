import { useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import { HIT_R, nearest, type Pt } from './geometry';
import { canStartOut, cardOf, planDrop, pullableWire, verdictFor } from './rules';
import type { IoCommand, IoDrag, IoGraph, IoKind } from './types';

export interface PendingState {
  drag: IoDrag;
  at: Pt;
}

/**
 * Wire gestures: out-jack drags (blocked on receivers, R8) and single-wire
 * input pulls. The pending wire only detaches visually; commands are emitted
 * on a valid drop, nothing on cancel.
 */
export function useWireDrag(opts: {
  graph: IoGraph;
  toContent: (clientX: number, clientY: number) => Pt;
  centerOf: (device: string, kind: IoKind, dir: 'in' | 'out') => Pt | null;
  commit: (cmds: IoCommand[]) => void;
  blocked: (device: string, kind: IoKind) => void;
  relayed: (device: string, kind: IoKind) => void;
}) {
  const [pending, setPending] = useState<PendingState | null>(null);
  const live = useRef(opts);
  live.current = opts;
  const detachRef = useRef<(() => void) | null>(null);

  const cancel = () => {
    detachRef.current?.();
    detachRef.current = null;
    setPending(null);
  };

  const onJackDown = (e: ReactPointerEvent, device: string, kind: IoKind, dir: 'in' | 'out') => {
    if (e.button !== 0 || pending) return;
    const g = live.current.graph;
    let drag: IoDrag;
    if (dir === 'out') {
      // 幽灵卡（离线）不可发起转发；它的输入端拉线仍可用于清理悬空连线。
      if (cardOf(g, device)?.offline) return;
      if (!canStartOut(g, device, kind)) { live.current.blocked(device, kind); return; }
      drag = { kind, source: device, pulledSink: null };
    } else {
      const wire = pullableWire(g, device, kind);
      if (!wire) return;
      drag = { kind, source: wire.source, pulledSink: device };
    }
    e.preventDefault();
    setPending({ drag, at: live.current.toContent(e.clientX, e.clientY) });
    const move = (ev: PointerEvent) => setPending((p) => (p ? { ...p, at: live.current.toContent(ev.clientX, ev.clientY) } : p));
    const up = (ev: PointerEvent) => {
      detach();
      const at = live.current.toContent(ev.clientX, ev.clientY);
      const graph = live.current.graph;
      const candidates = graph.cards
        .filter((c) => c.id !== drag.source)
        .map((c) => ({ id: c.id, verdict: verdictFor(graph, drag, c.id), center: live.current.centerOf(c.id, kind, 'in') }))
        .filter((c) => c.center && c.verdict !== 'no')
        .map((c) => ({ item: c, x: c.center!.x, y: c.center!.y }));
      const hit = nearest(at.x, at.y, candidates, HIT_R);
      if (hit) {
        if (hit.verdict === 'relay') live.current.relayed(hit.id, kind);
        else live.current.commit(planDrop(graph, drag, hit.id));
      }
      setPending(null);
    };
    const detach = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', cancelEvent);
      detachRef.current = null;
    };
    const cancelEvent = () => cancel();
    detachRef.current = detach;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancelEvent);
  };

  return { pending, onJackDown, cancel };
}

import type { IoCardView, IoCommand, IoDrag, IoGraph, IoKind, IoVerdict, IoWire } from './types';

export const cardOf = (g: IoGraph, id: string): IoCardView | undefined => g.cards.find(c => c.id === id);

/**
 * R8: a host actually receiving a channel (≥1 incoming wire) cannot forward
 * it. A bare receiver seat with no wires is a standing config and may be
 * re-plugged. Out-jack drags on a truly receiving card are blocked at
 * pointerdown (the caller shakes and flashes the hint).
 */
export function canStartOut(g: IoGraph, device: string, kind: IoKind): boolean {
  const c = cardOf(g, device);
  if (!c || c.offline) return false;
  return !g.wires.some(w => w.kind === kind && w.sink === device);
}

/**
 * F3: an input with exactly one wire can be pulled (the wire is re-anchored at
 * its source's out jack); zero or several wires do not respond.
 */
export function pullableWire(g: IoGraph, device: string, kind: IoKind): IoWire | null {
  const wires = g.wires.filter(w => w.kind === kind && w.sink === device);
  return wires.length === 1 ? wires[0] : null;
}

/** The wires an out-side drag visually detaches while pending (audio keeps one wire per output; mic fans out and keeps its branches). */
export function hiddenWhileDragging(g: IoGraph, drag: IoDrag): string[] {
  if (drag.pulledSink) return [`${drag.kind}:${drag.source}->${drag.pulledSink}`];
  if (drag.kind !== 'audio') return [];
  return g.wires.filter(w => w.kind === 'audio' && w.source === drag.source).map(w => w.id);
}

/** Drop verdict for an input jack (R1–R4, R8); self and wrong-kind jacks are filtered by the caller before this runs. */
export function verdictFor(g: IoGraph, drag: IoDrag, target: string): IoVerdict {
  const c = cardOf(g, target);
  if (!c || c.offline || target === drag.source) return 'no';
  if (drag.kind === 'audio') {
    if (c.audioSource) return 'relay';
    return c.audioExit || c.canMakeExit ? 'ok' : 'no';
  }
  if (c.micSource) return 'relay';
  const s = cardOf(g, drag.source);
  if (!s || (!s.micSource && (!s.hasMic || !s.micPermission))) return 'no';
  return c.hasMic && c.micVirtualReady ? 'ok' : 'no';
}

/**
 * Commands for a drop on an ok input. Audio keeps a single exit seat: the
 * target claims it and every source follows, so a transfer only needs the new
 * exit (plus forwarding when the dragged device was idle). Mic keeps one
 * source with fan-out: dragging from an idle out moves the seat, dragging
 * from the source's out adds a branch, and a pulled receiver stops receiving.
 */
export function planDrop(g: IoGraph, drag: IoDrag, target: string): IoCommand[] {
  if (verdictFor(g, drag, target) !== 'ok') return [];
  const t = cardOf(g, target);
  const s = cardOf(g, drag.source);
  if (!t || !s) return [];
  if (drag.kind === 'audio') {
    const cmds: IoCommand[] = [];
    if (!t.audioExit) cmds.push({ type: 'speaker-mode', device: target, mode: 'exit' });
    if (!s.audioSource) cmds.push({ type: 'speaker-mode', device: drag.source, mode: 'forwarding' });
    return cmds;
  }
  const cmds: IoCommand[] = [];
  if (!s.micSource) cmds.push({ type: 'mic-mode', device: drag.source, mode: 'source' });
  if (!t.micReceiver) cmds.push({ type: 'mic-mode', device: target, mode: 'receiver' });
  // 离线端收不到命令：座位留给回归决议覆盖，不向它发 local。
  if (drag.pulledSink && drag.pulledSink !== target && !cardOf(g, drag.pulledSink)?.offline) {
    cmds.push({ type: 'mic-mode', device: drag.pulledSink, mode: 'local' });
  }
  return cmds;
}

/** Cutting a wire ends the forwarding/receiving side; the exit and mic-source seats stay (no hidden auto-clear). */
export function planCut(g: IoGraph, wire: IoWire): IoCommand[] {
  if (wire.kind === 'audio') {
    return cardOf(g, wire.source)?.offline ? [] : [{ type: 'speaker-mode', device: wire.source, mode: 'unused' }];
  }
  return cardOf(g, wire.sink)?.offline ? [] : [{ type: 'mic-mode', device: wire.sink, mode: 'local' }];
}

/** One command per wire; audio sources and mic receivers each hold exactly one wire, so no dedupe is needed. */
export function planDisconnectAll(g: IoGraph): IoCommand[] {
  return g.wires.flatMap((w) => planCut(g, w));
}

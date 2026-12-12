import { wirePath, type Pt } from './geometry';
import type { IoKind, IoWire } from './types';

export interface PendingWire {
  kind: IoKind;
  from: Pt;
  to: Pt;
}

export function IoWires({ wires, centerOf, pending, selectedId, onSelect }: {
  wires: IoWire[];
  centerOf: (device: string, kind: IoKind, dir: 'in' | 'out') => Pt | null;
  pending: PendingWire | null;
  selectedId: string | null;
  onSelect: (id: string) => void;
}) {
  return (
    <svg className="ioc__wires" aria-hidden>
      <defs>
        <marker id="ioc-arrow-audio" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto"><path d="M0 0L10 5L0 10z" style={{ fill: 'var(--ok-accent)' }}/></marker>
        <marker id="ioc-arrow-mic" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto"><path d="M0 0L10 5L0 10z" style={{ fill: 'var(--ok-info)' }}/></marker>
      </defs>
      {wires.map((w) => {
        const s = centerOf(w.source, w.kind, 'out');
        const t = centerOf(w.sink, w.kind, 'in');
        if (!s || !t) return null;
        const d = wirePath(s, t);
        return (
          <g key={w.id}>
            <path className="ioc__wire-hit" d={d} onClick={() => onSelect(w.id)}/>
            <path className="ioc__wire" data-kind={w.kind} data-offline={w.offline || undefined} data-selected={w.id === selectedId || undefined} d={d} markerEnd={`url(#ioc-arrow-${w.kind})`}/>
            <path className="ioc__wire-flow" data-kind={w.kind} data-offline={w.offline || undefined} d={d}/>
          </g>
        );
      })}
      {pending && <path className="ioc__wire ioc__wire--pending" d={wirePath(pending.from, pending.to)}/>}
    </svg>
  );
}

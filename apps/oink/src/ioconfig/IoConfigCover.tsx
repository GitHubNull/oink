import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { Button, Icon, Tooltip } from 'oink-ui';
import { tr } from '../i18n';
import type { Device } from '../devices/types';
import { CARD_W, PAD_X, PAD_Y, wireMid, type Pt } from './geometry';
import { buildIoGraph } from './model';
import { hiddenWhileDragging, planCut, planDisconnectAll, verdictFor } from './rules';
import { cardPosition, ensurePositions, setCardPosition } from './session';
import { IoCard } from './IoCard';
import { IoWires, type PendingWire } from './IoWires';
import { useCardDrag } from './useCardDrag';
import { useWireDrag } from './useWireDrag';
import type { IoCommand, IoDir, IoKind } from './types';
import type { IoVolumeAction } from './PortRow';
import './ioconfig.css';

export interface IoConfigCoverProps {
  devices: Device[];
  platform: string;
  onSpeakerMode: (id: string, mode: 'unused' | 'forwarding' | 'exit') => void;
  onSpeakerVolume: (id: string, action: IoVolumeAction) => void;
  onMic: (id: string, action: IoVolumeAction | 'shared' | 'local' | 'receive') => void;
  onClose: () => void;
}

const kindName = (kind: IoKind) => (kind === 'audio' ? tr('音频') : tr('麦克风'));

/** Layout coordinates via the offset chain: immune to the cover's entrance fade and to stage scroll. */
function offsetLeftTop(el: HTMLElement, root: HTMLElement): Pt {
  let x = 0, y = 0, n: HTMLElement | null = el;
  while (n && n !== root) { x += n.offsetLeft; y += n.offsetTop; n = n.offsetParent as HTMLElement | null; }
  return { x, y };
}

export function IoConfigCover({ devices, platform, onSpeakerMode, onSpeakerVolume, onMic, onClose }: IoConfigCoverProps) {
  const graph = buildIoGraph(devices);
  const ids = graph.cards.map((c) => c.id);
  const [positions, setPositions] = useState<Record<string, Pt>>(() => {
    ensurePositions(ids);
    return Object.fromEntries(ids.map((id) => [id, cardPosition(id)]));
  });
  const idsKey = ids.join('|');
  useEffect(() => {
    ensurePositions(ids);
    setPositions((prev) => {
      const next = { ...prev };
      for (const id of ids) if (!next[id]) next[id] = cardPosition(id);
      return next;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [idsKey]);

  const [gridOn, setGridOn] = useState(true);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const hintTimer = useRef(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const cardEls = useRef(new Map<string, HTMLElement>());

  // Row offsets are uniform across cards; measure them once per layout from the first card.
  const [metrics, setMetrics] = useState<{ cardH: number; rowY: Record<string, number> }>({ cardH: 150, rowY: {} });
  useLayoutEffect(() => {
    const content = contentRef.current;
    const first = content?.querySelector<HTMLElement>('.ioc__card');
    if (!content || !first) return;
    const top = offsetLeftTop(first, content).y;
    const rowY: Record<string, number> = {};
    for (const [kind, dir] of [['audio', 'in'], ['audio', 'out'], ['mic', 'in'], ['mic', 'out']] as const) {
      const jack = first.querySelector<HTMLElement>(`.ioc__port[data-kind="${kind}"][data-dir="${dir}"] .ioc__jack`);
      if (!jack) continue;
      const at = offsetLeftTop(jack, content);
      rowY[`${kind}:${dir}`] = at.y + jack.offsetHeight / 2 - top;
    }
    const cardH = first.offsetHeight;
    setMetrics((prev) => {
      const keys = Object.keys(rowY);
      const same = prev.cardH === cardH && keys.length === Object.keys(prev.rowY).length && keys.every((k) => prev.rowY[k] === rowY[k]);
      return same ? prev : { cardH, rowY };
    });
  });

  const centerOf = (device: string, kind: IoKind, dir: IoDir): Pt | null => {
    const p = positions[device];
    const rowY = metrics.rowY[`${kind}:${dir}`];
    if (!p || rowY === undefined) return null;
    return { x: p.x + PAD_X + (dir === 'out' ? CARD_W : 0), y: p.y + PAD_Y + rowY };
  };
  const toContent = (clientX: number, clientY: number): Pt => {
    const r = contentRef.current?.getBoundingClientRect();
    return r ? { x: clientX - r.left, y: clientY - r.top } : { x: clientX, y: clientY };
  };

  const run = (cmds: IoCommand[]) => {
    for (const c of cmds) {
      if (c.type === 'speaker-mode') onSpeakerMode(c.device, c.mode);
      else onMic(c.device, c.mode === 'source' ? 'shared' : c.mode === 'receiver' ? 'receive' : 'local');
    }
  };
  const onVolume = (device: string, kind: IoKind, action: IoVolumeAction) => {
    if (kind === 'audio') onSpeakerVolume(device, action);
    else onMic(device, action);
  };

  const flashHint = (text: string) => {
    setHint(text);
    window.clearTimeout(hintTimer.current);
    hintTimer.current = window.setTimeout(() => setHint(null), 1600);
  };
  useEffect(() => () => window.clearTimeout(hintTimer.current), []);
  const shake = (device: string) => {
    const el = cardEls.current.get(device);
    if (!el || typeof el.animate !== 'function' || window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    el.animate(
      { transform: ['translateX(0)', 'translateX(-7px)', 'translateX(6px)', 'translateX(-4px)', 'translateX(2px)', 'translateX(0)'] },
      { duration: 520, easing: 'cubic-bezier(.22, 1, .36, 1)' },
    );
  };

  const wireDrag = useWireDrag({
    graph, toContent, centerOf, commit: run,
    blocked: (device, kind) => { shake(device); flashHint(tr('正在接收{0}的主机不能再转发', kindName(kind))); },
    relayed: (device, kind) => { shake(device); flashHint(tr('正在转发{0}的主机不能再接收', kindName(kind))); },
  });
  const pending = wireDrag.pending;

  const cardDrag = useCardDrag({
    positions, cardHeight: metrics.cardH, gridOn,
    othersOf: (id) => graph.cards.filter((c) => c.id !== id).map((c) => ({ x: positions[c.id]?.x ?? 0, y: positions[c.id]?.y ?? 0, w: CARD_W, h: metrics.cardH })),
    move: (id, x, y) => {
      setCardPosition(id, x, y);
      setPositions((prev) => ({ ...prev, [id]: { x, y } }));
    },
  });

  useEffect(() => { rootRef.current?.focus(); }, []);
  useEffect(() => {
    if (selectedId && !graph.wires.some((w) => w.id === selectedId)) setSelectedId(null);
  }, [graph.wires, selectedId]);

  const hiddenIds = pending ? hiddenWhileDragging(graph, pending.drag) : [];
  const visibleWires = graph.wires.filter((w) => !hiddenIds.includes(w.id));
  const pendingWire: PendingWire | null = pending ? (() => {
    const from = centerOf(pending.drag.source, pending.drag.kind, 'out');
    return from ? { kind: pending.drag.kind, from, to: pending.at } : null;
  })() : null;

  const selectedWire = selectedId ? graph.wires.find((w) => w.id === selectedId) : null;
  const cutPos = selectedWire ? (() => {
    const s = centerOf(selectedWire.source, selectedWire.kind, 'out');
    const t = centerOf(selectedWire.sink, selectedWire.kind, 'in');
    return s && t ? wireMid(s, t) : null;
  })() : null;
  const cutSelected = () => {
    if (!selectedWire) return;
    const cmds = planCut(graph, selectedWire);
    if (cmds.length === 0) {
      flashHint(tr('对端设备离线，等它上线后才能解除这条连线'));
      return;
    }
    setSelectedId(null);
    run(cmds);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      if (pending) wireDrag.cancel();
      else if (selectedId) setSelectedId(null);
      else onClose();
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && selectedId) {
      e.preventDefault();
      cutSelected();
    }
  };

  const size = useMemo(() => {
    let w = 0, h = 0;
    for (const c of graph.cards) {
      const p = positions[c.id];
      if (!p) continue;
      w = Math.max(w, p.x + CARD_W + PAD_X);
      h = Math.max(h, p.y + metrics.cardH + PAD_Y);
    }
    return { w: w + PAD_X, h: h + PAD_Y };
  }, [graph.cards, positions, metrics.cardH]);

  const dropMarkFor = (device: string, kind: IoKind, dir: IoDir): 'ok' | 'relay' | 'no' | undefined => {
    if (!pending) return undefined;
    if (dir === 'out' || kind !== pending.drag.kind || device === pending.drag.source) return 'no';
    return verdictFor(graph, pending.drag, device);
  };

  return (
    <div ref={rootRef} className="ioc-cover" data-platform={platform} role="dialog" aria-label={tr('接口连线')} tabIndex={-1} onKeyDown={onKeyDown}>
      <div className="ioc__bar">
        <span className="ioc__title">{tr('接口连线')}</span>
        <Button variant="soft" size="sm" className="ioc__gridbtn" aria-pressed={gridOn} onClick={() => setGridOn((v) => !v)} leading={<Icon name="grid"/>}>
          {tr('网格')}
        </Button>
        <Tooltip interactive={false} content={tr('断开全部连线')}>
          <Button variant="ghost" size="sm" iconOnly aria-label={tr('断开全部连线')} disabled={graph.wires.length === 0}
            onClick={() => { setSelectedId(null); run(planDisconnectAll(graph)); }}>
            <Icon name="trash"/>
          </Button>
        </Tooltip>
        <Button variant="ghost" size="sm" iconOnly aria-label={tr('关闭')} onClick={onClose}>
          <Icon name="close"/>
        </Button>
      </div>
      <p className="ioc__hint" aria-live="polite" data-tone={hint ? 'bad' : undefined}>
        {hint ?? tr('从输出端口拖线到另一台设备的输入端口 · 拖动卡片标题栏调整位置')}
      </p>
      <div className="ioc__stage" onClick={(e) => { if (!(e.target as HTMLElement).closest('.ioc__card, .ioc__cut, .ioc__wire-hit')) setSelectedId(null); }}>
        <div ref={contentRef} className="ioc__cards" data-grid={gridOn || undefined} style={{ width: size.w, height: size.h }}>
          {graph.cards.map((card) => (
            <IoCard key={card.id} card={card} x={positions[card.id]?.x ?? 0} y={positions[card.id]?.y ?? 0}
              dragging={cardDrag.draggingId === card.id}
              dropMarkFor={(kind, dir) => dropMarkFor(card.id, kind, dir)}
              onJackDown={wireDrag.onJackDown} onVolume={onVolume} onHeadDown={cardDrag.onHeadDown}
              cardRef={(el) => { if (el) cardEls.current.set(card.id, el); else cardEls.current.delete(card.id); }}/>
          ))}
          <IoWires wires={visibleWires} centerOf={centerOf} pending={pendingWire} selectedId={selectedId} onSelect={setSelectedId}/>
          {cutPos && (
            <button type="button" className="ioc__cut ok-focusable" style={{ left: cutPos.x, top: cutPos.y }}
              aria-label={tr('断开连线')} title={tr('断开连线')} onClick={cutSelected}>
              <Icon name="close"/>
            </button>
          )}
          <div className="ioc__guide" data-dir="v" hidden={!cardDrag.guideV}
            style={cardDrag.guideV ? { left: cardDrag.guideV.at + PAD_X, top: cardDrag.guideV.from + PAD_Y, height: cardDrag.guideV.to - cardDrag.guideV.from } : undefined}/>
          <div className="ioc__guide" data-dir="h" hidden={!cardDrag.guideH}
            style={cardDrag.guideH ? { top: cardDrag.guideH.at + PAD_Y, left: cardDrag.guideH.from + PAD_X, width: cardDrag.guideH.to - cardDrag.guideH.from } : undefined}/>
        </div>
      </div>
    </div>
  );
}

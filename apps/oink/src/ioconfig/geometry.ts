export const CARD_W = 300;
export const GAP = 60;
/** Content padding: horizontal room for wires looping back, vertical room for cable sag. */
export const PAD_X = 168;
export const PAD_Y = 48;
export const GRID = 24;
export const SNAP_T = 6;
export const HIT_R = 24;
/** Wire ends stop this far along the target tangent so the arrow rests on the jack edge. */
export const JACK_TRIM = 10;

export interface Pt { x: number; y: number; }
export interface Rect { x: number; y: number; w: number; h: number; }
export interface Guide { at: number; from: number; to: number; }
export interface SnapResult { x: number; y: number; guideV: Guide | null; guideH: Guide | null; }

/** Cubic Bézier with horizontal tangents plus gravity sag, as in the simulator. */
export function wireGeo(s: Pt, t: Pt): { c1: Pt; c2: Pt } {
  const dx = Math.abs(t.x - s.x);
  const c = Math.min(160, Math.max(40, dx * 0.5));
  const sag = Math.min(48, Math.max(10, (dx + Math.abs(t.y - s.y)) * 0.12));
  return { c1: { x: s.x + c, y: s.y + sag }, c2: { x: t.x - c, y: t.y + sag } };
}

export function wirePath(s: Pt, t: Pt): string {
  const { c1, c2 } = wireGeo(s, t);
  const vx = t.x - c2.x, vy = t.y - c2.y;
  const len = Math.hypot(vx, vy) || 1;
  const e = { x: t.x - vx / len * JACK_TRIM, y: t.y - vy / len * JACK_TRIM };
  const f = (n: number) => n.toFixed(1);
  return `M${f(s.x)} ${f(s.y)}C${f(c1.x)} ${f(c1.y)} ${f(c2.x)} ${f(c2.y)} ${f(e.x)} ${f(e.y)}`;
}

/** B(0.5) of the Bézier; the cut button floats here. */
export function wireMid(s: Pt, t: Pt): Pt {
  const { c1, c2 } = wireGeo(s, t);
  return { x: (s.x + 3 * c1.x + 3 * c2.x + t.x) / 8, y: (s.y + 3 * c1.y + 3 * c2.y + t.y) / 8 };
}

/** Edge/centre alignment against other cards (SNAP_T) beats the 24px grid; each axis snaps independently. */
export function snapCard(x: number, y: number, w: number, h: number, others: Rect[], gridOn: boolean): SnapResult {
  let guideV: Guide | null = null, guideH: Guide | null = null;
  let sx: number | null = null, sy: number | null = null, bx = SNAP_T + 1, by = SNAP_T + 1;
  for (const o of others) {
    for (const [mine, theirs] of [[x, o.x], [x, o.x + o.w], [x + w / 2, o.x + o.w / 2], [x + w, o.x], [x + w, o.x + o.w]] as const) {
      const d = theirs - mine;
      if (Math.abs(d) <= SNAP_T && Math.abs(d) < bx) {
        bx = Math.abs(d); sx = x + d;
        guideV = { at: theirs, from: Math.min(y, o.y), to: Math.max(y + h, o.y + o.h) };
      }
    }
    for (const [mine, theirs] of [[y, o.y], [y, o.y + o.h], [y + h / 2, o.y + o.h / 2], [y + h, o.y], [y + h, o.y + o.h]] as const) {
      const d = theirs - mine;
      if (Math.abs(d) <= SNAP_T && Math.abs(d) < by) {
        by = Math.abs(d); sy = y + d;
        guideH = { at: theirs, from: Math.min(x, o.x), to: Math.max(x + w, o.x + o.w) };
      }
    }
  }
  if (sx === null && gridOn) sx = Math.round(x / GRID) * GRID;
  if (sy === null && gridOn) sy = Math.round(y / GRID) * GRID;
  return { x: sx ?? x, y: sy ?? y, guideV, guideH };
}

/** Closest candidate within radius (pointer → jack hit-testing). */
export function nearest<T>(x: number, y: number, candidates: { item: T; x: number; y: number }[], radius = HIT_R): T | null {
  let best: T | null = null, bestD = radius;
  for (const c of candidates) {
    const d = Math.hypot(x - c.x, y - c.y);
    if (d < bestD) { bestD = d; best = c.item; }
  }
  return best;
}

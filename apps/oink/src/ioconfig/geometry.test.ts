import { describe, expect, it } from 'vitest';
import { GRID, JACK_TRIM, nearest, snapCard, wireGeo, wireMid, wirePath } from './geometry';

describe('wire geometry', () => {
  it('draws a horizontal-tangent cubic and trims the end along the tangent', () => {
    const d = wirePath({ x: 0, y: 0 }, { x: 400, y: 0 });
    expect(d.startsWith('M0.0 0.0C')).toBe(true);
    const m = d.match(/(-?[\d.]+) (-?[\d.]+)$/);
    const e = { x: Number(m![1]), y: Number(m![2]) };
    // The end stops JACK_TRIM short of the jack centre, on the c2→target line.
    expect(Math.hypot(400 - e.x, 0 - e.y)).toBeCloseTo(JACK_TRIM, 1);
    const { c2 } = wireGeo({ x: 0, y: 0 }, { x: 400, y: 0 });
    const vx = 400 - c2.x, vy = 0 - c2.y, len = Math.hypot(vx, vy);
    expect(Math.abs(e.x - (400 - vx / len * JACK_TRIM))).toBeLessThanOrEqual(0.051);
    expect(Math.abs(e.y - (0 - vy / len * JACK_TRIM))).toBeLessThanOrEqual(0.051);
  });

  it('clamps control distance and sag', () => {
    const near = wireGeo({ x: 0, y: 0 }, { x: 10, y: 0 });
    expect(near.c1.x).toBe(40);
    expect(near.c1.y).toBe(10);
    const far = wireGeo({ x: 0, y: 0 }, { x: 2000, y: 500 });
    expect(far.c1.x).toBe(160);
    expect(far.c1.y).toBe(48);
  });

  it('sags with distance and vertical gap', () => {
    const flat = wireGeo({ x: 0, y: 0 }, { x: 100, y: 0 });
    const drop = wireGeo({ x: 0, y: 0 }, { x: 100, y: 200 });
    expect(drop.c1.y).toBeGreaterThan(flat.c1.y);
    expect(drop.c1.y).toBeLessThanOrEqual(48);
  });

  it('puts the midpoint on the Bézier at t=0.5', () => {
    const s = { x: 0, y: 0 }, t = { x: 200, y: 100 };
    const { c1, c2 } = wireGeo(s, t);
    const m = wireMid(s, t);
    expect(m.x).toBeCloseTo((s.x + 3 * c1.x + 3 * c2.x + t.x) / 8);
    expect(m.y).toBeCloseTo((s.y + 3 * c1.y + 3 * c2.y + t.y) / 8);
  });
});

describe('snapCard', () => {
  const other = { x: 360, y: 0, w: 300, h: 160 };

  it('snaps edge-to-edge and centre-to-centre within 6px and spans the guide over both cards', () => {
    const left = snapCard(363, 40, 300, 160, [other], false);
    expect(left.x).toBe(360);
    expect(left.guideV).toEqual({ at: 360, from: 0, to: 200 });
    const rightToLeft = snapCard(57, 40, 300, 160, [other], false); // my right edge to their left edge
    expect(rightToLeft.x).toBe(60);
    expect(rightToLeft.guideV?.at).toBe(360);
    const centres = snapCard(513, 40, 300, 160, [{ ...other, x: 510 }], false); // edges tie with centres; first candidate wins
    expect(centres.x).toBe(510);
    expect(centres.guideV?.at).toBe(510);
  });

  it('prefers alignment over the grid, and falls back to the grid only when nothing aligns', () => {
    const offGrid = snapCard(363, 30, 300, 160, [{ ...other, x: 362 }], true);
    expect(offGrid.x).toBe(362); // 24px grid would give 360
    expect(offGrid.y).toBe(24); // no horizontal alignment → grid
    const free = snapCard(13, 30, 300, 160, [other], true);
    expect(free).toMatchObject({ x: 24, y: 24 });
    expect(free.guideV).toBeNull();
    const loose = snapCard(13, 30, 300, 160, [other], false);
    expect(loose).toMatchObject({ x: 13, y: 30 });
  });

  it('ignores candidates beyond the threshold', () => {
    const r = snapCard(340, 0, 300, 160, [other], false);
    expect(r.x).toBe(340);
    expect(r.guideV).toBeNull();
  });

  it('snaps the y axis independently with a horizontal guide', () => {
    const r = snapCard(0, 4, 300, 160, [other], false);
    expect(r.y).toBe(0);
    expect(r.guideH).toEqual({ at: 0, from: 0, to: 660 });
    expect(r.guideV).toBeNull();
  });
});

describe('nearest', () => {
  it('picks the closest candidate within the hit radius', () => {
    const items = [{ item: 'a', x: 0, y: 0 }, { item: 'b', x: 10, y: 0 }];
    expect(nearest(8, 0, items)).toBe('b');
    expect(nearest(100, 0, items)).toBeNull();
    expect(nearest(0, 0, [])).toBeNull();
  });
});

describe('constants', () => {
  it('keeps the grid a divisor of the default pitch so snapped cards sit on grid lines', () => {
    expect((300 + 60) % GRID).toBe(0);
  });
});

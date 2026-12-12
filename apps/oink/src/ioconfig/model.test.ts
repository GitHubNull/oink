import { describe, expect, it } from 'vitest';
import { device, exitDevice, micReceiverDevice, micSourceDevice, sourceDevice } from './fixtures';
import { buildIoGraph } from './model';

describe('buildIoGraph', () => {
  it('filters offline and unknown-status hosts but keeps the local one', () => {
    const g = buildIoGraph([
      device({ id: 'self', group: 'self' }),
      device({ id: 'off', group: 'offline' }),
      device({ id: 'blank', unknown: true }),
    ]);
    expect(g.cards.map(c => c.id)).toEqual(['self']);
    expect(g.cards[0].self).toBe(true);
  });

  it('wires every audio source to the single exit (star)', () => {
    const g = buildIoGraph([exitDevice('spk'), sourceDevice('a'), sourceDevice('b'), device({ id: 'idle' })]);
    expect(g.wires).toEqual([
      { id: 'audio:a->spk', kind: 'audio', source: 'a', sink: 'spk' },
      { id: 'audio:b->spk', kind: 'audio', source: 'b', sink: 'spk' },
    ]);
  });

  it('keeps the exit seat lit with zero sources and no wires', () => {
    const g = buildIoGraph([exitDevice('spk'), device({ id: 'idle' })]);
    expect(g.wires).toEqual([]);
    expect(g.cards[0].audioIn.lit).toBe(true);
    expect(g.cards[0].audioIn.control).toMatchObject({ max: 100, volume: 42, canEdit: true });
  });

  it('fans one microphone source out to every receiver', () => {
    const g = buildIoGraph([micSourceDevice('src'), micReceiverDevice('r1'), micReceiverDevice('r2'), device({ id: 'idle' })]);
    expect(g.wires).toEqual([
      { id: 'mic:src->r1', kind: 'mic', source: 'src', sink: 'r1' },
      { id: 'mic:src->r2', kind: 'mic', source: 'src', sink: 'r2' },
    ]);
    expect(g.cards[0].micOut).toMatchObject({ lit: true, control: { max: 200, volume: 80, canEdit: true } });
    expect(g.cards[1].micIn.lit).toBe(true);
  });

  it('keeps the mic source seat lit with zero receivers', () => {
    const g = buildIoGraph([micSourceDevice('src')]);
    expect(g.wires).toEqual([]);
    expect(g.cards[0].micOut.lit).toBe(true);
  });

  it('derives roles from the configured mode so a fault icon keeps the seat', () => {
    const g = buildIoGraph([
      device({ id: 'spk', speaker: { mode: 'fault', configuredMode: 'receiver', volume: 0, volumeKnown: false, mutedKnown: false, muted: false, canSetVolume: false, canMakeExit: false } }),
      device({ id: 'src', speaker: { mode: 'fault', configuredMode: 'source', volume: 0, volumeKnown: false, mutedKnown: false, muted: false, canSetVolume: false, canMakeExit: false } }),
    ]);
    expect(g.wires).toEqual([{ id: 'audio:src->spk', kind: 'audio', source: 'src', sink: 'spk' }]);
    expect(g.cards[1].audioOut.control).toMatchObject({ canEdit: false });
  });

  it('gives non-seat ports a disabled zero control and mic-in no control at all', () => {
    const g = buildIoGraph([sourceDevice('a'), device({ id: 'idle' })]);
    const idle = g.cards[1];
    expect(idle.audioOut).toMatchObject({ lit: false, control: { volume: 0, max: 200, canEdit: false } });
    expect(idle.audioIn).toMatchObject({ lit: false, control: { volume: 0, max: 100, canEdit: false } });
    expect(idle.micIn.control).toBeNull();
  });

  it('exposes the drop gates from capabilities', () => {
    const g = buildIoGraph([
      device({ id: 'noexit', speaker: { mode: 'unused', volume: 0, volumeKnown: true, mutedKnown: true, muted: false, canSetVolume: false, canMakeExit: false } }),
      device({ id: 'novirt', microphone: { mode: 'idle', permissionGranted: true, virtualReady: false, volume: 0, muted: false, canSetVolume: false } }),
      device({ id: 'nomike' }),
    ]);
    expect(g.cards[0].canMakeExit).toBe(false);
    expect(g.cards[1]).toMatchObject({ hasMic: true, micVirtualReady: false, micPermission: true });
    expect(g.cards[2].hasMic).toBe(false);
  });

  it('keeps a seated offline member as a ghost card and flags the dangling wire', () => {
    const g = buildIoGraph([
      sourceDevice('a'),
      exitDevice('old', { group: 'offline' }),
      device({ id: 'offidle', group: 'offline' }),
    ]);
    // 无座位的离线成员仍被过滤；持有 exit 座位的离线成员以幽灵卡留下。
    expect(g.cards.map(c => c.id)).toEqual(['a', 'old']);
    expect(g.cards[1]).toMatchObject({ id: 'old', offline: true });
    expect(g.cards[1].audioIn.control?.canEdit).toBe(false);
    expect(g.wires).toEqual([
      { id: 'audio:a->old', kind: 'audio', source: 'a', sink: 'old', offline: true },
    ]);
  });

  it('prefers a live exit claim over a stale offline one', () => {
    const g = buildIoGraph([
      exitDevice('spk'),
      sourceDevice('a'),
      exitDevice('old', { group: 'offline' }),
    ]);
    expect(g.wires).toEqual([{ id: 'audio:a->spk', kind: 'audio', source: 'a', sink: 'spk' }]);
  });

  it('renders an offline source forwarding to a live exit as a ghost wire', () => {
    const g = buildIoGraph([
      exitDevice('spk'),
      sourceDevice('gone', { group: 'offline' }),
    ]);
    expect(g.cards.map(c => c.id)).toEqual(['spk', 'gone']);
    expect(g.wires).toEqual([
      { id: 'audio:gone->spk', kind: 'audio', source: 'gone', sink: 'spk', offline: true },
    ]);
  });
});

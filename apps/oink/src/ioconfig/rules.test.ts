import { describe, expect, it } from 'vitest';
import { device, exitDevice, micReceiverDevice, micSourceDevice, sourceDevice } from './fixtures';
import { buildIoGraph } from './model';
import { canStartOut, hiddenWhileDragging, planCut, planDisconnectAll, planDrop, pullableWire, verdictFor } from './rules';
import type { IoDrag } from './types';

const audioDrag = (source: string, pulledSink: string | null = null): IoDrag => ({ kind: 'audio', source, pulledSink });
const micDrag = (source: string, pulledSink: string | null = null): IoDrag => ({ kind: 'mic', source, pulledSink });

describe('canStartOut (R8: a receiver cannot forward)', () => {
  it('blocks the audio exit and mic receivers, allows idle and source outs', () => {
    const g = buildIoGraph([exitDevice('spk'), sourceDevice('src'), micSourceDevice('mic'), micReceiverDevice('mr'), device({ id: 'idle' })]);
    expect(canStartOut(g, 'spk', 'audio')).toBe(false);
    expect(canStartOut(g, 'mr', 'mic')).toBe(false);
    expect(canStartOut(g, 'src', 'audio')).toBe(true);
    expect(canStartOut(g, 'mic', 'mic')).toBe(true);
    expect(canStartOut(g, 'idle', 'audio')).toBe(true);
    expect(canStartOut(g, 'idle', 'mic')).toBe(true);
    expect(canStartOut(g, 'ghost', 'audio')).toBe(false);
  });

  it('allows out-drags from a bare receiver seat with no incoming wires', () => {
    const audioOnly = buildIoGraph([exitDevice('spk'), device({ id: 'idle' })]);
    expect(audioOnly.wires).toEqual([]);
    expect(canStartOut(audioOnly, 'spk', 'audio')).toBe(true);
    const micOnly = buildIoGraph([micReceiverDevice('mr'), device({ id: 'idle' })]);
    expect(micOnly.wires).toEqual([]);
    expect(canStartOut(micOnly, 'mr', 'mic')).toBe(true);
  });

  it('blocks out-drags on offline ghost cards', () => {
    const g = buildIoGraph([sourceDevice('gone', { group: 'offline' }), device({ id: 'idle' })]);
    expect(canStartOut(g, 'gone', 'audio')).toBe(false);
    expect(canStartOut(g, 'idle', 'audio')).toBe(true);
  });
});

describe('pullableWire (F3: one wire pulls, several do not respond)', () => {
  it('returns the only wire into an input, null for zero or several', () => {
    const one = buildIoGraph([exitDevice('spk'), sourceDevice('src'), micSourceDevice('mic'), micReceiverDevice('mr')]);
    expect(pullableWire(one, 'spk', 'audio')).toEqual({ id: 'audio:src->spk', kind: 'audio', source: 'src', sink: 'spk' });
    expect(pullableWire(one, 'mr', 'mic')).toEqual({ id: 'mic:mic->mr', kind: 'mic', source: 'mic', sink: 'mr' });
    expect(pullableWire(one, 'src', 'audio')).toBeNull();
    const many = buildIoGraph([exitDevice('spk'), sourceDevice('a'), sourceDevice('b')]);
    expect(pullableWire(many, 'spk', 'audio')).toBeNull();
  });
});

describe('hiddenWhileDragging', () => {
  it('hides the dragged audio output wire but keeps mic branches', () => {
    const g = buildIoGraph([exitDevice('spk'), sourceDevice('src'), micSourceDevice('mic'), micReceiverDevice('mr')]);
    expect(hiddenWhileDragging(g, audioDrag('src'))).toEqual(['audio:src->spk']);
    expect(hiddenWhileDragging(g, micDrag('mic'))).toEqual([]);
    expect(hiddenWhileDragging(g, micDrag('mic', 'mr'))).toEqual(['mic:mic->mr']);
    expect(hiddenWhileDragging(g, audioDrag('src', 'spk'))).toEqual(['audio:src->spk']);
  });
});

describe('verdictFor', () => {
  const g = buildIoGraph([
    exitDevice('spk'), sourceDevice('src'), device({ id: 'idle' }),
    device({ id: 'noexit', speaker: { mode: 'unused', volume: 0, volumeKnown: true, mutedKnown: true, muted: false, canSetVolume: false, canMakeExit: false } }),
    micSourceDevice('mic'), micReceiverDevice('mr'),
    device({ id: 'midle', microphone: { mode: 'idle', permissionGranted: true, virtualReady: true, volume: 0, muted: false, canSetVolume: false } }),
    device({ id: 'noperm', microphone: { mode: 'idle', permissionGranted: false, virtualReady: true, volume: 0, muted: false, canSetVolume: false } }),
    device({ id: 'novirt', microphone: { mode: 'idle', permissionGranted: true, virtualReady: false, volume: 0, muted: false, canSetVolume: false } }),
    device({ id: 'nomike' }),
  ]);

  it('rejects self, wrong availability, and relays for audio', () => {
    expect(verdictFor(g, audioDrag('src'), 'src')).toBe('no');
    expect(verdictFor(g, audioDrag('src'), 'spk')).toBe('ok');
    expect(verdictFor(g, audioDrag('src'), 'idle')).toBe('ok');
    expect(verdictFor(g, audioDrag('idle'), 'spk')).toBe('ok');
    expect(verdictFor(g, audioDrag('idle'), 'noexit')).toBe('no');
    expect(verdictFor(g, audioDrag('idle'), 'src')).toBe('relay');
    expect(verdictFor(g, audioDrag('idle'), 'ghost')).toBe('no');
  });

  it('rejects relays and unready microphones for mic', () => {
    expect(verdictFor(g, micDrag('mic'), 'mr')).toBe('ok');
    expect(verdictFor(g, micDrag('mic'), 'midle')).toBe('ok');
    expect(verdictFor(g, micDrag('midle'), 'mr')).toBe('ok');
    expect(verdictFor(g, micDrag('midle'), 'mic')).toBe('relay');
    expect(verdictFor(g, micDrag('midle'), 'novirt')).toBe('no');
    expect(verdictFor(g, micDrag('midle'), 'nomike')).toBe('no');
    expect(verdictFor(g, micDrag('midle'), 'idle')).toBe('no');
    expect(verdictFor(g, micDrag('noperm'), 'mr')).toBe('no'); // sharing needs mic permission
    expect(verdictFor(g, micDrag('mic'), 'mic')).toBe('no');
  });

  it('rejects offline ghost targets outright instead of a relay verdict', () => {
    const g = buildIoGraph([
      sourceDevice('a'),
      exitDevice('old', { group: 'offline' }),
      device({ id: 'idle' }),
    ]);
    // 幽灵卡的座位仍然点亮，但它不是有效投放目标：判 no 而不是 relay，
    // 因为 relay 提示（正在转发…不能再接收）对一张灰掉的卡没有指导意义。
    const ghost = g.cards.find(c => c.id === 'old')!;
    expect(ghost.offline).toBe(true);
    expect(ghost.audioExit).toBe(true);
    expect(verdictFor(g, audioDrag('a'), 'old')).toBe('no');
    expect(verdictFor(g, audioDrag('idle'), 'old')).toBe('no');
  });
});

describe('planDrop', () => {
  const g = buildIoGraph([exitDevice('spk'), sourceDevice('src'), device({ id: 'idle' }), device({ id: 'free' }), micSourceDevice('mic'), micReceiverDevice('mr'), device({ id: 'midle', microphone: { mode: 'idle', permissionGranted: true, virtualReady: true, volume: 0, muted: false, canSetVolume: false } })]);

  it('claims the exit before enabling forwarding (no routing gap)', () => {
    expect(planDrop(g, audioDrag('idle'), 'free')).toEqual([
      { type: 'speaker-mode', device: 'free', mode: 'exit' },
      { type: 'speaker-mode', device: 'idle', mode: 'forwarding' },
    ]);
  });

  it('migrates the exit without touching sources, and re-plugging the current exit is a no-op', () => {
    expect(planDrop(g, audioDrag('src'), 'free')).toEqual([{ type: 'speaker-mode', device: 'free', mode: 'exit' }]);
    expect(planDrop(g, audioDrag('src'), 'spk')).toEqual([]);
    expect(planDrop(g, audioDrag('src', 'spk'), 'spk')).toEqual([]);
    expect(planDrop(g, audioDrag('src', 'spk'), 'free')).toEqual([{ type: 'speaker-mode', device: 'free', mode: 'exit' }]);
  });

  it('moves the mic seat first, then receives, then releases the pulled receiver', () => {
    expect(planDrop(g, micDrag('midle'), 'mr')).toEqual([
      { type: 'mic-mode', device: 'midle', mode: 'source' },
    ]);
    expect(planDrop(g, micDrag('mic'), 'midle')).toEqual([{ type: 'mic-mode', device: 'midle', mode: 'receiver' }]);
    expect(planDrop(g, micDrag('mic', 'mr'), 'midle')).toEqual([
      { type: 'mic-mode', device: 'midle', mode: 'receiver' },
      { type: 'mic-mode', device: 'mr', mode: 'local' },
    ]);
    expect(planDrop(g, micDrag('mic', 'mr'), 'mr')).toEqual([]);
    expect(planDrop(g, micDrag('mic'), 'mr')).toEqual([]);
  });

  it('emits nothing for rejected targets', () => {
    expect(planDrop(g, audioDrag('idle'), 'src')).toEqual([]);
    expect(planDrop(g, micDrag('mic'), 'mic')).toEqual([]);
  });

  it('pulling a mic wire out of a ghost receiver never commands the ghost', () => {
    const ghostGraph = buildIoGraph([
      micSourceDevice('mic'),
      micReceiverDevice('old', { group: 'offline' }),
      device({ id: 'midle', microphone: { mode: 'idle', permissionGranted: true, virtualReady: true, volume: 0, muted: false, canSetVolume: false } }),
    ]);
    expect(ghostGraph.wires).toEqual([
      { id: 'mic:mic->old', kind: 'mic', source: 'mic', sink: 'old', offline: true },
    ]);
    expect(planDrop(ghostGraph, micDrag('mic', 'old'), 'midle')).toEqual([
      { type: 'mic-mode', device: 'midle', mode: 'receiver' },
    ]);
  });
});

describe('planCut / planDisconnectAll', () => {
  it('stops the forwarding/receiving side and keeps the seats', () => {
    const g = buildIoGraph([exitDevice('spk'), sourceDevice('a'), micSourceDevice('m'), micReceiverDevice('r')]);
    expect(planCut(g, { id: 'audio:a->spk', kind: 'audio', source: 'a', sink: 'spk' })).toEqual([{ type: 'speaker-mode', device: 'a', mode: 'unused' }]);
    expect(planCut(g, { id: 'mic:m->r', kind: 'mic', source: 'm', sink: 'r' })).toEqual([{ type: 'mic-mode', device: 'r', mode: 'local' }]);
  });

  it('cuts ghost-targeted wires through the live end and yields nothing when only the ghost can act', () => {
    const g = buildIoGraph([
      sourceDevice('a'),
      exitDevice('old', { group: 'offline' }),
      sourceDevice('gone', { group: 'offline', microphone: { mode: 'source', permissionGranted: true, virtualReady: true, volume: 80, muted: false, canSetVolume: true } }),
      micReceiverDevice('r'),
    ]);
    expect(g.wires.map(w => w.id)).toEqual(['audio:a->old', 'audio:gone->old', 'mic:gone->r']);
    // 源在线：剪断命令发给源；源离线：无人能执行。
    expect(planCut(g, g.wires.find(w => w.id === 'audio:a->old')!)).toEqual([{ type: 'speaker-mode', device: 'a', mode: 'unused' }]);
    expect(planCut(g, g.wires.find(w => w.id === 'audio:gone->old')!)).toEqual([]);
    // mic 线的解除命令发给接收端：接收端在线即可剪，接收端离线则空。
    expect(planCut(g, g.wires.find(w => w.id === 'mic:gone->r')!)).toEqual([{ type: 'mic-mode', device: 'r', mode: 'local' }]);
    expect(planDisconnectAll(g)).toEqual([
      { type: 'speaker-mode', device: 'a', mode: 'unused' },
      { type: 'mic-mode', device: 'r', mode: 'local' },
    ]);
  });

  it('disconnects every wire without touching exit or mic-source seats', () => {
    const g = buildIoGraph([exitDevice('spk'), sourceDevice('a'), sourceDevice('b'), micSourceDevice('mic'), micReceiverDevice('r1'), micReceiverDevice('r2')]);
    expect(planDisconnectAll(g)).toEqual([
      { type: 'speaker-mode', device: 'a', mode: 'unused' },
      { type: 'speaker-mode', device: 'b', mode: 'unused' },
      { type: 'mic-mode', device: 'r1', mode: 'local' },
      { type: 'mic-mode', device: 'r2', mode: 'local' },
    ]);
    expect(planDisconnectAll(buildIoGraph([device({ id: 'idle' })]))).toEqual([]);
  });
});

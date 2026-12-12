import type { Device } from '../devices/types';
import type { IoCardView, IoGraph, IoPort, IoVolume, IoWire } from './types';

/**
 * The canvas is a view of the same projection the device menu uses
 * (presentControls), never a parallel model: roles come from the configured
 * mode so a capture/playback fault does not drop a seat, and optimistic
 * intents already show through.
 */
export function buildIoGraph(devices: Device[]): IoGraph {
  const live = devices.filter(d => d.group !== 'offline' && !d.unknown).map(d => cardView(d, false));
  // 离线成员的座位仍然参与判定（relay 拦截看的是座位而不是线）：把它作为幽灵卡
  // 留在画布上，让「转发到离线设备」的悬空连线显形，而不是挡住一条看不见的线。
  const ghosts = devices
    .filter(d => d.group === 'offline' && !d.unknown)
    .map(d => cardView(d, true))
    .filter(c => c.audioExit || c.audioSource || c.micSource || c.micReceiver);
  const cards = [...live, ...ghosts];
  // 座位唯一；在线声明优先于离线残留。
  const exit = cards.find(c => c.audioExit && !c.offline) ?? cards.find(c => c.audioExit) ?? null;
  const micSource = cards.find(c => c.micSource && !c.offline) ?? cards.find(c => c.micSource) ?? null;
  const wires: IoWire[] = [];
  if (exit) for (const c of cards) if (c.audioSource) wires.push({ id: `audio:${c.id}->${exit.id}`, kind: 'audio', source: c.id, sink: exit.id, offline: (c.offline || exit.offline) || undefined });
  if (micSource) for (const c of cards) if (c.micReceiver) wires.push({ id: `mic:${micSource.id}->${c.id}`, kind: 'mic', source: micSource.id, sink: c.id, offline: (micSource.offline || c.offline) || undefined });
  return { cards, wires };
}

function cardView(d: Device, offline: boolean): IoCardView {
  const sp = d.speaker;
  const audioExit = sp.configuredMode === 'receiver' || sp.mode === 'exit';
  const audioSource = sp.configuredMode === 'source' || sp.mode === 'forwarding';
  const mic = d.microphone;
  const micSource = mic?.mode === 'source';
  const micReceiver = mic?.mode === 'receiver';
  const speakerKnown = sp.canSetVolume === true && sp.volumeKnown === true && sp.mutedKnown === true;
  const audio = (active: boolean, max: number): IoVolume => ({
    volume: active ? sp.volume : 0, max, muted: active && sp.muted, canEdit: !offline && active && speakerKnown,
  });
  const micVolume = (active: boolean): IoVolume => ({
    volume: active ? mic?.volume ?? 0 : 0, max: 200, muted: active && !!mic?.muted,
    canEdit: !offline && active && mic?.canSetVolume === true,
  });
  return {
    id: d.id, name: d.name, os: d.os, self: d.group === 'self', offline: offline || undefined,
    audioExit, audioSource, canMakeExit: sp.canMakeExit === true,
    micSource, micReceiver,
    hasMic: !!mic, micPermission: mic?.permissionGranted === true, micVirtualReady: mic?.virtualReady === true,
    audioOut: { lit: audioSource, control: audio(audioSource, 200) },
    audioIn: { lit: audioExit, control: audio(audioExit, 100) },
    micOut: { lit: micSource, control: micVolume(micSource) },
    micIn: { lit: micReceiver, control: null },
  };
}

export const portOf = (card: IoCardView, kind: 'audio' | 'mic', dir: 'in' | 'out'): IoPort =>
  kind === 'audio' ? (dir === 'in' ? card.audioIn : card.audioOut) : (dir === 'in' ? card.micIn : card.micOut);

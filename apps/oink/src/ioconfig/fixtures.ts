import type { Device } from '../devices/types';

export function device(partial: Partial<Device> & { id: string }): Device {
  return {
    name: partial.id, os: 'linux', group: 'online', ip: '', port: 0, latency: null, lastSeen: null,
    cursor: 'local', screen: 'shared', mouse: 'shared', keyboard: 'shared', clipboard: 'shared',
    speaker: { mode: 'unused', volume: 0, volumeKnown: true, mutedKnown: true, muted: false, canSetVolume: false, canMakeExit: true },
    gameMode: null,
    ...partial,
  };
}

export const exitDevice = (id: string, extra: Partial<Device> = {}): Device => device({
  id, speaker: { mode: 'exit', configuredMode: 'receiver', volume: 42, volumeKnown: true, mutedKnown: true, muted: false, canSetVolume: true, canMakeExit: false },
  ...extra,
});
export const sourceDevice = (id: string, extra: Partial<Device> = {}): Device => device({
  id, speaker: { mode: 'forwarding', configuredMode: 'source', volume: 120, volumeKnown: true, mutedKnown: true, muted: false, canSetVolume: true, canMakeExit: false },
  ...extra,
});
export const micSourceDevice = (id: string, extra: Partial<Device> = {}): Device => device({
  id, microphone: { mode: 'source', permissionGranted: true, virtualReady: true, volume: 80, muted: false, canSetVolume: true },
  ...extra,
});
export const micReceiverDevice = (id: string, extra: Partial<Device> = {}): Device => device({
  id, microphone: { mode: 'receiver', permissionGranted: false, virtualReady: true, volume: 0, muted: true, canSetVolume: false },
  ...extra,
});

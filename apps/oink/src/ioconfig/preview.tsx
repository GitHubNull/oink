import { useState } from 'react';
import { OinkProvider, Toaster } from 'oink-ui';
import { setLanguage } from '../i18n';
import type { Device } from '../devices/types';
import { device, exitDevice, micReceiverDevice, micSourceDevice, sourceDevice } from './fixtures';
import { IoConfigCover } from './IoConfigCover';
import { IoConfigEntry } from './IoConfigEntry';
import type { IoVolumeAction } from './PortRow';

// Dev-only preview of the cable-wiring canvas without a backend
// (?fixture=io-config&platform=win&theme=dark&lang=en&motion=reduced).

const initialDevices = (): Device[] => [
  exitDevice('studio', { name: 'Studio Mac', os: 'mac', group: 'self', microphone: micReceiverDevice('x').microphone }),
  sourceDevice('office', { name: 'Office Win', os: 'win', microphone: micSourceDevice('x').microphone }),
  sourceDevice('nas', { name: 'NAS Linux', os: 'linux', speaker: { mode: 'forwarding', configuredMode: 'source', volume: 30, volumeKnown: true, mutedKnown: true, muted: true, canSetVolume: true, canMakeExit: false }, microphone: micReceiverDevice('x').microphone }),
  device({ id: 'idle', name: 'Idle Book', os: 'mac', microphone: { mode: 'idle', permissionGranted: true, virtualReady: true, volume: 60, muted: false, canSetVolume: true } }),
];

function applySpeakerMode(ds: Device[], id: string, mode: 'unused' | 'forwarding' | 'exit'): Device[] {
  return ds.map((d) => {
    if (d.id === id) {
      return { ...d, speaker: { ...d.speaker, mode, configuredMode: mode === 'exit' ? 'receiver' : mode === 'forwarding' ? 'source' : null } };
    }
    // Star topology: a new exit demotes the previous one.
    if (mode === 'exit' && (d.speaker.mode === 'exit' || d.speaker.configuredMode === 'receiver')) {
      return { ...d, speaker: { ...d.speaker, mode: 'unused', configuredMode: null } };
    }
    return d;
  });
}

function applyVolume(ds: Device[], id: string, kind: 'audio' | 'mic', action: IoVolumeAction): Device[] {
  return ds.map((d) => {
    if (d.id !== id) return d;
    if (kind === 'audio') {
      const speaker = { ...d.speaker };
      if (action.type === 'mute') speaker.muted = !speaker.muted;
      else speaker.volume = action.value;
      return { ...d, speaker };
    }
    if (!d.microphone) return d;
    const microphone = { ...d.microphone };
    if (action.type === 'mute') microphone.muted = !microphone.muted;
    else microphone.volume = action.value;
    return { ...d, microphone };
  });
}

function applyMic(ds: Device[], id: string, mode: 'shared' | 'local' | 'receive'): Device[] {
  return ds.map((d) => {
    if (!d.microphone) return d;
    if (d.id === id) {
      return { ...d, microphone: { ...d.microphone, mode: mode === 'shared' ? 'source' : mode === 'receive' ? 'receiver' : 'idle' } };
    }
    // Single source: taking the seat idles the previous sender.
    if (mode === 'shared' && d.microphone.mode === 'source') {
      return { ...d, microphone: { ...d.microphone, mode: 'idle' } };
    }
    return d;
  });
}

export function IoConfigPreview() {
  const q = new URLSearchParams(location.search);
  setLanguage(q.get('lang') ?? 'zh-Hans');
  const platform = q.get('platform') === 'win' ? 'win' : q.get('platform') === 'linux' ? 'linux' : 'mac';
  const theme = q.get('theme') === 'dark' ? 'dark' : 'light';
  const motion = q.get('motion') === 'reduced' ? 'reduced' : 'full';
  const top = platform === 'win' ? 48 : 44;
  const [devices, setDevices] = useState<Device[]>(initialDevices);
  const [open, setOpen] = useState(true);
  return (
    <OinkProvider defaultTheme={theme} defaultMotion={motion}>
      <div style={{ position: 'relative', height: '100vh', overflow: 'hidden', background: 'var(--ok-surface)' }}>
        <div aria-hidden style={{ position: 'absolute', inset: '0 0 auto', height: top, display: 'flex', alignItems: 'center', justifyContent: 'center', font: '600 13px var(--ok-font)', color: 'var(--ok-text-2)', boxShadow: 'inset 0 -1px 0 var(--ok-line)' }}>
          Oink
        </div>
        <div style={{ position: 'absolute', inset: `${top}px 0 0`, display: 'grid', placeItems: 'center', font: '450 13px var(--ok-font)', color: 'var(--ok-text-3)' }}>
          排列画布（预览占位）
          {!open && <IoConfigEntry onOpen={() => setOpen(true)}/>}
        </div>
        {open && (
          <IoConfigCover devices={devices} platform={platform}
            onSpeakerMode={(id, mode) => setDevices((ds) => applySpeakerMode(ds, id, mode))}
            onSpeakerVolume={(id, action) => setDevices((ds) => applyVolume(ds, id, 'audio', action))}
            onMic={(id, action) => setDevices((ds) => (typeof action === 'string' ? applyMic(ds, id, action) : applyVolume(ds, id, 'mic', action)))}
            onClose={() => setOpen(false)}/>
        )}
      </div>
      <Toaster/>
    </OinkProvider>
  );
}

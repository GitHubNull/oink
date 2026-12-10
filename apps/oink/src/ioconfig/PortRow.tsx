import { useState, type PointerEvent } from 'react';
import { Slider, Tooltip } from 'oink-ui';
import { tr } from '../i18n';
import { Badge, Glyph } from '../devices/icons';
import { portOf } from './model';
import type { IoCardView, IoDir, IoKind } from './types';

export type IoVolumeAction =
  | { type: 'volume'; value: number; final?: boolean; dragging?: boolean }
  | { type: 'mute' };

const labelOf = (kind: IoKind, dir: IoDir): string =>
  dir === 'in' ? (kind === 'audio' ? tr('音频输入') : tr('麦克风输入')) : (kind === 'audio' ? tr('音频输出') : tr('麦克风输出'));

function volumeAria(kind: IoKind, dir: IoDir, name: string): string {
  if (kind === 'audio') return dir === 'in' ? tr('{0} 的音频输入音量', name) : tr('{0} 的音频输出音量', name);
  return tr('{0} 的麦克风音量', name);
}

/** Speaker arcs follow the level: 0 when muted/silent, then quarters of the range (PRD F5). */
const arcs = (volume: number, max: number, muted: boolean) =>
  (muted || volume <= 0 ? 0 : Math.min(4, Math.ceil((volume / max) * 4)));

export function PortRow({ card, kind, dir, dropMark, onJackDown, onVolume }: {
  card: IoCardView;
  kind: IoKind;
  dir: IoDir;
  dropMark?: 'ok' | 'relay' | 'no';
  onJackDown: (e: PointerEvent, device: string, kind: IoKind, dir: IoDir) => void;
  onVolume: (device: string, kind: IoKind, action: IoVolumeAction) => void;
}) {
  const port = portOf(card, kind, dir);
  const label = labelOf(kind, dir);
  const control = port.control;
  const [draft, setDraft] = useState<number | null>(null);
  const shown = draft ?? control?.volume ?? 0;
  const muteLabel = control?.muted ? tr('取消静音') : tr('静音');
  return (
    <div className="ioc__port" data-kind={kind} data-dir={dir}>
      <button type="button" className="ioc__jack" data-kind={kind} data-dir={dir}
        aria-label={`${card.name} ${label}`} data-on={port.lit || undefined} data-drop={dropMark}
        onPointerDown={(e) => onJackDown(e, card.id, kind, dir)}/>
      <div className="ioc__port-top">
        {control ? (
          <Tooltip interactive={false} content={muteLabel}>
            <button type="button" className="ioc__mute ok-focusable" data-muted={control.muted || undefined}
              aria-label={muteLabel} aria-pressed={control.muted} disabled={!control.canEdit}
              onClick={() => onVolume(card.id, kind, { type: 'mute' })}>
              {kind === 'audio'
                ? <Glyph name="speaker" waves={arcs(shown, control.max, control.muted)}/>
                : <span className="ioc__mute-glyph"><Glyph name="microphone"/>{control.muted && <Badge name="mute"/>}</span>}
            </button>
          </Tooltip>
        ) : <span className="ioc__mute-slot" aria-hidden/>}
        <span className="ioc__port-label">{label}</span>
        {control
          ? <span className="ioc__pct">{shown}%</span>
          : <span className="ioc__note">{tr('由发送方控制')}</span>}
      </div>
      {control && (
        <Slider className="ioc__slider" value={shown} min={0} max={control.max} step={1} bubble={false}
          disabled={!control.canEdit} aria-label={volumeAria(kind, dir, card.name)} format={(v) => `${v}%`}
          onActiveChange={(active) => { if (!active) setDraft(null); }}
          onChange={(v) => { setDraft(v); onVolume(card.id, kind, { type: 'volume', value: v, dragging: true }); }}
          onChangeEnd={(v) => { onVolume(card.id, kind, { type: 'volume', value: v, final: true }); setDraft(null); }}/>
      )}
    </div>
  );
}

import type { PointerEvent } from 'react';
import { tr } from '../i18n';
import { OsLogo } from '../devices/icons';
import { PAD_X, PAD_Y } from './geometry';
import { PortRow, type IoVolumeAction } from './PortRow';
import type { IoCardView, IoDir, IoKind } from './types';

export function IoCard({ card, x, y, dragging, dropMarkFor, onJackDown, onVolume, onHeadDown, cardRef }: {
  card: IoCardView;
  x: number;
  y: number;
  dragging: boolean;
  dropMarkFor: (kind: IoKind, dir: IoDir) => 'ok' | 'relay' | 'no' | undefined;
  onJackDown: (e: PointerEvent, device: string, kind: IoKind, dir: IoDir) => void;
  onVolume: (device: string, kind: IoKind, action: IoVolumeAction) => void;
  onHeadDown: (e: PointerEvent, device: string) => void;
  cardRef: (el: HTMLElement | null) => void;
}) {
  return (
    <section ref={cardRef} className="ioc__card" data-device-id={card.id} data-dragging={dragging || undefined} data-offline={card.offline || undefined}
      style={{ left: x + PAD_X, top: y + PAD_Y }} aria-label={card.name}>
      <header className="ioc__card-head" title={card.offline ? tr('设备离线') : tr('拖动调整位置')} onPointerDown={card.offline ? undefined : (e) => onHeadDown(e, card.id)}>
        <OsLogo os={card.os}/>
        <span className="ioc__card-name">{card.name}</span>
        {card.offline && <span className="ioc__card-off">{tr('离线')}</span>}
      </header>
      <div className="ioc__cols">
        <div className="ioc__col" data-dir="in">
          <h4 className="ioc__col-head">{tr('接收')}</h4>
          <PortRow card={card} kind="audio" dir="in" dropMark={dropMarkFor('audio', 'in')} onJackDown={onJackDown} onVolume={onVolume}/>
          <PortRow card={card} kind="mic" dir="in" dropMark={dropMarkFor('mic', 'in')} onJackDown={onJackDown} onVolume={onVolume}/>
        </div>
        <div className="ioc__col" data-dir="out">
          <h4 className="ioc__col-head">{tr('转发')}</h4>
          <PortRow card={card} kind="audio" dir="out" dropMark={dropMarkFor('audio', 'out')} onJackDown={onJackDown} onVolume={onVolume}/>
          <PortRow card={card} kind="mic" dir="out" dropMark={dropMarkFor('mic', 'out')} onJackDown={onJackDown} onVolume={onVolume}/>
        </div>
      </div>
    </section>
  );
}

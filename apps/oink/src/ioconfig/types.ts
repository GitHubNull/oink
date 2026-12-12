import type { DeviceOS } from '../devices/types';

export type IoKind = 'audio' | 'mic';
export type IoDir = 'in' | 'out';
export type IoVerdict = 'ok' | 'relay' | 'no';
export type IoSpeakerMode = 'unused' | 'forwarding' | 'exit';
export type IoMicMode = 'source' | 'local' | 'receiver';

/** One backend intent; App maps these onto ControlActions lanes. */
export type IoCommand =
  | { type: 'speaker-mode'; device: string; mode: IoSpeakerMode }
  | { type: 'mic-mode'; device: string; mode: IoMicMode };

export interface IoVolume {
  volume: number;
  max: number;
  muted: boolean;
  canEdit: boolean;
}

export interface IoPort {
  /** Seat is held (exit / forwarding / sharing / receiving), even with no wire. */
  lit: boolean;
  /** Slider + mute; null renders the static annotation instead (mic in). */
  control: IoVolume | null;
}

export interface IoCardView {
  id: string;
  name: string;
  os: DeviceOS;
  self: boolean;
  /** 离线组成员：仅因持有座位而留在画布上，让悬空连线显形；不可交互。 */
  offline?: boolean;
  audioExit: boolean;
  audioSource: boolean;
  canMakeExit: boolean;
  micSource: boolean;
  micReceiver: boolean;
  hasMic: boolean;
  micPermission: boolean;
  micVirtualReady: boolean;
  audioOut: IoPort;
  audioIn: IoPort;
  micOut: IoPort;
  micIn: IoPort;
}

export interface IoWire {
  id: string;
  kind: IoKind;
  source: string;
  sink: string;
  /** 任一端是离线卡：虚线渲染，解除命令只能发给在线端。 */
  offline?: boolean;
}

export interface IoGraph {
  cards: IoCardView[];
  wires: IoWire[];
}

export interface IoDrag {
  kind: IoKind;
  /** Device whose out jack anchors the pending wire. */
  source: string;
  /** Input the pending wire was pulled from (re-plug), if any. */
  pulledSink: string | null;
}

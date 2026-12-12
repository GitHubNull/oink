// @vitest-environment jsdom
import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { OinkProvider } from 'oink-ui';
import { setLanguage } from '../i18n';
import { device, exitDevice, micReceiverDevice, micSourceDevice, sourceDevice } from './fixtures';
import { IoConfigCover, type IoConfigCoverProps } from './IoConfigCover';
import { resetIoSession } from './session';

beforeAll(() => {
  setLanguage('zh-Hans');
  Object.defineProperty(window, 'matchMedia', { value: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) });
  vi.stubGlobal('PointerEvent', MouseEvent);
});
afterEach(() => { cleanup(); resetIoSession(); });

const devices = () => [
  exitDevice('exit', { name: 'Exit' }),
  sourceDevice('src', { name: 'Source' }),
  micSourceDevice('msrc', { name: 'Mic Source' }),
  micReceiverDevice('mrc', { name: 'Mic Receiver' }),
];

function setup(list = devices(), over: Partial<IoConfigCoverProps> = {}) {
  const props = { onSpeakerMode: vi.fn(), onSpeakerVolume: vi.fn(), onMic: vi.fn(), onClose: vi.fn(), ...over };
  const view = render(<OinkProvider defaultMotion="reduced"><IoConfigCover devices={list} platform="mac" {...props}/></OinkProvider>);
  return { ...view, ...props };
}

const card = (container: HTMLElement, id: string) => container.querySelector<HTMLElement>(`[data-device-id="${id}"]`)!;
const jack = (container: HTMLElement, id: string, kind: string, dir: string) =>
  card(container, id).querySelector<HTMLElement>(`.ioc__jack[data-kind="${kind}"][data-dir="${dir}"]`)!;
const port = (container: HTMLElement, id: string, kind: string, dir: string) =>
  card(container, id).querySelector<HTMLElement>(`.ioc__port[data-kind="${kind}"][data-dir="${dir}"]`)!;

describe('IoConfigCover', () => {
  it('renders a card per device with derived wires and flow overlays', () => {
    const { container } = setup();
    expect(container.querySelectorAll('.ioc__card')).toHaveLength(4);
    expect(container.querySelectorAll('.ioc__wire')).toHaveLength(2);
    expect(container.querySelectorAll('.ioc__wire-flow[data-kind="audio"]')).toHaveLength(1);
    expect(container.querySelectorAll('.ioc__wire-flow[data-kind="mic"]')).toHaveLength(1);
    expect(container.querySelector('.ioc-cover')?.getAttribute('role')).toBe('dialog');
  });

  it('matches port controls to real capabilities', () => {
    const { container } = setup();
    const out = port(container, 'src', 'audio', 'out').querySelector('[role="slider"]');
    const into = port(container, 'exit', 'audio', 'in').querySelector('[role="slider"]');
    expect(out?.getAttribute('aria-valuemax')).toBe('200');
    expect(into?.getAttribute('aria-valuemax')).toBe('100');
    // Idle ports render the control disabled; the mic input has no control at all.
    expect(port(container, 'exit', 'audio', 'out').querySelector('[role="slider"]')?.getAttribute('aria-disabled')).toBe('true');
    const micIn = port(container, 'mrc', 'mic', 'in');
    expect(micIn.querySelector('[role="slider"]')).toBeNull();
    expect(micIn.querySelector('.ioc__note')?.textContent).toBe('由发送方控制');
  });

  it('forwards slider and mute intents to the volume handlers', () => {
    const { container, onSpeakerVolume, onMic } = setup();
    const slider = port(container, 'src', 'audio', 'out').querySelector('[role="slider"]')!;
    fireEvent.keyDown(slider, { key: 'ArrowRight' });
    expect(onSpeakerVolume).toHaveBeenCalledWith('src', { type: 'volume', value: 121, dragging: true });
    expect(onSpeakerVolume).toHaveBeenCalledWith('src', { type: 'volume', value: 121, final: true });
    fireEvent.click(port(container, 'src', 'audio', 'out').querySelector('.ioc__mute')!);
    expect(onSpeakerVolume).toHaveBeenCalledWith('src', { type: 'mute' });
    fireEvent.click(port(container, 'msrc', 'mic', 'out').querySelector('.ioc__mute')!);
    expect(onMic).toHaveBeenCalledWith('msrc', { type: 'mute' });
  });

  it('selecting a wire floats the cut button; cutting an audio wire silences the source', () => {
    const { container, onSpeakerMode } = setup();
    fireEvent.click(container.querySelectorAll('.ioc__wire-hit')[0]);
    const cut = container.querySelector<HTMLButtonElement>('.ioc__cut')!;
    expect(cut).toBeTruthy();
    fireEvent.click(cut);
    expect(onSpeakerMode).toHaveBeenCalledWith('src', 'unused');
    expect(container.querySelector('.ioc__cut')).toBeNull();
  });

  it('Delete cuts the selected wire; Escape steps back before closing', () => {
    const { container, onMic, onClose } = setup();
    const root = container.querySelector<HTMLElement>('.ioc-cover')!;
    fireEvent.click(container.querySelectorAll('.ioc__wire-hit')[1]);
    fireEvent.keyDown(root, { key: 'Delete' });
    expect(onMic).toHaveBeenCalledWith('mrc', 'local');
    fireEvent.click(container.querySelectorAll('.ioc__wire-hit')[1]);
    fireEvent.keyDown(root, { key: 'Escape' });
    expect(container.querySelector('.ioc__cut')).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(root, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('disconnect all cuts every wire and is disabled without wires', () => {
    const { container, onSpeakerMode, onMic } = setup();
    fireEvent.click(container.querySelector('[aria-label="断开全部连线"]')!);
    expect(onSpeakerMode).toHaveBeenCalledWith('src', 'unused');
    expect(onMic).toHaveBeenCalledWith('mrc', 'local');
    const idle = setup([device({ id: 'solo' })]);
    const button = idle.container.querySelector<HTMLButtonElement>('[aria-label="断开全部连线"]')!;
    expect(button.disabled).toBe(true);
  });

  it('blocks out-drags on a receiving host with a hint', () => {
    const { container, onSpeakerMode } = setup();
    fireEvent.pointerDown(jack(container, 'exit', 'audio', 'out'), { button: 0 });
    const hint = container.querySelector('.ioc__hint')!;
    expect(hint.textContent).toBe('正在接收音频的主机不能再转发');
    expect(hint.getAttribute('data-tone')).toBe('bad');
    expect(container.querySelector('.ioc__wire--pending')).toBeNull();
    expect(onSpeakerMode).not.toHaveBeenCalled();
  });

  it('allows out-drags from a wire-less receiver seat and transfers the exit on drop', () => {
    const { container, onSpeakerMode } = setup([exitDevice('exit'), device({ id: 'idle' })]);
    fireEvent.pointerDown(jack(container, 'exit', 'audio', 'out'), { button: 0, clientX: 300, clientY: 48 });
    expect(container.querySelector('.ioc__wire--pending')).toBeTruthy();
    expect(container.querySelector('.ioc__hint')?.getAttribute('data-tone')).not.toBe('bad');
    expect(onSpeakerMode).not.toHaveBeenCalled();
    // idle is the second card at x=360: its audio-in centre is 360+168=528.
    fireEvent.pointerUp(window, { clientX: 528, clientY: 48 });
    expect(onSpeakerMode).toHaveBeenCalledWith('idle', 'exit');
    expect(onSpeakerMode).toHaveBeenCalledWith('exit', 'forwarding');
  });

  it('dropping on an idle host makes it the exit and hides the source wires while pending', () => {
    const list = [...devices(), device({ id: 'idle' })];
    const { container, onSpeakerMode } = setup(list);
    fireEvent.pointerDown(jack(container, 'src', 'audio', 'out'), { button: 0, clientX: 500, clientY: 48 });
    // The dragged source's audio wires detach visually; the mic wire stays.
    expect(container.querySelectorAll('.ioc__wire:not(.ioc__wire--pending)')).toHaveLength(1);
    expect(container.querySelector('.ioc__wire--pending')).toBeTruthy();
    expect(jack(container, 'idle', 'audio', 'in').getAttribute('data-drop')).toBe('ok');
    expect(jack(container, 'exit', 'mic', 'in').getAttribute('data-drop')).toBe('no');
    // idle is the fifth card at x=1440: its audio-in centre is 1440+168=1608.
    fireEvent.pointerUp(window, { clientX: 1608, clientY: 48 });
    expect(onSpeakerMode).toHaveBeenCalledTimes(1);
    expect(onSpeakerMode).toHaveBeenCalledWith('idle', 'exit');
    expect(container.querySelector('.ioc__wire--pending')).toBeNull();
  });

  it('dropping on a forwarding host is refused with the relay hint', () => {
    const list = [...devices(), sourceDevice('src2')];
    const { container, onSpeakerMode } = setup(list);
    fireEvent.pointerDown(jack(container, 'src', 'audio', 'out'), { button: 0, clientX: 500, clientY: 48 });
    expect(jack(container, 'src2', 'audio', 'in').getAttribute('data-drop')).toBe('relay');
    fireEvent.pointerUp(window, { clientX: 1608, clientY: 48 });
    expect(container.querySelector('.ioc__hint')?.textContent).toBe('正在转发音频的主机不能再接收');
    expect(onSpeakerMode).not.toHaveBeenCalled();
  });

  it('pulling a receiver input re-anchors the mic wire and frees the receiver', () => {
    const list = [...devices(), device({ id: 'midle', microphone: { mode: 'idle', permissionGranted: true, virtualReady: true, volume: 0, muted: false, canSetVolume: true } })];
    const { container, onMic } = setup(list);
    fireEvent.pointerDown(jack(container, 'mrc', 'mic', 'in'), { button: 0, clientX: 1100, clientY: 48 });
    // midle is the fifth card at x=1440: its mic-in centre is 1440+168=1608.
    fireEvent.pointerUp(window, { clientX: 1608, clientY: 48 });
    expect(onMic).toHaveBeenCalledWith('midle', 'receive');
    expect(onMic).toHaveBeenCalledWith('mrc', 'local');
  });

  it('renders an offline seat holder as a ghost card whose dashed wire explains the state', () => {
    const list = [sourceDevice('src'), exitDevice('old', { group: 'offline', name: 'Old' }), device({ id: 'idle' })];
    const { container } = setup(list);
    const ghost = card(container, 'old');
    expect(ghost.getAttribute('data-offline')).toBe('true');
    expect(ghost.textContent).toContain('离线');
    // 悬空连线以虚线渲染：转发状态不再隐形。
    expect(container.querySelector('.ioc__wire[data-offline]')).toBeTruthy();
    // 幽灵卡不可发起转发拖拽。
    fireEvent.pointerDown(jack(container, 'old', 'audio', 'out'), { button: 0 });
    expect(container.querySelector('.ioc__wire--pending')).toBeNull();
    // 幽灵卡也不是有效投放目标。
    fireEvent.pointerDown(jack(container, 'src', 'audio', 'out'), { button: 0, clientX: 300, clientY: 48 });
    expect(jack(container, 'old', 'audio', 'in').getAttribute('data-drop')).toBe('no');
    expect(container.querySelector('.ioc__wire--pending')).toBeTruthy();
  });

  it('cutting a ghost-targeted wire silences the live source', () => {
    const list = [sourceDevice('src'), exitDevice('old', { group: 'offline' })];
    const { container, onSpeakerMode } = setup(list);
    fireEvent.click(container.querySelector('.ioc__wire-hit')!);
    fireEvent.click(container.querySelector<HTMLButtonElement>('.ioc__cut')!);
    expect(onSpeakerMode).toHaveBeenCalledWith('src', 'unused');
  });

  it('refuses to cut a wire whose only acting end is offline', () => {
    const list = [exitDevice('spk'), sourceDevice('gone', { group: 'offline' })];
    const { container, onSpeakerMode } = setup(list);
    fireEvent.click(container.querySelector('.ioc__wire-hit')!);
    fireEvent.click(container.querySelector<HTMLButtonElement>('.ioc__cut')!);
    expect(onSpeakerMode).not.toHaveBeenCalled();
    expect(container.querySelector('.ioc__hint')?.textContent).toBe('对端设备离线，等它上线后才能解除这条连线');
  });

  it('pulling a dangling ghost wire re-anchors it on a live host without commanding the ghost', () => {
    const list = [
      micSourceDevice('msrc'),
      micReceiverDevice('old', { group: 'offline' }),
      device({ id: 'midle', microphone: { mode: 'idle', permissionGranted: true, virtualReady: true, volume: 0, muted: false, canSetVolume: true } }),
    ];
    const { container, onMic } = setup(list);
    fireEvent.pointerDown(jack(container, 'old', 'mic', 'in'), { button: 0, clientX: 528, clientY: 48 });
    expect(container.querySelector('.ioc__wire--pending')).toBeTruthy();
    // live cards come first, so midle is the second card at x=360: its mic-in centre is 360+168=528.
    fireEvent.pointerUp(window, { clientX: 528, clientY: 48 });
    expect(onMic).toHaveBeenCalledWith('midle', 'receive');
    expect(onMic).not.toHaveBeenCalledWith('old', 'local');
  });

  it('grid toggle flips the background and the pressed state', () => {
    const { container } = setup();
    const button = container.querySelector('.ioc__gridbtn')!;
    expect(button.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(button);
    expect(button.getAttribute('aria-pressed')).toBe('false');
    expect(container.querySelector('.ioc__cards')?.hasAttribute('data-grid')).toBe(false);
  });

  it('drags a card by its title bar with grid snapping', () => {
    const { container } = setup();
    const head = card(container, 'exit').querySelector('.ioc__card-head')!;
    fireEvent.pointerDown(head, { button: 0, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { clientX: 144, clientY: 96 });
    fireEvent.pointerUp(window, { clientX: 144, clientY: 96 });
    const moved = card(container, 'exit');
    expect(moved.style.left).toBe('312px'); // 144 snapped + 168 padding
    expect(moved.style.top).toBe('144px'); // 96 snapped + 48 padding
  });
});

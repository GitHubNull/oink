//! 源端修饰键的权威退役作证。
//!
//! X11 raw 观察不吞键：物理键照常进本地 X server，所以 XQueryKeymap 里的键态就是物理
//! 事实，对 Local 与 Remote 目标都可信。Windows 的 LL 钩子会吞掉转发键，GetAsyncKeyState
//! 只对 Local 可信，那边不能放宽到注入键。
//!
//! 抓取状态只在截获线程上（`capture_loop` 的 owner 是它的 thread-local），所以由截获线程
//! 发布快照，路由线程只读。任何读不到、拿不到锁、查询失败都返回 0：绝不把「读不到」当成
//! 「已抬起」。

use std::collections::BTreeSet;
use std::os::raw::c_char;
use std::sync::{Arc, Mutex};

use oink_foundation::input::KeyCode;

use super::X11Input;
use super::keymap::x_keycode;
use crate::InputBackend;

/// 截获线程发布的抓取事实。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GrabGate {
    /// 截获线程正在路由本机 raw 键事件（`LoopState::active`）。
    pub(super) routing: bool,
    /// 整键盘被守卫的同步被动抓取接管（事件冻结期间 keymap 失真）。Remote 主动抓取
    /// 是异步模式，设备不冻结，不在此列。
    pub(super) all: bool,
    /// 被被动抓取吞掉的修饰键位（HID E0..E7）。
    pub(super) modifiers: u8,
}

pub(crate) type SharedGate = Arc<Mutex<GrabGate>>;

pub(super) fn reconcile(input: &X11Input, candidates: u8) -> u8 {
    if candidates == 0 || input.capture_active() != Some(true) {
        return 0;
    }
    // 三把锁都只取快照再放开，避免与注入线程形成锁序环。
    let Ok(gate) = input.modifier_gate.try_lock() else {
        return 0;
    };
    let gate = *gate;
    let Ok(ledger) = input.ledger.try_lock() else {
        return 0;
    };
    let held = ledger.held_keys();
    drop(ledger);
    let Ok(keymap) = input.with_dpy(|dpy| {
        let mut bits = [0 as c_char; 32];
        // SAFETY: dpy 由 conn 锁保护；bits 正是 XQueryKeymap 要求的 32 字节键位图。
        let ok = unsafe { (input.xlib.XQueryKeymap)(dpy, bits.as_mut_ptr()) };
        (ok != 0).then_some(bits)
    }) else {
        return 0;
    };
    let Some(keymap) = keymap else {
        return 0;
    };
    released_mask(candidates, gate, &held, &keymap)
}

fn released_mask(candidates: u8, gate: GrabGate, held: &BTreeSet<u32>, keymap: &[c_char; 32]) -> u8 {
    if !gate.routing || gate.all {
        return 0;
    }
    let mut released = 0;
    for index in 0..8u16 {
        let bit = 1u8 << index;
        if candidates & bit == 0 || gate.modifiers & bit != 0 {
            continue;
        }
        let Some(keycode) = x_keycode(KeyCode::keyboard(0xe0 + index)) else {
            continue;
        };
        // 本应用经 XTEST 按下的键不是物理事实。
        if held.contains(&keycode) {
            continue;
        }
        // c_char 的符号性随架构变化，先转 u8 再取位。
        if (keymap[(keycode / 8) as usize] as u8) & (1 << (keycode % 8)) == 0 {
            released |= bit;
        }
    }
    released
}

#[cfg(test)]
mod tests {
    use super::*;

    const LALT: u8 = 1 << 2;
    const RCTRL: u8 = 1 << 4;

    fn keymap_down(keycodes: &[u32]) -> [c_char; 32] {
        let mut bits = [0 as c_char; 32];
        for keycode in keycodes {
            bits[(keycode / 8) as usize] |= (1 << (keycode % 8)) as c_char;
        }
        bits
    }

    fn routing() -> GrabGate {
        GrabGate {
            routing: true,
            all: false,
            modifiers: 0,
        }
    }

    #[test]
    fn attests_release_only_for_keymap_up_bits() {
        // LeftAlt(64) 已抬起、RightCtrl(105) 仍按着。
        let map = keymap_down(&[105]);
        assert_eq!(released_mask(LALT | RCTRL, routing(), &BTreeSet::new(), &map), LALT);
    }

    #[test]
    fn never_attests_while_the_key_is_physically_down() {
        let map = keymap_down(&[64, 105]);
        assert_eq!(released_mask(LALT | RCTRL, routing(), &BTreeSet::new(), &map), 0);
    }

    #[test]
    fn never_attests_without_routing_or_under_a_whole_keyboard_grab() {
        let map = keymap_down(&[]);
        assert_eq!(released_mask(LALT, GrabGate::default(), &BTreeSet::new(), &map), 0);
        let mut gate = routing();
        gate.all = true;
        assert_eq!(released_mask(LALT, gate, &BTreeSet::new(), &map), 0);
    }

    #[test]
    fn never_attests_for_a_grabbed_modifier() {
        let map = keymap_down(&[]);
        let mut gate = routing();
        gate.modifiers = LALT;
        assert_eq!(released_mask(LALT | RCTRL, gate, &BTreeSet::new(), &map), RCTRL);
    }

    #[test]
    fn never_attests_for_a_key_this_application_injected() {
        let map = keymap_down(&[]);
        let held = BTreeSet::from([64]);
        assert_eq!(released_mask(LALT | RCTRL, routing(), &held, &map), RCTRL);
    }

    #[test]
    fn only_the_requested_bits_are_eligible() {
        let map = keymap_down(&[]);
        assert_eq!(released_mask(RCTRL, routing(), &BTreeSet::new(), &map), RCTRL);
    }
}

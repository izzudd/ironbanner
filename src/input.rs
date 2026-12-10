//! Keyboard/mouse → PlayerCommand mappers (SPEC §3.2). Pure macroquad input
//! reads; the sim never sees hardware. Owned by the input worker (Phase 2–3).

use std::cell::Cell;

use macroquad::prelude::*;

use crate::sim::{PlayerCommand, FIELD_X_MAX, FIELD_X_MIN, FIELD_Y_MAX, FIELD_Y_MIN, LANES, LANE_H};

/// Unit slots reachable by the number keys.
const SLOTS: usize = 6;

thread_local! {
    /// Last lane the cursor hovered, so hover-lane selection is edge-triggered
    /// instead of re-issuing `SelectLane` every frame.
    static LAST_HOVER_LANE: Cell<Option<u8>> = Cell::new(None);
}

/// Player 1: W/S (or Up/Down when `allow_arrows`) lane, A/D (or Left/Right)
/// unit, Space (or Enter) deploy, Q Charge, Tab auto, 1–6 quick-select,
/// mouse hover lane + left-click deploy / right-click Charge.
/// `mouse` is in logical 1280×720 space (from GameCamera::mouse()).
pub fn p1_commands(mouse: Vec2) -> Vec<PlayerCommand> {
    p1_commands_ex(mouse, true)
}

pub fn p1_commands_ex(mouse: Vec2, allow_arrows: bool) -> Vec<PlayerCommand> {
    map_commands(
        mouse,
        &pressed_keys(allow_arrows),
        left_clicked(),
        right_clicked(),
        allow_arrows,
    )
}

/// Map one frame of raw input to intents, in a stable order:
/// lane/unit moves, quick-select, hovered lane, deploy, Charge, auto toggle.
fn map_commands(
    mouse: Vec2,
    keys: &[KeyCode],
    left_click: bool,
    right_click: bool,
    allow_arrows: bool,
) -> Vec<PlayerCommand> {
    let mut cmds = Vec::with_capacity(8);
    let down = |k: KeyCode| keys.contains(&k);

    if down(KeyCode::W) || (allow_arrows && down(KeyCode::Up)) {
        cmds.push(PlayerCommand::LaneUp);
    }
    if down(KeyCode::S) || (allow_arrows && down(KeyCode::Down)) {
        cmds.push(PlayerCommand::LaneDown);
    }
    if down(KeyCode::A) || (allow_arrows && down(KeyCode::Left)) {
        cmds.push(PlayerCommand::UnitPrev);
    }
    if down(KeyCode::D) || (allow_arrows && down(KeyCode::Right)) {
        cmds.push(PlayerCommand::UnitNext);
    }
    for (slot, key) in DIGITS.iter().enumerate() {
        if down(*key) {
            cmds.push(PlayerCommand::SelectUnit(slot));
        }
    }

    let lane = hover_lane(mouse);
    let changed = LAST_HOVER_LANE.with(|last| {
        let prev = last.get();
        last.set(lane);
        prev != lane
    });
    if let (true, Some(l)) = (changed, lane) {
        cmds.push(PlayerCommand::SelectLane(l));
    }

    if left_click && lane.is_some() {
        cmds.push(PlayerCommand::Deploy);
    }
    if right_click && lane.is_some() {
        cmds.push(PlayerCommand::Charge);
    }

    if down(KeyCode::Space) || (allow_arrows && down(KeyCode::Enter)) {
        cmds.push(PlayerCommand::Deploy);
    }
    if down(KeyCode::Q) {
        cmds.push(PlayerCommand::Charge);
    }
    if down(KeyCode::Tab) {
        cmds.push(PlayerCommand::ToggleAuto);
    }
    cmds
}

const DIGITS: [KeyCode; SLOTS] = [
    KeyCode::Key1,
    KeyCode::Key2,
    KeyCode::Key3,
    KeyCode::Key4,
    KeyCode::Key5,
    KeyCode::Key6,
];

/// Lane under the cursor, or `None` when the cursor is outside the arena.
fn hover_lane(mouse: Vec2) -> Option<u8> {
    if mouse.x < FIELD_X_MIN || mouse.x > FIELD_X_MAX {
        return None;
    }
    if mouse.y < FIELD_Y_MIN || mouse.y > FIELD_Y_MAX {
        return None;
    }
    let lane = ((mouse.y - FIELD_Y_MIN) / LANE_H).floor();
    let lane = lane.clamp(0.0, (LANES - 1) as f32);
    Some(lane as u8)
}

/// Player 2 (Local Duel): Arrows lane/unit, Enter or RightShift deploy,
/// / or RightCtrl Charge, backslash auto.
pub fn p2_commands() -> Vec<PlayerCommand> {
    map_p2_commands(&p2_pressed_keys())
}

fn map_p2_commands(keys: &[KeyCode]) -> Vec<PlayerCommand> {
    let mut cmds = Vec::with_capacity(6);
    let down = |k: KeyCode| keys.contains(&k);

    if down(KeyCode::Up) {
        cmds.push(PlayerCommand::LaneUp);
    }
    if down(KeyCode::Down) {
        cmds.push(PlayerCommand::LaneDown);
    }
    if down(KeyCode::Left) {
        cmds.push(PlayerCommand::UnitPrev);
    }
    if down(KeyCode::Right) {
        cmds.push(PlayerCommand::UnitNext);
    }
    if down(KeyCode::Enter) || down(KeyCode::RightShift) {
        cmds.push(PlayerCommand::Deploy);
    }
    if down(KeyCode::Slash) || down(KeyCode::RightControl) {
        cmds.push(PlayerCommand::Charge);
    }
    if down(KeyCode::Backslash) {
        cmds.push(PlayerCommand::ToggleAuto);
    }
    cmds
}

// ── Hardware shims ─────────────────────────────────────────────────────────
// macroquad's input getters need a live window context, so a headless
// `cargo test` build fakes "nothing held" instead of panicking. The mapping
// itself lives in `map_commands` and is what the tests exercise.

#[cfg(not(test))]
fn pressed_keys(allow_arrows: bool) -> Vec<KeyCode> {
    let mut keys = Vec::with_capacity(14);
    for key in [
        KeyCode::W,
        KeyCode::S,
        KeyCode::A,
        KeyCode::D,
        KeyCode::Space,
        KeyCode::Q,
        KeyCode::Tab,
    ] {
        if is_key_pressed(key) {
            keys.push(key);
        }
    }
    if allow_arrows {
        for key in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Enter,
        ] {
            if is_key_pressed(key) {
                keys.push(key);
            }
        }
    }
    for key in DIGITS {
        if is_key_pressed(key) {
            keys.push(key);
        }
    }
    keys
}

#[cfg(test)]
fn pressed_keys(_allow_arrows: bool) -> Vec<KeyCode> {
    Vec::new()
}

#[cfg(not(test))]
fn left_clicked() -> bool {
    is_mouse_button_pressed(MouseButton::Left)
}

#[cfg(test)]
fn left_clicked() -> bool {
    false
}

#[cfg(not(test))]
fn right_clicked() -> bool {
    is_mouse_button_pressed(MouseButton::Right)
}

#[cfg(test)]
fn right_clicked() -> bool {
    false
}

#[cfg(not(test))]
fn p2_pressed_keys() -> Vec<KeyCode> {
    let mut keys = Vec::with_capacity(8);
    for key in [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Enter,
        KeyCode::RightShift,
        KeyCode::Slash,
        KeyCode::RightControl,
        KeyCode::Backslash,
    ] {
        if is_key_pressed(key) {
            keys.push(key);
        }
    }
    keys
}

#[cfg(test)]
fn p2_pressed_keys() -> Vec<KeyCode> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p1_commands_outside_field_is_empty() {
        assert!(p1_commands(vec2(-10.0, -10.0)).is_empty());
    }

    #[test]
    fn p1_key_mapping() {
        let cmds = map_commands(
            vec2(-10.0, -10.0),
            &[KeyCode::W, KeyCode::D, KeyCode::Key3, KeyCode::Space, KeyCode::Q, KeyCode::Tab],
            false,
            false,
            true,
        );
        assert_eq!(
            cmds,
            vec![
                PlayerCommand::LaneUp,
                PlayerCommand::UnitNext,
                PlayerCommand::SelectUnit(2),
                PlayerCommand::Deploy,
                PlayerCommand::Charge,
                PlayerCommand::ToggleAuto,
            ]
        );
    }

    #[test]
    fn p1_arrow_keys_work_only_when_allowed() {
        let keys = [KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right, KeyCode::Enter];
        let allowed = map_commands(vec2(-10.0, -10.0), &keys, false, false, true);
        assert_eq!(
            allowed,
            vec![
                PlayerCommand::LaneUp,
                PlayerCommand::LaneDown,
                PlayerCommand::UnitPrev,
                PlayerCommand::UnitNext,
                PlayerCommand::Deploy,
            ]
        );
        let disallowed = map_commands(vec2(-10.0, -10.0), &keys, false, false, false);
        assert!(disallowed.is_empty());
    }

    #[test]
    fn p2_key_mapping() {
        let cmds = map_p2_commands(&[
            KeyCode::Up,
            KeyCode::Right,
            KeyCode::Enter,
            KeyCode::Slash,
            KeyCode::Backslash,
        ]);
        assert_eq!(
            cmds,
            vec![
                PlayerCommand::LaneUp,
                PlayerCommand::UnitNext,
                PlayerCommand::Deploy,
                PlayerCommand::Charge,
                PlayerCommand::ToggleAuto,
            ]
        );
        assert_eq!(
            map_p2_commands(&[KeyCode::Down, KeyCode::Left, KeyCode::RightShift, KeyCode::RightControl]),
            vec![
                PlayerCommand::LaneDown,
                PlayerCommand::UnitPrev,
                PlayerCommand::Deploy,
                PlayerCommand::Charge,
            ]
        );
    }
}

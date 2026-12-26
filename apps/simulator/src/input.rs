//! Keyboard and gamepad, reduced to the same set of actions.

use gilrs::{Axis, Button, EventType, Gilrs};
use omnitransit_core::bus::Action;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// One frame of input. Analogue values are -1..=1 or 0..=1.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    /// Keyboard steering is all or nothing, so it is softened at speed.
    pub digital_steer: bool,
    /// Free camera movement: right, up, forward.
    pub movement: [f32; 3],
    /// Camera turn and tilt rate.
    pub look: [f32; 2],
    /// Camera turn and tilt from a gamepad stick only.
    pub stick_look: [f32; 2],
    pub fast: bool,
    /// Switches pressed this frame.
    pub actions: Vec<Action>,
    /// The actions that came from the gamepad.
    pub from_pad: Vec<Action>,
    /// Dirhams counted out, and handing them over or starting again.
    pub coins: u32,
    pub give: bool,
    pub clear: bool,
    /// Gamepad buttons whose meaning depends on the state of the bus.
    pub power: bool,
    pub cycle_gear: bool,
    pub next_view: bool,
    pub toggle_guide: bool,
    pub reset: bool,
}

impl Input {
    /// While driving the arrow keys steer, so only the right stick looks.
    pub fn look_for_driving(&self) -> [f32; 2] {
        self.stick_look
    }

    /// Combines two devices; the gamepad's stick wins when it is moved.
    pub fn merge(mut self, pad: Self) -> Self {
        let stick = pad.steer != 0.0;
        self.from_pad = pad.actions.clone();
        self.actions.extend(pad.actions);
        Self {
            from_pad: self.from_pad,
            coins: self.coins + pad.coins,
            give: self.give || pad.give,
            clear: self.clear || pad.clear,
            throttle: self.throttle.max(pad.throttle),
            brake: self.brake.max(pad.brake),
            steer: if stick { pad.steer } else { self.steer },
            digital_steer: !stick,
            movement: self.movement,
            look: [self.look[0] + pad.look[0], self.look[1] + pad.look[1]],
            stick_look: pad.look,
            fast: self.fast,
            actions: self.actions,
            power: self.power || pad.power,
            cycle_gear: self.cycle_gear || pad.cycle_gear,
            next_view: self.next_view || pad.next_view,
            toggle_guide: self.toggle_guide,
            reset: self.reset || pad.reset,
        }
    }
}

/// The key for each switch in the cab.
pub const KEYS: [(KeyCode, Action); 13] = [
    (KeyCode::KeyB, Action::Battery),
    (KeyCode::KeyI, Action::Engine),
    (KeyCode::KeyF, Action::Drive),
    (KeyCode::KeyN, Action::Neutral),
    (KeyCode::KeyR, Action::Reverse),
    (KeyCode::Space, Action::ParkingBrake),
    (KeyCode::KeyO, Action::DoorFront),
    (KeyCode::KeyP, Action::DoorRear),
    (KeyCode::KeyL, Action::Headlights),
    (KeyCode::KeyZ, Action::IndicatorLeft),
    (KeyCode::KeyX, Action::IndicatorRight),
    (KeyCode::KeyH, Action::Hazards),
    (KeyCode::KeyK, Action::InteriorLight),
];

#[derive(Default)]
pub struct Keyboard {
    held: HashSet<KeyCode>,
    pressed: HashSet<KeyCode>,
}

impl Keyboard {
    pub fn set(&mut self, code: KeyCode, down: bool, repeat: bool) {
        if down {
            self.held.insert(code);
            if !repeat {
                self.pressed.insert(code);
            }
        } else {
            self.held.remove(&code);
        }
    }

    pub fn release_all(&mut self) {
        self.held.clear();
    }

    /// Call once the frame's input has been used.
    pub fn clear_presses(&mut self) {
        self.pressed.clear();
    }

    pub fn read(&self) -> Input {
        let held = |code| f32::from(u8::from(self.held.contains(&code)));
        let either = |a, b| held(a).max(held(b));
        let pressed = |a, b| self.pressed.contains(&a) || self.pressed.contains(&b);
        let coin = |a, b, value: u32| value * u32::from(pressed(a, b));
        Input {
            from_pad: Vec::new(),
            coins: coin(KeyCode::Digit1, KeyCode::Numpad1, 1)
                + coin(KeyCode::Digit2, KeyCode::Numpad2, 5)
                + coin(KeyCode::Digit3, KeyCode::Numpad3, 10),
            give: pressed(KeyCode::Enter, KeyCode::NumpadEnter),
            clear: pressed(KeyCode::Digit0, KeyCode::Numpad0),
            throttle: either(KeyCode::KeyW, KeyCode::ArrowUp),
            brake: either(KeyCode::KeyS, KeyCode::ArrowDown),
            steer: either(KeyCode::KeyD, KeyCode::ArrowRight)
                - either(KeyCode::KeyA, KeyCode::ArrowLeft),
            digital_steer: true,
            movement: [
                held(KeyCode::KeyD) - held(KeyCode::KeyA),
                held(KeyCode::KeyE) - held(KeyCode::KeyQ),
                held(KeyCode::KeyW) - held(KeyCode::KeyS),
            ],
            look: [
                held(KeyCode::ArrowRight) - held(KeyCode::ArrowLeft),
                held(KeyCode::ArrowUp) - held(KeyCode::ArrowDown),
            ],
            stick_look: [0.0; 2],
            fast: self.held.contains(&KeyCode::ShiftLeft),
            actions: KEYS
                .iter()
                .filter(|(code, _)| self.pressed.contains(code))
                .map(|&(_, action)| action)
                .collect(),
            power: false,
            cycle_gear: false,
            next_view: self.pressed.contains(&KeyCode::KeyC),
            toggle_guide: self.pressed.contains(&KeyCode::KeyG),
            reset: self.pressed.contains(&KeyCode::Backspace),
        }
    }
}

pub struct Gamepad(Option<Gilrs>);

impl Gamepad {
    pub fn new() -> Self {
        match Gilrs::new() {
            Ok(gilrs) => Self(Some(gilrs)),
            Err(error) => {
                eprintln!("Gamepads are unavailable: {error}");
                Self(None)
            }
        }
    }

    pub fn read(&mut self) -> Input {
        let mut input = Input::default();
        let Some(gilrs) = &mut self.0 else {
            return input;
        };
        while let Some(event) = gilrs.next_event() {
            if let EventType::ButtonPressed(button, _) = event.event {
                match button {
                    Button::South => input.actions.push(Action::ParkingBrake),
                    Button::West => input.cycle_gear = true,
                    Button::Select => input.power = true,
                    Button::DPadUp => {
                        input.coins += 10;
                        input.actions.push(Action::Headlights);
                    }
                    Button::DPadDown => {
                        input.give = true;
                        input.actions.push(Action::Hazards);
                    }
                    Button::DPadLeft => {
                        input.coins += 1;
                        input.actions.push(Action::IndicatorLeft);
                    }
                    Button::DPadRight => {
                        input.coins += 5;
                        input.actions.push(Action::IndicatorRight);
                    }
                    Button::LeftTrigger => input.actions.push(Action::DoorFront),
                    Button::RightTrigger => input.actions.push(Action::DoorRear),
                    Button::North => input.next_view = true,
                    Button::Start => input.reset = true,
                    _ => {}
                }
            }
        }
        for (_, pad) in gilrs.gamepads() {
            let trigger = |b| pad.button_data(b).map_or(0.0, |d| d.value());
            input.throttle = input.throttle.max(trigger(Button::RightTrigger2));
            input.brake = input.brake.max(trigger(Button::LeftTrigger2));
            let [look_x, look_y] = &mut input.look;
            for (value, axis) in [
                (&mut input.steer, Axis::LeftStickX),
                (look_x, Axis::RightStickX),
                (look_y, Axis::RightStickY),
            ] {
                let moved = dead_zone(pad.value(axis));
                if moved.abs() > value.abs() {
                    *value = moved;
                }
            }
        }
        input
    }
}

/// Ignores the drift of a resting stick.
fn dead_zone(value: f32) -> f32 {
    const ZONE: f32 = 0.12;
    if value.abs() < ZONE {
        0.0
    } else {
        (value.abs() - ZONE).min(1.0 - ZONE) / (1.0 - ZONE) * value.signum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_press_counts_once() {
        let mut keyboard = Keyboard::default();
        keyboard.set(KeyCode::Space, true, false);
        assert_eq!(keyboard.read().actions, [Action::ParkingBrake]);
        keyboard.clear_presses();
        keyboard.set(KeyCode::Space, true, true);
        assert!(keyboard.read().actions.is_empty());
    }

    #[test]
    fn stick_noise_is_ignored() {
        assert_eq!(dead_zone(0.05), 0.0);
        assert!((dead_zone(-1.0) + 1.0).abs() < 1e-6);
    }
}

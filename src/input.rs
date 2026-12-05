//! Keyboard and gamepad input, merged into one [`Commands`] per frame.
//!
//! Gamepads go through `gilrs`, which reads evdev on Linux and
//! Windows.Gaming.Input on Windows and applies the SDL controller database,
//! so a DualSense (PS5), DualShock 4, Xbox One / Series pad or any other
//! mapped controller all show up with the same standard layout:
//!
//! | Action  | Keyboard        | PlayStation        | Xbox              |
//! |---------|-----------------|--------------------|-------------------|
//! | Move    | Arrows / WASD   | D-pad / left stick | D-pad / left stick|
//! | Shoot   | Space           | Cross, Square, R1, R2 | A, X, RB, RT   |
//! | Pause   | P / Esc         | Options            | Menu              |
//! | Restart | R               | Triangle, Create   | Y, View           |
//! | Quit    | Q               | Create (while paused) | View (while paused) |
//!
//! Several controllers can be connected at once; they all steer the ship.

use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use macroquad::input::{is_key_down, is_key_pressed, KeyCode};

use crate::game::{Commands, Direction, Phase};

const STICK_DEADZONE: f32 = 0.5;

const MOVE_KEYS: [(KeyCode, Direction); 8] = [
    (KeyCode::Up, Direction::Up),
    (KeyCode::Down, Direction::Down),
    (KeyCode::Left, Direction::Left),
    (KeyCode::Right, Direction::Right),
    (KeyCode::W, Direction::Up),
    (KeyCode::S, Direction::Down),
    (KeyCode::A, Direction::Left),
    (KeyCode::D, Direction::Right),
];

const MOVE_BUTTONS: [(Button, Direction); 4] = [
    (Button::DPadUp, Direction::Up),
    (Button::DPadDown, Direction::Down),
    (Button::DPadLeft, Direction::Left),
    (Button::DPadRight, Direction::Right),
];

const SHOOT_BUTTONS: [Button; 6] = [
    Button::South,
    Button::West,
    Button::RightTrigger,
    Button::RightTrigger2,
    Button::LeftTrigger,
    Button::LeftTrigger2,
];

/// Everything the main loop needs from input in one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameInput {
    pub commands: Commands,
    pub quit: bool,
    pub toggle_fullscreen: bool,
}

/// Which physical control is holding a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Key(KeyCode),
    PadButton(GamepadId, Button),
    PadAxis(GamepadId),
    PadStick(GamepadId),
}

/// Resolves several held directions to one, the most recently pressed.
///
/// The ships move along one axis at a time, so holding Left and then also
/// pressing Up must pick one. Last-pressed-wins is what players expect, and
/// works the same across devices (keyboard in one hand, pad in the other).
#[derive(Debug, Clone)]
pub struct DirectionStack<S> {
    held: Vec<(S, Direction)>,
}

impl<S: PartialEq + Copy> DirectionStack<S> {
    pub fn new() -> Self {
        DirectionStack { held: Vec::new() }
    }

    /// `now_held` is every (source, direction) currently held. Entries that
    /// are no longer held are dropped, new ones go on top. Returns the
    /// direction on top.
    pub fn update(&mut self, now_held: &[(S, Direction)]) -> Option<Direction> {
        self.held.retain(|entry| now_held.contains(entry));
        for entry in now_held {
            if !self.held.contains(entry) {
                self.held.push(*entry);
            }
        }
        self.held.last().map(|&(_, d)| d)
    }
}

impl<S: PartialEq + Copy> Default for DirectionStack<S> {
    fn default() -> Self {
        Self::new()
    }
}

/// Controller families, for showing the right button names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadFamily {
    PlayStation,
    Xbox,
    Other,
}

impl PadFamily {
    fn detect(name: &str, vendor: Option<u16>) -> Self {
        const SONY: u16 = 0x054c;
        const MICROSOFT: u16 = 0x045e;
        let lower = name.to_ascii_lowercase();
        if vendor == Some(SONY)
            || ["dualsense", "dualshock", "playstation", "ps5", "ps4", "sony"].iter().any(|s| lower.contains(s))
        {
            PadFamily::PlayStation
        } else if vendor == Some(MICROSOFT) || lower.contains("xbox") || lower.contains("xinput") {
            PadFamily::Xbox
        } else {
            PadFamily::Other
        }
    }

    pub fn pause_label(self) -> &'static str {
        match self {
            PadFamily::PlayStation => "Options",
            PadFamily::Xbox => "Menu",
            PadFamily::Other => "Start",
        }
    }

    pub fn select_label(self) -> &'static str {
        match self {
            PadFamily::PlayStation => "Create",
            PadFamily::Xbox => "View",
            PadFamily::Other => "Select",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PadInfo {
    pub name: String,
    pub family: PadFamily,
}

pub struct Input {
    gilrs: Option<Gilrs>,
    stack: DirectionStack<Source>,
    /// Rumble effect currently playing; dropping it stops it.
    rumble: Option<Effect>,
    pads: Vec<PadInfo>,
}

impl Input {
    pub fn new() -> Self {
        let gilrs = match Gilrs::new() {
            Ok(g) => Some(g),
            // Partial init still works with whatever pads it could open.
            Err(gilrs::Error::NotImplemented(g)) => {
                eprintln!("gamepads: not supported on this platform, keyboard only");
                Some(g)
            }
            Err(e) => {
                eprintln!("gamepads: failed to initialise ({e}), keyboard only");
                None
            }
        };
        let mut input = Input { gilrs, stack: DirectionStack::new(), rumble: None, pads: Vec::new() };
        input.refresh_pads();
        input
    }

    /// Connected controllers, for the status panel.
    pub fn pads(&self) -> &[PadInfo] {
        &self.pads
    }

    /// Button names to show in hints: those of the first connected pad.
    pub fn family(&self) -> Option<PadFamily> {
        self.pads.first().map(|p| p.family)
    }

    /// Reads all devices. `phase` decides what the context-sensitive pad
    /// buttons do (Create/View quits from the pause screen; Options/Menu
    /// restarts from the game-over screen).
    pub fn poll(&mut self, phase: Phase) -> FrameInput {
        let mut frame = FrameInput::default();
        let mut held: Vec<(Source, Direction)> = Vec::new();

        // Keyboard.
        for (key, dir) in MOVE_KEYS {
            if is_key_down(key) {
                held.push((Source::Key(key), dir));
            }
        }
        frame.commands.shoot = is_key_down(KeyCode::Space);
        frame.commands.pause = is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape);
        frame.commands.restart = is_key_pressed(KeyCode::R);
        frame.quit = is_key_pressed(KeyCode::Q);
        let alt = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
        frame.toggle_fullscreen = is_key_pressed(KeyCode::F11) || (alt && is_key_pressed(KeyCode::Enter));

        // Gamepads.
        if let Some(gilrs) = self.gilrs.as_mut() {
            let mut pads_changed = false;
            // Drain the event queue: this also updates gilrs' cached state
            // that the polling below reads.
            while let Some(ev) = gilrs.next_event() {
                match ev.event {
                    EventType::ButtonPressed(button, _) => match button {
                        Button::Start if phase == Phase::GameOver => frame.commands.restart = true,
                        Button::Start => frame.commands.pause = true,
                        Button::Select if phase == Phase::Paused => frame.quit = true,
                        Button::Select | Button::North => frame.commands.restart = true,
                        _ => {}
                    },
                    EventType::Connected | EventType::Disconnected => pads_changed = true,
                    _ => {}
                }
            }

            for (id, pad) in gilrs.gamepads() {
                for (button, dir) in MOVE_BUTTONS {
                    if pad.is_pressed(button) {
                        held.push((Source::PadButton(id, button), dir));
                    }
                }
                // Some pads without a mapping report the D-pad as a hat axis.
                let hat = macroquad::math::vec2(pad.value(Axis::DPadX), -pad.value(Axis::DPadY));
                if hat.max_element().max(-hat.min_element()) > STICK_DEADZONE {
                    if let Some(dir) = Direction::dominant(hat) {
                        held.push((Source::PadAxis(id), dir));
                    }
                }
                // gilrs reports stick Y as positive-up; screen Y is down.
                let stick = macroquad::math::vec2(pad.value(Axis::LeftStickX), -pad.value(Axis::LeftStickY));
                if stick.length() > STICK_DEADZONE {
                    if let Some(dir) = Direction::dominant(stick) {
                        held.push((Source::PadStick(id), dir));
                    }
                }
                if SHOOT_BUTTONS.iter().any(|&b| pad.is_pressed(b)) {
                    frame.commands.shoot = true;
                }
            }

            if pads_changed {
                self.refresh_pads();
            }
        }

        frame.commands.movement = self.stack.update(&held);
        frame
    }

    /// Short rumble on every connected pad that supports force feedback.
    /// Best effort: some pads/backends (e.g. a DualSense through
    /// Windows.Gaming.Input) do not expose rumble, which is fine.
    pub fn rumble(&mut self, strength: f32, millis: u32) {
        let Some(gilrs) = self.gilrs.as_mut() else { return };
        let ids: Vec<GamepadId> = gilrs.gamepads().filter(|(_, p)| p.is_ff_supported()).map(|(id, _)| id).collect();
        if ids.is_empty() {
            return;
        }
        let magnitude = (strength.clamp(0.0, 1.0) * u16::MAX as f32) as u16;
        let replay = Replay { play_for: Ticks::from_ms(millis), ..Default::default() };
        let effect = EffectBuilder::new()
            .add_effect(BaseEffect {
                kind: BaseEffectType::Strong { magnitude },
                scheduling: replay,
                envelope: Default::default(),
            })
            .add_effect(BaseEffect {
                kind: BaseEffectType::Weak { magnitude },
                scheduling: replay,
                envelope: Default::default(),
            })
            .gamepads(&ids)
            .finish(gilrs);
        match effect {
            Ok(effect) => {
                if effect.play().is_ok() {
                    // Replaces (and so stops) any previous rumble.
                    self.rumble = Some(effect);
                }
            }
            Err(e) => eprintln!("gamepads: rumble unavailable ({e})"),
        }
    }

    fn refresh_pads(&mut self) {
        self.pads.clear();
        if let Some(gilrs) = self.gilrs.as_ref() {
            for (_, pad) in gilrs.gamepads() {
                let name = pad.name().to_string();
                let family = PadFamily::detect(&name, pad.vendor_id());
                self.pads.push(PadInfo { name, family });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_pressed_direction_wins() {
        let mut s = DirectionStack::<u8>::new();
        assert_eq!(s.update(&[]), None);
        assert_eq!(s.update(&[(0, Direction::Left)]), Some(Direction::Left));
        // Up pressed while Left still held: Up wins regardless of slice order.
        assert_eq!(s.update(&[(1, Direction::Up), (0, Direction::Left)]), Some(Direction::Up));
        assert_eq!(s.update(&[(0, Direction::Left), (1, Direction::Up)]), Some(Direction::Up));
        // Releasing Up falls back to the still-held Left.
        assert_eq!(s.update(&[(0, Direction::Left)]), Some(Direction::Left));
        assert_eq!(s.update(&[]), None);
    }

    #[test]
    fn stick_changing_direction_counts_as_a_new_press() {
        let mut s = DirectionStack::<u8>::new();
        s.update(&[(0, Direction::Left), (9, Direction::Up)]);
        assert_eq!(s.update(&[(0, Direction::Left), (9, Direction::Right)]), Some(Direction::Right));
    }

    #[test]
    fn detects_controller_families() {
        assert_eq!(PadFamily::detect("DualSense Wireless Controller", Some(0x054c)), PadFamily::PlayStation);
        assert_eq!(PadFamily::detect("PS5 Controller", None), PadFamily::PlayStation);
        assert_eq!(PadFamily::detect("Xbox One Controller", None), PadFamily::Xbox);
        assert_eq!(PadFamily::detect("Xbox Wireless Controller", Some(0x045e)), PadFamily::Xbox);
        assert_eq!(PadFamily::detect("8BitDo Pro 2", Some(0x2dc8)), PadFamily::Other);
    }
}

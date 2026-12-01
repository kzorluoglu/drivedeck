//! Input: keyboard (and later the rotary knob) goes to the focused window, touch is turned into a
//! left click so the web UI and simple apps work without touch support. A few keys belong to the
//! system and never reach an app.

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    input::{
        keyboard::{keysyms, FilterResult},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::{Logical, Point, SERIAL_COUNTER},
};
use serde_json::json;

use super::state::DriveDeck;

const BTN_LEFT: u32 = 0x110;

enum SystemKey {
    /// Back to the shell, like the home button of a phone.
    Home,
    Quit,
    Vt(i32),
}

impl DriveDeck {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event } => self.on_key(event.key_code(), event.state(), event.time_msec()),
            InputEvent::PointerMotion { event } => {
                let screen = self.screen().to_f64();
                let mut pos = self.pointer_location + event.delta();
                pos.x = pos.x.clamp(screen.loc.x, screen.loc.x + screen.size.w - 1.0);
                pos.y = pos.y.clamp(screen.loc.y, screen.loc.y + screen.size.h - 1.0);
                self.cursor_visible = true;
                self.pointer_moved(pos, event.time_msec());
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let screen = self.screen();
                let pos = event.position_transformed(screen.size) + screen.loc.to_f64();
                self.cursor_visible = true;
                self.pointer_moved(pos, event.time_msec());
            }
            InputEvent::PointerButton { event } => self.pointer_button(event.button_code(), event.state(), event.time_msec()),
            InputEvent::PointerAxis { event } => {
                let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let amount = event
                        .amount(axis)
                        .unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0);
                    if amount != 0.0 {
                        frame = frame.value(axis, amount);
                        if let Some(discrete) = event.amount_v120(axis) {
                            frame = frame.v120(axis, discrete as i32);
                        }
                    } else if event.source() == AxisSource::Finger {
                        frame = frame.stop(axis);
                    }
                }
                let pointer = self.seat.get_pointer().expect("pointer");
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            // Touch as mouse: one finger, tap = click, drag = drag.
            InputEvent::TouchDown { event } => {
                self.cursor_visible = false;
                let screen = self.screen();
                let pos = event.position_transformed(screen.size) + screen.loc.to_f64();
                self.pointer_moved(pos, event.time_msec());
                self.pointer_button(BTN_LEFT, ButtonState::Pressed, event.time_msec());
            }
            InputEvent::TouchMotion { event } => {
                let screen = self.screen();
                let pos = event.position_transformed(screen.size) + screen.loc.to_f64();
                self.pointer_moved(pos, event.time_msec());
            }
            InputEvent::TouchUp { event } => self.pointer_button(BTN_LEFT, ButtonState::Released, event.time_msec()),
            _ => {}
        }
    }

    fn on_key(&mut self, code: smithay::input::keyboard::Keycode, key_state: KeyState, time: u32) {
        let keyboard = self.seat.get_keyboard().expect("keyboard");
        let action = keyboard.input::<SystemKey, _>(self, code, key_state, SERIAL_COUNTER.next_serial(), time, |_, mods, handle| {
            if key_state != KeyState::Pressed {
                return FilterResult::Forward;
            }
            let sym = handle.modified_sym().raw();
            if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12).contains(&sym) {
                return FilterResult::Intercept(SystemKey::Vt((sym - keysyms::KEY_XF86Switch_VT_1 + 1) as i32));
            }
            if mods.ctrl && mods.alt && sym == keysyms::KEY_BackSpace {
                return FilterResult::Intercept(SystemKey::Quit);
            }
            match sym {
                keysyms::KEY_XF86HomePage | keysyms::KEY_XF86Back | keysyms::KEY_Super_L | keysyms::KEY_Super_R => {
                    FilterResult::Intercept(SystemKey::Home)
                }
                _ => FilterResult::Forward,
            }
        });
        match action {
            Some(SystemKey::Home) => self.send_event(json!({ "event": "key", "key": "home" })),
            Some(SystemKey::Quit) => self.loop_signal.stop(),
            Some(SystemKey::Vt(vt)) => super::udev::change_vt(self, vt),
            None => {}
        }
    }

    fn pointer_moved(&mut self, pos: Point<f64, Logical>, time: u32) {
        self.pointer_location = pos;
        let under = self.surface_under(pos);
        let pointer = self.seat.get_pointer().expect("pointer");
        pointer.motion(self, under, &MotionEvent { location: pos, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
        self.schedule_render();
    }

    fn pointer_button(&mut self, button: u32, state: ButtonState, time: u32) {
        let serial = SERIAL_COUNTER.next_serial();
        let pointer = self.seat.get_pointer().expect("pointer");
        if state == ButtonState::Pressed && !pointer.is_grabbed() {
            // A tap decides where the knob goes: into the app or into the shell.
            let in_app = self.visible_app().map(|(_, a)| a.rect.to_f64().contains(self.pointer_location)).unwrap_or(false);
            let window = if in_app { self.visible_app().and_then(|(_, a)| a.window.clone()) } else { self.shell_window.clone() };
            if let Some(surface) = window.and_then(|w| w.toplevel().map(|t| t.wl_surface().clone())) {
                let keyboard = self.seat.get_keyboard().expect("keyboard");
                keyboard.set_focus(self, Some(surface), serial);
            }
        }
        pointer.button(self, &ButtonEvent { button, state: state.into(), serial, time });
        pointer.frame(self);
    }
}

use ironrdp::input::{MouseButton, MousePosition, Operation, Scancode, WheelRotations};

use crate::Input;

pub(crate) fn operations(input: Input, width: u16, height: u16) -> Vec<Operation> {
    let position = |x: u16, y: u16| {
        Operation::MouseMove(MousePosition {
            x: x.min(width - 1),
            y: y.min(height - 1),
        })
    };
    match input {
        Input::Key { code, pressed } => key(&code)
            .map(|key| {
                if pressed {
                    Operation::KeyPressed(key)
                } else {
                    Operation::KeyReleased(key)
                }
            })
            .into_iter()
            .collect(),
        Input::PointerMove { x, y } => vec![position(x, y)],
        Input::PointerButton {
            x,
            y,
            button,
            pressed,
        } => {
            let Some(button) = MouseButton::from_web_button(button) else {
                return Vec::new();
            };
            let button = if pressed {
                Operation::MouseButtonPressed(button)
            } else {
                Operation::MouseButtonReleased(button)
            };
            vec![position(x, y), button]
        }
        Input::Wheel {
            x,
            y,
            delta_x,
            delta_y,
        } => {
            let mut ops = vec![position(x, y)];
            for (is_vertical, delta) in [(true, -delta_y), (false, delta_x)] {
                if delta.is_finite() && delta != 0.0 {
                    let units = delta.abs().round().clamp(1.0, 255.0).copysign(delta);
                    ops.push(Operation::WheelRotations(WheelRotations {
                        is_vertical,
                        rotation_units: units as i16,
                    }));
                }
            }
            ops
        }
    }
}

fn key(code: &str) -> Option<Scancode> {
    // Windows identifies physical keys with IBM PC set 1 scan codes.
    let code = match code {
        "Escape" => 0x01,
        "Digit1" => 0x02,
        "Digit2" => 0x03,
        "Digit3" => 0x04,
        "Digit4" => 0x05,
        "Digit5" => 0x06,
        "Digit6" => 0x07,
        "Digit7" => 0x08,
        "Digit8" => 0x09,
        "Digit9" => 0x0a,
        "Digit0" => 0x0b,
        "Minus" => 0x0c,
        "Equal" => 0x0d,
        "Backspace" => 0x0e,
        "Tab" => 0x0f,
        "KeyQ" => 0x10,
        "KeyW" => 0x11,
        "KeyE" => 0x12,
        "KeyR" => 0x13,
        "KeyT" => 0x14,
        "KeyY" => 0x15,
        "KeyU" => 0x16,
        "KeyI" => 0x17,
        "KeyO" => 0x18,
        "KeyP" => 0x19,
        "BracketLeft" => 0x1a,
        "BracketRight" => 0x1b,
        "Enter" => 0x1c,
        "ControlLeft" => 0x1d,
        "KeyA" => 0x1e,
        "KeyS" => 0x1f,
        "KeyD" => 0x20,
        "KeyF" => 0x21,
        "KeyG" => 0x22,
        "KeyH" => 0x23,
        "KeyJ" => 0x24,
        "KeyK" => 0x25,
        "KeyL" => 0x26,
        "Semicolon" => 0x27,
        "Quote" => 0x28,
        "Backquote" => 0x29,
        "ShiftLeft" => 0x2a,
        "Backslash" => 0x2b,
        "KeyZ" => 0x2c,
        "KeyX" => 0x2d,
        "KeyC" => 0x2e,
        "KeyV" => 0x2f,
        "KeyB" => 0x30,
        "KeyN" => 0x31,
        "KeyM" => 0x32,
        "Comma" => 0x33,
        "Period" => 0x34,
        "Slash" => 0x35,
        "ShiftRight" => 0x36,
        "NumpadMultiply" => 0x37,
        "AltLeft" => 0x38,
        "Space" => 0x39,
        "CapsLock" => 0x3a,
        "F1" => 0x3b,
        "F2" => 0x3c,
        "F3" => 0x3d,
        "F4" => 0x3e,
        "F5" => 0x3f,
        "F6" => 0x40,
        "F7" => 0x41,
        "F8" => 0x42,
        "F9" => 0x43,
        "F10" => 0x44,
        "NumLock" => 0x45,
        "ScrollLock" => 0x46,
        "Numpad7" => 0x47,
        "Numpad8" => 0x48,
        "Numpad9" => 0x49,
        "NumpadSubtract" => 0x4a,
        "Numpad4" => 0x4b,
        "Numpad5" => 0x4c,
        "Numpad6" => 0x4d,
        "NumpadAdd" => 0x4e,
        "Numpad1" => 0x4f,
        "Numpad2" => 0x50,
        "Numpad3" => 0x51,
        "Numpad0" => 0x52,
        "NumpadDecimal" => 0x53,
        "IntlBackslash" => 0x56,
        "F11" => 0x57,
        "F12" => 0x58,
        "NumpadEnter" => 0xe01c,
        "ControlRight" => 0xe01d,
        "NumpadDivide" => 0xe035,
        "PrintScreen" => 0xe037,
        "AltRight" => 0xe038,
        "Home" => 0xe047,
        "ArrowUp" => 0xe048,
        "PageUp" => 0xe049,
        "ArrowLeft" => 0xe04b,
        "ArrowRight" => 0xe04d,
        "End" => 0xe04f,
        "ArrowDown" => 0xe050,
        "PageDown" => 0xe051,
        "Insert" => 0xe052,
        "Delete" => 0xe053,
        "MetaLeft" => 0xe05b,
        "MetaRight" => 0xe05c,
        "ContextMenu" => 0xe05d,
        _ => return None,
    };
    Some(Scancode::from_u16(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_modifiers_keep_their_side_and_pressed_state() {
        assert_eq!(key("ControlRight").unwrap().as_u16(), 0xe01d);
        assert_eq!(key("ControlLeft").unwrap().as_u16(), 0x001d);
        assert!(matches!(
            operations(Input::Key { code: "AltRight".to_owned(), pressed: false }, 12, 24).as_slice(),
            [Operation::KeyReleased(key)] if key.as_u16() == 0xe038
        ));
    }

    #[test]
    fn pointer_button_transmits_a_bounded_position_first() {
        assert!(matches!(
            operations(
                Input::PointerButton {
                    x: u16::MAX,
                    y: 3,
                    button: 0,
                    pressed: true
                },
                12,
                24
            )
            .as_slice(),
            [
                Operation::MouseMove(MousePosition { x: 11, y: 3 }),
                Operation::MouseButtonPressed(MouseButton::Left)
            ]
        ));
    }
}

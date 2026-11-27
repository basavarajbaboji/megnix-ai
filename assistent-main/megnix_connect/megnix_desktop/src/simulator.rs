use anyhow::{anyhow, Result};
use megnix_protocol::identity::PermissionSet;
use crate::inputs::{InputEvent, MouseButton, TouchPhase};

pub fn simulate_input(event: &InputEvent, permissions: &PermissionSet) -> Result<()> {
    // 1. Enforce permission gates
    match event {
        InputEvent::Keyboard { .. } | InputEvent::Clipboard { .. } => {
            if !permissions.control_keyboard {
                return Err(anyhow!("Security violation: permission 'control_keyboard' is denied"));
            }
        }
        InputEvent::MouseMove { .. } | InputEvent::MouseClick { .. } | InputEvent::Touch { .. } => {
            if !permissions.control_mouse {
                return Err(anyhow!("Security violation: permission 'control_mouse' is denied"));
            }
        }
    }

    // 2. Execute platform simulation
    #[cfg(target_os = "windows")]
    {
        simulate_input_win32(event)?;
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn simulate_input_win32(event: &InputEvent) -> Result<()> {
    use std::mem::size_of;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, KEYBDINPUT, MOUSEINPUT, INPUT_MOUSE, INPUT_KEYBOARD,
        KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE,
        MOUSEEVENTF_MOVE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, VIRTUAL_KEY,
    };

    let mut input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0::default(),
    };

    match event {
        InputEvent::Keyboard { key_code, is_down } => {
            input.r#type = INPUT_KEYBOARD;
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if !is_down {
                flags |= KEYEVENTF_KEYUP;
            }
            input.Anonymous.ki = KEYBDINPUT {
                wVk: VIRTUAL_KEY(*key_code),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            };
        }
        InputEvent::MouseMove { x_ratio, y_ratio } => {
            input.r#type = INPUT_MOUSE;
            let x = (x_ratio.clamp(0.0, 1.0) * 65535.0) as i32;
            let y = (y_ratio.clamp(0.0, 1.0) * 65535.0) as i32;
            input.Anonymous.mi = MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            };
        }
        InputEvent::MouseClick { button, is_down } => {
            input.r#type = INPUT_MOUSE;
            let flags = match (button, is_down) {
                (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
                (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
                (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
                (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
            };
            input.Anonymous.mi = MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            };
        }
        InputEvent::Touch { id: _, phase, x_ratio, y_ratio } => {
            input.r#type = INPUT_MOUSE;
            let x = (x_ratio.clamp(0.0, 1.0) * 65535.0) as i32;
            let y = (y_ratio.clamp(0.0, 1.0) * 65535.0) as i32;
            
            let flags = match phase {
                TouchPhase::Down => MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE | MOUSEEVENTF_LEFTDOWN,
                TouchPhase::Move => MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
                TouchPhase::Up => MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE | MOUSEEVENTF_LEFTUP,
            };
            input.Anonymous.mi = MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            };
        }
        InputEvent::Clipboard { .. } => {
            // Clipboard is handled via application layer clipboard managers (e.g. arboard)
        }
    }

    unsafe {
        let sent = SendInput(&[input], size_of::<INPUT>() as i32);
        if sent != 1 {
            return Err(anyhow!("Win32 SendInput failed to simulate event"));
        }
    }

    Ok(())
}

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_ESCAPE,
    VK_LWIN, VK_MENU, VK_RETURN, VK_SHIFT, VK_TAB, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

pub fn type_text(text: &str) {
    let mut inputs = Vec::new();

    // Convert string to UTF-16 so we can inject unicode directly without keyboard layout mapping dependencies
    for c in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: c,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });

        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: c,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }

    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn send_vk(vk: VIRTUAL_KEY) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: Default::default(),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn send_combo(modifiers: Vec<VIRTUAL_KEY>, key: VIRTUAL_KEY) {
    let mut inputs = Vec::new();

    // 1. Press modifiers
    for &mod_vk in modifiers.iter() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: mod_vk,
                    wScan: 0,
                    dwFlags: Default::default(),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }

    // 2. Press main key
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: Default::default(),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });

    // 3. Release main key
    inputs.push(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });

    // 4. Release modifiers (in reverse order)
    for &mod_vk in modifiers.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: mod_vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }

    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn parse_key(key_str: &str) -> Option<VIRTUAL_KEY> {
    match key_str.to_lowercase().as_str() {
        "ctrl" | "control" => Some(VK_CONTROL),
        "alt" => Some(VK_MENU),
        "shift" => Some(VK_SHIFT),
        "win" | "windows" | "cmd" | "command" => Some(VK_LWIN),
        "enter" | "return" => Some(VK_RETURN),
        "tab" => Some(VK_TAB),
        "esc" | "escape" => Some(VK_ESCAPE),
        "c" => Some(VK_C),
        "v" => Some(VK_V),
        "x" => Some(VIRTUAL_KEY(0x58)),
        "a" => Some(VIRTUAL_KEY(0x41)),
        "s" => Some(VIRTUAL_KEY(0x53)),
        "d" => Some(VIRTUAL_KEY(0x44)),
        "f" => Some(VIRTUAL_KEY(0x46)),
        "space" => Some(VIRTUAL_KEY(0x20)),
        "del" | "delete" => Some(VIRTUAL_KEY(0x2E)),
        "up" => Some(VIRTUAL_KEY(0x28)),    // VK_UP
        "down" => Some(VIRTUAL_KEY(0x26)),  // VK_DOWN
        "left" => Some(VIRTUAL_KEY(0x25)),  // VK_LEFT
        "right" => Some(VIRTUAL_KEY(0x27)), // VK_RIGHT
        _ => {
            // Try parse single chars (A-Z)
            if key_str.len() == 1 {
                let bytes = key_str.to_uppercase().into_bytes();
                if bytes[0] >= 0x41 && bytes[0] <= 0x5A {
                    // A-Z VK codes
                    return Some(VIRTUAL_KEY(bytes[0] as u16));
                }
            }
            None
        }
    }
}

pub fn move_mouse(x: i32, y: i32) -> bool {
    unsafe { SetCursorPos(x, y).is_ok() }
}

pub fn get_mouse_position() -> (i32, i32) {
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    (point.x, point.y)
}

fn send_mouse_input(
    flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
    mouse_data: u32,
) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn mouse_click(button: &str) {
    match button.to_lowercase().as_str() {
        "right" => {
            send_mouse_input(MOUSEEVENTF_RIGHTDOWN, 0);
            send_mouse_input(MOUSEEVENTF_RIGHTUP, 0);
        }
        "middle" => {
            send_mouse_input(MOUSEEVENTF_MIDDLEDOWN, 0);
            send_mouse_input(MOUSEEVENTF_MIDDLEUP, 0);
        }
        _ => {
            // Left click default
            send_mouse_input(MOUSEEVENTF_LEFTDOWN, 0);
            send_mouse_input(MOUSEEVENTF_LEFTUP, 0);
        }
    }
}

pub fn mouse_double_click(button: &str) {
    mouse_click(button);
    std::thread::sleep(std::time::Duration::from_millis(50));
    mouse_click(button);
}

pub fn mouse_drag(start_x: i32, start_y: i32, end_x: i32, end_y: i32) {
    move_mouse(start_x, start_y);
    std::thread::sleep(std::time::Duration::from_millis(50));
    send_mouse_input(MOUSEEVENTF_LEFTDOWN, 0);
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Animate drag smoothly over 10 steps so OS registers it gracefully
    for i in 1..=10 {
        let cur_x = start_x + ((end_x - start_x) * i) / 10;
        let cur_y = start_y + ((end_y - start_y) * i) / 10;
        move_mouse(cur_x, cur_y);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    send_mouse_input(MOUSEEVENTF_LEFTUP, 0);
}

pub fn mouse_scroll(lines: i32) {
    // WHEEL_DELTA is 120. Positive is up, negative is down.
    let amount = lines * 120;
    // Note: MOUSEEVENTF_WHEEL takes mouseData as a 32-bit integer, but it represents a signed 16-bit
    // integer delta, so we cast to u32 directly.
    send_mouse_input(MOUSEEVENTF_WHEEL, amount as u32);
}

// Helper for selecting all text
pub fn select_all() {
    send_combo(vec![VK_CONTROL], VIRTUAL_KEY(0x41)); // VK_A
}

pub fn simulate_copy() {
    send_combo(vec![VK_CONTROL], VK_C);
}

pub fn simulate_paste() {
    send_combo(vec![VK_CONTROL], VK_V);
}

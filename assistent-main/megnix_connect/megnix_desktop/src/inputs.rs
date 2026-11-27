use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InputEvent {
    Keyboard {
        key_code: u16,
        is_down: bool,
    },
    MouseMove {
        x_ratio: f32,
        y_ratio: f32,
    },
    MouseClick {
        button: MouseButton,
        is_down: bool,
    },
    Touch {
        id: u32,
        phase: TouchPhase,
        x_ratio: f32,
        y_ratio: f32,
    },
    Clipboard {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchPhase {
    Down,
    Move,
    Up,
}

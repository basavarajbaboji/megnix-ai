use serde_json::{json, Value};

pub fn plan_send_hi_to_mom() -> Vec<Value> {
    vec![
        json!({"action": "OpenApp", "name": "whatsapp"}),
        json!({"action": "Wait", "ms": 1000}),
        json!({"action": "ClickText", "target": "search"}),
        json!({"action": "Type", "text": "mom"}),
        json!({"action": "Wait", "ms": 500}),
        json!({"action": "ClickText", "target": "mom"}),
        json!({"action": "Wait", "ms": 300}),
        json!({"action": "Type", "text": "hi"}),
        json!({"action": "Press", "key": "enter"}),
    ]
}

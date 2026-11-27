#[derive(Debug, Clone, Copy)]
pub struct TtsProsody {
    pub rate: f32,
    pub pitch: f32,
    pub volume: f32,
}

impl Default for TtsProsody {
    fn default() -> Self {
        Self {
            rate: 1.0,
            pitch: 1.0,
            volume: 1.0,
        }
    }
}

impl TtsProsody {
    pub fn from_text(text: &str, base_speed: f32) -> Self {
        let value = text.trim();
        let lower = value.to_lowercase();
        let mut profile = Self::default();

        if value.is_empty() {
            return profile;
        }

        let is_question = value.ends_with('?');
        let is_excited = value.ends_with('!')
            || ["great", "awesome", "excellent", "nice", "perfect", "done"]
                .iter()
                .any(|word| lower.contains(word));
        let is_careful = [
            "sorry",
            "unfortunately",
            "careful",
            "warning",
            "failed",
            "error",
            "issue",
            "problem",
        ]
        .iter()
        .any(|word| lower.contains(word));

        if is_question {
            profile.pitch += 0.06;
        }
        if is_excited {
            profile.rate += 0.04;
            profile.pitch += 0.08;
        }
        if is_careful {
            profile.rate -= 0.06;
            profile.pitch -= 0.04;
        }
        if value.chars().count() > 180 {
            profile.rate -= 0.03;
        }

        profile.rate = (profile.rate * base_speed).clamp(0.75, 1.35);
        profile.pitch = profile.pitch.clamp(0.82, 1.18);
        profile.volume = profile.volume.clamp(0.75, 1.0);
        profile
    }

    pub fn edge_rate(self) -> String {
        let delta = ((self.rate - 1.0) * 100.0).round() as i32;
        format!("{:+}%", delta.clamp(-25, 25))
    }

    pub fn edge_pitch(self) -> String {
        let delta = ((self.pitch - 1.0) * 300.0).round() as i32;
        format!("{:+}Hz", delta.clamp(-60, 60))
    }
}

// Dedicated SSML Builder for Microsoft Speech & Edge Neural Services

pub struct SsmlBuilder {
    voice_name: String,
    rate: String,
    pitch: String,
    volume: String,
    style: Option<String>,
    role: Option<String>,
    text: String,
}

impl SsmlBuilder {
    pub fn new(voice_name: &str, text: &str) -> Self {
        Self {
            voice_name: voice_name.to_string(),
            rate: "0%".to_string(),
            pitch: "0Hz".to_string(),
            volume: "100%".to_string(),
            style: None,
            role: None,
            text: text.to_string(),
        }
    }

    pub fn with_rate(mut self, rate: &str) -> Self {
        self.rate = rate.to_string();
        self
    }

    pub fn with_pitch(mut self, pitch: &str) -> Self {
        self.pitch = pitch.to_string();
        self
    }

    pub fn with_volume(mut self, volume: &str) -> Self {
        self.volume = volume.to_string();
        self
    }

    pub fn with_style(mut self, style: Option<&str>) -> Self {
        self.style = style.map(|s| s.to_string());
        self
    }

    pub fn with_role(mut self, role: Option<&str>) -> Self {
        self.role = role.map(|r| r.to_string());
        self
    }

    pub fn build(&self) -> String {
        let escaped_text = self
            .text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;");

        let express_start = if let Some(ref style) = self.style {
            if let Some(ref role) = self.role {
                format!("<mstts:express-as style=\"{}\" role=\"{}\">", style, role)
            } else {
                format!("<mstts:express-as style=\"{}\">", style)
            }
        } else {
            String::new()
        };

        let express_end = if self.style.is_some() {
            "</mstts:express-as>"
        } else {
            ""
        };

        format!(
            r#"<speak version="1.0" xmlns="http://www.w3.org/2001/10/synthesis" xmlns:mstts="https://www.w3.org/2001/mstts" xml:lang="en-US">
  <voice name="{}">
    <prosody rate="{}" pitch="{}" volume="{}">
      {}{} {}
    </prosody>
  </voice>
</speak>"#,
            self.voice_name,
            self.rate,
            self.pitch,
            self.volume,
            express_start,
            escaped_text,
            express_end
        )
    }
}

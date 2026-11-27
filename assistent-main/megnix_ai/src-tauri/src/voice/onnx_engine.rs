#[derive(serde::Deserialize)]
pub struct OnnxTensorInput {
    pub name: String,
    pub data_type: String, // "i64" or "f32"
    pub dims: Vec<usize>,
    pub int_data: Option<Vec<i64>>,
    pub float_data: Option<Vec<f32>>,
}

#[cfg(not(target_arch = "x86"))]
mod inner_onnx {
    use super::*;
    use once_cell::sync::Lazy;
    use ort::ep::DirectMLExecutionProvider;
    use ort::session::Session;
    use ort::value::Value;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    pub static SESSION_CACHE: Lazy<Mutex<HashMap<String, Arc<Mutex<Session>>>>> =
        Lazy::new(|| Mutex::new(HashMap::new()));

    pub async fn get_or_load_session(model_path: &str) -> Result<Arc<Mutex<Session>>, String> {
        let mut cache = SESSION_CACHE.lock().await;
        if let Some(session) = cache.get(model_path) {
            return Ok(session.clone());
        }

        let session = match Session::builder()
            .map_err(|e| e.to_string())?
            .with_execution_providers([DirectMLExecutionProvider::default().build()])
            .map_err(|e| e.to_string())?
            .commit_from_file(model_path)
        {
            Ok(s) => {
                println!("[ONNX] Loaded model successfully. Inputs:");
                for (i, input) in s.inputs().iter().enumerate() {
                    println!(
                        "[ONNX]   Input {}: name={}, dtype={:?}",
                        i,
                        input.name(),
                        input.dtype()
                    );
                }
                s
            }
            Err(e) => {
                eprintln!(
                    "[ONNX] DirectML initialization failed, falling back to CPU: {}",
                    e
                );
                let s = Session::builder()
                    .map_err(|e| e.to_string())?
                    .commit_from_file(model_path)
                    .map_err(|e| e.to_string())?;
                println!("[ONNX] Loaded model successfully (CPU). Inputs:");
                for (i, input) in s.inputs().iter().enumerate() {
                    println!(
                        "[ONNX]   Input {}: name={}, dtype={:?}",
                        i,
                        input.name(),
                        input.dtype()
                    );
                }
                s
            }
        };

        let session_arc = Arc::new(Mutex::new(session));
        cache.insert(model_path.to_string(), session_arc.clone());
        Ok(session_arc)
    }

    pub fn inspect_session_style_shape(session: &Session) -> Option<Vec<i64>> {
        session
            .inputs()
            .iter()
            .find(|i| i.name() == "style" || i.name() == "ref_s")
            .and_then(|i| match i.dtype() {
                ort::value::ValueType::Tensor { shape, .. } => Some(shape.to_vec()),
                _ => None,
            })
    }

    async fn load_cpu_only_session(model_path: &str) -> Result<Arc<Mutex<Session>>, String> {
        let mut cache = SESSION_CACHE.lock().await;
        println!(
            "[ONNX] Loading CPU fallback session for model: {}",
            model_path
        );
        let s = Session::builder()
            .map_err(|e| e.to_string())?
            .commit_from_file(model_path)
            .map_err(|e| e.to_string())?;

        let session_arc = Arc::new(Mutex::new(s));
        cache.insert(model_path.to_string(), session_arc.clone());
        Ok(session_arc)
    }

    pub async fn run_onnx_inference_inner(
        model_path: String,
        inputs_data: Vec<OnnxTensorInput>,
    ) -> Result<Vec<f32>, String> {
        let session_lock = get_or_load_session(&model_path).await?;
        let expected_names: Vec<String> = {
            let session = session_lock.lock().await;
            session
                .inputs()
                .iter()
                .map(|input| input.name().to_string())
                .collect()
        };

        let mut run_error = None;
        let mut outputs_vec = None;

        {
            let mut session = session_lock.lock().await;
            let mut inputs_map = HashMap::new();
            let mut valid = true;

            for name in &expected_names {
                if name == "input" || name == "tokens" || name == "input_ids" {
                    if let Some(src) = inputs_data.iter().find(|i| i.data_type == "i64") {
                        if let Ok(value) =
                            Value::from_array((src.dims.clone(), src.int_data.clone().unwrap()))
                        {
                            inputs_map.insert(name.as_str(), value.into_dyn());
                        } else {
                            run_error = Some("Failed to construct token tensor".to_string());
                            valid = false;
                            break;
                        }
                    } else {
                        run_error = Some(format!(
                            "Model expects tokens input '{}' but none provided",
                            name
                        ));
                        valid = false;
                        break;
                    }
                } else if name == "style" || name == "ref_s" {
                    if let Some(src) = inputs_data.iter().find(|i| i.name == "style") {
                        if let Ok(value) =
                            Value::from_array((src.dims.clone(), src.float_data.clone().unwrap()))
                        {
                            inputs_map.insert(name.as_str(), value.into_dyn());
                        } else {
                            run_error = Some("Failed to construct style tensor".to_string());
                            valid = false;
                            break;
                        }
                    } else {
                        run_error = Some(format!(
                            "Model expects style input '{}' but none provided",
                            name
                        ));
                        valid = false;
                        break;
                    }
                } else if name == "speed" {
                    if let Some(src) = inputs_data.iter().find(|i| i.name == "speed") {
                        if let Ok(value) =
                            Value::from_array((src.dims.clone(), src.float_data.clone().unwrap()))
                        {
                            inputs_map.insert(name.as_str(), value.into_dyn());
                        } else {
                            run_error = Some("Failed to construct speed tensor".to_string());
                            valid = false;
                            break;
                        }
                    } else {
                        run_error = Some(format!(
                            "Model expects speed input '{}' but none provided",
                            name
                        ));
                        valid = false;
                        break;
                    }
                }
            }

            if valid {
                match session.run(inputs_map) {
                    Ok(outputs) => {
                        if let Some(output_value) = outputs.values().next() {
                            if let Ok((_shape, float_slice)) =
                                output_value.try_extract_tensor::<f32>()
                            {
                                outputs_vec = Some(float_slice.to_vec());
                            } else {
                                run_error = Some("Failed to extract output tensor".to_string());
                            }
                        } else {
                            run_error = Some("Model returned no outputs".to_string());
                        }
                    }
                    Err(e) => {
                        run_error = Some(e.to_string());
                    }
                }
            }
        }

        if let Some(err_msg) = run_error {
            if err_msg.contains("dml")
                || err_msg.contains("DirectML")
                || err_msg.contains("80070057")
                || err_msg.contains("ConvTranspose")
            {
                eprintln!(
                    "[ONNX] GPU DirectML execution failed: {}. Falling back to CPU session...",
                    err_msg
                );

                let cpu_session = load_cpu_only_session(&model_path).await?;
                let mut session_guard = cpu_session.lock().await;

                let mut inputs_map = HashMap::new();
                for name in &expected_names {
                    if name == "input" || name == "tokens" || name == "input_ids" {
                        let src = inputs_data
                            .iter()
                            .find(|i| i.data_type == "i64")
                            .ok_or_else(|| {
                                format!("Model expects tokens input '{}' but none provided", name)
                            })?;
                        let value =
                            Value::from_array((src.dims.clone(), src.int_data.clone().unwrap()))
                                .map_err(|e| e.to_string())?
                                .into_dyn();
                        inputs_map.insert(name.as_str(), value);
                    } else if name == "style" || name == "ref_s" {
                        let src =
                            inputs_data
                                .iter()
                                .find(|i| i.name == "style")
                                .ok_or_else(|| {
                                    format!(
                                        "Model expects style input '{}' but none provided",
                                        name
                                    )
                                })?;
                        let value =
                            Value::from_array((src.dims.clone(), src.float_data.clone().unwrap()))
                                .map_err(|e| e.to_string())?
                                .into_dyn();
                        inputs_map.insert(name.as_str(), value);
                    } else if name == "speed" {
                        let src =
                            inputs_data
                                .iter()
                                .find(|i| i.name == "speed")
                                .ok_or_else(|| {
                                    format!(
                                        "Model expects speed input '{}' but none provided",
                                        name
                                    )
                                })?;
                        let value =
                            Value::from_array((src.dims.clone(), src.float_data.clone().unwrap()))
                                .map_err(|e| e.to_string())?
                                .into_dyn();
                        inputs_map.insert(name.as_str(), value);
                    }
                }

                let outputs = session_guard
                    .run(inputs_map)
                    .map_err(|err| format!("CPU Fallback run failed: {}", err))?;
                let output_value = outputs.values().next().ok_or("Model returned no outputs")?;
                let (_shape, float_slice) = output_value
                    .try_extract_tensor::<f32>()
                    .map_err(|e| e.to_string())?;
                return Ok(float_slice.to_vec());
            } else {
                return Err(err_msg);
            }
        }

        outputs_vec.ok_or_else(|| "Failed to synthesize speech".to_string())
    }
}

#[cfg(not(target_arch = "x86"))]
pub use inner_onnx::{get_or_load_session, inspect_session_style_shape};

#[cfg(not(target_arch = "x86"))]
#[tauri::command]
pub async fn run_onnx_inference(
    model_path: String,
    inputs_data: Vec<OnnxTensorInput>,
) -> Result<Vec<f32>, String> {
    inner_onnx::run_onnx_inference_inner(model_path, inputs_data).await
}

#[cfg(target_arch = "x86")]
pub struct Session;

#[cfg(target_arch = "x86")]
pub async fn get_or_load_session(
    _model_path: &str,
) -> Result<std::sync::Arc<tokio::sync::Mutex<Session>>, String> {
    Err("ONNX runtime is disabled on 32-bit builds".to_string())
}

#[cfg(target_arch = "x86")]
pub fn inspect_session_style_shape(_session: &Session) -> Option<Vec<i64>> {
    None
}

#[cfg(target_arch = "x86")]
#[tauri::command]
pub async fn run_onnx_inference(
    _model_path: String,
    _inputs_data: Vec<OnnxTensorInput>,
) -> Result<Vec<f32>, String> {
    Err("ONNX inference is not available on 32-bit (x86) builds".to_string())
}

pub fn pcm_to_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for &sample in samples {
            let clamped = sample.max(-1.0).min(1.0);
            let sample_i16 = (clamped * 32767.0) as i16;
            writer.write_sample(sample_i16).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

pub fn load_pt_voice_style(
    voices_dir: &std::path::Path,
    style_name: &str,
) -> Result<Vec<f32>, String> {
    let pt_path = voices_dir.join(format!("{}.pt", style_name));
    if !pt_path.exists() {
        return Err(format!("Voice style file not found: {:?}", pt_path));
    }

    let file = std::fs::File::open(&pt_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;

    let target_name = format!("{}/data/0", style_name);
    let mut data_file = archive.by_name(&target_name).map_err(|e| e.to_string())?;

    let mut raw_bytes = Vec::new();
    use std::io::Read;
    data_file
        .read_to_end(&mut raw_bytes)
        .map_err(|e| e.to_string())?;

    if raw_bytes.len() % 4 != 0 {
        return Err("Invalid data file size in pt file".to_string());
    }

    let float_count = raw_bytes.len() / 4;
    let mut floats = vec![0.0f32; float_count];
    unsafe {
        std::ptr::copy_nonoverlapping(
            raw_bytes.as_ptr(),
            floats.as_mut_ptr() as *mut u8,
            raw_bytes.len(),
        );
    }

    Ok(floats)
}

pub fn load_vocab(
    model_dir: &std::path::Path,
) -> Result<std::collections::HashMap<String, i64>, String> {
    let config_path = model_dir.join("config.json");
    if !config_path.exists() {
        return Err(format!("Config file not found: {:?}", config_path));
    }
    let content = std::fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
    let config_val: serde_json::Value =
        serde_json::from_str(&content).map_err(|e| e.to_string())?;

    let vocab_obj = config_val
        .get("vocab")
        .ok_or("config.json missing 'vocab' object")?
        .as_object()
        .ok_or("'vocab' in config.json is not an object")?;

    let mut vocab = std::collections::HashMap::new();
    for (k, v) in vocab_obj {
        if let Some(id) = v.as_i64() {
            vocab.insert(k.clone(), id);
        }
    }
    Ok(vocab)
}

pub fn text_to_phonemes(text: &str) -> String {
    let mut phonemes = String::new();
    let clean_text = text.to_lowercase();
    let chars: Vec<char> = clean_text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // Check digraphs first
        if i + 1 < chars.len() {
            let digraph = format!("{}{}", chars[i], chars[i + 1]);
            match digraph.as_str() {
                "th" => {
                    phonemes.push('θ');
                    i += 2;
                    continue;
                }
                "sh" => {
                    phonemes.push('ʃ');
                    i += 2;
                    continue;
                }
                "ch" => {
                    phonemes.push('ʧ');
                    i += 2;
                    continue;
                }
                "ph" => {
                    phonemes.push('f');
                    i += 2;
                    continue;
                }
                "ng" => {
                    phonemes.push('ŋ');
                    i += 2;
                    continue;
                }
                "ee" => {
                    phonemes.push_str("iː");
                    i += 2;
                    continue;
                }
                "oo" => {
                    phonemes.push_str("uː");
                    i += 2;
                    continue;
                }
                "ou" => {
                    phonemes.push_str("aʊ");
                    i += 2;
                    continue;
                }
                "ea" => {
                    phonemes.push_str("iː");
                    i += 2;
                    continue;
                }
                "ai" => {
                    phonemes.push_str("eɪ");
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single characters mapping to approximate IPA phonemes used by Kokoro
        match chars[i] {
            'a' => phonemes.push('æ'),
            'b' => phonemes.push('b'),
            'c' => phonemes.push('k'),
            'd' => phonemes.push('d'),
            'e' => phonemes.push('ɛ'),
            'f' => phonemes.push('f'),
            'g' => phonemes.push('ɡ'),
            'h' => phonemes.push('h'),
            'i' => phonemes.push('i'),
            'j' => phonemes.push('ʤ'),
            'k' => phonemes.push('k'),
            'l' => phonemes.push('l'),
            'm' => phonemes.push('m'),
            'n' => phonemes.push('n'),
            'o' => phonemes.push('ɔ'),
            'p' => phonemes.push('p'),
            'q' => phonemes.push('k'),
            'r' => phonemes.push('ɹ'),
            's' => phonemes.push('s'),
            't' => phonemes.push('t'),
            'u' => phonemes.push('ʌ'),
            'v' => phonemes.push('v'),
            'w' => phonemes.push('w'),
            'x' => phonemes.push_str("ks"),
            'y' => phonemes.push('j'),
            'z' => phonemes.push('z'),
            ' ' => phonemes.push(' '),
            '.' | ',' | '!' | '?' | ';' | ':' => phonemes.push(chars[i]),
            _ => {}
        }
        i += 1;
    }
    phonemes
}

pub fn tokenize_phonemes(
    phonemes: &str,
    vocab: &std::collections::HashMap<String, i64>,
) -> Vec<i64> {
    let mut tokens = vec![0]; // Start padding token

    for c in phonemes.chars() {
        let c_str = c.to_string();
        if let Some(&id) = vocab.get(&c_str) {
            tokens.push(id);
        }
    }

    tokens.push(0); // End padding token
    tokens
}

use std::fs::File;
use std::io::Read;
use std::path::Path;

fn main() {
    let Some(arg_path) = std::env::args().nth(1) else {
        eprintln!("Usage: inspect_safetensors <path-to-model.safetensors>");
        return;
    };

    let path = Path::new(&arg_path);
    if !path.exists() {
        println!("File does not exist: {}", path.display());
        return;
    }

    let mut file = File::open(path).unwrap();
    let mut header_size_buf = [0u8; 8];
    file.read_exact(&mut header_size_buf).unwrap();
    let header_size = u64::from_le_bytes(header_size_buf) as usize;

    let mut header_buf = vec![0u8; header_size];
    file.read_exact(&mut header_buf).unwrap();
    let header_json = std::str::from_utf8(&header_buf).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(header_json).unwrap();

    if let Some(obj) = parsed.as_object() {
        for (name, value) in obj {
            if name.contains("text_projection")
                || name.contains("text_embed")
                || name.contains("codec_head")
                || name.contains("norm")
            {
                if let Some(shape) = value.get("shape") {
                    println!("{}: {:?}", name, shape);
                }
            }
        }
    }
}

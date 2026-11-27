use super::*;

fn caps(items: &[Capability]) -> HashSet<Capability> {
    items.iter().copied().collect()
}

#[test]
fn text_only_model_falls_back_for_image_attachment() {
    let capabilities = caps(&[Capability::Chat, Capability::Streaming]);

    let direct = model_supports_native_media(MediaType::Image, Some("png"), &capabilities);

    assert!(!direct);
}

#[test]
fn image_capable_model_sends_image_directly() {
    let capabilities = caps(&[Capability::Chat, Capability::ImageInput]);

    let direct = model_supports_native_media(MediaType::Image, Some("png"), &capabilities);

    assert!(direct);
}

#[test]
fn text_only_model_falls_back_for_audio_and_video_attachments() {
    let capabilities = caps(&[Capability::Chat, Capability::Streaming]);

    let audio_direct = model_supports_native_media(MediaType::Audio, Some("wav"), &capabilities);
    let video_direct = model_supports_native_media(MediaType::Video, Some("avi"), &capabilities);

    assert!(!audio_direct);
    assert!(!video_direct);
}

#[test]
fn audio_and_video_capable_models_send_media_directly() {
    let audio_capabilities = caps(&[Capability::Chat, Capability::AudioInput]);
    let video_capabilities = caps(&[Capability::Chat, Capability::VideoInput]);

    let audio_direct =
        model_supports_native_media(MediaType::Audio, Some("wav"), &audio_capabilities);
    let video_direct =
        model_supports_native_media(MediaType::Video, Some("avi"), &video_capabilities);

    assert!(audio_direct);
    assert!(video_direct);
}

#[test]
fn document_input_only_sends_pdf_directly() {
    let capabilities = caps(&[Capability::Chat, Capability::DocumentInput]);

    let pdf_direct = model_supports_native_media(MediaType::Document, Some("pdf"), &capabilities);
    let docx_direct = model_supports_native_media(MediaType::Document, Some("docx"), &capabilities);

    assert!(pdf_direct);
    assert!(!docx_direct);
}

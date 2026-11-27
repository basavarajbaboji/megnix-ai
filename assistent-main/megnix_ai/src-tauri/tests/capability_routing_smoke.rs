use megnix_ai_lib::media::media_router::model_supports_native_media;
use megnix_ai_lib::media::MediaType;
use megnix_ai_lib::Capability;
use std::collections::HashSet;

fn caps(items: &[Capability]) -> HashSet<Capability> {
    items.iter().copied().collect()
}

#[test]
fn text_only_cached_capabilities_force_image_fallback() {
    let capabilities = caps(&[Capability::Chat, Capability::Streaming]);

    let direct = model_supports_native_media(MediaType::Image, Some("png"), &capabilities);

    assert!(!direct);
}

#[test]
fn vision_cached_capabilities_send_image_directly() {
    let capabilities = caps(&[Capability::Chat, Capability::ImageInput]);

    let direct = model_supports_native_media(MediaType::Image, Some("png"), &capabilities);

    assert!(direct);
}

#[test]
fn text_only_cached_capabilities_force_audio_and_video_fallback() {
    let capabilities = caps(&[Capability::Chat, Capability::Streaming]);

    let audio_direct = model_supports_native_media(MediaType::Audio, Some("wav"), &capabilities);
    let video_direct = model_supports_native_media(MediaType::Video, Some("avi"), &capabilities);

    assert!(!audio_direct);
    assert!(!video_direct);
}

#[test]
fn audio_and_video_cached_capabilities_send_media_directly() {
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
fn document_cached_capabilities_send_only_pdf_directly() {
    let capabilities = caps(&[Capability::Chat, Capability::DocumentInput]);

    let pdf_direct = model_supports_native_media(MediaType::Document, Some("pdf"), &capabilities);
    let docx_direct = model_supports_native_media(MediaType::Document, Some("docx"), &capabilities);

    assert!(pdf_direct);
    assert!(!docx_direct);
}

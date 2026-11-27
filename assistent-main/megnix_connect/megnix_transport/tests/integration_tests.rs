use anyhow::Result;
use ed25519_dalek::{Signer, SigningKey};
use megnix_protocol::channel::Channel;
use megnix_protocol::envelope::EventEnvelope;
use megnix_protocol::events::EventType;
use megnix_transport::multiplexer::PriorityScheduler;
use megnix_transport::resume::{generate_resume_token, validate_resume_request, ResumeRequest};
use tokio::sync::mpsc;

#[tokio::test]
async fn test_priority_scheduling() -> Result<()> {
    let (socket_tx, mut socket_rx) = mpsc::unbounded_channel();
    let (scheduler, _handle) = PriorityScheduler::new(socket_tx);

    let mut env_data = EventEnvelope::new(
        "w-1".to_string(),
        "n-1".to_string(),
        Channel::Data,
        EventType::ChatEvent,
        vec![1],
    );
    env_data.event_id = "evt-data".to_string();

    let mut env_media = EventEnvelope::new(
        "w-1".to_string(),
        "n-1".to_string(),
        Channel::Media,
        EventType::StreamEvent,
        vec![2],
    );
    env_media.event_id = "evt-media".to_string();

    let mut env_input = EventEnvelope::new(
        "w-1".to_string(),
        "n-1".to_string(),
        Channel::Input,
        EventType::KeyboardInput,
        vec![3],
    );
    env_input.event_id = "evt-input".to_string();

    let mut env_ctrl = EventEnvelope::new(
        "w-1".to_string(),
        "n-1".to_string(),
        Channel::Control,
        EventType::Heartbeat,
        vec![4],
    );
    env_ctrl.event_id = "evt-ctrl".to_string();

    // Push from lowest priority to highest to ensure sorting occurs
    scheduler.push(Channel::Data, env_data)?;
    scheduler.push(Channel::Media, env_media)?;
    scheduler.push(Channel::Input, env_input)?;
    scheduler.push(Channel::Control, env_ctrl)?;

    // We expect Control (0) -> Input (1) -> Media (2) -> Data (3)
    let first = socket_rx.recv().await.unwrap();
    assert_eq!(first.channel, Channel::Control);
    assert_eq!(first.envelope.event_id, "evt-ctrl");

    let second = socket_rx.recv().await.unwrap();
    assert_eq!(second.channel, Channel::Input);
    assert_eq!(second.envelope.event_id, "evt-input");

    let third = socket_rx.recv().await.unwrap();
    assert_eq!(third.channel, Channel::Media);
    assert_eq!(third.envelope.event_id, "evt-media");

    let fourth = socket_rx.recv().await.unwrap();
    assert_eq!(fourth.channel, Channel::Data);
    assert_eq!(fourth.envelope.event_id, "evt-data");

    Ok(())
}

#[test]
fn test_session_resumption() -> Result<()> {
    let signing_key = SigningKey::from_bytes(&[3u8; 32]);
    let pub_key = signing_key.verifying_key();

    let token = generate_resume_token(7200);
    let sig = signing_key.sign(token.token.as_bytes());

    let req = ResumeRequest {
        session_resume_token: token,
        device_signature: sig.to_bytes().to_vec(),
    };

    let res = validate_resume_request(&req, &pub_key.to_bytes());
    assert!(res.is_ok());

    Ok(())
}

#[tokio::test]
async fn test_webrtc_signaling_and_media_streaming_integration() -> Result<()> {
    use megnix_protocol::events::{MediaSource, WebRtcSignal};
    use megnix_transport::media::{MediaFrame, MediaStreamSender};
    use tokio::sync::mpsc;

    // 1. WebRTC signaling payload test
    let signal = WebRtcSignal::Offer {
        sdp: "sdp-payload-data".to_string(),
    };
    let payload = serde_json::to_vec(&signal)?;

    let envelope = EventEnvelope::new(
        "w-123".to_string(),
        "n-desktop".to_string(),
        Channel::Control,
        EventType::WebRtcSignaling,
        payload,
    );

    assert_eq!(envelope.channel, Channel::Control);
    assert_eq!(envelope.event_type, EventType::WebRtcSignaling);

    let decoded_signal: WebRtcSignal = serde_json::from_slice(&envelope.payload)?;
    match decoded_signal {
        WebRtcSignal::Offer { sdp } => assert_eq!(sdp, "sdp-payload-data"),
        _ => panic!("Expected Offer signal"),
    }

    // 2. Stream transmission integration
    let (tx, mut rx) = mpsc::channel(10);
    let mut sender = MediaStreamSender::new(MediaSource::Monitor(1));
    sender.start(tx, 30)?;

    let frame = rx.recv().await.unwrap();
    assert_eq!(frame.source, MediaSource::Monitor(1));
    assert!(frame.width > 0);

    let frame_payload = serde_json::to_vec(&frame)?;
    let stream_envelope = EventEnvelope::new(
        "w-123".to_string(),
        "n-desktop".to_string(),
        Channel::Media,
        EventType::StreamEvent,
        frame_payload,
    );

    let decoded_frame: MediaFrame = serde_json::from_slice(&stream_envelope.payload)?;
    assert_eq!(decoded_frame.source, MediaSource::Monitor(1));
    assert_eq!(decoded_frame.sequence, frame.sequence);

    sender.stop();
    Ok(())
}

use anyhow::{anyhow, Result};
use megnix_protocol::channel::Channel;
use megnix_protocol::envelope::EventEnvelope;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{self, Sender, UnboundedReceiver, UnboundedSender};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportMessage {
    pub channel: Channel,
    pub envelope: EventEnvelope,
}

pub struct PriorityScheduler {
    queues: [Arc<Mutex<Vec<EventEnvelope>>>; 4],
    notify_tx: Sender<()>,
}

impl PriorityScheduler {
    pub fn new(socket_tx: UnboundedSender<TransportMessage>) -> (Self, tokio::task::JoinHandle<()>) {
        let queues = [
            Arc::new(Mutex::new(Vec::new())), // Control (0)
            Arc::new(Mutex::new(Vec::new())), // Input (1)
            Arc::new(Mutex::new(Vec::new())), // Media (2)
            Arc::new(Mutex::new(Vec::new())), // Data (3)
        ];

        let queues_clone = [
            queues[0].clone(),
            queues[1].clone(),
            queues[2].clone(),
            queues[3].clone(),
        ];

        let (notify_tx, mut notify_rx) = mpsc::channel::<()>(100);

        let handle = tokio::spawn(async move {
            loop {
                let mut message_found = false;
                
                // Scan queues in priority order: Control -> Input -> Media -> Data
                for (idx, queue) in queues_clone.iter().enumerate() {
                    let mut lock = queue.lock().unwrap();
                    if !lock.is_empty() {
                        let envelope = lock.remove(0);
                        let channel = match idx {
                            0 => Channel::Control,
                            1 => Channel::Input,
                            2 => Channel::Media,
                            _ => Channel::Data,
                        };
                        
                        let msg = TransportMessage { channel, envelope };
                        if socket_tx.send(msg).is_err() {
                            return; // Outbound socket receiver dropped
                        }
                        message_found = true;
                        break;
                    }
                }

                if !message_found {
                    if notify_rx.recv().await.is_none() {
                        return; // Tx side dropped
                    }
                }
            }
        });

        (Self { queues, notify_tx }, handle)
    }

    pub fn push(&self, channel: Channel, envelope: EventEnvelope) -> Result<()> {
        let idx = match channel {
            Channel::Control => 0,
            Channel::Input => 1,
            Channel::Media => 2,
            Channel::Data => 3,
        };

        self.queues[idx].lock().unwrap().push(envelope);
        let _ = self.notify_tx.try_send(());
        Ok(())
    }
}

pub struct Demultiplexer {
    input_tx: UnboundedSender<EventEnvelope>,
    control_tx: UnboundedSender<EventEnvelope>,
    media_tx: UnboundedSender<EventEnvelope>,
    data_tx: UnboundedSender<EventEnvelope>,
}

impl Demultiplexer {
    pub fn new() -> (
        Self,
        UnboundedReceiver<EventEnvelope>,
        UnboundedReceiver<EventEnvelope>,
        UnboundedReceiver<EventEnvelope>,
        UnboundedReceiver<EventEnvelope>,
    ) {
        let (input_tx, input_rx) = mpsc::unbounded_channel();
        let (control_tx, control_rx) = mpsc::unbounded_channel();
        let (media_tx, media_rx) = mpsc::unbounded_channel();
        let (data_tx, data_rx) = mpsc::unbounded_channel();

        (
            Self {
                input_tx,
                control_tx,
                media_tx,
                data_tx,
            },
            input_rx,
            control_rx,
            media_rx,
            data_rx,
        )
    }

    pub fn route(&self, msg: TransportMessage) -> Result<()> {
        let tx = match msg.channel {
            Channel::Input => &self.input_tx,
            Channel::Control => &self.control_tx,
            Channel::Media => &self.media_tx,
            Channel::Data => &self.data_tx,
        };

        tx.send(msg.envelope).map_err(|_| anyhow!("Target channel receiver dropped"))
    }
}

//! Typed engine notifications; the renderer supplies event-name forwarding only.
use prost::Message as _;
use serde::Serialize;
use weather_renderer_common::EngineEvent;
use weather_schema::{
    EngineStatus, EventKind, FetchLogEvent, RefreshEvent, WeatherSnapshot, WeatherSnapshotEvent,
};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuiEngineEvent {
    Weather {
        snapshot: Box<WeatherSnapshot>,
    },
    Status {
        status: EngineStatus,
    },
    Fetch {
        topic: String,
        event: FetchLogEvent,
    },
    Refresh {
        topic: String,
        event: RefreshEvent,
    },
    Log {
        level: &'static str,
        message: String,
    },
}

pub fn decode_engine_event(event: EngineEvent) -> Option<GuiEngineEvent> {
    match EventKind::try_from(event.envelope.kind).ok()? {
        EventKind::WeatherSnapshot => {
            WeatherSnapshotEvent::decode(event.envelope.payload.as_slice())
                .ok()?
                .snapshot
                .map(|snapshot| GuiEngineEvent::Weather {
                    snapshot: Box::new(snapshot),
                })
        }
        EventKind::EngineStatus => EngineStatus::decode(event.envelope.payload.as_slice())
            .ok()
            .map(|status| GuiEngineEvent::Status { status }),
        EventKind::FetchLog => FetchLogEvent::decode(event.envelope.payload.as_slice())
            .ok()
            .map(|decoded| GuiEngineEvent::Fetch {
                topic: event.topic,
                event: decoded,
            }),
        EventKind::Refresh => RefreshEvent::decode(event.envelope.payload.as_slice())
            .ok()
            .map(|decoded| GuiEngineEvent::Refresh {
                topic: event.topic,
                event: decoded,
            }),
        EventKind::Unspecified => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use weather_schema::EventEnvelope;

    fn event(kind: i32, payload: Vec<u8>) -> EngineEvent {
        EngineEvent {
            topic: "original-topic".into(),
            envelope: EventEnvelope {
                kind,
                payload,
                ..Default::default()
            },
        }
    }

    #[test]
    fn malformed_unknown_and_empty_weather_payloads_are_not_published() {
        assert!(decode_engine_event(event(999, vec![])).is_none());
        assert!(decode_engine_event(event(EventKind::EngineStatus as i32, vec![255])).is_none());
        assert!(
            decode_engine_event(event(
                EventKind::WeatherSnapshot as i32,
                WeatherSnapshotEvent { snapshot: None }.encode_to_vec()
            ))
            .is_none()
        );
    }

    #[test]
    fn fetch_and_refresh_keep_topics_and_status_is_typed() {
        assert!(
            matches!(decode_engine_event(event(EventKind::FetchLog as i32, FetchLogEvent::default().encode_to_vec())), Some(GuiEngineEvent::Fetch { topic, .. }) if topic == "original-topic")
        );
        assert!(
            matches!(decode_engine_event(event(EventKind::Refresh as i32, RefreshEvent::default().encode_to_vec())), Some(GuiEngineEvent::Refresh { topic, .. }) if topic == "original-topic")
        );
        assert!(
            matches!(decode_engine_event(event(EventKind::EngineStatus as i32, EngineStatus { ready: true, ..Default::default() }.encode_to_vec())), Some(GuiEngineEvent::Status { status }) if status.ready)
        );
    }
}

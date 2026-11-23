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

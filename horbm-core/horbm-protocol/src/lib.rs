// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! `galion-companion/1` wire frames.
//!
//! One companion core. Four surfaces: [`Surface::Desktop`], [`Surface::Phone`],
//! [`Surface::SmartTv`], [`Surface::Watch`]. JSON text only. No sockets, no
//! secrets, no PCM. The contract is `PROTOCOL.md`.

mod error;
mod limits;
mod types;
mod wire;

pub use error::ProtocolError;
pub use limits::{
    FORBIDDEN_KEYS, LATENCY_MS_MAX, MAX_ACTION_ID_CHARS, MAX_CARD_ID_CHARS, MAX_CODE_CHARS,
    MAX_FRAME_BYTES, MAX_MESSAGE_BYTES, MAX_PROVENANCE_BYTES, MAX_SESSION_ID_CHARS,
    MAX_SUMMARY_BYTES, MAX_TEXT_BYTES, MAX_VIEWPORT, SCHEMA,
};
pub use types::{
    AccentOklch, Capabilities, ClientFrame, Mode, ReplySource, Risk, ServerFrame, Surface,
    SurfaceMode, Viewport,
};
pub use wire::{
    decode_client, decode_client_bytes, decode_server, decode_server_bytes, encode_client,
    encode_client_bytes, encode_server, encode_server_bytes,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn hello() -> ClientFrame {
        ClientFrame::Hello {
            surface: Surface::Desktop,
            viewport: Viewport {
                width: 1280,
                height: 720,
            },
        }
    }

    fn reply_miss() -> ServerFrame {
        ServerFrame::Reply {
            text: "I don't know.".into(),
            surface_mode: SurfaceMode::Full,
            source: ReplySource::Miss,
            card_id: None,
            provenance: None,
            latency_ms: 12,
        }
    }

    #[test]
    fn schema_constant_is_galion_companion_1() {
        assert_eq!(SCHEMA, "galion-companion/1");
    }

    #[test]
    fn client_round_trip_every_variant() {
        let frames = [
            hello(),
            ClientFrame::Hello {
                surface: Surface::Phone,
                viewport: Viewport {
                    width: 390,
                    height: 844,
                },
            },
            ClientFrame::Hello {
                surface: Surface::SmartTv,
                viewport: Viewport {
                    width: 1920,
                    height: 1080,
                },
            },
            ClientFrame::Hello {
                surface: Surface::Watch,
                viewport: Viewport {
                    width: 198,
                    height: 242,
                },
            },
            ClientFrame::TextTurn {
                session_id: "s1".into(),
                text: "where is the kettle".into(),
            },
            ClientFrame::ActionConfirm {
                action_id: "a1".into(),
                approved: true,
            },
            ClientFrame::ActionConfirm {
                action_id: "a1".into(),
                approved: false,
            },
            ClientFrame::ResetSession,
            ClientFrame::Ping,
        ];
        for frame in frames {
            let raw = encode_client(&frame).expect("encode");
            assert!(raw.contains("\"schema\":\"galion-companion/1\""), "{raw}");
            let back = decode_client(&raw).expect("decode");
            assert_eq!(back, frame);
            let bytes = encode_client_bytes(&frame).expect("encode bytes");
            assert_eq!(decode_client_bytes(&bytes).expect("decode bytes"), frame);
        }
    }

    #[test]
    fn server_round_trip_every_variant() {
        let frames = [
            ServerFrame::Ready {
                capabilities: Capabilities {
                    text: true,
                    actions: true,
                    status: true,
                },
            },
            reply_miss(),
            ServerFrame::Reply {
                text: "The kettle is on the stove.".into(),
                surface_mode: SurfaceMode::Glance,
                source: ReplySource::Card,
                card_id: Some("kettle-1".into()),
                provenance: Some("local card".into()),
                latency_ms: 8,
            },
            ServerFrame::ActionPrompt {
                action_id: "a1".into(),
                summary: "Open the local note".into(),
                risk: Risk::Low,
            },
            ServerFrame::Status {
                mode: Mode::Idle,
                accent_oklch: AccentOklch::NEUTRAL,
            },
            ServerFrame::Status {
                mode: Mode::Speaking,
                accent_oklch: AccentOklch::EMPATHY,
            },
            ServerFrame::Error {
                code: "bad_frame".into(),
                message: "frame rejected".into(),
            },
            ServerFrame::Pong,
        ];
        for frame in frames {
            let raw = encode_server(&frame).expect("encode");
            assert!(raw.contains("\"schema\":\"galion-companion/1\""), "{raw}");
            let back = decode_server(&raw).expect("decode");
            let again = encode_server(&back).expect("re-encode");
            assert_eq!(again, raw);
            let bytes = encode_server_bytes(&frame).expect("encode bytes");
            let back_bytes = decode_server_bytes(&bytes).expect("decode bytes");
            assert_eq!(
                encode_server_bytes(&back_bytes).expect("re-encode bytes"),
                bytes
            );
        }
    }

    #[test]
    fn hello_json_matches_protocol_example() {
        let raw = encode_client(&hello()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["schema"], "galion-companion/1");
        assert_eq!(value["type"], "hello");
        assert_eq!(value["surface"], "desktop");
        assert_eq!(value["viewport"]["width"], 1280);
        assert_eq!(value["viewport"]["height"], 720);
    }

    #[test]
    fn rejects_wrong_schema_and_missing_schema() {
        let wrong = r#"{"schema":"galion-companion/2","type":"ping"}"#;
        assert_eq!(decode_client(wrong), Err(ProtocolError::Schema));
        let samantha = r#"{"schema":"galion-samantha-ws/1","type":"ping"}"#;
        assert_eq!(decode_client(samantha), Err(ProtocolError::Schema));
        let missing = r#"{"type":"ping"}"#;
        assert_eq!(decode_client(missing), Err(ProtocolError::Schema));
        let numeric = r#"{"schema":1,"type":"ping"}"#;
        assert_eq!(decode_client(numeric), Err(ProtocolError::Schema));
    }

    #[test]
    fn rejects_unknown_type_and_cross_direction() {
        let unknown = r#"{"schema":"galion-companion/1","type":"sing"}"#;
        assert_eq!(decode_client(unknown), Err(ProtocolError::UnknownType));
        let server_on_client = r#"{"schema":"galion-companion/1","type":"pong"}"#;
        assert_eq!(decode_client(server_on_client), Err(ProtocolError::UnknownType));
        let client_on_server = r#"{"schema":"galion-companion/1","type":"ping"}"#;
        assert_eq!(decode_server(client_on_server), Err(ProtocolError::UnknownType));
    }

    #[test]
    fn rejects_empty_oversize_and_non_object() {
        assert_eq!(decode_client(""), Err(ProtocolError::Empty));
        assert_eq!(decode_client_bytes(b""), Err(ProtocolError::Empty));
        let huge = "x".repeat(MAX_FRAME_BYTES + 1);
        assert_eq!(decode_client(&huge), Err(ProtocolError::TooLarge));
        assert_eq!(decode_client("[]"), Err(ProtocolError::NotObject));
        assert_eq!(decode_client("{"), Err(ProtocolError::Json));
        assert_eq!(decode_client_bytes(&[0xff, 0xfe]), Err(ProtocolError::NotUtf8));
    }

    #[test]
    fn rejects_unknown_fields_and_bad_hello() {
        let extra = r#"{"schema":"galion-companion/1","type":"ping","extra":true}"#;
        assert_eq!(decode_client(extra), Err(ProtocolError::Json));
        let bad_surface =
            r#"{"schema":"galion-companion/1","type":"hello","surface":"fridge","viewport":{"width":1,"height":1}}"#;
        assert_eq!(decode_client(bad_surface), Err(ProtocolError::Json));
        let zero = ClientFrame::Hello {
            surface: Surface::Phone,
            viewport: Viewport {
                width: 0,
                height: 100,
            },
        };
        assert_eq!(
            encode_client(&zero),
            Err(ProtocolError::InvalidField("viewport.width"))
        );
        let huge_view = r#"{"schema":"galion-companion/1","type":"hello","surface":"watch","viewport":{"width":20000,"height":10}}"#;
        assert_eq!(
            decode_client(huge_view),
            Err(ProtocolError::InvalidField("viewport.width"))
        );
    }

    #[test]
    fn rejects_empty_text_bad_id_and_oversize_text() {
        let empty_text = ClientFrame::TextTurn {
            session_id: "s1".into(),
            text: String::new(),
        };
        assert_eq!(
            encode_client(&empty_text),
            Err(ProtocolError::InvalidField("text"))
        );
        let bad_id = ClientFrame::TextTurn {
            session_id: "s 1".into(),
            text: "hi".into(),
        };
        assert_eq!(
            encode_client(&bad_id),
            Err(ProtocolError::InvalidField("session_id"))
        );
        let long = ClientFrame::TextTurn {
            session_id: "s1".into(),
            text: "a".repeat(MAX_TEXT_BYTES + 1),
        };
        assert_eq!(
            encode_client(&long),
            Err(ProtocolError::InvalidField("text"))
        );
    }

    #[test]
    fn rejects_secret_keys_on_the_wire() {
        let token = r#"{"schema":"galion-companion/1","type":"ping","token":"abc"}"#;
        assert_eq!(decode_client(token), Err(ProtocolError::SecretKey));
        let nested = r#"{"schema":"galion-companion/1","type":"hello","surface":"phone","viewport":{"width":10,"height":10},"pairing_token":"x"}"#;
        assert_eq!(decode_client(nested), Err(ProtocolError::SecretKey));
        let password = r#"{"schema":"galion-companion/1","type":"ready","capabilities":{"text":true,"actions":true,"status":true},"password":"x"}"#;
        assert_eq!(decode_server(password), Err(ProtocolError::SecretKey));
    }

    #[test]
    fn rejects_bad_status_and_reply_fields() {
        let nan = ServerFrame::Status {
            mode: Mode::Idle,
            accent_oklch: AccentOklch {
                l: f32::NAN,
                c: 0.0,
                h: 0.0,
            },
        };
        assert_eq!(
            encode_server(&nan),
            Err(ProtocolError::InvalidField("accent_oklch.l"))
        );
        let hue = r#"{"schema":"galion-companion/1","type":"status","mode":"idle","accent_oklch":{"l":0.5,"c":0.1,"h":360.0}}"#;
        assert_eq!(
            decode_server(hue),
            Err(ProtocolError::InvalidField("accent_oklch.h"))
        );
        let latency = ServerFrame::Reply {
            text: "ok".into(),
            surface_mode: SurfaceMode::Panel,
            source: ReplySource::Local,
            card_id: None,
            provenance: None,
            latency_ms: LATENCY_MS_MAX + 1,
        };
        assert_eq!(
            encode_server(&latency),
            Err(ProtocolError::InvalidField("latency_ms"))
        );
        let bad_code = ServerFrame::Error {
            code: "Bad-Frame".into(),
            message: "no".into(),
        };
        assert_eq!(
            encode_server(&bad_code),
            Err(ProtocolError::InvalidField("code"))
        );
    }

    #[test]
    fn ping_pong_are_exact() {
        assert_eq!(
            decode_client(r#"{"schema":"galion-companion/1","type":"ping"}"#).unwrap(),
            ClientFrame::Ping
        );
        assert_eq!(
            decode_server(r#"{"schema":"galion-companion/1","type":"pong"}"#).unwrap(),
            ServerFrame::Pong
        );
        assert_eq!(
            decode_client(r#"{"schema":"galion-companion/1","type":"reset_session"}"#).unwrap(),
            ClientFrame::ResetSession
        );
    }
}

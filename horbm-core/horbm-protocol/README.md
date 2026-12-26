# horbm-protocol

Perpetual Open MIT License. © 2026 Galion Labs.

Typed JSON frames for `galion-companion/1`. Any device surface (`Desktop`, `Phone`, `SmartTv`, `Watch`) talks to the one primary companion core with these frames. The crate serializes, deserializes, and rejects invalid frames. It does not open sockets, bind ports, or store secrets.

The wire contract is [`PROTOCOL.md`](PROTOCOL.md).

Default bind for a host that uses this schema is loopback (`127.0.0.1`). A phone, TV, or watch on the local LAN is an explicit pairing opt-in. Pairing secrets stay off the wire.

## Build and test (laptop)

This crate is its own Cargo workspace. From the repo root on the development laptop:

```bash
cargo test --manifest-path horbm-core/horbm-protocol/Cargo.toml
```

Cloud agents do not run that command. The laptop does.

## Credits

- [serde](https://github.com/serde-rs/serde) — MIT OR Apache-2.0
- [serde_json](https://github.com/serde-rs/json) — MIT OR Apache-2.0

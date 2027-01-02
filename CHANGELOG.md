# Changelog

All notable changes to this project are documented in this file.

## [Unreleased]

### Added

- `read_keyring_tunnels` gives the secure tunnels of a `.knxkeys` file with
  their passwords.
- `probe_gateway` describes a KNX IP interface and tries a UDP and a TCP tunnel
  to it, and a secure one if credentials are given.
  `GatewayProbe::connection_config` gives the configuration to connect with.

### Changed

- **Breaking:** `ConnectionConfig::individual_address` is optional. Unset, a
  tunnel uses the address the interface assigns and routing uses 15.15.250.
  A tunnel never requests a set address; it is only the fallback.
- **Breaking:** `Knx::individual_address` returns `None` while not connected.
- `Knx::stop` also closes the connection.
- With address management, the address the gateway assigned wins over the
  configured one.

## [0.7.1]

### Fixed

- `TunnelServer` gives every telegram of a client that client's tunnel
  address as its source, whatever the client wrote there.

## [0.7.0]

### Added

- Typed switch control with feedback, inversion, change subscriptions, optional read responses, and automatic off with passive addresses.
- Typed group controls with separate command, state, and passive addresses, and change tracking.
- Optional response-echo checks and response data for chunked property writes.
- Typed access to the latest cached group-address value.
- Typed group-address responses for applications that answer group reads.
- `TunnelServer::set_max_apdu_length` sets the advertised APDU limit.
- `TunnelServer::set_bus_connected` reports the application's bus status.
- Generic DPT identities for common bit, integer, and floating-point values.
- Read-only verification of standard and user memory ranges.
- Routing supports a configurable multicast group and port through
  `ConnectionConfig::routing_multicast` and `KnxBuilder::routing_multicast`.
- `ConnectionConfig::bind_device` restricts a tunnel to one network interface,
  for gateways that share an IP address behind different interfaces (Linux).

### Changed

- Interface-object scans reuse the first property response.
- Memory verification stops after the first mismatching chunk.
- Tunnel servers advertise a 15-byte APDU limit by default.
- Tunnel servers report unknown bus status until the application supplies it.
- **Breaking:** `DptType::sub` returns an optional subtype number.
- **Breaking:** `ConnectionConfig` has new `routing_multicast` and
  `bind_device` fields.

### Fixed

- Allow property writes at index zero for array resets.
- Preserve and acknowledge device-management indications during heartbeats.
- Reject property reads when an element cannot fit in the APDU limit.
- Reject out-of-range values in runtime DPT 1 and DPT 2 decoding.
- Reject out-of-range values in DPT 3 control decoding.
- Reconnect UDP tunnels when an incoming sequence gap persists for two seconds.
- `TunnelServer::disconnect_user` closes the sessions of one secure user and
  leaves everyone else connected.

### Security

- A secure `TunnelServer` slows down password guessing. After three failed
  attempts from one address for one user, each further attempt doubles the
  wait before the next is checked, up to five minutes.

## [0.6.1]

### Added

- `TunnelAccess` and `TunnelServer::set_access`: the application decides the
  secure users and their passwords, which tunnel address each connecting
  client gets, and which tunnel slots are reported. knust asks for every
  client and hands the address back when the client leaves. Without it the
  server works as before.

## [0.6.0]

### Added

- `TunnelAddresses` gives a `TunnelServer` its own device address next to
  the tunnel address clients get. Search and description responses report
  the device address, so clients find the server's credentials in a keyring.
- Description and extended search responses carry a Tunnelling Info DIB with
  the tunnel slot, and description responses the secure service families.
- `KeyringExport` writes a `<Devices>` entry with the device authentication
  code of each tunnel host, where ETS and xknx look for it.

### Changed

- **Breaking:** `TunnelServer::bind` and `bind_secure` take
  `impl Into<TunnelAddresses>`; an `IndividualAddress` still converts, but a
  bare `.parse()` argument now needs a type.

## [0.5.1]

### Added

- `KeyringExport` and `KeyringTunnel` write signed, ETS-compatible
  `.knxkeys` keyrings for KNX IP Secure tunnels. Passwords are encrypted
  with the keyring password; xknx and knust verify the result.
- `knust keyring` in knust-cli writes such a keyring, generating passwords
  that are not given.

## [0.5.0]

### Added

- `RefreshConfig` for `Knx::set_group_address_refresh`: besides the TTL it
  sets an answer timeout (default 5 s) and a listener. The listener gets one
  `RefreshEvent` per refresh read, `Answered` when a value arrives in time
  or `Unanswered { in_a_row }` when none does.
- `GroupAddressRegistry::set_refresh` and `expire_unanswered`.

### Changed

- **Breaking:** `Knx::set_group_address_refresh` takes a `RefreshConfig`
  instead of a `Duration`; use `RefreshConfig::new(ttl)`.
- **Breaking:** `GroupAddressRegistry::set_refresh_ttl` is removed; use
  `set_refresh`.

### Fixed

- An address nobody answers is refreshed once per TTL instead of on every
  refresh pass.

## [0.4.1]

### Fixed

- A lost gateway connection is retried until it succeeds or the client shuts
  down. The reconnect task used to give up after ten attempts.
- Each incoming frame is parsed once instead of twice, so `CEMI parsed` is
  logged once per telegram.

### Changed

- `BackoffConfig::default()` now has `max_attempts: 0` (retry without limit)
  and `max_delay_ms: 300_000` (five minutes). Set `max_attempts` to a
  positive number to limit the retries.

## [0.4.0]

### Added

- The `knust-cli` crate with the `knust` command, in a Cargo workspace with
  the library.
- `DptType::value_type`, `DptType::from_value_type` and
  `DptValue::value_type` for xknx-compatible value type names.
- `TariffActiveEnergyView` and runtime encode/parse for DPT 235.
- Standard `From`, `TryFrom`, and `FromStr` conversions for additional
  datapoint values and encoded payloads.

### Changed

- Incoming telegrams reuse the frame's payload buffer. Serialization writes
  directly into one buffer, and disabled logging skips message formatting.
- Group addresses reuse storage for same-size updates when the previous
  value is unshared. Subscribers keep their own stable snapshots.
- **Breaking:** the `application` module is now `client`
  (`knust::client::callbacks`, …). Root re-exports such as `knust::Knx` are
  unchanged.
- **Breaking:** the `knust` command moved to the `knust-cli` crate in a Cargo
  workspace. The library's `cli` feature and its `clap` and `if-addrs`
  dependencies are gone. Install with `cargo install knust-cli`.
- **Breaking:** the `memory` module is removed: `MemoryMonitor`,
  `MemoryStats`, `MemoryError`, `ConnectionPool`, `PerformanceOptimizer`,
  `Knx::memory_stats`, `Knx::performance_stats`, `Knx::force_cleanup`,
  `Knx::memory_within_bounds`, `Knx::memory_usage_percentage` and
  `KnxBuilder::memory_limit_mb`. It counted only in-flight frame bytes and
  freed nothing. `Knx::try_new_with_options` takes only `max_connections`.
  Received frames no longer pass through its async bookkeeping.
- **Breaking:** DPT modules are grouped by family and named after their
  content, for example `dpt::dali::battery_info` instead of `dpt::dpt246`.
  The types stay re-exported from `dpt`.
- **Breaking:** `DptRegistry` and `DptMetadata` are removed. Use
  `DptType::from_value_type` and `DptType::value_type` for value type names,
  and `DptType::decode_ref`, `DptType::encode` or the typed `DptValue` codecs.
- **Breaking:** `DptValue::VALUE_TYPE` is removed. The value type name is
  stored once on `DptType`; use `DptValue::value_type()` or
  `DptType::value_type()`.
- `DptPayload::from_view` keeps the DPT 18 learn bit, and DPT 18 encodes the
  plain `DptPayload::Scene` it produces for an activate command.
- DPT 235 (`TariffActiveEnergy`) decodes at runtime as its 6-byte wire value.
  Before, `DptType::decode_ref` required 8 bytes and always failed.
- Runtime DPT dispatch comes from one table in `dpt/table.rs`. Each DPT
  module owns its `decode_ref`, `encode` and `parse` code.
- **Breaking:** `KnxBuilder::auto_reconnect`, `LoggingConfig::set_protocol_events`
  and `LoggingConfig::set_hex_dump` take the enums `AutoReconnect`,
  `ProtocolEventLogging` and `HexDumpLogging` instead of `bool`.
- **Breaking:** `MessageCode`, `ServiceType`, `FunctionPropertyService`,
  `TpciFrame`, `GroupValueService`, `PropertyDataType`, `SceneCommand`,
  `MeteringValueUnit`, `ErrorClassSystem`, `OutgoingTelegrams`,
  `P2pAcknowledgement`, `WriteVerification`, `ProgrammingResponders`,
  `ProgrammingMode`, `RateLimitConfig`, `QueueConfig`, `HeartbeatConfig` and
  `ReceiveLimitConfig` are `#[non_exhaustive]`.
- Source layout follows the Google Rust style guide (flat module files,
  `expect` with context in tests, documented public fields).
- Runtime encoding validates date, time, scene, color coordinates, and
  four-byte float payloads instead of masking or narrowing invalid values.

- Runtime datapoint encoding rejects out-of-range integer and relative-control
  values instead of silently truncating them to the wire width.

- Relative color control wrappers use their explicit `new` constructors in
  place of `From`; encoding discards reserved bits in channel controls.

- `EcdhKeyPair::exchange` returns a `Result` and rejects peer public keys that
  produce an all-zero shared secret; secure session handshakes reject them too.

- `ConnectionRequestInfo` constructors use `new_with_tunnel` and
  `new_with_device_management`; `TunnellingAck` convenience constructors use
  `new_with_ok_status` and `new_with_sequence_error`.

- Tunnel constructors are named `new_with_udp`, `new_with_tcp`,
  `new_with_udp_and_timeout`, and `new_with_tcp_and_timeout`;
  `TelegramQueue::with_config` is now `new_with_config`.
- `Hpai::new_tcp_route_back` and `ConnectRequest::new_tcp_route_back` are now
  named `new_with_tcp_route_back`.
- `Hpai::route_back` and `ConnectRequest::new_route_back` are now named
  `new_with_route_back`.

- `IndividualAddress` implements `From<u16>` because every raw value is valid;
  its blanket `TryFrom<u16>` error type is now `Infallible`.

- Address component conversions use `GroupAddressParts` and
  `IndividualAddressParts` instead of unnamed three-element tuples.
  Conversion from `RawGroupAddress` to components is checked and rejects
  unchecked values outside the supported three-level address range.

- Use `DptPayload::from_view` to decode a borrowed datapoint view. This
  replaces the `From<DptView>` conversion, which could omit wire metadata.

- Use `TryFrom<u8>` for main and middle group components; out-of-range values
  now return an error instead of panicking during conversion.

- The `transport::rate_limit` module is now named `transport::rate_limiter`.
- The `transport::queue` module is now named `transport::telegram_queue`.
- The `heartbeat`, `receive_limiter`, and `routing` transport modules are now
  named `heartbeat_monitor`, `receive_rate_limiter`, and `routing_connection`.
- The `transport::device_management` module is now named
  `transport::device_management_connection`.
- The `transport::discovery` and `transport::server` modules are now named
  `transport::gateway_scanner` and `transport::tunnel_server`.
- The `security::session`, `protocol::profile`, and `protocol::tpci` modules
  are now named `secure_session`, `property_data_type`, and `tpci_frame`.

- `sha256_hash` returns a fixed 32-byte array instead of an allocated vector.

- `Dpt::encode` returns its owned bytes directly; encoding a validated wrapper
  does not fail.

- Scaling speed and scaling step-time datapoints use distinct value and payload types.

- Temperature setpoint shifts use distinct value, payload, and view types from
  absolute temperature setpoints; mismatched runtime payloads are rejected.

- KNX/IP headers and frames provide checked `try_new` constructors; oversized
  dynamic outgoing frames return an error instead of wrapping their length.

- Logging accessors omit the `get_` prefix.

- `KeyRing` lookup methods are now named `group_key`, `sequence_number`,
  and `tunnel_credentials`.

- Address `parts()` methods return named group or individual address components.

- Construct timer notifications with `TimerNotify::try_new`.

- `DptValue::value_range` returns an inclusive range instead of a tuple.

- Checked datapoint aliases expose only `try_new` for fallible construction.

- Fallible version, RF mode, and generic datapoint constructors now use `try_new`.

- Fallible structured datapoint constructors now use `try_new`.

- Fallible numeric and heating/cooling mode datapoint constructors now use
  `try_new`.

- Fallible character and string datapoint constructors now use `try_new`.

- Fallible scene and control datapoint constructors now use `try_new`.

- Fallible `TimeOfDay`, `Date`, and `DateTime` constructors use `try_new`
  and `try_new_with_flags`.

- Fallible `Knx`, `RoutingConnection`, and `GatewayScanner` constructors use
  `try_new` and `try_new_with_*` names.

- `TransportKind` is non-exhaustive so new transport kinds can be added.

- Create receive limiters with `ReceiveLimiterChannel::new`, which returns
  named `limiter` and `receiver` fields.

- Frame transport connection methods return `ConnectedFrameTransport` with
  named `transport` and `local_addr` fields.

- AES-CTR helpers return `CtrOutput` with named `payload` and `mac` fields.

- Group address snapshots return `GroupAddressBinding` records with named
  `address` and `dpt` fields instead of tuples.

- `CharacterView::as_string` and `StrView::as_string` are now named
  `to_text` to indicate that they decode and allocate an owned string.
- `register_group_addresses_from_ets` accepts iterators over borrowed entries;
  repeated addresses with different DPTs are rejected before registration.
- `ColorXYY::new_with_validity` and `TariffActiveEnergy::new_with_validity`
  take named validity records instead of adjacent boolean arguments.
- `SceneControl::try_new` takes `SceneCommand::Activate` or `SceneCommand::Learn`;
  use `scene_number()` and `command()` to inspect a value.
- `ControlDimming::try_new` and `ControlBlinds::try_new` take a `DimmingDirection`
  and `BlindsDirection` respectively instead of a boolean direction bit.
- `BinaryControl` and DPT 2 aliases use `ControlBit::Active` or
  `ControlBit::Inactive` for the control bit instead of a boolean. DPT 2
  aliases use `BinaryControlValue` in place of a positional pair.
- `GroupAddressConfig` is non-exhaustive; use `GroupAddressConfig::new` to
  construct one, then set its optional description if needed.
- `KeyringConfig::into_data_secure_keyring` and `into_data_secure_keyring_for`
  are now named `to_data_secure_keyring` and `to_data_secure_keyring_for`;
  both methods borrow the configuration and leave it available for reuse.
- The transport submodules `backoff`, `health`, and `router` are now named
  `jittered_backoff`, `connection_health`, and `frame_router`; their type
  re-exports from `knust::transport` remain available.
- `SecurityCredentials` is non-exhaustive; construct it with `new` and the
  optional builder methods.
- `TelegramType` is non-exhaustive; downstream matches must include a
  fallback for future telegram classifications.
- Extensible public error, connection, configuration, logging and datapoint
  enums are now `#[non_exhaustive]`. Downstream matches must include a fallback
  arm. Returned statistics, validation, discovery and registry snapshots are
  also non-exhaustive and can no longer be constructed using struct literals
  outside the crate.
- Decoded telegrams, heartbeat events, and validation error and warning
  records are non-exhaustive; downstream code must not construct or
  exhaustively destructure them.
- Group-address registry operations now panic after a registry lock is poisoned
  instead of using state that may have been left inconsistent by a panic.
- Generated datapoint aliases offer `try_new` for checked construction. Typed
  writes of invalid scene numbers, HVAC modes, or non-finite floating values now
  return an error instead of panicking or accepting an invalid value.
- `DPTSceneNumber`, `DPTHVACMode`, and `DPTHVACContrMode` use `try_new` and
  implement `TryFrom<u8>` in place of `From<u8>`; callers must handle invalid
  inputs.
- `DptInnerType` implementors now provide `try_new` instead of `new`, so
  callers can handle invalid representations without a panic.
- Point-to-point management APIs use `P2pAcknowledgement`, `ProgrammingMode`,
  and `WriteVerification` instead of boolean arguments for acknowledgement,
  programming-mode state, and optional write verification.
- Filtered telegram callback registration takes `OutgoingTelegrams::Include`
  or `OutgoingTelegrams::Exclude` in place of the outgoing-telegram boolean.
- Programming-mode address scans take `ProgrammingResponders` instead of a
  boolean. APCI callers select `PayloadEncoding` with
  `GroupValueService::encode_with_payload_encoding`.
- `ValidationResult::error_messages` and `warning_messages` return iterators
  of borrowed strings instead of allocating vectors of cloned messages.

## [0.3.0]

### Added

- An optional `knust` CLI with gateway discovery, raw and typed group reads,
  confirmed writes, and filtered monitoring. Install it with the `cli` feature.
- Typed group address subscriptions and many additional KNX datapoint codecs,
  including HVAC status and setpoints, DALI emergency lighting, metering, and weather.
- Connectionless and connected point-to-point management, including property and
  memory access, programming mode, and individual address assignment. Dedicated
  KNXnet/IP device-management channels support UDP, TCP, and IP Secure.
- Extended gateway discovery, unicast descriptions, and tunnel slot details.
  `TunnelServer` can answer unicast and multicast discovery requests.

### Changed

- The minimum supported Rust version is 1.89.
- Updated dependencies, including AES and Base64.
- `knust::GroupAddress<T>` binds an address to a datapoint type. Protocol-level
  addresses use `knust::protocol::RawGroupAddress`.
- Use `Knx::builder().tunnel(endpoint).connect().await` to open a ready-to-use
  client. The connection endpoint is a `SocketAddr`, and the timeout is a
  `Duration`. `state()` and `is_connected()` are synchronous.
- Typed writes wait for transmission and cEMI confirmation in tunnels. Use
  `enqueue_write()` when queue acceptance is enough. Unsent telegrams expire,
  and reconnecting continues with the next queued telegram.
- The high-level KNX IP Secure tunnel uses TCP and supports choosing the ETS
  user. Secure control and data frames are authenticated. Data Secure group
  traffic enforces configured keys and checks incoming replay counters.

### Fixed

- Improved tunnel reconnect and shutdown handling. Dropping the last server
  handle closes its listeners and idle streams.
- Corrected tunnel acknowledgments, channel ownership, and the use of
  gateway-assigned source addresses. Routing honors the selected IPv4 interface.
- Hardened cEMI and KNXnet/IP parsing and made ETS group-address imports atomic.

## [0.1.0]

Initial release.

### Features

- Async/await KNX/IP client built on tokio: Tunneling (UDP/TCP) and Routing
  (multicast) connections, gateway discovery, and automatic reconnection with
  configurable backoff.
- Zero-copy protocol parsing for KNXnet/IP frames, cEMI, and datapoint types
  (DPT 1 through 251) — enabled by default via the `dpt` feature.
- `ets` feature: ETS CSV group-address import.
- `secure` feature: KNX IP Secure session handshake (verified against real
  hardware), KNX Data Security group encryption (**experimental** — not
  yet verified against a reference implementation or real hardware; see
  `security::group` module docs), and KNX keyring (`.knxkeys`) parsing with
  configuration validation.
- `server` feature: act as a KNXnet/IP tunneling server (`TunnelServer`).
- Structured, typed error handling (`KnxError` and per-layer error types)
  with `# Errors`/`# Panics` documentation on the public API.
- Component-scoped logging, memory usage monitoring, and connection pooling.

### Known limitations

- No ETS project (`.knxproj`/XML) import; only ETS CSV group-address export
  and KNX keyring (`.knxkeys`) files are supported.
- Binary `.knxkeys` parsing is not implemented; only the XML export format
  is supported. Binary input returns a clear parse error.
- KNX Data Security (group encryption) is experimental; only KNX IP Secure
  (the session/transport layer) has been checked against real hardware.
- No generic TOML/JSON application-configuration format; only keyring file
  parsing is supported (see the `Configuration` type in `knust::config`).

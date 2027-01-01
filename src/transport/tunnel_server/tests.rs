use super::*;
use crate::protocol::address::{IndividualAddress as Ia, RawGroupAddress};
use crate::protocol::knxip::TunnellingFeature;
use crate::transport::tunnel::Tunnel;
use std::time::Duration;
use tokio::time;

async fn bind_server() -> Arc<TunnelServer> {
    TunnelServer::bind(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        Ia::new(1, 1, 240),
    )
    .await
    .expect("TunnelServer::bind(\"127.0.0.1:0\".parse().expect... should succeed")
}

async fn connected_client(server_addr: SocketAddr) -> Tunnel {
    let mut tunnel = Tunnel::new_with_udp(server_addr);
    tunnel
        .connect()
        .await
        .expect("tunnel.connect().await should succeed");
    tunnel
}

#[tokio::test]
async fn inherent_shutdown_state_tracks_lifecycle() {
    let server = bind_server().await;
    assert!(!server.is_shutdown());

    server.shutdown();

    assert!(server.is_shutdown());
}

#[tokio::test]
async fn stopping_server_releases_sockets_and_idle_streams() {
    for explicit_shutdown in [true, false] {
        let server = bind_server().await;
        let addr = server.local_addr();
        let tcp = connected_tcp_client(addr).await;
        let _udp = connected_client(addr).await;
        assert_eq!(server.client_count().await, 2);

        let retained = if explicit_shutdown {
            server.shutdown();
            Some(server)
        } else {
            drop(server);
            None
        };
        assert!(
            time::timeout(Duration::from_secs(1), tcp.recv_frame())
                .await
                .expect("value should be present")
                .is_err()
        );
        time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(rebound) = TunnelServer::bind(addr, Ia::new(1, 1, 240)).await {
                    rebound.shutdown();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("both listener sockets should be reusable");
        if let Some(server) = retained {
            assert_eq!(server.client_count().await, 0);
        }
    }
}

#[tokio::test]
async fn udp_channels_honor_split_control_and_data_endpoints() {
    let server = bind_server().await;
    let control = UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
    let data = UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
    let control_addr = control
        .local_addr()
        .expect("control.local_addr() should succeed");
    let data_addr = data.local_addr().expect("data.local_addr() should succeed");
    control
        .connect(server.local_addr())
        .await
        .expect("control.connect(server.local_addr()).await should succeed");
    data.connect(server.local_addr())
        .await
        .expect("data.connect(server.local_addr()).await should succeed");

    let request = ConnectRequest::new(control_addr, data_addr);
    let frame = KnxIpFrame::new(ServiceType::ConnectRequest, request.serialize()).serialize();
    control
        .send(&frame)
        .await
        .expect("control.send(&frame).await should succeed");
    let mut buf = [0; 1024];
    let len = time::timeout(Duration::from_secs(1), control.recv(&mut buf))
        .await
        .expect("time::timeout(Duration::from_secs(1), control.r... should succeed")
        .expect("time::timeout(Duration::from_secs(1), control.r... should succeed");
    let frame =
        KnxIpFrame::parse(&buf[..len]).expect("KnxIpFrame::parse(&buf[..len]) should succeed");
    assert_eq!(frame.header.service_type, ServiceType::ConnectResponse);
    let response = ConnectResponse::parse(&frame.body)
        .expect("ConnectResponse::parse(&frame.body) should succeed");
    assert_eq!(response.status, ConnectResponse::STATUS_OK);
    let id = response.channel_id;
    let data_link = ClientLink::Udp {
        socket: server.socket.clone(),
        peer_addr: data_addr,
    };
    let control_link = ClientLink::Udp {
        socket: server.socket.clone(),
        peer_addr: control_addr,
    };
    assert!(
        server
            .data_session(id, &data_link, ClientSessionKind::Tunnel)
            .await
            .is_some()
    );
    assert!(
        server
            .data_session(id, &control_link, ClientSessionKind::Tunnel)
            .await
            .is_none()
    );
    assert!(
        server
            .data_session(id, &data_link, ClientSessionKind::DeviceManagement)
            .await
            .is_none()
    );

    let request = ConnectionstateRequest::new(id, Hpai::new(control_addr));
    let frame =
        KnxIpFrame::new(ServiceType::ConnectionstateRequest, request.serialize()).serialize();
    control
        .send(&frame)
        .await
        .expect("control.send(&frame).await should succeed");
    let len = time::timeout(Duration::from_secs(1), control.recv(&mut buf))
        .await
        .expect("time::timeout(Duration::from_secs(1), control.r... should succeed")
        .expect("time::timeout(Duration::from_secs(1), control.r... should succeed");
    let frame =
        KnxIpFrame::parse(&buf[..len]).expect("KnxIpFrame::parse(&buf[..len]) should succeed");
    assert_eq!(
        frame.header.service_type,
        ServiceType::ConnectionstateResponse
    );
    assert_eq!(
        ConnectionstateResponse::parse(&frame.body)
            .expect("ConnectionstateResponse::parse(&frame.body) should succeed")
            .status,
        ConnectionstateResponse::STATUS_OK
    );
}

#[tokio::test]
async fn scanner_finds_multiple_knust_servers_by_multicast() {
    use crate::transport::GatewayScanner;
    use std::io::ErrorKind;

    let first = bind_server().await;
    let second = bind_server().await;
    for server in [&first, &second] {
        server
            .enable_multicast_discovery(Ipv4Addr::LOCALHOST)
            .expect("server .enable_multicast_discovery(Ipv4Addr::LO... should succeed");
    }
    let duplicate = first.enable_multicast_discovery(Ipv4Addr::LOCALHOST);
    assert!(matches!(
        duplicate,
        Err(crate::error::KnxError::Transport(TransportError::SocketError { source, .. }))
            if source.kind() == ErrorKind::AlreadyExists
    ));

    let scanner = GatewayScanner::try_new_with_interface(Ipv4Addr::LOCALHOST)
        .await
        .expect("GatewayScanner::try_new_with_interface(Ipv4Addr... should succeed");
    let gateways = scanner
        .discover(Duration::from_millis(250))
        .await
        .expect("scanner.discover(Duration::from_millis(250)).await should succeed");
    for server in [&first, &second] {
        let gateway = gateways
            .iter()
            .find(|gateway| gateway.addr == server.local_addr());
        assert_eq!(
            gateway.and_then(|gateway| gateway.individual_address),
            Some(server.individual_address)
        );
        assert_eq!(server.client_count().await, 0);
    }

    let listener = first
        .discovery_handle
        .lock()
        .expect("first .discovery_handle .lock() should succeed")
        .as_ref()
        .expect("first .discovery_handle .lock() .expect(\"first ... should succeed")
        .abort_handle();
    first.shutdown();
    time::timeout(Duration::from_secs(1), async {
        while !listener.is_finished() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("time::timeout(Duration::from_secs(1), async { w... should succeed");
    let gateways = scanner
        .discover(Duration::from_millis(250))
        .await
        .expect("scanner.discover(Duration::from_millis(250)).await should succeed");
    assert!(
        !gateways
            .iter()
            .any(|gateway| gateway.addr == first.local_addr())
    );
    assert!(
        gateways
            .iter()
            .any(|gateway| gateway.addr == second.local_addr())
    );
    assert!(
        first
            .enable_multicast_discovery(Ipv4Addr::LOCALHOST)
            .is_err()
    );
    second.shutdown();
}

fn test_telegram(payload: u8) -> Telegram {
    Telegram::received(
        Ia::new(1, 1, 5),
        RawGroupAddress::from_parts(1, 2, 3)
            .expect("RawGroupAddress::from_parts(1, 2, 3) should succeed"),
        TelegramType::GroupValueWrite,
        vec![payload],
    )
}

#[test]
fn server_serialization_preserves_individual_tpci() {
    use crate::protocol::knxip::{KnxIpFrame, TunnellingRequest};
    use crate::protocol::{Address, IndividualAddress, TpciFrame};

    for (telegram_type, tpci, apdu) in [
        (
            TelegramType::IndividualData,
            TpciFrame::DataConnected { sequence: 3 },
            vec![0x02, 0xC8],
        ),
        (
            TelegramType::IndividualControl,
            TpciFrame::Ack { sequence: 3 },
            vec![],
        ),
    ] {
        let mut telegram = Telegram::individual_data(IndividualAddress::new(1, 2, 3), apdu.clone());
        telegram.telegram_type = telegram_type;
        telegram.tpci = tpci.encode();
        let wire = build_tunnelling_frame_with_code(&telegram, 1, 0, MessageCode::LDataInd)
            .expect("build_tunnelling_frame_with_code(&telegram, 1, ... should succeed");
        let frame = KnxIpFrame::parse(&wire).expect("KnxIpFrame::parse(&wire) should succeed");
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        let cemi = CemiFrame::parse(&request.raw_cemi)
            .expect("CemiFrame::parse(&request.raw_cemi) should succeed");
        assert_eq!(
            cemi.dest_addr,
            Address::Individual(IndividualAddress::new(1, 2, 3))
        );
        assert_eq!(cemi.tpci, tpci.encode());
        assert_eq!(cemi.apci_data, apdu);
    }
}

#[cfg(feature = "dpt")]
#[test]
fn octet_server_frames_preserve_full_octets_and_service() {
    use crate::protocol::dpt::{DptValue, Scaling};
    let address = crate::protocol::address::RawGroupAddress::try_from_raw(0x1234)
        .expect("crate::protocol::address::RawGroupAddress::try_... should succeed");
    for byte in 0..=u8::MAX {
        let value =
            Scaling::from_bytes(&[byte]).expect("Scaling::from_bytes(&[byte]) should succeed");
        for telegram in [
            Telegram::group_write_value(address, value.clone())
                .expect("Telegram::group_write_value(address, value.clon... should succeed"),
            Telegram::group_response_value(address, value)
                .expect("Telegram::group_response_value(address, value) should succeed"),
        ] {
            let wire = build_tunnelling_frame_with_code(&telegram, 1, 0, MessageCode::LDataInd)
                .expect("build_tunnelling_frame_with_code(&telegram, 1, ... should succeed");
            let frame = KnxIpFrame::parse(&wire).expect("KnxIpFrame::parse(&wire) should succeed");
            let request = TunnellingRequest::parse(&frame.body)
                .expect("TunnellingRequest::parse(&frame.body) should succeed");
            let received = parse_cemi_to_telegram(&request.raw_cemi)
                .expect("parse_cemi_to_telegram(&request.raw_cemi) should succeed");
            assert_eq!(received.payload, [byte]);
            assert!(!received.compact_payload);
            assert_eq!(received.telegram_type, telegram.telegram_type);
        }
    }
}

/// The client acks the next `TunnellingRequest` it receives (mirrors what a
/// real tunneling client does when the server sends it a telegram).
async fn client_ack_next(tunnel: &Tunnel) {
    let data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    let frame = KnxIpFrame::parse(&data).expect("KnxIpFrame::parse(&data) should succeed");
    assert_eq!(frame.header.service_type, ServiceType::TunnellingRequest);
    let req = TunnellingRequest::parse(&frame.body)
        .expect("TunnellingRequest::parse(&frame.body) should succeed");
    let ack = TunnellingAck::new_with_ok_status(req.communication_channel_id, req.sequence_counter);
    let ack_frame = KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize();
    tunnel
        .send_frame(&ack_frame)
        .await
        .expect("tunnel.send_frame(&ack_frame).await should succeed");
}

#[tokio::test]
async fn connect_handshake_assigns_channel_id() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    assert!(tunnel.is_connected());
    // Give the server's dispatch loop a moment to record the session.
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 1);
}

#[tokio::test]
async fn client_write_reaches_server_subscribe() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    let mut rx = server.subscribe();

    let frame = build_tunnelling_frame(
        &test_telegram(1),
        tunnel.channel_id(),
        tunnel.next_sequence(),
    )
    .expect("build_tunnelling_frame( &test_telegram(1), tunn... should succeed");
    tunnel
        .send_frame(&frame)
        .await
        .expect("tunnel.send_frame(&frame).await should succeed");

    let received = time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("time::timeout(Duration::from_secs(1), rx.recv()... should succeed")
        .expect("time::timeout(Duration::from_secs(1), rx.recv()... should succeed");
    assert_eq!(received.payload, vec![1]);

    // Server should have replied with an ack.
    let ack_data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    let ack_frame =
        KnxIpFrame::parse(&ack_data).expect("KnxIpFrame::parse(&ack_data) should succeed");
    assert_eq!(ack_frame.header.service_type, ServiceType::TunnellingAck);
}

#[tokio::test]
async fn server_send_reaches_connected_client() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    let (send_result, ()) = tokio::join!(server.send(test_telegram(9)), client_ack_next(&tunnel));
    send_result.expect("send_result should succeed");
}

#[tokio::test]
async fn server_ignores_tunnelling_ack_with_wrong_sequence() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    let client = async {
        let first = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
            .await
            .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
            .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
        let first_frame =
            KnxIpFrame::parse(&first).expect("KnxIpFrame::parse(&first) should succeed");
        let first_request = TunnellingRequest::parse(&first_frame.body)
            .expect("TunnellingRequest::parse(&first_frame.body) should succeed");
        let wrong_ack = TunnellingAck::new_with_ok_status(
            first_request.communication_channel_id,
            first_request.sequence_counter.wrapping_add(1),
        );
        tunnel
            .send_frame(
                &KnxIpFrame::new(ServiceType::TunnellingAck, wrong_ack.serialize()).serialize(),
            )
            .await
            .expect("tunnel .send_frame( &KnxIpFrame::new(ServiceTyp... should succeed");

        let retry = time::timeout(Duration::from_secs(2), tunnel.recv_frame())
            .await
            .expect("time::timeout(Duration::from_secs(2), tunnel.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), tunnel.re... should succeed");
        let retry_frame =
            KnxIpFrame::parse(&retry).expect("KnxIpFrame::parse(&retry) should succeed");
        let retry_request = TunnellingRequest::parse(&retry_frame.body)
            .expect("TunnellingRequest::parse(&retry_frame.body) should succeed");
        assert_eq!(
            retry_request.sequence_counter,
            first_request.sequence_counter
        );
        assert_eq!(retry_request.raw_cemi, first_request.raw_cemi);

        let ack = TunnellingAck::new_with_ok_status(
            retry_request.communication_channel_id,
            retry_request.sequence_counter,
        );
        tunnel
            .send_frame(&KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize())
            .await
            .expect("tunnel .send_frame( &KnxIpFrame::new(ServiceTyp... should succeed");
    };

    let (sent, ()) = tokio::join!(server.send(test_telegram(10)), client);
    sent.expect("sent should succeed");
}

#[tokio::test]
async fn heartbeat_round_trip() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    tunnel
        .send_connectionstate_request()
        .await
        .expect("tunnel.send_connectionstate_request().await should succeed");
    let data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    let frame = KnxIpFrame::parse(&data).expect("KnxIpFrame::parse(&data) should succeed");
    assert_eq!(
        frame.header.service_type,
        ServiceType::ConnectionstateResponse
    );
    let resp = ConnectionstateResponse::parse(&frame.body)
        .expect("ConnectionstateResponse::parse(&frame.body) should succeed");
    assert!(resp.is_success());
}

#[tokio::test]
async fn disconnect_removes_session() {
    let server = bind_server().await;
    let mut tunnel = connected_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 1);

    tunnel.disconnect().await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 0);
}

#[tokio::test]
async fn multiple_clients_get_distinct_channel_ids() {
    let server = bind_server().await;
    let tunnel_a = connected_client(server.local_addr()).await;
    let tunnel_b = connected_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    assert_ne!(tunnel_a.channel_id(), tunnel_b.channel_id());
    assert_eq!(server.client_count().await, 2);
}

// --- TCP: same dispatch path, different acceptor ---

async fn connected_tcp_client(server_addr: SocketAddr) -> Tunnel {
    let mut tunnel = Tunnel::new_with_tcp(server_addr);
    tunnel
        .connect()
        .await
        .expect("tunnel.connect().await should succeed");
    tunnel
}

#[tokio::test]
async fn tcp_connect_handshake_assigns_channel_id() {
    let server = bind_server().await;
    let tunnel = connected_tcp_client(server.local_addr()).await;
    assert!(tunnel.is_connected());
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 1);
}

#[tokio::test]
async fn tcp_client_write_reaches_server_subscribe() {
    let server = bind_server().await;
    let tunnel = connected_tcp_client(server.local_addr()).await;
    let mut rx = server.subscribe();

    let frame = build_tunnelling_frame(
        &test_telegram(2),
        tunnel.channel_id(),
        tunnel.next_sequence(),
    )
    .expect("build_tunnelling_frame( &test_telegram(2), tunn... should succeed");
    tunnel
        .send_frame(&frame)
        .await
        .expect("tunnel.send_frame(&frame).await should succeed");

    let received = time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("time::timeout(Duration::from_secs(1), rx.recv()... should succeed")
        .expect("time::timeout(Duration::from_secs(1), rx.recv()... should succeed");
    assert_eq!(received.payload, vec![2]);

    let confirmation = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    let frame =
        KnxIpFrame::parse(&confirmation).expect("KnxIpFrame::parse(&confirmation) should succeed");
    assert_eq!(frame.header.service_type, ServiceType::TunnellingRequest);
    let request = TunnellingRequest::parse(&frame.body)
        .expect("TunnellingRequest::parse(&frame.body) should succeed");
    assert_eq!(
        CemiFrame::parse(&request.raw_cemi)
            .expect("CemiFrame::parse(&request.raw_cemi) should succeed")
            .message_code,
        MessageCode::LDataCon
    );
}

#[tokio::test]
async fn tcp_server_send_reaches_connected_client() {
    let server = bind_server().await;
    let tunnel = connected_tcp_client(server.local_addr()).await;
    let mut invalid = test_telegram(11);
    invalid.payload.resize(256, 11);
    assert!(matches!(
        server.send(invalid).await,
        Err(crate::error::KnxError::Protocol(
            crate::error::ProtocolError::InvalidFrame { .. }
        ))
    ));
    assert_eq!(server.client_count().await, 1);

    time::timeout(Duration::from_millis(500), server.send(test_telegram(11)))
        .await
        .expect("time::timeout(Duration::from_millis(500), serve... should succeed")
        .expect("time::timeout(Duration::from_millis(500), serve... should succeed");
    let data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    let frame = KnxIpFrame::parse(&data).expect("KnxIpFrame::parse(&data) should succeed");
    assert_eq!(frame.header.service_type, ServiceType::TunnellingRequest);
    let request = TunnellingRequest::parse(&frame.body)
        .expect("TunnellingRequest::parse(&frame.body) should succeed");
    assert_eq!(
        parse_cemi_to_telegram(&request.raw_cemi)
            .expect("parse_cemi_to_telegram(&request.raw_cemi) should succeed")
            .payload,
        vec![11]
    );
}

#[tokio::test]
async fn tcp_heartbeat_round_trip() {
    let server = bind_server().await;
    let tunnel = connected_tcp_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    tunnel
        .send_connectionstate_request()
        .await
        .expect("tunnel.send_connectionstate_request().await should succeed");
    let data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    let frame = KnxIpFrame::parse(&data).expect("KnxIpFrame::parse(&data) should succeed");
    assert_eq!(
        frame.header.service_type,
        ServiceType::ConnectionstateResponse
    );
    let resp = ConnectionstateResponse::parse(&frame.body)
        .expect("ConnectionstateResponse::parse(&frame.body) should succeed");
    assert!(resp.is_success());
}

#[tokio::test]
async fn tcp_disconnect_removes_session() {
    let server = bind_server().await;
    let mut tunnel = connected_tcp_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 1);

    tunnel.disconnect().await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 0);
}

#[tokio::test]
async fn device_management_server_serves_udp_and_tcp_clients() {
    use crate::protocol::cemi::CemiPropertyInfo;
    use crate::transport::DeviceManagementConnection;

    struct Handler;

    impl DeviceManagementHandler for Handler {
        fn read_property(&self, property: CemiPropertyInfo) -> std::result::Result<Vec<u8>, u8> {
            if property.property_id == 2 {
                Ok(vec![0x42])
            } else {
                Err(0x01)
            }
        }

        fn write_property(
            &self,
            property: CemiPropertyInfo,
            data: &[u8],
        ) -> std::result::Result<(), u8> {
            if property.property_id == 2 && data == [0x12, 0x34] {
                Ok(())
            } else {
                Err(0x01)
            }
        }
    }

    let server = bind_server().await;
    server
        .set_device_management_handler(Arc::new(Handler))
        .await;
    let gateway = server.local_addr();

    for tcp in [false, true] {
        let mut connection = if tcp {
            DeviceManagementConnection::connect_tcp(gateway, Duration::from_secs(2))
                .await
                .expect("DeviceManagementConnection::connect_tcp(gateway... should succeed")
        } else {
            DeviceManagementConnection::connect(
                gateway,
                "127.0.0.1:0"
                    .parse()
                    .expect("\"127.0.0.1:0\".parse() should succeed"),
                Duration::from_secs(2),
            )
            .await
            .expect("DeviceManagementConnection::connect( gateway, \"... should succeed")
        };
        let property = CemiPropertyInfo {
            object_type: 0x0011,
            object_instance: 1,
            property_id: 2,
            number_of_elements: 1,
            start_index: 1,
        };
        time::timeout(Duration::from_millis(500), server.send(test_telegram(11)))
            .await
            .expect("time::timeout(Duration::from_millis(500), serve... should succeed")
            .expect("time::timeout(Duration::from_millis(500), serve... should succeed");
        assert_eq!(
            connection
                .read_property(property, Duration::from_secs(2))
                .await
                .expect("value should be present"),
            [0x42]
        );
        time::timeout(
            Duration::from_secs(1),
            connection.write_property(property, &[0x12, 0x34], Duration::from_secs(2)),
        )
        .await
        .expect("a second request should not wait for a TCP acknowledgement")
        .expect("connection .write_property(property, &[0x12, 0x... should succeed");
        connection
            .disconnect(Duration::from_secs(2))
            .await
            .expect("connection.disconnect(Duration::from_secs(2)).a... should succeed");
    }

    server.shutdown();
}

#[tokio::test]
async fn tcp_stream_close_removes_session_without_explicit_disconnect() {
    let server = bind_server().await;
    let tunnel = connected_tcp_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 1);

    drop(tunnel); // closes the TCP stream without sending DisconnectRequest
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(server.client_count().await, 0);
}

#[tokio::test]
async fn udp_and_tcp_clients_share_the_channel_id_pool() {
    let server = bind_server().await;
    let udp_tunnel = connected_client(server.local_addr()).await;
    let tcp_tunnel = connected_tcp_client(server.local_addr()).await;
    tokio::time::sleep(Duration::from_millis(20)).await;

    assert_ne!(udp_tunnel.channel_id(), tcp_tunnel.channel_id());
    assert_eq!(server.client_count().await, 2);
}

// --- KNX IP Secure: real Tunnel::connect_secure against a secure TunnelServer.
//
// `Tunnel::send_frame`/`recv_frame` already transparently encrypt/decrypt
// once `connect_secure` succeeds, so the plaintext test helpers
// (`build_tunnelling_frame`, `client_ack_next`) work unchanged here too.

#[cfg(feature = "secure")]
use crate::transport::SecurityConfig;

#[cfg(feature = "secure")]
fn matching_security_configs(
    device_auth_password: String,
    user_password: String,
) -> (SessionConfig, SecurityConfig) {
    let server_config = SessionConfig {
        user_id: 1,
        user_password: user_password.clone(),
        device_auth_password: Some(device_auth_password.clone()),
        keepalive_interval: 60,
    };
    let client_security = SecurityConfig::new(device_auth_password, user_password);
    (server_config, client_security)
}

#[cfg(feature = "secure")]
#[tokio::test]
async fn secure_client_connects_and_exchanges_telegrams_both_ways() {
    let (server_config, client_security) = matching_security_configs(
        crate::security::generate_password(),
        crate::security::generate_password(),
    );

    let server = TunnelServer::bind_secure(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        Ia::new(1, 1, 240),
        server_config,
    )
    .await
    .expect("TunnelServer::bind_secure( \"127.0.0.1:0\".parse(... should succeed");

    let mut tunnel = Tunnel::new_with_udp(server.local_addr());
    tunnel
        .connect_secure(&client_security)
        .await
        .expect("tunnel.connect_secure(&client_security).await should succeed");
    assert!(tunnel.is_connected());
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(server.client_count().await, 1);

    // Client -> server.
    let mut rx = server.subscribe();
    let frame = build_tunnelling_frame(
        &test_telegram(5),
        tunnel.channel_id(),
        tunnel.next_sequence(),
    )
    .expect("build_tunnelling_frame( &test_telegram(5), tunn... should succeed");
    tunnel
        .send_frame(&frame)
        .await
        .expect("tunnel.send_frame(&frame).await should succeed");
    let received = time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("time::timeout(Duration::from_secs(1), rx.recv()... should succeed")
        .expect("time::timeout(Duration::from_secs(1), rx.recv()... should succeed");
    assert_eq!(received.payload, vec![5]);
    // Drain the server's (encrypted) ack.
    let ack_data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), tunnel.re... should succeed");
    assert_eq!(
        KnxIpFrame::parse(&ack_data)
            .expect("KnxIpFrame::parse(&ack_data) should succeed")
            .header
            .service_type,
        ServiceType::TunnellingAck
    );
    // Acknowledge the cEMI confirmation for the write before reading broadcasts.
    client_ack_next(&tunnel).await;

    // Server -> client.
    let (send_result, ()) = tokio::join!(server.send(test_telegram(6)), client_ack_next(&tunnel));
    send_result.expect("send_result should succeed");

    // A UDP retry keeps the tunnel sequence, with a fresh secure wrapper.
    let (retry_result, ()) = tokio::join!(server.send(test_telegram(7)), async {
        let first = time::timeout(Duration::from_secs(2), tunnel.recv_frame())
            .await
            .expect("value should be present")
            .expect("value should be present");
        let retry = time::timeout(Duration::from_secs(2), tunnel.recv_frame())
            .await
            .expect("value should be present")
            .expect("value should be present");
        assert_eq!(retry, first);
        let frame = KnxIpFrame::parse(&retry).expect("KnxIpFrame::parse(&retry) should succeed");
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        tunnel
            .send_tunnelling_ack(
                request.communication_channel_id,
                request.sequence_counter,
                TunnellingAck::STATUS_OK,
            )
            .await
            .expect("value should be present");
    });
    retry_result.expect("retry_result should succeed");
    assert_eq!(server.client_count().await, 1);

    let received_before_disconnect = tunnel.stats().frames_received;
    tunnel
        .send_disconnect()
        .await
        .expect("tunnel.send_disconnect().await should succeed");
    assert_eq!(server.client_count().await, 0);
    assert!(tunnel.stats().frames_received > received_before_disconnect);
}

#[cfg(feature = "secure")]
#[tokio::test]
async fn secure_connect_rejects_wrong_user_password() {
    let (server_config, _) = matching_security_configs(
        crate::security::generate_password(),
        crate::security::generate_password(),
    );
    let client_security = SecurityConfig::new(
        server_config
            .device_auth_password
            .clone()
            .expect("server_config.device_auth_password.clone() should succeed"),
        crate::security::generate_password(),
    );

    let server = TunnelServer::bind_secure(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        Ia::new(1, 1, 240),
        server_config,
    )
    .await
    .expect("TunnelServer::bind_secure( \"127.0.0.1:0\".parse(... should succeed");

    let mut tunnel = Tunnel::new_with_udp(server.local_addr());
    let result = tunnel.connect_secure(&client_security).await;
    assert!(matches!(
        result,
        Err(crate::error::KnxError::Security(
            crate::error::SecurityError::AuthenticationFailed { .. }
        ))
    ));
}

#[cfg(feature = "secure")]
#[tokio::test]
async fn secure_connect_makes_a_guesser_wait() {
    let password = crate::security::generate_password();
    let (server_config, client_security) =
        matching_security_configs(crate::security::generate_password(), password);
    let wrong_security = SecurityConfig::new(
        server_config
            .device_auth_password
            .clone()
            .expect("device authentication password"),
        crate::security::generate_password(),
    );
    let server = TunnelServer::bind_secure(
        "127.0.0.1:0".parse().expect("socket address"),
        Ia::new(1, 1, 240),
        server_config,
    )
    .await
    .expect("bind secure server");

    for _ in 0..3 {
        let mut tunnel = Tunnel::new_with_udp(server.local_addr());
        assert!(tunnel.connect_secure(&wrong_security).await.is_err());
    }
    // A handshake can take longer than the one second the third failure costs,
    // so count the next attempt later on and get a wait that cannot run out
    // before the right password is tried.
    let later = std::time::Instant::now() + Duration::from_secs(5);
    let loopback = std::net::Ipv4Addr::LOCALHOST.into();
    assert!(server.auth_limiter.try_attempt(loopback, 1, later));
    let mut tunnel = Tunnel::new_with_udp(server.local_addr());
    assert!(tunnel.connect_secure(&client_security).await.is_err());

    // The fourth attempt costs two seconds.
    time::sleep_until(time::Instant::from_std(later + Duration::from_millis(2100))).await;
    let mut tunnel = Tunnel::new_with_udp(server.local_addr());
    tunnel
        .connect_secure(&client_security)
        .await
        .expect("connect after the wait");
}

#[cfg(feature = "secure")]
#[tokio::test]
async fn plaintext_connect_rejected_when_secure_required() {
    let (server_config, _) = matching_security_configs(
        crate::security::generate_password(),
        crate::security::generate_password(),
    );
    let server = TunnelServer::bind_secure(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        Ia::new(1, 1, 240),
        server_config,
    )
    .await
    .expect("TunnelServer::bind_secure( \"127.0.0.1:0\".parse(... should succeed");

    let mut tunnel = Tunnel::new_with_udp(server.local_addr());
    let result = time::timeout(Duration::from_millis(500), tunnel.connect()).await;
    // Either a timeout (server silently drops the plaintext ConnectRequest)
    // or an explicit error is acceptable — what matters is it never succeeds.
    // Err(_) means it timed out waiting for a ConnectResponse that will never come.
    if let Ok(inner) = result {
        assert!(
            inner.is_err(),
            "plaintext connect must not succeed against a secure-required endpoint"
        );
    }
    assert_eq!(server.client_count().await, 0);
}

/// Regression test for an authentication-bypass finding: the ECDH key
/// exchange (SessionRequest/Response) alone derives a fully usable
/// session key — it proves nothing about the client, since key
/// *agreement* needs no shared secret. Only a verified
/// `SessionAuthenticate` proves the client knows the user password. A
/// client that completes the exchange and then skips `SessionAuthenticate`
/// entirely must not be able to smuggle tunnel frames through by
/// wrapping them in `SecureWrapper` anyway.
#[cfg(feature = "secure")]
#[tokio::test]
async fn secure_wrapper_rejected_before_authentication_completes() {
    let (server_config, _) = matching_security_configs(
        crate::security::generate_password(),
        crate::security::generate_password(),
    );
    let server = TunnelServer::bind_secure(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        Ia::new(1, 1, 240),
        server_config,
    )
    .await
    .expect("TunnelServer::bind_secure( \"127.0.0.1:0\".parse(... should succeed");

    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("tokio::net::UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
    socket
        .connect(server.local_addr())
        .await
        .expect("socket.connect(server.local_addr()).await should succeed");

    // Attacker: no device-auth password configured, so it never even
    // tries to verify the server's SessionResponse MAC — it just wants
    // the session key.
    let attacker_config = SessionConfig {
        user_id: 1,
        user_password: crate::security::generate_password(),
        device_auth_password: None,
        keepalive_interval: 60,
    };
    let mut attacker_session = SecureSession::new(&attacker_config);
    let attacker_pub: [u8; 32] = attacker_session
        .initialize()
        .await
        .try_into()
        .expect("attacker_session.initialize().await.try_into() should succeed");

    let request = SessionRequest {
        control_endpoint: Hpai::new(
            socket
                .local_addr()
                .expect("socket.local_addr() should succeed"),
        ),
        public_key: attacker_pub,
    };
    let frame = KnxIpFrame::new(ServiceType::SessionRequest, request.serialize()).serialize();
    socket
        .send(&frame)
        .await
        .expect("socket.send(&frame).await should succeed");

    let mut buf = [0u8; 1024];
    let n = time::timeout(Duration::from_secs(1), socket.recv(&mut buf))
        .await
        .expect("time::timeout(Duration::from_secs(1), socket.re... should succeed")
        .expect("time::timeout(Duration::from_secs(1), socket.re... should succeed");
    let response_frame =
        KnxIpFrame::parse(&buf[..n]).expect("KnxIpFrame::parse(&buf[..n]) should succeed");
    assert_eq!(
        response_frame.header.service_type,
        ServiceType::SessionResponse
    );
    let response = SessionResponse::parse(&response_frame.body)
        .expect("SessionResponse::parse(&response_frame.body) should succeed");

    // Derives the session key; skips MAC verification (no device-auth
    // password configured on the attacker's side) rather than failing.
    let _auth_mac = attacker_session
        .process_session_response(response.session_id, &response.public_key, &response.mac)
        .await
        .expect("attacker_session .process_session_response(resp... should succeed");

    // Never sends SessionAuthenticate. Tries to sneak a ConnectRequest
    // through anyway, now that it has a working session key.
    let connect_request = ConnectRequest::new_with_route_back();
    let inner =
        KnxIpFrame::new(ServiceType::ConnectRequest, connect_request.serialize()).serialize();
    let wrapped = attacker_session
        .encrypt_frame(&inner)
        .await
        .expect("attacker_session.encrypt_frame(&inner).await should succeed");
    socket
        .send(&wrapped)
        .await
        .expect("socket.send(&wrapped).await should succeed");

    let result = time::timeout(Duration::from_millis(300), socket.recv(&mut buf)).await;
    assert!(
        result.is_err(),
        "server must not process a SecureWrapper frame before authentication completes"
    );
    assert_eq!(server.client_count().await, 0);
}

/// A policy as an application would keep it: users own tunnels.
#[cfg(feature = "secure")]
struct OwnTunnels {
    users: Vec<(u8, String, Ia)>,
    taken: std::sync::Mutex<Vec<Ia>>,
}

#[cfg(feature = "secure")]
impl crate::transport::TunnelAccess for OwnTunnels {
    fn user_password(&self, user_id: u8) -> Option<String> {
        self.users
            .iter()
            .find(|(id, _, _)| *id == user_id)
            .map(|(_, password, _)| password.clone())
    }

    fn assign_tunnel(&self, user_id: Option<u8>, _requested: Option<Ia>) -> Option<Ia> {
        let (_, _, tunnel) = self.users.iter().find(|(id, _, _)| Some(*id) == user_id)?;
        let mut taken = self.taken.lock().unwrap();
        if taken.contains(tunnel) {
            return None;
        }
        taken.push(*tunnel);
        Some(*tunnel)
    }

    fn release_tunnel(&self, address: Ia) {
        self.taken.lock().unwrap().retain(|t| *t != address);
    }

    fn tunnel_slots(&self) -> Vec<(Ia, bool)> {
        let taken = self.taken.lock().unwrap();
        self.users
            .iter()
            .map(|(_, _, tunnel)| (*tunnel, !taken.contains(tunnel)))
            .collect()
    }
}

#[cfg(feature = "secure")]
#[tokio::test]
async fn the_application_decides_users_and_tunnels() {
    use crate::transport::SecurityConfig;

    let device = crate::security::generate_password();
    let (password_2, password_3) = (
        crate::security::generate_password(),
        crate::security::generate_password(),
    );
    let (tunnel_2, tunnel_3) = (Ia::new(1, 0, 251), Ia::new(1, 0, 252));
    let server = TunnelServer::bind_secure(
        "127.0.0.1:0".parse().expect("loopback address"),
        TunnelAddresses::new(Ia::new(1, 0, 250), tunnel_2),
        SessionConfig {
            device_auth_password: Some(device.clone()),
            ..SessionConfig::default()
        },
    )
    .await
    .expect("bind_secure should succeed");
    let access = Arc::new(OwnTunnels {
        users: vec![
            (2, password_2.clone(), tunnel_2),
            (3, password_3.clone(), tunnel_3),
        ],
        taken: std::sync::Mutex::new(Vec::new()),
    });
    server.set_access(access.clone());
    let client = |user_id, password: &str| {
        SecurityConfig::new(device.clone(), password)
            .with_user_id(user_id)
            .expect("valid user id")
    };

    let mut third = Tunnel::new_with_udp(server.local_addr());
    third
        .connect_secure(&client(3, &password_3))
        .await
        .expect("user 3 connects");
    assert_eq!(third.individual_address(), Some(tunnel_3));
    let mut second = Tunnel::new_with_tcp(server.local_addr());
    second
        .connect_secure(&client(2, &password_2))
        .await
        .expect("user 2 connects");
    assert_eq!(second.individual_address(), Some(tunnel_2));

    // User 3 is connected already, so a second user-3 client is refused.
    let mut again = Tunnel::new_with_udp(server.local_addr());
    assert!(again.connect_secure(&client(3, &password_3)).await.is_err());
    // User 2's password does not open user 3.
    let mut wrong = Tunnel::new_with_udp(server.local_addr());
    assert!(wrong.connect_secure(&client(3, &password_2)).await.is_err());

    // Cutting user 3 off leaves user 2 connected.
    assert_eq!(server.disconnect_user(3).await, 1);
    assert_eq!(server.disconnect_user(3).await, 0);
    assert_eq!(server.client_count().await, 1);
    assert_eq!(
        *access.taken.lock().unwrap(),
        vec![tunnel_2],
        "the tunnel is given back"
    );
    let told = time::timeout(Duration::from_secs(1), third.recv_frame())
        .await
        .expect("user 3 is told")
        .expect("a frame");
    let told = KnxIpFrame::parse(&told).expect("a KNXnet/IP frame");
    assert_eq!(told.header.service_type, ServiceType::DisconnectRequest);
    second.send_disconnect().await.expect("user 2 still works");
    assert_eq!(server.client_count().await, 0);
}

async fn recv_service(tunnel: &Tunnel) -> KnxIpFrame {
    let data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
        .await
        .expect("a frame should arrive within one second")
        .expect("tunnel.recv_frame() should succeed");
    KnxIpFrame::parse(&data).expect("KnxIpFrame::parse(&data) should succeed")
}

#[tokio::test]
async fn apdu_limit_is_consistent_in_features_and_descriptions() {
    let server = bind_server().await;
    assert_eq!(server.max_apdu_length(), 15);
    assert!(server.set_max_apdu_length(0).is_err());
    assert!(server.set_max_apdu_length(255).is_err());
    assert_eq!(server.max_apdu_length(), 15);
    server
        .set_max_apdu_length(1)
        .expect("set minimum APDU limit");
    assert_eq!(server.max_apdu_length(), 1);
    server
        .set_max_apdu_length(254)
        .expect("set maximum APDU limit");
    assert_eq!(server.max_apdu_length(), 254);
    server.set_max_apdu_length(120).expect("set APDU limit");

    let tunnel = connected_client(server.local_addr()).await;
    let channel = tunnel.channel_id();
    let get = TunnellingFeature {
        communication_channel_id: channel,
        sequence_counter: 0,
        feature_id: TunnellingFeature::MAX_APDU_LENGTH,
        return_code: 0,
        data: Vec::new(),
    };
    tunnel
        .send_frame(
            &KnxIpFrame::new(ServiceType::TunnellingFeatureGet, get.serialize()).serialize(),
        )
        .await
        .expect("send feature request");
    assert_eq!(
        recv_service(&tunnel).await.header.service_type,
        ServiceType::TunnellingAck
    );
    let response = recv_service(&tunnel).await;
    assert_eq!(
        response.header.service_type,
        ServiceType::TunnellingFeatureResponse
    );
    let feature = TunnellingFeature::parse(&response.body).expect("parse feature response");
    assert_eq!(feature.return_code, TunnellingFeature::RETURN_SUCCESS);
    assert_eq!(feature.data, 120u16.to_be_bytes());
    let ack = TunnellingAck::new_with_ok_status(channel, feature.sequence_counter);
    tunnel
        .send_frame(&KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize())
        .await
        .expect("acknowledge feature response");

    let socket = UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("bind discovery socket");
    let endpoint = Hpai::new(socket.local_addr().expect("discovery socket address"));
    let request = KnxIpFrame::new(ServiceType::DescriptionRequest, endpoint.serialize());
    socket
        .send_to(&request.serialize(), server.local_addr())
        .await
        .expect("send description request");
    let mut buffer = [0; 1024];
    let (length, _) = time::timeout(Duration::from_secs(1), socket.recv_from(&mut buffer))
        .await
        .expect("description timeout")
        .expect("receive description");
    let response = KnxIpFrame::parse(&buffer[..length]).expect("parse description");
    assert_eq!(
        response.header.service_type,
        ServiceType::DescriptionResponse
    );
    let mut dibs = response.body.as_slice();
    let mut reported = None;
    while !dibs.is_empty() {
        let length = usize::from(dibs[0]);
        assert!(length >= 2 && length <= dibs.len());
        if dibs[1] == 7 {
            reported = Some(u16::from_be_bytes([dibs[2], dibs[3]]));
        }
        dibs = &dibs[length..];
    }
    assert_eq!(reported, Some(120));
}

#[tokio::test]
async fn bus_connection_feature_reports_the_application_status() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    let channel = tunnel.channel_id();
    assert_eq!(server.bus_connected(), None);

    for (sequence, status) in [None, Some(false), Some(true), None]
        .into_iter()
        .enumerate()
    {
        server.set_bus_connected(status);
        assert_eq!(server.bus_connected(), status);
        let request = TunnellingFeature {
            communication_channel_id: channel,
            sequence_counter: u8::try_from(sequence).expect("short sequence"),
            feature_id: TunnellingFeature::BUS_CONNECTION_STATUS,
            return_code: 0,
            data: Vec::new(),
        };
        tunnel
            .send_frame(
                &KnxIpFrame::new(ServiceType::TunnellingFeatureGet, request.serialize())
                    .serialize(),
            )
            .await
            .expect("send feature request");
        assert_eq!(
            recv_service(&tunnel).await.header.service_type,
            ServiceType::TunnellingAck
        );
        let response = recv_service(&tunnel).await;
        assert_eq!(
            response.header.service_type,
            ServiceType::TunnellingFeatureResponse
        );
        let response = TunnellingFeature::parse(&response.body).expect("parse feature response");
        if let Some(connected) = status {
            assert_eq!(response.return_code, TunnellingFeature::RETURN_SUCCESS);
            assert_eq!(response.data, [u8::from(connected), 0]);
        } else {
            assert_eq!(
                response.return_code,
                TunnellingFeature::RETURN_COMMAND_INVALID
            );
            assert_eq!(response.data, []);
        }
        let ack = TunnellingAck::new_with_ok_status(channel, response.sequence_counter);
        tunnel
            .send_frame(&KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize())
            .await
            .expect("acknowledge feature response");
    }
}

#[tokio::test]
async fn feature_get_is_answered_and_keeps_the_sequence_in_step() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    let channel = tunnel.channel_id();

    let get = TunnellingFeature {
        communication_channel_id: channel,
        sequence_counter: 0,
        feature_id: TunnellingFeature::MAX_APDU_LENGTH,
        return_code: 0,
        data: Vec::new(),
    };
    tunnel
        .send_frame(
            &KnxIpFrame::new(ServiceType::TunnellingFeatureGet, get.serialize()).serialize(),
        )
        .await
        .expect("sending the feature get should succeed");

    let ack = recv_service(&tunnel).await;
    assert_eq!(ack.header.service_type, ServiceType::TunnellingAck);
    let ack = TunnellingAck::parse(&ack.body).expect("TunnellingAck::parse should succeed");
    assert_eq!(
        (ack.sequence_counter, ack.status_code),
        (0, TunnellingAck::STATUS_OK)
    );

    let response = recv_service(&tunnel).await;
    assert_eq!(
        response.header.service_type,
        ServiceType::TunnellingFeatureResponse
    );
    let response =
        TunnellingFeature::parse(&response.body).expect("TunnellingFeature::parse should succeed");
    assert_eq!(response.feature_id, TunnellingFeature::MAX_APDU_LENGTH);
    assert_eq!(response.return_code, TunnellingFeature::RETURN_SUCCESS);
    assert_eq!(
        response.data,
        u16::from(DEFAULT_MAX_APDU_LENGTH).to_be_bytes()
    );
    let response_ack = TunnellingAck::new_with_ok_status(channel, response.sequence_counter);
    tunnel
        .send_frame(
            &KnxIpFrame::new(ServiceType::TunnellingAck, response_ack.serialize()).serialize(),
        )
        .await
        .expect("acknowledging the feature response should succeed");

    // The next tunnelling request uses sequence 1 and must be accepted.
    let cemi = CemiFrame::from_telegram(&test_telegram(1), MessageCode::LDataReq)
        .serialize()
        .expect("serializing the test CEMI should succeed");
    let request = TunnellingRequest::new(channel, 1, cemi);
    tunnel
        .send_frame(
            &KnxIpFrame::new(ServiceType::TunnellingRequest, request.serialize()).serialize(),
        )
        .await
        .expect("sending the tunnelling request should succeed");
    let ack = recv_service(&tunnel).await;
    let ack = TunnellingAck::parse(&ack.body).expect("TunnellingAck::parse should succeed");
    assert_eq!(
        (ack.sequence_counter, ack.status_code),
        (1, TunnellingAck::STATUS_OK)
    );
}

async fn send_test_request(tunnel: &Tunnel, sequence: u8, payload: u8) {
    let cemi = CemiFrame::from_telegram(&test_telegram(payload), MessageCode::LDataReq)
        .serialize()
        .expect("serializing the test CEMI should succeed");
    let request = TunnellingRequest::new(tunnel.channel_id(), sequence, cemi);
    tunnel
        .send_frame(
            &KnxIpFrame::new(ServiceType::TunnellingRequest, request.serialize()).serialize(),
        )
        .await
        .expect("sending the tunnelling request should succeed");
}

#[tokio::test]
async fn malformed_udp_header_does_not_consume_sequence() {
    let server = bind_server().await;
    let mut telegrams = server.subscribe();
    let tunnel = connected_client(server.local_addr()).await;
    let body = vec![3, tunnel.channel_id(), 0, 0];
    tunnel
        .send_frame(&KnxIpFrame::new(ServiceType::TunnellingRequest, body).serialize())
        .await
        .expect("sending a malformed request should succeed");
    send_test_request(&tunnel, 0, 10).await;

    let telegram = time::timeout(Duration::from_secs(1), telegrams.recv())
        .await
        .expect("the valid telegram should arrive")
        .expect("telegram broadcast should stay open");
    assert_eq!(telegram.payload, vec![10]);
    server.shutdown();
}

#[tokio::test]
async fn malformed_udp_feature_data_does_not_consume_sequence() {
    let server = bind_server().await;
    let mut telegrams = server.subscribe();
    let tunnel = connected_client(server.local_addr()).await;
    for (service_type, data) in [
        (ServiceType::TunnellingFeatureGet, vec![1]),
        (ServiceType::TunnellingFeatureSet, Vec::new()),
    ] {
        let feature = TunnellingFeature {
            communication_channel_id: tunnel.channel_id(),
            sequence_counter: 0,
            feature_id: TunnellingFeature::INTERFACE_FEATURE_INFO_ENABLE,
            return_code: 0,
            data,
        };
        tunnel
            .send_frame(&KnxIpFrame::new(service_type, feature.serialize()).serialize())
            .await
            .expect("sending a malformed feature should succeed");
    }
    send_test_request(&tunnel, 0, 10).await;

    let telegram = time::timeout(Duration::from_secs(1), telegrams.recv())
        .await
        .expect("the valid telegram should arrive")
        .expect("telegram broadcast should stay open");
    assert_eq!(telegram.payload, vec![10]);
    server.shutdown();
}

#[tokio::test]
async fn an_early_udp_frame_waits_for_its_missing_predecessor() {
    let server = bind_server().await;
    let mut telegrams = server.subscribe();
    let tunnel = connected_client(server.local_addr()).await;

    send_test_request(&tunnel, 1, 11).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    send_test_request(&tunnel, 0, 10).await;

    let first = time::timeout(Duration::from_secs(1), telegrams.recv())
        .await
        .expect("first telegram should arrive")
        .expect("telegram broadcast should stay open");
    let second = time::timeout(Duration::from_secs(1), telegrams.recv())
        .await
        .expect("second telegram should arrive")
        .expect("telegram broadcast should stay open");
    assert_eq!(first.payload, vec![10]);
    assert_eq!(second.payload, vec![11]);
    assert_eq!(server.client_count().await, 1);

    server.shutdown();
}

#[tokio::test]
async fn an_unresolved_udp_gap_disconnects_after_the_timeout() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;

    send_test_request(&tunnel, 1, 11).await;

    let data = time::timeout(Duration::from_secs(3), tunnel.recv_frame())
        .await
        .expect("the server should disconnect the client")
        .expect("tunnel.recv_frame() should succeed");
    let frame = KnxIpFrame::parse(&data).expect("KnxIpFrame::parse(&data) should succeed");
    assert_eq!(frame.header.service_type, ServiceType::DisconnectRequest);
    assert_eq!(server.client_count().await, 0);

    server.shutdown();
}

#[tokio::test]
async fn tcp_frames_ignore_sequence_numbers() {
    let server = bind_server().await;
    let mut telegrams = server.subscribe();
    let tunnel = connected_tcp_client(server.local_addr()).await;

    send_test_request(&tunnel, 1, 11).await;

    let telegram = time::timeout(Duration::from_secs(1), telegrams.recv())
        .await
        .expect("the telegram should arrive")
        .expect("telegrams.recv() should succeed");
    assert_eq!(telegram.payload, vec![11]);
    send_test_request(&tunnel, 0, 10).await;
    let telegram = time::timeout(Duration::from_secs(1), telegrams.recv())
        .await
        .expect("the second telegram should arrive")
        .expect("telegrams.recv() should succeed");
    assert_eq!(telegram.payload, vec![10]);
    assert_eq!(server.client_count().await, 1);

    server.shutdown();
}

#[tokio::test]
async fn a_buffered_feature_request_is_answered_after_the_gap_closes() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    let channel = tunnel.channel_id();

    let get = TunnellingFeature {
        communication_channel_id: channel,
        sequence_counter: 1,
        feature_id: TunnellingFeature::MAX_APDU_LENGTH,
        return_code: 0,
        data: Vec::new(),
    };
    tunnel
        .send_frame(
            &KnxIpFrame::new(ServiceType::TunnellingFeatureGet, get.serialize()).serialize(),
        )
        .await
        .expect("sending the feature get should succeed");
    send_test_request(&tunnel, 0, 10).await;

    let response = time::timeout(Duration::from_secs(1), async {
        loop {
            let frame = recv_service(&tunnel).await;
            if frame.header.service_type == ServiceType::TunnellingFeatureResponse {
                break frame;
            }
            if frame.header.service_type == ServiceType::TunnellingRequest {
                let request = TunnellingRequest::parse(&frame.body)
                    .expect("TunnellingRequest::parse should succeed");
                let ack = TunnellingAck::new_with_ok_status(
                    request.communication_channel_id,
                    request.sequence_counter,
                );
                tunnel
                    .send_frame(
                        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
                    )
                    .await
                    .expect("acknowledging the server request should succeed");
            }
        }
    })
    .await
    .expect("the buffered feature request should be answered");
    let response =
        TunnellingFeature::parse(&response.body).expect("TunnellingFeature::parse should succeed");
    assert_eq!(response.return_code, TunnellingFeature::RETURN_SUCCESS);
    assert_eq!(
        response.data,
        u16::from(DEFAULT_MAX_APDU_LENGTH).to_be_bytes()
    );

    server.shutdown();
}

#[tokio::test]
async fn disconnect_clients_notifies_udp_and_tcp_clients() {
    let server = bind_server().await;
    let udp = connected_client(server.local_addr()).await;
    let tcp = connected_tcp_client(server.local_addr()).await;
    assert_eq!(server.client_count().await, 2);

    server.disconnect_clients().await;

    assert_eq!(server.client_count().await, 0);
    for tunnel in [&udp, &tcp] {
        let data = time::timeout(Duration::from_secs(1), tunnel.recv_frame())
            .await
            .expect("the server should send DisconnectRequest")
            .expect("tunnel.recv_frame() should succeed");
        let frame = KnxIpFrame::parse(&data).expect("KnxIpFrame::parse should succeed");
        assert_eq!(frame.header.service_type, ServiceType::DisconnectRequest);
    }

    server.shutdown();
}

#[tokio::test]
async fn disconnect_clients_preserves_device_management_connections() {
    use crate::protocol::cemi::CemiPropertyInfo;
    use crate::transport::DeviceManagementConnection;

    struct Handler;
    impl DeviceManagementHandler for Handler {
        fn read_property(&self, _: CemiPropertyInfo) -> std::result::Result<Vec<u8>, u8> {
            Err(1)
        }

        fn write_property(&self, _: CemiPropertyInfo, _: &[u8]) -> std::result::Result<(), u8> {
            Err(1)
        }
    }

    let server = bind_server().await;
    server
        .set_device_management_handler(Arc::new(Handler))
        .await;
    let _tunnel = connected_client(server.local_addr()).await;
    let mut management =
        DeviceManagementConnection::connect_tcp(server.local_addr(), Duration::from_secs(2))
            .await
            .expect("device management should connect");
    assert_eq!(server.client_count().await, 2);

    server.disconnect_clients().await;

    assert_eq!(server.client_count().await, 1);
    management
        .heartbeat(Duration::from_secs(2))
        .await
        .expect("device management should stay connected");
    server.shutdown();
}

#[tokio::test]
async fn an_empty_source_becomes_the_clients_tunnel_address() {
    let server = bind_server().await;
    let tunnel = connected_client(server.local_addr()).await;
    let mut rx = server.subscribe();
    let mut telegram = test_telegram(1);
    telegram.source = Ia::default();

    let frame = build_tunnelling_frame(&telegram, tunnel.channel_id(), tunnel.next_sequence())
        .expect("frame");
    tunnel.send_frame(&frame).await.expect("send");

    let received = time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("no timeout")
        .expect("telegram");
    assert_eq!(Some(received.source), tunnel.individual_address());
}

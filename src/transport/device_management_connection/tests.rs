use super::*;
use tokio::time;

/// Random device and user passwords shared by the test client and the mock
/// gateway, so no password is hard-coded.
#[cfg(feature = "secure")]
fn test_passwords() -> &'static (String, String) {
    use std::sync::OnceLock;

    static PASSWORDS: OnceLock<(String, String)> = OnceLock::new();
    PASSWORDS.get_or_init(|| {
        (
            crate::security::generate_password(),
            crate::security::generate_password(),
        )
    })
}

#[tokio::test]
async fn udp_receive_keeps_the_full_datagram_with_a_small_future() {
    let socket = UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
    let sender = UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
    let body = vec![0xa5; 4096];
    let frame = KnxIpFrame::new(ServiceType::DeviceConfigurationRequest, body.clone());
    sender
        .send_to(
            &frame.serialize(),
            socket
                .local_addr()
                .expect("socket.local_addr() should succeed"),
        )
        .await
        .expect("sender .send_to(&frame.serialize(), socket.loca... should succeed");

    let receive = receive_udp_frame(&socket);
    assert!(std::mem::size_of_val(&receive) < 4096);
    let (received, source) = time::timeout(Duration::from_secs(1), receive)
        .await
        .expect("time::timeout(Duration::from_secs(1), receive) ... should succeed")
        .expect("time::timeout(Duration::from_secs(1), receive) ... should succeed");
    assert_eq!(
        source,
        sender
            .local_addr()
            .expect("sender.local_addr() should succeed")
    );
    assert_eq!(received.body, body);
}

#[tokio::test]
async fn udp_device_management_client_reads_and_writes_properties_with_loopback_server() {
    use crate::protocol::cemi::{
        CemiPropertyInfo, CemiPropertyInfoIndication, CemiPropertyReadRequest,
        CemiPropertyReadResponse, CemiPropertyWriteRequest, CemiPropertyWriteResponse,
    };

    let server = UdpSocket::bind("127.0.0.1:0")
        .await
        .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
    let gateway = server
        .local_addr()
        .expect("server.local_addr() should succeed");
    let server_task = tokio::spawn(async move {
        let mut buffer = [0; 2048];
        let (length, client) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(frame.header.service_type, ServiceType::ConnectRequest);
        let request = ConnectRequest::parse(&frame.body)
            .expect("ConnectRequest::parse(&frame.body) should succeed");
        assert_eq!(request.cri.serialize(), [0x02, 0x03]);
        let response = ConnectResponse {
            channel_id: 5,
            status: ConnectResponse::STATUS_OK,
            data_endpoint: Hpai::new(gateway),
            crd: vec![0x02, 0x03],
            assigned_address: None,
        };
        server
            .send_to(
                &KnxIpFrame::new(ServiceType::ConnectResponse, response.serialize()).serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new(ServiceType::... should succeed");

        let property = CemiPropertyInfo {
            object_type: 0x0011,
            object_instance: 1,
            property_id: 2,
            number_of_elements: 1,
            start_index: 1,
        };
        let (length, client) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(
            frame.header.service_type,
            ServiceType::DeviceConfigurationRequest
        );
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        assert_eq!(request.sequence_counter, 0);
        assert_eq!(
            CemiPropertyReadRequest::decode(&request.raw_cemi)
                .expect("value should be present")
                .property,
            property
        );
        let read_request_raw = request.raw_cemi.clone();

        server
            .send_to(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationAck,
                    TunnellingAck::new_with_ok_status(5, 1).serialize(),
                )
                .serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new( ServiceType:... should succeed");
        let (length, client) = time::timeout(Duration::from_secs(4), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(4), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(4), server.re... should succeed");
        let frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(
            frame.header.service_type,
            ServiceType::DeviceConfigurationRequest
        );
        let retry = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        assert_eq!(retry.sequence_counter, 0);
        assert_eq!(retry.raw_cemi, read_request_raw);

        server
            .send_to(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationAck,
                    TunnellingAck::new_with_ok_status(5, 0).serialize(),
                )
                .serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new( ServiceType:... should succeed");
        let indication = CemiPropertyInfoIndication {
            object_type: 0x0012,
            object_instance: 1,
            property_id: 5,
            element_count: 1,
            start_index: 1,
            data: vec![0x7F],
        }
        .serialize()
        .expect("CemiPropertyInfoIndication { object_type: 0x001... should succeed");
        server
            .send_to(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationRequest,
                    TunnellingRequest::new(5, 0, indication).serialize(),
                )
                .serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new( ServiceType:... should succeed");
        let (length, _) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let indication_ack = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(
            TunnellingAck::parse(&indication_ack.body)
                .expect("value should be present")
                .sequence_counter,
            0
        );
        let response = CemiPropertyReadResponse {
            property,
            data: vec![0x42],
            error_code: None,
        }
        .encode()
        .expect("CemiPropertyReadResponse { property, data: vec!... should succeed");
        server
            .send_to(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationRequest,
                    TunnellingRequest::new(5, 1, response).serialize(),
                )
                .serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new( ServiceType:... should succeed");
        let (length, _) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let ack_frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(
            ack_frame.header.service_type,
            ServiceType::DeviceConfigurationAck
        );
        assert_eq!(
            TunnellingAck::parse(&ack_frame.body)
                .expect("value should be present")
                .sequence_counter,
            1
        );

        let (length, client) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(
            frame.header.service_type,
            ServiceType::DeviceConfigurationRequest
        );
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        assert_eq!(request.sequence_counter, 1);
        let write = CemiPropertyWriteRequest::decode(&request.raw_cemi)
            .expect("CemiPropertyWriteRequest::decode(&request.raw_c... should succeed");
        assert_eq!(write.property, property);
        assert_eq!(write.data, [0x12, 0x34]);

        server
            .send_to(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationAck,
                    TunnellingAck::new_with_ok_status(5, 1).serialize(),
                )
                .serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new( ServiceType:... should succeed");
        let response = CemiPropertyWriteResponse {
            property,
            error_code: None,
        }
        .encode()
        .expect("CemiPropertyWriteResponse { property, error_cod... should succeed");
        server
            .send_to(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationRequest,
                    TunnellingRequest::new(5, 2, response).serialize(),
                )
                .serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new( ServiceType:... should succeed");
        let (length, _) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let ack_frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(
            ack_frame.header.service_type,
            ServiceType::DeviceConfigurationAck
        );
        assert_eq!(
            TunnellingAck::parse(&ack_frame.body)
                .expect("value should be present")
                .sequence_counter,
            2
        );

        let (length, client) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("heartbeat timeout")
            .expect("heartbeat request");
        let heartbeat = KnxIpFrame::parse(&buffer[..length]).expect("parse heartbeat");
        assert_eq!(
            heartbeat.header.service_type,
            ServiceType::ConnectionstateRequest
        );
        let indication = CemiPropertyInfoIndication {
            object_type: 0x0012,
            object_instance: 1,
            property_id: 5,
            element_count: 1,
            start_index: 1,
            data: vec![0x55],
        }
        .serialize()
        .expect("encode indication");
        let frame = KnxIpFrame::new(
            ServiceType::DeviceConfigurationRequest,
            TunnellingRequest::new(5, 3, indication).serialize(),
        );
        server
            .send_to(&frame.serialize(), client)
            .await
            .expect("send indication");
        let (length, _) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("indication acknowledgement timeout")
            .expect("indication acknowledgement");
        let ack = KnxIpFrame::parse(&buffer[..length]).expect("parse indication acknowledgement");
        assert_eq!(ack.header.service_type, ServiceType::DeviceConfigurationAck);
        assert_eq!(
            TunnellingAck::parse(&ack.body)
                .expect("parse acknowledgement")
                .sequence_counter,
            3
        );
        server
            .send_to(&frame.serialize(), client)
            .await
            .expect("resend indication");
        let (length, _) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("duplicate acknowledgement timeout")
            .expect("duplicate acknowledgement");
        let ack = KnxIpFrame::parse(&buffer[..length]).expect("parse duplicate acknowledgement");
        assert_eq!(ack.header.service_type, ServiceType::DeviceConfigurationAck);
        assert_eq!(
            TunnellingAck::parse(&ack.body)
                .expect("parse acknowledgement")
                .sequence_counter,
            3
        );
        let heartbeat = ConnectionstateResponse::new(5, ConnectionstateResponse::STATUS_OK);
        server
            .send_to(
                &KnxIpFrame::new(ServiceType::ConnectionstateResponse, heartbeat.serialize())
                    .serialize(),
                client,
            )
            .await
            .expect("send heartbeat response");

        let (length, client) = time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer))
            .await
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed")
            .expect("time::timeout(Duration::from_secs(2), server.re... should succeed");
        let frame = KnxIpFrame::parse(&buffer[..length])
            .expect("KnxIpFrame::parse(&buffer[..length]) should succeed");
        assert_eq!(frame.header.service_type, ServiceType::DisconnectRequest);
        let request = DisconnectRequest::parse(&frame.body)
            .expect("DisconnectRequest::parse(&frame.body) should succeed");
        assert_eq!(request.communication_channel_id, 5);
        let response = DisconnectResponse::new(5, DisconnectResponse::STATUS_OK);
        server
            .send_to(
                &KnxIpFrame::new(ServiceType::DisconnectResponse, response.serialize()).serialize(),
                client,
            )
            .await
            .expect("server .send_to( &KnxIpFrame::new(ServiceType::... should succeed");
    });

    let mut connection = DeviceManagementConnection::connect(
        gateway,
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        Duration::from_secs(2),
    )
    .await
    .expect("DeviceManagementConnection::connect( gateway, \"... should succeed");
    let property = CemiPropertyInfo {
        object_type: 0x0011,
        object_instance: 1,
        property_id: 2,
        number_of_elements: 1,
        start_index: 1,
    };
    assert_eq!(
        connection
            .read_property(property, Duration::from_secs(2))
            .await
            .expect("value should be present"),
        [0x42]
    );
    let indication = connection
        .receive_property_info_indication(Duration::from_secs(2))
        .await
        .expect("connection .receive_property_info_indication(Du... should succeed");
    assert_eq!(indication.object_type, 0x0012);
    assert_eq!(indication.object_instance, 1);
    assert_eq!(indication.property_id, 5);
    assert_eq!(indication.data, [0x7F]);
    connection
        .write_property(property, &[0x12, 0x34], Duration::from_secs(2))
        .await
        .expect("connection .write_property(property, &[0x12, 0x... should succeed");
    connection
        .heartbeat(Duration::from_secs(2))
        .await
        .expect("heartbeat");
    let indication = connection
        .receive_property_info_indication(Duration::from_secs(2))
        .await
        .expect("indication received during heartbeat");
    assert_eq!(indication.data, [0x55]);
    assert!(
        connection
            .receive_property_info_indication(Duration::from_millis(50))
            .await
            .is_err()
    );
    connection
        .disconnect(Duration::from_secs(2))
        .await
        .expect("connection.disconnect(Duration::from_secs(2)).a... should succeed");
    server_task.await.expect("server_task.await should succeed");
}

#[tokio::test]
async fn tcp_device_management_client_reads_and_writes_properties_with_loopback_server() {
    use crate::protocol::cemi::{
        CemiPropertyInfo, CemiPropertyInfoIndication, CemiPropertyReadRequest,
        CemiPropertyReadResponse, CemiPropertyWriteRequest, CemiPropertyWriteResponse,
    };
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("TcpListener::bind(\"127.0.0.1:0\").await should succeed");
    let gateway = listener
        .local_addr()
        .expect("listener.local_addr() should succeed");
    let server_task = tokio::spawn(async move {
        let (stream, _) = time::timeout(Duration::from_secs(2), listener.accept())
            .await
            .expect("time::timeout(Duration::from_secs(2), listener.... should succeed")
            .expect("time::timeout(Duration::from_secs(2), listener.... should succeed");
        let transport = TcpFrameTransport::from_accepted_stream(stream);
        let frame = KnxIpFrame::parse(
            &time::timeout(Duration::from_secs(2), transport.recv_frame())
                .await
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed")
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed"),
        )
        .expect("KnxIpFrame::parse( &time::timeout(Duration::fro... should succeed");
        assert_eq!(frame.header.service_type, ServiceType::ConnectRequest);
        let request = ConnectRequest::parse(&frame.body)
            .expect("ConnectRequest::parse(&frame.body) should succeed");
        assert_eq!(request.cri.serialize(), [0x02, 0x03]);
        assert_eq!(
            request.control_endpoint.host_protocol_code,
            Hpai::PROTOCOL_TCP
        );
        assert_eq!(request.data_endpoint.host_protocol_code, Hpai::PROTOCOL_TCP);
        let response = ConnectResponse {
            channel_id: 7,
            status: ConnectResponse::STATUS_OK,
            data_endpoint: Hpai::new_with_tcp_route_back(),
            crd: vec![0x02, 0x03],
            assigned_address: None,
        };
        transport
            .send_frame(
                &KnxIpFrame::new(ServiceType::ConnectResponse, response.serialize()).serialize(),
            )
            .await
            .expect("transport .send_frame( &KnxIpFrame::new(Service... should succeed");

        let property = CemiPropertyInfo {
            object_type: 0x0011,
            object_instance: 1,
            property_id: 2,
            number_of_elements: 1,
            start_index: 1,
        };
        let frame = KnxIpFrame::parse(
            &time::timeout(Duration::from_secs(2), transport.recv_frame())
                .await
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed")
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed"),
        )
        .expect("KnxIpFrame::parse( &time::timeout(Duration::fro... should succeed");
        assert_eq!(
            frame.header.service_type,
            ServiceType::DeviceConfigurationRequest
        );
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        assert_eq!(request.sequence_counter, 0);
        assert_eq!(
            CemiPropertyReadRequest::decode(&request.raw_cemi)
                .expect("value should be present")
                .property,
            property
        );

        let response = CemiPropertyReadResponse {
            property,
            data: vec![0x24],
            error_code: None,
        }
        .encode()
        .expect("CemiPropertyReadResponse { property, data: vec!... should succeed");
        transport
            .send_frame(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationRequest,
                    TunnellingRequest::new(7, 42, response).serialize(),
                )
                .serialize(),
            )
            .await
            .expect("transport .send_frame( &KnxIpFrame::new( Servic... should succeed");

        let frame = KnxIpFrame::parse(
            &time::timeout(Duration::from_secs(2), transport.recv_frame())
                .await
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed")
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed"),
        )
        .expect("KnxIpFrame::parse( &time::timeout(Duration::fro... should succeed");
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        assert_eq!(request.sequence_counter, 1);
        let write = CemiPropertyWriteRequest::decode(&request.raw_cemi)
            .expect("CemiPropertyWriteRequest::decode(&request.raw_c... should succeed");
        assert_eq!(write.property, property);
        assert_eq!(write.data, [0x12, 0x34]);
        let response = CemiPropertyWriteResponse {
            property,
            error_code: None,
        }
        .encode()
        .expect("CemiPropertyWriteResponse { property, error_cod... should succeed");
        transport
            .send_frame(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationRequest,
                    TunnellingRequest::new(7, 42, response).serialize(),
                )
                .serialize(),
            )
            .await
            .expect("transport .send_frame( &KnxIpFrame::new( Servic... should succeed");
        let frame = KnxIpFrame::parse(
            &time::timeout(Duration::from_secs(2), transport.recv_frame())
                .await
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed")
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed"),
        )
        .expect("KnxIpFrame::parse( &time::timeout(Duration::fro... should succeed");
        assert_eq!(
            frame.header.service_type,
            ServiceType::ConnectionstateRequest
        );
        let request = ConnectionstateRequest::parse(&frame.body)
            .expect("ConnectionstateRequest::parse(&frame.body) should succeed");
        assert_eq!(request.communication_channel_id, 7);
        let indication = CemiPropertyInfoIndication {
            object_type: 0x0012,
            object_instance: 1,
            property_id: 5,
            element_count: 1,
            start_index: 1,
            data: vec![0x55],
        }
        .serialize()
        .expect("encode indication");
        transport
            .send_frame(
                &KnxIpFrame::new(
                    ServiceType::DeviceConfigurationRequest,
                    TunnellingRequest::new(7, 99, indication).serialize(),
                )
                .serialize(),
            )
            .await
            .expect("send indication");
        let response = ConnectionstateResponse::new(7, ConnectionstateResponse::STATUS_OK);
        transport
            .send_frame(
                &KnxIpFrame::new(ServiceType::ConnectionstateResponse, response.serialize())
                    .serialize(),
            )
            .await
            .expect("transport .send_frame( &KnxIpFrame::new(Service... should succeed");

        let frame = KnxIpFrame::parse(
            &time::timeout(Duration::from_secs(2), transport.recv_frame())
                .await
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed")
                .expect("time::timeout(Duration::from_secs(2), transport... should succeed"),
        )
        .expect("KnxIpFrame::parse( &time::timeout(Duration::fro... should succeed");
        assert_eq!(frame.header.service_type, ServiceType::DisconnectRequest);
        let response = DisconnectResponse::new(7, DisconnectResponse::STATUS_OK);
        transport
            .send_frame(
                &KnxIpFrame::new(ServiceType::DisconnectResponse, response.serialize()).serialize(),
            )
            .await
            .expect("transport .send_frame( &KnxIpFrame::new(Service... should succeed");
    });

    let mut connection = DeviceManagementConnection::connect_tcp(gateway, Duration::from_secs(2))
        .await
        .expect("DeviceManagementConnection::connect_tcp(gateway... should succeed");
    let property = CemiPropertyInfo {
        object_type: 0x0011,
        object_instance: 1,
        property_id: 2,
        number_of_elements: 1,
        start_index: 1,
    };
    assert_eq!(
        connection
            .read_property(property, Duration::from_secs(2))
            .await
            .expect("value should be present"),
        [0x24]
    );
    connection
        .write_property(property, &[0x12, 0x34], Duration::from_secs(2))
        .await
        .expect("connection .write_property(property, &[0x12, 0x... should succeed");
    connection
        .heartbeat(Duration::from_secs(2))
        .await
        .expect("connection.heartbeat(Duration::from_secs(2)).await should succeed");
    let indication = connection
        .receive_property_info_indication(Duration::from_secs(2))
        .await
        .expect("indication received during heartbeat");
    assert_eq!(indication.data, [0x55]);
    connection
        .disconnect(Duration::from_secs(2))
        .await
        .expect("connection.disconnect(Duration::from_secs(2)).a... should succeed");
    server_task.await.expect("server_task.await should succeed");
}

#[cfg(feature = "secure")]
#[tokio::test]
async fn secure_device_management_reads_property_over_udp_and_tcp_loopback() {
    use crate::protocol::cemi::{
        CemiPropertyInfo, CemiPropertyReadRequest, CemiPropertyReadResponse,
    };
    use crate::security::{SecureSession, SessionConfig};
    use crate::transport::SecurityConfig;
    use tokio::net::TcpListener;

    async fn serve(transport: PlainManagementTransport, gateway: SocketAddr) {
        async fn receive_secure(
            transport: &PlainManagementTransport,
            session: &SecureSession,
        ) -> (KnxIpFrame, Option<SocketAddr>) {
            let (wrapper, source) = time::timeout(Duration::from_secs(3), transport.receive())
                .await
                .expect("time::timeout(Duration::from_secs(3), transport... should succeed")
                .expect("time::timeout(Duration::from_secs(3), transport... should succeed");
            assert_eq!(wrapper.header.service_type, ServiceType::SecureWrapper);
            let plain = session
                .decrypt_frame(&wrapper.serialize())
                .await
                .expect("session.decrypt_frame(&wrapper.serialize()).await should succeed");
            (
                KnxIpFrame::parse(&plain).expect("KnxIpFrame::parse(&plain) should succeed"),
                source,
            )
        }

        async fn send_secure(
            transport: &PlainManagementTransport,
            peer: SocketAddr,
            session: &SecureSession,
            service: ServiceType,
            body: Vec<u8>,
        ) {
            let plain = KnxIpFrame::new(service, body).serialize();
            let encrypted = session
                .encrypt_frame(&plain)
                .await
                .expect("session.encrypt_frame(&plain).await should succeed");
            transport
                .send(peer, &encrypted)
                .await
                .expect("transport.send(peer, &encrypted).await should succeed");
        }

        let is_tcp = matches!(&transport, PlainManagementTransport::Tcp(_));
        let (frame, source) = time::timeout(Duration::from_secs(3), transport.receive())
            .await
            .expect("time::timeout(Duration::from_secs(3), transport... should succeed")
            .expect("time::timeout(Duration::from_secs(3), transport... should succeed");
        let peer = source.unwrap_or(gateway);
        assert_eq!(frame.header.service_type, ServiceType::SessionRequest);
        let request = SessionRequest::parse(&frame.body)
            .expect("SessionRequest::parse(&frame.body) should succeed");

        let config = SessionConfig {
            user_id: 2,
            user_password: test_passwords().1.clone(),
            device_auth_password: Some(test_passwords().0.clone()),
            keepalive_interval: 5,
        };
        let mut session = SecureSession::new(&config);
        let public_key: [u8; 32] = session
            .initialize()
            .await
            .try_into()
            .expect("session.initialize().await.try_into() should succeed");
        let session_id = 9;
        let mac: [u8; 16] = session
            .process_session_request(&request.public_key, session_id)
            .await
            .expect("session .process_session_request(&request.publi... should succeed")
            .try_into()
            .expect("session .process_session_request(&request.publi... should succeed");
        let response = SessionResponse {
            session_id,
            public_key,
            mac,
        };
        transport
            .send(
                peer,
                &KnxIpFrame::new(ServiceType::SessionResponse, response.serialize()).serialize(),
            )
            .await
            .expect("transport .send( peer, &KnxIpFrame::new(Service... should succeed");

        let (frame, _) = receive_secure(&transport, &session).await;
        assert_eq!(frame.header.service_type, ServiceType::SessionAuthenticate);
        let auth = SessionAuthenticate::parse(&frame.body)
            .expect("SessionAuthenticate::parse(&frame.body) should succeed");
        assert!(
            session
                .verify_authenticate_mac(&request.public_key, auth.user_id, &auth.mac)
                .await
                .expect("value should be present")
        );
        let status = SessionStatus {
            status: SessionStatus::STATUS_OK,
        };
        send_secure(
            &transport,
            peer,
            &session,
            ServiceType::SessionStatus,
            status.serialize(),
        )
        .await;

        let (frame, _) = receive_secure(&transport, &session).await;
        assert_eq!(frame.header.service_type, ServiceType::ConnectRequest);
        let connect = ConnectRequest::parse(&frame.body)
            .expect("ConnectRequest::parse(&frame.body) should succeed");
        assert_eq!(connect.cri.serialize(), [0x02, 0x03]);
        let response = ConnectResponse {
            channel_id: 9,
            status: ConnectResponse::STATUS_OK,
            data_endpoint: Hpai::new(gateway),
            crd: vec![0x02, 0x03],
            assigned_address: None,
        };
        send_secure(
            &transport,
            peer,
            &session,
            ServiceType::ConnectResponse,
            response.serialize(),
        )
        .await;

        let mut keepalive_count = 0;
        let frame = loop {
            let (frame, _) = receive_secure(&transport, &session).await;
            if frame.header.service_type == ServiceType::SessionStatus {
                assert_eq!(frame.body, [0x04, 0x00]);
                keepalive_count += 1;
            } else {
                break frame;
            }
        };
        assert!(keepalive_count > 0);
        assert_eq!(
            frame.header.service_type,
            ServiceType::DeviceConfigurationRequest
        );

        let property = CemiPropertyInfo {
            object_type: 0x0011,
            object_instance: 1,
            property_id: 2,
            number_of_elements: 1,
            start_index: 1,
        };
        let request = TunnellingRequest::parse(&frame.body)
            .expect("TunnellingRequest::parse(&frame.body) should succeed");
        assert_eq!(request.sequence_counter, 0);
        assert_eq!(
            CemiPropertyReadRequest::decode(&request.raw_cemi)
                .expect("value should be present")
                .property,
            property
        );
        if !is_tcp {
            send_secure(
                &transport,
                peer,
                &session,
                ServiceType::DeviceConfigurationAck,
                TunnellingAck::new_with_ok_status(9, 0).serialize(),
            )
            .await;
        }
        let response = CemiPropertyReadResponse {
            property,
            data: vec![0x42],
            error_code: None,
        }
        .encode()
        .expect("CemiPropertyReadResponse { property, data: vec!... should succeed");
        send_secure(
            &transport,
            peer,
            &session,
            ServiceType::DeviceConfigurationRequest,
            TunnellingRequest::new(9, 0, response).serialize(),
        )
        .await;

        if !is_tcp {
            let (frame, _) = receive_secure(&transport, &session).await;
            assert_eq!(
                frame.header.service_type,
                ServiceType::DeviceConfigurationAck
            );
            assert_eq!(
                TunnellingAck::parse(&frame.body)
                    .expect("TunnellingAck::parse(&frame.body) should succeed")
                    .sequence_counter,
                0
            );
        }

        let (frame, _) = receive_secure(&transport, &session).await;
        assert_eq!(frame.header.service_type, ServiceType::DisconnectRequest);
        let disconnect = DisconnectRequest::parse(&frame.body)
            .expect("DisconnectRequest::parse(&frame.body) should succeed");
        let response = DisconnectResponse::new(
            disconnect.communication_channel_id,
            DisconnectResponse::STATUS_OK,
        );
        send_secure(
            &transport,
            peer,
            &session,
            ServiceType::DisconnectResponse,
            response.serialize(),
        )
        .await;
    }

    let (device_password, user_password) = test_passwords();
    let security = SecurityConfig::new(device_password, user_password)
        .with_user_id(2)
        .expect("user ID 2 is valid")
        .with_keepalive_interval(Duration::from_secs(1))
        .expect("a one-second keepalive is valid");
    for tcp in [false, true] {
        let (gateway, server_task) = if tcp {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("TcpListener::bind(\"127.0.0.1:0\").await should succeed");
            let gateway = listener
                .local_addr()
                .expect("listener.local_addr() should succeed");
            let task = tokio::spawn(async move {
                let (stream, _) = time::timeout(Duration::from_secs(3), listener.accept())
                    .await
                    .expect("time::timeout(Duration::from_secs(3), listener.... should succeed")
                    .expect("time::timeout(Duration::from_secs(3), listener.... should succeed");
                serve(
                    PlainManagementTransport::Tcp(TcpFrameTransport::from_accepted_stream(stream)),
                    gateway,
                )
                .await;
            });
            (gateway, task)
        } else {
            let server = UdpSocket::bind("127.0.0.1:0")
                .await
                .expect("UdpSocket::bind(\"127.0.0.1:0\").await should succeed");
            let gateway = server
                .local_addr()
                .expect("server.local_addr() should succeed");
            let task = tokio::spawn(async move {
                serve(PlainManagementTransport::Udp(server), gateway).await;
            });
            (gateway, task)
        };

        let mut connection = if tcp {
            DeviceManagementConnection::connect_tcp_secure(
                gateway,
                &security,
                Duration::from_secs(3),
            )
            .await
            .expect("DeviceManagementConnection::connect_tcp_secure(... should succeed")
        } else {
            DeviceManagementConnection::connect_secure(
                gateway,
                "127.0.0.1:0"
                    .parse()
                    .expect("\"127.0.0.1:0\".parse() should succeed"),
                &security,
                Duration::from_secs(3),
            )
            .await
            .expect("DeviceManagementConnection::connect_secure( gat... should succeed")
        };
        let property = CemiPropertyInfo {
            object_type: 0x0011,
            object_instance: 1,
            property_id: 2,
            number_of_elements: 1,
            start_index: 1,
        };
        tokio::time::sleep(Duration::from_millis(2_200)).await;
        assert_eq!(
            connection
                .read_property(property, Duration::from_secs(3))
                .await
                .expect("value should be present"),
            [0x42]
        );
        connection
            .disconnect(Duration::from_secs(3))
            .await
            .expect("connection.disconnect(Duration::from_secs(3)).a... should succeed");
        server_task.await.expect("server_task.await should succeed");
    }
}

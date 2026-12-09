//! Tunnel-channel isolation regressions against a local KNXnet/IP peer.

use super::{ConnectionControlEvent, Knx};
#[cfg(feature = "dpt")]
use crate::error::KnxError;
use crate::protocol::knxip::{
    ConnectResponse, DisconnectRequest, DisconnectResponse, Hpai, KnxIpFrame, ServiceType,
    TunnellingAck, TunnellingRequest,
};
use crate::protocol::{RawGroupAddress, Telegram};
use crate::transport::telegram_queue::TelegramQueue;
use crate::transport::{Connection, ConnectionConfig, ConnectionType, Tunnel};
use std::sync::Arc;
use tokio::net::UdpSocket;
#[cfg(feature = "secure")]
use tokio::sync::RwLock;
use tokio::sync::mpsc;
use tokio::time::{self, Duration};

async fn connected_tunnel() -> (Arc<dyn Connection>, UdpSocket) {
    let peer = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut tunnel = Tunnel::new_with_udp(peer.local_addr().unwrap());
    let handshake = async {
        let mut bytes = [0; 1024];
        let (len, sender) = peer.recv_from(&mut bytes).await.unwrap();
        assert_eq!(
            KnxIpFrame::parse(&bytes[..len])
                .unwrap()
                .header
                .service_type,
            ServiceType::ConnectRequest
        );
        let response = ConnectResponse {
            channel_id: 7,
            status: 0,
            data_endpoint: Hpai::new(peer.local_addr().unwrap()),
            crd: vec![4, 4, 0x11, 1],
            assigned_address: None,
        };
        peer.send_to(
            &KnxIpFrame::new(ServiceType::ConnectResponse, response.serialize()).serialize(),
            sender,
        )
        .await
        .unwrap();
    };
    let (result, ()) = time::timeout(Duration::from_secs(1), async {
        tokio::join!(tunnel.connect(), handshake)
    })
    .await
    .unwrap();
    result.unwrap();
    (Arc::new(tunnel), peer)
}

async fn receive(peer: &UdpSocket) -> KnxIpFrame {
    let mut bytes = [0; 1024];
    let len = time::timeout(Duration::from_secs(1), peer.recv(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    KnxIpFrame::parse(&bytes[..len]).unwrap()
}

async fn assert_no_reply(peer: &UdpSocket) {
    let mut bytes = [0; 1024];
    assert!(
        time::timeout(Duration::from_millis(30), peer.recv(&mut bytes))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn tunnel_send_waits_for_cemi_confirmation_and_consumes_it() {
    use crate::protocol::cemi::{CemiFrame, MessageCode};
    use crate::protocol::{MainGroup, MiddleGroup, RawGroupAddress, Telegram};

    let (connection, peer) = connected_tunnel().await;
    let destination = connection
        .as_any()
        .downcast_ref::<Tunnel>()
        .unwrap()
        .local_addr();
    let knx = Knx::try_new(ConnectionConfig {
        connection_type: ConnectionType::Routing,
        ..Default::default()
    })
    .await
    .unwrap();
    knx.connection.send_replace(Some(connection));
    knx.start_telegram_receiving_task().await.unwrap();
    knx.sending_task.replace(knx.start_telegram_sending_task());

    let address = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
    for value in 1..=3 {
        knx.send_telegram(&Telegram::group_write(address, vec![value]))
            .await
            .unwrap();
    }

    let first = TunnellingRequest::parse(&receive(&peer).await.body).unwrap();
    assert_eq!(CemiFrame::parse(&first.raw_cemi).unwrap().apci_data, [0x81]);
    let ack =
        TunnellingAck::new_with_ok_status(first.communication_channel_id, first.sequence_counter);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    let mut unexpected = [0; 1024];
    assert!(
        time::timeout(Duration::from_millis(150), peer.recv(&mut unexpected))
            .await
            .is_err()
    );

    let mut confirmation = CemiFrame::parse(&first.raw_cemi).unwrap();
    confirmation.message_code = MessageCode::LDataCon;
    let confirmation = TunnellingRequest::new(7, 0, confirmation.serialize().unwrap());
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingRequest, confirmation.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    assert_eq!(
        receive(&peer).await.header.service_type,
        ServiceType::TunnellingAck
    );

    let second = TunnellingRequest::parse(&receive(&peer).await.body).unwrap();
    assert_eq!(
        CemiFrame::parse(&second.raw_cemi).unwrap().apci_data,
        [0x82]
    );
    let ack =
        TunnellingAck::new_with_ok_status(second.communication_channel_id, second.sequence_counter);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();

    let mut bytes = [0; 1024];
    let len = time::timeout(Duration::from_secs(4), peer.recv(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    let third_frame = KnxIpFrame::parse(&bytes[..len]).unwrap();
    let third = TunnellingRequest::parse(&third_frame.body).unwrap();
    assert_eq!(CemiFrame::parse(&third.raw_cemi).unwrap().apci_data, [0x83]);
    let ack =
        TunnellingAck::new_with_ok_status(third.communication_channel_id, third.sequence_counter);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    let mut confirmation = CemiFrame::parse(&third.raw_cemi).unwrap();
    confirmation.message_code = MessageCode::LDataCon;
    let confirmation = TunnellingRequest::new(7, 1, confirmation.serialize().unwrap());
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingRequest, confirmation.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    assert_eq!(
        receive(&peer).await.header.service_type,
        ServiceType::TunnellingAck
    );
    assert!(knx.telegram_queue.is_empty().await);
    knx.stop().await;
}

#[cfg(feature = "dpt")]
#[tokio::test]
async fn typed_write_waits_for_its_confirmation_and_reports_rejection() {
    use crate::error::TransportError;
    use crate::protocol::CemiFrame;
    use crate::protocol::cemi::MessageCode;
    use crate::protocol::dpt::DPTSwitch;

    let knx = Knx::try_new(ConnectionConfig {
        connection_type: ConnectionType::Routing,
        ..Default::default()
    })
    .await
    .unwrap();
    let switch = knx
        .group_address::<DPTSwitch>("1/2/3".parse().unwrap())
        .unwrap();
    assert!(matches!(
        switch.write(true).await,
        Err(KnxError::Transport(TransportError::ClientNotRunning))
    ));
    assert!(knx.telegram_queue.is_empty().await);

    let (connection, peer) = connected_tunnel().await;
    let destination = connection
        .as_any()
        .downcast_ref::<Tunnel>()
        .unwrap()
        .local_addr();
    knx.connection.send_replace(Some(connection));
    knx.start_telegram_receiving_task().await.unwrap();
    knx.sending_task.replace(knx.start_telegram_sending_task());

    let writing = tokio::spawn(async move { switch.write(true).await });
    let request = TunnellingRequest::parse(&receive(&peer).await.body).unwrap();
    let group = "1/2/3".parse().unwrap();
    assert!(knx.unregister_group_address(group).is_err());
    let ack = TunnellingAck::new_with_ok_status(
        request.communication_channel_id,
        request.sequence_counter,
    );
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();

    let mut confirmation = CemiFrame::parse(&request.raw_cemi).unwrap();
    confirmation.message_code = MessageCode::LDataCon;
    let mut unrelated = confirmation.clone();
    unrelated.apci_data = vec![0x80];
    for (sequence, frame) in [0_u8, 1].into_iter().zip([&unrelated, &confirmation]) {
        let mut frame = frame.clone();
        frame.control_field.confirm = sequence == 1;
        let response = TunnellingRequest::new(7, sequence, frame.serialize().unwrap());
        peer.send_to(
            &KnxIpFrame::new(ServiceType::TunnellingRequest, response.serialize()).serialize(),
            destination,
        )
        .await
        .unwrap();
        assert_eq!(
            receive(&peer).await.header.service_type,
            ServiceType::TunnellingAck
        );
    }

    assert!(matches!(
        time::timeout(Duration::from_secs(1), writing)
            .await
            .unwrap()
            .unwrap(),
        Err(KnxError::Transport(TransportError::NegativeConfirmation))
    ));
    assert!(knx.unregister_group_address(group).unwrap().is_some());
    knx.stop().await;
}

#[tokio::test]
async fn foreign_requests_do_not_ack_advance_sequence_or_deliver() {
    use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
    use crate::protocol::cemi::MessageCode;
    use crate::protocol::{CemiFrame, GroupValueService};
    let (connection, peer) = connected_tunnel().await;
    let tunnel = connection.as_any().downcast_ref::<Tunnel>().unwrap();
    let queue = TelegramQueue::new();
    let (control_tx, _control_rx) = mpsc::channel(4);
    let cemi = CemiFrame::new(
        MessageCode::LDataInd,
        IndividualAddress::new(1, 1, 1),
        Address::Group(RawGroupAddress::try_from_raw(1).unwrap()),
        GroupValueService::Write(vec![1]).encode(),
    )
    .serialize()
    .unwrap();
    for (channel, sequence) in [(8, 0), (8, 255), (8, 5), (0, 0)] {
        let frame = KnxIpFrame::new(
            ServiceType::TunnellingRequest,
            TunnellingRequest::new(channel, sequence, cemi.clone()).serialize(),
        );
        Knx::handle_incoming_frame(
            &frame.serialize(),
            &queue,
            &control_tx,
            Some(7),
            &connection,
            None,
            None,
            #[cfg(feature = "secure")]
            &RwLock::new(None),
        )
        .await
        .unwrap();
        assert_eq!(tunnel.expected_sequence(), 0);
        assert!(queue.is_empty().await);
    }
    assert_no_reply(&peer).await;

    // Valid requests still deliver once; duplicates ACK without delivering twice.
    for (sequence, expected_sequence, expected_count, status) in [
        (0, 1, 1, TunnellingAck::STATUS_OK),
        (0, 1, 1, TunnellingAck::STATUS_OK),
        (1, 2, 2, TunnellingAck::STATUS_OK),
        (5, 2, 2, TunnellingAck::STATUS_ERROR_SEQUENCE_NUMBER),
    ] {
        let frame = KnxIpFrame::new(
            ServiceType::TunnellingRequest,
            TunnellingRequest::new(7, sequence, cemi.clone()).serialize(),
        );
        Knx::handle_incoming_frame(
            &frame.serialize(),
            &queue,
            &control_tx,
            Some(7),
            &connection,
            None,
            None,
            #[cfg(feature = "secure")]
            &RwLock::new(None),
        )
        .await
        .unwrap();
        let reply = receive(&peer).await;
        assert_eq!(reply.header.service_type, ServiceType::TunnellingAck);
        let ack = TunnellingAck::parse(&reply.body).unwrap();
        assert_eq!(ack.communication_channel_id, 7);
        assert_eq!(ack.sequence_counter, sequence);
        assert_eq!(ack.status_code, status);
        assert_eq!(tunnel.expected_sequence(), expected_sequence);
        assert_eq!(queue.len().await, expected_count);
    }
}

#[tokio::test]
async fn foreign_disconnect_replies_with_channel_error_without_losing_tunnel() {
    let (connection, peer) = connected_tunnel().await;
    let queue = TelegramQueue::new();
    let (control_tx, mut control_rx) = mpsc::channel(4);
    for current_channel in [Some(7), None] {
        let request = DisconnectRequest::new(8, Hpai::new(peer.local_addr().unwrap()));
        let frame = KnxIpFrame::new(ServiceType::DisconnectRequest, request.serialize());
        Knx::handle_incoming_frame(
            &frame.serialize(),
            &queue,
            &control_tx,
            current_channel,
            &connection,
            None,
            None,
            #[cfg(feature = "secure")]
            &RwLock::new(None),
        )
        .await
        .unwrap();
        let reply = receive(&peer).await;
        assert_eq!(reply.header.service_type, ServiceType::DisconnectResponse);
        let response = DisconnectResponse::parse(&reply.body).unwrap();
        assert_eq!(response.communication_channel_id, 8);
        assert_eq!(response.status, 0x21);
        assert!(control_rx.try_recv().is_err());
        assert!(
            connection
                .as_any()
                .downcast_ref::<Tunnel>()
                .unwrap()
                .is_connected()
        );
    }

    let request = DisconnectRequest::new(7, Hpai::new(peer.local_addr().unwrap()));
    let frame = KnxIpFrame::new(ServiceType::DisconnectRequest, request.serialize());
    Knx::handle_incoming_frame(
        &frame.serialize(),
        &queue,
        &control_tx,
        Some(7),
        &connection,
        None,
        None,
        #[cfg(feature = "secure")]
        &RwLock::new(None),
    )
    .await
    .unwrap();
    assert!(matches!(
        control_rx.try_recv().unwrap().event,
        ConnectionControlEvent::SendDisconnectResponse { channel_id: 7 }
    ));
    assert!(matches!(
        control_rx.try_recv().unwrap().event,
        ConnectionControlEvent::TunnelLost { channel_id: 7, .. }
    ));
    assert!(control_rx.try_recv().is_err());
}

#[tokio::test]
async fn udp_send_ignores_foreign_and_stale_acknowledgements() {
    let (connection, peer) = connected_tunnel().await;
    let destination = connection
        .as_any()
        .downcast_ref::<Tunnel>()
        .unwrap()
        .local_addr();
    let knx = Knx::try_new(ConnectionConfig {
        connection_type: ConnectionType::Routing,
        ..Default::default()
    })
    .await
    .unwrap();
    knx.connection.send_replace(Some(connection.clone()));
    knx.start_telegram_receiving_task().await.unwrap();
    for sequence in [5, 6] {
        let data = KnxIpFrame::new(
            ServiceType::TunnellingRequest,
            TunnellingRequest::new(7, sequence, vec![0x11]).serialize(),
        )
        .serialize();
        let sending = tokio::spawn({
            let connection = connection.clone();
            async move { Knx::send_telegram_frame(connection.as_ref(), &data, 2, &mut None).await }
        });
        assert_eq!(
            receive(&peer).await.header.service_type,
            ServiceType::TunnellingRequest
        );
        for (channel, ack_sequence) in [(8, sequence), (7, sequence - 1)] {
            let ack = TunnellingAck::new_with_ok_status(channel, ack_sequence);
            peer.send_to(
                &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
                destination,
            )
            .await
            .unwrap();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(
            !sending.is_finished(),
            "a different request's ACK confirmed this send"
        );
        let ack = TunnellingAck::new_with_ok_status(7, sequence);
        peer.send_to(
            &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
            destination,
        )
        .await
        .unwrap();
        assert!(
            time::timeout(Duration::from_secs(1), sending)
                .await
                .unwrap()
                .unwrap()
                .is_ok()
        );
    }
    knx.stop().await;
}

#[tokio::test]
async fn udp_retry_reuses_identical_sequence_and_cancellation_releases_sender() {
    let (connection, peer) = connected_tunnel().await;
    let destination = connection
        .as_any()
        .downcast_ref::<Tunnel>()
        .unwrap()
        .local_addr();
    let knx = Knx::try_new(ConnectionConfig {
        connection_type: ConnectionType::Routing,
        ..Default::default()
    })
    .await
    .unwrap();
    knx.connection.send_replace(Some(connection.clone()));
    knx.start_telegram_receiving_task().await.unwrap();
    let data = KnxIpFrame::new(
        ServiceType::TunnellingRequest,
        TunnellingRequest::new(7, 9, vec![0x11]).serialize(),
    )
    .serialize();
    let sending = tokio::spawn({
        let connection = connection.clone();
        let data = data.clone();
        async move { Knx::send_telegram_frame(connection.as_ref(), &data, 2, &mut None).await }
    });
    let first = receive(&peer).await.serialize();
    let mut bytes = [0; 1024];
    let len = time::timeout(Duration::from_secs(2), peer.recv(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&bytes[..len], first);
    let ack = TunnellingAck::new_with_ok_status(7, 9);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    assert!(sending.await.unwrap().is_ok());
    let cancelled = tokio::spawn({
        let connection = connection.clone();
        let data = data.clone();
        async move { Knx::send_telegram_frame(connection.as_ref(), &data, 2, &mut None).await }
    });
    receive(&peer).await;
    cancelled.abort();
    let _ = cancelled.await;
    let next = tokio::spawn({
        let connection = connection.clone();
        async move { Knx::send_telegram_frame(connection.as_ref(), &data, 1, &mut None).await }
    });
    receive(&peer).await;
    let ack = TunnellingAck::new(7, 9, TunnellingAck::STATUS_ERROR_SEQUENCE_NUMBER);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    assert!(
        time::timeout(Duration::from_secs(1), next)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    knx.stop().await;
}

#[tokio::test]
async fn read_response_can_arrive_before_tunnelling_ack() {
    use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
    use crate::protocol::cemi::MessageCode;
    use crate::protocol::{CemiFrame, GroupValueService, TelegramType};
    let (connection, peer) = connected_tunnel().await;
    let destination = connection
        .as_any()
        .downcast_ref::<Tunnel>()
        .unwrap()
        .local_addr();
    let knx = Knx::try_new(ConnectionConfig {
        connection_type: ConnectionType::Routing,
        ..Default::default()
    })
    .await
    .unwrap();
    knx.connection.send_replace(Some(connection.clone()));
    knx.start_telegram_receiving_task().await.unwrap();
    knx.sending_task.replace(knx.start_telegram_sending_task());
    let address = RawGroupAddress::try_from_raw(1).unwrap();
    let reading = tokio::spawn({
        let knx = knx.clone();
        async move {
            knx.read_group_response(address, Duration::from_millis(200))
                .await
        }
    });
    let outgoing = receive(&peer).await;
    let request = TunnellingRequest::parse(&outgoing.body).unwrap();
    let write = CemiFrame::new(
        MessageCode::LDataInd,
        IndividualAddress::new(1, 1, 1),
        Address::Group(address),
        GroupValueService::Write(vec![99]).encode(),
    );
    let update = KnxIpFrame::new(
        ServiceType::TunnellingRequest,
        TunnellingRequest::new(7, 0, write.serialize().unwrap()).serialize(),
    );
    peer.send_to(&update.serialize(), destination)
        .await
        .unwrap();
    let telegram = time::timeout(
        Duration::from_secs(1),
        knx.telegram_queue.dequeue_incoming(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(telegram.telegram_type, TelegramType::GroupValueWrite);
    knx.test_notify_telegram_received(&telegram).await;

    let cemi = CemiFrame::new(
        MessageCode::LDataInd,
        IndividualAddress::new(1, 1, 1),
        Address::Group(address),
        GroupValueService::Response(vec![42])
            .encode_with_payload_encoding(crate::protocol::PayloadEncoding::Separate),
    );
    let response = KnxIpFrame::new(
        ServiceType::TunnellingRequest,
        TunnellingRequest::new(7, 1, cemi.serialize().unwrap()).serialize(),
    );
    peer.send_to(&response.serialize(), destination)
        .await
        .unwrap();
    // Feed the response through the normal callback dispatcher, not just the socket.
    let telegram = time::timeout(
        Duration::from_secs(1),
        knx.telegram_queue.dequeue_incoming(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(telegram.telegram_type, TelegramType::GroupValueResponse);
    knx.test_notify_telegram_received(&telegram).await;
    let response = time::timeout(Duration::from_millis(100), reading)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(response.source, IndividualAddress::new(1, 1, 1));
    assert_eq!(response.payload, [42]);
    assert!(!response.compact_payload);
    let ack = TunnellingAck::new_with_ok_status(7, request.sequence_counter);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    knx.stop().await;
}

#[tokio::test]
async fn shutdown_keeps_receiver_alive_until_queued_send_is_acknowledged() {
    let (connection, peer) = connected_tunnel().await;
    let destination = connection
        .as_any()
        .downcast_ref::<Tunnel>()
        .unwrap()
        .local_addr();
    let knx = Knx::try_new(ConnectionConfig {
        connection_type: ConnectionType::Routing,
        ..Default::default()
    })
    .await
    .unwrap();
    let mut cleanup = knx.cleanup_task.take().unwrap();
    cleanup.0.abort();
    let _ = (&mut cleanup.0).await;
    knx.connection.send_replace(Some(connection.clone()));
    knx.start_telegram_receiving_task().await.unwrap();
    knx.sending_task.replace(knx.start_telegram_sending_task());
    knx.send_telegram(&Telegram::group_write(
        RawGroupAddress::try_from_raw(1).unwrap(),
        vec![1],
    ))
    .await
    .unwrap();
    let request = TunnellingRequest::parse(&receive(&peer).await.body).unwrap();
    let stopping = tokio::spawn({
        let knx = knx.clone();
        async move { knx.stop().await }
    });
    tokio::time::sleep(Duration::from_millis(150)).await;
    let ack = TunnellingAck::new_with_ok_status(7, request.sequence_counter);
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingAck, ack.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    let mut cemi = crate::protocol::CemiFrame::parse(&request.raw_cemi).unwrap();
    cemi.message_code = crate::protocol::cemi::MessageCode::LDataCon;
    let confirmation = TunnellingRequest::new(7, 0, cemi.serialize().unwrap());
    peer.send_to(
        &KnxIpFrame::new(ServiceType::TunnellingRequest, confirmation.serialize()).serialize(),
        destination,
    )
    .await
    .unwrap();
    assert_eq!(
        receive(&peer).await.header.service_type,
        ServiceType::TunnellingAck
    );
    time::timeout(Duration::from_millis(500), stopping)
        .await
        .expect("receiver exited before ACK was delivered")
        .unwrap();
    assert_no_reply(&peer).await;
}

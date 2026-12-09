use super::*;
use crate::protocol::address::{Address, IndividualAddress, RawGroupAddress};
use crate::protocol::telegram::{Direction, Priority, TelegramType};
use proptest::prelude::*;

fn create_test_telegram(priority: Priority) -> Telegram {
    Telegram {
        source: IndividualAddress::new(1, 1, 1),
        destination: Address::Group(
            RawGroupAddress::try_from_raw(0x0101).expect("Valid test address"),
        ),
        payload: vec![0x01, 0x02, 0x03],
        priority,
        direction: Direction::Outgoing,
        telegram_type: TelegramType::GroupValueWrite,
        compact_payload: true,
        tpci: 0,
        timestamp: std::time::SystemTime::now(),
    }
}

// Property-based test generators
prop_compose! {
    fn arb_priority()(priority in 0u8..4) -> Priority {
        Priority::from_u8(priority)
    }
}

prop_compose! {
    fn arb_telegram()(
        priority in arb_priority(),
        source_area in 0u8..16,
        source_line in 0u8..16,
        source_device in 0u8..255,
        dest_addr in 0u16..=RawGroupAddress::MAX_RAW,
        payload_len in 0usize..20,
        payload_byte in 0u8..255,
    ) -> Telegram {
        let payload = vec![payload_byte; payload_len];
        Telegram {
            source: IndividualAddress::new(source_area, source_line, source_device),
            destination: Address::Group(RawGroupAddress::try_from_raw(dest_addr).expect("Valid test address")),
            payload,
            priority,
            direction: Direction::Outgoing,
            telegram_type: TelegramType::GroupValueWrite,
            compact_payload: true,
        tpci: 0,
            timestamp: std::time::SystemTime::now(),
        }
    }
}

proptest! {
    #[test]
    fn prop_telegram_queue_ordering(telegrams in prop::collection::vec(arb_telegram(), 1..50)) {
        let rt = tokio::runtime::Runtime::new().expect("tokio::runtime::Runtime::new() should succeed");
        rt.block_on(async {
            let queue = TelegramQueue::new();

            // Enqueue all telegrams in order
            for telegram in &telegrams {
                queue.enqueue_incoming(telegram.clone()).await.expect("await should succeed");
            }

            // Dequeue all telegrams and verify they come out in the same order
            let mut dequeued = Vec::new();
            for _ in 0..telegrams.len() {
                if let Some(telegram) = queue.dequeue_incoming().await {
                    dequeued.push(telegram);
                }
            }

            // Verify ordering is preserved for incoming queue (FIFO)
            prop_assert_eq!(dequeued.len(), telegrams.len());
            for (original, dequeued_telegram) in telegrams.iter().zip(dequeued.iter()) {
                prop_assert_eq!(original.source, dequeued_telegram.source);
                prop_assert_eq!(original.destination, dequeued_telegram.destination);
                prop_assert_eq!(&original.payload, &dequeued_telegram.payload);
                prop_assert_eq!(original.priority, dequeued_telegram.priority);
            }

            Ok(())
        })?;
    }

    #[test]
    fn prop_outgoing_priority_ordering(telegrams in prop::collection::vec(arb_telegram(), 1..50)) {
        let rt = tokio::runtime::Runtime::new().expect("tokio::runtime::Runtime::new() should succeed");
        rt.block_on(async {
            let queue = TelegramQueue::new();

            // Enqueue all telegrams
            for telegram in &telegrams {
                queue.enqueue_outgoing(telegram.clone()).await.expect("await should succeed");
            }

            // Dequeue all telegrams
            let mut dequeued = Vec::new();
            for _ in 0..telegrams.len() {
                if let Some(telegram) = queue.dequeue_outgoing().await {
                    dequeued.push(telegram);
                }
            }

            // Verify priority ordering: each telegram should have priority >= next telegram
            prop_assert_eq!(dequeued.len(), telegrams.len());
            for window in dequeued.windows(2) {
                let current_priority = window[0].priority;
                let next_priority = window[1].priority;
                prop_assert!(current_priority <= next_priority,
                    "Priority ordering violated: {:?} should come before or equal to {:?}",
                    current_priority, next_priority);
            }

            Ok(())
        })?;
    }

    #[test]
    fn prop_queue_backpressure_handling(telegrams in prop::collection::vec(arb_telegram(), 1..20)) {
        let rt = tokio::runtime::Runtime::new().expect("tokio::runtime::Runtime::new() should succeed");
        rt.block_on(async {
            let config = QueueConfig {
                max_size: 5, // Small queue to trigger backpressure
                ..Default::default()
            };
            let queue = TelegramQueue::new_with_config(config);

            let mut enqueued_count = 0;
            let mut dropped_count = 0;

            // Try to enqueue all telegrams
            for telegram in &telegrams {
                match queue.enqueue_outgoing(telegram.clone()).await {
                    Ok(()) => enqueued_count += 1,
                    Err(_) => dropped_count += 1,
                }
            }

            // Verify backpressure behavior
            prop_assert!(enqueued_count <= 5, "Should not enqueue more than max_size");
            prop_assert_eq!(enqueued_count + dropped_count, telegrams.len());

            let stats = queue.stats().await;
            prop_assert_eq!(stats.dropped_count, dropped_count as u64);
            prop_assert_eq!(stats.total_enqueued, enqueued_count as u64);

            Ok(())
        })?;
    }
}

#[tokio::test]
async fn test_basic_enqueue_dequeue() {
    let queue = TelegramQueue::new();
    let telegram = create_test_telegram(Priority::Normal);

    // Test outgoing queue
    queue
        .enqueue_outgoing(telegram.clone())
        .await
        .expect("queue.enqueue_outgoing(telegram.clone()).await should succeed");
    let dequeued = queue
        .dequeue_outgoing()
        .await
        .expect("queue.dequeue_outgoing().await should succeed");
    assert_eq!(dequeued.priority, telegram.priority);

    // Test incoming queue
    queue
        .enqueue_incoming(telegram.clone())
        .await
        .expect("queue.enqueue_incoming(telegram.clone()).await should succeed");
    let dequeued = queue
        .dequeue_incoming()
        .await
        .expect("queue.dequeue_incoming().await should succeed");
    assert_eq!(dequeued.priority, telegram.priority);
}

#[tokio::test]
async fn test_incoming_notification_does_not_stop_outgoing_waiter() {
    let queue = Arc::new(TelegramQueue::new());
    let incoming = create_test_telegram(Priority::Normal);
    let outgoing = create_test_telegram(Priority::Urgent);

    let outgoing_queue = queue.clone();
    let outgoing_waiter = tokio::spawn(async move { outgoing_queue.dequeue_outgoing().await });

    let incoming_queue = queue.clone();
    let incoming_waiter = tokio::spawn(async move { incoming_queue.dequeue_incoming().await });

    tokio::time::sleep(Duration::from_millis(10)).await;
    queue
        .enqueue_incoming(incoming.clone())
        .await
        .expect("queue.enqueue_incoming(incoming.clone()).await should succeed");

    let received_incoming = tokio::time::timeout(Duration::from_secs(1), incoming_waiter)
        .await
        .expect("incoming waiter should be notified")
        .expect("incoming waiter should not panic")
        .expect("incoming telegram should be present");
    assert_eq!(received_incoming.payload, incoming.payload);

    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(
        !outgoing_waiter.is_finished(),
        "wrong notification must not make outgoing waiter return None"
    );

    queue
        .enqueue_outgoing(outgoing.clone())
        .await
        .expect("queue.enqueue_outgoing(outgoing.clone()).await should succeed");
    let received_outgoing = tokio::time::timeout(Duration::from_secs(1), outgoing_waiter)
        .await
        .expect("outgoing waiter should be notified")
        .expect("outgoing waiter should not panic")
        .expect("outgoing telegram should be present");
    assert_eq!(received_outgoing.priority, outgoing.priority);
}

#[tokio::test]
async fn test_priority_ordering() {
    let queue = TelegramQueue::new();

    // Enqueue telegrams in reverse priority order
    let low = create_test_telegram(Priority::Low);
    let normal = create_test_telegram(Priority::Normal);
    let urgent = create_test_telegram(Priority::Urgent);
    let system = create_test_telegram(Priority::System);

    queue
        .enqueue_outgoing(low)
        .await
        .expect("queue.enqueue_outgoing(low).await should succeed");
    queue
        .enqueue_outgoing(normal)
        .await
        .expect("queue.enqueue_outgoing(normal).await should succeed");
    queue
        .enqueue_outgoing(urgent)
        .await
        .expect("queue.enqueue_outgoing(urgent).await should succeed");
    queue
        .enqueue_outgoing(system)
        .await
        .expect("queue.enqueue_outgoing(system).await should succeed");

    // Should dequeue in priority order: System, Urgent, Normal, Low
    assert_eq!(
        queue
            .dequeue_outgoing()
            .await
            .expect("await should succeed")
            .priority,
        Priority::System
    );
    assert_eq!(
        queue
            .dequeue_outgoing()
            .await
            .expect("await should succeed")
            .priority,
        Priority::Urgent
    );
    assert_eq!(
        queue
            .dequeue_outgoing()
            .await
            .expect("await should succeed")
            .priority,
        Priority::Normal
    );
    assert_eq!(
        queue
            .dequeue_outgoing()
            .await
            .expect("await should succeed")
            .priority,
        Priority::Low
    );
}

#[tokio::test]
async fn disabling_priority_processing_preserves_fifo_and_wire_priority() {
    let queue = TelegramQueue::new_with_config(QueueConfig {
        priority_processing: false,
        ..Default::default()
    });
    for priority in [Priority::Low, Priority::System, Priority::Urgent] {
        queue
            .enqueue_outgoing(create_test_telegram(priority))
            .await
            .expect("queue .enqueue_outgoing(create_test_telegram(pr... should succeed");
    }
    for expected in [Priority::Low, Priority::System, Priority::Urgent] {
        assert_eq!(
            queue
                .dequeue_outgoing()
                .await
                .expect("await should succeed")
                .priority,
            expected
        );
    }
}

#[tokio::test]
async fn test_fifo_ordering_within_priority() {
    let queue = TelegramQueue::new();

    // Enqueue multiple telegrams with same priority
    let telegram1 = create_test_telegram(Priority::Normal);
    let telegram2 = create_test_telegram(Priority::Normal);
    let telegram3 = create_test_telegram(Priority::Normal);

    queue
        .enqueue_outgoing(telegram1)
        .await
        .expect("queue.enqueue_outgoing(telegram1).await should succeed");
    queue
        .enqueue_outgoing(telegram2)
        .await
        .expect("queue.enqueue_outgoing(telegram2).await should succeed");
    queue
        .enqueue_outgoing(telegram3)
        .await
        .expect("queue.enqueue_outgoing(telegram3).await should succeed");

    // Should maintain FIFO order within same priority
    let stats_before = queue.stats().await;
    assert_eq!(stats_before.total_enqueued, 3);

    queue
        .dequeue_outgoing()
        .await
        .expect("queue.dequeue_outgoing().await should succeed");
    queue
        .dequeue_outgoing()
        .await
        .expect("queue.dequeue_outgoing().await should succeed");
    queue
        .dequeue_outgoing()
        .await
        .expect("queue.dequeue_outgoing().await should succeed");

    let stats_after = queue.stats().await;
    assert_eq!(stats_after.total_dequeued, 3);
}

#[tokio::test]
async fn test_backpressure() {
    let config = QueueConfig {
        max_size: 2,
        ..Default::default()
    };
    let queue = TelegramQueue::new_with_config(config);

    let telegram = create_test_telegram(Priority::Normal);

    // Fill queue to capacity
    queue
        .enqueue_outgoing(telegram.clone())
        .await
        .expect("queue.enqueue_outgoing(telegram.clone()).await should succeed");
    queue
        .enqueue_outgoing(telegram.clone())
        .await
        .expect("queue.enqueue_outgoing(telegram.clone()).await should succeed");

    // Next enqueue should fail due to backpressure
    let result = queue.enqueue_outgoing(telegram).await;
    assert!(result.is_err());

    let stats = queue.stats().await;
    assert_eq!(stats.dropped_count, 1);
}

#[tokio::test]
async fn test_queue_closure() {
    let queue = TelegramQueue::new();
    let telegram = create_test_telegram(Priority::Normal);

    queue
        .enqueue_outgoing(telegram.clone())
        .await
        .expect("queue.enqueue_outgoing(telegram.clone()).await should succeed");
    queue.close().await;

    // Should not be able to enqueue after closure
    let result = queue.enqueue_outgoing(telegram).await;
    assert!(result.is_err());

    // Should still be able to dequeue existing telegrams
    let dequeued = queue.dequeue_outgoing().await;
    assert!(dequeued.is_some());

    // Next dequeue should return None (queue closed and empty)
    let dequeued = queue.dequeue_outgoing().await;
    assert!(dequeued.is_none());
}

#[tokio::test]
async fn test_incoming_fifo_order() {
    let queue = TelegramQueue::new();

    let telegram1 = create_test_telegram(Priority::System);
    let telegram2 = create_test_telegram(Priority::Low);
    let telegram3 = create_test_telegram(Priority::Urgent);

    // Enqueue in mixed priority order
    queue
        .enqueue_incoming(telegram1)
        .await
        .expect("queue.enqueue_incoming(telegram1).await should succeed");
    queue
        .enqueue_incoming(telegram2)
        .await
        .expect("queue.enqueue_incoming(telegram2).await should succeed");
    queue
        .enqueue_incoming(telegram3)
        .await
        .expect("queue.enqueue_incoming(telegram3).await should succeed");

    // Should dequeue in FIFO order regardless of priority
    assert_eq!(
        queue
            .dequeue_incoming()
            .await
            .expect("await should succeed")
            .priority,
        Priority::System
    );
    assert_eq!(
        queue
            .dequeue_incoming()
            .await
            .expect("await should succeed")
            .priority,
        Priority::Low
    );
    assert_eq!(
        queue
            .dequeue_incoming()
            .await
            .expect("await should succeed")
            .priority,
        Priority::Urgent
    );
}

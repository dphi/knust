#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTDeviceControl, DPTStatusGen, DeviceControl, DptPayload, DptType, DptValue, GeneralStatus,
};

#[test]
fn general_and_device_status_preserve_known_bits() {
    for (dpt, number, mask) in [
        (DptType::GeneralStatus, "21.001", 31),
        (DptType::DeviceControl, "21.002", 7),
    ] {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        for raw in 0..=u8::MAX {
            let bytes = [raw];
            let view = dpt
                .decode_ref(&bytes)
                .expect("dpt.decode_ref(&bytes) should succeed");
            let payload = DptPayload::from_view(view);
            assert_eq!(
                dpt.encode(&payload)
                    .expect("dpt.encode(&payload) should succeed"),
                [raw & mask]
            );
            assert_eq!(
                dpt.parse(&view.formatted(dpt))
                    .expect("test value should be available"),
                [raw & mask]
            );
            assert!(
                number
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(&bytes)
                    .is_ok()
            );
        }
        assert!(dpt.decode_ref(&[]).is_err());
    }
    let status = GeneralStatus {
        out_of_service: true,
        fault: false,
        overridden: true,
        in_alarm: false,
        alarm_un_ack: true,
    };
    assert_eq!(DPTStatusGen::new(status).as_bytes(), [21]);
    assert_eq!(
        DPTStatusGen::decode(&[0xf5])
            .expect("DPTStatusGen::decode(&[0xf5]) should succeed")
            .value(),
        status
    );
    assert_eq!(
        Telegram::group_write_value::<DPTStatusGen>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            status
        )
        .expect("value should be present")
        .payload,
        [21]
    );
    let control = DeviceControl {
        user_stopped: true,
        own_ia: false,
        verify_mode: true,
    };
    assert_eq!(DPTDeviceControl::new(control).as_bytes(), [5]);
    assert!(
        DptType::DeviceControl
            .encode(&DptPayload::GeneralStatus(status))
            .is_err()
    );
}

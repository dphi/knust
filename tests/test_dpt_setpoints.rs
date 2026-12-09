// Table-driven tests list every subtype in one function.
#![allow(clippy::too_many_lines)]
#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTRoomTemperatureSetpointShifts3, DPTRoomTemperatureSetpointShifts4,
    DPTRoomTemperatureSetpoints3, DPTRoomTemperatureSetpoints4, DptPayload, DptType, DptValue,
    RoomTemperatureSetpointShifts3, RoomTemperatureSetpointShifts4, RoomTemperatureSetpoints3,
    RoomTemperatureSetpoints4,
};

#[test]
fn optional_temperature_fields_and_subtype_bounds() {
    let a = RoomTemperatureSetpoints3 {
        comfort: Some(21.5),
        standby: None,
        economy: Some(18.0),
    };
    let b = RoomTemperatureSetpoints4 {
        comfort: a.comfort,
        standby: a.standby,
        economy: a.economy,
        building_protection: Some(8.0),
    };
    let shift3 = RoomTemperatureSetpointShifts3 {
        comfort: a.comfort,
        standby: a.standby,
        economy: a.economy,
    };
    let shift4 = RoomTemperatureSetpointShifts4 {
        comfort: b.comfort,
        standby: b.standby,
        economy: b.economy,
        building_protection: b.building_protection,
    };
    let cases = [
        (
            DptType::RoomTemperatureSetpoints3,
            "222.100",
            DptPayload::Setpoints3(a),
        ),
        (
            DptType::RoomTemperatureSetpointShifts3,
            "222.101",
            DptPayload::SetpointShifts3(shift3),
        ),
        (
            DptType::RoomTemperatureSetpoints4,
            "275.100",
            DptPayload::Setpoints4(b),
        ),
        (
            DptType::RoomTemperatureSetpointShifts4,
            "275.101",
            DptPayload::SetpointShifts4(shift4),
        ),
    ];
    for (dpt, number, payload) in cases {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        let raw = dpt
            .encode(&payload)
            .expect("dpt.encode(&payload) should succeed");
        assert_eq!(&raw[2..4], [0x7f, 0xff]);
        let view = dpt
            .decode_ref(&raw)
            .expect("dpt.decode_ref(&raw) should succeed");
        assert_eq!(DptPayload::from_view(view), payload);
        assert_eq!(
            dpt.parse(&view.formatted(dpt))
                .expect("test value should be available"),
            raw
        );
        assert!(
            number
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&raw)
                .is_ok()
        );
        assert!(dpt.decode_ref(&raw[..raw.len() - 1]).is_err());
    }
    let delta = RoomTemperatureSetpoints3 {
        comfort: Some(-300.0),
        standby: None,
        economy: None,
    };
    assert!(DPTRoomTemperatureSetpoints3::try_new(delta).is_err());
    let shift_delta = RoomTemperatureSetpointShifts3 {
        comfort: delta.comfort,
        standby: delta.standby,
        economy: delta.economy,
    };
    assert!(DPTRoomTemperatureSetpointShifts3::try_new(shift_delta).is_ok());
    let delta4 = RoomTemperatureSetpoints4 {
        comfort: Some(-300.0),
        standby: None,
        economy: None,
        building_protection: None,
    };
    assert!(DPTRoomTemperatureSetpoints4::try_new(delta4).is_err());
    let shift_delta4 = RoomTemperatureSetpointShifts4 {
        comfort: delta4.comfort,
        standby: delta4.standby,
        economy: delta4.economy,
        building_protection: delta4.building_protection,
    };
    assert!(DPTRoomTemperatureSetpointShifts4::try_new(shift_delta4).is_ok());
    assert_payload_types_distinct(a, b, shift3, shift4);
    assert!(
        DptType::RoomTemperatureSetpoints3
            .parse("NaN,none,none")
            .is_err()
    );
    let address =
        RawGroupAddress::try_from_raw(1).expect("RawGroupAddress::try_from_raw(1) should succeed");
    let telegram = Telegram::group_write_value::<DPTRoomTemperatureSetpoints4>(address, b)
        .expect("Telegram::group_write_value::<DPTRoomTemperatur... should succeed");
    assert_eq!(
        telegram.payload,
        DPTRoomTemperatureSetpoints4::try_new(b)
            .expect("DPTRoomTemperatureSetpoints4::try_new(b) should succeed")
            .as_bytes()
    );
}

fn assert_payload_types_distinct(
    a: RoomTemperatureSetpoints3,
    b: RoomTemperatureSetpoints4,
    shift3: RoomTemperatureSetpointShifts3,
    shift4: RoomTemperatureSetpointShifts4,
) {
    assert!(
        DptType::RoomTemperatureSetpoints3
            .encode(&DptPayload::SetpointShifts3(shift3))
            .is_err()
    );
    assert!(
        DptType::RoomTemperatureSetpointShifts3
            .encode(&DptPayload::Setpoints3(a))
            .is_err()
    );
    assert!(
        DptType::RoomTemperatureSetpoints4
            .encode(&DptPayload::SetpointShifts4(shift4))
            .is_err()
    );
    assert!(
        DptType::RoomTemperatureSetpointShifts4
            .encode(&DptPayload::Setpoints4(b))
            .is_err()
    );
}

#[test]
fn optional_setpoint_fields_preserve_wire_markers() {
    for mask in 0..16 {
        let fields = std::array::from_fn::<_, 4, _>(|bit| {
            if mask & (1 << bit) == 0 {
                None
            } else {
                Some(f64::from(
                    u32::try_from(bit + 1).expect("u32::try_from(bit + 1) should succeed"),
                ))
            }
        });
        let value = RoomTemperatureSetpoints4 {
            comfort: fields[0],
            standby: fields[1],
            economy: fields[2],
            building_protection: fields[3],
        };
        let typed = DPTRoomTemperatureSetpoints4::try_new(value)
            .expect("DPTRoomTemperatureSetpoints4::try_new(value) should succeed");
        assert_eq!(typed.value(), value);
        let encoded_fields = typed.as_bytes().as_chunks::<2>().0;
        for (bit, &field) in encoded_fields.iter().enumerate() {
            assert_eq!(field == [0x7f, 0xff], fields[bit].is_none());
        }
    }
}

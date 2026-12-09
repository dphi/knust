#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    ChannelActivation24, DPTChannelActivation24, DptPayload, DptType, DptValue,
};

#[test]
fn all_channel_bits_use_knx_wire_order() {
    assert_eq!(
        "30.1010".parse::<DptType>().ok(),
        Some(DptType::ChannelActivation24)
    );
    assert_eq!(
        DptType::from_value_type("channel_activation_24")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "30.1010"
    );
    for bit in 0..24 {
        let mut channels = [false; 24];
        channels[bit] = true;
        let value = ChannelActivation24 { channels };
        let typed = DPTChannelActivation24::new(value);
        assert_eq!(typed.as_bytes(), &(1u32 << bit).to_be_bytes()[1..]);
        assert_eq!(
            DPTChannelActivation24::decode(typed.as_bytes())
                .expect("value should be present")
                .value(),
            value
        );
        let view = DptType::ChannelActivation24
            .decode_ref(typed.as_bytes())
            .expect("DptType::ChannelActivation24 .decode_ref(typed.... should succeed");
        assert_eq!(
            DptPayload::from_view(view),
            DptPayload::ChannelActivation24(value)
        );
        assert_eq!(
            DptType::ChannelActivation24
                .parse(&value.to_string())
                .expect("value should be present"),
            typed.as_bytes()
        );
        assert!(
            "30.1010"
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(typed.as_bytes())
                .is_ok()
        );
        let telegram = Telegram::group_write_value::<DPTChannelActivation24>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value,
        )
        .expect("Telegram::group_write_value::<DPTChannelActivat... should succeed");
        assert_eq!(telegram.payload, typed.as_bytes());
    }
    assert!(DPTChannelActivation24::decode(&[0; 2]).is_err());
    assert!(DptType::ChannelActivation24.parse("invalid").is_err());
}

#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTPartsPerMillion, DPTTemperature, DPTTemperatureDifference2Byte, DptPayload, DptType,
    DptValue,
};

#[test]
fn subtype_ranges_and_failed_writes_are_never_silently_zeroed() {
    let address =
        RawGroupAddress::try_from_raw(1).expect("RawGroupAddress::try_from_raw(1) should succeed");
    for value in [f32::NAN, f32::INFINITY, -300.0] {
        assert!(DPTTemperature::try_new(value).is_err());
        assert!(Telegram::group_write_value::<DPTTemperature>(address, value).is_err());
    }
    assert!(DPTTemperatureDifference2Byte::try_new(-300.0).is_ok());
    assert!(
        Telegram::group_write_value::<DPTTemperatureDifference2Byte>(address, -300.0f32).is_ok()
    );
    assert!(DPTPartsPerMillion::try_new(-1.0).is_err());
    assert!(Telegram::group_write_value::<DPTPartsPerMillion>(address, -1.0f32).is_err());
    let raw = DPTTemperatureDifference2Byte::try_new(-300.0)
        .expect("DPTTemperatureDifference2Byte::try_new(-300.0) should succeed")
        .as_bytes()
        .to_vec();
    assert!(DPTTemperature::decode(&raw).is_err());
    assert!(DptType::Temperature.decode_ref(&raw).is_err());
    assert!(DptType::TemperatureDifference2Byte.decode_ref(&raw).is_ok());
    assert!(
        DptType::PartsPerMillion
            .encode(&DptPayload::Float(-1.0))
            .is_err()
    );
    assert!(DptType::PartsPerMillion.parse("-1").is_err());
    for raw in 0..=u16::MAX {
        let bytes = raw.to_be_bytes();
        assert_eq!(
            DPTTemperature::decode(&bytes).is_ok(),
            DptType::Temperature.decode_ref(&bytes).is_ok()
        );
        assert_eq!(
            DPTTemperatureDifference2Byte::decode(&bytes).is_ok(),
            DptType::TemperatureDifference2Byte
                .decode_ref(&bytes)
                .is_ok()
        );
        assert_eq!(
            DPTPartsPerMillion::decode(&bytes).is_ok(),
            DptType::PartsPerMillion.decode_ref(&bytes).is_ok()
        );
    }
    assert!(DPTPartsPerMillion::try_new(-0.001).is_err());
    assert!(DPTTemperature::try_new(-273.0).is_ok());
    assert!(knust::protocol::dpt::DPTTemperatureF::try_new(-459.6).is_ok());
    assert!(DPTTemperatureDifference2Byte::try_new(-671_088.6).is_ok());
    assert!(DPTTemperature::try_new(670_433.28).is_ok());
}

#[test]
fn bounded_alias_writes_report_invalid_values() {
    use knust::protocol::dpt::{
        DPTAcceleration, DPTHVACContrMode, DPTHVACMode, DPTSceneNumber, DPTSwitch,
    };

    let address = RawGroupAddress::try_from_raw(1).expect("valid group address");
    assert!(DPTSwitch::from(true).value());
    for value in [0u8, 65, u8::MAX] {
        assert!(DPTSceneNumber::try_new(value).is_err());
        assert!(DPTSceneNumber::try_new(value).is_err());
        assert!(DPTSceneNumber::try_from(value).is_err());
        assert!(Telegram::group_write_value::<DPTSceneNumber>(address, value).is_err());
    }
    assert!(Telegram::group_write_value::<DPTSceneNumber>(address, 64u8).is_ok());
    assert!(DPTHVACMode::try_new(5).is_err());
    assert!(DPTHVACMode::try_new(5).is_err());
    assert!(DPTHVACMode::try_from(5u8).is_err());
    assert_eq!(DPTHVACMode::try_from(4u8).expect("valid mode").value(), 4);
    assert!(Telegram::group_write_value::<DPTHVACMode>(address, 5u8).is_err());
    assert!(Telegram::group_write_value::<DPTHVACMode>(address, 4u8).is_ok());
    assert!(DPTHVACContrMode::try_new(18).is_err());
    assert!(DPTHVACContrMode::try_new(18).is_err());
    assert!(DPTHVACContrMode::try_from(18u8).is_err());
    assert_eq!(
        DPTHVACContrMode::try_from(20u8)
            .expect("valid mode")
            .value(),
        20
    );
    assert!(Telegram::group_write_value::<DPTHVACContrMode>(address, 18u8).is_err());
    assert!(Telegram::group_write_value::<DPTHVACContrMode>(address, 20u8).is_ok());
    assert!(DPTAcceleration::try_new(f32::NAN).is_err());
    assert!(Telegram::group_write_value::<DPTAcceleration>(address, f32::NAN).is_err());
}

#[test]
fn bounded_datapoint_trait_construction_returns_errors() {
    use knust::protocol::dpt::{DptInnerType, HVACControllerMode, HVACMode, SceneNumber};

    for value in u8::MIN..=u8::MAX {
        assert_eq!(
            <SceneNumber as DptInnerType>::try_new(value).is_ok(),
            (1..=64).contains(&value)
        );
        assert_eq!(
            <HVACMode as DptInnerType>::try_new(value).is_ok(),
            value <= 4
        );
        assert_eq!(
            <HVACControllerMode as DptInnerType>::try_new(value).is_ok(),
            value <= 17 || value == 20
        );
    }
}

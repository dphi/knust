#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTGeographicalLocation, DptPayload, DptType, DptValue, GeographicalLocation,
};

#[test]
fn coordinates_validate_and_round_trip_wire_values() {
    assert_eq!(
        "255.001".parse::<DptType>().ok(),
        Some(DptType::GeographicalLocation)
    );
    assert_eq!(
        DptType::from_value_type("geographical_location")
            .map(|dpt| dpt.to_string())
            .ok_or("unknown value type")
            .expect("value should be present"),
        "255.001"
    );
    for (longitude, latitude) in [(0.0, 0.0), (-180.0, -90.0), (180.0, 90.0), (13.405, 52.52)] {
        let value = GeographicalLocation {
            longitude,
            latitude,
        };
        let typed = DPTGeographicalLocation::try_new(value)
            .expect("DPTGeographicalLocation::try_new(value) should succeed");
        let mut raw = longitude.to_be_bytes().to_vec();
        raw.extend(latitude.to_be_bytes());
        assert_eq!(typed.as_bytes(), raw);
        assert_eq!(
            DPTGeographicalLocation::decode(&raw)
                .expect("DPTGeographicalLocation::decode(&raw) should succeed")
                .value(),
            value
        );
        let view = DptType::GeographicalLocation
            .decode_ref(&raw)
            .expect("DptType::GeographicalLocation.decode_ref(&raw) should succeed");
        assert_eq!(
            DptPayload::from_view(view),
            DptPayload::GeographicalLocation(value)
        );
        assert_eq!(
            DptType::GeographicalLocation
                .parse(&value.to_string())
                .expect("value should be present"),
            raw
        );
        assert!(
            "255.001"
                .parse::<DptType>()
                .expect("known DPT number")
                .decode_ref(&raw)
                .is_ok()
        );
        let telegram = Telegram::group_write_value::<DPTGeographicalLocation>(
            RawGroupAddress::try_from_raw(1)
                .expect("RawGroupAddress::try_from_raw(1) should succeed"),
            value,
        )
        .expect("Telegram::group_write_value::<DPTGeographicalLo... should succeed");
        assert_eq!(telegram.payload, raw);
    }
    for value in [
        GeographicalLocation {
            longitude: f32::NAN,
            latitude: 0.0,
        },
        GeographicalLocation {
            longitude: 181.0,
            latitude: 0.0,
        },
        GeographicalLocation {
            longitude: 0.0,
            latitude: f32::INFINITY,
        },
        GeographicalLocation {
            longitude: 0.0,
            latitude: -91.0,
        },
    ] {
        assert!(DPTGeographicalLocation::try_new(value).is_err());
        let mut raw = value.longitude.to_be_bytes().to_vec();
        raw.extend(value.latitude.to_be_bytes());
        assert!(DptType::GeographicalLocation.decode_ref(&raw).is_err());
    }
    assert!(DPTGeographicalLocation::decode(&[0; 7]).is_err());
}

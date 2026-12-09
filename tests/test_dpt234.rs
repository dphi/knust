#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DPTLanguageCodeAlpha2ASCII, DPTRegionCodeAlpha2ASCII, DptPayload, DptType, DptValue,
};

#[test]
fn language_and_region_codes_validate_and_normalize() {
    for (dpt, number, kind, expected) in [
        (
            DptType::LanguageCodeAlpha2,
            "234.001",
            "language_code_alpha2",
            "de",
        ),
        (
            DptType::RegionCodeAlpha2,
            "234.002",
            "region_code_alpha2",
            "DE",
        ),
    ] {
        assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
        assert_eq!(
            DptType::from_value_type(kind)
                .map(|dpt| dpt.to_string())
                .ok_or("unknown value type")
                .expect("datapoint operation should succeed"),
            number
        );
        for input in ["de", "DE", "De", "dE"] {
            let view = dpt
                .decode_ref(input.as_bytes())
                .expect("dpt.decode_ref(input.as_bytes()) should succeed");
            assert_eq!(view.raw(), input.as_bytes());
            assert_eq!(view.formatted(dpt), expected);
            assert_eq!(
                DptPayload::from_view(view),
                DptPayload::String(expected.into())
            );
            assert_eq!(
                dpt.parse(input).expect("dpt.parse(input) should succeed"),
                expected.as_bytes()
            );
            assert!(
                number
                    .parse::<DptType>()
                    .expect("known DPT number")
                    .decode_ref(input.as_bytes())
                    .is_ok()
            );
        }
        for input in ["", "a", "abc", "éa", "1a", " a", " de "] {
            assert!(dpt.parse(input).is_err());
            assert!(dpt.decode_ref(input.as_bytes()).is_err());
        }
    }
    assert_eq!(
        DPTLanguageCodeAlpha2ASCII::decode(b"DE")
            .expect("DPTLanguageCodeAlpha2ASCII::decode(b\"DE\") should succeed")
            .value(),
        "de"
    );
    assert_eq!(
        DPTRegionCodeAlpha2ASCII::decode(b"de")
            .expect("DPTRegionCodeAlpha2ASCII::decode(b\"de\") should succeed")
            .value(),
        "DE"
    );
    let address =
        RawGroupAddress::try_from_raw(1).expect("RawGroupAddress::try_from_raw(1) should succeed");
    assert_eq!(
        Telegram::group_write_value::<DPTRegionCodeAlpha2ASCII>(address, "de")
            .expect("value should be present")
            .payload,
        b"DE"
    );
    assert!(Telegram::group_write_value::<DPTRegionCodeAlpha2ASCII>(address, "1a").is_err());
}

// Table-driven tests list every subtype in one function.
#![allow(clippy::too_many_lines)]
#![cfg(feature = "dpt")]
use knust::protocol::Telegram;
use knust::protocol::address::RawGroupAddress;
use knust::protocol::dpt::{
    DALIDiagnostics, DPTDALIDiagnostics, DPTSceneConfig, DptPayload, DptType, DptValue, SceneConfig,
};

#[test]
fn scene_configuration_and_dali_diagnostics_round_trip_all_octets() {
    for byte in 0..=u8::MAX {
        let raw = [byte];
        let scene = SceneConfig {
            scene_number: (byte & 63) + 1,
            scene_active: byte & 64 == 0,
            storage_enabled: byte & 128 == 0,
        };
        let dali = DALIDiagnostics {
            address: byte & 63,
            lamp_failure: byte & 64 != 0,
            ballast_failure: byte & 128 != 0,
        };
        assert_eq!(
            DPTSceneConfig::decode(&raw)
                .expect("DPTSceneConfig::decode(&raw) should succeed")
                .value(),
            scene
        );
        assert_eq!(
            DPTDALIDiagnostics::decode(&raw)
                .expect("DPTDALIDiagnostics::decode(&raw) should succeed")
                .value(),
            dali
        );
        assert_eq!(
            DPTSceneConfig::try_new(scene)
                .expect("DPTSceneConfig::try_new(scene) should succeed")
                .as_bytes(),
            raw
        );
        assert_eq!(
            DPTDALIDiagnostics::try_new(dali)
                .expect("DPTDALIDiagnostics::try_new(dali) should succeed")
                .as_bytes(),
            raw
        );
        for (dpt, payload, number) in [
            (
                DptType::SceneConfig,
                DptPayload::SceneConfig(scene),
                "238.001",
            ),
            (
                DptType::DALIDiagnostics,
                DptPayload::DALIDiagnostics(dali),
                "238.600",
            ),
        ] {
            assert_eq!(number.parse::<DptType>().ok(), Some(dpt));
            assert_eq!(
                DptPayload::from_view(
                    dpt.decode_ref(&raw)
                        .expect("dpt.decode_ref(&raw) should succeed")
                ),
                payload
            );
            assert_eq!(
                dpt.encode(&payload)
                    .expect("dpt.encode(&payload) should succeed"),
                raw
            );
            assert_eq!(
                dpt.parse(&payload.formatted(None))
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
        }
        let address = RawGroupAddress::try_from_raw(1)
            .expect("RawGroupAddress::try_from_raw(1) should succeed");
        assert_eq!(
            Telegram::group_write_value::<DPTSceneConfig>(address, scene)
                .expect("value should be present")
                .payload,
            raw
        );
        assert_eq!(
            Telegram::group_write_value::<DPTDALIDiagnostics>(address, dali)
                .expect("value should be present")
                .payload,
            raw
        );
    }
    assert!(
        DPTSceneConfig::try_new(SceneConfig {
            scene_number: 0,
            scene_active: true,
            storage_enabled: true
        })
        .is_err()
    );
    assert!(
        DPTDALIDiagnostics::try_new(DALIDiagnostics {
            address: 64,
            lamp_failure: false,
            ballast_failure: false
        })
        .is_err()
    );
    assert!(DPTSceneConfig::decode(&[]).is_err());
    assert!(
        DptType::SceneConfig
            .encode(&DptPayload::DALIDiagnostics(DALIDiagnostics {
                address: 1,
                lamp_failure: false,
                ballast_failure: false
            }))
            .is_err()
    );
}

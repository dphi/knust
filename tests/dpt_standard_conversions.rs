#![cfg(feature = "dpt")]

use knust::protocol::dpt::{
    BoilerControllerDemand, CharacterAscii, DPTChangeoverMode, DPTForecastTemperature,
    DPTHVACModeNext, DPTLanguageCodeAlpha2ASCII, DPTSceneConfig, DPTValueDemBOC, Forecast,
    ModeNext, SceneConfig,
};
use knust::protocol::dpt::{DPTScalingSpeed, ScalingSpeed};

#[test]
fn base_datapoint_conversions_use_constructor_validation() {
    use knust::protocol::dpt::{
        DPTPercentV16, Dpt14Float, HVACControllerMode, HVACMode, StringAscii, StringLatin1,
        Temperature,
    };

    assert_eq!(HVACMode::try_from(4).unwrap().value(), 4);
    assert!(HVACMode::try_from(5).is_err());
    assert!(HVACControllerMode::try_from(u8::MAX).is_err());
    assert!(DPTPercentV16::try_from(f64::NAN).is_err());
    assert!(Dpt14Float::try_from(f32::NAN).is_err());
    assert!(Temperature::try_from(f32::NAN).is_err());
    assert_eq!("hello".parse::<StringAscii>().unwrap().value(), "hello");
    assert_eq!("café".parse::<StringLatin1>().unwrap().value(), "café");
    assert!("a".repeat(15).parse::<StringAscii>().is_err());
}

#[test]
fn standard_conversions_accept_and_reject_the_same_values_as_constructors() {
    assert_eq!(
        "A".parse::<CharacterAscii>().unwrap(),
        CharacterAscii::try_new("A").unwrap()
    );
    assert!("AB".parse::<CharacterAscii>().is_err());
    assert_eq!(
        "EN".parse::<DPTLanguageCodeAlpha2ASCII>().unwrap().value(),
        "en"
    );
    assert!("123".parse::<DPTLanguageCodeAlpha2ASCII>().is_err());
    assert_eq!(DPTChangeoverMode::try_from(2).unwrap().value(), 2);
    assert!(DPTChangeoverMode::try_from(3).is_err());

    let scene = SceneConfig {
        scene_number: 1,
        scene_active: true,
        storage_enabled: false,
    };
    assert_eq!(
        DPTSceneConfig::try_from(scene).unwrap(),
        DPTSceneConfig::try_new(scene).unwrap()
    );
    assert!(
        DPTSceneConfig::try_from(SceneConfig {
            scene_number: 0,
            ..scene
        })
        .is_err()
    );

    let mode = ModeNext {
        mode: Some(1),
        delay_time: Some(1),
    };
    assert_eq!(
        DPTHVACModeNext::try_from(mode).unwrap(),
        DPTHVACModeNext::try_new(mode).unwrap()
    );
    assert!(
        DPTHVACModeNext::try_from(ModeNext {
            delay_time: Some(0),
            ..mode
        })
        .is_err()
    );

    let demand = BoilerControllerDemand {
        relative_demand: 50,
        stage_1_control: false,
        stage_2_control: true,
    };
    assert_eq!(
        DPTValueDemBOC::try_from(demand).unwrap(),
        DPTValueDemBOC::try_new(demand).unwrap()
    );
    assert!(
        DPTValueDemBOC::try_from(BoilerControllerDemand {
            relative_demand: 101,
            ..demand
        })
        .is_err()
    );

    let scaling = ScalingSpeed {
        time_period: 100,
        percent: 50,
    };
    assert_eq!(
        DPTScalingSpeed::try_from(scaling).unwrap(),
        DPTScalingSpeed::try_new(scaling).unwrap()
    );
    assert!(
        DPTScalingSpeed::try_from(ScalingSpeed {
            percent: 0,
            ..scaling
        })
        .is_err()
    );

    let forecast = Forecast {
        delay_time: None,
        probability: Some(50),
        maximum_value: None,
        minimum_value: None,
    };
    assert_eq!(
        DPTForecastTemperature::try_from(forecast).unwrap(),
        DPTForecastTemperature::try_new(forecast).unwrap()
    );
    assert!(
        DPTForecastTemperature::try_from(Forecast {
            probability: Some(101),
            ..forecast
        })
        .is_err()
    );
}

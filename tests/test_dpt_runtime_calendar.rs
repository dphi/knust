#![cfg(feature = "dpt")]

use knust::protocol::dpt::{DptPayload, DptType};

#[test]
fn runtime_time_checks_each_field() {
    let valid = DptPayload::Time {
        day: 7,
        hour: 23,
        minute: 59,
        second: 59,
    };
    assert_eq!(
        DptType::TimeOfDay
            .encode(&valid)
            .expect("DptType::TimeOfDay.encode(&valid) should succeed"),
        [0xf7, 59, 59]
    );
    for (day, hour, minute, second) in [(8, 0, 0, 0), (0, 24, 0, 0), (0, 0, 60, 0), (0, 0, 0, 60)] {
        let payload = DptPayload::Time {
            day,
            hour,
            minute,
            second,
        };
        assert!(
            DptType::TimeOfDay.encode(&payload).is_err(),
            "invalid time {payload:?} must be rejected"
        );
    }
}

#[test]
fn runtime_date_checks_calendar_fields_and_year_boundaries() {
    for (day, month, year, expected) in [(1, 1, 1990, 90), (31, 12, 2089, 89)] {
        let payload = DptPayload::Date { day, month, year };
        assert_eq!(
            DptType::Date
                .encode(&payload)
                .expect("DptType::Date.encode(&payload) should succeed"),
            [day, month, expected]
        );
    }
    for (day, month, year) in [
        (0, 1, 2000),
        (32, 1, 2000),
        (1, 0, 2000),
        (1, 13, 2000),
        (1, 1, 1989),
        (1, 1, 2090),
    ] {
        let payload = DptPayload::Date { day, month, year };
        assert!(
            DptType::Date.encode(&payload).is_err(),
            "invalid date {payload:?}"
        );
    }
}

#[test]
fn runtime_datetime_checks_fields_and_24_hour_boundary() {
    let first = DptPayload::DateTime {
        year: 1900,
        month: 1,
        day: 1,
        day_of_week: 0,
        hour: 0,
        minute: 0,
        second: 0,
    };
    assert_eq!(
        DptType::DateTime
            .encode(&first)
            .expect("DptType::DateTime.encode(&first) should succeed"),
        [0, 1, 1, 0, 0, 0, 0, 0]
    );
    let last = DptPayload::DateTime {
        year: 2155,
        month: 12,
        day: 31,
        day_of_week: 7,
        hour: 24,
        minute: 0,
        second: 0,
    };
    assert_eq!(
        DptType::DateTime
            .encode(&last)
            .expect("DptType::DateTime.encode(&last) should succeed"),
        [255, 12, 31, 0xf8, 0, 0, 0, 0]
    );
    for (year, month, day, day_of_week, hour, minute, second) in [
        (1899, 1, 1, 0, 0, 0, 0),
        (2156, 1, 1, 0, 0, 0, 0),
        (2000, 0, 1, 0, 0, 0, 0),
        (2000, 13, 1, 0, 0, 0, 0),
        (2000, 1, 0, 0, 0, 0, 0),
        (2000, 1, 32, 0, 0, 0, 0),
        (2000, 1, 1, 8, 0, 0, 0),
        (2000, 1, 1, 0, 25, 0, 0),
        (2000, 1, 1, 0, 24, 1, 0),
        (2000, 1, 1, 0, 24, 0, 1),
        (2000, 1, 1, 0, 0, 60, 0),
        (2000, 1, 1, 0, 0, 0, 60),
    ] {
        let payload = DptPayload::DateTime {
            year,
            month,
            day,
            day_of_week,
            hour,
            minute,
            second,
        };
        assert!(
            DptType::DateTime.encode(&payload).is_err(),
            "invalid date/time {payload:?}"
        );
    }
}

#[test]
fn runtime_scene_numbers_must_be_one_based() {
    for (scene, encoded) in [(1, 0), (64, 63)] {
        assert_eq!(
            DptType::SceneNumber
                .encode(&DptPayload::Scene(scene))
                .expect("value should be present"),
            [encoded]
        );
        for learn in [false, true] {
            let payload = DptPayload::SceneControl { scene, learn };
            assert_eq!(
                DptType::SceneControl
                    .encode(&payload)
                    .expect("DptType::SceneControl.encode(&payload) should succeed"),
                [encoded | if learn { 0x80 } else { 0 }]
            );
        }
    }
    for scene in [0, 65, u8::MAX] {
        assert!(
            DptType::SceneNumber
                .encode(&DptPayload::Scene(scene))
                .is_err()
        );
        for learn in [false, true] {
            assert!(
                DptType::SceneControl
                    .encode(&DptPayload::SceneControl { scene, learn })
                    .is_err()
            );
        }
    }
}

#[test]
fn runtime_color_coordinates_must_be_finite_and_normalized() {
    let valid = DptPayload::ColorXYY {
        x: 0.0,
        y: 1.0,
        brightness: 128,
    };
    assert_eq!(
        DptType::ColorXYY
            .encode(&valid)
            .expect("DptType::ColorXYY.encode(&valid) should succeed"),
        [0, 0, 255, 255, 128, 3]
    );
    for coordinate in [-0.01, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for (x, y) in [(coordinate, 0.5), (0.5, coordinate)] {
            let payload = DptPayload::ColorXYY {
                x,
                y,
                brightness: 128,
            };
            assert!(
                DptType::ColorXYY.encode(&payload).is_err(),
                "invalid coordinates {payload:?}"
            );
        }
    }
}

#[test]
fn runtime_four_byte_float_must_be_finite_and_representable() {
    for value in [f32::MIN, 0.0, f32::MAX] {
        assert_eq!(
            DptType::Acceleration
                .encode(&DptPayload::Float(f64::from(value)))
                .expect("value should be present"),
            value.to_be_bytes()
        );
    }
    for value in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::from(f32::MAX) * 2.0,
        f64::from(f32::MIN) * 2.0,
    ] {
        assert!(
            DptType::Acceleration
                .encode(&DptPayload::Float(value))
                .is_err(),
            "invalid float {value:?}"
        );
    }
}

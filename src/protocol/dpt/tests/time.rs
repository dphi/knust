//! Time datapoint tests.

use super::*;

#[test]
fn test_time_weekday_label() {
    let no_day = [8, 14, 22];
    let view = DptType::TimeOfDay
        .decode_ref(&no_day)
        .expect("DptType::TimeOfDay.decode_ref(&no_day) should succeed");
    assert_eq!(view.formatted(DptType::TimeOfDay), "08:14:22");

    let thursday = [(4 << 5) | 8, 14, 22];
    let view = DptType::TimeOfDay
        .decode_ref(&thursday)
        .expect("DptType::TimeOfDay.decode_ref(&thursday) should succeed");
    assert_eq!(view.formatted(DptType::TimeOfDay), "08:14:22 (Thursday)");
}

#[test]
fn test_datetime_weekday_label() {
    // 2026-06-11, Thursday, 08:14:22 (see datetime_view_byte_layout in view.rs)
    let bytes = [0x7E, 0x06, 0x0B, (4 << 5) | 8, 14, 22, 0x00, 0x00];
    let view = DptType::DateTime
        .decode_ref(&bytes)
        .expect("DptType::DateTime.decode_ref(&bytes) should succeed");
    assert_eq!(
        view.formatted(DptType::DateTime),
        "2026-06-11 08:14:22 (Thursday)"
    );

    let no_day = [0x7E, 0x06, 0x0B, 8, 14, 22, 0x00, 0x00];
    let view = DptType::DateTime
        .decode_ref(&no_day)
        .expect("DptType::DateTime.decode_ref(&no_day) should succeed");
    assert_eq!(view.formatted(DptType::DateTime), "2026-06-11 08:14:22");
}

#[test]
fn test_time_of_day_python_parity() {
    let time = TimeOfDay::try_new(1, 23, 59, 58)
        .expect("TimeOfDay::try_new(1, 23, 59, 58) should succeed");
    assert_eq!(time.as_bytes(), &[(1 << 5) | 0x17, 59, 58]);

    let decoded = TimeOfDay::from_bytes(&[(7 << 5) | 0x0c, 34, 56])
        .expect("TimeOfDay::from_bytes(&[(7 << 5) | 0x0c, 34, 56]) should succeed");
    assert_eq!(decoded.day, 7);
    assert_eq!(decoded.hour, 12);
    assert_eq!(decoded.minute, 34);
    assert_eq!(decoded.second, 56);
    assert_eq!(decoded.as_bytes(), &[(7 << 5) | 0x0c, 34, 56]);

    assert!(TimeOfDay::from_bytes(&[24, 0, 0]).is_err());
    assert!(TimeOfDay::from_bytes(&[0, 60, 0]).is_err());
    assert!(TimeOfDay::from_bytes(&[0, 0, 60]).is_err());
}

#[test]
fn test_date_python_parity() {
    let date = Date::try_new(31, 12, 89).expect("Date::try_new(31, 12, 89) should succeed");
    assert_eq!(date.as_bytes(), &[31, 12, 89]);

    let decoded =
        Date::from_bytes(&[1, 1, 24]).expect("Date::from_bytes(&[1, 1, 24]) should succeed");
    assert_eq!(decoded.day, 1);
    assert_eq!(decoded.month, 1);
    assert_eq!(decoded.year, 24);
    assert_eq!(decoded.as_bytes(), &[1, 1, 24]);

    assert!(Date::from_bytes(&[0, 1, 24]).is_err());
    assert!(Date::from_bytes(&[1, 0, 24]).is_err());
    assert!(Date::from_bytes(&[1, 13, 24]).is_err());
}

#[test]
fn test_datetime_python_parity_encode_midnight() {
    let datetime = DateTime::try_new(24, 1, 1, 0, 0, 0, 0)
        .expect("DateTime::try_new(24, 1, 1, 0, 0, 0, 0) should succeed");

    assert_eq!(datetime.as_bytes(), &[24, 1, 1, 0, 0, 0, 0, 0]);
}

#[test]
fn test_datetime_python_parity_decode_external_sync_source_reliable() {
    let raw = [24, 1, 1, 0, 0, 0, 0, 0xC0];
    let datetime = DateTime::from_bytes(&raw).expect("DateTime::from_bytes(&raw) should succeed");

    assert_eq!(datetime.as_bytes(), &raw);

    let debug = format!("{datetime:?}");
    assert!(debug.contains("external_sync: true"));
    assert!(debug.contains("source_reliable: true"));
}

#[test]
fn test_datetime_python_parity_invalid_group_flags() {
    let datetime = DateTime::try_new_with_flags(
        DateTimeParts {
            year: 24,
            month: 1,
            day: 1,
            day_of_week: 1,
            hour: 12,
            minute: 34,
            second: 56,
        },
        DateTimeFlags {
            no_wd: true,
            no_year: true,
            no_date: true,
            no_dow: true,
            no_time: true,
            ..DateTimeFlags::default()
        },
    )
    .expect("DateTime::try_new_with_flags( DateTimeParts { y... should succeed");

    assert_eq!(datetime.as_bytes(), &[0, 0, 0, 0, 0, 0, 0x3E, 0]);
}

#[test]
fn test_datetime_python_parity_24_hour_validation() {
    let midnight = DateTime::from_bytes(&[24, 1, 1, 24, 0, 0, 0, 0])
        .expect("DateTime::from_bytes(&[24, 1, 1, 24, 0, 0, 0, 0]) should succeed");
    assert_eq!(midnight.as_bytes(), &[24, 1, 1, 24, 0, 0, 0, 0]);

    assert!(DateTime::from_bytes(&[24, 1, 1, 24, 1, 0, 0, 0]).is_err());
}

#[test]
fn test_parse_date_time_datetime_round_trip() {
    assert_eq!(
        DptType::TimeOfDay
            .parse("08:14:22 (Thursday)")
            .expect("test value should be available"),
        vec![(4 << 5) | 8, 14, 22]
    );
    assert_eq!(
        DptType::Date
            .parse("2026-06-11")
            .expect("DptType::Date.parse(\"2026-06-11\") should succeed"),
        vec![11, 6, 26]
    );
    assert_eq!(
        DptType::DateTime
            .parse("2026-06-11 08:14:22 (Thursday)")
            .expect("value should be present"),
        vec![0x7E, 0x06, 0x0B, (4 << 5) | 8, 14, 22, 0x00, 0x00]
    );
}

#[test]
fn test_parse_date_datetime_out_of_range_year_errors_instead_of_panicking_or_truncating() {
    // DPT 11 (Date) only fits years 1990-2089 in its 2-digit field; out of
    // range must error, not underflow-panic.
    assert!(DptType::Date.parse("1800-01-01").is_err());
    assert!(DptType::Date.parse("2200-01-01").is_err());
    assert!(DptType::Date.parse("1990-01-01").is_ok());
    assert!(DptType::Date.parse("2089-01-01").is_ok());

    // DPT 19 (DateTime) only fits years 1900-2155 in its 1-byte field; out
    // of range must error, not silently wrap to the wrong year.
    assert!(DptType::DateTime.parse("2300-01-01 00:00:00").is_err());
    assert!(DptType::DateTime.parse("1899-01-01 00:00:00").is_err());
    assert!(DptType::DateTime.parse("2155-01-01 00:00:00").is_ok());
}

#![cfg(feature = "dpt")]
use knust::IndividualAddress;

#[test]
fn numeric_individual_addresses_reject_out_of_range_components() {
    assert!(IndividualAddress::try_new(16, 0, 1).is_err());
    assert!(IndividualAddress::try_new(0, 16, 1).is_err());
    assert_eq!(IndividualAddress::new(15, 15, 255).raw(), u16::MAX);
}

#[test]
#[should_panic(expected = "area out of range")]
fn individual_address_constructor_rejects_out_of_range_area() {
    let _ = IndividualAddress::new(16, 0, 1);
}

#[test]
#[should_panic(expected = "line out of range")]
fn individual_address_constructor_rejects_out_of_range_line() {
    let _ = IndividualAddress::new(0, 16, 1);
}
use knust::protocol::RawGroupAddress;
use knust::protocol::dpt::DptType;

#[test]
fn address_and_dpt_parsers_reject_non_ascii_digits_and_trailing_newlines() {
    assert!("²/2/3".parse::<RawGroupAddress>().is_err());
    assert!("1/2/3\n".parse::<RawGroupAddress>().is_err());
    assert!("1.².3".parse::<IndividualAddress>().is_err());
    assert!("1.2.3\n".parse::<IndividualAddress>().is_err());
    assert!("9.001\n".parse::<DptType>().is_err());
    assert!("TPD-9".parse::<DptType>().is_err());
}

#[test]
fn dpt_numbers_round_trip_through_standard_rust_traits() {
    for (input, canonical) in [("9.1", "9.001"), ("25.1000", "25.1000")] {
        let dpt: DptType = input.parse().expect("input.parse() should succeed");
        assert_eq!(dpt.to_string(), canonical);
        assert_eq!(
            canonical
                .parse::<DptType>()
                .expect("test value should be available"),
            dpt
        );
    }
    assert_eq!(DptType::from_number(u16::MAX, u16::MAX), None);
    assert!("65535.65535".parse::<DptType>().is_err());
}

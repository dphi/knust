use super::*;
use proptest::prelude::*;
use std::str::FromStr;

#[test]
fn individual_address_accepts_every_raw_value() {
    for raw in u16::MIN..=u16::MAX {
        assert_eq!(IndividualAddress::from(raw).raw(), raw);
    }
}

#[test]
fn group_component_conversions_reject_out_of_range_values() {
    assert_eq!(
        MainGroup::try_from(15)
            .expect("MainGroup::try_from(15) should succeed")
            .get(),
        15
    );
    assert!(MainGroup::try_from(16).is_err());
    assert_eq!(
        MiddleGroup::try_from(7)
            .expect("MiddleGroup::try_from(7) should succeed")
            .get(),
        7
    );
    assert!(MiddleGroup::try_from(8).is_err());
    assert!(
        RawGroupAddress::try_from(GroupAddressParts {
            main: 16,
            middle: 0,
            sub: 0
        })
        .is_err()
    );
    assert!(
        IndividualAddress::try_from(IndividualAddressParts {
            area: 0,
            line: 16,
            device: 0
        })
        .is_err()
    );
}
/// For any KNX address input, invalid addresses should be rejected with appropriate
/// error messages and valid addresses should parse correctly.
#[test]
fn property_address_validation_completeness() {
    proptest!(|(
        // Generate valid group address components
        main in 0u8..=RawGroupAddress::MAX_MAIN,
        middle in 0u8..=RawGroupAddress::MAX_MIDDLE,
        sub in 0u8..=RawGroupAddress::MAX_SUB,

        // Generate valid individual address components
        area in 0u8..=IndividualAddress::MAX_AREA,
        line in 0u8..=IndividualAddress::MAX_LINE,
        device in 0u8..=IndividualAddress::MAX_DEVICE,

        // Generate invalid components for testing validation
        invalid_main in (RawGroupAddress::MAX_MAIN + 1)..=255u8,
        invalid_middle in (RawGroupAddress::MAX_MIDDLE + 1)..=255u8,
        invalid_area in (IndividualAddress::MAX_AREA + 1)..=255u8,
        invalid_line in (IndividualAddress::MAX_LINE + 1)..=255u8,
    )| {
        // Test valid RawGroupAddress creation and parsing
        let group_addr = RawGroupAddress::new(MainGroup::new(main), MiddleGroup::new(middle), sub);
        prop_assert_eq!(group_addr.main(), main);
        prop_assert_eq!(group_addr.middle(), middle);
        prop_assert_eq!(group_addr.sub(), sub);

        // Test RawGroupAddress string round trip
        let group_str = group_addr.to_string();
        let parsed_group = RawGroupAddress::from_str(&group_str)?;
        prop_assert_eq!(group_addr, parsed_group);

        // Test valid IndividualAddress creation and parsing
        let individual_addr = IndividualAddress::new(area, line, device);
        prop_assert_eq!(individual_addr.area(), area);
        prop_assert_eq!(individual_addr.line(), line);
        prop_assert_eq!(individual_addr.device(), device);

        // Test IndividualAddress string round trip
        let individual_str = individual_addr.to_string();
        let parsed_individual = IndividualAddress::from_str(&individual_str)?;
        prop_assert_eq!(individual_addr, parsed_individual);

        // Test Address enum conversions
        let group_enum: Address = group_addr.into();
        let individual_enum: Address = individual_addr.into();
        prop_assert_eq!(group_enum.to_string(), group_str);
        prop_assert_eq!(individual_enum.to_string(), individual_str);

        // Test invalid RawGroupAddress components are rejected
        prop_assert!(RawGroupAddress::try_new(invalid_main, middle, sub).is_err());
        prop_assert!(RawGroupAddress::try_new(main, invalid_middle, sub).is_err());

        // Test invalid IndividualAddress components are rejected
        prop_assert!(IndividualAddress::try_new(invalid_area, line, device).is_err());
        prop_assert!(IndividualAddress::try_new(area, invalid_line, device).is_err());

        // Test conversion traits
        let group_parts = GroupAddressParts::try_from(group_addr)?;
        prop_assert_eq!(group_parts, GroupAddressParts { main, middle, sub });
        prop_assert_eq!(RawGroupAddress::try_from(group_parts)?, group_addr);

        let individual_parts: IndividualAddressParts = individual_addr.into();
        prop_assert_eq!(individual_parts, IndividualAddressParts { area, line, device });
        prop_assert_eq!(IndividualAddress::try_from(individual_parts)?, individual_addr);

        let group_raw: u16 = group_addr.into();
        let individual_raw: u16 = individual_addr.into();
        prop_assert_eq!(RawGroupAddress::try_from(group_raw)?, group_addr);
        prop_assert_eq!(IndividualAddress::from(individual_raw), individual_addr);
    });
}

#[test]
fn test_group_address_validation() {
    // Test valid group addresses
    let addr = RawGroupAddress::new(MainGroup::new(15), MiddleGroup::new(7), 255);
    assert_eq!(addr.main(), 15);
    assert_eq!(addr.middle(), 7);
    assert_eq!(addr.sub(), 255);

    // Test invalid main group (> 15)
    let result = RawGroupAddress::try_new(16, 0, 0);
    assert!(result.is_err());
    if let Err(e) = result {
        assert!(e.to_string().contains("main"));
    }

    // Test invalid middle group (> 7)
    let result = RawGroupAddress::try_new(0, 8, 0);
    assert!(result.is_err());
    if let Err(e) = result {
        assert!(e.to_string().contains("middle"));
    }

    // Test parsing valid string
    let addr = RawGroupAddress::from_str("1/2/3")
        .expect("RawGroupAddress::from_str(\"1/2/3\") should succeed");
    assert_eq!(addr.main(), 1);
    assert_eq!(addr.middle(), 2);
    assert_eq!(addr.sub(), 3);

    // Test parsing invalid strings
    assert!(RawGroupAddress::from_str("1/2").is_err());
    assert!(RawGroupAddress::from_str("1/2/3/4").is_err());
    assert!(RawGroupAddress::from_str("16/0/0").is_err());
    assert!(RawGroupAddress::from_str("0/8/0").is_err());
    assert!(RawGroupAddress::from_str("a/b/c").is_err());
}

#[test]
fn test_individual_address_validation() {
    // Test valid individual addresses
    let addr = IndividualAddress::new(15, 15, 255);
    assert_eq!(addr.area(), 15);
    assert_eq!(addr.line(), 15);
    assert_eq!(addr.device(), 255);

    // Test invalid area (> 15)
    let result = IndividualAddress::try_new(16, 0, 0);
    assert!(result.is_err());
    if let Err(e) = result {
        assert!(e.to_string().contains("area"));
    }

    // Test invalid line (> 15)
    let result = IndividualAddress::try_new(0, 16, 0);
    assert!(result.is_err());
    if let Err(e) = result {
        assert!(e.to_string().contains("line"));
    }

    // Test parsing valid string
    let addr = IndividualAddress::from_str("1.2.3")
        .expect("IndividualAddress::from_str(\"1.2.3\") should succeed");
    assert_eq!(addr.area(), 1);
    assert_eq!(addr.line(), 2);
    assert_eq!(addr.device(), 3);

    // Test parsing invalid strings
    assert!(IndividualAddress::from_str("1.2").is_err());
    assert!(IndividualAddress::from_str("1.2.3.4").is_err());
    assert!(IndividualAddress::from_str("16.0.0").is_err());
    assert!(IndividualAddress::from_str("0.16.0").is_err());
    assert!(IndividualAddress::from_str("a.b.c").is_err());
}

#[test]
fn test_address_display() {
    let group_addr = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
    assert_eq!(group_addr.to_string(), "1/2/3");

    let individual_addr = IndividualAddress::new(1, 2, 3);
    assert_eq!(individual_addr.to_string(), "1.2.3");

    let group_enum = Address::Group(group_addr);
    assert_eq!(group_enum.to_string(), "1/2/3");

    let individual_enum = Address::Individual(individual_addr);
    assert_eq!(individual_enum.to_string(), "1.2.3");
}

#[test]
fn test_address_raw_values() {
    // Test RawGroupAddress raw value calculation
    let addr = RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
    let expected_raw = (1u16 << 11) | (2u16 << 8) | 3u16;
    assert_eq!(addr.raw(), expected_raw);

    let addr_from_raw = RawGroupAddress::try_from_raw(expected_raw)
        .expect("RawGroupAddress::try_from_raw(expected_raw) should succeed");
    assert_eq!(addr, addr_from_raw);

    // Test IndividualAddress raw value calculation
    let addr = IndividualAddress::new(1, 2, 3);
    let expected_raw = (1u16 << 12) | (2u16 << 8) | 3u16;
    assert_eq!(addr.raw(), expected_raw);

    let addr_from_raw = IndividualAddress::from_raw(expected_raw);
    assert_eq!(addr, addr_from_raw);
}

#[test]
fn address_from_str_round_trips_both_kinds_and_rejects_invalid_input() {
    for input in ["1/2/3", "1.2.3"] {
        let address: Address = input.parse().expect("input.parse() should succeed");
        assert_eq!(address.to_string(), input);
    }
    assert!("not-an-address".parse::<Address>().is_err());
}

#[test]
fn test_broadcast_addresses() {
    // Test group broadcast
    let group_broadcast = RawGroupAddress::broadcast();
    assert!(group_broadcast.is_broadcast());
    assert_eq!(
        group_broadcast.parts(),
        GroupAddressParts {
            main: 0,
            middle: 0,
            sub: 0
        }
    );

    // Test individual broadcast
    let individual_broadcast = IndividualAddress::broadcast();
    assert!(individual_broadcast.is_broadcast());
    assert_eq!(
        individual_broadcast.parts(),
        IndividualAddressParts {
            area: 0,
            line: 0,
            device: 0
        }
    );
}

#[test]
fn test_address_ordering() {
    let addr1 = RawGroupAddress::from_parts(1, 0, 0)
        .expect("RawGroupAddress::from_parts(1, 0, 0) should succeed");
    let addr2 = RawGroupAddress::from_parts(1, 0, 1)
        .expect("RawGroupAddress::from_parts(1, 0, 1) should succeed");
    let addr3 = RawGroupAddress::from_parts(1, 1, 0)
        .expect("RawGroupAddress::from_parts(1, 1, 0) should succeed");

    assert!(addr1 < addr2);
    assert!(addr2 < addr3);
    assert!(addr1 < addr3);

    let iaddr1 = IndividualAddress::new(1, 0, 0);
    let iaddr2 = IndividualAddress::new(1, 0, 1);
    let iaddr3 = IndividualAddress::new(1, 1, 0);

    assert!(iaddr1 < iaddr2);
    assert!(iaddr2 < iaddr3);
    assert!(iaddr1 < iaddr3);
}

#[test]
fn test_conversion_traits() {
    let group_addr = RawGroupAddress::new(MainGroup::new(5), MiddleGroup::new(3), 100);

    // Test named component conversion
    let parts = GroupAddressParts::try_from(group_addr)
        .expect("GroupAddressParts::try_from(group_addr) should succeed");
    assert_eq!(
        parts,
        GroupAddressParts {
            main: 5,
            middle: 3,
            sub: 100
        }
    );
    assert_eq!(
        RawGroupAddress::try_from(parts).expect("RawGroupAddress::try_from(parts) should succeed"),
        group_addr
    );
    let max_address = RawGroupAddress::try_from_raw(RawGroupAddress::MAX_RAW)
        .expect("RawGroupAddress::try_from_raw(RawGroupAddress::... should succeed");
    let max_parts = GroupAddressParts::try_from(max_address)
        .expect("GroupAddressParts::try_from(max_address) should succeed");
    assert_eq!(
        RawGroupAddress::try_from(max_parts)
            .expect("RawGroupAddress::try_from(max_parts) should succeed"),
        max_address
    );
    assert!(GroupAddressParts::try_from(RawGroupAddress::from_raw_unchecked(0x8001)).is_err());

    // Test raw conversion
    let raw: u16 = group_addr.into();
    let from_raw =
        RawGroupAddress::try_from(raw).expect("RawGroupAddress::try_from(raw) should succeed");
    assert_eq!(from_raw, group_addr);

    let individual_addr = IndividualAddress::new(2, 5, 50);

    // Test named component conversion
    let parts: IndividualAddressParts = individual_addr.into();
    assert_eq!(
        parts,
        IndividualAddressParts {
            area: 2,
            line: 5,
            device: 50
        }
    );
    assert_eq!(
        IndividualAddress::try_from(parts)
            .expect("IndividualAddress::try_from(parts) should succeed"),
        individual_addr
    );

    // Test raw conversion
    let raw: u16 = individual_addr.into();
    let from_raw = IndividualAddress::from(raw);
    assert_eq!(from_raw, individual_addr);
}

#[test]
fn test_address_enum_parsing() {
    // Test parsing group address through Address enum
    let group_str = "1/2/3";
    let addr = Address::try_from(group_str).expect("Address::try_from(group_str) should succeed");
    if let Address::Group(group_addr) = addr {
        assert_eq!(
            group_addr.parts(),
            GroupAddressParts {
                main: 1,
                middle: 2,
                sub: 3
            }
        );
    } else {
        panic!("Expected Group address");
    }

    // Test parsing individual address through Address enum
    let individual_str = "1.2.3";
    let addr = Address::try_from(individual_str)
        .expect("Address::try_from(individual_str) should succeed");
    if let Address::Individual(individual_addr) = addr {
        assert_eq!(
            individual_addr.parts(),
            IndividualAddressParts {
                area: 1,
                line: 2,
                device: 3
            }
        );
    } else {
        panic!("Expected Individual address");
    }

    // Test invalid format
    assert!(Address::try_from("invalid").is_err());
}

#[test]
fn test_const_functions() {
    // Test const functions work at compile time
    const GROUP_ADDR: RawGroupAddress =
        RawGroupAddress::new(MainGroup::new(1), MiddleGroup::new(2), 3);
    const INDIVIDUAL_ADDR: IndividualAddress = IndividualAddress::new(1, 2, 3);
    // Test const validation with try_new
    const VALID_GROUP: std::result::Result<RawGroupAddress, AddressError> =
        RawGroupAddress::try_new(1, 2, 3);
    const VALID_INDIVIDUAL: std::result::Result<IndividualAddress, AddressError> =
        IndividualAddress::try_new(1, 2, 3);
    // Test const validation
    const INVALID_GROUP: std::result::Result<RawGroupAddress, AddressError> =
        RawGroupAddress::try_new(32, 0, 0);
    const INVALID_INDIVIDUAL: std::result::Result<IndividualAddress, AddressError> =
        IndividualAddress::try_new(16, 0, 0);

    assert_eq!(
        GROUP_ADDR.parts(),
        GroupAddressParts {
            main: 1,
            middle: 2,
            sub: 3
        }
    );
    assert_eq!(
        INDIVIDUAL_ADDR.parts(),
        IndividualAddressParts {
            area: 1,
            line: 2,
            device: 3
        }
    );

    assert!(VALID_GROUP.is_ok());
    assert!(VALID_INDIVIDUAL.is_ok());

    assert!(INVALID_GROUP.is_err());
    assert!(INVALID_INDIVIDUAL.is_err());
}

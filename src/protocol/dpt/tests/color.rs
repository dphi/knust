//! Color datapoint tests.

use super::*;

#[test]
fn test_color_rgb_python_parity() {
    let color = ColorRGB::new(1, 2, 3);
    assert_eq!(color.as_bytes(), &[1, 2, 3]);

    let decoded = ColorRGB::from_bytes(&[255, 128, 0])
        .expect("ColorRGB::from_bytes(&[255, 128, 0]) should succeed");
    assert_eq!(decoded.red, 255);
    assert_eq!(decoded.green, 128);
    assert_eq!(decoded.blue, 0);
    assert_eq!(decoded.as_bytes(), &[255, 128, 0]);

    assert!(ColorRGB::from_bytes(&[1, 2]).is_err());
}

#[test]
fn test_color_rgbw_python_parity() {
    let color = ColorRGBW::new(1, 2, 3, 4);
    assert_eq!(color.as_bytes(), &[1, 2, 3, 4, 0, 0x0F]);

    let partial = ColorRGBW::new_with_validity(
        1,
        2,
        3,
        4,
        ColorRGBWValidity {
            red: true,
            green: false,
            blue: true,
            white: false,
        },
    );
    assert_eq!(partial.as_bytes(), &[1, 0, 3, 0, 0, 0x0A]);

    let decoded = ColorRGBW::from_bytes(&[9, 8, 7, 6, 0, 0x05])
        .expect("ColorRGBW::from_bytes(&[9, 8, 7, 6, 0, 0x05]) should succeed");
    assert_eq!(decoded.red, 9);
    assert_eq!(decoded.green, 8);
    assert_eq!(decoded.blue, 7);
    assert_eq!(decoded.white, 6);
    assert!(!decoded.red_valid);
    assert!(decoded.green_valid);
    assert!(!decoded.blue_valid);
    assert!(decoded.white_valid);
    assert_eq!(decoded.as_bytes(), &[0, 8, 0, 6, 0, 0x05]);

    assert!(ColorRGBW::from_bytes(&[1, 2, 3, 4]).is_err());
}

#[test]
fn test_color_xyy_python_parity() {
    let color = ColorXYY::new(1, 2, 3);
    assert_eq!(color.as_bytes(), &[0, 1, 0, 2, 3, 0x03]);

    let partial = ColorXYY::new_with_validity(
        1,
        2,
        3,
        ColorXYYValidity {
            color: false,
            brightness: true,
        },
    );
    assert_eq!(partial.as_bytes(), &[0, 0, 0, 0, 3, 0x01]);

    let decoded = ColorXYY::from_bytes(&[0, 10, 0, 20, 30, 0x02])
        .expect("ColorXYY::from_bytes(&[0, 10, 0, 20, 30, 0x02]) should succeed");
    assert_eq!(decoded.x, 10);
    assert_eq!(decoded.y, 20);
    assert_eq!(decoded.brightness, 30);
    assert!(decoded.color_valid);
    assert!(!decoded.brightness_valid);
    assert_eq!(decoded.as_bytes(), &[0, 10, 0, 20, 0, 0x02]);

    assert!(ColorXYY::from_bytes(&[0, 1, 0, 2, 3]).is_err());
}

#[test]
fn owned_payload_drops_rgbw_validity_flags() {
    let bytes = [1, 2, 3, 4, 0, 0x05];
    let view = DptType::ColorRGBW
        .decode_ref(&bytes)
        .expect("DptType::ColorRGBW.decode_ref(&bytes) should succeed");
    let payload = DptPayload::from_view(view);

    assert_eq!(view.raw(), bytes);
    assert_eq!(
        payload,
        DptPayload::ColorRGBW {
            r: 1,
            g: 2,
            b: 3,
            w: 4,
        }
    );
    assert_eq!(
        DptType::ColorRGBW
            .encode(&payload)
            .expect("DptType::ColorRGBW.encode(&payload) should succeed")[5],
        0x0f
    );
}

#[test]
fn test_parse_colors() {
    assert_eq!(
        DptType::ColorRGB
            .parse("RGB(255, 128, 0)")
            .expect("test value should be available"),
        vec![255, 128, 0]
    );
    assert_eq!(
        DptType::ColorRGB
            .parse("#FF8000")
            .expect("DptType::ColorRGB.parse(\"#FF8000\") should succeed"),
        vec![255, 128, 0]
    );
}

//! `TryFrom<&[u8]>` on protocol frames agrees with their own decoders and
//! rejects truncated input without panicking.

/// Inputs that are too short or malformed for every frame type.
const BAD_INPUTS: &[&[u8]] = &[&[], &[0x00]];

/// Inputs that some frame types accept.
const OTHER_INPUTS: &[&[u8]] = &[
    &[0xFF; 3],
    &[0x06, 0x10, 0x02],
    &[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    &[0x03, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08],
    &[
        0x29, 0x00, 0xBC, 0xE0, 0x11, 0x01, 0x00, 0x01, 0x01, 0x00, 0x81,
    ],
    &[0x06, 0x10, 0x02, 0x06, 0x00, 0x08, 0x01, 0x00],
];

fn check<T>(decode: impl Fn(&[u8]) -> bool)
where
    for<'a> T: TryFrom<&'a [u8]>,
{
    for input in BAD_INPUTS {
        assert!(
            T::try_from(input).is_err(),
            "{} accepts {input:?}",
            std::any::type_name::<T>()
        );
    }
    for input in BAD_INPUTS.iter().chain(OTHER_INPUTS) {
        assert_eq!(
            T::try_from(input).is_ok(),
            decode(input),
            "{} disagrees with its decoder on {input:?}",
            std::any::type_name::<T>()
        );
    }
}

#[test]
fn management_apdus_try_from_matches_decode() {
    check::<knust::protocol::management::IndividualAddressSerialResponse>(|b| {
        knust::protocol::management::IndividualAddressSerialResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyService>(|b| {
        knust::protocol::management::FunctionPropertyService::decode(b).is_ok()
    });
    check::<knust::protocol::management::DeviceDescriptorResponse>(|b| {
        knust::protocol::management::DeviceDescriptorResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::PropertyDescriptionResponse>(|b| {
        knust::protocol::management::PropertyDescriptionResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::AuthorizeRequest>(|b| {
        knust::protocol::management::AuthorizeRequest::decode(b).is_ok()
    });
    check::<knust::protocol::management::AuthorizeResponse>(|b| {
        knust::protocol::management::AuthorizeResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::RestartMasterReset>(|b| {
        knust::protocol::management::RestartMasterReset::decode(b).is_ok()
    });
    check::<knust::protocol::management::RestartMasterResetResponse>(|b| {
        knust::protocol::management::RestartMasterResetResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::MemoryRead>(|b| {
        knust::protocol::management::MemoryRead::decode(b).is_ok()
    });
    check::<knust::protocol::management::MemoryResponse>(|b| {
        knust::protocol::management::MemoryResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::MemoryWrite>(|b| {
        knust::protocol::management::MemoryWrite::decode(b).is_ok()
    });
    check::<knust::protocol::management::UserMemoryRead>(|b| {
        knust::protocol::management::UserMemoryRead::decode(b).is_ok()
    });
    check::<knust::protocol::management::UserMemoryResponse>(|b| {
        knust::protocol::management::UserMemoryResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::UserMemoryWrite>(|b| {
        knust::protocol::management::UserMemoryWrite::decode(b).is_ok()
    });
    check::<knust::protocol::management::PropertyValueRead>(|b| {
        knust::protocol::management::PropertyValueRead::decode(b).is_ok()
    });
    check::<knust::protocol::management::PropertyValueResponse>(|b| {
        knust::protocol::management::PropertyValueResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::PropertyValueWrite>(|b| {
        knust::protocol::management::PropertyValueWrite::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyCommand>(|b| {
        knust::protocol::management::FunctionPropertyCommand::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyStateRead>(|b| {
        knust::protocol::management::FunctionPropertyStateRead::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyExtCommand>(|b| {
        knust::protocol::management::FunctionPropertyExtCommand::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyExtStateRead>(|b| {
        knust::protocol::management::FunctionPropertyExtStateRead::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyStateResponse>(|b| {
        knust::protocol::management::FunctionPropertyStateResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::FunctionPropertyExtStateResponse>(|b| {
        knust::protocol::management::FunctionPropertyExtStateResponse::decode(b).is_ok()
    });
    check::<knust::protocol::management::PropertyDescriptionRead>(|b| {
        knust::protocol::management::PropertyDescriptionRead::decode(b).is_ok()
    });
}

#[test]
fn knxip_frames_try_from_matches_parse() {
    check::<knust::protocol::knxip::KnxIpHeader>(|b| {
        knust::protocol::knxip::KnxIpHeader::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::Hpai>(|b| knust::protocol::knxip::Hpai::parse(b).is_ok());
    check::<knust::protocol::knxip::ConnectionRequestInfo>(|b| {
        knust::protocol::knxip::ConnectionRequestInfo::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::ConnectRequest>(|b| {
        knust::protocol::knxip::ConnectRequest::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::ConnectResponse>(|b| {
        knust::protocol::knxip::ConnectResponse::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::KnxIpFrame>(|b| {
        knust::protocol::knxip::KnxIpFrame::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::SessionRequest>(|b| {
        knust::protocol::knxip::SessionRequest::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::SessionResponse>(|b| {
        knust::protocol::knxip::SessionResponse::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::SessionAuthenticate>(|b| {
        knust::protocol::knxip::SessionAuthenticate::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::SessionStatus>(|b| {
        knust::protocol::knxip::SessionStatus::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::TimerNotify>(|b| {
        knust::protocol::knxip::TimerNotify::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::ConnectionstateRequest>(|b| {
        knust::protocol::knxip::ConnectionstateRequest::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::ConnectionstateResponse>(|b| {
        knust::protocol::knxip::ConnectionstateResponse::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::DisconnectRequest>(|b| {
        knust::protocol::knxip::DisconnectRequest::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::DisconnectResponse>(|b| {
        knust::protocol::knxip::DisconnectResponse::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::TunnellingRequest>(|b| {
        knust::protocol::knxip::TunnellingRequest::parse(b).is_ok()
    });
    check::<knust::protocol::knxip::TunnellingAck>(|b| {
        knust::protocol::knxip::TunnellingAck::parse(b).is_ok()
    });
}

#[test]
fn cemi_frames_try_from_matches_parse() {
    check::<knust::protocol::cemi::CemiFrame>(|b| {
        knust::protocol::cemi::CemiFrame::parse(b).is_ok()
    });
    check::<knust::protocol::cemi::CemiPropertyInfo>(|b| {
        knust::protocol::cemi::CemiPropertyInfo::decode(b).is_ok()
    });
    check::<knust::protocol::cemi::CemiPropertyReadRequest>(|b| {
        knust::protocol::cemi::CemiPropertyReadRequest::decode(b).is_ok()
    });
    check::<knust::protocol::cemi::CemiPropertyReadResponse>(|b| {
        knust::protocol::cemi::CemiPropertyReadResponse::decode(b).is_ok()
    });
    check::<knust::protocol::cemi::CemiPropertyWriteRequest>(|b| {
        knust::protocol::cemi::CemiPropertyWriteRequest::decode(b).is_ok()
    });
    check::<knust::protocol::cemi::CemiPropertyWriteResponse>(|b| {
        knust::protocol::cemi::CemiPropertyWriteResponse::decode(b).is_ok()
    });
    check::<knust::protocol::cemi::CemiPropertyInfoIndication>(|b| {
        knust::protocol::cemi::CemiPropertyInfoIndication::parse(b).is_ok()
    });
}

//! KNX standardized interface-object metadata.

/// Property Data Type values from KNX Standardized Identifier Tables.
///
/// `Generic01` through `Generic20` describe fixed-size elements of 1 through
/// 20 octets, respectively. Conversion from an unrecognized identifier with
/// [`TryFrom<u8>`] returns the original identifier as the error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
#[non_exhaustive]
pub enum PropertyDataType {
    /// Wire identifier `0x00`.
    Control = 0x00,
    /// Wire identifier `0x01`.
    Char = 0x01,
    /// Wire identifier `0x02`.
    UnsignedChar = 0x02,
    /// Wire identifier `0x03`.
    Int = 0x03,
    /// Wire identifier `0x04`.
    UnsignedInt = 0x04,
    /// Wire identifier `0x05`.
    KnxFloat = 0x05,
    /// Wire identifier `0x06`.
    Date = 0x06,
    /// Wire identifier `0x07`.
    Time = 0x07,
    /// Wire identifier `0x08`.
    Long = 0x08,
    /// Wire identifier `0x09`.
    UnsignedLong = 0x09,
    /// Wire identifier `0x0a`.
    Float = 0x0a,
    /// Wire identifier `0x0b`.
    Double = 0x0b,
    /// Wire identifier `0x0c`.
    CharBlock = 0x0c,
    /// Wire identifier `0x0d`.
    PollGroupSettings = 0x0d,
    /// Wire identifier `0x0e`.
    ShortCharBlock = 0x0e,
    /// Wire identifier `0x0f`.
    DateTime = 0x0f,
    /// Wire identifier `0x10`.
    VariableLength = 0x10,
    /// Fixed-size 1-octet element; wire identifier `0x11`.
    Generic01 = 0x11,
    /// Fixed-size 2-octet element; wire identifier `0x12`.
    Generic02 = 0x12,
    /// Fixed-size 3-octet element; wire identifier `0x13`.
    Generic03 = 0x13,
    /// Fixed-size 4-octet element; wire identifier `0x14`.
    Generic04 = 0x14,
    /// Fixed-size 5-octet element; wire identifier `0x15`.
    Generic05 = 0x15,
    /// Fixed-size 6-octet element; wire identifier `0x16`.
    Generic06 = 0x16,
    /// Fixed-size 7-octet element; wire identifier `0x17`.
    Generic07 = 0x17,
    /// Fixed-size 8-octet element; wire identifier `0x18`.
    Generic08 = 0x18,
    /// Fixed-size 9-octet element; wire identifier `0x19`.
    Generic09 = 0x19,
    /// Fixed-size 10-octet element; wire identifier `0x1a`.
    Generic10 = 0x1a,
    /// Fixed-size 11-octet element; wire identifier `0x1b`.
    Generic11 = 0x1b,
    /// Fixed-size 12-octet element; wire identifier `0x1c`.
    Generic12 = 0x1c,
    /// Fixed-size 13-octet element; wire identifier `0x1d`.
    Generic13 = 0x1d,
    /// Fixed-size 14-octet element; wire identifier `0x1e`.
    Generic14 = 0x1e,
    /// Fixed-size 15-octet element; wire identifier `0x1f`.
    Generic15 = 0x1f,
    /// Fixed-size 16-octet element; wire identifier `0x20`.
    Generic16 = 0x20,
    /// Fixed-size 17-octet element; wire identifier `0x21`.
    Generic17 = 0x21,
    /// Fixed-size 18-octet element; wire identifier `0x22`.
    Generic18 = 0x22,
    /// Fixed-size 19-octet element; wire identifier `0x23`.
    Generic19 = 0x23,
    /// Fixed-size 20-octet element; wire identifier `0x24`.
    Generic20 = 0x24,
    /// Wire identifier `0x25`.
    Reference = 0x25,
    /// Wire identifier `0x2f`.
    Utf8 = 0x2f,
    /// Wire identifier `0x30`.
    Version = 0x30,
    /// Wire identifier `0x31`.
    AlarmInfo = 0x31,
    /// Wire identifier `0x32`.
    BinaryInformation = 0x32,
    /// Wire identifier `0x33`.
    Bitset8 = 0x33,
    /// Wire identifier `0x34`.
    Bitset16 = 0x34,
    /// Wire identifier `0x35`.
    Enum8 = 0x35,
    /// Wire identifier `0x36`.
    Scaling = 0x36,
    /// Wire identifier `0x3c`.
    NeVariableLength = 0x3c,
    /// Wire identifier `0x3d`.
    NeFixedLength = 0x3d,
    /// Wire identifier `0x3e`.
    Function = 0x3e,
    /// Wire identifier `0x3f`.
    Escape = 0x3f,
}

impl PropertyDataType {
    /// Fixed octets per property element, or `None` when the PDT does not fix it.
    #[must_use]
    pub const fn size(self) -> Option<usize> {
        match self {
            Self::Char
            | Self::UnsignedChar
            | Self::BinaryInformation
            | Self::Bitset8
            | Self::Enum8
            | Self::Scaling
            | Self::Generic01 => Some(1),

            Self::Int
            | Self::UnsignedInt
            | Self::KnxFloat
            | Self::Version
            | Self::Bitset16
            | Self::Generic02 => Some(2),
            Self::Date | Self::Time | Self::PollGroupSettings | Self::Generic03 => Some(3),
            Self::Long | Self::UnsignedLong | Self::Float | Self::Generic04 => Some(4),
            Self::Double | Self::DateTime | Self::Generic08 => Some(8),
            Self::AlarmInfo | Self::Generic06 => Some(6),
            Self::CharBlock | Self::Generic10 => Some(10),
            Self::ShortCharBlock | Self::Generic05 => Some(5),
            Self::Generic07 => Some(7),
            Self::Generic09 => Some(9),
            Self::Generic11 => Some(11),
            Self::Generic12 => Some(12),
            Self::Generic13 => Some(13),
            Self::Generic14 => Some(14),
            Self::Generic15 => Some(15),
            Self::Generic16 => Some(16),
            Self::Generic17 => Some(17),
            Self::Generic18 => Some(18),
            Self::Generic19 => Some(19),
            Self::Generic20 => Some(20),
            Self::Control
            | Self::VariableLength
            | Self::Reference
            | Self::Utf8
            | Self::NeVariableLength
            | Self::NeFixedLength
            | Self::Function
            | Self::Escape => None,
        }
    }
}

impl TryFrom<u8> for PropertyDataType {
    type Error = u8;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Ok(match value {
            0x00 => Self::Control,
            0x01 => Self::Char,
            0x02 => Self::UnsignedChar,
            0x03 => Self::Int,
            0x04 => Self::UnsignedInt,
            0x05 => Self::KnxFloat,
            0x06 => Self::Date,
            0x07 => Self::Time,
            0x08 => Self::Long,
            0x09 => Self::UnsignedLong,
            0x0a => Self::Float,
            0x0b => Self::Double,
            0x0c => Self::CharBlock,
            0x0d => Self::PollGroupSettings,
            0x0e => Self::ShortCharBlock,
            0x0f => Self::DateTime,
            0x10 => Self::VariableLength,
            0x11 => Self::Generic01,
            0x12 => Self::Generic02,
            0x13 => Self::Generic03,
            0x14 => Self::Generic04,
            0x15 => Self::Generic05,
            0x16 => Self::Generic06,
            0x17 => Self::Generic07,
            0x18 => Self::Generic08,
            0x19 => Self::Generic09,
            0x1a => Self::Generic10,
            0x1b => Self::Generic11,
            0x1c => Self::Generic12,
            0x1d => Self::Generic13,
            0x1e => Self::Generic14,
            0x1f => Self::Generic15,
            0x20 => Self::Generic16,
            0x21 => Self::Generic17,
            0x22 => Self::Generic18,
            0x23 => Self::Generic19,
            0x24 => Self::Generic20,
            0x25 => Self::Reference,
            0x2f => Self::Utf8,
            0x30 => Self::Version,
            0x31 => Self::AlarmInfo,
            0x32 => Self::BinaryInformation,
            0x33 => Self::Bitset8,
            0x34 => Self::Bitset16,
            0x35 => Self::Enum8,
            0x36 => Self::Scaling,
            0x3c => Self::NeVariableLength,
            0x3d => Self::NeFixedLength,
            0x3e => Self::Function,
            0x3f => Self::Escape,
            _ => return Err(value),
        })
    }
}

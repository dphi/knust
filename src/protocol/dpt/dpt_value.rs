//! Datapoint value traits and typed wrappers.

use super::{DptMetadata, DptType};
use crate::error::{ProtocolError, Result};
use std::ops::RangeInclusive;

/// Creates a DPT alias that delegates to an existing datapoint value type.
///
/// Append `checked` after the metadata arguments when the conversion must
/// validate values or the base type's [`DptInnerType::try_new`] can reject
/// inputs. The generated constructor and conversion then return errors;
/// without `checked`, the constructor and `From` must be infallible.
#[macro_export]
macro_rules! dpt_alias {
    (
        $name:ident, $main:literal, $sub:literal, $base:ty,
        $value_type:literal, $unit:expr, $ha_class:expr $(, $checked:ident)?
    ) => {
        #[doc = concat!("KNX datapoint ", stringify!($main), ".", stringify!($sub),
            " (", $value_type, "), represented by `", stringify!($base), "`.")]
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name($base);

        impl $name {
            $crate::dpt_alias!(@constructor $base $(, $checked)?);

            /// Tries to create a value from the underlying representation.
            ///
            /// # Errors
            /// Returns an error if the value is outside the underlying datapoint type's range.
            pub fn try_new(
                value: <$base as $crate::protocol::dpt::DptInnerType>::InnerType,
            ) -> $crate::error::Result<Self> {
                let value = <$base as $crate::protocol::dpt::DptInnerType>::try_new(value)?;
                $crate::protocol::dpt::DptValue::validate(&value)?;
                Ok(Self(value))
            }

            /// Return the underlying value, cloning it when necessary.
            #[must_use]
            pub fn value(&self) -> <$base as $crate::protocol::dpt::DptInnerType>::InnerType {
                self.0.clone().into_inner()
            }
        }

        $crate::dpt_alias!(@conversion $name, $base $(, $checked)?);

        impl $crate::protocol::dpt::WriteValue<$name>
            for <$base as $crate::protocol::dpt::DptInnerType>::InnerType
        {
            fn resolve(self, _dpt: $crate::protocol::dpt::DptType) -> $crate::error::Result<$name> {
                $name::try_new(self)
            }
        }

        impl $crate::protocol::dpt::DptValue for $name {
            const DPT_NUMBER: &'static str = concat!(stringify!($main), ".", stringify!($sub));
            const VALUE_TYPE: &'static str = $value_type;
            const UNIT: Option<&'static str> = $unit;
            const HA_DEVICE_CLASS: Option<&'static str> = $ha_class;
            const BYTE_LENGTH: usize = <$base>::BYTE_LENGTH;

            fn from_bytes(bytes: &[u8]) -> $crate::error::Result<Self> {
                let base_value = <$base>::from_bytes(bytes)?;
                Ok(Self(base_value))
            }

            fn as_bytes(&self) -> &[u8] {
                self.0.as_bytes()
            }

            fn validate(&self) -> $crate::error::Result<()> {
                self.0.validate()
            }

            fn value_range() -> ::core::ops::RangeInclusive<f64> {
                <$base>::value_range()
            }
        }
    };
    (@constructor $base:ty) => {
        /// Creates a value from the underlying representation without validating it for writing.
        /// Use [`Self::try_new`] when validation is required.
        ///
        /// # Panics
        /// Panics if the base type violates this alias's infallible-conversion contract.
        #[must_use]
        pub fn new(value: <$base as $crate::protocol::dpt::DptInnerType>::InnerType) -> Self {
            Self(<$base as $crate::protocol::dpt::DptInnerType>::try_new(value)
                .expect("infallible DPT alias base must accept every input"))
        }
    };
    (@constructor $base:ty, checked) => {};
    (@conversion $name:ident, $base:ty) => {
        impl From<<$base as $crate::protocol::dpt::DptInnerType>::InnerType> for $name {
            fn from(value: <$base as $crate::protocol::dpt::DptInnerType>::InnerType) -> Self {
                Self::new(value)
            }
        }
    };
    (@conversion $name:ident, $base:ty, checked) => {
        impl ::core::convert::TryFrom<
            <$base as $crate::protocol::dpt::DptInnerType>::InnerType,
        > for $name {
            type Error = $crate::error::KnxError;

            fn try_from(
                value: <$base as $crate::protocol::dpt::DptInnerType>::InnerType,
            ) -> $crate::error::Result<Self> {
                Self::try_new(value)
            }
        }
    };
}

/// Converts between a datapoint value and its underlying representation.
pub trait DptInnerType {
    /// Type of the underlying value.
    type InnerType;

    /// Constructs a datapoint value from its underlying representation.
    ///
    /// # Errors
    /// Returns an error when the representation cannot be constructed. Call
    /// [`DptValue::validate`] separately when the implementation permits raw
    /// values that are not valid for writing.
    fn try_new(value: Self::InnerType) -> Result<Self>
    where
        Self: Sized;

    /// Returns the underlying value.
    #[must_use]
    fn into_inner(self) -> Self::InnerType;
}

/// A KNX datapoint value with access to its encoded bytes.
pub trait DptValue: Sized + Send + Sync + std::fmt::Debug + Clone + PartialEq + 'static {
    /// DPT number as const generic identifier
    const DPT_NUMBER: &'static str;
    /// Value type identifier for API compatibility
    const VALUE_TYPE: &'static str;
    /// Unit of measurement (if applicable)
    const UNIT: Option<&'static str> = None;
    /// Home Assistant device class mapping (if applicable)
    const HA_DEVICE_CLASS: Option<&'static str> = None;
    /// Byte length of encoded value as const generic
    const BYTE_LENGTH: usize;

    /// Construct a value from encoded bytes.
    ///
    /// Implementations may accept wire values outside the range allowed for
    /// writing. Call [`Self::validate`] when that distinction matters.
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] for an invalid payload length or a
    /// value that the implementation cannot decode.
    fn from_bytes(bytes: &[u8]) -> Result<Self>;

    /// Borrow the encoded representation held by this value.
    #[must_use]
    fn as_bytes(&self) -> &[u8];

    /// Validate value range and constraints
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`]
    /// if the value violates this DPT's range or format constraints.
    fn validate(&self) -> Result<()>;

    /// Get the inclusive numeric value range for this DPT.
    ///
    /// Structured and other non-numeric datapoints may return `0.0..=0.0`
    /// as a placeholder rather than a meaningful range.
    #[must_use]
    fn value_range() -> RangeInclusive<f64>;

    /// Decode a value using [`Self::from_bytes`] by default.
    ///
    /// # Errors
    ///
    /// By default, returns the same errors as [`Self::from_bytes`]; an
    /// overriding implementation may reject additional values.
    fn decode(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes(bytes)
    }

    /// Return an owned copy of the encoded representation.
    ///
    /// # Errors
    ///
    /// Infallible for the default implementation; overriding implementations
    /// may return [`ProtocolError::DptError`].
    fn encode(&self) -> Result<Vec<u8>> {
        Ok(self.as_bytes().to_vec())
    }

    /// The runtime [`DptType`] for [`Self::DPT_NUMBER`].
    ///
    /// # Errors
    ///
    /// Returns [`ProtocolError::DptError`] if no runtime `DptType` is
    /// registered for [`Self::DPT_NUMBER`].
    fn dpt_type() -> Result<DptType> {
        Self::DPT_NUMBER.parse().map_err(|_| {
            ProtocolError::DptError {
                dpt_type: Self::DPT_NUMBER.to_string(),
                details: "no runtime DptType registered for this DPT number".to_string(),
            }
            .into()
        })
    }

    /// Get DPT metadata for runtime introspection
    #[must_use]
    fn metadata() -> DptMetadata {
        DptMetadata {
            dpt_number: Self::DPT_NUMBER,
            value_type: Self::VALUE_TYPE,
            unit: Self::UNIT,
            ha_device_class: Self::HA_DEVICE_CLASS,
            byte_length: Self::BYTE_LENGTH,
        }
    }
}

/// Something that can resolve into a concrete `T: DptValue` — either `T`
/// itself (or, for DPTs generated by [`crate::dpt_alias`], its
/// plain inner value), or a human string parsed against `T`'s own DPT
/// number at runtime. This is what lets a single `write` call accept
/// `DPTSwitch::new(true)`, `true`, or `"on"` without losing the
/// compile-time guarantee that the *shape* of value matches the bound DPT.
/// Values can still fail runtime validation for their specific DPT.
pub trait WriteValue<T: DptValue> {
    /// Resolve this input to a datapoint value.
    ///
    /// A successful conversion does not guarantee validity for writing. Call
    /// [`DptValue::validate`] on the result before sending it.
    ///
    /// # Errors
    ///
    /// Returns an error if this input cannot be converted to `T` for `dpt`.
    fn resolve(self, dpt: DptType) -> Result<T>;
}

impl<T: DptValue> WriteValue<T> for T {
    fn resolve(self, _dpt: DptType) -> Result<T> {
        Ok(self)
    }
}

impl<T: DptValue> WriteValue<T> for &str {
    fn resolve(self, dpt: DptType) -> Result<T> {
        let bytes = dpt.parse(self)?;
        T::decode(&bytes)
    }
}

/// A DPT value validated at construction.
#[derive(Debug, Clone, PartialEq)]
pub struct Dpt<T: DptValue> {
    value: T,
}

impl<T: DptValue> Dpt<T> {
    /// Create new DPT value with validation
    ///
    /// # Errors
    ///
    /// Returns an error if `value.validate()` fails.
    pub fn try_new(value: T) -> Result<Self> {
        value.validate()?;
        Ok(Self { value })
    }

    /// Get the inner value
    #[must_use]
    pub fn value(&self) -> &T {
        &self.value
    }

    /// Return an owned copy of the value's encoded bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.value.as_bytes().to_vec()
    }

    /// Get byte slice - true zero-copy
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.value.as_bytes()
    }

    /// Decode from bytes
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`DptValue::decode`] and [`Self::try_new`].
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let value = T::decode(bytes)?;
        Self::try_new(value)
    }
}

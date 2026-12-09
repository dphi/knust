//! Tests for the modern DPT system

use crate::protocol::dpt::{
    ActiveEnergy, ActiveEnergy8Byte, BinaryControl, BinaryControlValue, BlindsDirection, ColorRGB,
    ColorRGBW, ColorRGBWValidity, ColorXYY, ColorXYYValidity, ControlBit, ControlDimming, DPTBool,
    DPTInvertControl, DPTPercentV16, DPTRotationAngle, DPTStepControl, DPTSwitch, DPTSwitchControl,
    DPTTemperature, DPTValue2Count, Date, DateTime, DateTimeFlags, DateTimeParts, DimmingDirection,
    Dpt, DptPayload, DptType, DptValue, Scaling, SceneCommand, SceneControl, SceneNumber,
    StringAscii, StringLatin1, Switch, TariffActiveEnergy, TariffEnergyValidity, Temperature,
    TimeOfDay, Value4ByteUnsigned,
};

mod basic;
mod color;
mod hvac;
mod numeric;
mod runtime;
mod scene;
mod string;
mod time;

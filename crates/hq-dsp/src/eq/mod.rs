//! Ten band graphic equalizer. Coefficients are designed outside the audio
//! callback ([`EqCoefficients`]) and applied inside it ([`Equalizer`]).

mod design;
mod processor;

pub use design::EqCoefficients;
pub use processor::Equalizer;

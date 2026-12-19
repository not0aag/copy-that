//! Decoders and encoders for the data-over-sound modes used on amateur and
//! maritime radio.
//!
//! Every mode in this crate has an encoder as well as a decoder. The encoders
//! exist so the decoders can be tested against signals whose content is known
//! exactly: encode a message, add measured noise and drift, decode, count the
//! errors.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod channel;
pub mod dsp;
pub mod io;
pub mod measure;
pub mod modes;
pub mod picture;

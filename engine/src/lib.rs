//! Portable parts of Flash. The desktop lives behind `runtime::Host`.
pub mod assets;
pub mod control;
pub mod proposals;
pub mod script;
pub mod sessions;
pub mod sounds;
pub mod speech;
pub type Result<T> = std::result::Result<T, String>;
#[cfg(feature = "native")]
pub mod brain;
#[cfg(feature = "native")]
pub mod runtime;
#[cfg(feature = "native")]
pub mod trace;
#[cfg(feature = "native")]
pub mod voice;

#[cfg(feature = "native")]
mod pipe;

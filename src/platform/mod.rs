//! Everything that talks to the operating system. `other` exists so the UI can be built and
//! looked at away from Windows.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;
#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;

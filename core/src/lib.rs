//! The engine of RivFTPUltra. It knows nothing about windows: the desktop app and the
//! development bridge both talk to it through [`api::App::call`] and an event callback.

pub mod api;
pub mod bundle;
pub mod console;
pub mod error;
pub mod filezilla;
pub mod ftp;
pub mod insight;
pub mod listing;
pub mod local;
pub mod model;
pub mod names;
pub mod nearby;
pub mod photos;
pub mod remote;
pub mod reveal;
pub mod scp;
pub mod session;
pub mod sfo;
mod sftp;
pub mod share;
pub mod sshconfig;
pub mod store;
pub mod time;
pub mod tls;
pub mod tools;
pub mod transfers;
pub mod trash_bin;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod watch;

pub use api::App;
pub use error::{Error, Result};

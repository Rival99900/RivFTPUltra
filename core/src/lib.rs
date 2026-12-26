//! The engine of RivFTPUltra. It knows nothing about windows: the desktop app and the
//! development bridge both talk to it through [`api::App::call`] and an event callback.

pub mod api;
pub mod error;
pub mod filezilla;
pub mod ftp;
pub mod listing;
pub mod local;
pub mod model;
pub mod names;
pub mod remote;
pub mod reveal;
pub mod session;
pub mod sftp;
pub mod store;
pub mod time;
pub mod tls;
pub mod tools;
pub mod transfers;

pub use api::App;
pub use error::{Error, Result};

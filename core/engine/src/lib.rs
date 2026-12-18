//! Portable Pustaka core.
//!
//! - [`backend::PdfBackend`] is the swappable PDF engine boundary.
//! - [`engine::PustakaEngine`] implements the [`pustaka_contract::DocumentEngine`]
//!   contract on top of a backend.
//! - [`session::ReaderSession`] owns pure reader/navigation state.
//!
//! This crate intentionally has no UI or OS dependencies so it can later be
//! exposed through C FFI (mobile) and WASM (web).

pub mod backend;
pub mod engine;
pub mod pdfium_backend;
pub mod session;

pub use backend::{DemoBackend, PdfBackend};
pub use engine::PustakaEngine;
pub use pdfium_backend::PdfiumBackend;
pub use session::ReaderSession;

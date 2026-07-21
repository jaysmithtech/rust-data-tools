//! Shared building blocks for the rust-tools workspace: error types,
//! data type inference, and terminal table rendering.

pub mod display;
pub mod dtype;
pub mod error;

pub use dtype::DType;
pub use error::{Result, ToolError};

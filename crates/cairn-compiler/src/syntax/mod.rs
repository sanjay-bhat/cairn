//! Source text to syntax tree.

pub mod ast;
pub mod format;
pub mod lexer;
pub mod outline;
pub mod parser;
pub mod walk;

pub use parser::{parse_file, MAX_SOURCE_BYTES};

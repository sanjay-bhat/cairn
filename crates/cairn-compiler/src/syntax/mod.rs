//! Source text to syntax tree.

pub mod ast;
pub mod emoji;
pub mod format;
pub mod lexer;
pub mod outline;
pub mod parser;
pub mod walk;

pub use parser::{larger_than, parse_file, parse_file_at, parse_file_with, MAX_SOURCE_BYTES};

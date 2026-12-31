#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod engine;
#[cfg(target_family = "wasm")]
mod page;

pub use engine::{Engine, Question, Reply};

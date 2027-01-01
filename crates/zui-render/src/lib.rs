//! Portable drawing, input, window and presentation contracts.
#![no_std]
extern crate alloc;

mod contract;
pub mod input;
pub mod paint;
pub mod platform;
pub mod renderer;
mod target;
pub mod types;

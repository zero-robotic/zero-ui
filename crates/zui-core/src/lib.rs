//! Widget contracts, persistent trees and optional reactive state.
#![cfg_attr(not(feature = "state"), no_std)]
extern crate alloc;

pub mod api;
#[cfg(feature = "state")]
pub mod state;
pub mod tree;

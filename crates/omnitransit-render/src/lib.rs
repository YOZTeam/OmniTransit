//! Renderer built on wgpu.

pub mod city;
mod renderer;
pub mod scene;
pub mod test_scene;

pub use renderer::{FOV_Y, Quality, Renderer};

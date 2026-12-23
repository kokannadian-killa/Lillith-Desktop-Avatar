//! physics-lab: standalone harness for Lillith's jiggle physics.
//! See README.md. No dependency on /workspace/lillith/repo.
pub mod analysis;
pub mod config;
pub mod driver;
pub mod spring;

pub use config::PhysicsConfig;
pub use driver::{Frame, Motion, PhysicsDriver};

/// The bundled config (physics.toml next to Cargo.toml).
pub fn bundled_config() -> PhysicsConfig {
    PhysicsConfig::from_toml_str(include_str!("../physics.toml")).expect("bundled physics.toml is valid")
}

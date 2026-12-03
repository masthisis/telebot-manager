//! The bot module layer: update context, enum-dispatch registry, subscriber sync.

pub mod broadcast;
pub mod context;
pub mod intake;
pub mod modules;
pub mod polling;
pub mod registry;
pub mod subscribers;

pub use context::UpdateContext;
pub use registry::Module;

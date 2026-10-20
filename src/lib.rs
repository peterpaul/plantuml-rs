//! Native PlantUML compilation with replaceable adapters and ownership-based stages.
pub mod application;
pub mod domain;
pub use application::{options::*, pipeline::*, ports::*};
pub use domain::{diagnostic::*, source::*};
pub mod adapters;
pub mod frontend;
pub use domain::model::*;
pub mod layout;
pub use domain::scene::*;
pub use layout::text::BundledFont;

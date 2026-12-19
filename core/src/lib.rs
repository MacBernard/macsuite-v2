//! macsuite-core: the database, billing, desk (bookings) and smart-key logic
//! of MacSuite v2, with no Tauri dependency, so it compiles and is testable
//! anywhere (Benedict's standard, Dec 15 2026). The Tauri command wrappers
//! that call into these modules live in src-tauri/src/.

pub mod accounting;
pub mod backups;
pub mod discipline;
pub mod billing;
pub mod db;
pub mod desk;
pub mod feed;
pub mod lan;
pub mod locks;
pub mod pos;
pub mod reports;
pub mod statistics;
pub mod sync;

pub use db::*;

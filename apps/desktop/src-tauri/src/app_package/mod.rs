//! EntropIA App packages (`.entropia.zip`): validation and import.
//!
//! The contract is the app's `spec/package-v1.md`: a BagIt bag in a zip with
//! a JSON manifest. Everything here is shared by Lite and Pro. Validation
//! reads the whole package before anything is written; the error codes and
//! their scope (package or item) are the contract's.

mod adts;
mod central;
pub mod commands;
pub(crate) mod consent;
mod digest;
mod import;
mod jpeg;
mod schema;
mod validate;

#[cfg(test)]
use validate::{validate, ItemReport, ItemStatus, Limits, Report};

#[cfg(test)]
mod consent_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod tests;

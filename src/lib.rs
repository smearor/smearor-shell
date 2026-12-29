//! `smearor-shell` - the `io.smearor.*` contract host for backend-path
//! apps.
//!
//! [`ContractHost`] collects the four contract backends and
//! [`ContractHost::install`] performs the registration dance every
//! app duplicated: apply the `IO_SMEAROR_*` environment overrides the
//! process manager injects at spawn, register each service on the
//! application's D-Bus connection and return the [`ContractServices`]
//! keep-alive bundle. [`ContractServices::poll`] drives the
//! signal-free backends' periodic diff once per frame/tick.

mod contract_host;
mod contract_services;

pub use contract_host::ContractHost;
pub use contract_services::ContractServices;

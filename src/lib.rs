//! `smearor-shell` - the `io.smearor.*` contract host for smearor apps.
//!
//! Two integration paths share one registration dance:
//!
//! - **Backend path** ([`ContractHost`]): collect GObject-free backend
//!   trait objects with the `with_*` setters; [`ContractHost::install`]
//!   applies the `IO_SMEAROR_*` environment overrides the process
//!   manager injects at spawn, registers each service on the
//!   application's D-Bus connection and returns the
//!   [`ContractServices`] keep-alive bundle.
//!   [`ContractServices::poll`] drives the signal-free backends'
//!   periodic diff once per frame/tick.
//! - **Widget path** ([`SmearorShell`], feature `adwaita`): one call
//!   wraps an `adw::ApplicationWindow`'s content in the
//!   `RotationWidget → SmearorTranslucency → SmearorPopoverLayer →
//!   SmearorOverlay` stack, installs the theme/presentation controls,
//!   registers all four services on the controls' own backend impls
//!   and mirrors rotation into dialogs and GTK-internal toplevels.

mod contract_host;
mod contract_services;
#[cfg(feature = "adwaita")]
mod shell;

pub use contract_host::ContractHost;
pub use contract_services::ContractServices;
#[cfg(feature = "adwaita")]
pub use shell::SmearorShell;

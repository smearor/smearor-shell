use crate::ContractHost;
use smearor_presentation_dbus::PresentationService;
use smearor_rotation_dbus::RotationService;
use smearor_theme_dbus::StyleService;
use smearor_translucency_dbus::SurfaceService;

/// The installed contract bundle: keeps the registered `io.smearor.*`
/// services on the bus (dropping unregisters them) and carries the
/// backends for [`Self::poll`].
///
/// `poll` is the change feed for signal-free backends: the app's
/// frame/tick loop calls it once per tick; each armed backend re-reads
/// its source, diffs and fires the armed `watch` callback on a moved
/// value. Backends with a real change signal no-op through the trait
/// default - `poll` stays a cheap unconditional call.
#[derive(Debug)]
pub struct ContractServices {
    /// The armed backends - `poll` drives their periodic diff.
    pub(crate) host: ContractHost,
    /// Keep-alive guard for the `io.smearor.Rotation1` registration.
    pub(crate) _rotation_service: Option<RotationService>,
    /// Keep-alive guard for the `io.smearor.Surface1` registration.
    pub(crate) _surface_service: Option<SurfaceService>,
    /// Keep-alive guard for the `io.smearor.Style1` registration.
    pub(crate) _style_service: Option<StyleService>,
    /// Keep-alive guard for the `io.smearor.Presentation1`
    /// registration.
    pub(crate) _presentation_service: Option<PresentationService>,
}

impl ContractServices {
    /// Per-tick diff of every armed backend - fires the armed watch
    /// callbacks on moved values.
    pub fn poll(&self) {
        if let Some(backend) = &self.host.rotation {
            backend.poll();
        }
        if let Some(backend) = &self.host.surface {
            backend.poll();
        }
        if let Some(backend) = &self.host.style {
            backend.poll();
        }
        if let Some(backend) = &self.host.presentation {
            backend.poll();
        }
    }
}

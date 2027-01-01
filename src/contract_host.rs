use crate::ContractServices;
use gtk4::gio::DBusConnection;
use smearor_commons_contract::InstanceSegment;
use smearor_presentation::PresentationBackend;
use smearor_presentation_dbus::EnvironmentOverrides as PresentationEnvironmentOverrides;
use smearor_presentation_dbus::PresentationService;
use smearor_presentation_dbus::names::OBJECT_PATH as PRESENTATION_OBJECT_PATH;
use smearor_rotation_dbus::EnvironmentOverrides as RotationEnvironmentOverrides;
use smearor_rotation_dbus::OBJECT_PATH as ROTATION_OBJECT_PATH;
use smearor_rotation_dbus::RotationService;
use smearor_theme::StyleBackend;
use smearor_theme_dbus::EnvironmentOverrides as StyleEnvironmentOverrides;
use smearor_theme_dbus::OBJECT_PATH as STYLE_OBJECT_PATH;
use smearor_theme_dbus::StyleService;
use smearor_translucency::SurfaceBackend;
use smearor_translucency_dbus::EnvironmentOverrides as SurfaceEnvironmentOverrides;
use smearor_translucency_dbus::OBJECT_PATH as SURFACE_OBJECT_PATH;
use smearor_translucency_dbus::SurfaceService;
use smearor_wrot_rotation::RotationBackend;
use std::rc::Rc;
use tracing::warn;

/// The contract backend bundle: one `io.smearor.*` interface each.
///
/// [`Self::install`] applies the spawn-time `IO_SMEAROR_*`
/// environment overrides to every armed backend (desired state the
/// process manager recorded - including writes made while the child
/// was down - survives a restart this way) and registers each service
/// on `connection`. `None` skips the bus work entirely - test runs
/// and windowed runs under a plain `GApplication` still get the
/// overrides applied and the [`ContractServices`] keep-alive to poll.
///
/// Only the interfaces an app honestly serves are armed - an unset
/// backend registers nothing.
#[derive(Debug, Default)]
pub struct ContractHost {
    /// `io.smearor.Rotation1` backend, when armed.
    pub(crate) rotation: Option<Rc<dyn RotationBackend>>,
    /// `io.smearor.Surface1` backend, when armed.
    pub(crate) surface: Option<Rc<dyn SurfaceBackend>>,
    /// `io.smearor.Style1` backend, when armed.
    pub(crate) style: Option<Rc<dyn StyleBackend>>,
    /// `io.smearor.Presentation1` backend, when armed.
    pub(crate) presentation: Option<Rc<dyn PresentationBackend>>,
    /// Instance segment - `None` registers at the canonical
    /// `OBJECT_PATH`s (single-instance behavior), `Some` puts every
    /// armed interface under `<contract-path>/<segment>`.
    pub(crate) instance: Option<InstanceSegment>,
}

impl ContractHost {
    /// An empty host - arm interfaces with the `with_*` setters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Arms `io.smearor.Rotation1` with `backend` - the host wraps it
    /// in the `Rc` the services share, so callers pass the concrete
    /// backend directly.
    pub fn with_rotation(mut self, backend: impl RotationBackend + 'static) -> Self {
        self.rotation = Some(Rc::new(backend));
        self
    }

    /// Arms `io.smearor.Surface1` with `backend`.
    pub fn with_surface(mut self, backend: impl SurfaceBackend + 'static) -> Self {
        self.surface = Some(Rc::new(backend));
        self
    }

    /// Arms `io.smearor.Style1` with `backend`.
    pub fn with_style(mut self, backend: impl StyleBackend + 'static) -> Self {
        self.style = Some(Rc::new(backend));
        self
    }

    /// Arms `io.smearor.Presentation1` with `backend`.
    pub fn with_presentation(mut self, backend: impl PresentationBackend + 'static) -> Self {
        self.presentation = Some(Rc::new(backend));
        self
    }

    /// Binds every contract to an instance id: [`Self::register`]
    /// puts each armed interface under `<contract-path>/<segment>`
    /// instead of its canonical path (the id sanitizes via
    /// [`InstanceSegment`] - `"main-left"` registers at
    /// `/io/smearor/Surface/main_left`). Several `ContractHost`s with
    /// different ids coexist on the same `DBusConnection`. An id
    /// yielding no segment logs a warning and leaves the host
    /// canonical.
    pub fn with_instance(mut self, id: &str) -> Self {
        match InstanceSegment::from_id(id) {
            Ok(segment) => self.instance = Some(segment),
            Err(error) => warn!(%error, "contract host: ignoring instance id"),
        }
        self
    }

    /// Applies the `IO_SMEAROR_*` environment overrides to every
    /// armed backend - spawn-time desired state the process manager
    /// injected. Called by [`Self::install`]; calling it separately
    /// (with [`Self::register`]) lets an app interpose a step between
    /// overrides and registration - e.g. arming a `notify` funnel
    /// that must not see the spawn-time writes.
    pub fn apply_overrides(&self) {
        if let Some(backend) = &self.rotation {
            RotationEnvironmentOverrides::from_env().apply(&**backend);
        }
        if let Some(backend) = &self.surface {
            SurfaceEnvironmentOverrides::from_env().apply(&**backend);
        }
        if let Some(backend) = &self.style {
            StyleEnvironmentOverrides::from_env().apply(&**backend);
        }
        if let Some(backend) = &self.presentation {
            PresentationEnvironmentOverrides::from_env().apply(&**backend);
        }
    }

    /// The object path an interface registers at: the canonical
    /// `base` for an instance-free host, `base/<segment>` with an
    /// instance.
    fn object_path(&self, base: &str) -> String {
        match &self.instance {
            Some(segment) => segment.object_path(base),
            None => base.to_string(),
        }
    }

    /// Registers every armed backend's service on `connection`
    /// (`None` registers nothing). Returns the [`ContractServices`]
    /// keep-alive bundle - drop it to unregister. Does not apply
    /// environment overrides; pair with [`Self::apply_overrides`]
    /// or use [`Self::install`].
    pub fn register(self, connection: Option<&DBusConnection>) -> ContractServices {
        ContractServices {
            _rotation_service: connection.and_then(|connection| {
                self.rotation
                    .as_ref()
                    .and_then(|backend| RotationService::register_backend_at(connection, &self.object_path(ROTATION_OBJECT_PATH), backend.clone()))
            }),
            _surface_service: connection.and_then(|connection| {
                self.surface
                    .as_ref()
                    .and_then(|backend| SurfaceService::register_backend_at(connection, &self.object_path(SURFACE_OBJECT_PATH), backend.clone()))
            }),
            _style_service: connection.and_then(|connection| {
                self.style
                    .as_ref()
                    .and_then(|backend| StyleService::register_backend_at(connection, &self.object_path(STYLE_OBJECT_PATH), backend.clone()))
            }),
            _presentation_service: connection.and_then(|connection| {
                self.presentation
                    .as_ref()
                    .and_then(|backend| PresentationService::register_backend_at(connection, &self.object_path(PRESENTATION_OBJECT_PATH), backend.clone()))
            }),
            host: self,
        }
    }

    /// Applies the `IO_SMEAROR_*` environment overrides to every
    /// armed backend and registers its service on `connection`
    /// (`None` registers nothing). Returns the [`ContractServices`]
    /// keep-alive bundle - drop it to unregister.
    pub fn install(self, connection: Option<&DBusConnection>) -> ContractServices {
        self.apply_overrides();
        self.register(connection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No instance keeps the canonical contract paths - identical to
    /// pre-instance behavior.
    #[test]
    fn instance_free_host_uses_the_canonical_paths() {
        let host = ContractHost::new();
        assert_eq!(host.object_path(SURFACE_OBJECT_PATH), "/io/smearor/Surface");
        assert_eq!(host.object_path(ROTATION_OBJECT_PATH), "/io/smearor/Rotation");
    }

    /// An instance puts every contract under `<base>/<segment>`.
    #[test]
    fn instance_host_composes_segment_paths() {
        let host = ContractHost::new().with_instance("north");
        assert_eq!(host.object_path(SURFACE_OBJECT_PATH), "/io/smearor/Surface/north");
        assert_eq!(host.object_path(STYLE_OBJECT_PATH), "/io/smearor/Style/north");
        assert_eq!(host.object_path(PRESENTATION_OBJECT_PATH), "/io/smearor/Presentation/north");
    }

    /// The id sanitizes through `InstanceSegment` - dashes and other
    /// non-segment characters become underscores.
    #[test]
    fn instance_id_sanitizes_through_instance_segment() {
        let host = ContractHost::new().with_instance("main-left");
        assert_eq!(host.object_path(SURFACE_OBJECT_PATH), "/io/smearor/Surface/main_left");
    }

    /// An id that yields no segment leaves the host canonical.
    #[test]
    fn empty_instance_id_keeps_canonical_paths() {
        let host = ContractHost::new().with_instance("");
        assert_eq!(host.object_path(SURFACE_OBJECT_PATH), "/io/smearor/Surface");
    }
}

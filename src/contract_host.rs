use crate::ContractServices;
use gtk4::gio::DBusConnection;
use smearor_presentation::PresentationBackend;
use smearor_presentation_dbus::EnvironmentOverrides as PresentationEnvironmentOverrides;
use smearor_presentation_dbus::PresentationService;
use smearor_rotation_dbus::EnvironmentOverrides as RotationEnvironmentOverrides;
use smearor_rotation_dbus::RotationService;
use smearor_theme::StyleBackend;
use smearor_theme_dbus::EnvironmentOverrides as StyleEnvironmentOverrides;
use smearor_theme_dbus::StyleService;
use smearor_translucency::SurfaceBackend;
use smearor_translucency_dbus::EnvironmentOverrides as SurfaceEnvironmentOverrides;
use smearor_translucency_dbus::SurfaceService;
use smearor_wrot_rotation::RotationBackend;
use std::rc::Rc;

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
                    .and_then(|backend| RotationService::register_backend(connection, backend.clone()))
            }),
            _surface_service: connection.and_then(|connection| {
                self.surface
                    .as_ref()
                    .and_then(|backend| SurfaceService::register_backend(connection, backend.clone()))
            }),
            _style_service: connection.and_then(|connection| {
                self.style
                    .as_ref()
                    .and_then(|backend| StyleService::register_backend(connection, backend.clone()))
            }),
            _presentation_service: connection.and_then(|connection| {
                self.presentation
                    .as_ref()
                    .and_then(|backend| PresentationService::register_backend(connection, backend.clone()))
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

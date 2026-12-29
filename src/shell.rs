//! The widget-path shell: wraps a plain `adw::ApplicationWindow`'s
//! content in the smearor widget stack and hosts all four
//! `io.smearor.*` services on the controls the stack provides.

use crate::ContractHost;
use crate::ContractServices;
use gtk4::glib;
use gtk4::glib::ControlFlow;
use gtk4::prelude::*;
use libadwaita::prelude::AdwApplicationWindowExt;
use libadwaita::prelude::AdwDialogExt;
use smearor_dialog::SmearorOverlay;
use smearor_presentation::SmearorPresentation;
use smearor_rotation_popover::SmearorPopoverLayer;
use smearor_theme::ThemeControl;
use smearor_translucency::SmearorTranslucency;
use smearor_wrot_rotation::RotationControlHandler;
use smearor_wrot_rotation::RotationWidget;
use smearor_wrot_rotation::SmearorRotation;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use tracing::warn;

/// The installed widget-path shell: owns the [`RotationWidget`]
/// stack the window content lives in plus the [`ThemeControl`] and
/// [`SmearorPresentation`] controls, and keeps the four
/// `io.smearor.*` registrations alive (dropping unregisters them).
///
/// [`Self::install`] composes the stack
/// `RotationWidget → SmearorTranslucency → SmearorPopoverLayer →
/// SmearorOverlay → content`, installs the theme and presentation
/// controls, applies the spawn-time `IO_SMEAROR_*` environment
/// overrides through the [`ContractHost`] and registers every
/// service on the application's D-Bus connection. GTK-internal
/// toplevels (color pickers, the in-process file chooser) are
/// discovered by polling `GtkWindow::list_toplevels` and get a
/// rotation-mirroring wrapper, so they turn with the window.
#[derive(Debug)]
pub struct SmearorShell {
    /// The rotation widget wrapping the window content.
    widget: RotationWidget,
    /// The translucency widget between rotation and popover layer.
    translucency: SmearorTranslucency,
    /// The theme control behind `io.smearor.Style1`.
    theme: ThemeControl,
    /// The presentation control behind `io.smearor.Presentation1`.
    presentation: SmearorPresentation,
    /// Keep-alive for the contract registrations.
    _services: ContractServices,
}

impl SmearorShell {
    /// Replaces the window's content with the widget stack and
    /// registers the smearor D-Bus interfaces when the application
    /// has a D-Bus connection. Call after the window was added to
    /// the application. `None` when the window has no content to
    /// wrap.
    pub fn install(window: &libadwaita::ApplicationWindow) -> Option<Self> {
        let content = window.content()?;
        window.set_content(None::<&gtk4::Widget>);

        let widget = RotationWidget::new(SmearorRotation::default())
            // The window keeps its allocated size (`measure` reports
            // the unrotated request) while `fill` stretches the child
            // to the exact size whose rotated bounding box covers it.
            .with_measure_rotated_bounds_enabled(false)
            .with_fill_enabled(true);
        // SmearorDialogs (e.g. the in-window color picker) cover this
        // area instead of opening separate toplevel windows that
        // would not rotate with it.
        let dialog_overlay = SmearorOverlay::new();
        dialog_overlay.set_child(Some(&content));
        // In-window popover surface above the rotated content:
        // children of SmearorPopover get painted here instead of
        // opening a popup surface that would not rotate.
        let popover_layer = SmearorPopoverLayer::new();
        popover_layer.set_content(Some(dialog_overlay.upcast_ref::<gtk4::Widget>()));
        // Translucency wraps the popover layer so `io.smearor.Surface1`'s
        // opacity covers content and popovers alike while a background
        // tint underlays everything.
        let translucency = SmearorTranslucency::new();
        translucency.set_child(Some(popover_layer.upcast_ref::<gtk4::Widget>()));
        widget.set_child(Some(&translucency));
        window.set_content(Some(&widget));

        let theme = ThemeControl::new();
        theme.install(&WidgetExt::display(window));
        let presentation = SmearorPresentation::new();
        presentation.install(window.upcast_ref::<gtk4::Window>());

        let services = ContractHost::new()
            .with_rotation(Rc::new(widget.clone()))
            .with_surface(Rc::new(translucency.clone()))
            .with_style(Rc::new(theme.clone()))
            .with_presentation(Rc::new(presentation.clone()))
            .install(window.application().and_then(|application| application.dbus_connection()).as_ref());

        Self::watch_toplevels(&widget);
        Some(Self {
            widget,
            translucency,
            theme,
            presentation,
            _services: services,
        })
    }

    /// The rotation widget wrapping the window content.
    pub fn widget(&self) -> &RotationWidget {
        &self.widget
    }

    /// The translucency widget between rotation and popover layer,
    /// driven by `io.smearor.Surface1`.
    pub fn translucency(&self) -> &SmearorTranslucency {
        &self.translucency
    }

    /// The theme control behind `io.smearor.Style1`.
    pub fn theme(&self) -> &ThemeControl {
        &self.theme
    }

    /// The presentation control behind `io.smearor.Presentation1`.
    pub fn presentation(&self) -> &SmearorPresentation {
        &self.presentation
    }

    /// Wraps a dialog's content in a [`RotationWidget`] mirroring the
    /// window's rotation. The window's widget stays the single source
    /// of truth: every `notify::rotation` - gesture drags, animations
    /// and D-Bus calls alike - is pushed to the dialog, so both rotate
    /// in sync. The dialog's own gestures are disabled. `None` when
    /// the dialog has no content to wrap.
    pub fn wrap_dialog(&self, dialog: &libadwaita::Dialog) -> Option<RotationWidget> {
        let Some(child) = dialog.child() else {
            warn!("smearor shell: dialog has no child to wrap");
            return None;
        };
        dialog.set_child(None::<&gtk4::Widget>);

        let widget = mirror_widget(&self.widget);
        let overlay = SmearorOverlay::new();
        overlay.set_child(Some(&child));
        widget.set_child(Some(overlay.upcast_ref::<gtk4::Widget>()));
        dialog.set_child(Some(&widget));

        if let Some(layout) = self.widget.layout_manager() {
            let main_widget = self.widget.clone();
            let dialog_widget = widget.downgrade();
            let handler_id = layout.connect_notify_local(Some("rotation"), move |_, _| {
                if let Some(dialog_widget) = dialog_widget.upgrade() {
                    dialog_widget.set_rotation(SmearorRotation::free(main_widget.rotation().to_degrees()));
                }
            });
            let handler_id = RefCell::new(Some(handler_id));
            dialog.connect_closed(move |_| {
                if let Some(handler_id) = handler_id.borrow_mut().take() {
                    layout.disconnect(handler_id);
                }
            });
        }
        Some(widget)
    }

    /// Wraps a plain `GtkWindow`'s child in a [`RotationWidget`]
    /// mirroring the window's rotation - the [`Self::wrap_dialog`]
    /// treatment for windows the app never gets a handle on, like
    /// GTK-internal dialogs (`GtkColorDialog`, the in-process file
    /// chooser fallback). `None` when the window has no child yet or
    /// its child is already rotated.
    pub fn wrap_window(&self, window: &gtk4::Window) -> Option<RotationWidget> {
        Self::wrap_window_child(&self.widget, window)
    }

    /// Polls `GtkWindow::list_toplevels()` so windows the app cannot
    /// reach statically - GTK-internal dialogs like `GtkColorDialog`'s
    /// color picker or the in-process file chooser fallback - still
    /// get a coupled [`RotationWidget`]. `GtkApplication::window-added`
    /// is not usable: GTK4 only reports windows added via
    /// `set_application`, which internal dialogs never do. Windows
    /// already listed at install time (the main window) are skipped.
    fn watch_toplevels(widget: &RotationWidget) {
        let main_widget = widget.clone();
        let seen: Rc<RefCell<Vec<glib::WeakRef<gtk4::Window>>>> = Rc::new(RefCell::new(
            gtk4::Window::list_toplevels()
                .into_iter()
                .filter_map(|toplevel| toplevel.downcast::<gtk4::Window>().ok())
                .map(|window| window.downgrade())
                .collect(),
        ));
        glib::timeout_add_local(Duration::from_millis(250), move || {
            if main_widget.parent().is_none() {
                return ControlFlow::Break;
            }
            let mut seen = seen.borrow_mut();
            for toplevel in gtk4::Window::list_toplevels() {
                let Ok(window) = toplevel.downcast::<gtk4::Window>() else {
                    continue;
                };
                if seen.iter().any(|weak| weak.upgrade().as_ref() == Some(&window)) {
                    continue;
                }
                seen.push(window.downgrade());
                Self::wrap_window_once_ready(&main_widget, &window);
            }
            seen.retain(|weak| weak.upgrade().is_some());
            ControlFlow::Continue
        });
    }

    /// Wraps `window` immediately when it already has a child,
    /// otherwise once `notify::child` reports one - some windows get
    /// listed before their content is built.
    fn wrap_window_once_ready(main_widget: &RotationWidget, window: &gtk4::Window) {
        if Self::wrap_window_child(main_widget, window).is_some() {
            return;
        }
        let main_widget = main_widget.clone();
        let handler_id = Rc::new(RefCell::new(None));
        let disconnect_id = handler_id.clone();
        let id = window.connect_child_notify(move |window| {
            if Self::wrap_window_child(&main_widget, window).is_some()
                && let Some(id) = disconnect_id.borrow_mut().take()
            {
                window.disconnect(id);
            }
        });
        *handler_id.borrow_mut() = Some(id);
    }

    /// Wraps `window`'s child (folding any titlebar into the wrapped
    /// content) in a [`RotationWidget`] mirroring `main_widget`.
    fn wrap_window_child(main_widget: &RotationWidget, window: &gtk4::Window) -> Option<RotationWidget> {
        let child = window.child()?;
        if child.is::<RotationWidget>() {
            return child.downcast().ok();
        }
        window.set_child(None::<&gtk4::Widget>);
        // The titlebar (e.g. GtkColorChooserDialog's headerbar) lives
        // outside `window.child` and would stay unrotated - fold it
        // into the wrapped content so the whole dialog turns as one.
        let titlebar = window.titlebar();
        window.set_titlebar(None::<&gtk4::Widget>);

        let widget = mirror_widget(main_widget);
        let container = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        if let Some(titlebar) = titlebar {
            container.append(&titlebar);
        }
        container.append(&child);
        let overlay = SmearorOverlay::new();
        overlay.set_child(Some(container.upcast_ref::<gtk4::Widget>()));
        widget.set_child(Some(overlay.upcast_ref::<gtk4::Widget>()));
        window.set_child(Some(&widget));

        if let Some(layout) = main_widget.layout_manager() {
            let main_widget = main_widget.clone();
            let window_widget = widget.downgrade();
            let handler_id = layout.connect_notify_local(Some("rotation"), move |_, _| {
                if let Some(window_widget) = window_widget.upgrade() {
                    window_widget.set_rotation(SmearorRotation::free(main_widget.rotation().to_degrees()));
                }
            });
            let handler_id = RefCell::new(Some(handler_id));
            window.connect_destroy(move |_| {
                if let Some(handler_id) = handler_id.borrow_mut().take() {
                    layout.disconnect(handler_id);
                }
            });
        }
        Some(widget)
    }
}

/// A [`RotationWidget`] seeded with `main_widget`'s turn and wired
/// for mirroring - gestures disabled, fill on, unrotated measure.
fn mirror_widget(main_widget: &RotationWidget) -> RotationWidget {
    RotationWidget::new(SmearorRotation::free(main_widget.rotation().to_degrees()))
        .with_measure_rotated_bounds_enabled(false)
        .with_fill_enabled(true)
        .with_gesture_rotation_enabled(false)
}

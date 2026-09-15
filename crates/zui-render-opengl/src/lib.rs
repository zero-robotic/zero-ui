//! Experimental OpenGL custom-layer extension contract.
//!
//! This crate is deliberately separate from the backend-neutral scene API.
//! Applications that need native OpenGL opt into it; ordinary widgets and
//! `zui-render-api` never acquire a dependency on OpenGL types.

use std::collections::HashMap;

pub use glow;
use zui_render_api::{CustomLayerId, CustomLayerOptions, CustomLayerStatus, CustomLayerTarget};

/// Failure returned by application-owned OpenGL layer code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenGlLayerError {
    message: String,
}

impl OpenGlLayerError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for OpenGlLayerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for OpenGlLayerError {}

/// Renderer-owned framebuffer made current for one custom-layer callback.
///
/// The framebuffer is isolated from the window's default framebuffer. The
/// application may issue arbitrary OpenGL commands through `gl`, but must not
/// delete the framebuffer or its attachments and must not present/swap.
pub struct OpenGlFrame<'a> {
    pub gl: &'a glow::Context,
    pub framebuffer: glow::Framebuffer,
    pub target: CustomLayerTarget,
    pub frame_number: u64,
}

/// Application-controlled OpenGL drawing hosted by a renderer-managed layer.
///
/// Callbacks run only while the renderer's shared OpenGL context is current.
/// Resource creation should happen in `initialize`, drawing in `render`, and
/// application-owned GL objects must be deleted in `destroy`.
pub trait OpenGlLayer: 'static {
    fn initialize(
        &mut self,
        gl: &glow::Context,
        target: CustomLayerTarget,
    ) -> Result<(), OpenGlLayerError>;

    fn resize(
        &mut self,
        _gl: &glow::Context,
        _target: CustomLayerTarget,
    ) -> Result<(), OpenGlLayerError> {
        Ok(())
    }

    fn render(&mut self, frame: OpenGlFrame<'_>) -> Result<CustomLayerStatus, OpenGlLayerError>;

    fn destroy(&mut self, gl: &glow::Context);

    /// Called when the native context is lost and GL object deletion is no
    /// longer possible. A replacement context will be followed by a fresh
    /// `initialize` call.
    fn context_lost(&mut self) {}
}

/// Registration errors are detected before any backend resource is created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpenGlRegistrationError {
    DuplicateId(CustomLayerId),
}

impl std::fmt::Display for OpenGlRegistrationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateId(id) => {
                write!(formatter, "custom OpenGL layer {id:?} is registered twice")
            }
        }
    }
}

impl std::error::Error for OpenGlRegistrationError {}

/// Thread-affine callback registry consumed by a future OpenGL renderer.
/// It owns application callbacks, while the concrete renderer owns contexts,
/// FBOs, textures, fences, and presentation.
#[derive(Default)]
pub struct OpenGlLayerRegistry {
    layers: HashMap<CustomLayerId, RegisteredLayer>,
}

struct RegisteredLayer {
    options: CustomLayerOptions,
    callback: Box<dyn OpenGlLayer>,
    invalidated: bool,
    initialized: bool,
}

impl OpenGlLayerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        id: CustomLayerId,
        options: CustomLayerOptions,
        callback: impl OpenGlLayer,
    ) -> Result<(), OpenGlRegistrationError> {
        if self.layers.contains_key(&id) {
            return Err(OpenGlRegistrationError::DuplicateId(id));
        }
        self.layers.insert(
            id,
            RegisteredLayer {
                options,
                callback: Box::new(callback),
                invalidated: true,
                initialized: false,
            },
        );
        Ok(())
    }

    pub fn contains(&self, id: CustomLayerId) -> bool {
        self.layers.contains_key(&id)
    }

    pub fn options(&self, id: CustomLayerId) -> Option<CustomLayerOptions> {
        self.layers.get(&id).map(|layer| layer.options)
    }

    pub fn invalidate(&mut self, id: CustomLayerId) -> bool {
        let Some(layer) = self.layers.get_mut(&id) else {
            return false;
        };
        layer.invalidated = true;
        true
    }

    pub fn is_invalidated(&self, id: CustomLayerId) -> bool {
        self.layers.get(&id).is_some_and(|layer| layer.invalidated)
    }

    /// Initializes a callback after its renderer-owned target is complete.
    ///
    /// # Safety
    ///
    /// `gl` must be the current shared context on this thread and remain
    /// current for the complete callback.
    #[doc(hidden)]
    pub unsafe fn initialize(
        &mut self,
        id: CustomLayerId,
        gl: &glow::Context,
        target: CustomLayerTarget,
    ) -> Result<bool, OpenGlLayerError> {
        let Some(layer) = self.layers.get_mut(&id) else {
            return Ok(false);
        };
        layer.callback.initialize(gl, target)?;
        layer.initialized = true;
        layer.invalidated = true;
        Ok(true)
    }

    /// Forwards a renderer-owned target resize to initialized application
    /// code while the shared context is current.
    ///
    /// # Safety
    ///
    /// `gl` must be the current shared context on this thread and remain
    /// current for the complete callback.
    #[doc(hidden)]
    pub unsafe fn resize(
        &mut self,
        id: CustomLayerId,
        gl: &glow::Context,
        target: CustomLayerTarget,
    ) -> Result<bool, OpenGlLayerError> {
        let Some(layer) = self.layers.get_mut(&id) else {
            return Ok(false);
        };
        if layer.initialized {
            layer.callback.resize(gl, target)?;
            layer.invalidated = true;
        }
        Ok(layer.initialized)
    }

    /// Executes one application frame after the renderer has bound the
    /// isolated layer framebuffer.
    ///
    /// # Safety
    ///
    /// `frame.gl` must be current, `frame.framebuffer` must belong to this
    /// layer, and the renderer must restore its required GL state afterward.
    #[doc(hidden)]
    pub unsafe fn render(
        &mut self,
        id: CustomLayerId,
        frame: OpenGlFrame<'_>,
    ) -> Result<Option<CustomLayerStatus>, OpenGlLayerError> {
        let Some(layer) = self.layers.get_mut(&id) else {
            return Ok(None);
        };
        if !layer.initialized {
            return Ok(None);
        }
        let status = layer.callback.render(frame)?;
        layer.invalidated = matches!(status, CustomLayerStatus::Continue);
        Ok(Some(status))
    }

    /// Destroys application-owned GL objects before removing a layer.
    ///
    /// # Safety
    ///
    /// `gl` must be the same current shared context used to initialize the
    /// layer, or a context sharing the same object namespace.
    #[doc(hidden)]
    pub unsafe fn remove(&mut self, id: CustomLayerId, gl: &glow::Context) -> bool {
        let Some(mut layer) = self.layers.remove(&id) else {
            return false;
        };
        if layer.initialized {
            layer.callback.destroy(gl);
        }
        true
    }

    /// Invalidates every native object after unrecoverable context loss.
    /// No GL function may be called from this path.
    #[doc(hidden)]
    pub fn context_lost(&mut self) {
        for layer in self.layers.values_mut() {
            if layer.initialized {
                layer.callback.context_lost();
                layer.initialized = false;
            }
            layer.invalidated = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct UnusedLayer;

    impl OpenGlLayer for UnusedLayer {
        fn initialize(
            &mut self,
            _gl: &glow::Context,
            _target: CustomLayerTarget,
        ) -> Result<(), OpenGlLayerError> {
            Ok(())
        }

        fn render(
            &mut self,
            _frame: OpenGlFrame<'_>,
        ) -> Result<CustomLayerStatus, OpenGlLayerError> {
            Ok(CustomLayerStatus::Ready)
        }

        fn destroy(&mut self, _gl: &glow::Context) {}
    }

    #[test]
    fn registry_rejects_duplicate_ids_and_starts_invalidated() {
        let id = CustomLayerId(7);
        let mut registry = OpenGlLayerRegistry::new();
        registry
            .register(id, CustomLayerOptions::default(), UnusedLayer)
            .unwrap();
        assert_eq!(
            registry.register(id, CustomLayerOptions::default(), UnusedLayer),
            Err(OpenGlRegistrationError::DuplicateId(id))
        );
        assert!(registry.is_invalidated(id));
        assert!(registry.invalidate(id));
        assert!(registry.is_invalidated(id));
        registry.context_lost();
        assert!(registry.contains(id));
    }
}

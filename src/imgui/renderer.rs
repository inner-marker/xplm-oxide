//! Draws Dear `ImGui` frames with the SDK's IMGUI helpers.
//!
//! Each frame, Dear `ImGui` 1.92 hands the renderer a list of texture requests (create, update,
//! destroy) that must each get exactly one answer before the frame can be drawn. The renderer keeps
//! the textures in a [`TextureStore`], answers the requests, uploads changed textures to X-Plane,
//! and then draws the frame's meshes with [`draw_calls`] inside [`TransformScope::window_top_left`],
//! so `ImGui`'s top-left coordinates and clip rectangles pass through unchanged.
//!
//! The request handling follows `dear-imgui-rs`'s `examples/custom_renderer_headless.rs`.

use std::collections::{HashMap, HashSet};

use dear_imgui_rs::render::{
    DrawCmd, DrawData, PendingFrame, SnapshotTextureId, SynchronousRendererConsumer,
    TextureFeedback, TextureOp, TextureRequest, TextureUploadIdentity,
};
use dear_imgui_rs::texture::TextureFormat;
use dear_imgui_rs::{BackendFlags, Context, TextureId};

use super::ImguiError;
use super::textures::{PixelFormat, TextureStore, UpdateRect};
use crate::wrappers::xplmwrap_display::WindowRef;
use crate::wrappers::xplmwrap_panel_graphics::{
    ClipRect, DrawCall, Mesh, MeshVertex, TransformScope, draw_calls,
};

/// Which stored texture an `ImGui` texture is, and which upload of it was applied.
#[derive(Debug, Clone, Copy)]
struct Binding {
    id: u64,
    upload: TextureUploadIdentity,
}

/// The renderer half of an [`ImguiWindow`](super::ImguiWindow).
pub(crate) struct Renderer {
    /// `None` after [`shutdown`](Self::shutdown).
    consumer: Option<SynchronousRendererConsumer>,
    textures: TextureStore,
    bindings: HashMap<SnapshotTextureId, Binding>,
    /// Textures `ImGui` has destroyed; a late create or update for one is answered "superseded".
    destroyed: HashSet<SnapshotTextureId>,
    /// Whether the "raw callbacks aren't supported" warning has been logged.
    warned_raw_callbacks: bool,
}

fn pixel_format(format: TextureFormat) -> PixelFormat {
    match format {
        TextureFormat::RGBA32 => PixelFormat::Rgba8,
        TextureFormat::Alpha8 => PixelFormat::Alpha8,
    }
}

impl Renderer {
    /// Register as `context`'s renderer. `context` must be the active context.
    pub(crate) fn new(context: &mut Context) -> Result<Self, ImguiError> {
        context
            .set_renderer_name(Some("xplm-oxide"))
            .map_err(|err| ImguiError::Setup(err.to_string()))?;
        let mut flags = context.io().backend_flags();
        flags.insert(BackendFlags::RENDERER_HAS_TEXTURES);
        flags.insert(BackendFlags::RENDERER_HAS_VTX_OFFSET);
        context.io_mut().set_backend_flags(flags);
        let consumer = context
            .create_synchronous_renderer_consumer()
            .map_err(|err| ImguiError::Setup(err.to_string()))?;
        Ok(Self {
            consumer: Some(consumer),
            textures: TextureStore::new(),
            bindings: HashMap::new(),
            destroyed: HashSet::new(),
            warned_raw_callbacks: false,
        })
    }

    /// The consumer to pass to `FrameToken::try_render`.
    pub(crate) fn consumer(&self) -> Result<&SynchronousRendererConsumer, ImguiError> {
        self.consumer
            .as_ref()
            .ok_or_else(|| ImguiError::Frame("the renderer was shut down".to_owned()))
    }

    /// Answer the frame's texture requests, upload changed textures, and draw it in `window`.
    pub(crate) fn render(
        &mut self,
        window: WindowRef,
        frame: PendingFrame<'_>,
    ) -> Result<(), ImguiError> {
        if frame.draw_requirements().requires_raw_callback_support() && !self.warned_raw_callbacks {
            self.warned_raw_callbacks = true;
            crate::utils::log(
                "[xplm-oxide] Dear ImGui draw callbacks (ImDrawCallback) aren't supported; they are skipped\n",
            );
        }

        let feedback = frame
            .texture_requests()
            .iter()
            .map(|request| self.answer(request))
            .collect::<Result<Vec<_>, _>>()?;
        let frame = frame
            .reconcile_texture_feedback(feedback)
            .map_err(|err| ImguiError::Frame(err.to_string()))?;
        self.textures
            .upload_dirty()
            .map_err(|err| ImguiError::Texture(err.to_string()))?;
        self.draw(window, frame.draw_data())
    }

    /// Apply one texture request to the store and return its answer.
    fn answer(&mut self, request: &TextureRequest) -> Result<TextureFeedback, ImguiError> {
        let texture = request.texture();
        let feedback_error =
            |err: dear_imgui_rs::render::TextureFeedbackError| ImguiError::Frame(err.to_string());
        let store_error =
            |err: super::textures::TextureStoreError| ImguiError::Texture(err.to_string());

        match request.operation() {
            TextureOp::Create {
                format,
                width,
                height,
                row_pitch,
                pixels,
            } => {
                let Some(upload) = request.upload_identity() else {
                    return Ok(request.retry());
                };
                if self.destroyed.contains(&texture) {
                    return Ok(request.superseded());
                }
                if let Some(binding) = self.bindings.get(&texture)
                    && binding.upload == upload
                {
                    return request
                        .uploaded(TextureId::new(binding.id))
                        .map_err(feedback_error);
                }
                // A re-created texture replaces any older copy.
                if let Some(old) = self.bindings.remove(&texture) {
                    let _ = self.textures.destroy(old.id);
                }
                let id = self
                    .textures
                    .create(pixel_format(*format), *width, *height, *row_pitch, pixels)
                    .map_err(store_error)?;
                let _ = self.bindings.insert(texture, Binding { id, upload });
                request.uploaded(TextureId::new(id)).map_err(feedback_error)
            }
            TextureOp::Update { format, rects, .. } => {
                let Some(upload) = request.upload_identity() else {
                    return Ok(request.retry());
                };
                if self.destroyed.contains(&texture) {
                    return Ok(request.superseded());
                }
                let Some(binding) = self.bindings.get_mut(&texture) else {
                    // An update for a texture that hasn't been created here yet: ask again later.
                    return Ok(request.retry());
                };
                if binding.upload != upload {
                    for rect in rects {
                        let area = UpdateRect {
                            x: rect.rect.x,
                            y: rect.rect.y,
                            width: rect.rect.w,
                            height: rect.rect.h,
                        };
                        self.textures
                            .update(
                                binding.id,
                                pixel_format(*format),
                                area,
                                rect.row_pitch,
                                &rect.data,
                            )
                            .map_err(store_error)?;
                    }
                    binding.upload = upload;
                }
                request
                    .uploaded(TextureId::new(binding.id))
                    .map_err(feedback_error)
            }
            TextureOp::Destroy => {
                let _ = self.destroyed.insert(texture);
                if let Some(binding) = self.bindings.remove(&texture) {
                    let _ = self.textures.destroy(binding.id);
                }
                request.destroyed().map_err(feedback_error)
            }
        }
    }

    /// Draw `draw_data` in `window`: one mesh per draw list, one draw call per element command.
    fn draw(&self, window: WindowRef, draw_data: &DrawData) -> Result<(), ImguiError> {
        // ImGui's positions and clip rectangles are top-left window coordinates.
        let _top_left = TransformScope::window_top_left(window);
        let [origin_x, origin_y] = draw_data.display_pos();

        for list in draw_data.draw_lists() {
            let vertices: Vec<MeshVertex> = list
                .vtx_buffer()
                .iter()
                .map(|vertex| MeshVertex {
                    pos: [vertex.pos[0] - origin_x, vertex.pos[1] - origin_y],
                    uv: vertex.uv,
                    color: vertex.col.to_le_bytes(),
                })
                .collect();
            let mesh = Mesh {
                vertices: &vertices,
                indices: list.idx_buffer(),
            };

            let mut calls = Vec::new();
            for command in list.commands() {
                // Render-state and sampler commands don't apply: X-Plane's sampler is fixed (bilinear).
                let DrawCmd::Elements { count, cmd_params } = command else {
                    continue;
                };
                // A command for a texture that isn't uploaded (yet) is skipped for this frame.
                let Some(texture) = self.textures.texture(cmd_params.texture_id.id()) else {
                    continue;
                };
                let [left, top, right, bottom] = cmd_params.clip_rect;
                calls.push(DrawCall {
                    texture,
                    clip: ClipRect {
                        left: left - origin_x,
                        top: top - origin_y,
                        right: right - origin_x,
                        bottom: bottom - origin_y,
                    },
                    index_offset: cmd_params.idx_offset,
                    index_count: count,
                    vertex_offset: cmd_params.vtx_offset,
                });
            }
            draw_calls(&mesh, &calls).map_err(ImguiError::Draw)?;
        }
        Ok(())
    }

    /// Release every texture and stop being `context`'s renderer. `context` must be the active
    /// context. Errors are logged: this runs while the window is being dropped.
    pub(crate) fn shutdown(&mut self, context: &mut Context) {
        let Some(consumer) = self.consumer.as_ref() else {
            return;
        };
        match context.prepare_renderer_texture_reset(consumer) {
            Ok(reset) => {
                self.textures.clear();
                self.bindings.clear();
                reset.commit();
            }
            Err(err) => crate::utils::log(&format!(
                "[xplm-oxide] Dear ImGui texture reset failed: {err}\n"
            )),
        }
        self.textures.clear();
        self.consumer = None;
        if let Err(err) = context.poll_snapshot_completions() {
            crate::utils::log(&format!("[xplm-oxide] Dear ImGui shutdown: {err}\n"));
        }
    }
}

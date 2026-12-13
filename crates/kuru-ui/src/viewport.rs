//! Web content viewport widget with zero-flicker persistent WGPU texture rendering,
//! 1:1 physical pixel mapping, and DPI-aware input capture.

use crate::state::Message;
use iced::mouse::{Interaction, ScrollDelta};
use iced::widget::{container, mouse_area, row, shader, vertical_slider};
use iced::wgpu;
use iced::{Element, Length, Rectangle};
use kuru_core::frame::CpuFrame;
use kuru_core::input::{PointerAction, PointerButtonType, ViewportCursor, ViewportInputEvent};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const VIEWPORT_WGSL: &str = r#"
struct Uniforms {
    rect_x: f32,
    rect_y: f32,
    tex_w: u32,
    tex_h: u32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var frame_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return vec4<f32>(pos[idx], 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) frag_pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = i32(floor(frag_pos.x - u.rect_x));
    let py = i32(floor(frag_pos.y - u.rect_y));
    if (px >= 0 && py >= 0 && u32(px) < u.tex_w && u32(py) < u.tex_h) {
        return textureLoad(frame_tex, vec2<i32>(px, py), 0);
    }
    // #0B0C10 in linear RGB
    return vec4<f32>(0.0033, 0.0037, 0.0056, 1.0);
}
"#;

/// Lock-free live physical metrics observed directly by the WGPU renderer bounds.
#[derive(Debug)]
pub struct ViewportMetrics {
    phys_w: AtomicU32,
    phys_h: AtomicU32,
    scale_bits: AtomicU32,
}

impl Default for ViewportMetrics {
    fn default() -> Self {
        Self {
            phys_w: AtomicU32::new(0),
            phys_h: AtomicU32::new(0),
            scale_bits: AtomicU32::new(1.0f32.to_bits()),
        }
    }
}

impl ViewportMetrics {
    pub fn record(&self, width: u32, height: u32, scale: f32) {
        self.phys_w.store(width, Ordering::Relaxed);
        self.phys_h.store(height, Ordering::Relaxed);
        self.scale_bits.store(scale.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> (u32, u32, f32) {
        let w = self.phys_w.load(Ordering::Relaxed);
        let h = self.phys_h.load(Ordering::Relaxed);
        let s = f32::from_bits(self.scale_bits.load(Ordering::Relaxed));
        (w, h, s)
    }
}

/// Shared GPU pipeline for persistent, synchronous Servo texture presentation.
pub struct ViewportPipeline {
    render_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    texture: Option<wgpu::Texture>,
    bind_group: Option<wgpu::BindGroup>,
    tex_width: u32,
    tex_height: u32,
    uploaded_sequence: u64,
}

impl shader::Pipeline for ViewportPipeline {
    fn new(
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kuru viewport shader"),
            source: wgpu::ShaderSource::Wgsl(VIEWPORT_WGSL.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kuru viewport bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kuru viewport pipeline layout"),
            push_constant_ranges: &[],
            bind_group_layouts: &[&bind_group_layout],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kuru viewport render pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader_module,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kuru viewport uniforms"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            render_pipeline,
            bind_group_layout,
            uniform_buffer,
            texture: None,
            bind_group: None,
            tex_width: 0,
            tex_height: 0,
            uploaded_sequence: 0,
        }
    }
}

#[derive(Debug)]
pub struct ViewportPrimitive {
    frame: Option<Arc<CpuFrame>>,
    metrics: Arc<ViewportMetrics>,
}

impl shader::Primitive for ViewportPrimitive {
    type Pipeline = ViewportPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        let scale = viewport.scale_factor();
        let target_w = (bounds.width * scale).round().max(1.0) as u32;
        let target_h = (bounds.height * scale).round().max(1.0) as u32;
        self.metrics.record(target_w, target_h, scale);

        let valid_frame = self
            .frame
            .as_ref()
            .filter(|f| f.width > 0 && f.height > 0 && f.is_valid());
        let (desired_w, desired_h) = valid_frame.map_or((1, 1), |f| (f.width, f.height));

        if pipeline.tex_width != desired_w
            || pipeline.tex_height != desired_h
            || pipeline.texture.is_none()
        {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kuru servo frame texture"),
                size: wgpu::Extent3d {
                    width: desired_w,
                    height: desired_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("kuru viewport bind group"),
                layout: &pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: pipeline.uniform_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            });
            pipeline.texture = Some(texture);
            pipeline.bind_group = Some(bind_group);
            pipeline.tex_width = desired_w;
            pipeline.tex_height = desired_h;
            pipeline.uploaded_sequence = 0;
        }

        if let Some(frame) = valid_frame {
            if pipeline.uploaded_sequence != frame.sequence {
                if let Some(tex) = &pipeline.texture {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        frame.rgba_bytes(),
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(desired_w * 4),
                            rows_per_image: Some(desired_h),
                        },
                        wgpu::Extent3d {
                            width: desired_w,
                            height: desired_h,
                            depth_or_array_layers: 1,
                        },
                    );
                    pipeline.uploaded_sequence = frame.sequence;
                }
            }
        } else if pipeline.uploaded_sequence != u64::MAX {
            if let Some(tex) = &pipeline.texture {
                const OBSIDIAN_1X1: [u8; 4] = [0x0B, 0x0C, 0x10, 0xFF];
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &OBSIDIAN_1X1,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4),
                        rows_per_image: Some(1),
                    },
                    wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
                pipeline.uploaded_sequence = u64::MAX;
            }
        }

        let (uniform_w, uniform_h) = valid_frame.map_or((0u32, 0u32), |f| (f.width, f.height));
        let rect_x = (bounds.x * scale).round();
        let rect_y = (bounds.y * scale).round();
        let mut uniform_bytes = [0u8; 16];
        uniform_bytes[0..4].copy_from_slice(&rect_x.to_ne_bytes());
        uniform_bytes[4..8].copy_from_slice(&rect_y.to_ne_bytes());
        uniform_bytes[8..12].copy_from_slice(&uniform_w.to_ne_bytes());
        uniform_bytes[12..16].copy_from_slice(&uniform_h.to_ne_bytes());
        queue.write_buffer(&pipeline.uniform_buffer, 0, &uniform_bytes);
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        let Some(bind_group) = &pipeline.bind_group else {
            return;
        };
        if clip_bounds.width == 0 || clip_bounds.height == 0 {
            return;
        }

        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kuru viewport render pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        render_pass.set_scissor_rect(
            clip_bounds.x,
            clip_bounds.y,
            clip_bounds.width,
            clip_bounds.height,
        );
        render_pass.set_pipeline(&pipeline.render_pipeline);
        render_pass.set_bind_group(0, bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

#[derive(Clone)]
struct ViewportProgram {
    frame: Option<Arc<CpuFrame>>,
    metrics: Arc<ViewportMetrics>,
}

impl shader::Program<Message> for ViewportProgram {
    type State = (u32, u32, u32);
    type Primitive = ViewportPrimitive;

    fn update(
        &self,
        state: &mut Self::State,
        _event: &iced::Event,
        _bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Option<shader::Action<Message>> {
        let (w, h, scale) = self.metrics.get();
        if w > 0 && h > 0 {
            let key = (w, h, scale.to_bits());
            if *state != key {
                *state = key;
                return Some(shader::Action::publish(Message::SyncPhysicalViewport(
                    w, h, scale,
                )));
            }
        }
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: iced::mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        ViewportPrimitive {
            frame: self.frame.clone(),
            metrics: Arc::clone(&self.metrics),
        }
    }
}

/// Viewport rendering state holding the active zero-copy Servo frame and live physical metrics.
#[derive(Debug, Default)]
pub struct ViewportWidget {
    last_sequence: u64,
    current_frame: Option<Arc<CpuFrame>>,
    metrics: Arc<ViewportMetrics>,
    cursor_interaction: Interaction,
}

impl ViewportWidget {
    /// Create a new, empty viewport.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update the active mouse cursor shape reported by Servo.
    pub fn set_cursor(&mut self, cursor: ViewportCursor) {
        self.cursor_interaction = match cursor {
            ViewportCursor::Hidden => Interaction::Hidden,
            ViewportCursor::Default => Interaction::Idle,
            ViewportCursor::Pointer => Interaction::Pointer,
            ViewportCursor::ContextMenu => Interaction::ContextMenu,
            ViewportCursor::Help => Interaction::Help,
            ViewportCursor::Progress => Interaction::Progress,
            ViewportCursor::Wait => Interaction::Wait,
            ViewportCursor::Cell => Interaction::Cell,
            ViewportCursor::Crosshair => Interaction::Crosshair,
            ViewportCursor::Text => Interaction::Text,
            ViewportCursor::Alias => Interaction::Alias,
            ViewportCursor::Copy => Interaction::Copy,
            ViewportCursor::Move => Interaction::Move,
            ViewportCursor::NoDrop => Interaction::NoDrop,
            ViewportCursor::NotAllowed => Interaction::NotAllowed,
            ViewportCursor::Grab => Interaction::Grab,
            ViewportCursor::Grabbing => Interaction::Grabbing,
            ViewportCursor::ResizingHorizontally => Interaction::ResizingHorizontally,
            ViewportCursor::ResizingVertically => Interaction::ResizingVertically,
            ViewportCursor::ResizingDiagonallyUp => Interaction::ResizingDiagonallyUp,
            ViewportCursor::ResizingDiagonallyDown => Interaction::ResizingDiagonallyDown,
            ViewportCursor::ColResize => Interaction::ResizingColumn,
            ViewportCursor::RowResize => Interaction::ResizingRow,
            ViewportCursor::AllScroll => Interaction::AllScroll,
            ViewportCursor::ZoomIn => Interaction::ZoomIn,
            ViewportCursor::ZoomOut => Interaction::ZoomOut,
        };
    }

    /// Last frame sequence number currently held by the viewport.
    pub fn last_sequence(&self) -> u64 {
        self.last_sequence
    }

    /// Latest physical viewport dimensions and scale factor observed by WGPU layout.
    pub fn live_metrics(&self) -> (u32, u32, f32) {
        self.metrics.get()
    }

    /// Update the active frame reference only if the frame sequence has advanced.
    pub fn update_frame(&mut self, frame: Option<Arc<CpuFrame>>) {
        if let Some(f) = frame {
            if f.sequence != self.last_sequence && f.is_valid() {
                self.last_sequence = f.sequence;
                self.current_frame = Some(f);
            }
        } else {
            self.current_frame = None;
            self.last_sequence = 0;
        }
    }

    /// Render the viewport element using synchronous GPU texture upload (with 1x1 obsidian fallback before first frame)
    /// and an optional slim right-side scrollbar slider synced with document scroll metrics.
    pub fn view<'a>(&'a self, scroll_state: Option<(f64, f64, f64)>) -> Element<'a, Message> {
        let content: Element<'a, Message> = shader::Shader::new(ViewportProgram {
            frame: self.current_frame.clone(),
            metrics: Arc::clone(&self.metrics),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        // Wrap inside mouse_area to intercept user input and context menu requests
        let area = mouse_area(
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(crate::styles::base_container),
        )
        .on_press(Message::ForwardViewportInput(
            ViewportInputEvent::PointerButton {
                action: PointerAction::Down,
                button: PointerButtonType::Primary,
                x: 0.0,
                y: 0.0,
            },
        ))
        .on_release(Message::ForwardViewportInput(
            ViewportInputEvent::PointerButton {
                action: PointerAction::Up,
                button: PointerButtonType::Primary,
                x: 0.0,
                y: 0.0,
            },
        ))
        .on_move(|point| {
            Message::ForwardViewportInput(ViewportInputEvent::PointerMove {
                x: point.x,
                y: point.y,
            })
        })
        .on_scroll(|delta| {
            let (dx, dy, is_lines) = match delta {
                ScrollDelta::Lines { x, y } => (x as f64, y as f64, true),
                ScrollDelta::Pixels { x, y } => (x as f64, y as f64, false),
            };
            Message::ForwardViewportInput(ViewportInputEvent::ScrollWheel {
                delta_x: dx,
                delta_y: dy,
                is_lines,
                x: 0.0,
                y: 0.0,
            })
        })
        .on_right_press(Message::OpenContextMenu(-1.0, -1.0))
        .on_middle_press(Message::ForwardViewportInput(
            ViewportInputEvent::PointerButton {
                action: PointerAction::Down,
                button: PointerButtonType::Auxiliary,
                x: 0.0,
                y: 0.0,
            },
        ))
        .on_middle_release(Message::ForwardViewportInput(
            ViewportInputEvent::PointerButton {
                action: PointerAction::Up,
                button: PointerButtonType::Auxiliary,
                x: 0.0,
                y: 0.0,
            },
        ))
        .on_exit(Message::ViewportPointerExited)
        .interaction(self.cursor_interaction);

        if let Some((scroll_y, scroll_height, client_height)) = scroll_state {
            if scroll_height > client_height + 4.0 && client_height > 0.0 {
                let max_scroll = (scroll_height - client_height).max(1.0);
                let frac = (scroll_y / max_scroll).clamp(0.0, 1.0) as f32;
                let slider_val = (1.0 - frac).clamp(0.0, 1.0);
                let slider = vertical_slider(0.0..=1.0, slider_val, |v| {
                    Message::ScrollToFraction(1.0 - v)
                })
                .step(0.01)
                .width(8.0);
                return row![
                    container(area).width(Length::Fill).height(Length::Fill),
                    slider
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
            }
        }

        area.into()
    }
}

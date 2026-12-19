use std::sync::mpsc;
use std::time::Duration;

use wgpu::util::DeviceExt;

use crate::{GpuBackend, GpuError, GpuPlan, Pixmap, solid};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SAMPLES: u32 = 4;
const MAX_SIDE: u32 = 2048;
const MAX_DRAW_LIST_BYTES: usize = 4 * 1024 * 1024;

pub struct WgpuBackend {
    adapter_info: wgpu::AdapterInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
}

impl WgpuBackend {
    /// Creates an offscreen renderer for the solid-fill subset of draw-list v1.
    pub fn new() -> Result<Self, GpuError> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(GpuError::AdapterUnavailable)?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_limits: wgpu::Limits::downlevel_defaults(),
                ..Default::default()
            }))?;
        let shader = device.create_shader_module(wgpu::include_wgsl!("hardware.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vbie solid fill"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4],
                }],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        Ok(Self {
            adapter_info: adapter.get_info(),
            device,
            queue,
            pipeline,
        })
    }

    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }
}

impl GpuBackend for WgpuBackend {
    fn name(&self) -> &'static str {
        "wgpu-solid-fill"
    }

    fn validate_draw_list(&self, draw_list: &[u8]) -> Result<(), GpuError> {
        if draw_list.len() > MAX_DRAW_LIST_BYTES {
            return Err(GpuError::Unsupported("draw list byte budget"));
        }
        Ok(())
    }

    fn execute(
        &self,
        _plan: &GpuPlan,
        draw_list: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Pixmap, GpuError> {
        self.validate_draw_list(draw_list)?;
        let size_error = || GpuError::Unsupported("surface size outside 1..=2048");
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(size_error());
        }
        let vertices = solid::triangles(vbie_draw::decode(draw_list)?, width, height)?;
        let result = Pixmap::new(width, height).ok_or_else(size_error)?;
        if vertices.is_empty() {
            return Ok(result);
        }
        // Without a scope, wgpu's default handler panics on out-of-memory and validation errors.
        self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let rendered = self.draw(&vertices, result, width, height);
        let out_of_memory = pollster::block_on(self.device.pop_error_scope());
        let invalid = pollster::block_on(self.device.pop_error_scope());
        if let Some(error) = out_of_memory.or(invalid) {
            return Err(GpuError::Wgpu(error.to_string()));
        }
        rendered
    }
}

impl WgpuBackend {
    fn draw(
        &self,
        vertices: &[u8],
        mut result: Pixmap,
        width: u32,
        height: u32,
    ) -> Result<Pixmap, GpuError> {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = |sample_count, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage,
                view_formats: &[],
            })
        };
        let output = texture(
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let samples = texture(SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let output_view = output.create_view(&Default::default());
        let sample_view = samples.create_view(&Default::default());
        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: vertices,
                usage: wgpu::BufferUsages::VERTEX,
            });
        let pitch = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(pitch) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &sample_view,
                    depth_slice: None,
                    resolve_target: Some(&output_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.draw(0..(vertices.len() / 12) as u32, 0..1);
        }
        encoder.copy_texture_to_buffer(
            output.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pitch),
                    rows_per_image: None,
                },
            },
            size,
        );
        let submission = self.queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(5)),
        })?;
        receiver
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| GpuError::Readback)??;

        let mapped = slice.get_mapped_range();
        let row_bytes = (width * 4) as usize;
        for (dest, src) in result
            .data_mut()
            .chunks_exact_mut(row_bytes)
            .zip(mapped.chunks_exact(pitch as usize))
        {
            dest.copy_from_slice(&src[..row_bytes]);
        }
        Ok(result)
    }
}

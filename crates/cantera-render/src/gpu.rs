//! The wgpu path: draws the meshed quads into an offscreen texture and reads
//! the pixels back. No window or surface is involved, so it works from a
//! script, a server or a CI job as long as some adapter exists (a real GPU
//! or the driver's software one).

use crate::mesh::{FreeQuad, TextureQuad};
use crate::raster::Image;
use crate::scene::Scene;
use crate::view::Camera;
use crate::Options;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::panic::{catch_unwind, AssertUnwindSafe};
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Quads per buffer, to stay far below the device's buffer size limit.
const CHUNK_QUADS: usize = 1 << 20;

const SHADER: &str = "
struct Uniforms {
    view_proj: mat4x4<f32>,
    face_light: array<vec4<f32>, 6>,
    material: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) textured: u32,
    @location(3) @interpolate(flat) rect: vec4<f32>,
    @location(4) light: vec3<f32>,
};

@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) c: vec4<f32>, @location(2) face: u32, @location(3) uv: vec2<f32>, @location(4) textured: u32, @location(5) rect: vec4<f32>) -> Out {
    var shade = array<f32, 6>(0.72, 0.72, 1.0, 0.5, 0.86, 0.86);
    var ao_curve = array<f32, 4>(0.48, 0.68, 0.84, 1.0);
    let f = face & 7u;
    let ao = ao_curve[(face >> 3u) & 3u];
    let em = f32((face >> 5u) & 15u) / 15.0;
    var o: Out;
    o.pos = u.view_proj * vec4<f32>(p, 1.0);
    o.color = c;
    o.light = mix(shade[f] * ao * u.face_light[f].rgb, vec3<f32>(1.0), em);
    o.uv = uv;
    o.textured = textured;
    o.rect = rect;
    return o;
}

fn fragment_color(i: Out) -> vec4<f32> {
    var color = i.color;
    if i.textured != 0u {
        var uv = i.uv;
        if i.textured >= 3u {
            let half_texel = vec2<f32>(0.5) / vec2<f32>(textureDimensions(atlas));
            uv = clamp(i.rect.xy + fract(uv) * (i.rect.zw - i.rect.xy), i.rect.xy + half_texel, i.rect.zw - half_texel);
        }
        let texel = textureSample(atlas, atlas_sampler, uv);
        if ((i.textured == 1u || i.textured == 3u) && texel.a < 0.5) || ((i.textured == 2u || i.textured == 4u) && texel.a == 0.0) { discard; }
        color *= texel;
    }
    let albedo = mix(color.rgb, vec3<f32>(0.910, 0.886, 0.843), u.material.x);
    return vec4<f32>(clamp(albedo * i.light, vec3<f32>(0.0), vec3<f32>(1.0)), color.a);
}

@fragment
fn fs_opaque(i: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(fragment_color(i).rgb, 1.0);
}

@fragment
fn fs_clear(i: Out) -> @location(0) vec4<f32> {
    let c = fragment_color(i);
    return vec4<f32>(c.rgb * c.a, c.a);
}
";

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [f32; 16],
    face_light: [[f32; 4]; 6],
    material: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    rgba: [u8; 4],
    face: u32,
    uv: [f32; 2],
    textured: u32,
    rect: [f32; 4],
}
const _: () = assert!(std::mem::size_of::<Vertex>() == 48);

struct Context {
    device: wgpu::Device,
    queue: wgpu::Queue,
    opaque: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    uniform_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    max_side: u32,
    info: String,
}

struct Chunk {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    texture_group: wgpu::BindGroup,
}

struct Cached {
    version: u64,
    region: Option<[i32; 6]>,
    chunks: Vec<Chunk>,
    clear_quads: Vec<(FreeQuad, Option<TextureQuad>)>,
    clear_view: Option<([f32; 3], [f32; 3])>,
    clear_chunks: Vec<Chunk>,
}

#[derive(Default)]
pub struct GpuState {
    context: Option<Result<Context, String>>,
    cached: Option<Cached>,
}

fn vertices(quads: &[(&FreeQuad, Option<&TextureQuad>)]) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(quads.len() * 4);
    for (q, texture) in quads {
        for (i, c) in q.corners().into_iter().enumerate() {
            out.push(Vertex {
                pos: c,
                rgba: texture.map_or(q.rgba, |t| t.tint),
                face: (q.face() as u32)
                    | (u32::from(q.ao[i]) << 3)
                    | (u32::from(q.emission.min(15)) << 5),
                uv: texture.map_or([0.0; 2], |t| t.uv[i]),
                rect: texture.and_then(|t| t.repeat_rect).unwrap_or([0.0; 4]),
                textured: if texture.is_some() {
                    if q.is_clear() {
                        2
                    } else {
                        1
                    }
                } else {
                    0
                } + u32::from(texture.is_some_and(|t| t.repeat_rect.is_some())) * 2,
            });
        }
    }
    out
}

fn quad_indices(quads: &[(&FreeQuad, Option<&TextureQuad>)]) -> Vec<u32> {
    let mut out = Vec::with_capacity(quads.len() * 6);
    for (q, (fq, _)) in quads.iter().enumerate() {
        let b = (q * 4) as u32;
        let ao = fq.ao;
        if ao[0] + ao[2] < ao[1] + ao[3] {
            out.extend_from_slice(&[b, b + 1, b + 3, b + 1, b + 2, b + 3]);
        } else {
            out.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
    out
}

fn create_context() -> Result<Context, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let request = |fallback: bool| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: fallback,
            apply_limit_buckets: false,
        }))
    };
    let adapter = request(false)
        .or_else(|_| request(true))
        .map_err(|e| format!("no graphics adapter found ({e})"))?;
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(
        adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("cantera render"),
            required_limits: wgpu::Limits::downlevel_defaults()
                .using_resolution(adapter.limits())
                .using_alignment(adapter.limits()),
            ..Default::default()
        }),
    )
    .map_err(|e| format!("could not open the adapter {}: {e}", info.name))?;
    let max_side = device.limits().max_texture_dimension_2d;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cantera render"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cantera uniforms"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("cantera atlas layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("cantera render"),
        bind_group_layouts: &[Some(&uniform_layout), Some(&texture_layout)],
        immediate_size: 0,
    });
    let make = |blend: Option<wgpu::BlendState>, depth_write: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cantera render"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Unorm8x4, 2 => Uint32, 3 => Float32x2, 4 => Uint32, 5 => Float32x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if depth_write { "fs_opaque" } else { "fs_clear" }),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let opaque = make(None, true);
    let clear = make(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), false);
    Ok(Context {
        device,
        queue,
        opaque,
        clear,
        uniform_layout,
        texture_layout,
        max_side,
        info: format!("{} ({:?})", info.name, info.device_type),
    })
}

fn texture_group(ctx: &Context, texture: Option<&TextureQuad>) -> wgpu::BindGroup {
    let (side, pixels) = texture.map_or((1, &[255u8; 4][..]), |t| {
        (t.atlas.side, t.atlas.rgba.as_slice())
    });
    let atlas = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cantera atlas"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    ctx.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &atlas,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(side * 4),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
    );
    let view = atlas.create_view(&Default::default());
    let sampler = ctx
        .device
        .create_sampler(&wgpu::SamplerDescriptor::default());
    ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cantera atlas"),
        layout: &ctx.texture_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    })
}

fn upload(ctx: &Context, quads: &[(&FreeQuad, Option<&TextureQuad>)]) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut atlas_ids = rustc_hash::FxHashMap::default();
    let mut pointers = rustc_hash::FxHashMap::default();
    let mut ids = Vec::with_capacity(quads.len());
    for (_, texture) in quads {
        let id = texture.map(|t| {
            let pointer = std::sync::Arc::as_ptr(&t.atlas);
            *pointers.entry(pointer).or_insert_with(|| {
                let next = atlas_ids.len();
                *atlas_ids.entry(t.atlas.as_ref()).or_insert(next)
            })
        });
        ids.push(id);
    }
    let mut groups = rustc_hash::FxHashMap::default();
    let mut start = 0;
    while start < quads.len() {
        let atlas = ids[start];
        let mut end = start + 1;
        while end < quads.len() && end - start < CHUNK_QUADS && ids[end] == atlas {
            end += 1;
        }
        let part = &quads[start..end];
        let v = vertices(part);
        let i = quad_indices(part);
        chunks.push(Chunk {
            vertices: ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("cantera vertices"),
                    contents: bytemuck::cast_slice(&v),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
            indices: ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("cantera indices"),
                    contents: bytemuck::cast_slice(&i),
                    usage: wgpu::BufferUsages::INDEX,
                }),
            index_count: i.len() as u32,
            texture_group: groups
                .entry(atlas)
                .or_insert_with(|| texture_group(ctx, part[0].1))
                .clone(),
        });
        start = end;
    }
    chunks
}

impl GpuState {
    /// Description of the adapter in use, once one was opened.
    pub fn adapter(&self) -> Option<&str> {
        match &self.context {
            Some(Ok(c)) => Some(&c.info),
            _ => None,
        }
    }

    pub fn render(
        &mut self,
        scene: &Scene,
        quads: &[&FreeQuad],
        textures: &[Option<&TextureQuad>],
        cam: &Camera,
        opts: &Options,
    ) -> Result<Image, String> {
        // A driver that misbehaves can panic inside wgpu; the caller falls
        // back to the CPU instead of taking the whole process down.
        catch_unwind(AssertUnwindSafe(|| {
            self.render_inner(scene, quads, textures, cam, opts)
        }))
        .unwrap_or_else(|_| {
            self.context = Some(Err("the graphics driver failed".into()));
            self.cached = None;
            Err("the graphics driver failed".into())
        })
    }

    fn render_inner(
        &mut self,
        scene: &Scene,
        quads: &[&FreeQuad],
        textures: &[Option<&TextureQuad>],
        cam: &Camera,
        opts: &Options,
    ) -> Result<Image, String> {
        if self.context.is_none() {
            self.context = Some(create_context());
        }
        let ctx = match self.context.as_ref().unwrap() {
            Ok(c) => c,
            Err(e) => return Err(e.clone()),
        };
        // Whole pixels per side after supersampling must fit the texture limit.
        let mut ssaa = opts.ssaa.clamp(1, 4);
        while ssaa > 1 && (opts.width * ssaa > ctx.max_side || opts.height * ssaa > ctx.max_side) {
            ssaa -= 1;
        }
        if opts.width > ctx.max_side || opts.height > ctx.max_side {
            return Err(format!(
                "{}x{} is larger than this adapter's {} pixel limit",
                opts.width, opts.height, ctx.max_side
            ));
        }
        let (w, h) = (opts.width * ssaa, opts.height * ssaa);

        let key = opts
            .region
            .map(|r| [r.min.x, r.min.y, r.min.z, r.max.x, r.max.y, r.max.z]);
        let fresh = self
            .cached
            .as_ref()
            .is_some_and(|c| c.version == scene.version() && c.region == key);
        let started = std::time::Instant::now();
        if !fresh {
            let mut warned = false;
            let pairs = quads.iter().copied().zip(textures.iter().copied()).map(|(q, texture)| {
                let texture = texture.filter(|t| {
                    if t.atlas.side > ctx.max_side {
                        if !warned { eprintln!("cantera: atlas exceeds GPU texture limit {}; using flat colors", ctx.max_side); warned = true; }
                        false
                    } else { true }
                });
                (q, texture)
            });
            let (opaque, clear): (Vec<_>, Vec<_>) = pairs.partition(|(q, _)| !q.is_clear());
            self.cached = Some(Cached {
                version: scene.version(),
                region: key,
                chunks: upload(ctx, &opaque),
                clear_quads: clear.into_iter().map(|(q, t)| (*q, t.cloned())).collect(),
                clear_view: None,
                clear_chunks: Vec::new(),
            });
        }
        let buffer_time = started.elapsed();
        let started = std::time::Instant::now();
        let cached = self.cached.as_mut().unwrap();

        // Sort globally before grouping consecutive quads by atlas.
        let view = (cam.eye.to_array(), cam.forward.to_array());
        if cached.clear_view != Some(view) {
            let mut clear_refs: Vec<_> = cached
                .clear_quads
                .iter()
                .map(|(q, t)| (q, t.as_ref()))
                .collect();
            let depth_of = |q: &FreeQuad| {
                let p = q
                    .corners()
                    .iter()
                    .map(|p| Vec3::from_array(*p))
                    .sum::<Vec3>()
                    / 4.0;
                (p - cam.eye).dot(cam.forward)
            };
            clear_refs.sort_by(|a, b| depth_of(b.0).total_cmp(&depth_of(a.0)));
            cached.clear_chunks = upload(ctx, &clear_refs);
            cached.clear_view = Some(view);
        }

        if std::env::var_os("CANTERA_PROFILE_RENDER").is_some() {
            eprintln!(
                "gpu profile: buffer_build={buffer_time:?}, translucent_sort_upload={:?}",
                started.elapsed()
            );
        }
        let device = &ctx.device;
        let extent = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cantera color"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cantera depth"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let (faces, clay) = opts
            .lighting
            .map_or(([[1.0; 3]; 6], 0.0), |l| (l.faces(), l.clay_mix));
        let parameters = Uniforms {
            view_proj: cam.view_proj.to_cols_array(),
            face_light: faces.map(|[r, g, b]| [r, g, b, 0.0]),
            material: [clay, 0.0, 0.0, 0.0],
        };
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cantera uniforms"),
            contents: bytemuck::bytes_of(&parameters),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cantera uniforms"),
            layout: &ctx.uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let row_bytes = w * 4;
        let padded = row_bytes.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cantera readback"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let bg = opts.background.map(|c| f64::from(c) / 255.0);
        let color_view = color.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cantera scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg[0] * bg[3],
                            g: bg[1] * bg[3],
                            b: bg[2] * bg[3],
                            a: bg[3],
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &group, &[]);
            pass.set_pipeline(&ctx.opaque);
            for chunk in &cached.chunks {
                pass.set_bind_group(1, &chunk.texture_group, &[]);
                pass.set_vertex_buffer(0, chunk.vertices.slice(..));
                pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..chunk.index_count, 0, 0..1);
            }
            pass.set_pipeline(&ctx.clear);
            for chunk in &cached.clear_chunks {
                pass.set_bind_group(1, &chunk.texture_group, &[]);
                pass.set_vertex_buffer(0, chunk.vertices.slice(..));
                pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..chunk.index_count, 0, 0..1);
            }
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            extent,
        );
        ctx.queue.submit([encoder.finish()]);

        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("the GPU did not finish: {e}"))?;
        rx.recv()
            .map_err(|_| "the GPU readback was dropped".to_string())?
            .map_err(|e| format!("could not read the picture back: {e}"))?;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        {
            let mapped = readback
                .slice(..)
                .get_mapped_range()
                .map_err(|e| format!("could not read the picture back: {e}"))?;
            for row in mapped.chunks(padded as usize) {
                rgba.extend_from_slice(&row[..row_bytes as usize]);
            }
        }
        readback.unmap();
        let big = Image {
            width: w,
            height: h,
            rgba,
        };
        Ok(big.into_straight_alpha(ssaa))
    }
}

#[cfg(test)]
mod atlas_reuse_tests {
    use super::*;
    use crate::mesh::TextureAtlas;
    use cantera_core::model::RenderLayer;
    use std::sync::Arc;

    #[test]
    fn sharing_identical_synthetic_atlases_preserves_cpu_pixels() {
        use cantera_world::{IBox, IVec3};
        let quad = FreeQuad {
            corners: [
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 0.0, 2.0],
                [0.0, 0.0, 2.0],
            ],
            normal: [0.0, 1.0, 0.0],
            rgba: [255; 4],
            layer: RenderLayer::Solid,
            ao: [3; 4],
            emission: 0,
        };
        let texture = || TextureQuad {
            atlas: Arc::new(TextureAtlas {
                side: 2,
                rgba: vec![
                    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
                ],
            }),
            uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            tint: [255; 4],
            repeat_rect: None,
        };
        let a = texture();
        let b = texture();
        let cam = crate::view::camera(
            &crate::view::View::Top,
            &IBox::new(IVec3::ZERO, IVec3::splat(2)),
            32,
            32,
        );
        let quads = [&quad, &quad];
        let opts = Options {
            background: [0, 0, 0, 255],
            ssaa: 1,
            ..Options::default()
        };
        let before = crate::raster::render_cpu(&quads, &[Some(&a), Some(&b)], &cam, &opts);
        let after = crate::raster::render_cpu(&quads, &[Some(&a), Some(&a)], &cam, &opts);
        assert_eq!(before, after);
    }

    #[test]
    fn equal_atlases_from_distinct_sections_share_one_gpu_chunk() {
        let Ok(ctx) = create_context() else { return };
        let quad = FreeQuad {
            corners: [[0.0; 3]; 4],
            normal: [0.0, 1.0, 0.0],
            rgba: [255; 4],
            layer: RenderLayer::Translucent,
            ao: [3; 4],
            emission: 0,
        };
        let texture = || TextureQuad {
            atlas: Arc::new(TextureAtlas {
                side: 2,
                rgba: vec![255; 16],
            }),
            uv: [[0.0; 2]; 4],
            tint: [255; 4],
            repeat_rect: None,
        };
        let a = texture();
        let b = texture();
        let chunks = upload(&ctx, &[(&quad, Some(&a)), (&quad, Some(&b))]);
        assert_eq!(chunks.len(), 1);
    }
}

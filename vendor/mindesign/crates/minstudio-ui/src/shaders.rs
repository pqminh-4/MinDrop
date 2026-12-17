use crate::theme::StudioTheme;
use bytemuck::{Pod, Zeroable};
use iced::wgpu;
use iced::widget::container;
use iced::widget::shader::{self, Viewport};
use iced::{mouse, Background, Element, Length, Rectangle};

/// Real GPU `wgpu` WGSL Volumetric Multi-Layer Aurora shader (Flowing Ribbons, 3 Volumetric Orbs,
/// Prismatic Caustic Highlight, and Anti-banding grain at 60-120 FPS).
///
/// Automatically degrades to a crisp solid surface in `ThemeMode::OpticalLite`.
#[derive(Debug, Clone, Copy)]
pub struct AuroraBackdropShader {
    pub theme: StudioTheme,
    pub time_sec: f32,
}

pub fn aurora_backdrop<'a, Message: 'a>(theme: StudioTheme) -> Element<'a, Message> {
    aurora_backdrop_animated(theme, 0.0)
}

pub fn aurora_backdrop_animated<'a, Message: 'a>(
    theme: StudioTheme,
    time_sec: f32,
) -> Element<'a, Message> {
    if theme.is_lite {
        return container(iced::widget::Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(theme.canvas)),
                ..Default::default()
            })
            .into();
    }

    iced::widget::Shader::new(AuroraBackdropShader { theme, time_sec })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct AuroraUniforms {
    resolution: [f32; 2],
    time: f32,
    grain: f32,
    bg_base: [f32; 4],
    lobe1_color: [f32; 4],
    lobe2_color: [f32; 4],
    lobe3_color: [f32; 4],
    flags: [f32; 4], // x: is_dark (1.0/0.0), y: ribbon_strength
}

#[derive(Debug)]
pub struct AuroraPrimitive {
    uniforms: AuroraUniforms,
}

pub struct AuroraPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

const WGSL_SRC: &str = r#"
struct Uniforms {
    resolution: vec2<f32>,
    time: f32,
    grain: f32,
    bg_base: vec4<f32>,
    lobe1_color: vec4<f32>,
    lobe2_color: vec4<f32>,
    lobe3_color: vec4<f32>,
    flags: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>( 3.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let p = positions[idx];
    var out: VertexOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn radial_lobe(uv: vec2<f32>, center: vec2<f32>, radii: vec2<f32>) -> f32 {
    let d = (uv - center) / radii;
    return exp(-dot(d, d) * 1.85);
}

fn aurora_ribbon(uv: vec2<f32>, t: f32, y_offset: f32, freq: f32, thickness: f32) -> f32 {
    let wave = sin(uv.x * freq + t * 0.45) * 0.11 + cos(uv.x * (freq * 1.7) - t * 0.30) * 0.06;
    let dist = abs(uv.y - (y_offset + wave + (uv.x - 0.5) * 0.22));
    return exp(-(dist * dist) / (thickness * thickness));
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let t = u.time;
    let is_dark = u.flags.x;
    let ribbon_str = u.flags.y;

    // 1. Three deep volumetric aurora orbs with slow organic drift
    let c1 = vec2<f32>(0.16 + sin(t * 0.22) * 0.04, 0.16 + cos(t * 0.18) * 0.04);
    let c2 = vec2<f32>(0.84 + cos(t * 0.19) * 0.04, 0.22 + sin(t * 0.25) * 0.04);
    let c3 = vec2<f32>(0.50 + sin(t * 0.16) * 0.05, 0.90 + cos(t * 0.21) * 0.03);

    let w1 = radial_lobe(uv, c1, vec2<f32>(0.54, 0.46));
    let w2 = radial_lobe(uv, c2, vec2<f32>(0.52, 0.48));
    let w3 = radial_lobe(uv, c3, vec2<f32>(0.68, 0.44));

    // 2. Flowing silk aurora ribbons (primary & counter-ribbon)
    let r1 = aurora_ribbon(uv, t, 0.28, 3.6, 0.18);
    let r2 = aurora_ribbon(vec2<f32>(1.0 - uv.x, uv.y), t * 0.8 + 1.4, 0.66, 2.9, 0.22);

    var col = u.bg_base.rgb;
    if (is_dark > 0.5) {
        // Screen-like luminous additive blend on obsidian depth
        col = col + u.lobe1_color.rgb * (w1 * u.lobe1_color.a);
        col = col + u.lobe2_color.rgb * (w2 * u.lobe2_color.a);
        col = col + u.lobe3_color.rgb * (w3 * u.lobe3_color.a);
        let ribbon_mix1 = mix(u.lobe1_color.rgb, u.lobe2_color.rgb, uv.x);
        let ribbon_mix2 = mix(u.lobe2_color.rgb, u.lobe3_color.rgb, uv.x);
        col = col + ribbon_mix1 * (r1 * ribbon_str);
        col = col + ribbon_mix2 * (r2 * ribbon_str * 0.78);
        // Subtle specular caustic zenith glow
        let zenith = radial_lobe(uv, vec2<f32>(0.50, 0.0), vec2<f32>(0.65, 0.24));
        col = col + vec3<f32>(0.90, 0.96, 1.0) * (zenith * 0.08);
    } else {
        // Crystal pearl pastel volumetric blending
        col = mix(col, u.lobe1_color.rgb, clamp(w1 * u.lobe1_color.a, 0.0, 0.72));
        col = mix(col, u.lobe2_color.rgb, clamp(w2 * u.lobe2_color.a, 0.0, 0.68));
        col = mix(col, u.lobe3_color.rgb, clamp(w3 * u.lobe3_color.a, 0.0, 0.56));
        let ribbon_mix = mix(u.lobe1_color.rgb, u.lobe2_color.rgb, uv.x);
        col = mix(col, ribbon_mix, clamp(r1 * ribbon_str, 0.0, 0.36));
        col = mix(col, u.lobe3_color.rgb, clamp(r2 * ribbon_str * 0.7, 0.0, 0.26));
    }

    let n = (hash12(in.pos.xy) - 0.5) * u.grain;
    col = clamp(col + vec3<f32>(n), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(col, 1.0);
}
"#;

impl shader::Pipeline for AuroraPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("MinStudio Volumetric Aurora Ribbons WGSL Shader"),
            source: wgpu::ShaderSource::Wgsl(WGSL_SRC.into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("MinStudio Aurora Uniforms v2"),
            size: std::mem::size_of::<AuroraUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("MinStudio Aurora Bind Group Layout v2"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MinStudio Aurora Bind Group v2"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("MinStudio Aurora Pipeline Layout v2"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("MinStudio Aurora Render Pipeline v2"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview: None,
            cache: None,
        });

        Self {
            pipeline,
            uniform_buffer,
            bind_group,
        }
    }
}

impl shader::Primitive for AuroraPrimitive {
    type Pipeline = AuroraPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &Viewport,
    ) {
        queue.write_buffer(&pipeline.uniform_buffer, 0, bytemuck::bytes_of(&self.uniforms));
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &pipeline.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

impl<Message> shader::Program<Message> for AuroraBackdropShader {
    type State = ();
    type Primitive = AuroraPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        let p = self.theme.palette;
        let (a1, a2, a3, ribbon_str, grain, is_dark) = if p.surface.is_dark {
            (0.46, 0.40, 0.34, 0.24, 0.011, 1.0)
        } else {
            (0.36, 0.30, 0.24, 0.22, 0.005, 0.0)
        };
        let uniforms = AuroraUniforms {
            resolution: [bounds.width.max(1.0), bounds.height.max(1.0)],
            time: self.time_sec,
            grain,
            bg_base: p.surface.canvas.to_array(),
            lobe1_color: p.accent_from.with_alpha(a1).to_array(),
            lobe2_color: p.accent_to.with_alpha(a2).to_array(),
            lobe3_color: p.accent_lobe3.with_alpha(a3).to_array(),
            flags: [is_dark, ribbon_str, 0.0, 0.0],
        };
        AuroraPrimitive { uniforms }
    }
}

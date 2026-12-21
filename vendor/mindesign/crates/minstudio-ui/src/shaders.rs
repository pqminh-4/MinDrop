use crate::theme::StudioTheme;
use bytemuck::{Pod, Zeroable};
use iced::wgpu;
use iced::widget::container;
use iced::widget::shader::{self, Viewport};
use iced::{Background, Element, Length, Rectangle, mouse};
use minstudio_tokens::VISION_GLASS_SPEC;

/// Real GPU `wgpu` WGSL Volumetric Aurora & VisionOS Frosted Translucent Veil shader.
///
/// - In `VisionGlass` / `VisionGlassLight` with DWM Acrylic active: renders a translucent frosted
///   tint veil (`alpha ~ 0.34–0.48`) + ultra-subtle Signature Aurora glow (`~14–15%`) + interactive
///   cursor-reactive Fresnel Gaze Spotlight so the real OS desktop & windows shine through cleanly.
/// - In `ObsidianAurora` / `LuminousPearl`: renders full opaque volumetric aurora ribbons (v2 parity).
/// - In `OpticalLite`: degrades to a zero-shader crisp solid container.
#[derive(Debug, Clone, Copy)]
pub struct AuroraBackdropShader {
    pub theme: StudioTheme,
    pub time_sec: f32,
    pub cursor_norm: [f32; 2],
}

pub fn aurora_backdrop<'a, Message: 'a>(theme: StudioTheme) -> Element<'a, Message> {
    vision_backdrop(theme, 0.0, [-1.0, -1.0])
}

pub fn aurora_backdrop_animated<'a, Message: 'a>(
    theme: StudioTheme,
    time_sec: f32,
) -> Element<'a, Message> {
    vision_backdrop(theme, time_sec, [-1.0, -1.0])
}

/// Primary MinDesign v3 backdrop supporting VisionOS see-through DWM Acrylic veil + Cursor Gaze Spotlight.
pub fn vision_backdrop<'a, Message: 'a>(
    theme: StudioTheme,
    time_sec: f32,
    cursor_norm: [f32; 2],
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

    iced::widget::Shader::new(AuroraBackdropShader {
        theme,
        time_sec,
        cursor_norm,
    })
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
    cursor: [f32; 2],
    base_alpha: f32,
    veil_alpha: f32,
    bg_base: [f32; 4],
    lobe1_color: [f32; 4],
    lobe2_color: [f32; 4],
    lobe3_color: [f32; 4],
    // x: is_dark (1/0), y: ribbon_strength, z: is_translucent (1/0), w: gaze_intensity
    flags: [f32; 4],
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
    cursor: vec2<f32>,
    base_alpha: f32,
    veil_alpha: f32,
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
    let is_translucent = u.flags.z;
    let gaze_intensity = u.flags.w;

    // 1. Three slow-drifting volumetric aurora orbs
    let c1 = vec2<f32>(0.16 + sin(t * 0.22) * 0.04, 0.16 + cos(t * 0.18) * 0.04);
    let c2 = vec2<f32>(0.84 + cos(t * 0.19) * 0.04, 0.22 + sin(t * 0.25) * 0.04);
    let c3 = vec2<f32>(0.50 + sin(t * 0.16) * 0.05, 0.90 + cos(t * 0.21) * 0.03);

    let w1 = radial_lobe(uv, c1, vec2<f32>(0.54, 0.46));
    let w2 = radial_lobe(uv, c2, vec2<f32>(0.52, 0.48));
    let w3 = radial_lobe(uv, c3, vec2<f32>(0.68, 0.44));

    // 2. Flowing silk aurora ribbons
    let r1 = aurora_ribbon(uv, t, 0.28, 3.6, 0.18);
    let r2 = aurora_ribbon(vec2<f32>(1.0 - uv.x, uv.y), t * 0.8 + 1.4, 0.66, 2.9, 0.22);

    // 3. Interactive VisionOS Cursor Fresnel Gaze Spotlight
    var gaze = 0.0;
    if (u.cursor.x >= 0.0 && u.cursor.y >= 0.0) {
        let aspect = u.resolution.x / max(u.resolution.y, 1.0);
        let delta = vec2<f32>((uv.x - u.cursor.x) * aspect, uv.y - u.cursor.y);
        gaze = exp(-dot(delta, delta) / 0.115) * gaze_intensity;
    }

    var col = u.bg_base.rgb;
    var out_alpha = 1.0;

    if (is_translucent > 0.5) {
        // VisionOS Frosted Translucent Mode: delicate Signature Aurora veil over Win11 DWM Acrylic
        let signature_energy = clamp(w1 * 0.55 + w2 * 0.48 + w3 * 0.36 + r1 * 0.42 + r2 * 0.30, 0.0, 1.0);
        let signature_tint = mix(
            mix(u.lobe1_color.rgb, u.lobe2_color.rgb, uv.x),
            u.lobe3_color.rgb,
            clamp(uv.y * 0.65, 0.0, 1.0)
        );
        let zenith = radial_lobe(uv, vec2<f32>(0.50, 0.0), vec2<f32>(0.72, 0.22));
        let top_rim = smoothstep(0.06, 0.0, uv.y) * 0.22;

        if (is_dark > 0.5) {
            col = mix(col, signature_tint, signature_energy * 0.42);
            col = col + vec3<f32>(0.92, 0.97, 1.0) * (zenith * 0.09 + top_rim + gaze);
            col = col + signature_tint * (gaze * 0.35);
        } else {
            col = mix(col, signature_tint, signature_energy * 0.28);
            col = col + vec3<f32>(1.0, 1.0, 1.0) * (zenith * 0.16 + top_rim * 0.7 + gaze * 0.85);
        }

        out_alpha = clamp(
            u.base_alpha + signature_energy * u.veil_alpha + gaze * 0.12 + top_rim * 0.15,
            0.0,
            1.0
        );
    } else if (is_dark > 0.5) {
        // Obsidian Aurora (v2 Opaque)
        col = col + u.lobe1_color.rgb * (w1 * u.lobe1_color.a);
        col = col + u.lobe2_color.rgb * (w2 * u.lobe2_color.a);
        col = col + u.lobe3_color.rgb * (w3 * u.lobe3_color.a);
        let ribbon_mix1 = mix(u.lobe1_color.rgb, u.lobe2_color.rgb, uv.x);
        let ribbon_mix2 = mix(u.lobe2_color.rgb, u.lobe3_color.rgb, uv.x);
        col = col + ribbon_mix1 * (r1 * ribbon_str);
        col = col + ribbon_mix2 * (r2 * ribbon_str * 0.78);
        let zenith = radial_lobe(uv, vec2<f32>(0.50, 0.0), vec2<f32>(0.65, 0.24));
        col = col + vec3<f32>(0.90, 0.96, 1.0) * (zenith * 0.08 + gaze * 0.65);
    } else {
        // Luminous Pearl (v2 Opaque)
        col = mix(col, u.lobe1_color.rgb, clamp(w1 * u.lobe1_color.a, 0.0, 0.72));
        col = mix(col, u.lobe2_color.rgb, clamp(w2 * u.lobe2_color.a, 0.0, 0.68));
        col = mix(col, u.lobe3_color.rgb, clamp(w3 * u.lobe3_color.a, 0.0, 0.56));
        let ribbon_mix = mix(u.lobe1_color.rgb, u.lobe2_color.rgb, uv.x);
        col = mix(col, ribbon_mix, clamp(r1 * ribbon_str, 0.0, 0.36));
        col = mix(col, u.lobe3_color.rgb, clamp(r2 * ribbon_str * 0.7, 0.0, 0.26));
        col = col + vec3<f32>(1.0, 1.0, 1.0) * (gaze * 0.55);
    }

    let n = (hash12(in.pos.xy) - 0.5) * u.grain;
    col = clamp(col + vec3<f32>(n), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(col, out_alpha);
}
"#;

impl shader::Pipeline for AuroraPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("MinStudio VisionOS Frosted & Aurora WGSL Shader v3"),
            source: wgpu::ShaderSource::Wgsl(WGSL_SRC.into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("MinStudio Vision Aurora Uniforms v3"),
            size: std::mem::size_of::<AuroraUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("MinStudio Vision Aurora Bind Group Layout v3"),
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
            label: Some("MinStudio Vision Aurora Bind Group v3"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("MinStudio Vision Aurora Pipeline Layout v3"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("MinStudio Vision Aurora Render Pipeline v3"),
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
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
        queue.write_buffer(
            &pipeline.uniform_buffer,
            0,
            bytemuck::bytes_of(&self.uniforms),
        );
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
        let is_dark = p.surface.is_dark;
        let is_translucent = self.theme.is_translucent;

        let (a1, a2, a3, ribbon_str, grain) = if is_dark {
            (0.46, 0.40, 0.34, 0.24, 0.011)
        } else {
            (0.36, 0.30, 0.24, 0.22, 0.005)
        };

        let frost = self.theme.glass.backdrop_frost.clamp(0.0, 1.0);

        let (base_alpha, veil_alpha) = if !is_translucent {
            (1.0, 0.0)
        } else if self.theme.backdrop_active {
            if is_dark {
                // Airier see-through default (~0.15 at frost=0.24; down to 0.05 ultra-clear, up to 0.49 frosted)
                (0.05 + frost * 0.44, 0.04 + frost * 0.14)
            } else {
                // Light frosted see-through (~0.22 at frost=0.24; down to 0.10 ultra-clear, up to 0.60 frosted)
                (0.10 + frost * 0.50, 0.04 + frost * 0.13)
            }
        } else if is_dark {
            (
                VISION_GLASS_SPEC.fallback_tint_alpha_dark,
                VISION_GLASS_SPEC.aurora_veil_alpha_dark * 1.4,
            )
        } else {
            (
                VISION_GLASS_SPEC.fallback_tint_alpha_light,
                VISION_GLASS_SPEC.aurora_veil_alpha_light * 1.4,
            )
        };

        let gaze_intensity = if is_dark {
            VISION_GLASS_SPEC.gaze_intensity_dark
        } else {
            VISION_GLASS_SPEC.gaze_intensity_light
        };

        let bg_color = if is_translucent {
            p.surface.window_backdrop.with_alpha(1.0)
        } else {
            p.surface.canvas
        };

        let uniforms = AuroraUniforms {
            resolution: [bounds.width.max(1.0), bounds.height.max(1.0)],
            time: self.time_sec,
            grain,
            cursor: self.cursor_norm,
            base_alpha,
            veil_alpha,
            bg_base: bg_color.to_array(),
            lobe1_color: p.accent_from.with_alpha(a1).to_array(),
            lobe2_color: p.accent_to.with_alpha(a2).to_array(),
            lobe3_color: p.accent_lobe3.with_alpha(a3).to_array(),
            flags: [
                if is_dark { 1.0 } else { 0.0 },
                ribbon_str,
                if is_translucent { 1.0 } else { 0.0 },
                gaze_intensity,
            ],
        };
        AuroraPrimitive { uniforms }
    }
}

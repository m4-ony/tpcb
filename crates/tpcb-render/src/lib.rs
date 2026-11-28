pub mod camera;
pub mod mesh;
pub mod picking;

use std::collections::HashMap;
use bytemuck::{Pod, Zeroable};
use egui_wgpu::RenderState;
use glam::{Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

pub use camera::OrbitCamera;
pub use mesh::{
    CpuMesh, CpuModel, PERFBOARD_HALF_X, PERFBOARD_HALF_Z, PERFBOARD_PITCH, TextureData, Vertex3D,
    generate_perfboard_cell_texture,
};
pub use picking::{
    Aabb3D, PickTarget, can_place_component, collect_scene_hitboxes, pick_scene, ray_plane_y,
    snap_perfboard_hole, snap_perfboard_hole_coords,
};

struct GpuSubMesh {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
    texture_index: Option<usize>,
}

struct GpuBoardModel {
    submeshes: Vec<GpuSubMesh>,
    textures: Vec<wgpu::BindGroup>,
}

use tpcb_core::{AssetRegistry, PinAnalysis, PinUsageStatus, Project, SimType, WireEndpoint};
use tpcb_sim::SimEngine;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    eye_pos: [f32; 4],
}

pub struct SceneRenderParams<'a> {
    pub project: &'a Project,
    pub registry: &'a AssetRegistry,
    pub sim: &'a SimEngine,
    pub pin_analysis: &'a PinAnalysis,
    pub hovered: Option<&'a PickTarget>,
    pub selected_component: Option<u64>,
    pub selected_board_pin: Option<u32>,
    pub selected_wire: Option<u64>,
    pub pending_wire_start: Option<&'a WireEndpoint>,
    pub cursor_world_on_plane: Option<Vec3>,
    pub pulse_phase: f32,
}

pub struct ViewportRenderer {
    pipeline: wgpu::RenderPipeline,
    cam_buffer: wgpu::Buffer,
    cam_bind_group: wgpu::BindGroup,
    tex_bind_group_layout: wgpu::BindGroupLayout,
    white_bind_group: wgpu::BindGroup,
    perfboard_bind_group: wgpu::BindGroup,
    perfboard_vbuf: wgpu::Buffer,
    perfboard_ibuf: wgpu::Buffer,
    perfboard_index_count: u32,
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    egui_tex_id: egui::TextureId,
    size: [u32; 2],
    board_gpu_cache: HashMap<String, GpuBoardModel>,
    comp_mesh_cache: HashMap<String, CpuMesh>,
}

impl ViewportRenderer {
    pub fn new(render_state: &RenderState, registry: &AssetRegistry) -> Self {
        let device = &render_state.device;
        let queue = &render_state.queue;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tpcb_3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let cam_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tpcb_cam_uniform"),
            contents: bytemuck::bytes_of(&CameraUniform {
                view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                eye_pos: [0.0, 0.1, 0.1, 1.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tpcb_cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let tex_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("tpcb_tex_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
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

        let cam_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tpcb_cam_bg"),
            layout: &cam_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buffer.as_entire_binding(),
            }],
        });

        let white_tex = TextureData {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        };
        let white_bind_group = create_texture_bind_group(
            device,
            queue,
            &tex_bind_group_layout,
            &white_tex,
            wgpu::AddressMode::ClampToEdge,
            "tpcb_white_tex",
        );

        let perf_tex = generate_perfboard_cell_texture();
        let perfboard_bind_group = create_texture_bind_group(
            device,
            queue,
            &tex_bind_group_layout,
            &perf_tex,
            wgpu::AddressMode::Repeat,
            "tpcb_perfboard_tex",
        );

        let perf_mesh = CpuMesh::build_perfboard_top_surface();
        let perfboard_vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tpcb_perfboard_vbuf"),
            contents: bytemuck::cast_slice(&perf_mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let perfboard_ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tpcb_perfboard_ibuf"),
            contents: bytemuck::cast_slice(&perf_mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let perfboard_index_count = perf_mesh.indices.len() as u32;

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tpcb_3d_pipeline_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(&tex_bind_group_layout)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3D>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3,
                1 => Float32x3,
                2 => Float32x4,
                3 => Float32x4,
                4 => Float32x2
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tpcb_3d_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let initial_size = [960, 600];
        let (color_texture, color_view, depth_texture, depth_view) =
            create_viewport_targets(device, initial_size[0], initial_size[1]);

        let egui_tex_id = render_state
            .renderer
            .write()
            .register_native_texture(device, &color_view, wgpu::FilterMode::Linear);

        let mut renderer = Self {
            pipeline,
            cam_buffer,
            cam_bind_group,
            tex_bind_group_layout,
            white_bind_group,
            perfboard_bind_group,
            perfboard_vbuf,
            perfboard_ibuf,
            perfboard_index_count,
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            egui_tex_id,
            size: initial_size,
            board_gpu_cache: HashMap::new(),
            comp_mesh_cache: HashMap::new(),
        };
        renderer.preload_assets(device, queue, registry);
        renderer
    }

    pub fn preload_assets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        registry: &AssetRegistry,
    ) {
        for (id, bytes) in &registry.board_models {
            if self.board_gpu_cache.contains_key(id) {
                continue;
            }
            if let Ok(mut model) = CpuModel::load_glb_bytes(bytes) {
                let target_len = if id == "arduino-uno" { 0.0686 } else { 0.0520 };
                model.normalize_to_board_footprint(target_len);

                let textures: Vec<wgpu::BindGroup> = model
                    .textures
                    .iter()
                    .enumerate()
                    .map(|(i, tex)| {
                        create_texture_bind_group(
                            device,
                            queue,
                            &self.tex_bind_group_layout,
                            tex,
                            wgpu::AddressMode::ClampToEdge,
                            &format!("board_{id}_tex_{i}"),
                        )
                    })
                    .collect();

                let submeshes: Vec<GpuSubMesh> = model
                    .submeshes
                    .iter()
                    .filter(|s| !s.indices.is_empty())
                    .map(|s| GpuSubMesh {
                        vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some(&format!("board_{id}_vbuf")),
                            contents: bytemuck::cast_slice(&s.vertices),
                            usage: wgpu::BufferUsages::VERTEX,
                        }),
                        ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some(&format!("board_{id}_ibuf")),
                            contents: bytemuck::cast_slice(&s.indices),
                            usage: wgpu::BufferUsages::INDEX,
                        }),
                        index_count: s.indices.len() as u32,
                        texture_index: s.texture_index,
                    })
                    .collect();

                self.board_gpu_cache
                    .insert(id.clone(), GpuBoardModel { submeshes, textures });
            }
        }
        for (id, bytes) in &registry.component_models {
            if !self.comp_mesh_cache.contains_key(id)
                && let Ok(mesh) = CpuMesh::load_glb_bytes(bytes)
            {
                self.comp_mesh_cache.insert(id.clone(), mesh);
            }
        }
    }

    pub fn texture_id(&self) -> egui::TextureId {
        self.egui_tex_id
    }

    pub fn render_frame(
        &mut self,
        render_state: &RenderState,
        target_px: [u32; 2],
        camera: &OrbitCamera,
        params: &SceneRenderParams<'_>,
    ) {
        let w = target_px[0].clamp(64, 4096);
        let h = target_px[1].clamp(64, 4096);

        if self.size != [w, h] {
            let (ct, cv, dt, dv) = create_viewport_targets(&render_state.device, w, h);
            self.color_texture = ct;
            self.color_view = cv;
            self.depth_texture = dt;
            self.depth_view = dv;
            self.size = [w, h];
            render_state
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
                    &render_state.device,
                    &self.color_view,
                    wgpu::FilterMode::Linear,
                    self.egui_tex_id,
                );
        }

        let aspect = (w as f32) / (h as f32);
        let eye = camera.eye_position();
        let cam_u = CameraUniform {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            eye_pos: [eye.x, eye.y, eye.z, 1.0],
        };
        render_state
            .queue
            .write_buffer(&self.cam_buffer, 0, bytemuck::bytes_of(&cam_u));

        let batch = self.build_scene_batch(params);

        let vbuf = if !batch.vertices.is_empty() {
            Some(
                render_state
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tpcb_frame_vbuf"),
                        contents: bytemuck::cast_slice(&batch.vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        } else {
            None
        };
        let ibuf = if !batch.indices.is_empty() {
            Some(
                render_state
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tpcb_frame_ibuf"),
                        contents: bytemuck::cast_slice(&batch.indices),
                        usage: wgpu::BufferUsages::INDEX,
                    }),
            )
        } else {
            None
        };

        let mut encoder =
            render_state
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("tpcb_3d_encoder"),
                });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tpcb_3d_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.085,
                            g: 0.088,
                            b: 0.095,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &self.cam_bind_group, &[]);

            // Pass 1: Interactive Black/Silver 2.54mm Perfboard surface
            rpass.set_bind_group(1, &self.perfboard_bind_group, &[]);
            rpass.set_vertex_buffer(0, self.perfboard_vbuf.slice(..));
            rpass.set_index_buffer(self.perfboard_ibuf.slice(..), wgpu::IndexFormat::Uint32);
            rpass.draw_indexed(0..self.perfboard_index_count, 0, 0..1);

            // Pass 2: Static GPU-cached multi-material / multi-texture board model (0 bytes/frame upload!)
            if let Some(gpu_board) = self.board_gpu_cache.get(&params.project.scene.board_id) {
                for sub in &gpu_board.submeshes {
                    let bg = sub
                        .texture_index
                        .and_then(|idx| gpu_board.textures.get(idx))
                        .unwrap_or(&self.white_bind_group);
                    rpass.set_bind_group(1, bg, &[]);
                    rpass.set_vertex_buffer(0, sub.vbuf.slice(..));
                    rpass.set_index_buffer(sub.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..sub.index_count, 0, 0..1);
                }
            }

            // Pass 3: Perfboard frame, dynamic components, pins, and 3D spline wires
            if let (Some(vb), Some(ib)) = (&vbuf, &ibuf) {
                rpass.set_bind_group(1, &self.white_bind_group, &[]);
                rpass.set_vertex_buffer(0, vb.slice(..));
                rpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..(batch.indices.len() as u32), 0, 0..1);
            }
        }

        render_state.queue.submit(std::iter::once(encoder.finish()));
    }

    fn build_scene_batch(&self, p: &SceneRenderParams<'_>) -> CpuMesh {
        let mut scene = CpuMesh::default();

        // Hovered 2.54mm perfboard hole highlight
        let hovered_hole = p.cursor_world_on_plane.and_then(|hit| {
            if hit.x.abs() <= PERFBOARD_HALF_X && hit.z.abs() <= PERFBOARD_HALF_Z {
                Some(Vec3::from_array(snap_perfboard_hole(hit)))
            } else {
                None
            }
        });
        scene.append_perfboard_frame(hovered_hole);

        // Built-in onboard LED indicator on GPIO2 (ESP32) or D13 (Uno)
        let builtin_pin = if p.project.scene.board_id == "arduino-uno" {
            13
        } else {
            2
        };
        if let Some(ps) = p.sim.pin_states.get(&builtin_pin)
            && ps.level > 0.05
        {
            scene.append_box(
                Vec3::new(0.0055, 0.0022, 0.019),
                Vec3::new(0.0008, 0.0004, 0.0005),
                [0.20, 0.65, 1.0, 1.0],
                0.0,
                0.2,
                ps.level * 1.9,
            );
        }

        // 2. Board Pin Anchors
        if let Some(board) = p.registry.board(&p.project.scene.board_id) {
            for pin in &board.pins {
                let Some(anchor) = board.pin_anchor(pin) else {
                    continue;
                };
                let pos = anchor.position();
                let is_hovered = matches!(
                    p.hovered,
                    Some(PickTarget::BoardPin { pin_id, .. }) if *pin_id == pin.id
                );
                let is_selected = p.selected_board_pin == Some(pin.id)
                    || matches!(p.pending_wire_start, Some(WireEndpoint::BoardPin { pin_id }) if *pin_id == pin.id);

                let sim_lvl = p
                    .sim
                    .pin_states
                    .get(&pin.id)
                    .map(|s| s.level)
                    .unwrap_or(0.0);

                let status = p
                    .pin_analysis
                    .board_pins
                    .get(&pin.id)
                    .unwrap_or(&PinUsageStatus::Free);

                let (mut col, mut emissive) = match status {
                    PinUsageStatus::Conflict(_) => ([0.95, 0.22, 0.22, 1.0], 0.9),
                    PinUsageStatus::Used(_) => ([0.28, 0.62, 1.0, 1.0], 0.25),
                    PinUsageStatus::Power => ([0.95, 0.58, 0.18, 1.0], 0.2),
                    PinUsageStatus::Ground => ([0.45, 0.48, 0.54, 1.0], 0.05),
                    PinUsageStatus::Free => ([0.26, 0.80, 0.42, 1.0], 0.12),
                };

                if sim_lvl > 0.05 && !matches!(status, PinUsageStatus::Power) {
                    emissive += sim_lvl * 1.3;
                    col = [0.35, 0.95, 0.65, 1.0];
                }
                if is_hovered || is_selected {
                    col = [1.0, 0.88, 0.28, 1.0];
                    emissive = 1.4;
                }

                let half = if is_hovered || is_selected {
                    0.00072
                } else {
                    0.00048
                };
                scene.append_box(pos, Vec3::splat(half), col, 0.2, 0.3, emissive);
            }
        }

        // 3. Placed Components
        for inst in &p.project.scene.components {
            let rot = Quat::from_rotation_y(inst.rotation_deg.to_radians());
            let pos = Vec3::from_array(inst.position);
            let model_mat = Mat4::from_rotation_translation(rot, pos);

            let sim_state = p.sim.component_states.get(&inst.instance_id);
            let glow = sim_state.map(|s| (s.glow_color, s.brightness));

            if let Some(comp_mesh) = self.comp_mesh_cache.get(&inst.comp_id) {
                scene.append_transformed(comp_mesh, model_mat, glow);
            }

            if let Some(def) = p.registry.component(&inst.comp_id) {
                if def.sim.kind == SimType::Servo
                    && let Some(st) = sim_state
                {
                    let horn_rot =
                        rot * Quat::from_rotation_y((st.servo_angle_deg - 90.0).to_radians());
                    let pivot = pos + rot * Vec3::new(-0.0052, 0.0215, 0.0);
                    let mut horn = CpuMesh::default();
                    horn.append_box(
                        Vec3::new(0.0045, 0.0, 0.0),
                        Vec3::new(0.0065, 0.0007, 0.0016),
                        [0.95, 0.95, 0.97, 1.0],
                        0.1,
                        0.3,
                        0.2,
                    );
                    scene.append_transformed(
                        &horn,
                        Mat4::from_rotation_translation(horn_rot, pivot),
                        None,
                    );
                }

                if p.selected_component == Some(inst.instance_id) {
                    scene.append_box(
                        pos + Vec3::Y * 0.00025,
                        Vec3::new(0.0075, 0.0002, 0.0075),
                        [0.28, 0.52, 0.88, 0.85],
                        0.1,
                        0.4,
                        0.65,
                    );
                }

                for cpin in &def.pins {
                    if let Some(anchor) = def.pin_anchor(cpin) {
                        let wp = inst.world_pin_pos(anchor.position());
                        let hovered = matches!(
                            p.hovered,
                            Some(PickTarget::ComponentPin { instance_id, pin_id, .. })
                            if *instance_id == inst.instance_id && pin_id == &cpin.id
                        );
                        let pending = matches!(
                            p.pending_wire_start,
                            Some(WireEndpoint::ComponentPin { instance_id, pin_id })
                            if *instance_id == inst.instance_id && pin_id == &cpin.id
                        );
                        let (pcol, pem) = if hovered || pending {
                            ([1.0, 0.88, 0.25, 1.0], 1.4)
                        } else {
                            ([0.35, 0.78, 0.98, 1.0], 0.25)
                        };
                        let h = if hovered || pending { 0.00072 } else { 0.00046 };
                        scene.append_box(wp, Vec3::splat(h), pcol, 0.3, 0.3, pem);
                    }
                }
            }
        }

        // 4. 3D Cylindrical Dupont Wires with Perfboard Solder Bridges & Hitbox Obstacle Avoidance
        let obstacles = collect_scene_hitboxes(p.project);
        for wire in &p.project.scene.wires {
            if let (Some((a_pad, a_plug)), Some((b_pad, b_plug))) = (
                resolve_wire_plug(&wire.from, p.project, p.registry),
                resolve_wire_plug(&wire.to, p.project, p.registry),
            ) {
                if (a_plug - a_pad).length() > 0.0005 {
                    scene.append_solder_bridge(a_pad, a_plug);
                }
                if (b_plug - b_pad).length() > 0.0005 {
                    scene.append_solder_bridge(b_pad, b_plug);
                }
                let sig = p.sim.active_wires.get(&wire.id).copied().unwrap_or(0.0);
                let sel = p.selected_wire == Some(wire.id);
                scene.append_spline_wire(a_plug, b_plug, wire.color, sig, p.pulse_phase, sel, &obstacles);
            }
        }

        // 5. Live Pending Wire Preview
        if let Some(start_ep) = p.pending_wire_start
            && let Some((start_pad, start_plug)) = resolve_wire_plug(start_ep, p.project, p.registry)
        {
            if (start_plug - start_pad).length() > 0.0005 {
                scene.append_solder_bridge(start_pad, start_plug);
            }
            let end_pos = match p.hovered {
                Some(PickTarget::BoardPin { world_pos, .. })
                | Some(PickTarget::ComponentPin { world_pos, .. }) => Some(*world_pos),
                _ => hovered_hole.or_else(|| p.cursor_world_on_plane.map(|v| v + Vec3::Y * 0.001)),
            };
            if let Some(end_p) = end_pos {
                scene.append_spline_wire(
                    start_plug,
                    end_p,
                    [0.98, 0.82, 0.25],
                    0.8,
                    p.pulse_phase,
                    true,
                    &obstacles,
                );
            }
        }

        scene
    }
}

/// Resolves `(lead_pad_pos, dupont_plug_pos)` for a wire endpoint.
/// For through-hole component pins sitting flush on the perfboard (`y < 1.5mm`),
/// shifts the Dupont plug cleanly by 2.54mm (1 hole) along the pin's outward normal
/// so the connector never clips through the component dome, connected by a silver solder bridge.
fn resolve_wire_plug(
    ep: &WireEndpoint,
    project: &Project,
    registry: &AssetRegistry,
) -> Option<(Vec3, Vec3)> {
    let pad = project.scene.endpoint_world_pos(ep, registry)?;
    if let WireEndpoint::ComponentPin {
        instance_id,
        pin_id,
    } = ep
        && let Some(inst) = project
            .scene
            .components
            .iter()
            .find(|c| c.instance_id == *instance_id)
        && let Some(def) = registry.component(&inst.comp_id)
        && let Some(pin) = def.find_pin(pin_id)
        && let Some(anchor) = def.pin_anchor(pin)
        && anchor.pos[1] < 0.0015
    {
        let rot = Quat::from_rotation_y(inst.rotation_deg.to_radians());
        let mut out_dir = rot * anchor.normal_vec();
        out_dir.y = 0.0;
        let out_dir = if out_dir.length_squared() > 0.01 {
            out_dir.normalize()
        } else {
            Vec3::Z
        };
        let plug = Vec3::new(
            pad.x + out_dir.x * PERFBOARD_PITCH,
            0.0002,
            pad.z + out_dir.z * PERFBOARD_PITCH,
        );
        return Some((pad, plug));
    }
    Some((pad, pad))
}

fn create_texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    tex: &TextureData,
    address_mode: wgpu::AddressMode,
    label: &str,
) -> wgpu::BindGroup {
    let mip_levels = if tex.width.is_power_of_two() && tex.height.is_power_of_two() && tex.width > 1 {
        (tex.width.max(tex.height) as f32).log2().floor() as u32 + 1
    } else {
        1
    };

    let size = wgpu::Extent3d {
        width: tex.width,
        height: tex.height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: mip_levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    // Upload mip 0 and generate box-filtered mipmap chain for razor-sharp anisotropic filtering
    let mut cur_w = tex.width;
    let mut cur_h = tex.height;
    let mut cur_data = tex.rgba.clone();
    for mip in 0..mip_levels {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &cur_data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * cur_w),
                rows_per_image: Some(cur_h),
            },
            wgpu::Extent3d {
                width: cur_w,
                height: cur_h,
                depth_or_array_layers: 1,
            },
        );
        if mip + 1 < mip_levels {
            let next_w = (cur_w / 2).max(1);
            let next_h = (cur_h / 2).max(1);
            let mut next_data = vec![0u8; (next_w * next_h * 4) as usize];
            for y in 0..next_h {
                for x in 0..next_w {
                    let mut sum = [0u32; 4];
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let sx = (x * 2 + dx).min(cur_w - 1);
                            let sy = (y * 2 + dy).min(cur_h - 1);
                            let si = ((sy * cur_w + sx) * 4) as usize;
                            for c in 0..4 {
                                sum[c] += cur_data[si + c] as u32;
                            }
                        }
                    }
                    let di = ((y * next_w + x) * 4) as usize;
                    for c in 0..4 {
                        next_data[di + c] = (sum[c] / 4) as u8;
                    }
                }
            }
            cur_w = next_w;
            cur_h = next_h;
            cur_data = next_data;
        }
    }

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: address_mode,
        address_mode_v: address_mode,
        address_mode_w: address_mode,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: if mip_levels > 1 { 16 } else { 1 },
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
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

fn create_viewport_targets(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (
    wgpu::Texture,
    wgpu::TextureView,
    wgpu::Texture,
    wgpu::TextureView,
) {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tpcb_viewport_color"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tpcb_viewport_depth"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    (color_tex, color_view, depth_tex, depth_view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_all_declarative_glb_assets_and_examples_valid() {
        let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .to_path_buf();

        let assets_dir = workspace_root.join("assets");
        let registry = AssetRegistry::load_or_init(&assets_dir).expect("load_or_init assets");
        assert!(registry.boards.contains_key("esp32-devkit-v1"));
        assert!(registry.boards.contains_key("arduino-uno"));
        assert!(registry.components.len() >= 14);

        for (id, bytes) in &registry.board_models {
            let model = CpuModel::load_glb_bytes(bytes).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(model.total_vertices() > 0, "board {id} has vertices");
            assert!(model.total_indices() > 0, "board {id} has indices");
        }
        for (id, bytes) in &registry.component_models {
            let mesh = CpuMesh::load_glb_bytes(bytes).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!mesh.vertices.is_empty(), "comp {id} has vertices");
            assert!(!mesh.indices.is_empty(), "comp {id} has indices");
        }

        let examples_dir = workspace_root.join("examples");
        Project::starter_blink()
            .save_to_file(examples_dir.join("blink.tpcb"))
            .expect("save blink.tpcb");
        Project::starter_button_led()
            .save_to_file(examples_dir.join("button_led.tpcb"))
            .expect("save button_led.tpcb");
        Project::starter_rgb_pwm()
            .save_to_file(examples_dir.join("rgb_servo_pwm.tpcb"))
            .expect("save rgb_servo_pwm.tpcb");
    }
}

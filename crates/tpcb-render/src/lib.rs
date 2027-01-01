pub mod camera;
pub mod glb_loader;
pub mod mesh;
pub mod models;
pub mod pcb_tex;
pub mod picking;

use std::collections::HashMap;
use bytemuck::{Pod, Zeroable};
use egui_wgpu::RenderState;
use glam::{Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

pub use camera::OrbitCamera;
pub use mesh::{
    CpuMesh, PERFBOARD_BOTTOM_Y, PERFBOARD_PITCH, PERFBOARD_TOP_Y, TextureData, Vertex3D,
    generate_perfboard_cell_texture,
};
pub use picking::{
    Aabb3D, PickTarget, RoutedWire, can_place_component, can_place_wire_endpoint,
    collect_scene_hitboxes, is_through_hole_component_pin, pick_scene, ray_plane_y,
    resolve_wire_plug, route_scene_wires, snap_perfboard_hole, snap_perfboard_hole_coords,
    solder_trace_hitbox,
};

use tpcb_core::{AssetRegistry, PinAnalysis, PinUsageStatus, Project, SimType, WireEndpoint};
use tpcb_sim::SimEngine;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    eye_pos: [f32; 4],
}

struct GpuMeshBuffers {
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    index_count: u32,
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
    pub selected_trace: Option<u64>,
    pub pending_wire_start: Option<&'a WireEndpoint>,
    pub pending_trace_start: Option<(i32, i32, bool)>,
    pub cursor_world_on_plane: Option<Vec3>,
    pub view_from_below: bool,
    pub pulse_phase: f32,
    pub show_hitboxes: bool,
}

struct GpuBoardDraw {
    buffers: GpuMeshBuffers,
    tex_bind_group: Option<wgpu::BindGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewportSlot {
    Main = 0,
    Bottom = 1,
}

struct ViewportTarget {
    cam_buffer: wgpu::Buffer,
    cam_bind_group: wgpu::BindGroup,
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    egui_tex_id: egui::TextureId,
    size: [u32; 2],
}

impl ViewportTarget {
    fn new(
        render_state: &RenderState,
        cam_bgl: &wgpu::BindGroupLayout,
        initial_size: [u32; 2],
        label_prefix: &str,
    ) -> Self {
        let device = &render_state.device;
        let cam_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label_prefix}_cam_uniform")),
            contents: bytemuck::bytes_of(&CameraUniform {
                view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                eye_pos: [0.0, 0.1, 0.1, 1.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let cam_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("{label_prefix}_cam_bg")),
            layout: cam_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buffer.as_entire_binding(),
            }],
        });
        let (color_texture, color_view, depth_texture, depth_view) =
            create_viewport_targets(device, initial_size[0], initial_size[1]);
        let egui_tex_id = render_state
            .renderer
            .write()
            .register_native_texture(device, &color_view, wgpu::FilterMode::Linear);
        Self {
            cam_buffer,
            cam_bind_group,
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            egui_tex_id,
            size: initial_size,
        }
    }
}

pub struct ViewportRenderer {
    pipeline: wgpu::RenderPipeline,
    tex_bgl: wgpu::BindGroupLayout,
    white_bind_group: wgpu::BindGroup,
    perfboard_bind_group: wgpu::BindGroup,
    perfboard_gpu: GpuMeshBuffers,
    perfboard_dims: (u32, u32),
    targets: [ViewportTarget; 2],
    board_gpu_cache: HashMap<String, Vec<GpuBoardDraw>>,
    comp_mesh_cache: HashMap<(String, bool), CpuMesh>,
}

impl ViewportRenderer {
    /// Initializes wgpu pipeline & 512px mipmapped perfboard texture in < 40ms (lazy board caching).
    pub fn new(render_state: &RenderState) -> Self {
        let device = &render_state.device;
        let queue = &render_state.queue;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tpcb_3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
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

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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

        let white_tex = TextureData {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        };
        let white_bind_group = create_texture_bind_group(
            device,
            queue,
            &tex_bgl,
            &white_tex,
            wgpu::AddressMode::ClampToEdge,
            "tpcb_white_tex",
        );

        let perf_tex = generate_perfboard_cell_texture();
        let perfboard_bind_group = create_texture_bind_group(
            device,
            queue,
            &tex_bgl,
            &perf_tex,
            wgpu::AddressMode::Repeat,
            "tpcb_perfboard_tex",
        );

        let perfboard_dims = (50, 36);
        let perf_mesh = CpuMesh::build_perfboard_top_surface(perfboard_dims.0, perfboard_dims.1);
        let perfboard_gpu = upload_cpu_mesh(device, &perf_mesh, "tpcb_perfboard");

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tpcb_3d_pipeline_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(&tex_bgl)],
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

        let targets = [
            ViewportTarget::new(render_state, &cam_bgl, [960, 600], "tpcb_main"),
            ViewportTarget::new(render_state, &cam_bgl, [720, 520], "tpcb_bot"),
        ];

        Self {
            pipeline,
            tex_bgl,
            white_bind_group,
            perfboard_bind_group,
            perfboard_gpu,
            perfboard_dims,
            targets,
            board_gpu_cache: HashMap::new(),
            comp_mesh_cache: HashMap::new(),
        }
    }

    pub fn invalidate_board_cache(&mut self, board_id: &str) {
        self.board_gpu_cache.remove(board_id);
    }

    pub fn texture_id(&self) -> egui::TextureId {
        self.texture_id_for(ViewportSlot::Main)
    }

    pub fn texture_id_for(&self, slot: ViewportSlot) -> egui::TextureId {
        self.targets[slot as usize].egui_tex_id
    }

    pub fn render_frame(
        &mut self,
        render_state: &RenderState,
        target_px: [u32; 2],
        camera: &OrbitCamera,
        params: &SceneRenderParams<'_>,
    ) {
        self.render_frame_slot(ViewportSlot::Main, render_state, target_px, camera, params);
    }

    pub fn render_frame_slot(
        &mut self,
        slot: ViewportSlot,
        render_state: &RenderState,
        target_px: [u32; 2],
        camera: &OrbitCamera,
        params: &SceneRenderParams<'_>,
    ) {
        let w = target_px[0].clamp(64, 4096);
        let h = target_px[1].clamp(64, 4096);
        let slot_idx = slot as usize;

        if self.targets[slot_idx].size != [w, h] {
            let (ct, cv, dt, dv) = create_viewport_targets(&render_state.device, w, h);
            let target = &mut self.targets[slot_idx];
            target.color_texture = ct;
            target.color_view = cv;
            target.depth_texture = dt;
            target.depth_view = dv;
            target.size = [w, h];
            render_state
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
                    &render_state.device,
                    &target.color_view,
                    wgpu::FilterMode::Linear,
                    target.egui_tex_id,
                );
        }

        // Rebuild perfboard quad dynamically whenever user changes custom board size
        let req_dims = (
            params.project.scene.perfboard_cols.clamp(20, 100),
            params.project.scene.perfboard_rows.clamp(16, 80),
        );
        if self.perfboard_dims != req_dims {
            let perf_mesh = CpuMesh::build_perfboard_top_surface(req_dims.0, req_dims.1);
            self.perfboard_gpu = upload_cpu_mesh(&render_state.device, &perf_mesh, "tpcb_perfboard");
            self.perfboard_dims = req_dims;
        }

        // Lazy-upload active board (uses custom .glb override if user provided one, else 1024px silkscreen procedural CAD)
        let board_id = &params.project.scene.board_id;
        if !self.board_gpu_cache.contains_key(board_id) {
            let draws = if let Some(glb_bytes) = params.registry.board_glb_overrides.get(board_id)
                && let Ok(loaded) = glb_loader::load_custom_glb(
                    glb_bytes,
                    Some(if board_id == "arduino-uno" { 0.0686 } else { 0.0520 }),
                )
            {
                let tex_groups: Vec<wgpu::BindGroup> = loaded
                    .textures
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        create_texture_bind_group(
                            &render_state.device,
                            &render_state.queue,
                            &self.tex_bgl,
                            t,
                            wgpu::AddressMode::ClampToEdge,
                            &format!("glb_{board_id}_tex_{i}"),
                        )
                    })
                    .collect();
                loaded
                    .submeshes
                    .into_iter()
                    .map(|sub| GpuBoardDraw {
                        buffers: upload_cpu_mesh(&render_state.device, &sub.mesh, board_id),
                        tex_bind_group: sub.texture_index.and_then(|idx| tex_groups.get(idx).cloned()),
                    })
                    .collect()
            } else {
                let (pcb_quad, hw_mesh) = models::build_board_meshes(board_id);
                let silk_tex = pcb_tex::generate_board_pcb_texture(board_id);
                let silk_bg = create_texture_bind_group(
                    &render_state.device,
                    &render_state.queue,
                    &self.tex_bgl,
                    &silk_tex,
                    wgpu::AddressMode::ClampToEdge,
                    &format!("pcb_silk_{board_id}"),
                );
                vec![
                    GpuBoardDraw {
                        buffers: upload_cpu_mesh(&render_state.device, &pcb_quad, &format!("{board_id}_silk")),
                        tex_bind_group: Some(silk_bg),
                    },
                    GpuBoardDraw {
                        buffers: upload_cpu_mesh(&render_state.device, &hw_mesh, &format!("{board_id}_hw")),
                        tex_bind_group: None,
                    },
                ]
            };
            self.board_gpu_cache.insert(board_id.clone(), draws);
        }

        let aspect = (w as f32) / (h as f32);
        let eye = camera.eye_position();
        let cam_u = CameraUniform {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            eye_pos: [eye.x, eye.y, eye.z, 1.0],
        };
        let target = &self.targets[slot_idx];
        render_state
            .queue
            .write_buffer(&target.cam_buffer, 0, bytemuck::bytes_of(&cam_u));

        let batch = self.build_scene_batch(params);
        let dynamic_gpu = if !batch.indices.is_empty() {
            Some(upload_cpu_mesh(&render_state.device, &batch, "tpcb_frame_dyn"))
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
            let target = &self.targets[slot_idx];
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tpcb_3d_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color_view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.082,
                            g: 0.086,
                            b: 0.094,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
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
            rpass.set_bind_group(0, &target.cam_bind_group, &[]);

            // Pass 1: Custom-sized Black/Silver Perfboard surface
            rpass.set_bind_group(1, &self.perfboard_bind_group, &[]);
            rpass.set_vertex_buffer(0, self.perfboard_gpu.vbuf.slice(..));
            rpass.set_index_buffer(self.perfboard_gpu.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            rpass.draw_indexed(0..self.perfboard_gpu.index_count, 0, 0..1);

            // Pass 2: Static VRAM-cached board (silkscreen textured procedural CAD or custom .glb override)
            if let Some(draws) = self.board_gpu_cache.get(board_id) {
                for d in draws {
                    let bg = d.tex_bind_group.as_ref().unwrap_or(&self.white_bind_group);
                    rpass.set_bind_group(1, bg, &[]);
                    rpass.set_vertex_buffer(0, d.buffers.vbuf.slice(..));
                    rpass.set_index_buffer(d.buffers.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..d.buffers.index_count, 0, 0..1);
                }
            }

            // Pass 3: Perfboard frame, interactive components, pins, Dupont wires, optional hitboxes
            rpass.set_bind_group(1, &self.white_bind_group, &[]);
            if let Some(dyn_gpu) = &dynamic_gpu {
                rpass.set_vertex_buffer(0, dyn_gpu.vbuf.slice(..));
                rpass.set_index_buffer(dyn_gpu.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..dyn_gpu.index_count, 0, 0..1);
            }
        }

        render_state.queue.submit(std::iter::once(encoder.finish()));
    }

    fn build_scene_batch(&mut self, p: &SceneRenderParams<'_>) -> CpuMesh {
        let mut scene = CpuMesh::default();
        let cols = p.project.scene.perfboard_cols;
        let rows = p.project.scene.perfboard_rows;
        let half_x = p.project.scene.perfboard_half_x();
        let half_z = p.project.scene.perfboard_half_z();

        let hovered_hole = p.cursor_world_on_plane.and_then(|hit| {
            if hit.x.abs() <= half_x && hit.z.abs() <= half_z {
                Some(Vec3::from_array(snap_perfboard_hole(hit, cols, rows)))
            } else {
                None
            }
        });
        scene.append_perfboard_frame(cols, rows, hovered_hole, p.view_from_below);

        // Onboard LED glow (GPIO2 on ESP32, D13 on Uno/Nano, GP25 on Pico, PC13 on Blue Pill, GP16 on RP2040-Zero)
        let builtin_pin = match p.project.scene.board_id.as_str() {
            "arduino-uno" | "arduino-nano" | "stm32-bluepill" => 13,
            "rp2040-pico" => 25,
            "waveshare-rp2040-zero" => 16,
            _ => 2,
        };
        if let Some(ps) = p.sim.pin_states.get(&builtin_pin)
            && ps.level > 0.05
        {
            let led_pos = if p.project.scene.board_id == "waveshare-rp2040-zero" {
                Vec3::new(0.0, 0.0026, 0.0085)
            } else {
                Vec3::new(0.0052, 0.0022, 0.018)
            };
            scene.append_box(
                led_pos,
                Vec3::new(0.0008, 0.0004, 0.0005),
                [0.20, 0.65, 1.0, 1.0],
                0.0,
                0.2,
                ps.level * 1.9,
            );
        }

        // Board Pin Anchors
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
                let sim_lvl = p.sim.pin_states.get(&pin.id).map(|s| s.level).unwrap_or(0.0);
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

                let half = if is_hovered || is_selected { 0.00072 } else { 0.00046 };
                scene.append_box(pos, Vec3::splat(half), col, 0.2, 0.3, emissive);
            }
        }

        // Placed Interactive Components
        for inst in &p.project.scene.components {
            let key = (inst.comp_id.clone(), inst.pressed);
            let comp_mesh = self
                .comp_mesh_cache
                .entry(key)
                .or_insert_with(|| models::build_component_mesh(&inst.comp_id, inst.pressed));

            let rot = Quat::from_rotation_y(inst.rotation_deg.to_radians());
            let pos = Vec3::from_array(inst.position);
            let model_mat = Mat4::from_rotation_translation(rot, pos);
            let sim_state = p.sim.component_states.get(&inst.instance_id);
            let glow = sim_state.map(|s| (s.glow_color, s.brightness));

            scene.append_transformed(comp_mesh, model_mat, glow);

            if let Some(def) = p.registry.component(&inst.comp_id) {
                if def.sim.kind == SimType::Servo
                    && let Some(st) = sim_state
                {
                    let horn_rot = rot * Quat::from_rotation_y((st.servo_angle_deg - 90.0).to_radians());
                    let pivot = pos + rot * Vec3::new(-0.0052, 0.0215, 0.0);
                    let mut horn = CpuMesh::default();
                    horn.append_box(Vec3::new(0.0045, 0.0, 0.0), Vec3::new(0.0065, 0.0007, 0.0016), [0.95, 0.95, 0.97, 1.0], 0.1, 0.3, 0.2);
                    scene.append_transformed(&horn, Mat4::from_rotation_translation(horn_rot, pivot), None);
                }

                if inst.comp_id == "joystick-ky023" {
                    let tilt_x = if inst.pressed { 12.0_f32.to_radians() } else { 0.0 };
                    let stick_rot = rot * Quat::from_euler(glam::EulerRot::XYZ, 0.0, 0.0, -tilt_x);
                    let pivot = pos + rot * Vec3::new(0.0, 0.0080, 0.0020);
                    let stick = models::build_joystick_stick(inst.pressed);
                    scene.append_transformed(&stick, Mat4::from_rotation_translation(stick_rot, pivot), None);
                }

                if inst.comp_id == "potentiometer-10k" {
                    let val = inst.value.clamp(0.0, 1.0);
                    let knob_rot = rot * Quat::from_rotation_y(((0.5 - val) * 270.0).to_radians());
                    let pivot = pos + rot * Vec3::new(0.0, 0.0128, 0.0);
                    let knob = models::build_potentiometer_knob();
                    scene.append_transformed(&knob, Mat4::from_rotation_translation(knob_rot, pivot), None);
                }

                if p.selected_component == Some(inst.instance_id) {
                    let hb = picking::component_hitbox(&inst.comp_id, inst.position, inst.rotation_deg);
                    scene.append_hitbox_outline(&hb);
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
                            ([1.0, 0.88, 0.28, 1.0], 1.4)
                        } else {
                            match cpin.role {
                                tpcb_core::PinRole::Vcc => ([0.95, 0.58, 0.18, 1.0], 0.2),
                                tpcb_core::PinRole::Gnd => ([0.45, 0.48, 0.54, 1.0], 0.05),
                                _ => ([0.26, 0.80, 0.42, 1.0], 0.12),
                            }
                        };
                        let h = if hovered || pending { 0.00072 } else { 0.00046 };
                        scene.append_box(wp, Vec3::splat(h), pcol, 0.2, 0.3, pem);
                    }
                }
            }
        }

        // Routed Wires + Combined Hitboxes (board + components + jumper wires)
        let (routed_wires, obstacles) = route_scene_wires(p.project, p.registry, None);
        if p.show_hitboxes {
            for hb in &obstacles {
                scene.append_hitbox_outline(hb);
            }
        }

        // Cylindrical Dupont Jumper Wires (no automatic solder bridges — user draws traces explicitly)
        for rw in &routed_wires {
            let Some(wire) = p.project.scene.wires.iter().find(|w| w.id == rw.wire_id) else {
                continue;
            };
            let sig = p.sim.active_wires.get(&wire.id).copied().unwrap_or(0.0);
            let sel = p.selected_wire == Some(wire.id);
            if sel {
                for hb in &rw.hitboxes {
                    scene.append_hitbox_outline(hb);
                }
            }
            scene.append_spline_wire_from_points(
                rw.from_plug,
                rw.to_plug,
                &rw.centers,
                wire.color,
                sig,
                p.pulse_phase,
                sel,
            );
        }

        // User-drawn Solder Traces (bottom or top of perfboard)
        for trace in &p.project.scene.traces {
            let a = Vec3::new(
                trace.from_hx as f32 * PERFBOARD_PITCH,
                0.0,
                trace.from_hz as f32 * PERFBOARD_PITCH,
            );
            let b = Vec3::new(
                trace.to_hx as f32 * PERFBOARD_PITCH,
                0.0,
                trace.to_hz as f32 * PERFBOARD_PITCH,
            );
            let sel = p.selected_trace == Some(trace.id);
            scene.append_solder_bridge(a, b, trace.bottom_side, sel, 0.0);
        }

        // Live Pending Solder Trace Preview
        if let Some((shx, shz, bottom_side)) = p.pending_trace_start
            && let Some(end_hole) = hovered_hole
        {
            let start_p = Vec3::new(
                shx as f32 * PERFBOARD_PITCH,
                0.0,
                shz as f32 * PERFBOARD_PITCH,
            );
            scene.append_solder_bridge(start_p, end_hole, bottom_side, true, 0.9);
        }

        // Live Pending Wire Preview
        if let Some(start_ep) = p.pending_wire_start
            && let Some((_, start_plug)) =
                resolve_wire_plug(start_ep, p.project, p.registry, &obstacles)
        {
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

fn upload_cpu_mesh(device: &wgpu::Device, mesh: &CpuMesh, label: &str) -> GpuMeshBuffers {
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_vbuf")),
        contents: bytemuck::cast_slice(&mesh.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_ibuf")),
        contents: bytemuck::cast_slice(&mesh.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    GpuMeshBuffers {
        vbuf,
        ibuf,
        index_count: mesh.indices.len() as u32,
    }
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
    fn test_all_procedural_boards_components_and_examples() {
        let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .to_path_buf();

        let assets_dir = workspace_root.join("assets");
        let registry = AssetRegistry::load_or_init(&assets_dir).expect("load_or_init assets");
        assert_eq!(registry.boards.len(), 6);
        assert_eq!(registry.components.len(), 31);

        let fallback = models::build_component_mesh("__unknown__", false);
        for id in registry.boards.keys() {
            let mesh = models::build_board_mesh(id);
            assert!(!mesh.vertices.is_empty(), "board {id} has vertices");
            assert!(!mesh.indices.is_empty(), "board {id} has indices");
        }
        for id in registry.components.keys() {
            let mesh = models::build_component_mesh(id, false);
            assert!(!mesh.vertices.is_empty(), "comp {id} has vertices");
            assert!(!mesh.indices.is_empty(), "comp {id} has indices");
            if id != "led-red" {
                let same_as_fallback = mesh.vertices.len() == fallback.vertices.len()
                    && mesh.indices.len() == fallback.indices.len()
                    && mesh
                        .vertices
                        .iter()
                        .zip(&fallback.vertices)
                        .all(|(a, b)| a.pos == b.pos && a.color == b.color);
                assert!(!same_as_fallback, "comp {id} fell back to generic LED mesh");
            }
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

    #[test]
    fn test_led_and_wire_triangles_are_outward_facing_ccw() {
        // Verify LED cylinders, hemisphere dome, and jumper wire tube have outward-facing CCW triangles
        // so backface culling never exposes the hollow interior.
        let check_mesh_winding = |label: &str, m: &CpuMesh| {
            assert!(!m.indices.is_empty(), "{label} has triangles");
            for tri in m.indices.as_chunks::<3>().0 {
                let v0 = m.vertices[tri[0] as usize];
                let v1 = m.vertices[tri[1] as usize];
                let v2 = m.vertices[tri[2] as usize];
                let p0 = Vec3::from_array(v0.pos);
                let p1 = Vec3::from_array(v1.pos);
                let p2 = Vec3::from_array(v2.pos);
                let face_n = (p1 - p0).cross(p2 - p0);
                if face_n.length_squared() < 1e-14 {
                    continue;
                }
                let avg_vnorm = (Vec3::from_array(v0.normal)
                    + Vec3::from_array(v1.normal)
                    + Vec3::from_array(v2.normal))
                .normalize_or_zero();
                assert!(
                    face_n.dot(avg_vnorm) > 0.0,
                    "{label}: inverted triangle winding detected (face_n={face_n:?}, avg_n={avg_vnorm:?})"
                );
            }
        };

        for id in [
            "led-red",
            "led-green",
            "led-blue",
            "led-yellow",
            "led-rgb",
            "button",
            "joystick-ky023",
            "resistor-220",
            "oled-ssd1306",
            "servo-sg90",
            "potentiometer-10k",
            "buzzer-piezo",
            "dht22",
            "hcsr04",
            "relay-5v",
        ] {
            check_mesh_winding(id, &models::build_component_mesh(id, false));
        }
        for id in [
            "esp32-devkit-v1",
            "arduino-uno",
            "arduino-nano",
            "rp2040-pico",
            "stm32-bluepill",
        ] {
            check_mesh_winding(id, &models::build_board_mesh(id));
        }

        let mut wire_mesh = CpuMesh::default();
        wire_mesh.append_spline_wire(
            Vec3::new(0.0, 0.0002, 0.0),
            Vec3::new(0.02, 0.0002, 0.01),
            [0.9, 0.2, 0.2],
            0.0,
            0.0,
            false,
            &[],
        );
        check_mesh_winding("jumper-wire", &wire_mesh);
    }

    #[test]
    fn test_jumper_wire_hitboxes_prevent_component_and_wire_collisions() {
        let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .to_path_buf();
        let registry =
            AssetRegistry::load_or_init(workspace_root.join("assets")).expect("load assets");

        // 1. Starter blink LED plugs must NOT intersect the LED body hitbox or each other
        let proj = Project::starter_blink();
        let (routed, all_hbs) = route_scene_wires(&proj, &registry, None);
        assert_eq!(routed.len(), 2);
        assert!(all_hbs.len() > 2, "wire hitboxes must be included in scene hitboxes");

        let led = &proj.scene.components[0];
        let led_hb = picking::component_hitbox(&led.comp_id, led.position, led.rotation_deg);
        for rw in &routed {
            assert!(!rw.hitboxes.is_empty());
            for whb in &rw.hitboxes {
                assert!(
                    !led_hb.intersects(whb),
                    "Wire #{} hitbox {:?} collides with LED hitbox {:?}",
                    rw.wire_id,
                    whb,
                    led_hb
                );
            }
        }
        // Two wires on the same LED must not collide with each other
        for a in &routed[0].hitboxes {
            for b in &routed[1].hitboxes {
                assert!(
                    !a.intersects(b),
                    "Wire #1 hitbox {a:?} collides with Wire #2 hitbox {b:?}"
                );
            }
        }

        // 2. Placing a new component directly on top of a jumper wire plug must be rejected
        let plug_pos = routed[0].to_plug;
        assert!(
            !can_place_component("led-green", [plug_pos.x, 0.0, plug_pos.z], 0.0, None, &proj, &registry),
            "component placement onto a jumper wire plug must be blocked"
        );

        // 3. Placing a perfboard-hole wire endpoint directly onto an existing wire plug must be rejected
        let hx = (plug_pos.x / PERFBOARD_PITCH).round() as i32;
        let hz = (plug_pos.z / PERFBOARD_PITCH).round() as i32;
        assert!(
            !can_place_wire_endpoint(&WireEndpoint::PerfboardHole { hx, hz }, &proj, &registry),
            "wire endpoint on an occupied perfboard hole must be blocked"
        );
    }

    #[test]
    fn test_perfboard_is_double_sided_and_has_transparent_drill_holes() {
        let tex = generate_perfboard_cell_texture();
        let center_idx = (((tex.height / 2) * tex.width + (tex.width / 2)) * 4) as usize;
        assert_eq!(
            tex.rgba[center_idx + 3],
            0,
            "perfboard hole center must be transparent (alpha=0) so holes are see-through"
        );
        // Corner of the cell is FR4 substrate and must be opaque
        assert_eq!(tex.rgba[3], 255, "FR4 substrate must be opaque");

        let mesh = CpuMesh::build_perfboard_top_surface(50, 36);
        let has_top = mesh.vertices.iter().any(|v| v.normal[1] > 0.9);
        let has_bottom = mesh.vertices.iter().any(|v| v.normal[1] < -0.9);
        let has_barrels = mesh.vertices.iter().any(|v| v.normal[1].abs() < 0.1);
        assert!(has_top, "perfboard must have top face");
        assert!(has_bottom, "perfboard must have bottom face");
        assert!(has_barrels, "perfboard must have plated hole barrels");
    }

    #[test]
    fn test_manual_solder_trace_connects_led_circuit_only_when_drawn() {
        let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .to_path_buf();
        let registry =
            AssetRegistry::load_or_init(workspace_root.join("assets")).expect("load assets");

        // Starter blink has explicit underside solder bridges connecting LED leads to jumper wire holes
        let mut proj = Project::starter_blink();
        assert_eq!(proj.scene.traces.len(), 2);

        let mut sim = SimEngine::new();
        sim.reset(&proj, &registry);
        sim.start(&proj, &registry);
        sim.update(0.1, &proj, &registry);
        let led_id = proj.scene.components[0].instance_id;
        assert!(
            sim.component_states
                .get(&led_id)
                .is_some_and(|s| s.brightness > 0.5),
            "LED should light up when manual solder bridges are present"
        );

        // Removing the manual solder bridges breaks the circuit (no automatic grey connectors!)
        proj.scene.traces.clear();
        sim.solve_circuit(&proj, &registry);
        assert!(
            sim.component_states
                .get(&led_id)
                .is_none_or(|s| s.brightness < 0.05),
            "LED must stay OFF when manual solder bridges are removed"
        );
    }

    #[test]
    fn test_perfboard_holes_align_to_exact_pitch_grid() {
        // Regardless of even or odd perfboard dimensions, every integer pitch coordinate
        // (hx * PERFBOARD_PITCH, hz * PERFBOARD_PITCH) must sample the exact hole center (fract == 0.5).
        for (cols, rows) in [(50, 36), (51, 37), (30, 20), (31, 21)] {
            let mesh = CpuMesh::build_perfboard_top_surface(cols, rows);
            let v0 = mesh.vertices[3]; // (-hx, y, -hz)
            let v1 = mesh.vertices[1]; // (+hx, y, +hz)
            let x_span = v1.pos[0] - v0.pos[0];
            let z_span = v1.pos[2] - v0.pos[2];
            let u_span = v1.uv[0] - v0.uv[0];
            let v_span = v1.uv[1] - v0.uv[1];

            for hx in -5..=5 {
                for hz in -5..=5 {
                    let wx = hx as f32 * PERFBOARD_PITCH;
                    let wz = hz as f32 * PERFBOARD_PITCH;
                    let u = v0.uv[0] + ((wx - v0.pos[0]) / x_span) * u_span;
                    let v = v0.uv[1] + ((wz - v0.pos[2]) / z_span) * v_span;
                    let fu = u.rem_euclid(1.0);
                    let fv = v.rem_euclid(1.0);
                    assert!(
                        (fu - 0.5).abs() < 1e-4 && (fv - 0.5).abs() < 1e-4,
                        "cols={cols}, rows={rows}, hole=({hx},{hz}): expected UV fract (0.5, 0.5), got ({fu:.4}, {fv:.4})"
                    );
                }
            }
        }
    }
}

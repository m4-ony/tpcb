pub mod camera;
pub mod mesh;
pub mod picking;

use std::collections::HashMap;
use bytemuck::{Pod, Zeroable};
use egui_wgpu::RenderState;
use glam::{Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

pub use camera::OrbitCamera;
pub use mesh::{CpuMesh, Vertex3D};
pub use picking::{PickTarget, pick_scene, ray_plane_y, snap_grid_1_27mm};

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
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    egui_tex_id: egui::TextureId,
    size: [u32; 2],
    mesh_cache: HashMap<String, CpuMesh>,
}

impl ViewportRenderer {
    pub fn new(render_state: &RenderState, registry: &AssetRegistry) -> Self {
        let device = &render_state.device;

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

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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

        let cam_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tpcb_cam_bg"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buffer.as_entire_binding(),
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tpcb_3d_pipeline_layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3D>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3,
                1 => Float32x3,
                2 => Float32x4,
                3 => Float32x4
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
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            egui_tex_id,
            size: initial_size,
            mesh_cache: HashMap::new(),
        };
        renderer.preload_assets(registry);
        renderer
    }

    pub fn preload_assets(&mut self, registry: &AssetRegistry) {
        for (id, bytes) in &registry.board_models {
            let key = format!("board:{id}");
            if !self.mesh_cache.contains_key(&key)
                && let Ok(mesh) = CpuMesh::load_glb_bytes(bytes)
            {
                self.mesh_cache.insert(key, mesh);
            }
        }
        for (id, bytes) in &registry.component_models {
            let key = format!("comp:{id}");
            if !self.mesh_cache.contains_key(&key)
                && let Ok(mesh) = CpuMesh::load_glb_bytes(bytes)
            {
                self.mesh_cache.insert(key, mesh);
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
        if batch.indices.is_empty() {
            return;
        }

        let vbuf = render_state
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tpcb_frame_vbuf"),
                contents: bytemuck::cast_slice(&batch.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let ibuf = render_state
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("tpcb_frame_ibuf"),
                contents: bytemuck::cast_slice(&batch.indices),
                usage: wgpu::BufferUsages::INDEX,
            });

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
                            r: 0.114, // #1D1D1D
                            g: 0.114,
                            b: 0.122,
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
            rpass.set_vertex_buffer(0, vbuf.slice(..));
            rpass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            rpass.draw_indexed(0..(batch.indices.len() as u32), 0, 0..1);
        }

        render_state.queue.submit(std::iter::once(encoder.finish()));
    }

    fn build_scene_batch(&self, p: &SceneRenderParams<'_>) -> CpuMesh {
        let mut scene = CpuMesh::default();
        scene.append_grid();

        // 1. Active Microcontroller Board (.glb)
        let board_key = format!("board:{}", p.project.scene.board_id);
        if let Some(board_mesh) = self.mesh_cache.get(&board_key) {
            scene.append_transformed(board_mesh, Mat4::IDENTITY, None);
        }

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
                Vec3::new(0.0010, 0.0005, 0.0007),
                [0.20, 0.65, 1.0, 1.0],
                0.0,
                0.2,
                ps.level * 1.9,
            );
        }

        // 2. Board Pin Anchor Spheres/Cubes (status color + live HIGH glow)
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
                    0.00078
                } else {
                    0.00054
                };
                scene.append_box(pos, Vec3::splat(half), col, 0.2, 0.3, emissive);
            }
        }

        // 3. Placed Components (.glb + live LED glow + dynamic Servo horn rotation + Pin Anchors)
        for inst in &p.project.scene.components {
            let comp_key = format!("comp:{}", inst.comp_id);
            let rot = Quat::from_rotation_y(inst.rotation_deg.to_radians());
            let pos = Vec3::from_array(inst.position);
            let model_mat = Mat4::from_rotation_translation(rot, pos);

            let sim_state = p.sim.component_states.get(&inst.instance_id);
            let glow = sim_state.map(|s| (s.glow_color, s.brightness));

            if let Some(comp_mesh) = self.mesh_cache.get(&comp_key) {
                scene.append_transformed(comp_mesh, model_mat, glow);
            }

            // Dynamic rotating horn indicator for Servo SG90
            if let Some(def) = p.registry.component(&inst.comp_id) {
                if def.sim.kind == SimType::Servo
                    && let Some(st) = sim_state
                {
                    let horn_rot = rot * Quat::from_rotation_y((st.servo_angle_deg - 90.0).to_radians());
                    let pivot = pos + rot * Vec3::new(-0.005, 0.0212, 0.0);
                    let mut horn = CpuMesh::default();
                    horn.append_box(
                        Vec3::new(0.0045, 0.0, 0.0),
                        Vec3::new(0.0065, 0.0007, 0.0016),
                        [1.0, 0.55, 0.15, 1.0],
                        0.1,
                        0.3,
                        0.45,
                    );
                    scene.append_transformed(
                        &horn,
                        Mat4::from_rotation_translation(horn_rot, pivot),
                        None,
                    );
                }

                // Selection bounding pad highlight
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

                // Component Pin Anchors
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
                        let h = if hovered || pending { 0.00072 } else { 0.00048 };
                        scene.append_box(wp, Vec3::splat(h), pcol, 0.3, 0.3, pem);
                    }
                }
            }
        }

        // 4. 3D Spline Wires
        for wire in &p.project.scene.wires {
            if let (Some(a), Some(b)) = (
                p.project.scene.endpoint_world_pos(&wire.from, p.registry),
                p.project.scene.endpoint_world_pos(&wire.to, p.registry),
            ) {
                let sig = p.sim.active_wires.get(&wire.id).copied().unwrap_or(0.0);
                let sel = p.selected_wire == Some(wire.id);
                scene.append_spline_wire(a, b, wire.color, sig, p.pulse_phase, sel);
            }
        }

        // 5. Live Pending Wire Preview (when user clicked Pin A and is moving mouse to Pin B)
        if let Some(start_ep) = p.pending_wire_start
            && let Some(start_pos) = p.project.scene.endpoint_world_pos(start_ep, p.registry)
        {
            let end_pos = match p.hovered {
                Some(PickTarget::BoardPin { world_pos, .. })
                | Some(PickTarget::ComponentPin { world_pos, .. }) => Some(*world_pos),
                _ => p.cursor_world_on_plane.map(|v| v + Vec3::Y * 0.004),
            };
            if let Some(end_p) = end_pos {
                scene.append_spline_wire(
                    start_pos,
                    end_p,
                    [0.98, 0.82, 0.25],
                    0.8,
                    p.pulse_phase,
                    true,
                );
            }
        }

        scene
    }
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
        assert_eq!(registry.components.len(), 6);

        for (id, bytes) in &registry.board_models {
            let mesh = CpuMesh::load_glb_bytes(bytes).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!mesh.vertices.is_empty(), "board {id} has vertices");
            assert!(!mesh.indices.is_empty(), "board {id} has indices");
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

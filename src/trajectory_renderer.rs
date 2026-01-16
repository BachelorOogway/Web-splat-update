use cgmath::{Point3, Matrix4, Vector3, EuclideanSpace};
use wgpu::util::DeviceExt;
use crate::camera_trajectory::CameraTrajectory;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TrajectoryVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraFrameVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

pub struct TrajectoryRenderer {
    trajectory_pipeline: wgpu::RenderPipeline,
    camera_pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    trajectory_buffer: wgpu::Buffer,
    camera_frame_buffer: wgpu::Buffer,
    trajectory_vertex_count: u32,
    camera_frame_vertex_count: u32,
    // debug ray buffer
    debug_ray_buffer: wgpu::Buffer,
    debug_ray_vertex_count: u32,
}

impl TrajectoryRenderer {
    pub fn new(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Trajectory Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/trajectory.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Trajectory Uniform Buffer"),
            size: std::mem::size_of::<[[f32; 4]; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Trajectory Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Trajectory Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Trajectory Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let vertex_buffer_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TrajectoryVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 3]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
            ],
        };

        // Trajectory line pipeline
        let trajectory_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Trajectory Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_buffer_layout.clone()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // Camera frame pipeline (wireframe as lines)
        let camera_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Camera Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_buffer_layout],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // Create empty buffers
        let trajectory_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Trajectory Buffer"),
            size: 1024,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let camera_frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Camera Frame Buffer"),
            size: 1024,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let debug_ray_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Debug Ray Buffer"),
            size: 1024,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            trajectory_pipeline,
            camera_pipeline,
            uniform_buffer,
            bind_group,
            trajectory_buffer,
            camera_frame_buffer,
            trajectory_vertex_count: 0,
            camera_frame_vertex_count: 0,
            debug_ray_buffer,
            debug_ray_vertex_count: 0,
        }
    }

    pub fn update_trajectory(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, trajectory: &CameraTrajectory) {
        let cameras = &trajectory.cameras;
        if cameras.len() < 2 {
            self.trajectory_vertex_count = 0;
            return;
        }

        // Create line segments between consecutive cameras
        let mut vertices: Vec<TrajectoryVertex> = Vec::new();
        for i in 0..(cameras.len() - 1) {
            let start = &cameras[i];
            let end = &cameras[i + 1];
            
            vertices.push(TrajectoryVertex {
                position: start.position,
                color: [1.0, 1.0, 0.0], // Yellow color
            });
            
            vertices.push(TrajectoryVertex {
                position: end.position,
                color: [1.0, 1.0, 0.0], // Yellow color
            });
        }

        let vertex_data = bytemuck::cast_slice(&vertices);
        let required_size = vertex_data.len() as u64;

        if required_size > self.trajectory_buffer.size() {
            self.trajectory_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Trajectory Buffer"),
                contents: vertex_data,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        } else {
            queue.write_buffer(&self.trajectory_buffer, 0, vertex_data);
        }

        self.trajectory_vertex_count = vertices.len() as u32;
    }

    pub fn update_camera_frame(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, position: Point3<f32>, rotation: cgmath::Quaternion<f32>) {
        // Create a simple camera frame (pyramid shape)
        let frame_size = 0.1;
        let depth = 0.2;

        let vertices = self.create_camera_frame_vertices(position, rotation, frame_size, depth);
        let vertex_data = bytemuck::cast_slice(&vertices);
        let required_size = vertex_data.len() as u64;

        if required_size > self.camera_frame_buffer.size() {
            self.camera_frame_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Camera Frame Buffer"),
                contents: vertex_data,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        } else {
            queue.write_buffer(&self.camera_frame_buffer, 0, vertex_data);
        }

        self.camera_frame_vertex_count = vertices.len() as u32;
    }

    pub fn update_debug_ray(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, start: Point3<f32>, end: Point3<f32>) {
        let vertices = vec![
            TrajectoryVertex { position: [start.x, start.y, start.z], color: [0.0, 1.0, 0.0] },
            TrajectoryVertex { position: [end.x, end.y, end.z], color: [0.0, 1.0, 0.0] },
        ];
        let data = bytemuck::cast_slice(&vertices);
        if (data.len() as u64) > self.debug_ray_buffer.size() {
            self.debug_ray_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Debug Ray Buffer"),
                contents: data,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        } else {
            queue.write_buffer(&self.debug_ray_buffer, 0, data);
        }
        self.debug_ray_vertex_count = vertices.len() as u32;
    }

    fn create_camera_frame_vertices(&self, position: Point3<f32>, rotation: cgmath::Quaternion<f32>, size: f32, depth: f32) -> Vec<CameraFrameVertex> {
        let mut vertices = Vec::new();
        let color = [1.0, 0.0, 0.0]; // Red camera frame

        // Camera frustum vertices (in local coordinates)
        // Note: Camera looks towards +Z (forward), not -Z
        // This matches OpenCV camera convention where +Z is forward
        let apex = [0.0, 0.0, 0.0];
        let base_corners = [
            [-size, -size, depth],  // Changed from -depth to +depth
            [ size, -size, depth],  // Camera looks in +Z direction
            [ size,  size, depth],
            [-size,  size, depth],
        ];

        // Transform vertices by rotation and position
        // Transform local camera-space point into world space, applying global X-mirror
        // Position has been flipped elsewhere when loading trajectories, so here
        // we mirror the rotated local vector to keep the camera frame orientation
        // consistent with the flipped world coordinate system.
        let transform_point = |local_pos: [f32; 3]| {
            let local = Vector3::new(local_pos[0], local_pos[1], local_pos[2]);
            let mut world = rotation * local;
            // apply global X mirror to rotated vector
            world.x = -world.x;
            let world = world + position.to_vec();
            [world.x, world.y, world.z]
        };

        let apex_world = transform_point(apex);
        let corners_world: Vec<[f32; 3]> = base_corners.iter().map(|&c| transform_point(c)).collect();

        // Create line segments for camera frame (pyramid edges)
        // Side edges: apex to each corner
        for i in 0..4 {
            vertices.push(CameraFrameVertex { position: apex_world, color });
            vertices.push(CameraFrameVertex { position: corners_world[i], color });
        }

        // Base edges: connect corners in a loop
        for i in 0..4 {
            let next = (i + 1) % 4;
            vertices.push(CameraFrameVertex { position: corners_world[i], color });
            vertices.push(CameraFrameVertex { position: corners_world[next], color });
        }

        vertices
    }

    pub fn render(
        &self,
        render_pass: &mut wgpu::RenderPass,
        view_proj_matrix: &Matrix4<f32>,
        queue: &wgpu::Queue,
        show_trajectory: bool,
        show_camera_frame: bool,
        show_debug_ray: bool,
    ) {
        // Update uniform buffer
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::cast_slice(&[*view_proj_matrix]),
        );

        render_pass.set_bind_group(0, &self.bind_group, &[]);

        // Render trajectory line if enabled
        if show_trajectory && self.trajectory_vertex_count > 0 {
            render_pass.set_pipeline(&self.trajectory_pipeline);
            render_pass.set_vertex_buffer(0, self.trajectory_buffer.slice(..));
            render_pass.draw(0..self.trajectory_vertex_count, 0..1);
        }

        // Render camera frame if enabled
        if show_camera_frame && self.camera_frame_vertex_count > 0 {
            render_pass.set_pipeline(&self.camera_pipeline);
            render_pass.set_vertex_buffer(0, self.camera_frame_buffer.slice(..));
            render_pass.draw(0..self.camera_frame_vertex_count, 0..1);
        }

        // Render debug ray if present
        if show_debug_ray && self.debug_ray_vertex_count > 0 {
            render_pass.set_pipeline(&self.trajectory_pipeline);
            render_pass.set_vertex_buffer(0, self.debug_ray_buffer.slice(..));
            render_pass.draw(0..self.debug_ray_vertex_count, 0..1);
        }
    }
}
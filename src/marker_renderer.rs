use cgmath::{Point3, Matrix4};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MarkerVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

pub struct MarkerRenderer {
    render_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    marker_positions: Vec<Point3<f32>>,
}

impl MarkerRenderer {
    pub fn new(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Marker Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/marker.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Marker Uniform Buffer"),
            size: std::mem::size_of::<[[f32; 4]; 4]>() as u64, // Matrix4
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Marker Bind Group Layout"),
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
            label: Some("Marker Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Marker Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Marker Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<MarkerVertex>() as wgpu::BufferAddress,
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
                }],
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
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None, // Disable depth testing for simple rendering
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // Create initial empty vertex buffer
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Marker Vertex Buffer"),
            size: 1024, // Initial size, will be expanded as needed
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            render_pipeline,
            vertex_buffer,
            uniform_buffer,
            bind_group,
            marker_positions: Vec::new(),
        }
    }

    pub fn update_markers(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, positions: &[Point3<f32>]) {
        self.marker_positions = positions.to_vec();
        
        if positions.is_empty() {
            return;
        }

        // Create sphere vertices for each marker
        let mut vertices = Vec::new();
        let sphere_radius = 0.1; // Adjust size as needed
        
        for position in positions {
            // Create a simple icosphere or use a cube for simplicity
            let cube_vertices = self.create_cube_vertices(*position, sphere_radius);
            vertices.extend(cube_vertices);
        }

        // Update vertex buffer if we have vertices
        if !vertices.is_empty() {
            let vertex_data = bytemuck::cast_slice(&vertices);
            let required_size = vertex_data.len() as u64;
            
            // Create new buffer if current one is too small
            if required_size > self.vertex_buffer.size() {
                self.vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Marker Vertex Buffer"),
                    contents: vertex_data,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                });
            } else {
                queue.write_buffer(&self.vertex_buffer, 0, vertex_data);
            }
        }
    }

    fn create_cube_vertices(&self, center: Point3<f32>, size: f32) -> Vec<MarkerVertex> {
        let half_size = size * 0.5;
        let red_color = [1.0, 0.0, 0.0]; // Red color

        // Cube vertices (simplified - just 8 vertices forming triangles)
        let positions = [
            [-half_size, -half_size, -half_size],
            [ half_size, -half_size, -half_size],
            [ half_size,  half_size, -half_size],
            [-half_size,  half_size, -half_size],
            [-half_size, -half_size,  half_size],
            [ half_size, -half_size,  half_size],
            [ half_size,  half_size,  half_size],
            [-half_size,  half_size,  half_size],
        ];

        // Cube triangles (12 triangles, 36 vertices)
        let indices = [
            0, 1, 2, 2, 3, 0, // front
            1, 5, 6, 6, 2, 1, // right
            7, 6, 5, 5, 4, 7, // back
            4, 0, 3, 3, 7, 4, // left
            4, 5, 1, 1, 0, 4, // bottom
            3, 2, 6, 6, 7, 3  // top
        ];

        let mut vertices = Vec::new();
        for &idx in &indices {
            let pos = positions[idx];
            vertices.push(MarkerVertex {
                position: [
                    center.x + pos[0],
                    center.y + pos[1], 
                    center.z + pos[2]
                ],
                color: red_color,
            });
        }

        vertices
    }

    pub fn render_simple(
        &self,
        render_pass: &mut wgpu::RenderPass,
        view_proj_matrix: &Matrix4<f32>,
        queue: &wgpu::Queue,
    ) -> Option<usize> {
        if self.marker_positions.is_empty() {
            return None;
        }

        // Update uniform buffer with view-projection matrix
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::cast_slice(&[*view_proj_matrix]),
        );

        render_pass.set_pipeline(&self.render_pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        
        // Render all markers (36 vertices per cube * number of markers)
        let vertex_count = (self.marker_positions.len() * 36) as u32;
        if vertex_count > 0 {
            render_pass.draw(0..vertex_count, 0..1);
            return Some(self.marker_positions.len());
        }
        
        None
    }

    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        view_proj_matrix: &Matrix4<f32>,
        queue: &wgpu::Queue,
    ) {
        if self.marker_positions.is_empty() {
            return;
        }

        // Update uniform buffer with view-projection matrix
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::cast_slice(&[*view_proj_matrix]),
        );

        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Marker Render Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load, // Don't clear, render on top
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load, // Don't clear depth
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        render_pass.set_pipeline(&self.render_pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        
        // Render all markers (36 vertices per cube * number of markers)
        let vertex_count = (self.marker_positions.len() * 36) as u32;
        if vertex_count > 0 {
            render_pass.draw(0..vertex_count, 0..1);
        }
    }
}
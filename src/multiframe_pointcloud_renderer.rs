use cgmath::Point3;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct QuadVertex {
    // offsets in normalized quad space (-0.5..0.5)
    offset: [f32; 2],
}

impl QuadVertex {
    pub fn desc<'a>() -> wgpu::VertexBufferLayout<'a> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<QuadVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x2,
            }],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    // xyz = world position, w = size in pixels
    pos_size: [f32; 4],
    // rgb color, a unused (pad)
    color_pad: [f32; 4],
}

impl Instance {
    pub fn desc<'a>() -> wgpu::VertexBufferLayout<'a> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Instance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 4]>() as wgpu::BufferAddress,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

pub struct MultiFramePointCloudRenderer {
    pipeline: wgpu::RenderPipeline,
    quad_vertex_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    num_instances: u32,
    // keep a CPU-side copy of instances so we can update only the size field
    cpu_instances: Vec<Instance>,
}

impl MultiFramePointCloudRenderer {
    pub fn new(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        points: &[(Point3<f32>, [f32; 3])], // (position, color)
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Multi-Frame Point Cloud Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/multiframe_pointcloud.wgsl").into()),
        });

        // Create a static quad (two triangles) in normalized quad space centered at 0
        let quad_verts: [QuadVertex; 6] = [
            QuadVertex { offset: [-0.5, -0.5] },
            QuadVertex { offset: [0.5, -0.5] },
            QuadVertex { offset: [0.5, 0.5] },
            QuadVertex { offset: [-0.5, -0.5] },
            QuadVertex { offset: [0.5, 0.5] },
            QuadVertex { offset: [-0.5, 0.5] },
        ];

        let quad_vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Multi-Frame Quad Vertex Buffer"),
            contents: bytemuck::cast_slice(&quad_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        // Create instance data (pos + size + color)
        let cpu_instances: Vec<Instance> = points
            .iter()
            .map(|(pos, color)| Instance {
                pos_size: [pos.x, pos.y, pos.z, 1.0_f32], // default size 1.0 px, will be updated in render
                color_pad: [color[0], color[1], color[2], 0.0],
            })
            .collect();

        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Multi-Frame Instance Buffer"),
            contents: bytemuck::cast_slice(&cpu_instances),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        // Create uniform buffer for view-projection matrix and screen info
        // Allocate enough bytes for a 4x4 matrix + vec4 (80 bytes) rounded up to 96 for alignment
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Multi-Frame Point Cloud Uniform Buffer"),
            size: 96u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
            label: Some("Multi-Frame Point Cloud Uniform Bind Group Layout"),
        });

        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &uniform_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
            ],
            label: Some("Multi-Frame Point Cloud Uniform Bind Group"),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Multi-Frame Point Cloud Pipeline Layout"),
            bind_group_layouts: &[&uniform_bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Multi-Frame Point Cloud Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[QuadVertex::desc(), Instance::desc()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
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
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            cache: None,
            multiview: None,
        });

        Self {
            pipeline,
            quad_vertex_buffer,
            instance_buffer,
            uniform_buffer,
            uniform_bind_group,
            num_instances: cpu_instances.len() as u32,
            cpu_instances,
        }
    }

    pub fn render(
        &mut self,
        render_pass: &mut wgpu::RenderPass,
        view_proj_matrix: &cgmath::Matrix4<f32>,
        point_size: f32,
        screen_width: u32,
        screen_height: u32,
        queue: &wgpu::Queue,
    ) {
        // Uniform layout: mat4 view_proj + vec4(screen_width, screen_height, padding, padding)
        #[repr(C)]
        #[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
        struct UniformData {
            view_proj: [[f32; 4]; 4],
            screen: [f32; 4],
        }

        // We will pass the screen dimensions via the 'screen' vec4: (width, height, point_size_pixels, 0)
        // The caller's point_size is interpreted as pixel size.
        // Attempt to infer surface size from the queue? We cannot; the caller must pick pixel size.
        // For now store point_size in screen.z; actual width/height will be set by caller by writing buffer separately if needed.

        // We will set width/height to 1.0 as placeholders; shader will only use z for size in pixels
        let uniform_data = UniformData {
            view_proj: (*view_proj_matrix).into(),
            screen: [screen_width as f32, screen_height as f32, point_size, 0.0],
        };

        // Update uniform buffer
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::cast_slice(&[uniform_data]),
        );

        // Update CPU-side instances' size field and upload full instances to GPU
        for inst in self.cpu_instances.iter_mut() {
            inst.pos_size[3] = point_size;
        }

        queue.write_buffer(
            &self.instance_buffer,
            0,
            bytemuck::cast_slice(&self.cpu_instances),
        );

        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &self.uniform_bind_group, &[]);
        render_pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
        render_pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
        render_pass.draw(0..6, 0..self.num_instances);
    }
}
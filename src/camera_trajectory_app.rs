use web_splats::*;
use web_splats::camera_trajectory::*;
use web_splats::trajectory_renderer::*;
use web_splats::simple_pointcloud_renderer::*;
use web_splats::multiframe_pointcloud_renderer::*;
use web_splats::standard_ply::*;
use web_splats::multi_frame_pointcloud::*;
use web_splats::pointcloud::{Gaussian, GaussianCompressed};
use half::f16;

use std::sync::Arc;
use std::collections::HashMap;
use std::path::Path;
use anyhow::Result;
use cgmath::*;
use cgmath::{Vector3, InnerSpace, Matrix3}; // Add Matrix3 import
use winit::{
    event::{Event, WindowEvent},
    event_loop::{EventLoop},
    window::Window,
    dpi::PhysicalSize,
};

pub struct CameraTrajectoryApp {
    wgpu_context: WGPUContext,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    window: Arc<Window>,

    // Point cloud rendering
    pointcloud_renderer: Option<MultiFramePointCloudRenderer>,
    multi_frame_manager: Option<MultiFramePointCloudManager>,
    num_points: usize,
    
    // Camera and controls
    camera: PerspectiveCamera,
    controller: CameraController,
    // Saved state for follow-camera toggling to avoid sudden jumps
    saved_camera: Option<PerspectiveCamera>,
    saved_controller: Option<CameraController>,
    follow_camera_prev: bool,
    
    // Trajectory
    trajectory: Option<CameraTrajectory>,
    trajectory_renderer: TrajectoryRenderer,
    current_time: f64,
    show_trajectory: bool,
    show_camera_frame: bool,
    use_bgr: bool,
    follow_camera_view: bool, // Follow current frame's camera position
    show_main_pointcloud: bool, // Toggle for main map display
    multiframe_point_size: f32, // Adjustable point size for multi-frame clouds
    world_point_size: f32, // Adjustable point size for world map
    show_debug_ray: bool, // 新增：是否显示调试射线
    // 调试：仅记录图像点击坐标，不做射线/拾取
    image_click_debug_only: bool,
    external_viewer_path: String,
    external_frame_threshold: usize,
    
    // Image frames
    image_frames: Option<ImageFrames>,
    current_image_path: Option<String>, // Track current loaded image path
    current_image_texture: Option<egui::TextureHandle>, // Cache current image texture
    image_click_position: Option<(f32, f32)>, // Last clicked position on image (pixel coordinates)
    world_click_markers: Vec<Point3<f32>>, // 3D world positions from image clicks
    last_image_click: Option<ImageClickInfo>, // Store detailed click information
    
    // UI
    ui_renderer: ui_renderer::EguiWGPU,
    
    // Depth buffer
    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    
    // Performance optimization: cached renderers for multi-frame point clouds
    cached_multiframe_renderers: std::collections::HashMap<usize, MultiFramePointCloudRenderer>,
    last_rendered_time: f64,
    // Undistort lookup maps (mapx/mapy loaded from .npy)
    mapx: Vec<f32>,
    mapy: Vec<f32>,
}

impl CameraTrajectoryApp {
    pub async fn new(window: Window, point_cloud_path: &Path, trajectory_path: &Path, pointcloud_folder: &Path) -> Result<Self> {
        let window = Arc::new(window);
        let size = window.inner_size();
        // 加载查表数据（假定文件已放在 web-splat/ 下）
        let (mapx, mapy) = crate::camera_trajectory::ImageClickInfo::load_maps("mapx.npy", "mapy.npy");

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface: wgpu::Surface = instance.create_surface(window.clone())?;
        let wgpu_context = WGPUContext::new(&instance, Some(&surface)).await;

        let surface_caps = surface.get_capabilities(&wgpu_context.adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .filter(|f| f.is_srgb())
            .next()
            .unwrap_or(&surface_caps.formats[0])
            .clone();

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width,
            height: size.height,
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
        };

        surface.configure(&wgpu_context.device, &config);

        // Create depth texture
        let depth_texture = wgpu_context.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Depth Texture"),
            size: wgpu::Extent3d {
                width: size.width,
                height: size.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Load point cloud
        let (pointcloud_renderer, num_points) = if point_cloud_path.exists() {
            let file = std::fs::File::open(point_cloud_path)?;
            
            // Try to load as standard PLY first
            if let Ok(standard_pc) = StandardPointCloud::load_ply_with_bgr(file, false) {
                // Flip X coordinate for all main map points to correct left-right inversion
                let mut flipped_points: Vec<(Point3<f32>, [f32; 3])> = Vec::with_capacity(standard_pc.points.len());
                for (p, c) in &standard_pc.points {
                    let flipped = Point3::new(-p.x, p.y, p.z);
                    flipped_points.push((flipped, *c));
                }
                let renderer = MultiFramePointCloudRenderer::new(&wgpu_context.device, &config, &flipped_points);
                (Some(renderer), flipped_points.len())
            } else {
                // Fallback to Gaussian point cloud format
                let file = std::fs::File::open(point_cloud_path)?;
                let pc_raw = io::GenericGaussianPointCloud::load(file)?;

                // Extract positions from Gaussian point cloud  
                let positions: Vec<Point3<f32>> = if pc_raw.compressed() {
                    let compressed_gaussians: &[GaussianCompressed] = bytemuck::cast_slice(pc_raw.gaussian_buffer());
                    compressed_gaussians.iter().map(|g| Point3::new(
                        f16::to_f32(g.xyz.x), 
                        f16::to_f32(g.xyz.y), 
                        f16::to_f32(g.xyz.z)
                    )).collect()
                } else {
                    let gaussians: &[Gaussian] = bytemuck::cast_slice(pc_raw.gaussian_buffer());
                    gaussians.iter().map(|g| Point3::new(
                        f16::to_f32(g.xyz.x), 
                        f16::to_f32(g.xyz.y), 
                        f16::to_f32(g.xyz.z)
                    )).collect()
                };

                // Convert positions to (position, color) pairs and flip X
                let mut points: Vec<(Point3<f32>, [f32; 3])> = Vec::new();
                for pos in positions {
                    let flipped = Point3::new(-pos.x, pos.y, pos.z);
                    // Use position as color for simple visualization (normalize to [0,1])
                    let color: [f32; 3] = [
                        (flipped.x + 5.0) / 10.0, // rough normalization
                        (flipped.y + 5.0) / 10.0,
                        (flipped.z + 5.0) / 10.0,
                    ];
                    points.push((flipped, color));
                }

                let renderer = MultiFramePointCloudRenderer::new(&wgpu_context.device, &config, &points);
                (Some(renderer), points.len())
            }
        } else {
            log::warn!("Point cloud file not found: {:?}", point_cloud_path);
            (None, 0)
        };

        // Load trajectory from folder (resource/extrinsics0)
        let trajectory = if trajectory_path.exists() {
            if trajectory_path.is_dir() {
                // Load from folder with 0.1s intervals between frames
                match CameraTrajectory::from_frame_folder(trajectory_path, 0.1) {
                    Ok(traj) => Some(traj),
                    Err(e) => {
                        log::error!("Failed to load trajectory from folder: {}", e);
                        None
                    }
                }
            } else {
                // Fallback to single YAML file
                let yaml_content = std::fs::read_to_string(trajectory_path)?;
                Some(CameraTrajectory::from_yaml(&yaml_content)?)
            }
        } else {
            log::warn!("Trajectory path not found: {:?}", trajectory_path);
            None
        };

        // Load image frames from resource/camera0, but ensure matching extrinsics exist
        let image_folder_path = Path::new("resource/camera0");
        let extrinsics_folder_path = Path::new("resource/extrinsics0");
        let image_frames = if image_folder_path.exists() {
            match ImageFrames::from_image_folder(image_folder_path, Some(extrinsics_folder_path), 0.1, 0) {
                Ok(frames) => Some(frames),
                Err(e) => {
                    log::error!("Failed to load image frames: {}", e);
                    None
                }
            }
        } else {
            log::warn!("Image folder not found: {:?}", image_folder_path);
            None
        };

        // Setup multi-frame point cloud manager
        let multi_frame_manager = if pointcloud_folder.exists() {
            match MultiFramePointCloudManager::new(pointcloud_folder, 50) {
                Ok(manager) => {
                    println!("Initialized multi-frame point cloud manager with ±50 frame window");
                    Some(manager)
                }
                Err(e) => {
                    log::error!("Failed to initialize multi-frame point cloud manager: {}", e);
                    None
                }
            }
        } else {
            log::warn!("Point cloud folder not found: {:?}", pointcloud_folder);
            None
        };

        // Setup camera with correct aspect-aware FOV
    let fovy: Rad<f32> = Deg(60.0).into();
    let aspect = size.width as f32 / size.height as f32;
    // compute fovx from fovy and aspect: fovx = 2 * atan(tan(fovy/2) * aspect)
    let fovx: Rad<f32> = Rad(2.0 * ((fovy.0 * 0.5).tan() * aspect).atan());
        let camera = PerspectiveCamera {
            position: Point3::new(0.0, 0.0, 5.0),
            rotation: Quaternion::new(1.0, 0.0, 0.0, 0.0),
            projection: PerspectiveProjection::new(
                cgmath::vec2(size.width, size.height),
                cgmath::vec2(fovx, fovy),
                0.1,
                1000.0,
            ),
        };

        let controller = CameraController::new(2.0, 0.01);

        // Setup trajectory renderer
        let trajectory_renderer = TrajectoryRenderer::new(&wgpu_context.device, &config);

        // Setup UI
        let ui_renderer = ui_renderer::EguiWGPU::new(
            &wgpu_context.device,
            surface_format,
            &window,
        );

        Ok(Self {
            wgpu_context,
            surface,
            config,
            window,
            pointcloud_renderer,
            multi_frame_manager,
            num_points,
            camera,
            controller,
            saved_camera: None,
            saved_controller: None,
            follow_camera_prev: false,
            trajectory,
            trajectory_renderer,
            current_time: 0.0,
            show_trajectory: true,
            show_camera_frame: true,
            use_bgr: false,
            follow_camera_view: false,
            show_main_pointcloud: true,
            // start with a larger default so points are visible
            multiframe_point_size: 1.0,
            world_point_size: 1.0,
            image_frames,
            current_image_path: None,
            current_image_texture: None,
            image_click_position: None,
            world_click_markers: Vec::new(),
            last_image_click: None,
            ui_renderer,
            depth_texture,
            depth_view,
            cached_multiframe_renderers: std::collections::HashMap::new(),
            last_rendered_time: -1.0,
            show_debug_ray: true,
            image_click_debug_only: true,
            external_viewer_path: String::from("./target/release/viewer.exe"),
            external_frame_threshold: 1000,
            // 新增：查表数据
            mapx: mapx.clone(),
            mapy: mapy.clone(),
        })
    }

    pub fn run(mut self, event_loop: EventLoop<()>) -> Result<()> {
        let mut last_time = std::time::Instant::now();
        
        event_loop.run(move |event, target| {
            match event {
                Event::WindowEvent { ref event, window_id } 
                    if window_id == self.window.id() => {
                    
                    // Handle UI events first
                    let consumed_by_ui = self.ui_renderer.on_event(&self.window, event);
                    
                    if !consumed_by_ui {
                        match event {
                            WindowEvent::CloseRequested => {
                                target.exit();
                            }
                            WindowEvent::Resized(physical_size) => {
                                self.resize(*physical_size);
                            }
                            WindowEvent::KeyboardInput { event, .. } => {
                                if let winit::keyboard::PhysicalKey::Code(key) = event.physical_key {
                                    self.controller.process_keyboard(key, event.state == winit::event::ElementState::Pressed);
                                }
                            }
                            WindowEvent::MouseInput { state, button, .. } => {
                                match button {
                                    winit::event::MouseButton::Left => 
                                        self.controller.left_mouse_pressed = *state == winit::event::ElementState::Pressed,
                                    winit::event::MouseButton::Right => 
                                        self.controller.right_mouse_pressed = *state == winit::event::ElementState::Pressed,
                                    _ => {}
                                }
                            }
                            WindowEvent::CursorMoved { position, .. } => {
                                let delta_x = position.x as f32 - 400.0; // rough center estimate
                                let delta_y = position.y as f32 - 300.0;
                                self.controller.process_mouse(delta_x * 0.01, delta_y * 0.01);
                            }
                            WindowEvent::MouseWheel { delta, .. } => {
                                match delta {
                                    winit::event::MouseScrollDelta::LineDelta(_, dy) => {
                                        self.controller.process_scroll(*dy);
                                    }
                                    winit::event::MouseScrollDelta::PixelDelta(p) => {
                                        self.controller.process_scroll(p.y as f32 / 100.0);
                                    }
                                }
                            }
                            WindowEvent::RedrawRequested => {
                                let now = std::time::Instant::now();
                                let dt = now - last_time;
                                last_time = now;
                                
                                self.update(dt);
                                if let Err(e) = self.render() {
                                    log::error!("Render error: {:?}", e);
                                    if e == wgpu::SurfaceError::Lost {
                                        // Recreate the surface if lost
                                        self.resize(self.window.inner_size());
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Event::AboutToWait => {
                    // Request redraw for smooth animation
                    self.window.request_redraw();
                }
                _ => {}
            }
        }).map_err(|e| anyhow::anyhow!("Event loop error: {:?}", e))
    }

    fn update(&mut self, dt: std::time::Duration) {
        // Update camera controller
        self.controller.update_camera(&mut self.camera, dt);

        // Update trajectory renderer if trajectory exists
        if let Some(ref trajectory) = self.trajectory {
            self.trajectory_renderer.update_trajectory(
                &self.wgpu_context.device,
                &self.wgpu_context.queue,
                trajectory,
            );

            // Update current camera frame position
            if let Some(current_camera) = trajectory.interpolate_camera(self.current_time) {
                self.trajectory_renderer.update_camera_frame(
                    &self.wgpu_context.device,
                    &self.wgpu_context.queue,
                    current_camera.position(),
                    current_camera.rotation(),
                );
            }
        }

        // Update current image texture based on time
        self.update_current_image();
    }

    fn update_current_image(&mut self) {
        // Get the current image frame info for UI display
        if let Some(ref image_frames) = self.image_frames {
            if let Some(image_frame) = image_frames.get_image_at_time(self.current_time) {
                // Update current image path (may be None if no image for this frame)
                self.current_image_path = image_frame.image_path.clone();

                // If there's no image for this frame, clear any cached texture so UI updates correctly
                if self.current_image_path.is_none() {
                    self.current_image_texture = None;
                }
            }
        }
    }

    // Ray casting method to find intersection with point cloud
    fn ray_cast_to_point_cloud(&self, ray_origin: Point3<f32>, ray_direction: Vector3<f32>) -> Option<Point3<f32>> {
        let mut closest_hit: Option<(f32, Point3<f32>)> = None;
        let threshold = 0.1; // Distance threshold for "hitting" a point
        
        // Check against main point cloud first
        if let Some(ref pointcloud_renderer) = self.pointcloud_renderer {
            // Note: We need access to the point cloud data. For now, we'll use a simple approach
            // In a real implementation, you would have access to the original point data
        }
        
        // Check against multi-frame point clouds
        if let Some(ref multi_frame_manager) = self.multi_frame_manager {
            let render_frames = multi_frame_manager.get_render_frames(self.current_time);
            
            for frame_data in render_frames.iter() { // Check all loaded frames for better accuracy
                for &(point_pos, _color) in &frame_data.pointcloud.points {
                    // Calculate distance from ray to point
                    let to_point = point_pos - ray_origin;
                    let projection_length = to_point.dot(ray_direction);
                    
                    if projection_length > 0.0 { // Point is in front of camera
                        let closest_point_on_ray = ray_origin + ray_direction * projection_length;
                        let distance = (point_pos - closest_point_on_ray).magnitude();
                        
                        if distance < threshold {
                            // Check if this is the closest hit
                            match closest_hit {
                                Some((current_distance, _)) if projection_length < current_distance => {
                                    closest_hit = Some((projection_length, point_pos));
                                }
                                None => {
                                    closest_hit = Some((projection_length, point_pos));
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        
        closest_hit.map(|(_, pos)| pos)
    }

    fn load_image_for_egui(&mut self, image_path: &str) -> Result<egui::TextureId, anyhow::Error> {
        // Load image from file
        let image = image::open(image_path)?;
        let rgba = image.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let pixels = rgba.as_flat_samples();
        
        // Create egui color image
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_slice());
        
        // Upload to egui and get the TextureId - use a unique name for each texture
        let texture_name = format!("camera_frame_{}_{}", 
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            self.current_time as u64
        );
        
        let texture_handle = self.ui_renderer.winit.egui_ctx().load_texture(
            texture_name,
            color_image,
            Default::default()
        );
        
        Ok(texture_handle.id())
    }

    fn render(&mut self) -> Result<(), wgpu::SurfaceError> {
        // Update multi-frame point cloud manager
        if let Some(ref mut manager) = self.multi_frame_manager {
            if let Err(e) = manager.update_time(self.current_time) {
                log::error!("Failed to update multi-frame point cloud: {}", e);
            }
        }
        
        // Update camera position if following trajectory
        // Handle follow-camera toggle: only save/restore controller state (do not restore camera position)
        // if self.follow_camera_view && !self.follow_camera_prev {
        //     // enabling follow: save current controller state
        //     self.saved_controller = Some(self.controller.clone());
        // } else if !self.follow_camera_view && self.follow_camera_prev {
        //     // disabling follow: discard saved controller (do not restore) to avoid any overwrite of camera
        //     if self.saved_controller.is_some() {
        //         self.saved_controller = None;
        //     }
        // }
        // self.follow_camera_prev = self.follow_camera_view;

        if self.follow_camera_view {
            if let Some(ref trajectory) = self.trajectory {
                if let Some(current_frame) = trajectory.interpolate_camera(self.current_time) {
                    // Set camera position to match the trajectory frame (position already flipped on load)
                    self.camera.position = current_frame.position();

                    // Build camera rotation that respects the world X-mirror.
                    // Approach: compute world-space forward and up vectors from the frame rotation,
                    // apply the X mirror to those vectors, then construct an orthonormal basis
                    // (right, up, forward) and convert to a quaternion.
                    let q_frame = current_frame.rotation();
                    // camera local axes: forward = +Z, up = +Y
                    let mut forward_world = q_frame.rotate_vector(Vector3::new(0.0, 0.0, 1.0));
                    let mut up_world = q_frame.rotate_vector(Vector3::new(0.0, 1.0, 0.0));

                    // Apply global X mirror to these vectors to match flipped world coords
                    forward_world.x = -forward_world.x;
                    up_world.x = -up_world.x;

                    // Build orthonormal basis: right, up, forward (columns)
                    let right = up_world.cross(forward_world).normalize();
                    let up = forward_world.cross(right).normalize();
                    let f = forward_world.normalize();

                    let rot_mat = Matrix3::from_cols(right, up, f);
                    let mirrored_quat: Quaternion<f32> = Quaternion::from(rot_mat);
                    // Use conjugate to match camera convention used elsewhere
                    self.camera.rotation = mirrored_quat.conjugate();
                    let q_180 = Quaternion::new(0.0,0.0,0.0,-1.0);
                    self.camera.rotation = q_180 * self.camera.rotation;
                }
            }
        }
        
        let output = match self.surface.get_current_texture() {
            Ok(output) => output,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.wgpu_context.device, &self.config);
                self.surface.get_current_texture()?
            }
            Err(e) => return Err(e),
        };
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self.wgpu_context.device.create_command_encoder(
            &wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            }
        );

        // Render 3D scene
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.1,
                            g: 0.2,
                            b: 0.3,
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
            });

            let view_proj_matrix = self.camera.proj_matrix() * self.camera.view_matrix();

            // Render main point cloud (controllable via UI toggle)
            if self.show_main_pointcloud {
                if let Some(ref mut pointcloud_renderer) = self.pointcloud_renderer {
                    pointcloud_renderer.render(
                        &mut render_pass,
                        &view_proj_matrix,
                        self.world_point_size, // adjustable world point size
                        output.texture.size().width,
                        output.texture.size().height,
                        &self.wgpu_context.queue,
                    );
                }
            }
            
            // Render multi-frame point clouds with optimized caching
            if let Some(ref multi_frame_manager) = self.multi_frame_manager {
                // Only update multi-frame rendering if time changed significantly (performance optimization)
                let time_changed = (self.current_time - self.last_rendered_time).abs() > 0.01;
                
                if time_changed {
                    let render_frames = multi_frame_manager.get_render_frames(self.current_time);
                    
                    // 渲染前后50帧中的多个帧，保证数十万点的显示
                    for (i, frame_data) in render_frames.iter().enumerate() {
                        // if i >= 15 { break; } // 增加到15帧，提供更多点云
                        
                        // 放宽过滤条件，显示更多点云
                        if frame_data.alpha >= 0.99 { continue; } // 只跳过当前帧
                        
                        // 降低点数阀值，显示更多帧
                        // if frame_data.pointcloud.points.len() < 5000 { continue; }
                        
                        // Get or create cached renderer for this frame
                        let frame_num = frame_data.frame_number;
                        if !self.cached_multiframe_renderers.contains_key(&frame_num) {
                            let renderer = MultiFramePointCloudRenderer::new(
                                &self.wgpu_context.device,
                                &self.config,
                                &frame_data.pointcloud.points,
                            );
                            self.cached_multiframe_renderers.insert(frame_num, renderer);
                        }
                        
                        // Use cached renderer
                        if let Some(renderer) = self.cached_multiframe_renderers.get_mut(&frame_num) {
                            renderer.render(
                                &mut render_pass,
                                &view_proj_matrix,
                                // amplify per-frame multiplier so points are more visible
                                self.multiframe_point_size * (5.0 + frame_data.alpha), // Make points bigger
                                output.texture.size().width,
                                output.texture.size().height,
                                &self.wgpu_context.queue,
                            );
                        }
                    }
                    
                    // 清理老的缓存渲染器以节省内存 (保持最近50帧)
                    let current_frame = multi_frame_manager.time_to_frame(self.current_time);
                    self.cached_multiframe_renderers.retain(|&frame_num, _| {
                        (frame_num as i32 - current_frame as i32).abs() <= 50
                    });
                }
            }

            // Render trajectory and camera frame if enabled
            if self.show_trajectory || self.show_camera_frame {
                self.trajectory_renderer.render(
                    &mut render_pass,
                    &view_proj_matrix,
                    &self.wgpu_context.queue,
                    self.show_trajectory,
                    self.show_camera_frame,
                    self.show_debug_ray && !self.image_click_debug_only,
                );
            }
            
            // Render click markers (for now, we'll use the trajectory renderer to draw simple points)
            if !self.world_click_markers.is_empty() {
                // Create larger visible markers using the multi-frame renderer which supports point_size
                for marker_pos in &self.world_click_markers {
                    let marker_points = vec![(*marker_pos, [1.0, 0.0, 0.0])]; // Red color
                    let mut marker_renderer = MultiFramePointCloudRenderer::new(
                        &self.wgpu_context.device,
                        &self.config,
                        &marker_points,
                    );

                    // render with a large point size for visibility
                    marker_renderer.render(
                        &mut render_pass,
                        &view_proj_matrix,
                        30.0,
                        output.texture.size().width,
                        output.texture.size().height,
                        &self.wgpu_context.queue,
                    );
                }
                
                println!("Rendered {} click markers", self.world_click_markers.len());
            }
        }

        // Render UI
        let ui_output = self.ui();
        if let Some(egui_output) = ui_output {
            let platform_output = egui_output.platform_output.clone();
            self.ui_renderer.winit.handle_platform_output(&self.window, platform_output);
            
            let ui_state = self.ui_renderer.prepare(
                PhysicalSize {
                    width: output.texture.size().width,
                    height: output.texture.size().height,
                },
                self.window.scale_factor() as f32,
                &self.wgpu_context.device,
                &self.wgpu_context.queue,
                &mut encoder,
                egui_output,
            );

            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("UI Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            }).forget_lifetime();

            self.ui_renderer.render(&mut render_pass, &ui_state);
            self.ui_renderer.cleanup(ui_state);
        }

        self.wgpu_context.queue.submit([encoder.finish()]);
        output.present();

        Ok(())
    }

    fn ui(&mut self) -> Option<egui::FullOutput> {
        let input = self.ui_renderer.winit.take_egui_input(&self.window);
        let ctx = self.ui_renderer.winit.egui_ctx();
        
        // Store click events to process outside the closure
        let mut pending_image_click: Option<(f32, f32, f32, f32, u32, f64)> = None; // (pixel_x, pixel_y, width, height, frame_number, timestamp)

        let full_output = ctx.run(input, |ctx| {
            // Control panel
            egui::Window::new("Camera Trajectory Control")
                .default_width(300.0)
                .show(&ctx, |ui| {
                    ui.heading("Timeline Control");
                    
                    if let Some(ref trajectory) = self.trajectory {
                        // 显示基本信息
                        let total_frames = self.multi_frame_manager.as_ref().map_or(0, |m| m.loaded_frames.len());
                        ui.label(format!("Total Duration: {:.2}s ({} frames)", trajectory.total_duration, total_frames));
                        
                        // 当前帧号显示
                        let current_frame = self.multi_frame_manager.as_ref().map_or(0, |m| m.time_to_frame(self.current_time));
                        ui.label(format!("Current Frame: {} / {}", current_frame, total_frames.saturating_sub(1)));
                        
                        // 显示当前外参文件名
                        if let Some(camera) = trajectory.cameras.get(current_frame) {
                            if let Some(ref extrinsics_path) = camera.image_path {
                                // 只显示文件名部分，不显示完整路径
                                if let Some(file_name) = std::path::Path::new(extrinsics_path).file_name() {
                                    ui.label(format!("Extrinsics: {}", file_name.to_string_lossy()));
                                } else {
                                    ui.label(format!("Extrinsics: {}", extrinsics_path));
                                }
                            }
                        }
                        
                        ui.separator();
                        
                        // 精确的时间控制
                        let mut time = self.current_time as f32;
                        let response = ui.add(egui::Slider::new(&mut time, 0.0..=trajectory.total_duration as f32)
                            .text("Time (s)")
                            .show_value(true)
                            .fixed_decimals(2));
                        if response.changed() {
                            self.current_time = time as f64;
                        }
                        
                        ui.separator();
                        
                        // 帧级别控制
                        ui.label("Frame Navigation:");
                        ui.horizontal(|ui| {
                            if ui.button("← Prev").clicked() {
                                if let Some(ref manager) = self.multi_frame_manager {
                                    let current_frame = manager.time_to_frame(self.current_time);
                                    if current_frame > 0 {
                                        self.current_time = manager.frame_to_time(current_frame - 1);
                                    }
                                }
                            }
                            if ui.button("Next →").clicked() {
                                if let Some(ref manager) = self.multi_frame_manager {
                                    let current_frame = manager.time_to_frame(self.current_time);
                                    let max_frame = manager.loaded_frames.len().saturating_sub(1);
                                    if current_frame < max_frame {
                                        self.current_time = manager.frame_to_time(current_frame + 1);
                                    }
                                }
                            }
                        });
                        
                        // 10帧跳跃控制
                        ui.horizontal(|ui| {
                            if ui.button("←← -10").clicked() {
                                if let Some(ref manager) = self.multi_frame_manager {
                                    let current_frame = manager.time_to_frame(self.current_time);
                                    let new_frame = current_frame.saturating_sub(10);
                                    self.current_time = manager.frame_to_time(new_frame);
                                }
                            }
                            if ui.button("+10 →→").clicked() {
                                if let Some(ref manager) = self.multi_frame_manager {
                                    let current_frame = manager.time_to_frame(self.current_time);
                                    let max_frame = manager.loaded_frames.len().saturating_sub(1);
                                    let new_frame = (current_frame + 10).min(max_frame);
                                    self.current_time = manager.frame_to_time(new_frame);
                                }
                            }
                        });
                        
                        // 100帧跳跃控制
                        ui.horizontal(|ui| {
                            if ui.button("←←← -100").clicked() {
                                if let Some(ref manager) = self.multi_frame_manager {
                                    let current_frame = manager.time_to_frame(self.current_time);
                                    let new_frame = current_frame.saturating_sub(100);
                                    self.current_time = manager.frame_to_time(new_frame);
                                }
                            }
                            if ui.button("+100 →→→").clicked() {
                                if let Some(ref manager) = self.multi_frame_manager {
                                    let current_frame = manager.time_to_frame(self.current_time);
                                    let max_frame = manager.loaded_frames.len().saturating_sub(1);
                                    let new_frame = (current_frame + 100).min(max_frame);
                                    self.current_time = manager.frame_to_time(new_frame);
                                }
                            }
                        });
                        
                        ui.separator();
                        
                        // Display controls
                        ui.checkbox(&mut self.show_trajectory, "Show Trajectory Line");
                        ui.checkbox(&mut self.show_camera_frame, "Show Camera Frame");
                        ui.checkbox(&mut self.show_main_pointcloud, "Show Main Point Cloud Map");
                        ui.checkbox(&mut self.show_debug_ray, "Show Debug Ray");
                        
                        ui.separator();
                        
                        // World map point cloud controls
                        ui.label("World Map Point Cloud Settings:");
                        ui.add(egui::Slider::new(&mut self.world_point_size, 0.1..=10.0)
                            .text("Point Size")
                            .show_value(true));
                        
                        ui.separator();
                        
                        // Multi-frame point cloud controls
                        ui.label("Multi-frame Point Cloud Settings:");
                        ui.add(egui::Slider::new(&mut self.multiframe_point_size, 0.1..=10.0)
                            .text("Point Size")
                            .show_value(true));
                        ui.separator();
                        ui.label("External 3DGS Viewer:");
                        ui.horizontal(|ui| {
                            ui.label("Viewer exe:");
                            ui.text_edit_singleline(&mut self.external_viewer_path);
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Launch 3DGS (first 1000 frames)").clicked() {
                                // determine current frame (fallback to 0 if no manager)
                                let current_frame = if let Some(ref mgr) = self.multi_frame_manager {
                                    mgr.time_to_frame(self.current_time)
                                } else { 0 };

                                if current_frame <= 1000 {
                                    // spawn process with two args (ply and cameras.json)
                                    let exe = self.external_viewer_path.clone();
                                    let ply = "3DGSresource\\innowall\\point_cloud.ply".to_string();
                                    let cams = "3DGSresource\\innowall\\cameras.json".to_string();
                                    if let Err(e) = std::process::Command::new(exe)
                                        .arg(ply)
                                        .arg(cams)
                                        .spawn() {
                                        log::error!("Failed to launch external viewer: {}", e);
                                    }
                                } else {
                                    log::info!("Current frame {} > 1000, not launching external viewer", current_frame);
                                }
                            }
                        });
                        
                        ui.separator();
                        
                        // Color format control
                        if ui.checkbox(&mut self.use_bgr, "Use BGR color order").changed() {
                            // Reload point cloud with new color format
                            if let Ok(file) = std::fs::File::open("innowing.ply") {
                                if let Ok(standard_pc) = StandardPointCloud::load_ply_with_bgr(file, self.use_bgr) {
                                    let new_renderer = MultiFramePointCloudRenderer::new(
                                        &self.wgpu_context.device, 
                                        &self.config, 
                                        &standard_pc.points
                                    );
                                    self.pointcloud_renderer = Some(new_renderer);
                                    self.num_points = standard_pc.points.len();
                                }
                            }
                        }
                        
                        ui.separator();
                        
                        if let Some(current_camera) = trajectory.interpolate_camera(self.current_time) {
                            ui.label("Current Camera:");
                            ui.label(format!("Position: ({:.2}, {:.2}, {:.2})", 
                                current_camera.position[0], 
                                current_camera.position[1], 
                                current_camera.position[2]));
                            ui.label(format!("Time: {:.2}s", current_camera.timestamp));
                        }
                        
                        ui.separator();
                        
                        // Image info
                        if let Some(ref image_frames) = self.image_frames {
                            ui.label(format!("Image Frames: {} loaded", image_frames.frames.len()));
                            if let Some(current_image) = image_frames.get_image_at_time(self.current_time) {
                                ui.label(format!("Current Frame: frame_{:04}", current_image.frame_number));
                            }
                        } else {
                            ui.label("No image frames loaded");
                        }
                    } else {
                        ui.label("No trajectory loaded");
                    }
                });

            // Image display window
            egui::Window::new("Camera View")
                .default_width(400.0)
                .default_height(300.0)
                .resizable(true)
                .show(&ctx, |ui| {
                    // 调试开关：只显示点击坐标与圈，不做射线
                    ui.checkbox(&mut self.image_click_debug_only, "仅调试点击坐标（禁用射线）");
                    ui.separator();
                    if let Some(ref image_frames) = self.image_frames {
                        if let Some(current_image) = image_frames.get_image_at_time(self.current_time) {
                            ui.label(format!("Frame: {} (Time: {:.2}s)", 
                                current_image.frame_number, 
                                current_image.timestamp));

                            // Debug: show image path if present
                            match &current_image.image_path {
                                Some(path) => {
                                    ui.small(format!("Path: {}", path));
                                    ui.small(format!("File exists: {}", std::path::Path::new(path).exists()));
                                }
                                None => {
                                    ui.small("Path: <no image>");
                                }
                            }
                            
                            ui.separator();
                            
                            // Check if we need to load a new image
                            let need_new_image = match (&self.current_image_path, &current_image.image_path) {
                                (Some(curr), Some(new)) => curr != new,
                                (None, Some(_)) => true,
                                (_, None) => false, // No image expected for this frame
                            };
                            
                            // Always try to display debug info
                            ui.small(format!("Need new image: {}", need_new_image));
                            ui.small(format!("Has cached texture: {}", self.current_image_texture.is_some()));
                            
                            if need_new_image {
                                // If this frame has an image, try to load it; otherwise clear texture
                                if let Some(ref img_path) = current_image.image_path {
                                    if std::path::Path::new(img_path).exists() {
                                        match image::open(img_path) {
                                            Ok(img) => {
                                                let rgba = img.to_rgba8();
                                                let size = [rgba.width() as usize, rgba.height() as usize];
                                                let image_buffer = egui::ColorImage::from_rgba_unmultiplied(
                                                    size,
                                                    rgba.as_flat_samples().as_slice()
                                                );

                                                // Create new texture
                                                let texture_handle = ctx.load_texture(
                                                    "current_camera_frame",
                                                    image_buffer,
                                                    Default::default()
                                                );

                                                self.current_image_texture = Some(texture_handle);
                                                self.current_image_path = Some(img_path.clone());
                                                ui.small("✓ Image loaded successfully!");
                                            }
                                            Err(e) => {
                                                ui.label(format!("Failed to load image: {}", e));
                                                ui.small(img_path);
                                                self.current_image_texture = None;
                                                self.current_image_path = Some(img_path.clone());
                                            }
                                        }
                                    } else {
                                        ui.small(format!("Image file missing: {}", img_path));
                                        self.current_image_texture = None;
                                        self.current_image_path = Some(img_path.clone());
                                    }
                                } else {
                                    // No image for this frame: clear any cached texture and path
                                    self.current_image_texture = None;
                                    self.current_image_path = None;
                                }
                            }

                            // Display the cached image if available
                            if let Some(ref texture_handle) = self.current_image_texture {
                                let available_size = ui.available_size();
                                let max_size = egui::Vec2::new(
                                    available_size.x.min(400.0), 
                                    available_size.y - 60.0
                                );
                                
                                // Calculate actual image display size
                                let texture_size = texture_handle.size_vec2();
                                let aspect_ratio = texture_size.x / texture_size.y;
                                let display_size = if max_size.x / max_size.y > aspect_ratio {
                                    egui::Vec2::new(max_size.y * aspect_ratio, max_size.y)
                                } else {
                                    egui::Vec2::new(max_size.x, max_size.x / aspect_ratio)
                                };
                                
                                // Create interactive image with proper sense
                                let image_response = ui.add(
                                    egui::Image::new(texture_handle)
                                        .max_size(max_size)
                                        .fit_to_original_size(1.0)
                                        .corner_radius(5.0)
                                        .sense(egui::Sense::click_and_drag()) // Better interaction
                                );
                                
                                // Handle image clicks
                                if image_response.clicked() {
                                    if let Some(click_pos) = image_response.interact_pointer_pos() {
                                        // Convert click position to image coordinates
                                        let image_rect = image_response.rect;
                                        let relative_pos = click_pos - image_rect.min;
                                        
                                        // Convert to pixel coordinates in original image
                                        let pixel_x = (relative_pos.x / image_rect.width()) * texture_size.x;
                                        let pixel_y = (relative_pos.y / image_rect.height()) * texture_size.y;
                                        
                                        // Store click event for processing outside closure
                                        if let Some(current_image) = image_frames.get_image_at_time(self.current_time) {
                                            pending_image_click = Some((
                                                pixel_x, 
                                                pixel_y, 
                                                texture_size.x, 
                                                texture_size.y,
                                                current_image.frame_number,
                                                current_image.timestamp
                                            ));
                                        }
                                    }
                                }
                                
                                // Display click information
                                if let Some((pixel_x, pixel_y)) = self.image_click_position {
                                    ui.separator();
                                    ui.label(format!("Last click: ({:.1}, {:.1}) pixels", pixel_x, pixel_y));
                                    
                                    if let Some(ref click_info) = self.last_image_click {
                                        if let Some(world_pos) = click_info.world_position {
                                            ui.label(format!("World position: ({:.2}, {:.2}, {:.2})", 
                                                world_pos.x, world_pos.y, world_pos.z));
                                        }
                                    }
                                    
                                    ui.label(format!("Total 3D markers: {}", self.world_click_markers.len()));
                                }

                                // 在图像上绘制红色圆圈标记点击位置
                                if let Some((px, py)) = self.image_click_position {
                                    let image_rect = image_response.rect;
                                    // 将像素坐标映射到当前显示矩形坐标
                                    let disp_x = image_rect.min.x + (px / texture_size.x) * image_rect.width();
                                    let disp_y = image_rect.min.y + (py / texture_size.y) * image_rect.height();
                                    let center = egui::pos2(disp_x, disp_y);
                                    let painter = ui.painter_at(image_rect);
                                    // 画红色空心圆圈
                                    painter.circle_stroke(center, 6.0, egui::Stroke { width: 2.0, color: egui::Color32::RED });
                                    // 再画一个半透明实心点提升可见性
                                    painter.circle_filled(center, 3.0, egui::Color32::from_rgba_unmultiplied(255, 0, 0, 140));
                                }
                            } else {
                                ui.label("❌ No image texture available");
                                match &current_image.image_path {
                                    Some(p) => {
                                        if !std::path::Path::new(p).exists() {
                                            ui.label("❌ Image file not found");
                                            ui.small(p);
                                        }
                                    }
                                    None => {
                                        ui.small("No image path for this frame");
                                    }
                                }
                            }
                        } else {
                            ui.label("No image for current time");
                        }
                    } else {
                        ui.label("No image frames loaded");
                        ui.label("Expected path: resource/camera0/");
                    }
                });

            // Info panel
            egui::Window::new("Controls")
                .default_width(200.0)
                .show(&ctx, |ui| {
                    ui.label("Yellow line: Camera trajectory");
                    ui.label("Red pyramid: Current camera");
                    ui.separator();
                    
                    ui.checkbox(&mut self.follow_camera_view, "Follow Camera View");
                    ui.separator();
                    
                    ui.label(format!("Point Cloud: {} points", self.num_points));
                    
                    // Multi-frame point cloud info
                    if let Some(ref manager) = self.multi_frame_manager {
                        let (loaded_count, range_start, range_end) = manager.get_stats();
                        ui.small(format!("Multi-frame: {}-{} (loaded: {})", 
                                range_start, range_end, loaded_count));
                    }
                    
                    ui.separator();
                    ui.label("🎮 Movement Controls:");
                    ui.small("WASD: Forward/Back/Left/Right");
                    ui.small("QE: Up/Down");
                    ui.separator();
                    ui.label("🔄 Rotation Controls:");
                    ui.small("Mouse: Look around (drag)");
                    ui.small("JK: Pitch (Up/Down look)");
                    ui.small("HL: Yaw (Left/Right turn)");  
                    ui.small("ZX: Roll (Left/Right tilt)");
                    ui.separator();
                    ui.label("🖱️ Other:");
                    ui.small("Scroll: Zoom");
                    ui.separator();
                    ui.label("Use Timeline panel to control trajectory");
                    ui.separator();
                    ui.label("Camera View panel shows the current");
                    ui.label("frame image at the selected time");
                });
        });
        
        // Process pending image click outside the closure
        if let Some((pixel_x, pixel_y, width, height, frame_number, timestamp)) = pending_image_click {
            // 记录像素坐标（UI 显示使用原始点击位置，origin: top-left）
            self.image_click_position = Some((pixel_x, pixel_y));
            println!("Image click pixel coords: ({:.1}, {:.1}) [origin: top-left]", pixel_x, pixel_y);

            // 若仅调试点击，则不进行射线/拾取等后续计算
            if self.image_click_debug_only {
                self.last_image_click = None; // 清空世界坐标等信息
            } else {
                // 变量用于存储最终计算出的世界空间射线方向，用于调试显示
                let mut final_world_ray = None;

                if let Some(ref trajectory) = self.trajectory {
                    if let Some(camera_transform) = trajectory.interpolate_camera(self.current_time) {
                        // =========================================================
                        // 新的射线计算逻辑：基于相机框的基向量 (Right, Up, Forward)
                        // =========================================================
                        
                        // 1. 复用 render 函数中的逻辑来构建世界空间下的相机基向量
                        //    这样可以确保射线的坐标系与看到的相机框完全一致
                        let q_frame = camera_transform.rotation();
                        // 原始局部轴: forward = +Z, up = +Y
                        let mut forward_world = q_frame.rotate_vector(Vector3::new(0.0, 0.0, 1.0));
                        let mut up_world = q_frame.rotate_vector(Vector3::new(0.0, 1.0, 0.0));

                        // 应用全局 X 镜像 (Web-Splat 特有)
                        forward_world.x = -forward_world.x;
                        up_world.x = -up_world.x;

                        // 构建正交基 (Right, Up, Forward)
                        let right = up_world.cross(forward_world).normalize();
                        let up = forward_world.cross(right).normalize();
                        let f = forward_world.normalize();

                        // 2. 获取内参
                        let calib_path = std::path::Path::new("calibration.json");
                        let mut fx = 400.0f32;
                        let mut fy = 400.0f32;
                        let mut cx = width / 2.0;
                        let mut cy = height / 2.0;
                        
                        if calib_path.exists() {
                            if let Ok(text) = std::fs::read_to_string(calib_path) {
                                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                                    if let Some(cam) = json.get("cameras").and_then(|c| c.get(0)) {
                                        fx = cam.get("fx").and_then(|v| v.as_f64()).unwrap_or(fx as f64) as f32;
                                        fy = cam.get("fy").and_then(|v| v.as_f64()).unwrap_or(fy as f64) as f32;
                                        cx = cam.get("cx").and_then(|v| v.as_f64()).unwrap_or(cx as f64) as f32;
                                        cy = cam.get("cy").and_then(|v| v.as_f64()).unwrap_or(cy as f64) as f32;
                                        println!("Loaded calibration: fx={}, fy={}, cx={}, cy={}", fx, fy, cx, cy);
                                    }
                                }
                            }
                        }

                        // 3. 计算归一化坐标 (使用原始 pixel_x, pixel_y，左上角原点)
                        let x_norm = (pixel_x - cx) / fx;
                        let y_norm = (pixel_y - cy) / fy;
                        
                        // 4. 组合世界空间射线
                        // 图像 X+ (右) -> 沿着相机 Right 方向
                        // 图像 Y+ (下) -> 沿着相机 Down 方向 (即 -Up)
                        // 图像中心 -> 沿着相机 Forward 方向
                        // 
                        // 用户反馈：左右上下全反了。
                        // 修正：翻转 X 和 Y 的方向
                        // -x_norm * right: 翻转左右
                        // +y_norm * up: 翻转上下 (原为 -y_norm * up)
                        let world_ray_dir = (-x_norm * right + y_norm * up + f).normalize();
                        
                        final_world_ray = Some(world_ray_dir);
                        
                        // 构造 click_info (使用原始坐标)
                        let mut click_info = ImageClickInfo::new(
                            pixel_x,
                            pixel_y,
                            width,
                            height,
                            frame_number,
                            timestamp
                        );
                        click_info.ndc_x = x_norm;
                        click_info.ndc_y = -y_norm; // 记录用于调试

                        println!("Ray (World): ({:.3}, {:.3}, {:.3})", world_ray_dir.x, world_ray_dir.y, world_ray_dir.z);

                        if let Some(hit_pos) = self.ray_cast_to_point_cloud(camera_transform.position(), world_ray_dir) {
                            self.world_click_markers.push(hit_pos);
                            click_info.world_position = Some(hit_pos);
                            println!("Ray hit at: ({:.2}, {:.2}, {:.2})", hit_pos.x, hit_pos.y, hit_pos.z);
                        } else {
                            let fallback_dist = 5.0;
                            let world_pos = camera_transform.position() + world_ray_dir * fallback_dist;
                            self.world_click_markers.push(world_pos);
                            println!("Ray cast missed, projected to fixed distance: ({:.2}, {:.2}, {:.2})", 
                                world_pos.x, world_pos.y, world_pos.z);
                        }
                        
                        self.last_image_click = Some(click_info);
                    }
                }

                // Update debug ray for visualization (long ray)
                if !self.image_click_debug_only {
                    if let Some(ref trajectory) = self.trajectory {
                        if let Some(camera_transform) = trajectory.interpolate_camera(self.current_time) {
                            if let Some(world_ray_dir) = final_world_ray {
                                let ray_start = camera_transform.position();
                                let ray_end_vec = ray_start.to_vec() + world_ray_dir * 100.0f32; // 100 units long
                                let ray_end = Point3::from_vec(ray_end_vec);
                                self.trajectory_renderer.update_debug_ray(&self.wgpu_context.device, &self.wgpu_context.queue, ray_start, ray_end);
                            }
                        }
                    }
                }
            }
        }
        
        Some(full_output)
    }

    fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.wgpu_context.device, &self.config);
            
            // Recreate depth texture
            self.depth_texture = self.wgpu_context.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Depth Texture"),
                size: wgpu::Extent3d {
                    width: new_size.width,
                    height: new_size.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            
            self.depth_view = self.depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        }
    }
}

fn main() -> Result<()> {
    env_logger::init();

    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("Usage: {} <point_cloud.ply> <trajectory_folder> <pointcloud_folder>", args[0]);
        eprintln!("Example: {} innowing.ply resource/extrinsics0 resource/pointcloud0", args[0]);
        std::process::exit(1);
    }

    let point_cloud_path = Path::new(&args[1]);
    let trajectory_path = Path::new(&args[2]);
    let pointcloud_folder = Path::new(&args[3]);

    let event_loop = EventLoop::new().unwrap();
    let window = event_loop.create_window(
        winit::window::WindowAttributes::default()
            .with_title("Camera Trajectory Viewer")
            .with_inner_size(PhysicalSize::new(1200, 800))
    )?;

    let app = pollster::block_on(CameraTrajectoryApp::new(window, point_cloud_path, trajectory_path, pointcloud_folder))?;
    app.run(event_loop)
}
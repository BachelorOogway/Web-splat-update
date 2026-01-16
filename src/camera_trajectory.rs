use serde::{Deserialize, Serialize};
use cgmath::{Point3, Quaternion, Matrix4, EuclideanSpace, Rotation, InnerSpace, Vector3};
use anyhow::Result;
use std::path::Path;
use ndarray::Array2;
use ndarray_npy; 

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageFrame {
    pub timestamp: f64,
    pub frame_number: u32,
    pub image_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ImageClickInfo {
    pub pixel_x: f32,
    pub pixel_y: f32,
    pub image_width: f32,
    pub image_height: f32,
    pub frame_number: u32,
    pub timestamp: f64,
    pub world_position: Option<cgmath::Point3<f32>>,
    // Normalized device coordinates of the last click (approx)
    pub ndc_x: f32,
    pub ndc_y: f32,
    // 查表缓存（静态）
    // 你可以根据实际需求放到全局或结构体里
    pub mapx: Option<Vec<f32>>,
    pub mapy: Option<Vec<f32>>,
}

impl ImageClickInfo {
    pub fn new(pixel_x: f32, pixel_y: f32, image_width: f32, image_height: f32, frame_number: u32, timestamp: f64) -> Self {
        Self {
            pixel_x,
            pixel_y,
            image_width,
            image_height,
            frame_number,
            timestamp,
            world_position: None,
            ndc_x: 0.0,
            ndc_y: 0.0,
                mapx: None,
                mapy: None,
        }
    }
    /// 加载 mapx/mapy 查表数据（建议在主流程启动时调用一次即可）
    pub fn load_maps(mapx_path: &str, mapy_path: &str) -> (Vec<f32>, Vec<f32>) {
        // Try to read as 2D float32 arrays using ndarray-npy
        let mapx_arr: Array2<f32> = ndarray_npy::read_npy(mapx_path).expect("解析 mapx.npy 失败: 读取为 ndarray::Array2<f32> 失败");
        let mapy_arr: Array2<f32> = ndarray_npy::read_npy(mapy_path).expect("解析 mapy.npy 失败: 读取为 ndarray::Array2<f32> 失败");

        // Ensure shapes match
        if mapx_arr.shape() != mapy_arr.shape() {
            panic!("mapx/mapy shape mismatch: {:?} vs {:?}", mapx_arr.shape(), mapy_arr.shape());
        }

        // Flatten in row-major order (same as numpy's ravel C-order)
        let mapx_vec = mapx_arr.into_raw_vec();
        let mapy_vec = mapy_arr.into_raw_vec();
        (mapx_vec, mapy_vec)
    }

    /// 查表：输入去畸变像素坐标，输出原始鱼眼像素坐标
    pub fn undistort_lookup(&self, x_undist: f32, y_undist: f32, width: usize, height: usize) -> Option<(f32, f32)> {
        let mapx = self.mapx.as_ref()?;
        let mapy = self.mapy.as_ref()?;
        let x = x_undist.round() as usize;
        let y = y_undist.round() as usize;
        if x < width && y < height {
            let idx = y * width + x;
            if idx < mapx.len() && idx < mapy.len() {
                let orig_x = mapx[idx];
                let orig_y = mapy[idx];
                Some((orig_x, orig_y))
            } else {
                None
            }
        } else {
            None
        }
    }

        // Helper: approximate mapping from undistorted image pixel -> original fisheye pixel
        // using simple scale based on widths/heights. This is a cheap approximation when we
        // don't have the full undistort maps available. The input and output are in pixel coords.
        pub fn undistorted_to_original_pixel(
            x_undist: f32,
            y_undist: f32,
            undist_width: f32,
            undist_height: f32,
            orig_width: f32,
            orig_height: f32,
        ) -> (f32, f32) {
            let sx = orig_width / undist_width;
            let sy = orig_height / undist_height;
            (x_undist * sx, y_undist * sy)
        }

        // Fisheye inverse projection ported from moving.py logic: given original fisheye pixel
        // coordinates and intrinsics, compute a camera-space ray direction.
        // Returns Some(ray) on success, None on numerical failure.
        pub fn fisheye_backproject(
            x_px: f32,
            y_px: f32,
            fx: f32,
            fy: f32,
            cx: f32,
            cy: f32,
            k1: f32,
            k2: f32,
            k3: f32,
            k4: f32,
        ) -> Option<Vector3<f32>> {
            // normalize
            let x = (x_px - cx) / fx;
            let y = (y_px - cy) / fy;
            let r = (x * x + y * y).sqrt();

            // Handle center case
            if r < 1e-9 {
                return Some(Vector3::new(0.0, 0.0, 1.0));
            }

            // initial theta guess using r
            // inverse of theta + k1*theta^3 + ... approximately theta = r for small
            let mut theta = r;
            // Newton iterations to solve f(theta) = theta + k1*theta^3 + k2*theta^5 + k3*theta^7 + k4*theta^9 - r = 0
            for _ in 0..20 {
                let t2 = theta * theta;
                let t3 = t2 * theta;
                let t5 = t3 * t2;
                let t7 = t5 * t2;
                let t9 = t7 * t2;

                let f = theta + k1 * t3 + k2 * t5 + k3 * t7 + k4 * t9 - r;
                let df = 1.0 + 3.0 * k1 * t2 + 5.0 * k2 * Self::t4(theta) + 7.0 * k3 * Self::t6(theta) + 9.0 * k4 * Self::t8(theta);

                if df.abs() < 1e-12 {
                    break;
                }

                let delta = f / df;
                theta -= delta;
                if delta.abs() < 1e-6 {
                    break;
                }
            }

            // s = cos(theta) ??? In moving.py, z = cos(theta), and xy scaled by sin(theta)/r
            let z = theta.cos();
            let s = theta.sin() / r;
            let vx = x * s;
            let vy = y * s;
            let vz = z;

            let v = Vector3::new(vx, vy, vz).normalize();
            Some(v)
        }

        // helpers for powers to keep code readable
        pub fn t4(t: f32) -> f32 { t * t * t * t }
        pub fn t6(t: f32) -> f32 { t * t * t * t * t * t }
        pub fn t8(t: f32) -> f32 { t * t * t * t * t * t * t * t }

    pub fn calculate_world_position(&mut self, camera_transform: &CameraTransform, focal_length: f32, principal_point: (f32, f32)) -> Option<Point3<f32>> {
        // Standard camera intrinsics model:
        // x_screen = focal_length * (X_camera / Z_camera) + principal_point.0
        // y_screen = focal_length * (Y_camera / Z_camera) + principal_point.1
        
        // Convert pixel coordinates to normalized device coordinates
    // Convert pixel coordinates to normalized device coordinates
    // Note: image Y usually increases downwards, convert to camera coordinates where Y is up
    let ndc_x = (self.pixel_x - principal_point.0) / focal_length;
    let ndc_y = (principal_point.1 - self.pixel_y) / focal_length;
    self.ndc_x = ndc_x;
    self.ndc_y = ndc_y;
        
        // Create a ray direction in camera space (assuming depth = 1.0)
    // Use +Z as camera forward (OpenCV convention: camera looks towards +Z in camera space)
    let camera_ray_dir = Vector3::new(ndc_x, ndc_y, 1.0).normalize();
        
        // Transform ray to world space using camera's rotation
        let world_ray_dir = camera_transform.rotation() * camera_ray_dir;
        
        // Create a point along the ray at a reasonable distance (e.g., 5 units)
        // In a real implementation, you would intersect with scene geometry
        let ray_distance = 5.0;
        let world_position = camera_transform.position() + world_ray_dir * ray_distance;
        
        self.world_position = Some(world_position);
        self.world_position
    }

    pub fn calculate_world_position_with_depth(&mut self, camera_transform: &CameraTransform, focal_length: f32, principal_point: (f32, f32), depth: f32) -> Option<Point3<f32>> {
        // More accurate calculation if depth is known
    // Convert pixel coordinates to normalized camera coordinates (Y up)
    let ndc_x = (self.pixel_x - principal_point.0) / focal_length;
    let ndc_y = (principal_point.1 - self.pixel_y) / focal_length;
    self.ndc_x = ndc_x;
    self.ndc_y = ndc_y;
        
        // Create point in camera space at given depth
    // Use +depth along Z because camera forward is +Z (OpenCV convention)
    let camera_point = Vector3::new(ndc_x * depth, ndc_y * depth, depth);
        
        // Transform to world space
        let world_offset = camera_transform.rotation() * camera_point;
        let world_position = camera_transform.position() + world_offset;
        
        self.world_position = Some(world_position);
        self.world_position
    }
}

#[derive(Debug, Clone)]
pub struct ImageFrames {
    pub frames: Vec<ImageFrame>,
    pub total_duration: f64,
}

impl ImageFrames {
    pub fn from_image_folder(folder_path: &Path, extrinsics_folder: Option<&Path>, time_interval: f64, start_frame: u32) -> Result<Self, anyhow::Error> {
        let mut frames = Vec::new();
        let mut image_files: Vec<(u32, std::path::PathBuf)> = Vec::new();
        
        // Collect all image files
        if folder_path.exists() && folder_path.is_dir() {
            for entry in std::fs::read_dir(folder_path)? {
                let entry = entry?;
                let path = entry.path();
                if let Some(ext) = path.extension() {
                    if let Some(ext_str) = ext.to_str() {
                        if ext_str.to_lowercase() == "png" || ext_str.to_lowercase() == "jpg" || ext_str.to_lowercase() == "jpeg" {
                            if let Some(file_name) = path.file_stem().and_then(|s| s.to_str()) {
                                if file_name.starts_with("frame_") {
                                    if let Some(num_str) = file_name.strip_prefix("frame_") {
                                        if let Ok(num) = num_str.parse::<u32>() {
                                            image_files.push((num, path));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        
        // Sort files by parsed frame number
        image_files.sort_by_key(|(num, _)| *num);

        println!("Found {} image files", image_files.len());

        if image_files.is_empty() {
            return Err(anyhow::anyhow!("No valid image frames found in folder"));
        }

        // Only load frames where BOTH image and extrinsics exist
        let mut valid_frame_ids = Vec::new();
        
        if let Some(ex_folder) = extrinsics_folder {
            // For each image, check if corresponding extrinsics file exists
            for (frame_id, image_path) in image_files.iter() {
                let extrinsics_file = ex_folder.join(format!("frame_{:04}.yaml", frame_id));
                if extrinsics_file.exists() {
                    valid_frame_ids.push((*frame_id, image_path.clone()));
                } else {
                    println!("Skipping frame {} - no matching extrinsics file", frame_id);
                }
            }
        } else {
            // No extrinsics folder specified, include all images
            valid_frame_ids = image_files;
        }

        if valid_frame_ids.is_empty() {
            return Err(anyhow::anyhow!("No frames found with both image and extrinsics"));
        }

        // Create ImageFrame entries with consecutive frame numbers starting from 0
        for (consecutive_frame_idx, (original_frame_id, image_path)) in valid_frame_ids.iter().enumerate() {
            let timestamp = consecutive_frame_idx as f64 * time_interval;

            frames.push(ImageFrame {
                timestamp,
                frame_number: consecutive_frame_idx as u32,  // Use consecutive index, not original ID
                image_path: Some(image_path.to_string_lossy().to_string()),
            });
        }
        
        if frames.is_empty() {
            return Err(anyhow::anyhow!("No valid image frames found in folder"));
        }
        
        let total_duration = frames.last().map(|f| f.timestamp).unwrap_or(0.0);
        
        println!("Loaded {} valid frames (with both image and extrinsics) with total duration {:.2}s", frames.len(), total_duration);
        
        Ok(ImageFrames {
            frames,
            total_duration,
        })
    }

    pub fn get_image_at_time(&self, time: f64) -> Option<&ImageFrame> {
        if self.frames.is_empty() {
            return None;
        }

        // Clamp time to valid range
        let time = time.max(0.0).min(self.total_duration);

        // Find the frame at or just before this time
        let mut best_frame = &self.frames[0];
        for frame in &self.frames {
            if frame.timestamp <= time {
                best_frame = frame;
            } else {
                break;
            }
        }

        Some(best_frame)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraTransform {
    pub timestamp: f64,
    pub position: [f32; 3],
    pub rotation: [f32; 4], // quaternion [x, y, z, w]
    pub image_path: Option<String>,
    pub frame_number: Option<u32>,
}

impl CameraTransform {
    pub fn position(&self) -> Point3<f32> {
        Point3::new(self.position[0], self.position[1], self.position[2])
    }

    pub fn rotation(&self) -> Quaternion<f32> {
        Quaternion::new(self.rotation[3], self.rotation[0], self.rotation[1], self.rotation[2])
    }

    pub fn view_matrix(&self) -> Matrix4<f32> {
        let rot_matrix: Matrix4<f32> = self.rotation().invert().into();
        let translation = Matrix4::from_translation(-self.position().to_vec());
        rot_matrix * translation
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraTrajectory {
    pub cameras: Vec<CameraTransform>,
    pub total_duration: f64,
}

impl CameraTrajectory {
    pub fn from_yaml(yaml_str: &str) -> Result<Self, anyhow::Error> {
        let cameras: Vec<CameraTransform> = serde_yaml::from_str(yaml_str)?;
        
        let total_duration = cameras.iter()
            .map(|c| c.timestamp)
            .fold(0.0f64, |acc, t| acc.max(t));

        Ok(CameraTrajectory {
            cameras: cameras.into_iter().map(|mut c| {
                // Flip X to match world/map orientation
                c.position[0] = -c.position[0];
                c
            }).collect(),
            total_duration,
        })
    }

    pub fn from_frame_folder(folder_path: &Path, time_interval: f64) -> Result<Self, anyhow::Error> {
        let mut cameras = Vec::new();
        let mut frame_files: Vec<(u32, std::path::PathBuf)> = Vec::new();
        
        // Collect all frame files
        if folder_path.exists() && folder_path.is_dir() {
            for entry in std::fs::read_dir(folder_path)? {
                let entry = entry?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("yaml") {
                    if let Some(file_name) = path.file_stem().and_then(|s| s.to_str()) {
                        if file_name.starts_with("frame_") {
                            if let Some(num_str) = file_name.strip_prefix("frame_") {
                                if let Ok(num) = num_str.parse::<u32>() {
                                    frame_files.push((num, path));
                                }
                            }
                        }
                    }
                }
            }
        }
        // Sort files by parsed frame number
        frame_files.sort_by_key(|(num, _)| *num);
        
        println!("Found {} extrinsics files", frame_files.len());
        
        // Load each frame file
        if frame_files.is_empty() {
            return Err(anyhow::anyhow!("No valid camera frames found in folder"));
        }

        // Check which extrinsics have corresponding images 
        let image_folder = std::path::Path::new("resource/camera0");
        let mut valid_extrinsics = Vec::new();
        
        for (original_frame_id, extrinsics_path) in frame_files.iter() {
            let image_file = image_folder.join(format!("frame_{:04}.png", original_frame_id));
            if image_file.exists() {
                valid_extrinsics.push((*original_frame_id, extrinsics_path.clone()));
            } else {
                println!("Skipping extrinsics frame {} - no matching image file", original_frame_id);
            }
        }

        if valid_extrinsics.is_empty() {
            return Err(anyhow::anyhow!("No extrinsics found with matching images"));
        }

        // Load extrinsics using consecutive frame numbers starting from 0
        for (consecutive_frame_idx, (original_frame_id, frame_file)) in valid_extrinsics.iter().enumerate() {
            if consecutive_frame_idx % 100 == 0 {
                println!("Processing extrinsics {}/{}", consecutive_frame_idx + 1, valid_extrinsics.len());
            }
            
            let yaml_content = match std::fs::read_to_string(frame_file) {
                Ok(content) => content,
                Err(e) => {
                    eprintln!("Failed to read {:?}: {}", frame_file, e);
                    continue;
                }
            };
            
            // Parse single camera frame format: camera0: { position: [...], rotation: [...] }
            let parsed: std::collections::HashMap<String, serde_yaml::Value> = match serde_yaml::from_str(&yaml_content) {
                Ok(data) => data,
                Err(e) => {
                    eprintln!("Failed to parse YAML in {:?}: {}", frame_file, e);
                    continue;
                }
            };
            
            if let Some(camera_data) = parsed.get("camera0") {
                if let (Some(pos_array), Some(rot_array)) = (
                    camera_data.get("position").and_then(|v| v.as_sequence()),
                    camera_data.get("rotation").and_then(|v| v.as_sequence())
                ) {
                    if pos_array.len() >= 3 && rot_array.len() >= 4 {
                        let position = [
                            -pos_array[0].as_f64().unwrap_or(0.0) as f32,
                            pos_array[1].as_f64().unwrap_or(0.0) as f32,
                            pos_array[2].as_f64().unwrap_or(0.0) as f32,
                        ];
                        let rotation = [
                            rot_array[0].as_f64().unwrap_or(0.0) as f32, // x
                            rot_array[1].as_f64().unwrap_or(0.0) as f32, // y  
                            rot_array[2].as_f64().unwrap_or(0.0) as f32, // z
                            rot_array[3].as_f64().unwrap_or(1.0) as f32, // w
                        ];
                        let timestamp = consecutive_frame_idx as f64 * time_interval;
                        cameras.push(CameraTransform {
                            timestamp,
                            position,
                            rotation,
                            image_path: Some(frame_file.to_string_lossy().to_string()),
                            frame_number: Some(consecutive_frame_idx as u32),  // Use consecutive index, not original ID
                        });
                    }
                }
            }
        }
        
        if cameras.is_empty() {
            return Err(anyhow::anyhow!("No valid camera frames found in folder"));
        }
        
        let total_duration = cameras.last().map(|c| c.timestamp).unwrap_or(0.0);
        
        println!("Loaded {} camera frames with total duration {:.2}s", cameras.len(), total_duration);
        
        Ok(CameraTrajectory {
            cameras,
            total_duration,
        })
    }

    pub fn interpolate_camera(&self, time: f64) -> Option<CameraTransform> {
        if self.cameras.is_empty() {
            return None;
        }

        // Clamp time to valid range
        let time = time.max(0.0).min(self.total_duration);

        // Find surrounding cameras
        let mut before_idx = 0;
        let mut after_idx = 0;

        for (i, camera) in self.cameras.iter().enumerate() {
            if camera.timestamp <= time {
                before_idx = i;
            } else {
                after_idx = i;
                break;
            }
        }

        // If we're exactly at a camera timestamp
        if before_idx == after_idx || self.cameras[before_idx].timestamp == time {
            return Some(self.cameras[before_idx].clone());
        }

        // Interpolate between cameras
        let before = &self.cameras[before_idx];
        let after = &self.cameras[after_idx];

        let t = (time - before.timestamp) / (after.timestamp - before.timestamp);
        let t = t.max(0.0).min(1.0);

        // Linear interpolation for position
        let pos_before = before.position();
        let pos_after = after.position();
        let interpolated_pos = pos_before + (pos_after - pos_before) * t as f32;

        // Spherical interpolation for rotation
        let rot_before = before.rotation();
        let rot_after = after.rotation();
        let interpolated_rot = rot_before.slerp(rot_after, t as f32);

        Some(CameraTransform {
            timestamp: time,
            position: [interpolated_pos.x, interpolated_pos.y, interpolated_pos.z],
            rotation: [interpolated_rot.v.x, interpolated_rot.v.y, interpolated_rot.v.z, interpolated_rot.s],
            image_path: None, // Don't interpolate image paths
            frame_number: None,
        })
    }

    pub fn get_trajectory_points(&self) -> Vec<Point3<f32>> {
        self.cameras.iter().map(|c| c.position()).collect()
    }
}
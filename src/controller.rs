use cgmath::*;
use num_traits::Float;
use std::f32::consts::PI;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
use web_time::Duration;

use winit::keyboard::KeyCode;

use crate::camera::{PerspectiveCamera, Camera};

#[derive(Debug, Clone)]
pub struct TouchState {
    pub touches: Vec<Touch>,
    pub last_touch_count: usize,
    pub last_pinch_distance: Option<f32>,
    pub last_touch_center: Option<(f32, f32)>,
}

#[derive(Debug, Clone)]
pub struct Touch {
    pub id: u64,
    pub position: (f32, f32),
    pub phase: TouchPhase,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchPhase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

impl TouchState {
    pub fn new() -> Self {
        Self {
            touches: Vec::new(),
            last_touch_count: 0,
            last_pinch_distance: None,
            last_touch_center: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CameraController {
    pub center: Point3<f32>,
    pub up: Option<Vector3<f32>>,
    amount: Vector3<f32>,
    shift: Vector2<f32>,
    rotation: Vector3<f32>,
    scroll: f32,
    pub speed: f32,
    pub sensitivity: f32,

    pub left_mouse_pressed: bool,
    pub right_mouse_pressed: bool,
    pub alt_pressed: bool,
    pub user_inptut: bool,

    // Touch support
    pub touch_state: TouchState,
    
    // Ray casting support
    pub raycast_mode: bool,
    pub raycast_markers: Vec<Point3<f32>>,
    pub raycast_threshold: f32,
    pub raycast_max_distance: f32,
}

impl CameraController {
    pub fn new(speed: f32, sensitivity: f32) -> Self {
        Self {
            center: Point3::origin(),
            amount: Vector3::zero(),
            shift: Vector2::zero(),
            rotation: Vector3::zero(),
            up: None,
            scroll: 0.0,
            speed,
            sensitivity,
            left_mouse_pressed: false,
            right_mouse_pressed: false,
            alt_pressed: false,
            user_inptut: false,
            touch_state: TouchState::new(),
            raycast_mode: false,
            raycast_markers: Vec::new(),
            raycast_threshold: 0.5,
            raycast_max_distance: 1000.0,
        }
    }

    pub fn process_keyboard(&mut self, key: KeyCode, pressed: bool) -> bool {
        let amount = if pressed { 1.0 } else { 0.0 };
        let processed = match key {
            KeyCode::KeyW | KeyCode::ArrowUp => {
                self.amount.z = amount;
                true
            }
            KeyCode::KeyS | KeyCode::ArrowDown => {
                self.amount.z = -amount;
                true
            }
            KeyCode::KeyA | KeyCode::ArrowLeft => {
                self.amount.x = -amount;
                true
            }
            KeyCode::KeyD | KeyCode::ArrowRight => {
                self.amount.x = amount;
                true
            }
            KeyCode::KeyQ => {
                self.amount.y = amount;  // Q: 向上平移
                true
            }
            KeyCode::KeyE => {
                self.amount.y = -amount;  // E: 向下平移
                true
            }
            KeyCode::KeyJ => {
                self.rotation.y += amount / self.sensitivity;  // J: 向下看 (pitch down)
                true
            }
            KeyCode::KeyK => {
                self.rotation.y += -amount / self.sensitivity;  // K: 向上看 (pitch up)
                true
            }
            KeyCode::KeyH => {
                self.rotation.x += -amount / self.sensitivity;  // H: 向左转 (yaw left)
                true
            }
            KeyCode::KeyL => {
                self.rotation.x += amount / self.sensitivity;  // L: 向右转 (yaw right)
                true
            }
            KeyCode::KeyZ => {
                self.rotation.z += -amount / self.sensitivity;  // Z: 向左翻滚 (roll left)
                true
            }
            KeyCode::KeyX => {
                self.rotation.z += amount / self.sensitivity;  // X: 向右翻滚 (roll right)
                true
            }
            KeyCode::Space => {
                self.amount.y = amount;  // 保留空格键上升（备用）
                true
            }
            KeyCode::ShiftLeft => {
                self.amount.y = -amount;  // 保留Shift键下降（备用）
                true
            }
            _ => false,
        };
        self.user_inptut = processed;
        return processed;
    }

    pub fn process_mouse(&mut self, mouse_dx: f32, mouse_dy: f32) {
        if self.left_mouse_pressed {
            self.rotation.x += mouse_dx as f32;
            self.rotation.y += mouse_dy as f32;
            self.user_inptut = true;
        }
        if self.right_mouse_pressed {
            self.shift.y += -mouse_dx as f32;
            self.shift.x += mouse_dy as f32;
            self.user_inptut = true;
        }
    }

    pub fn process_scroll(&mut self, dy: f32) {
        self.scroll += -dy;
        self.user_inptut = true;
    }

    pub fn process_touch(&mut self, touch: Touch) {
        // Update touch state
        match touch.phase {
            TouchPhase::Started => {
                self.touch_state.touches.push(touch);
            }
            TouchPhase::Moved => {
                if let Some(existing_touch) = self
                    .touch_state
                    .touches
                    .iter_mut()
                    .find(|t| t.id == touch.id)
                {
                    existing_touch.position = touch.position;
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.touch_state.touches.retain(|t| t.id != touch.id);
            }
        }

        self.handle_touch_gestures();
        self.user_inptut = true;
    }

    fn handle_touch_gestures(&mut self) {
        let touch_count = self.touch_state.touches.len();

        match touch_count {
            1 => {
                // Single touch - camera rotation
                let touch = &self.touch_state.touches[0];
                if let Some(last_center) = self.touch_state.last_touch_center {
                    let dx = touch.position.0 - last_center.0;
                    let dy = touch.position.1 - last_center.1;

                    // Scale the touch movement similar to mouse movement but with better mobile sensitivity
                    self.rotation.x += dx * 0.3; // Reduced sensitivity for more precise control
                    self.rotation.y += dy * 0.3;
                }
                self.touch_state.last_touch_center = Some(touch.position);
            }
            2 => {
                // Two touches - pinch to zoom and pan
                let touch1 = &self.touch_state.touches[0];
                let touch2 = &self.touch_state.touches[1];

                let center_x = (touch1.position.0 + touch2.position.0) / 2.0;
                let center_y = (touch1.position.1 + touch2.position.1) / 2.0;
                let current_center = (center_x, center_y);

                // Calculate distance for pinch gesture
                let dx = touch2.position.0 - touch1.position.0;
                let dy = touch2.position.1 - touch1.position.1;
                let current_distance = (dx * dx + dy * dy).sqrt();

                if let Some(last_distance) = self.touch_state.last_pinch_distance {
                    // Pinch to zoom with improved sensitivity
                    let distance_change = current_distance - last_distance;
                    let zoom_factor = distance_change * 0.005; // Adjusted for better mobile zoom control
                    self.scroll += zoom_factor;
                }

                if let Some(last_center) = self.touch_state.last_touch_center {
                    // Pan with two fingers - improved sensitivity for mobile
                    let center_dx = current_center.0 - last_center.0;
                    let center_dy = current_center.1 - last_center.1;

                    self.shift.y += -center_dx * 0.3; // Reduced sensitivity for more precise panning
                    self.shift.x += center_dy * 0.3;
                }

                self.touch_state.last_pinch_distance = Some(current_distance);
                self.touch_state.last_touch_center = Some(current_center);
            }
            _ => {
                // No touches or more than 2 touches - reset state
                self.touch_state.last_pinch_distance = None;
                self.touch_state.last_touch_center = None;
            }
        }

        self.touch_state.last_touch_count = touch_count;
    }

    pub fn clear_touch_state(&mut self) {
        self.touch_state.touches.clear();
        self.touch_state.last_touch_count = 0;
        self.touch_state.last_pinch_distance = None;
        self.touch_state.last_touch_center = None;
    }

    pub fn toggle_raycast_mode(&mut self) {
        self.raycast_mode = !self.raycast_mode;
    }

    pub fn clear_raycast_markers(&mut self) {
        self.raycast_markers.clear();
    }

    pub fn process_raycast(&mut self, screen_pos: (f32, f32), viewport_size: (f32, f32), camera: &PerspectiveCamera, point_cloud_positions: &[Point3<f32>]) {
        if !self.raycast_mode {
            return;
        }

        log::info!("Processing raycast at screen position: ({:.2}, {:.2})", screen_pos.0, screen_pos.1);

        // Convert screen coordinates to normalized device coordinates
        let ndc_x = (screen_pos.0 / viewport_size.0) * 2.0 - 1.0;
        // Screen Y increases downward (0 at top), NDC Y increases upward (-1 at bottom, +1 at top)
        // So we need to flip: when screen_y is small (top), ndc_y should be positive (top)
        let ndc_y = -((screen_pos.1 / viewport_size.1) * 2.0 - 1.0);

        log::info!("NDC coordinates: ({:.3}, {:.3})", ndc_x, ndc_y);

        // Create ray from camera
        let view_matrix = camera.view_matrix();
        let proj_matrix = camera.proj_matrix();
        let view_proj_inverse = (proj_matrix * view_matrix).invert().unwrap();

        let ray_start_clip = cgmath::vec4(ndc_x, ndc_y, 0.0, 1.0);
        let ray_end_clip = cgmath::vec4(ndc_x, ndc_y, 1.0, 1.0);

        let ray_start_world = view_proj_inverse * ray_start_clip;
        let ray_end_world = view_proj_inverse * ray_end_clip;

        let ray_start = Point3::new(
            ray_start_world.x / ray_start_world.w,
            ray_start_world.y / ray_start_world.w,
            ray_start_world.z / ray_start_world.w,
        );
        let ray_end = Point3::new(
            ray_end_world.x / ray_end_world.w,
            ray_end_world.y / ray_end_world.w,
            ray_end_world.z / ray_end_world.w,
        );

        let ray_direction = (ray_end - ray_start).normalize();

        log::info!("Ray start: ({:.3}, {:.3}, {:.3})", ray_start.x, ray_start.y, ray_start.z);
        log::info!("Ray direction: ({:.3}, {:.3}, {:.3})", ray_direction.x, ray_direction.y, ray_direction.z);
        log::info!("Checking against {} points", point_cloud_positions.len());

        // Find closest point in point cloud with improved algorithm
        let mut closest_point = None;
        let mut min_distance = f32::INFINITY;
        let mut candidates_found = 0;
        
        // Use a larger threshold for hitting a point (adjustable for 3DGS sparse points)
        let hit_threshold = self.raycast_threshold; // Use configurable threshold
        let max_ray_distance = self.raycast_max_distance; // Use configurable max distance

        for (i, &point) in point_cloud_positions.iter().enumerate() {
            let to_point = point.to_vec() - ray_start.to_vec();
            let projection_length = to_point.dot(ray_direction);
            
            // Skip points behind the camera or too far away
            if projection_length < 0.0 || projection_length > max_ray_distance {
                continue;
            }
            
            let closest_point_on_ray = ray_start.to_vec() + ray_direction * projection_length;
            let distance_to_ray = (point.to_vec() - closest_point_on_ray).magnitude();
            
            if distance_to_ray < hit_threshold {
                candidates_found += 1;
                if projection_length < min_distance {
                    min_distance = projection_length;
                    closest_point = Some(point);
                }
            }

            // Log some sample points for debugging (first 5 and any close ones)
            if i < 5 || distance_to_ray < hit_threshold {
                log::debug!("Point {}: pos=({:.3}, {:.3}, {:.3}), dist_to_ray={:.3}, proj_len={:.3}", 
                           i, point.x, point.y, point.z, distance_to_ray, projection_length);
            }
        }

        log::info!("Found {} candidate points within threshold {:.3}", candidates_found, hit_threshold);

        // Add marker at the hit point
        if let Some(hit_point) = closest_point {
            self.raycast_markers.push(hit_point);
            log::info!("✓ HIT! Added marker at ({:.3}, {:.3}, {:.3}), distance: {:.3}", 
                      hit_point.x, hit_point.y, hit_point.z, min_distance);
            log::info!("Total markers now: {}", self.raycast_markers.len());
        } else {
            log::warn!("✗ NO HIT - No points found within threshold {:.3}", hit_threshold);
            
            // Find the closest point regardless of threshold for debugging
            let mut debug_closest_distance = f32::INFINITY;
            let mut debug_closest_point = None;
            
            for &point in point_cloud_positions.iter().take(1000) { // Check first 1000 points
                let to_point = point.to_vec() - ray_start.to_vec();
                let projection_length = to_point.dot(ray_direction);
                
                if projection_length > 0.0 && projection_length < max_ray_distance {
                    let closest_point_on_ray = ray_start.to_vec() + ray_direction * projection_length;
                    let distance_to_ray = (point.to_vec() - closest_point_on_ray).magnitude();
                    
                    if distance_to_ray < debug_closest_distance {
                        debug_closest_distance = distance_to_ray;
                        debug_closest_point = Some(point);
                    }
                }
            }
            
            if let Some(closest) = debug_closest_point {
                log::info!("Closest point was at distance {:.3} from ray: ({:.3}, {:.3}, {:.3})", 
                          debug_closest_distance, closest.x, closest.y, closest.z);
            }
        }
    }

    /// moves the controller center to the closest point on a line defined by the camera position and rotation
    /// ajusts the controller up vector by projecting the current up vector onto the plane defined by the camera right vector
    pub fn reset_to_camera(&mut self, camera: PerspectiveCamera) {
        let inv_view = camera.rotation.invert();
        let forward = inv_view * Vector3::unit_z();
        let right = inv_view * Vector3::unit_x();

        // move center point
        self.center = closest_point(camera.position, forward, self.center);
        // adjust up vector by projecting it onto the plane defined by the right vector of the camera
        if let Some(up) = &self.up {
            let new_up = up - up.project_on(right);
            self.up = Some(new_up.normalize());
        }
    }

    /// Align controller internal center/up to the provided camera and clear transient inputs
    /// so that a subsequent call to update_camera will not cause a sudden jump.
    pub fn sync_with_camera(&mut self, camera: &PerspectiveCamera) {
        // reuse reset_to_camera to set center and up
        self.reset_to_camera(camera.clone());
        // clear transient motion/rotation inputs
        self.rotation = Vector3::zero();
        self.shift = Vector2::zero();
        self.amount = Vector3::zero();
        self.scroll = 0.0;
        // clear touch state as well
        self.clear_touch_state();
    }

    pub fn update_camera(&mut self, camera: &mut PerspectiveCamera, dt: Duration) {
        let dt: f32 = dt.as_secs_f32();
        let mut dir = camera.position - self.center;
        let distance = dir.magnitude();

        dir = dir.normalize_to((distance.ln() + self.scroll * dt * 10. * self.speed).exp());

        let view_t: Matrix3<f32> = camera.rotation.invert().into();

        let x_axis = view_t.x;
        let y_axis = self.up.unwrap_or(view_t.y);
        let z_axis = view_t.z;

        // Apply WASD movement
        let movement_offset = (self.amount.x * x_axis + self.amount.y * y_axis + self.amount.z * z_axis) * dt * self.speed * 0.5 * distance;
        self.center += movement_offset;
        camera.position += movement_offset;

        let offset =
            (self.shift.y * x_axis - self.shift.x * y_axis) * dt * self.speed * 0.1 * distance;
        self.center += offset;
        camera.position += offset;
        let mut theta = Rad((self.rotation.x) * dt * self.sensitivity);
        let mut phi = Rad((-self.rotation.y) * dt * self.sensitivity);
        // Roll rotation will be handled separately, not in the orbit rotation

        if self.alt_pressed {
            // Alt mode: Only orbit without roll for now
            theta = Rad::zero();
            phi = Rad::zero();
        }

        let rot_theta = Quaternion::from_axis_angle(y_axis, theta);
        let rot_phi = Quaternion::from_axis_angle(x_axis, phi);
        let rot = rot_theta * rot_phi;

        let mut new_dir = rot.rotate_vector(dir);

        if angle_short(y_axis, new_dir) < Rad(0.1) {
            new_dir = dir;
        }
        camera.position = self.center + new_dir;

        // update rotation - calculate look_at direction and apply roll
        let look_at_rotation = Quaternion::look_at(-new_dir, y_axis);
        
        // Apply roll rotation around the forward axis (z-axis in camera space)
        let roll_rotation = Quaternion::from_axis_angle(Vector3::unit_z(), Rad((self.rotation.z) * dt * self.sensitivity));
        camera.rotation = roll_rotation * look_at_rotation;

        // decay based on fps
        let mut decay = (0.8).powf(dt * 60.);
        if decay < 1e-4 {
            decay = 0.;
        }
        self.rotation *= decay;
        if self.rotation.magnitude() < 1e-4 {
            self.rotation = Vector3::zero();
        }
        self.shift *= decay;
        if self.shift.magnitude() < 1e-4 {
            self.shift = Vector2::zero();
        }
        self.scroll *= decay;
        if self.scroll.abs() < 1e-4 {
            self.scroll = 0.;
        }
        // Apply decay to movement amount as well for smoother stopping
        self.amount *= decay;
        if self.amount.magnitude() < 1e-4 {
            self.amount = Vector3::zero();
        }
        self.user_inptut = false;
    }
}

fn closest_point(orig: Point3<f32>, dir: Vector3<f32>, point: Point3<f32>) -> Point3<f32> {
    let dir = dir.normalize();
    let lhs = point - orig;

    let dot_p = lhs.dot(dir);
    // Return result
    return orig + dir * dot_p;
}

fn angle_short(a: Vector3<f32>, b: Vector3<f32>) -> Rad<f32> {
    let angle = a.angle(b);
    if angle > Rad(PI / 2.) {
        return Rad(PI) - angle;
    } else {
        return angle;
    }
}

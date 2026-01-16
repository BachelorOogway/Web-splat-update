#[cfg(target_arch = "wasm32")]
use web_time::Duration;
use std::ops::RangeInclusive;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;

#[cfg(not(target_arch = "wasm32"))]
use crate::renderer::DEFAULT_KERNEL_SIZE;
use crate::{SceneCamera, Split, WindowContext};
use cgmath::{Euler, Matrix3, Quaternion};
#[cfg(not(target_arch = "wasm32"))]
use egui::Vec2b;

#[cfg(target_arch = "wasm32")]
use egui::{Align2,Vec2};

use egui::{emath::Numeric, Color32, RichText};


#[cfg(not(target_arch = "wasm32"))]
use egui_plot::{Legend, PlotPoints};

pub(crate) fn ui(state: &mut WindowContext) -> bool {
    let ctx = state.ui_renderer.winit.egui_ctx().clone();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(stopwatch) = state.stopwatch.as_mut() {
        let durations = pollster::block_on(
            stopwatch.take_measurements(&state.wgpu_context.device, &state.wgpu_context.queue),
        );
        state.history.push((
            *durations.get("preprocess").unwrap_or(&Duration::ZERO),
            *durations.get("sorting").unwrap_or(&Duration::ZERO),
            *durations.get("rasterization").unwrap_or(&Duration::ZERO),
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    let num_drawn = pollster::block_on(
        state
            .renderer
            .num_visible_points(&state.wgpu_context.device, &state.wgpu_context.queue),
    );

    #[cfg(not(target_arch = "wasm32"))]
    egui::Window::new("Render Stats")
        .default_width(200.)
        .default_height(100.)
    .show(&ctx, |ui| {
            use egui::TextStyle;
            egui::Grid::new("timing").num_columns(2).show(ui, |ui| {
                ui.colored_label(egui::Color32::WHITE, "FPS");
                ui.label(format!("{:}", state.fps as u32));
                ui.end_row();
                ui.colored_label(egui::Color32::WHITE, "Visible points");
                ui.label(format!(
                    "{:} ({:.2}%)",
                    format_thousands(num_drawn),
                    (num_drawn as f32 / state.pc.num_points() as f32) * 100.
                ));
            });
            let history = state.history.to_vec();
            let pre: Vec<f32> = history.iter().map(|v| v.0.as_secs_f32() * 1000.).collect();
            let sort: Vec<f32> = history.iter().map(|v| v.1.as_secs_f32() * 1000.).collect();
            let rast: Vec<f32> = history.iter().map(|v| v.2.as_secs_f32() * 1000.).collect();

            ui.label("Frame times (ms):");
            egui_plot::Plot::new("frame times")
                .allow_drag(false)
                .allow_boxed_zoom(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .y_axis_min_width(1.0)
                .y_axis_label("ms")
                .auto_bounds(Vec2b::TRUE)
                .show_axes([false, true])
                .legend(
                    Legend::default()
                        .text_style(TextStyle::Body)
                        .background_alpha(1.)
                        .position(egui_plot::Corner::LeftBottom),
                )
                .show(ui, |ui| {
                    let line =
                        egui_plot::Line::new("preprocess",PlotPoints::from_ys_f32(&pre));
                    ui.line(line);
                    let line = egui_plot::Line::new("sorting",PlotPoints::from_ys_f32(&sort));
                    ui.line(line);
                    let line =
                        egui_plot::Line::new("rasterize",PlotPoints::from_ys_f32(&rast));
                    ui.line(line);
                });
        });

    egui::Window::new("⚙ Render Settings").show(&ctx, |ui| {
        egui::Grid::new("render_settings")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label("Gaussian Scaling");
                ui.add(
                    egui::DragValue::new(&mut state.splatting_args.gaussian_scaling)
                        .range((1e-4)..=1.)
                        .clamp_existing_to_range(true)
                        .speed(1e-2),
                );
                ui.end_row();
                ui.label("Directional Color");
                let mut dir_color = state.splatting_args.max_sh_deg > 0;
                ui.add_enabled(
                    state.pc.sh_deg() > 0,
                    egui::Checkbox::new(&mut dir_color, ""),
                );
                state.splatting_args.max_sh_deg = if dir_color { state.pc.sh_deg() } else { 0 };

                ui.end_row();
                let enable_bg = !state.splatting_args.show_env_map && !state.display.has_env_map();
                ui.add_enabled(enable_bg, egui::Label::new("Background Color"));
                let mut color = egui::Color32::from_rgba_premultiplied(
                    (state.splatting_args.background_color.r*255.) as u8,
                    (state.splatting_args.background_color.g*255.) as u8,
                    (state.splatting_args.background_color.b*255.) as u8,
                    (state.splatting_args.background_color.a*255.) as u8,
                );
                ui.add_enabled_ui(enable_bg, |ui| {
                    egui::color_picker::color_edit_button_srgba(
                        ui,
                        &mut color,
                        egui::color_picker::Alpha::BlendOrAdditive,
                    )
                });

                let color32 = color.to_normalized_gamma_f32();
                state.splatting_args.background_color.r = color32[0] as f64;
                state.splatting_args.background_color.g = color32[1] as f64;
                state.splatting_args.background_color.b = color32[2] as f64;
                state.splatting_args.background_color.a = color32[3] as f64;

                ui.end_row();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.label("Dilation Kernel Size");
                    optional_drag(
                        ui,
                        &mut state.splatting_args.kernel_size,
                        Some(0.0..=10.0),
                        Some(0.1),
                        Some(
                            state
                                .pc
                                .dilation_kernel_size()
                                .unwrap_or(DEFAULT_KERNEL_SIZE),
                        ),
                    );
                    ui.end_row();
                    ui.label("Mip Splatting");
                    optional_checkbox(
                        ui,
                        &mut state.splatting_args.mip_splatting,
                        state.pc.mip_splatting().unwrap_or(false),
                    );
                    ui.end_row();
                }
            });
    });

    egui::Window::new("🔫 Ray Casting")
        .default_width(300.)
        .default_height(200.)
    .show(&ctx, |ui| {
            egui::Grid::new("raycast_settings")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    ui.label("Ray Cast Mode");
                    if ui.button(if state.controller.raycast_mode { "Disable" } else { "Enable" }).clicked() {
                        state.controller.toggle_raycast_mode();
                    }
                    ui.end_row();
                    
                    ui.label("Hit Threshold");
                    ui.add(egui::DragValue::new(&mut state.controller.raycast_threshold)
                        .range(0.01..=5.0)
                        .speed(0.01)
                        .suffix(" units"));
                    ui.end_row();
                    
                    ui.label("Max Distance");
                    ui.add(egui::DragValue::new(&mut state.controller.raycast_max_distance)
                        .range(10.0..=10000.0)
                        .speed(10.0)
                        .suffix(" units"));
                    ui.end_row();
                    
                    ui.label("Markers");
                    ui.label(format!("{} placed", state.controller.raycast_markers.len()));
                    ui.end_row();
                    
                    if ui.button("Clear Markers").clicked() {
                        state.controller.clear_raycast_markers();
                    }
                    ui.end_row();
                    
                    ui.label("Point Cloud Size");
                    ui.label(format!("{} points", state.pc.num_points()));
                    ui.end_row();
                    
                    if state.controller.raycast_mode {
                        ui.colored_label(egui::Color32::GREEN, "Status");
                        ui.colored_label(egui::Color32::GREEN, "Active - Click to cast rays");
                    } else {
                        ui.colored_label(egui::Color32::GRAY, "Status");
                        ui.colored_label(egui::Color32::GRAY, "Inactive");
                    }
                    ui.end_row();
                });
            
            // Show recent markers
            if !state.controller.raycast_markers.is_empty() {
                ui.separator();
                ui.strong("Recent Markers:");
                egui::ScrollArea::vertical()
                    .max_height(100.0)
                    .show(ui, |ui| {
                        for (i, marker) in state.controller.raycast_markers.iter().rev().take(5).enumerate() {
                            ui.label(format!("#{}: ({:.2}, {:.2}, {:.2})", 
                                state.controller.raycast_markers.len() - i,
                                marker.x, marker.y, marker.z));
                        }
                    });
            }
        });

    let mut new_camera: Option<SetCamera> = None;
    #[allow(unused_mut)]
    let mut toggle_tracking_shot = false;
    egui::Window::new("ℹ Scene")
        .default_width(200.)
        .resizable(true)
        .default_height(100.)
    .show(&ctx, |ui| {
            egui::Grid::new("scene info")
                .num_columns(2)
                .striped(false)
                .show(ui, |ui| {
                    ui.strong("Gaussians:");
                    ui.label(format_thousands(state.pc.num_points()));
                    ui.end_row();
                    ui.strong("SH Degree:");
                    ui.label(state.pc.sh_deg().to_string());
                    ui.end_row();
                    ui.strong("Compressed:");
                    ui.label(state.pc.compressed().to_string());
                    ui.end_row();
                    ui.strong("Mip Splatting:");
                    ui.label(
                        state
                            .pc
                            .mip_splatting()
                            .map(|v| v.to_string())
                            .unwrap_or("-".to_string()),
                    );
                    ui.end_row();
                    ui.strong("Dilation Kernel Size:");
                    ui.label(
                        state
                            .pc
                            .dilation_kernel_size()
                            .map(|v| v.to_string())
                            .unwrap_or("-".to_string()),
                    );
                    ui.end_row();
                    if let Some(path) = &state.pointcloud_file_path {
                        ui.strong("File:");
                        let text = path.to_string_lossy().to_string();

                        ui.add(egui::Label::new(
                            path.file_name().unwrap().to_string_lossy().to_string(),
                        ))
                        .on_hover_text(text);
                        ui.end_row();
                    }
                    ui.end_row();
                });

            if let Some(scene) = &state.scene {
                let nearest = scene.nearest_camera(state.splatting_args.camera.position, None);
                ui.separator();
                ui.collapsing("Dataset Images", |ui| {
                    egui::Grid::new("image info")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Images");
                            ui.label(scene.num_cameras().to_string());
                            ui.end_row();

                            ui.strong("Current View");

                            if let Some(c) = &mut state.current_view {
                                ui.horizontal(|ui| {
                                    let drag = ui.add(
                                        egui::DragValue::new(c)
                                            .range(0..=(scene.num_cameras().saturating_sub(1)))
                                            .clamp_existing_to_range(true),
                                    );
                                    if drag.changed() {
                                        new_camera = Some(SetCamera::ID(*c));
                                    }
                                    ui.label(scene.camera(*c as usize).unwrap().split.to_string());
                                });
                            } else {
                                ui.label("-");
                            }
                            if let Some(path) = &state.scene_file_path {
                                ui.end_row();
                                ui.strong("File:");
                                let text = path.to_string_lossy().to_string();

                                ui.add(egui::Label::new(
                                    path.file_name().unwrap().to_string_lossy().to_string(),
                                ))
                                .on_hover_text(text);
                            }
                        });

                    egui::ScrollArea::vertical()
                        .max_height(300.)
                        .show(ui, |ui| {
                            let cameras = scene.cameras(None);
                            let cameras2 = cameras.clone();
                            let curr_view = state.current_view;
                            egui::Grid::new("scene views grid")
                                .num_columns(4)
                                .striped(true)
                                .with_row_color(move |idx, _| {
                                    if let Some(view_id) = curr_view {
                                        if idx < cameras.len() && (&cameras)[idx].id == view_id {
                                            return Some(Color32::from_gray(64));
                                        }
                                    }
                                    return None;
                                })
                                .min_col_width(50.)
                                .show(ui, |ui| {
                                    let style = ui.style().clone();
                                    for c in cameras2 {
                                        ui.colored_label(
                                            style.visuals.strong_text_color(),
                                            c.id.to_string(),
                                        );
                                        ui.colored_label(
                                            match c.split {
                                                Split::Train => Color32::DARK_GREEN,
                                                Split::Test => Color32::LIGHT_GREEN,
                                            },
                                            c.split.to_string(),
                                        )
                                        .on_hover_text(
                                            RichText::new(format!(
                                                "{:#?}",
                                                Euler::from(Quaternion::from(Matrix3::from(
                                                    c.rotation
                                                )))
                                            )),
                                        );

                                        let resp =
                                            ui.add(egui::Label::new(c.img_name.clone()).truncate());
                                        if let Some(view_id) = curr_view {
                                            if c.id == view_id {
                                                resp.scroll_to_me(None);
                                            }
                                        }
                                        if ui.button("🎥").clicked() {
                                            new_camera = Some(SetCamera::ID(c.id));
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                    if let Some(nearest) = nearest {
                        ui.separator();
                        if ui.button(format!("Snap to closest ({nearest})")).clicked() {
                            new_camera = Some(SetCamera::ID(nearest));
                        }
                    }
                });
            }
        });

    // Nearest Camera Image Window
    if let Some(scene) = &state.scene {
        if let Some(scene_path) = &state.scene_file_path {
            egui::Window::new("📷 Nearest Camera View")
                .default_width(300.)
                .default_open(true)
                .show(&ctx, |ui| {
                    let viewer_pos = state.splatting_args.camera.position;
                    if let Some(nearest_id) = scene.nearest_camera(viewer_pos, None) {
                        if let Some(cam) = scene.camera(nearest_id) {
                            ui.heading(format!("Camera #{}", nearest_id));
                            ui.label(format!("Image: {}", cam.img_name));
                            ui.label(format!("Distance: {:.2}m", 
                                cgmath::MetricSpace::distance(
                                    cgmath::Point3::from(cam.position),
                                    viewer_pos
                                )
                            ));
                            ui.separator();
                            
                            // Construct image path based on scene file location
                            if let Some(parent) = scene_path.parent() {
                                let images_folder = parent.join("images");
                                // Add .jpg extension to the image name
                                let img_filename = format!("{}.jpg", cam.img_name);
                                let img_path = images_folder.join(&img_filename);
                                
                                // Use persistent ID for the texture stored in egui context data
                                let texture_id = egui::Id::new("nearest_camera_texture");
                                let current_camera_id = egui::Id::new("nearest_camera_id");
                                let loading_id = egui::Id::new("nearest_camera_loading");
                                
                                // Check if we need to load a new texture
                                let stored_id: Option<usize> = ui.ctx().data(|d| d.get_temp(current_camera_id));
                                let need_reload = stored_id != Some(nearest_id);
                                
                                if need_reload {
                                    if stored_id.is_some() {
                                        ui.ctx().data_mut(|d| {
                                            d.remove::<egui::TextureHandle>(texture_id);
                                            d.remove_temp::<bool>(loading_id);
                                        });
                                    }

                                    #[cfg(not(target_arch = "wasm32"))]
                                    if img_path.exists() {
                                        // Load the image only when camera changes
                                        match image::open(&img_path) {
                                            Ok(loaded_image) => {
                                                let rgba = loaded_image.to_rgba8();
                                                let size = [rgba.width() as usize, rgba.height() as usize];
                                                let pixels = rgba.as_flat_samples();
                                                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                                                    size,
                                                    pixels.as_slice()
                                                );
                                                
                                                // Create texture with unique name per camera
                                                let texture = ui.ctx().load_texture(
                                                    format!("cam_{}", nearest_id),
                                                    color_image,
                                                    Default::default(),
                                                );
                                                
                                                // Store texture handle and camera ID in context data
                                                ui.ctx().data_mut(|d| {
                                                    d.insert_temp(texture_id, texture);
                                                    d.insert_temp(current_camera_id, nearest_id);
                                                });
                                            }
                                            Err(e) => {
                                                ui.colored_label(
                                                    egui::Color32::RED,
                                                    format!("Failed to load: {}", e)
                                                );
                                            }
                                        }
                                    }

                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        let is_loading: bool = ui.ctx().data(|d| d.get_temp(loading_id)).unwrap_or(false);
                                        if !is_loading {
                                            ui.ctx().data_mut(|d| d.insert_temp(loading_id, true));
                                            
                                            let ctx = ui.ctx().clone();
                                            let url = img_path.to_string_lossy().replace("\\", "/");
                                            let texture_id = texture_id;
                                            let current_camera_id = current_camera_id;
                                            let loading_id = loading_id;
                                            
                                            wasm_bindgen_futures::spawn_local(async move {
                                                let result = async {
                                                    use wasm_bindgen::JsCast;
                                                    use wasm_bindgen_futures::JsFuture;
                                                    
                                                    let window = web_sys::window().ok_or("no window")?;
                                                    let resp_value = JsFuture::from(window.fetch_with_str(&url)).await.map_err(|_| "fetch failed")?;
                                                    let resp: web_sys::Response = resp_value.dyn_into().map_err(|_| "cast failed")?;
                                                    
                                                    if !resp.ok() {
                                                        return Err("status not ok");
                                                    }
                                                    
                                                    let blob = JsFuture::from(resp.blob().map_err(|_| "blob failed")?).await.map_err(|_| "blob await failed")?;
                                                    let blob: web_sys::Blob = blob.dyn_into().map_err(|_| "blob cast failed")?;
                                                    let array_buffer = JsFuture::from(blob.array_buffer()).await.map_err(|_| "array buffer failed")?;
                                                    let uint8_array = js_sys::Uint8Array::new(&array_buffer);
                                                    let bytes = uint8_array.to_vec();
                                                    
                                                    let loaded_image = image::load_from_memory(&bytes).map_err(|_| "decode failed")?;
                                                    let rgba = loaded_image.to_rgba8();
                                                    let size = [rgba.width() as usize, rgba.height() as usize];
                                                    let pixels = rgba.as_flat_samples();
                                                    let color_image = egui::ColorImage::from_rgba_unmultiplied(
                                                        size,
                                                        pixels.as_slice()
                                                    );
                                                    Ok(color_image)
                                                }.await;

                                                if let Ok(color_image) = result {
                                                    let texture = ctx.load_texture(
                                                        format!("cam_{}", nearest_id),
                                                        color_image,
                                                        Default::default(),
                                                    );
                                                    ctx.data_mut(|d| {
                                                        d.insert_temp(texture_id, texture);
                                                        d.insert_temp(current_camera_id, nearest_id);
                                                        d.remove_temp::<bool>(loading_id);
                                                    });
                                                    ctx.request_repaint();
                                                } else {
                                                    ctx.data_mut(|d| {
                                                        d.remove_temp::<bool>(loading_id);
                                                        // Mark as loaded but failed (maybe store a failure state)
                                                        d.insert_temp(current_camera_id, nearest_id); 
                                                    });
                                                }
                                            });
                                        }
                                    }
                                }
                                
                                // Display the texture if available
                                let texture_opt: Option<egui::TextureHandle> = ui.ctx().data(|d| d.get_temp(texture_id));
                                if let Some(texture) = texture_opt {
                                    let available_width = ui.available_width();
                                    let display_width = available_width.min(400.0);
                                    ui.add(egui::Image::new(&texture).max_width(display_width));
                                } else {
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        let is_loading: bool = ui.ctx().data(|d| d.get_temp(loading_id)).unwrap_or(false);
                                        if is_loading {
                                            ui.spinner();
                                            ui.label("Loading image...");
                                        } else {
                                            ui.label("Image not available");
                                        }
                                    }
                                    #[cfg(not(target_arch = "wasm32"))]
                                    if img_path.exists() {
                                        ui.label("⏳ Loading image...");
                                    } else {
                                        ui.colored_label(
                                            egui::Color32::RED,
                                            "❌ Image file not found"
                                        );
                                    }
                                }
                            } else {
                                ui.label("Could not determine images folder path");
                            }
                        }
                    } else {
                        ui.label("No cameras in scene");
                    }
                });
        }
    }

    #[cfg(target_arch = "wasm32")]
    egui::Window::new("🎮")
        .default_width(200.)
        .resizable(false)
        .default_height(100.)
        .default_open(false)
        .movable(false)
        .anchor(Align2::LEFT_BOTTOM, Vec2::new(10., -10.))
    .show(&ctx, |ui| {
            egui::Grid::new("controls")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Camera Controls");
                    ui.end_row();
                    
                    // Desktop controls
                    ui.label("Rotate Camera");
                    ui.label("Left click + drag / Touch + drag");
                    ui.end_row();

                    ui.label("Move Target/Center");
                    ui.label("Right click + drag / Two finger drag");
                    ui.end_row();

                    ui.label("Tilt Camera");
                    ui.label("Alt + drag mouse");
                    ui.end_row();

                    ui.label("Zoom");
                    ui.label("Mouse wheel / Pinch gesture");
                    ui.end_row();

                    ui.separator();
                    ui.end_row();
                    
                    ui.strong("Mobile Touch Controls");
                    ui.end_row();
                    ui.label("Rotate");
                    ui.label("Single finger drag");
                    ui.end_row();
                    ui.label("Pan/Move");
                    ui.label("Two finger drag");
                    ui.end_row();
                    ui.label("Zoom");
                    ui.label("Pinch to zoom");
                    ui.end_row();
                    
                    ui.separator();
                    ui.end_row();

                    ui.strong("Scene Navigation");
                    ui.end_row();
                    ui.label("Toggle UI");
                    ui.label("U");
                    ui.end_row();
                    ui.label("Views 0-9");
                    ui.label("0-9");
                    ui.end_row();
                    ui.label("Random view");
                    ui.label("R");
                    ui.end_row();
                    ui.label("Next View");
                    ui.label("Page Up");
                    ui.end_row();
                    ui.label("Previous View");
                    ui.label("Page Down");
                    ui.end_row();
                    ui.label("Snap to nearest view");
                    ui.label("N");
                    ui.end_row();
                    ui.label("Start/Pause Tracking shot");
                    ui.label("T");
                    ui.end_row();
                });
        });

    // Minimal Devices UI: simple list with Add / Remove / Save / Load
    let mut devices_add = false;
    let mut devices_remove_idx: Option<usize> = None;
    let mut devices_save = false;
    let mut devices_load = false;

    egui::Window::new("Devices")
        .default_width(300.)
        .default_height(200.)
    .show(&ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() {
                    devices_add = true;
                }
                if ui.button("Save").clicked() {
                    devices_save = true;
                }
                if ui.button("Load").clicked() {
                    devices_load = true;
                }
            });

            ui.separator();
            egui::ScrollArea::vertical().max_height(150.).show(ui, |ui| {
                for (i, dev) in state.devices.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("#{}", i + 1));
                        // editable id (single line) with max width
                        ui.add(egui::TextEdit::singleline(&mut dev.id).desired_width(140.0));
                        // editable description (single line for compactness) with larger width but clamped
                        ui.add(egui::TextEdit::singleline(&mut dev.description).desired_width(240.0));
                        if ui.button("Remove").clicked() {
                            devices_remove_idx = Some(i);
                        }
                    });
                }
            });
        });

    // apply deferred actions
    if let Some(idx) = devices_remove_idx {
        if idx < state.devices.len() {
            state.devices.remove(idx);
        }
    }
    if devices_add {
        let id = format!("device_{}", state.devices.len() + 1);
        state.devices.push(crate::Device { id, description: String::new() });
    }
    if devices_save {
        if let Err(e) = state.save_devices::<&str>(None) {
            log::error!("failed to save devices: {}", e);
        }
    }
    if devices_load {
        if let Err(e) = state.load_devices::<&str>(None) {
            log::error!("failed to load devices: {}", e);
        }
    }
    let requested_repaint = ctx.has_requested_repaint();

    if let Some(c) = new_camera {
        match c {
            SetCamera::ID(id) => state.set_scene_camera(id),
            SetCamera::Camera(c) => state.set_camera(c, Duration::from_millis(200)),
        }
    }
    if toggle_tracking_shot {
        if let Some((_animation, playing)) = &mut state.animation {
            *playing = !*playing;
        } else {
            state.start_tracking_shot();
        }
    }
    return requested_repaint;
}

enum SetCamera {
    ID(usize),
    #[allow(dead_code)]
    Camera(SceneCamera),
}

/// 212312321 -> 212.312.321
fn format_thousands(n: u32) -> String {
    let mut n = n;
    let mut result = String::new();
    while n > 0 {
        let rem = n % 1000;
        n /= 1000;
        if n > 0 {
            result = format!(".{:03}", rem) + &result;
        } else {
            result = rem.to_string() + &result;
        }
    }
    result
}

#[allow(unused)]
fn optional_drag<T: Numeric>(
    ui: &mut egui::Ui,
    opt: &mut Option<T>,
    range: Option<RangeInclusive<T>>,
    speed: Option<impl Into<f64>>,
    default: Option<T>,
) {
    let mut placeholder = default.unwrap_or(T::from_f64(0.));
    let mut drag = if let Some(ref mut val) = opt {
        egui_winit::egui::DragValue::new(val)
    } else {
        egui_winit::egui::DragValue::new(&mut placeholder).custom_formatter(|_, _| {
            if let Some(v) = default {
                format!("{:.2}", v.to_f64())
            } else {
                "—".into()
            }
        })
    };
    if let Some(range) = range {
        drag = drag.range(range).clamp_existing_to_range(true);
    }
    if let Some(speed) = speed {
        drag = drag.speed(speed);
    }
    let changed = ui.add(drag).changed();
    if ui
        .add_enabled(opt.is_some(), egui::Button::new("↺"))
        .on_hover_text("Reset to default")
        .clicked()
    {
        *opt = None;
    }
    if changed && opt.is_none() {
        *opt = Some(placeholder);
    }
}

#[allow(unused)]
fn optional_checkbox(ui: &mut egui::Ui, opt: &mut Option<bool>, default: bool) {
    let mut val = default;
    let checkbox = if let Some(ref mut val) = opt {
        egui::Checkbox::new(val, "")
    } else {
        egui::Checkbox::new(&mut val, "")
    };
    let changed = ui.add(checkbox).changed();
    if ui
        .add_enabled(opt.is_some(), egui::Button::new("↺"))
        .on_hover_text("Reset to default")
        .clicked()
    {
        *opt = None;
    }
    if changed && opt.is_none() {
        *opt = Some(val);
    }
}

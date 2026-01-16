use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use anyhow::Result;
use cgmath::Point3;

#[derive(Debug, Clone)]
pub struct StandardPointCloud {
    pub points: Vec<(Point3<f32>, [f32; 3])>, // position, color
}

impl StandardPointCloud {
    pub fn load_ply(file: File) -> Result<Self> {
        Self::load_ply_with_bgr(file, false)
    }
    
    pub fn load_ply_with_bgr(file: File, use_bgr: bool) -> Result<Self> {
        let mut reader = BufReader::new(file);
        let mut line = String::new();
        
        // Read header
        let mut vertex_count = 0;
        let mut is_binary = false;
        let mut has_color = false;
        let mut property_order = Vec::new();
        
        // Parse header
        loop {
            line.clear();
            reader.read_line(&mut line)?;
            let line = line.trim();
            
            if line == "end_header" {
                break;
            }
            
            if line.starts_with("format") {
                if line.contains("binary") {
                    is_binary = true;
                }
            } else if line.starts_with("element vertex") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 {
                    vertex_count = parts[2].parse::<usize>()?;
                }
            } else if line.starts_with("property") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 {
                    let prop_name = parts[2];
                    match prop_name {
                        "x" | "y" | "z" => property_order.push(prop_name.to_string()),
                        "red" | "green" | "blue" => {
                            property_order.push(prop_name.to_string());
                            has_color = true;
                        }
                        _ => property_order.push("skip".to_string()),
                    }
                }
            }
        }
        
        let mut points = Vec::new();
        
        if is_binary {
            // Binary format - read binary data
            let mut buffer = Vec::new();
            reader.read_to_end(&mut buffer)?;
            
            let mut offset = 0;
            for _ in 0..vertex_count {
                let mut x = 0.0f32;
                let mut y = 0.0f32;
                let mut z = 0.0f32;
                let mut r = 255u8;
                let mut g = 255u8;
                let mut b = 255u8;
                
                for prop in &property_order {
                    match prop.as_str() {
                        "x" => {
                            if offset + 8 <= buffer.len() {
                                x = f64::from_le_bytes([
                                    buffer[offset], buffer[offset+1], buffer[offset+2], buffer[offset+3],
                                    buffer[offset+4], buffer[offset+5], buffer[offset+6], buffer[offset+7]
                                ]) as f32;
                                offset += 8;
                            }
                        }
                        "y" => {
                            if offset + 8 <= buffer.len() {
                                y = f64::from_le_bytes([
                                    buffer[offset], buffer[offset+1], buffer[offset+2], buffer[offset+3],
                                    buffer[offset+4], buffer[offset+5], buffer[offset+6], buffer[offset+7]
                                ]) as f32;
                                offset += 8;
                            }
                        }
                        "z" => {
                            if offset + 8 <= buffer.len() {
                                z = f64::from_le_bytes([
                                    buffer[offset], buffer[offset+1], buffer[offset+2], buffer[offset+3],
                                    buffer[offset+4], buffer[offset+5], buffer[offset+6], buffer[offset+7]
                                ]) as f32;
                                offset += 8;
                            }
                        }
                        "red" => {
                            if offset < buffer.len() {
                                r = buffer[offset];
                                offset += 1;
                            }
                        }
                        "green" => {
                            if offset < buffer.len() {
                                g = buffer[offset];
                                offset += 1;
                            }
                        }
                        "blue" => {
                            if offset < buffer.len() {
                                b = buffer[offset];
                                offset += 1;
                            }
                        }
                        "skip" => {
                            // Skip unknown properties - assume 8 bytes for safety
                            offset += 8;
                        }
                        _ => {}
                    }
                }
                
                let color = if has_color {
                    // Convert RGB from [0,255] to [0,1] and ensure proper gamma correction
                    let r_norm = (r as f32 / 255.0).powf(2.2); // Convert from sRGB to linear
                    let g_norm = (g as f32 / 255.0).powf(2.2);
                    let b_norm = (b as f32 / 255.0).powf(2.2);
                    
                    if use_bgr {
                        // BGR order - swap red and blue
                        [b_norm, g_norm, r_norm]
                    } else {
                        // RGB order
                        [r_norm, g_norm, b_norm]
                    }
                } else {
                    // Use position-based coloring if no color data (normalized to [0,1])
                    let norm_x = ((x + 10.0) / 20.0).clamp(0.0, 1.0);
                    let norm_y = ((y + 10.0) / 20.0).clamp(0.0, 1.0);
                    let norm_z = ((z + 10.0) / 20.0).clamp(0.0, 1.0);
                    [norm_x, norm_y, norm_z]
                };
                
                points.push((Point3::new(x, y, z), color));
            }
        } else {
            // ASCII format - parse text data
            for _ in 0..vertex_count {
                line.clear();
                reader.read_line(&mut line)?;
                let parts: Vec<&str> = line.trim().split_whitespace().collect();
                
                if parts.len() >= 3 {
                    let x: f32 = parts[0].parse()?;
                    let y: f32 = parts[1].parse()?;
                    let z: f32 = parts[2].parse()?;
                    
                    let color = if has_color && parts.len() >= 6 {
                        let r: u8 = parts[3].parse().unwrap_or(255);
                        let g: u8 = parts[4].parse().unwrap_or(255);
                        let b: u8 = parts[5].parse().unwrap_or(255);
                        // Convert RGB from [0,255] to [0,1] and ensure proper gamma correction
                        let r_norm = (r as f32 / 255.0).powf(2.2);
                        let g_norm = (g as f32 / 255.0).powf(2.2);
                        let b_norm = (b as f32 / 255.0).powf(2.2);
                        
                        if use_bgr {
                            // BGR order - swap red and blue
                            [b_norm, g_norm, r_norm]
                        } else {
                            // RGB order
                            [r_norm, g_norm, b_norm]
                        }
                    } else {
                        // Use position-based coloring if no color data (normalized to [0,1])
                        let norm_x = ((x + 10.0) / 20.0).clamp(0.0, 1.0);
                        let norm_y = ((y + 10.0) / 20.0).clamp(0.0, 1.0);
                        let norm_z = ((z + 10.0) / 20.0).clamp(0.0, 1.0);
                        [norm_x, norm_y, norm_z]
                    };
                    
                    points.push((Point3::new(x, y, z), color));
                }
            }
        }
        
        Ok(StandardPointCloud { points })
    }
}
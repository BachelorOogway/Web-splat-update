use std::collections::HashMap;
use std::path::{Path, PathBuf};
use anyhow::Result;

use crate::standard_ply::StandardPointCloud;

#[derive(Debug, Clone)]
pub struct FramePointCloud {
    pub frame_number: usize,
    pub pointcloud: StandardPointCloud,
    pub alpha: f32, // 透明度，用于区分不同帧
}

pub struct MultiFramePointCloudManager {
    pub pointcloud_folder: PathBuf,
    pub loaded_frames: HashMap<usize, StandardPointCloud>,
    pub current_frame_range: (usize, usize), // (start_frame, end_frame)
    pub frame_window: usize, // 前后多少帧（默认25）
    pub min_frame: usize,
    pub max_frame: usize,
}

impl MultiFramePointCloudManager {
    pub fn new(pointcloud_folder: &Path, frame_window: usize) -> Result<Self> {
        let mut manager = MultiFramePointCloudManager {
            pointcloud_folder: pointcloud_folder.to_path_buf(),
            loaded_frames: HashMap::new(),
            current_frame_range: (0, 0),
            frame_window,
            min_frame: 0,
            max_frame: 0,
        };
        
        // 预加载所有可用的点云帧
        manager.preload_all_frames()?;
        
        Ok(manager)
    }

    /// 预加载所有可用的点云帧到内存
    pub fn preload_all_frames(&mut self) -> Result<()> {
        println!("Starting to preload all point cloud frames...");
        
        // 扫描文件夹中的所有点云文件
        let mut frame_files = Vec::new();
        if self.pointcloud_folder.exists() && self.pointcloud_folder.is_dir() {
            for entry in std::fs::read_dir(&self.pointcloud_folder)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_file() && path.extension().map_or(false, |ext| ext == "ply") {
                    if let Some(stem) = path.file_stem() {
                        if let Some(stem_str) = stem.to_str() {
                            // 解析文件名中的帧号 (例如: cloud_group_123.ply -> 123)
                            if let Some(frame_str) = stem_str.strip_prefix("cloud_group_") {
                                if let Ok(frame_num) = frame_str.parse::<usize>() {
                                    frame_files.push((frame_num, path));
                                }
                            }
                        }
                    }
                }
            }
        }
        
        // 按帧号排序
        frame_files.sort_by_key(|(frame_num, _)| *frame_num);
        
        println!("Found {} point cloud files to preload", frame_files.len());

        // For debugging we may want to limit how many frames we preload to speed up startup.
        // Cap to at most 4000 frames (keep first 4000 by frame order).
        let preload_limit = 4000usize;
        let total_to_preload = std::cmp::min(preload_limit, frame_files.len());
        println!("Preloading up to {} frames (debug limit)", total_to_preload);

        // Determine min and max frame numbers from sorted list
        if !frame_files.is_empty() {
            self.min_frame = frame_files.first().map(|(n, _)| *n).unwrap_or(0);
            // compute index up to which we preload
            let last_index = total_to_preload.saturating_sub(1);
            self.max_frame = frame_files.get(last_index).map(|(n, _)| *n).unwrap_or(self.min_frame);
        }

        // 批量加载前 total_to_preload 帧
        for (i, (frame_num, _)) in frame_files.iter().take(total_to_preload).enumerate() {
            if i % 100 == 0 {
                println!("Preloading frame {}/{}", i + 1, total_to_preload);
            }

            if let Ok(pointcloud) = self.load_frame(*frame_num) {
                self.loaded_frames.insert(*frame_num, pointcloud);
            }
        }
        
        println!("Preloaded {} point cloud frames into memory", self.loaded_frames.len());
        Ok(())
    }

    /// 根据当前时间获取对应的帧号
    pub fn time_to_frame(&self, time: f64) -> usize {
        // 假设时间间隔是0.1秒，将时间转换为帧号
        // Map relative time (0..duration) back to absolute frame number using min_frame
        let frame_offset = (time / 0.1) as isize;
        let base = self.min_frame as isize;
        let frame = base + frame_offset;
        if frame < 0 { 0 } else { frame as usize }
    }
    
    /// 根据帧号获取对应的时间
    pub fn frame_to_time(&self, frame_number: usize) -> f64 {
        // 假设时间间隔是0.1秒，将帧号转换为时间。使用 min_frame 作为时间基准
        (frame_number as f64 - self.min_frame as f64) * 0.1
    }

    /// 获取指定帧的点云文件路径
    pub fn get_frame_path(&self, frame_number: usize) -> PathBuf {
        self.pointcloud_folder.join(format!("cloud_group_{}.ply", frame_number))
    }

    /// 更新当前时间，现在所有帧都已预加载，只需要更新显示范围
    pub fn update_time(&mut self, current_time: f64) -> Result<()> {
        let current_frame = self.time_to_frame(current_time);
        let start_frame = current_frame.saturating_sub(self.frame_window);
        let end_frame = current_frame + self.frame_window;

        // 更新当前显示范围
        self.current_frame_range = (start_frame, end_frame);
        
        // 不再需要加载或清理，因为所有帧都已经在内存中
        Ok(())
    }

    /// 加载单个帧的点云数据
    fn load_frame(&self, frame_number: usize) -> Result<StandardPointCloud> {
        let frame_path = self.get_frame_path(frame_number);
        
        if !frame_path.exists() {
            return Err(anyhow::anyhow!("Point cloud file not found: {:?}", frame_path));
        }

        let file = std::fs::File::open(&frame_path)?;
        let pointcloud = StandardPointCloud::load_ply_with_bgr(file, false)?; // false表示不使用BGR

        // Flip X coordinate to match main map left-right orientation
        let mut flipped = pointcloud.clone();
        for (p, _c) in &mut flipped.points {
            p.x = -p.x;
        }

        println!("Loaded frame {} with {} points", frame_number, flipped.points.len());
        Ok(flipped)
    }

    /// 获取当前需要渲染的所有帧点云数据
    pub fn get_render_frames(&self, current_time: f64) -> Vec<FramePointCloud> {
        let current_frame = self.time_to_frame(current_time);
        let mut render_frames = Vec::new();

        // 只处理当前帧附近的帧，避免遍历所有帧
        let window_size = self.frame_window; // 使用 manager 配置的窗口大小
        let min_target = current_frame.saturating_sub(window_size);
        let max_target = current_frame + window_size;

        // Clamp to loaded frame range
        let min_loaded = self.min_frame;
        let max_loaded = self.max_frame;

        let start = std::cmp::max(min_target, min_loaded);
        let end = std::cmp::min(max_target, max_loaded);

        for frame_num in start..=end {
            if let Some(pointcloud) = self.loaded_frames.get(&frame_num) {
                let distance = (frame_num as i32 - current_frame as i32).abs() as f32;

                // 根据距离计算透明度：当前帧最不透明，远离的帧更透明
                let alpha = if frame_num == current_frame {
                    1.0 // 当前帧完全不透明
                } else {
                    // 距离越远越透明，最小透明度0.1
                    (1.0 - distance / (window_size as f32)).max(0.1)
                };

                render_frames.push(FramePointCloud {
                    frame_number: frame_num,
                    pointcloud: pointcloud.clone(),
                    alpha,
                });
            }
        }

        // 按帧号排序
        render_frames.sort_by_key(|f| f.frame_number);
        render_frames
    }

    /// 获取加载的帧数统计
    pub fn get_stats(&self) -> (usize, usize, usize) {
        let loaded_count = self.loaded_frames.len();
        let range_start = self.current_frame_range.0;
        let range_end = self.current_frame_range.1;
        (loaded_count, range_start, range_end)
    }
}
#!/usr/bin/env python3
import re

# Read the file
with open(r'd:\iw\DigitalTwins\web-splat\src\multi_frame_pointcloud.rs', 'r', encoding='utf-8') as f:
    content = f.read()

# Fix escaped newlines in the time_to_frame function
content = content.replace(r'(time / 0.1) as usize\n    }\n    \n    /// 根据帧号获取对应的时间\n    pub fn frame_to_time(&self, frame_number: usize) -> f64 {\n        // 假设时间间隔是0.1秒，将帧号转换为时间\n        frame_number as f64 * 0.1', 
                         '(time / 0.1) as usize\n    }\n    \n    /// 根据帧号获取对应的时间\n    pub fn frame_to_time(&self, frame_number: usize) -> f64 {\n        // 假设时间间隔是0.1秒，将帧号转换为时间\n        frame_number as f64 * 0.1')

# Write back
with open(r'd:\iw\DigitalTwins\web-splat\src\multi_frame_pointcloud.rs', 'w', encoding='utf-8') as f:
    f.write(content)

print("Fixed multi_frame_pointcloud.rs")
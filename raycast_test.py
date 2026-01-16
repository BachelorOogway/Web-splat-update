#!/usr/bin/env python3
"""
Enhanced raycast testing script for Web Splat
"""
import subprocess
import time
import os

def show_usage_instructions():
    """Show detailed usage instructions for testing the raycast feature"""
    print("""
🎯 射线投射功能测试说明

1. 启动程序：
   .\target\release\viewer.exe public\point_cloud.ply

2. 使用射线投射：
   - 打开 "🔫 Ray Casting" 窗口
   - 点击 "Enable" 启用射线投射模式
   - 调整参数：
     * Hit Threshold: 碰撞检测阈值 (推荐: 0.5-2.0)
     * Max Distance: 最大检测距离 (推荐: 1000)

3. 测试步骤：
   - 左键点击点云区域
   - 观察控制台输出的日志信息
   - 检查UI中的标记计数
   - 查看 "Recent Markers" 列表

4. 调试信息：
   - 控制台会显示详细的射线投射日志
   - 包括射线起点、方向、碰撞检测结果
   - 显示候选点数量和最终命中点坐标

5. 如果没有命中：
   - 增加 Hit Threshold 值
   - 尝试点击更密集的点云区域
   - 检查控制台的调试信息

6. WASD控制：
   - W/S: 前进/后退
   - A/D: 左移/右移  
   - Space/Shift: 上升/下降
   - 鼠标: 旋转视角
""")

def test_executable():
    """Test if the executable and test files exist"""
    print("🔍 检查文件...")
    
    viewer_path = "d:\\iw\\DigitalTwins\\web-splat\\target\\release\\viewer.exe"
    test_file = "d:\\iw\\DigitalTwins\\web-splat\\public\\point_cloud.ply"
    
    if not os.path.exists(viewer_path):
        print(f"❌ 找不到可执行文件: {viewer_path}")
        return False
    else:
        print(f"✅ 找到可执行文件: {viewer_path}")
    
    if not os.path.exists(test_file):
        print(f"❌ 找不到测试文件: {test_file}")
        return False
    else:
        print(f"✅ 找到测试文件: {test_file}")
        
        # Check file size to get an idea of point cloud size
        file_size = os.path.getsize(test_file) / 1024 / 1024  # MB
        print(f"   文件大小: {file_size:.2f} MB")
    
    return True

def main():
    print("=== Web Splat 射线投射功能增强版测试 ===")
    print()
    
    if not test_executable():
        print("❌ 预检查失败")
        return
    
    print("✅ 预检查通过")
    print()
    
    print("🆕 新增功能:")
    print("- 详细的射线投射日志输出")
    print("- 可调节的碰撞检测阈值 (0.01-5.0)")
    print("- 可调节的最大检测距离 (10-10000)")
    print("- 实时显示点云大小和标记数量")
    print("- 显示最近5个标记的坐标")
    print("- 改进的调试信息和错误诊断")
    print()
    
    show_usage_instructions()
    
    print("🚀 准备就绪! 运行以下命令开始测试:")
    print(".\\target\\release\\viewer.exe public\\point_cloud.ply")
    print()
    print("⚠️  注意观察控制台输出以获取详细的射线投射信息!")

if __name__ == "__main__":
    main()
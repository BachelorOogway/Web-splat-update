#!/usr/bin/env python3
"""
Enhanced raycast testing script for Web Splat with VISUAL MARKERS!
"""
import subprocess
import time
import os

def show_usage_instructions():
    """Show detailed usage instructions for testing the raycast feature"""
    print("""
🎯 射线投射功能测试说明 (现在有可视化标记!)

1. 启动程序：
   .\\target\\release\\viewer.exe public\\point_cloud.ply

2. 使用射线投射：
   - 打开 "🔫 Ray Casting" 窗口
   - 点击 "Enable" 启用射线投射模式
   - 调整参数：
     * Hit Threshold: 碰撞检测阈值 (推荐: 0.5-2.0)
     * Max Distance: 最大检测距离 (推荐: 1000)

3. 测试步骤：
   - 左键点击点云区域
   - 🔴 成功时会出现红色方块标记!
   - 观察控制台输出的详细日志信息
   - 检查UI中的标记计数和坐标列表

4. 🆕 可视化功能：
   - 每次成功的射线投射会在3D空间中放置一个红色方块
   - 方块会显示在射线击中点云的准确位置
   - 可以从不同角度观察标记
   - 使用WASD和鼠标移动来查看标记

5. 调试信息：
   - 控制台显示："Rendered X markers" 表示成功渲染标记
   - 详细的射线投射日志
   - 候选点数量和命中点坐标

6. 如果没有命中或看不到标记：
   - 增加 Hit Threshold 值 (尝试 1.0-3.0)
   - 尝试点击更密集的点云区域
   - 检查控制台是否显示 "Rendered X markers"
   - 如果有日志但看不到标记，尝试调整视角

7. WASD控制：
   - W/S: 前进/后退
   - A/D: 左移/右移  
   - Space/Shift: 上升/下降
   - 鼠标: 旋转视角
   - 使用这些控制来从不同角度查看你放置的红色标记!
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
    print("=== Web Splat 射线投射功能增强版测试 (现在有可视化!) ===")
    print()
    
    if not test_executable():
        print("❌ 预检查失败")
        return
    
    print("✅ 预检查通过")
    print()
    
    print("🆕 新增功能:")
    print("- ✨ 可视化红色方块标记 - 现在你能看到射线击中的位置!")
    print("- 详细的射线投射日志输出")  
    print("- 可调节的碰撞检测阈值 (0.01-5.0)")
    print("- 可调节的最大检测距离 (10-10000)")
    print("- 实时显示点云大小和标记数量")
    print("- 显示最近5个标记的坐标")
    print("- 改进的调试信息和错误诊断")
    print("- 🎮 完美的WASD相机控制")
    print()
    
    show_usage_instructions()
    
    print("🚀 准备就绪! 运行以下命令开始测试:")
    print(".\\target\\release\\viewer.exe public\\point_cloud.ply")
    print()
    print("🔴 现在你应该能看到红色的立方体标记了!")
    print("⚠️  注意观察控制台输出和3D场景中的红色标记!")

if __name__ == "__main__":
    main()
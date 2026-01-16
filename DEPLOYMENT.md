# 3DGS Viewer Deployment & User Guide

This document provides instructions on how to configure, build, and run the 3D Gaussian Splatting Viewer in a local Windows environment.

## 1. System Requirements

This project is built on the **WebGPU** stack. It **does not require CUDA**, but it does have specific GPU driver requirements.

*   **OS**: Windows 10 / 11 (Linux/macOS are also supported).
*   **GPU**:
    *   Graphics card supporting **Vulkan 1.2+** or **DirectX 12**.
    *   NVIDIA GTX 1060 or higher, or equivalent AMD/Intel GPUs.
    *   **NO CUDA Toolkit installation is required.**
*   **RAM**: Recommended 16GB or higher (depending on the point cloud size).

## 2. Environment Setup

Please ensure the following software is installed before proceeding.

### 2.1 Install Rust
The project is written in Rust, so you need the Rust toolchain.

1.  Visit the official Rust website: [https://rustup.rs/](https://rustup.rs/)
2.  Download `rustup-init.exe` and run it.
3.  Press `1` (Proceed with installation (default)) and hit Enter.
4.  After installation, **close and reopen** your terminal (PowerShell or CMD) and verify:
    ```powershell
    cargo --version
    ```

### 2.2 Install C++ Build Tools (Required for Windows)
Rust requires a C++ linker for some dependencies.

1.  Download and install **Visual Studio Build Tools** (or Visual Studio Community).
    *   Download: [Visual Studio Downloads](https://visualstudio.microsoft.com/downloads/)
2.  In the installer, check **"Desktop development with C++"**.
3.  Ensure the Windows SDK is selected.

### 2.3 Update GPU Drivers
**Important**: Please download and install the latest drivers from the NVIDIA / AMD website to ensure the best WGPU/Vulkan support.

## 3. Building

1.  **Open Terminal** (PowerShell) and navigate to the project root:
    ```powershell
    cd path\to\your\project\web-splat
    ```

2.  **Build the Project**:
    We need to build the Release version for optimal performance.
    ```powershell
    cargo build --release --bin viewer
    ```
    *   *Note: The first build may take a few minutes to download and compile dependencies.*

3.  **Verify Output**:
    Upon success, the executable will be located at:
    `.\target\release\viewer.exe`

## 4. Running

The Viewer requires two arguments: the **point cloud file path (.ply)** and the **camera configuration path (.json)**.

### 4.1 Data Preparation
Ensure you have:
*   `.ply` file: The 3D Gaussian Splatting model.
*   `cameras.json` file: The JSON file containing camera pose information.

### 4.2 Start Command

**Method A: Using Cargo (Recommended for Dev)**
```powershell
cargo run --release --bin viewer -- "path\to\your\model.ply" "path\to\your\cameras.json"
```
*(Note: The `--` separator is required to distinguish cargo arguments from program arguments)*

## 5. Web Debugging / UI Development

If you want to debug or develop the web interface (WASM version), follow these steps.

### 5.1 Prerequisites

*   **Python**: Required to run the local development server (`serve.py`).
*   **Wasm Target**:
    ```powershell
    rustup target add wasm32-unknown-unknown
    ```
*   **wasm-bindgen CLI**:
    ```powershell
    cargo install -f wasm-bindgen-cli --version 0.2.100
    ```
    *(Ensure the version matches `wasm-bindgen` in `Cargo.toml`)*

### 5.2 Build WASM

Run the provided PowerShell script to compile Rust code to WebAssembly and generate JS bindings. The script uses the `web-release` profile which includes debug symbols.

```powershell
.\build_wasm.ps1
```

### 5.3 Start Local Server

We provide a Python script to start a local server with the necessary headers (COOP/COEP) for SharedArrayBuffer support.

```powershell
python serve.py
```

### 5.4 Access in Browser

Open your browser (Chrome/Edge recommended) and visit:
*   **Debug UI**: [http://localhost:8080/debug.html](http://localhost:8080/debug.html)

## 6. Project Structure

The directory structure of the project is organized as follows:

```text
web-splat/
├── src/                        # Rust Core Source Code
│   ├── bin/                    # Binary entry points
│   ├── shaders/                # WGSL shaders for WebGPU
│   ├── renderer.rs             # Main rendering logic
│   └── ...
├── public/                     # Web Frontend Assets
│   ├── index.html              # Entry HTML file
│   ├── web_splats.js           # JavaScript bindings
│   └── ...
├── 3DGSresource/               # 3D Gaussian Splatting Resources
├── resource/                   # PointCloud viewer Resources (pointclouds, camera trajectory)
├── scripts/                    # Utility scripts
├── Cargo.toml                  # Rust Configuration
└── DEPLOYMENT.md               # Deployment Guide
```
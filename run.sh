./target/release/camera_trajectory.exe innowing.ply resource/extrinsics0 resource/pointcloud0
./target/release/viewer.exe 3DGSresource\innowall\point_cloud.ply 3DGSresource\innowall\cameras.json
cargo build --release --bin viewer 
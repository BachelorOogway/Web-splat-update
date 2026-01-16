$env:RUSTFLAGS='--cfg getrandom_backend="wasm_js"'
Write-Host "Building for WebAssembly..."
cargo build --no-default-features --target wasm32-unknown-unknown --lib --features npz --profile web-release

if ($LASTEXITCODE -eq 0) {
    Write-Host "Generating JS bindings..."
    wasm-bindgen --out-dir public --web target/wasm32-unknown-unknown/web-release/web_splats.wasm --no-typescript
    Write-Host "Done! The 'public' folder is ready to be deployed."
} else {
    Write-Error "Build failed."
}

//! Launcher logging configuration.

/// What `--logs` prints when `RUST_LOG` is not set: info level and up, our net thread at debug,
/// without the graphics backend's start-up probing (wgpu reports every missing Vulkan driver as
/// an error before it falls back).
pub const DEFAULT_LOG_FILTER: &str = "info,wb_backend=debug,wgpu_hal=off,wgpu_core=warn";

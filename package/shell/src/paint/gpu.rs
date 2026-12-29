//! GPU adapter and device choice on wgpu, shared by every runner: hardware
//! first, the platform's software rasterizer as the fallback.

/// What every runner draws into. Not the sRGB variant: a target that stores
/// colors as they come blends translucent ones in sRGB, as iOS, Android and
/// CSS do, where that variant would blend them in linear light.
pub(crate) const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// Room for texture and buffer views on Direct3D 12, the only system that
/// reads this limit. It sets the whole table aside when the device opens, and
/// the default of a million views takes tens of megabytes. The painter holds
/// a few views per image and glyph sheet.
const MAX_VIEWS: u32 = 1 << 16;

/// Opens a device on a hardware adapter when one works, else on the
/// platform's software rasterizer (WARP on Windows, lavapipe on Linux), so
/// VMs, CI machines and machines with broken drivers still render.
/// Hardware comes first: `power_preference` ranks software adapters last,
/// and only a failed first try asks for the software one alone.
pub(crate) async fn open(
    instance: &wgpu::Instance,
    power_preference: wgpu::PowerPreference,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let mut error = String::new();
    for force_fallback_adapter in [false, true] {
        let options = wgpu::RequestAdapterOptions {
            power_preference,
            force_fallback_adapter,
            compatible_surface,
            ..Default::default()
        };
        let adapter = match instance.request_adapter(&options).await {
            Ok(adapter) => adapter,
            Err(e) => {
                log::debug!("gpu: no adapter (software fallback: {force_fallback_adapter}): {e}");
                error = e.to_string();
                continue;
            }
        };
        let info = adapter.get_info();
        // A registered scene provider renders on this device, with the
        // features and limits it asks for.
        let requirements = crate::viewport::scene_provider::device_requirements(&adapter);
        let mut descriptor = wgpu::DeviceDescriptor {
            // On Vulkan and Direct3D 12 the default takes blocks of 128 and
            // 64 MB for the first resource, far more than a window needs. These
            // start at 8 and 4 MB, and grow with use. Metal has no such blocks.
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            required_limits: wgpu::Limits {
                max_non_sampler_bindings: MAX_VIEWS,
                ..Default::default()
            },
            ..Default::default()
        };
        if let Some(requirements) = &requirements {
            descriptor.required_features = requirements.features;
            descriptor.required_limits = requirements.limits.clone();
        }
        // Memory shared with the GPU needs no copy: see paint/upload.rs.
        if info.device_type == wgpu::DeviceType::IntegratedGpu {
            descriptor.required_features |=
                adapter.features() & wgpu::Features::MAPPABLE_PRIMARY_BUFFERS;
        }
        match adapter.request_device(&descriptor).await {
            Ok((device, queue)) => {
                if info.device_type == wgpu::DeviceType::Cpu {
                    log::warn!(
                        "gpu: software rendering ({}, {:?})",
                        info.name,
                        info.backend
                    );
                }
                return Ok((adapter, device, queue));
            }
            Err(e) => {
                log::debug!("gpu: {} rejected the device request: {e}", info.name);
                error = format!("{}: {e}", info.name);
            }
        }
    }
    Err(error)
}

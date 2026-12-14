// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A pipeline cache kept between sessions, so that a device compiles each of the material pipeline's variants once: the
//! driver's compiled pipelines, read from a file in the app's folder for them when the first renderer is made, and
//! written back when an environment's variants have been compiled. The headset and the desktop window say the folder
//! as they start, [`keep_in`]. Only Vulkan has a pipeline cache, wgpu's `PIPELINE_CACHE`; elsewhere, or without a
//! folder, every variant is compiled as it was. See `design/rendering.md`.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The device feature the cache needs, which the headset and the desktop window ask for where the adapter has it.
pub const FEATURES: wgpu::Features = wgpu::Features::PIPELINE_CACHE;

/// A device's pipeline cache, and the file it is kept in.
pub struct PipelineCache {
    cache: wgpu::PipelineCache,
    path: PathBuf,
}

impl PipelineCache {
    /// The cache of `device`, made by the adapter `adapter`, kept in `directory`, in a file named for the adapter, its
    /// vendor and device, whose driver wgpu checks as it reads it, so that a new driver starts afresh; what the file held, if it held anything this device can use; or
    /// none, if the device has no pipeline cache.
    pub fn open(
        device: &wgpu::Device,
        adapter: &wgpu::AdapterInfo,
        directory: &Path,
    ) -> Option<Self> {
        let path = device
            .features()
            .contains(FEATURES)
            .then(|| wgpu::util::pipeline_cache_key(adapter))
            .flatten()
            .map(|key| directory.join(key))?;
        let data = std::fs::read(&path).ok();
        // SAFETY: the data is what `Self::save` wrote for an adapter of the same key, of the same vendor, device and
        // driver, and with `fallback` the driver checks it and starts with an empty cache where it cannot use it.
        let cache = unsafe {
            device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                label: Some("Material pipeline cache"),
                data: data.as_deref(),
                fallback: true,
            })
        };
        log::info!(
            "Pipeline cache {}, {}",
            path.display(),
            match &data {
                Some(data) => format!("{} bytes read", data.len()),
                None => "new".to_owned(),
            }
        );
        Some(Self { cache, path })
    }

    /// The cache, to compile pipelines through.
    pub fn cache(&self) -> &wgpu::PipelineCache {
        &self.cache
    }

    /// Write what it holds to its file, whole or not at all, saying in the log what went wrong: on Vulkan, the only
    /// backend with a cache, there is always something.
    pub fn save(&self) {
        self.write(&self.cache.get_data().unwrap_or_default());
    }

    fn write(&self, data: &[u8]) {
        let written = self.path.with_extension("part");
        let result = std::fs::create_dir_all(self.path.parent().unwrap_or(Path::new(".")))
            .and_then(|_| std::fs::write(&written, data))
            .and_then(|_| std::fs::rename(&written, &self.path));
        match result {
            Ok(()) => log::info!(
                "Pipeline cache {}, {} bytes written",
                self.path.display(),
                data.len()
            ),
            Err(error) => log::warn!(
                "Pipeline cache {} is not written: {error}",
                self.path.display()
            ),
        }
    }
}

/// The folder the program keeps its pipeline cache in, if it keeps one, and the cache once opened.
static KEPT: Mutex<(Option<PathBuf>, Option<Arc<PipelineCache>>)> = Mutex::new((None, None));

/// Keep the program's pipeline cache in `folder`, from the next renderer made, or in none, as the headset and the
/// desktop window say as they start, each its own folder beside its cache of content.
pub fn keep_in(folder: Option<PathBuf>) {
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *kept = (folder, None);
}

/// The program's pipeline cache for `device`, its one device, opened once from the folder [`keep_in`] said; none
/// without a folder or on a device without one.
pub fn kept(device: &wgpu::Device) -> Option<Arc<PipelineCache>> {
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if kept.1.is_none() {
        let opened = kept
            .0
            .as_deref()
            .and_then(|folder| PipelineCache::open(device, &device.adapter_info(), folder));
        kept.1 = opened.map(Arc::new);
    }
    kept.1.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_gpu;

    #[test]
    fn a_device_s_pipelines_are_kept_in_a_file_of_its_adapter_s() {
        // What the log says, as it is said.
        log::set_max_level(log::LevelFilter::Trace);
        test_gpu::with(
            |test_gpu::Gpu {
                 device, adapter, ..
             }| {
                let directory = std::env::temp_dir()
                    .join(format!("tomori-pipeline-cache-{}", std::process::id()));
                let info = adapter.get_info();
                // A device without the feature has none.
                let (plain, _) =
                    pollster::block_on(adapter.request_device(&Default::default())).unwrap();
                assert!(PipelineCache::open(&plain, &info, &directory).is_none());
                // Every Vulkan device has one.
                let cache =
                    PipelineCache::open(&device, &info, &directory).expect("a pipeline cache");
                let path = directory.join(wgpu::util::pipeline_cache_key(&info).unwrap());
                assert!(!path.exists());
                let _ = cache.cache();
                cache.save();
                cache.write(b"kept");
                assert_eq!(std::fs::read(&path).unwrap(), b"kept");
                // Read again, what the driver cannot use is set aside, and it is written anew.
                let again = PipelineCache::open(&device, &info, &directory).unwrap();
                again.save();
                // Where it cannot be written, it is not, and nothing fails.
                let blocked = PipelineCache {
                    cache: again.cache,
                    path: path.join("inside a file"),
                };
                blocked.write(b"lost");
                // The program's, kept in a folder it says, opened once.
                assert!(kept(&device).is_none());
                keep_in(Some(directory.clone()));
                let program = kept(&device).unwrap();
                assert!(Arc::ptr_eq(&program, &kept(&device).unwrap()));
                keep_in(None);
                assert!(kept(&device).is_none());
                std::fs::remove_dir_all(&directory).unwrap();
            },
        );
    }
}

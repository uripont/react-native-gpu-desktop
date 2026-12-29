//! GPU buffers that live from frame to frame. A frame hands each all of its
//! data, and what the buffer already holds is not uploaded again.
//!
//! Where the GPU shares the computer's memory, data is written straight into
//! a buffer the GPU reads. Elsewhere it goes through staging memory, which
//! the GPU copies from.

use std::sync::{Arc, Mutex};

/// The staging memory a frame's writes share. Most frames write less; one
/// that writes more gets a piece of its own.
const STAGING_BYTES: u64 = 64 * 1024;

/// Memory that the frames' writes go through, used again once the GPU has
/// copied from it. `Queue::write_buffer` allocates and frees it every time.
pub fn staging(device: &wgpu::Device) -> wgpu::util::StagingBelt {
    wgpu::util::StagingBelt::new(device.clone(), STAGING_BYTES)
}

/// Where a frame's writes are recorded: ahead of its passes, in its encoder.
pub struct Writer<'a> {
    pub device: &'a wgpu::Device,
    pub staging: &'a mut wgpu::util::StagingBelt,
    pub encoder: &'a mut wgpu::CommandEncoder,
}

pub struct Upload {
    label: &'static str,
    usage: wgpu::BufferUsages,
    buffer: Option<wgpu::Buffer>,
    /// What was last written, which the buffer starts with.
    held: Vec<u8>,
    /// Shared memory only: earlier buffers the GPU is done with, mapped.
    free: Arc<Mutex<Vec<wgpu::Buffer>>>,
}

impl Upload {
    pub fn new(label: &'static str, usage: wgpu::BufferUsages) -> Self {
        Self {
            label,
            usage,
            buffer: None,
            held: Vec::new(),
            free: Arc::default(),
        }
    }

    /// Makes `data` what the buffer starts with; once a frame at most.
    /// Returns whether that took another buffer, so that what is bound to it
    /// can be bound again.
    pub fn write<T: bytemuck::Pod>(&mut self, to: &mut Writer<'_>, data: &[T]) -> bool {
        let data: &[u8] = bytemuck::cast_slice(data);
        if data.is_empty() || self.held.get(..data.len()) == Some(data) {
            return false;
        }
        let shared = wgpu::Features::MAPPABLE_PRIMARY_BUFFERS;
        let replaced = if to.device.features().contains(shared) {
            self.write_shared(to.device, data);
            true
        } else {
            self.write_staged(to, data)
        };
        self.held.clear();
        self.held.extend_from_slice(data);
        replaced
    }

    /// Writes to a buffer no frame is using, and lets go of the last one.
    fn write_shared(&mut self, device: &wgpu::Device, data: &[u8]) {
        let size = data.len() as u64;
        let usage = self.usage | wgpu::BufferUsages::MAP_WRITE;
        let next = {
            let mut free = self.free.lock().unwrap_or_else(|e| e.into_inner());
            free.retain(|buffer| buffer.size() >= size);
            free.pop()
        }
        .unwrap_or_else(|| self.create(device, size, usage, true));
        match next.get_mapped_range_mut(..size) {
            Ok(mut range) => range.copy_from_slice(data),
            Err(e) => log::error!("gpu: {} not written: {e}", self.label),
        }
        next.unmap();
        if let Some(last) = self.buffer.replace(next) {
            let (free, buffer) = (self.free.clone(), last.clone());
            // Called once the frames drawn from it are done.
            last.map_async(wgpu::MapMode::Write, .., move |mapped| {
                if mapped.is_ok() {
                    free.lock().unwrap_or_else(|e| e.into_inner()).push(buffer);
                }
            });
        }
    }

    /// Records a copy into the buffer. Returns whether it is a new, larger one.
    fn write_staged(&mut self, to: &mut Writer<'_>, data: &[u8]) -> bool {
        let size = data.len() as u64;
        let fitting = self.buffer.take().filter(|buffer| buffer.size() >= size);
        let replaced = fitting.is_none();
        let usage = self.usage | wgpu::BufferUsages::COPY_DST;
        let buffer = fitting.unwrap_or_else(|| self.create(to.device, size, usage, false));
        if let Some(size) = wgpu::BufferSize::new(size) {
            to.staging
                .write_buffer(to.encoder, &buffer, 0, size)
                .copy_from_slice(data);
        }
        self.buffer = Some(buffer);
        replaced
    }

    fn create(
        &self,
        device: &wgpu::Device,
        size: u64,
        usage: wgpu::BufferUsages,
        mapped_at_creation: bool,
    ) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(self.label),
            size: size.next_power_of_two(),
            usage,
            mapped_at_creation,
        })
    }

    /// The buffer, once something has been written.
    pub fn buffer(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }
}

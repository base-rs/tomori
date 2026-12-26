// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the farmyard suite's tests share: the size of what they draw, the space they draw, where the farmyard's own
//! poses stand in it, and what is drawn read back.
use tomori_protocol::Pose;

/// The width of what the tests draw, in pixels.
pub const WIDTH: u32 = 1280;
/// The height of what the tests draw, in pixels.
pub const HEIGHT: u32 = 720;
/// The space the tests' conversations join.
pub const SPACE: &str = "space-1";

/// Where the farmyard's own poses stand in a space, carried from its arrival to home, as the server carries them.
pub fn carried(pose: Pose) -> Pose {
    Pose::carriage(&tomori_server_application::farmyard_arrival()).carry(&pose)
}

/// What is drawn into `texture`, `WIDTH` by `HEIGHT`, read back.
pub fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> image::RgbaImage {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("farmyard readback"),
        size: (WIDTH * HEIGHT * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: Some(HEIGHT),
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    receiver.recv().unwrap().unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap().to_vec();
    buffer.unmap();
    image::RgbaImage::from_raw(WIDTH, HEIGHT, data).unwrap()
}

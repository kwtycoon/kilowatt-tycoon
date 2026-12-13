//! Optional frame export for the native game playtests.
//! The game advances at a fixed simulation rate independent of disk speed.
use super::handling::sound::Track;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use std::{collections::BTreeMap, fs::File, io::Write, path::PathBuf};

// GPU readbacks can arrive out of order. Send the original capture order
// to a waiting encoder, with at most the in-flight readbacks in memory.
struct Stream<W> {
    output: W,
    next: usize,
    pending: BTreeMap<usize, Vec<u8>>,
}

impl<W: Write> Stream<W> {
    fn new(output: W) -> Self {
        Self {
            output,
            next: 0,
            pending: default(),
        }
    }

    fn submit(&mut self, frame: usize, pixels: Vec<u8>) {
        assert!(frame >= self.next && self.pending.insert(frame, pixels).is_none());
        while let Some(bytes) = self.pending.remove(&self.next) {
            self.output
                .write_all(&bytes)
                .expect("write frame to video encoder");
            self.next += 1;
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct Recording {
    directory: Option<PathBuf>,
    audio: bool,
    requested: usize,
    completed: usize,
    stream: Option<Stream<File>>,
    size: UVec2,
    target: Option<Handle<Image>>,
}

impl Recording {
    pub(super) fn install(app: &mut App) {
        Self::install_from(app, "KW_TOUR_FRAMES");
    }
    pub(super) fn install_from(app: &mut App, variable: &str) {
        Self::install_at(app, variable, UVec2::new(1920, 1080), None);
    }
    pub(super) fn install_at(
        app: &mut App,
        variable: &str,
        size: UVec2,
        target: Option<Handle<Image>>,
    ) {
        let directory = std::env::var_os(variable).map(PathBuf::from);
        let audio = std::env::var_os("KW_CONNECTOR_AUDIO").is_some();
        let mut stream = None;
        if let Some(dir) = &directory {
            std::fs::create_dir_all(dir).unwrap();
            if std::env::var_os("KW_VIDEO_PIPE").is_some() {
                let file = File::options()
                    .write(true)
                    .open(dir.join("video.pipe"))
                    .expect("open the frame pipe from record-route.sh");
                stream = Some(Stream::new(file));
            }
            if audio {
                app.insert_resource(Track::open(dir));
            }
            if target.is_none() {
                app.add_systems(Startup, move |mut window: Single<&mut Window>| {
                    // Winit applies a change of scale factor to a simultaneous
                    // physical resize. Keep the host DPI to avoid halving the
                    // movie on a 2x display. UI scales independently as usual.
                    window.resolution.set_physical_resolution(size.x, size.y);
                });
            }
        }
        app.insert_resource(Self {
            directory,
            size,
            target,
            audio,
            stream,
            ..default()
        });
    }
    pub(super) fn active(&self) -> bool {
        self.directory.is_some()
    }
    pub(super) fn complete(&self) -> bool {
        self.completed == self.requested
    }
    pub(super) fn frames(&self) -> usize {
        self.completed
    }
    pub(super) fn frame(&mut self, commands: &mut Commands) {
        self.frame_entity(commands);
    }
    /// Attach still-image observers to this same entity. Bevy allows just
    /// one screenshot per render target in a frame.
    pub(super) fn frame_entity(&mut self, commands: &mut Commands) -> Option<Entity> {
        let dir = self.directory.as_ref()?;
        let index = self.requested;
        self.requested += 1;
        if self.audio {
            commands.queue(Track::frame);
        }
        let target = self
            .target
            .as_ref()
            .map_or_else(Screenshot::primary_window, |image| {
                Screenshot::image(image.clone())
            });
        let mut request = commands.spawn(target);
        if self.stream.is_none() {
            request.observe(save_to_disk(dir.join(format!("{index:05}.png"))));
        }
        request.observe(
            move |shot: On<ScreenshotCaptured>, mut frames: ResMut<Recording>| {
                assert_eq!(shot.image.size(), frames.size, "movie frame resized");
                if let Some(stream) = &mut frames.stream {
                    let image = shot
                        .image
                        .clone()
                        .try_into_dynamic()
                        .expect("sRGB movie frame");
                    stream.submit(index, image.into_rgb8().into_raw());
                }
                frames.completed += 1;
            },
        );
        Some(request.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_gpu_readback_cannot_reorder_movie_frames() {
        let mut stream = Stream::new(Vec::new());
        for index in [1, 2, 0, 4, 3] {
            stream.submit(index, vec![index as u8; 3]);
        }
        assert_eq!(stream.output, [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4]);
        assert!(stream.pending.is_empty());
    }
}

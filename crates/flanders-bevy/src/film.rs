//! Records a piece of film: `--film OUT.rgb PATH`. The camera follows a path, nothing of the interface is shown, and time goes on by exactly one sixtieth of a second for each picture, however
//! long the computer takes to draw it. The pictures are written one after the other, three bytes a pixel, for a video encoder to read.
//!
//! PATH is a list of places with `;` between them, evenly spread over the film: `x=10 z=-5 up=2 zoom=60 pitch=20 yaw=140 hour=18 fov=40; zoom=30 yaw=170`. What a place leaves out stays as it was.
//! `-` records what somebody on foot sees, and `- yaw=10 pitch=-3 hour=18; yaw=60` lets them turn their head from where they looked. The length is that of `--benchmark`, which also waits until everything has been loaded.

use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use bevy::{
    camera::visibility::VisibilitySystems,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};

use crate::{
    camera::{Benchmark, Orbit},
    close_camera::CloseCamera,
    photo::Photo,
    scene::WorldScene,
};

const RATE: f64 = 60.0;
/// So many frames go by after the last picture, for those that are still on their way.
pub(crate) const TAIL: usize = 40;

/// Where the camera looks and from where, the hour and the lens.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Place {
    x: f32,
    z: f32,
    up: f32,
    zoom: f32,
    pitch: f32,
    yaw: f32,
    hour: f32,
    fov: f32,
}

impl Place {
    const FIRST: Self = Self { x: 0.0, z: 0.0, up: 0.0, zoom: 60.0, pitch: 25.0, yaw: 0.0, hour: 13.0, fov: 45.0 };

    fn read(mut self, text: &str) -> Result<Self, String> {
        for part in text.split_whitespace() {
            let (name, value) = part.split_once('=').ok_or_else(|| format!("{part}: a place on the path is told as name=value"))?;
            let value: f32 = value.parse().ok().filter(|value: &f32| value.is_finite()).ok_or_else(|| format!("{part}: not a number"))?;
            *match name {
                "x" => &mut self.x,
                "z" => &mut self.z,
                "up" => &mut self.up,
                "zoom" => &mut self.zoom,
                "pitch" => &mut self.pitch,
                "yaw" => &mut self.yaw,
                "hour" => &mut self.hour,
                "fov" => &mut self.fov,
                _ => return Err(format!("{name}: a place has x, z, up, zoom, pitch, yaw, hour and fov")),
            } = value;
        }
        if self.zoom <= 0.0 || !(5.0..=120.0).contains(&self.fov) {
            return Err("zoom has to be more than 0, and fov 5 to 120".into());
        }
        Ok(self)
    }

    fn numbers(self) -> [f32; 8] {
        [self.x, self.z, self.up, self.zoom.ln(), self.pitch, self.yaw, self.hour, self.fov]
    }

    fn of([x, z, up, zoom, pitch, yaw, hour, fov]: [f32; 8]) -> Self {
        Self { x, z, up, zoom: zoom.exp(), pitch, yaw, hour, fov }
    }
}

/// The path, and whether it is only that of the eyes of somebody on foot.
fn read_path(text: &str) -> Result<(Vec<Place>, bool), String> {
    let text = text.trim();
    if let Some(looks) = text.strip_prefix('-').filter(|looks| looks.is_empty() || looks.starts_with(' ')) {
        return if looks.trim().is_empty() { Ok((vec![], true)) } else { Ok((read_places(looks, Place { pitch: 0.0, ..Place::FIRST })?, true)) };
    }
    Ok((read_places(text, Place::FIRST)?, false))
}

fn read_places(text: &str, mut last: Place) -> Result<Vec<Place>, String> {
    text.split(';').map(|place| Place::read(last, place).inspect(|place| last = *place)).collect()
}

/// The place at `part` (0 to 1) of the way, on a smooth line through all of them.
fn along(path: &[Place], part: f32) -> Place {
    let at = part.clamp(0.0, 1.0) * (path.len() - 1) as f32;
    let i = (at as usize).min(path.len().saturating_sub(2));
    let t = at - i as f32;
    // (before the first and after the last one the line goes straight on)
    let get = |k: isize| -> [f32; 8] {
        let last = path.len() as isize - 1;
        let beyond = |end: isize, next: isize| {
            let (a, b) = (path[end as usize].numbers(), path[next.clamp(0, last) as usize].numbers());
            std::array::from_fn(|n| 2.0 * a[n] - b[n])
        };
        if k < 0 { beyond(0, 1) } else if k > last { beyond(last, last - 1) } else { path[k as usize].numbers() }
    };
    let i = i as isize;
    let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
    Place::of(std::array::from_fn(|n| {
        let (a, b, c, d) = (a[n], b[n], c[n], d[n]);
        0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
    }))
}

/// Writes the pictures in the order in which they were taken.
struct Reel {
    file: BufWriter<File>,
    next: usize,
    waiting: BTreeMap<usize, Vec<u8>>,
}

impl Reel {
    fn add(&mut self, number: usize, picture: Vec<u8>) -> std::io::Result<()> {
        self.waiting.insert(number, picture);
        while let Some(picture) = self.waiting.remove(&self.next) {
            self.file.write_all(&picture)?;
            self.next += 1;
        }
        self.file.flush()
    }
}

#[derive(Resource)]
pub(crate) struct Film {
    path: Vec<Place>,
    /// The path is that of the eyes of somebody on foot.
    eyes: bool,
    frames: usize,
    taken: usize,
    reel: Arc<Mutex<Reel>>,
}

impl Film {
    pub(crate) fn new(out: PathBuf, path: &str, frames: usize) -> Result<Self, String> {
        let (path, eyes) = read_path(path)?;
        let file = File::create(&out).map_err(|error| format!("{}: {error}", out.display()))?;
        let reel = Reel { file: BufWriter::new(file), next: 0, waiting: BTreeMap::new() };
        Ok(Self { path, eyes, frames, taken: 0, reel: Arc::new(Mutex::new(reel)) })
    }
}

pub(crate) struct FilmPlugin;

impl Plugin for FilmPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, fly.run_if(resource_exists::<Film>))
            .add_systems(PostUpdate, (bare.before(VisibilitySystems::VisibilityPropagate), take).run_if(resource_exists::<Film>));
    }
}

fn fly(film: Res<Film>, scene: Option<Res<WorldScene>>, mut photo: ResMut<Photo>, mut close: ResMut<CloseCamera>, mut cameras: Query<(&mut Orbit, &mut Transform, &mut Projection)>) {
    let (Some(scene), false) = (scene, film.path.is_empty()) else { return };
    if film.eyes {
        let place = along(&film.path, film.taken as f32 / (film.frames.max(2) - 1) as f32);
        close.turn_head(place.yaw.to_radians(), place.pitch.to_radians());
        crate::atmosphere::set_photo_phase(Some(place.hour.rem_euclid(24.0) / 24.0));
        return;
    }
    let Ok((mut orbit, mut transform, mut lens)) = cameras.single_mut() else { return };
    let ground = scene.ground();
    let part = film.taken as f32 / (film.frames.max(2) - 1) as f32;
    let place = along(&film.path, part);
    photo.held(place.fov);
    // (the ground is asked for at the places only: a camera that follows every hummock shakes)
    let level = |place: &Place| ground.height_afar(Vec2::new(place.x, place.z)).unwrap_or(0.0).max(0.0) + place.up;
    let levels: Vec<Place> = film.path.iter().map(|place| Place { up: level(place), ..*place }).collect();
    let centre = Vec3::new(place.x, along(&levels, part).up, place.z);
    orbit.pose(centre, place.yaw.to_radians(), place.pitch.to_radians(), place.zoom);
    *transform = orbit.transform(ground);
    if let Projection::Perspective(lens) = &mut *lens {
        lens.fov = place.fov.to_radians();
    }
    crate::atmosphere::set_photo_phase(Some(place.hour.rem_euclid(24.0) / 24.0));
}

fn bare(mut roots: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>) {
    for mut visibility in &mut roots {
        visibility.set_if_neq(Visibility::Hidden);
    }
}

/// Takes a picture every frame, from when the benchmark begins to measure.
fn take(mut commands: Commands, mut film: ResMut<Film>, benchmark: Option<Res<Benchmark>>, mut ready: Local<u8>) {
    if benchmark.is_none_or(|benchmark| benchmark.taken() == 0) || film.taken >= film.frames {
        return;
    }
    commands.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / RATE)));
    // (the first frame still has the old time)
    if *ready < 2 {
        *ready += 1;
        return;
    }
    let (number, reel) = (film.taken, film.reel.clone());
    film.taken += 1;
    commands.spawn(Screenshot::primary_window()).observe(move |capture: On<ScreenshotCaptured>| {
        let size = capture.image.size();
        if number == 0 {
            println!("film={}x{}", size.x, size.y);
        }
        let done = capture.image.clone().try_into_dynamic().map_err(|error| error.to_string()).and_then(|picture| {
            let mut reel = reel.lock().map_err(|error| error.to_string())?;
            reel.add(number, picture.to_rgb8().into_raw()).map_err(|error| error.to_string())
        });
        if let Err(error) = done {
            error!("Picture {number} of the film was lost: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_goes_through_its_places_and_keeps_what_is_left_out() {
        let (path, eyes) = read_path("x=10 zoom=100 yaw=350; x=20 zoom=25; z=8 yaw=400").unwrap();
        assert!(!eyes);
        assert_eq!((path[1].yaw, path[2].x, path[2].zoom), (350.0, 20.0, 25.0));
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} {b}");
        for (part, place) in [(0.0, path[0]), (0.5, path[1]), (1.0, path[2])] {
            let got = along(&path, part);
            near(got.x, place.x);
            near(got.zoom, place.zoom);
            near(got.yaw, place.yaw);
        }
        // two places make a straight line, and the zoom goes by equal parts
        let two = read_path("x=0 zoom=100; x=8 zoom=25").unwrap().0;
        near(along(&two, 0.25).x, 2.0);
        near(along(&two, 0.5).zoom, 50.0);
        let one = read_path("x=3").unwrap().0;
        near(along(&one, 0.7).x, 3.0);
        assert_eq!(read_path("-").unwrap(), (vec![], true));
        let (looks, eyes) = read_path("- yaw=-20 hour=18; yaw=35 pitch=-4").unwrap();
        assert!(eyes && looks.len() == 2);
        assert_eq!((looks[0].pitch, looks[1].yaw, looks[1].hour), (0.0, 35.0, 18.0));
        assert!(!read_path("x=-3").unwrap().1);
        assert!(read_path("x=a").is_err() && read_path("q=1").is_err() && read_path("zoom=0").is_err());
    }

    #[test]
    fn pictures_that_come_late_are_written_in_their_place() {
        let out = std::env::temp_dir().join(format!("belfry-film-{}.rgb", std::process::id()));
        let mut reel = Reel { file: BufWriter::new(File::create(&out).unwrap()), next: 0, waiting: BTreeMap::new() };
        for number in [1, 0, 3, 2] {
            reel.add(number, vec![number as u8; 3]).unwrap();
        }
        drop(reel);
        let written = std::fs::read(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        assert_eq!(written, [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3]);
    }
}

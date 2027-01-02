use crate::error::Error;
use crate::helpers::{Burst, Point, QRView, Raster};
use crate::versions::{RCQRBase, RCQRReading};

/// How an [`RCQRTracker`] looks for symbols.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RCQRTrackerOptions {
    /// As long as symbols are in sight, the whole image is searched for others once in so
    /// many images. 0 and 1 stand for every image.
    pub interval: usize,
    /// A symbol that was not seen in more images than this one after another is forgotten.
    /// If it comes back, it is a new one.
    pub patience: usize,
    /// How far around the place where a symbol is expected it is looked for, in lengths of
    /// its longer side.
    pub margin: f64,
    /// While no symbol is in sight, so many images are added up to one with less noise, in which
    /// symbols are looked for, too. That finds them in the dark. 0 and 1 stand for none.
    pub burst: usize,
}

impl Default for RCQRTrackerOptions {
    fn default() -> RCQRTrackerOptions {
        RCQRTrackerOptions { interval: 5, patience: 30, margin: 0.3, burst: 8 }
    }
}

/// A symbol that an [`RCQRTracker`] saw in an image.
#[derive(Clone, Debug)]
pub struct RCQRSight<R> {
    /// The same for the same symbol in each image, and larger for one that came later.
    pub id: u64,
    pub reading: R,
}

/// The upright rectangle around a symbol in an image.
#[derive(Clone, Copy, Debug)]
struct RCQRArea {
    low: Point,
    high: Point,
}

impl RCQRArea {
    /// `None` if the reading has no place in the image.
    fn of(reading: &impl RCQRReading) -> Option<RCQRArea> {
        let corners = reading.location()?.corners()?;
        let low = corners.iter().fold((f64::INFINITY, f64::INFINITY), |low, corner| (low.0.min(corner.0), low.1.min(corner.1)));
        let high = corners.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |high, corner| (high.0.max(corner.0), high.1.max(corner.1)));
        Some(RCQRArea { low, high })
    }

    fn center(&self) -> Point {
        ((self.low.0 + self.high.0) / 2.0, (self.low.1 + self.high.1) / 2.0)
    }

    fn side(&self) -> f64 {
        (self.high.0 - self.low.0).max(self.high.1 - self.low.1)
    }

    /// The way from the center of this one to that of another.
    fn way_to(&self, other: &RCQRArea) -> Point {
        let (a, b) = (self.center(), other.center());
        (b.0 - a.0, b.1 - a.1)
    }

    fn distance(&self, other: &RCQRArea) -> f64 {
        let (x, y) = self.way_to(other);
        x.hypot(y)
    }

    /// The whole pixels that this area covers after it has moved, with so much around it.
    /// `None` if they are all outside the image.
    fn pixels(&self, (x, y): Point, margin: f64, raster: &Raster) -> Option<[usize; 4]> {
        // A float that does not fit is cut off at the ends of the range.
        let range = |low: f64, high: f64, size: usize| {
            let (first, end) = ((low - margin) as usize, ((high + margin).ceil() as usize).min(size));
            (first < end).then(|| (first, end - first))
        };
        let (left, width) = range(self.low.0 + x, self.high.0 + x, raster.width())?;
        let (top, height) = range(self.low.1 + y, self.high.1 + y, raster.height())?;
        Some([left, top, width, height])
    }
}

/// A symbol that is followed from image to image.
#[derive(Clone, Debug)]
struct RCQRTrack {
    id: u64,
    data: Vec<u8>,
    /// The size in modules.
    size: usize,
    area: RCQRArea,
    /// How far it moved from one image to the next.
    motion: Point,
    /// The images since it was seen last.
    missed: usize,
}

impl RCQRTrack {
    /// The views that can show it. With large modules, those that take long are not among them.
    fn views(&self) -> Vec<QRView> {
        // Turned by 45 degrees, a symbol looks larger by a factor of 1.41.
        let module = self.area.side() / (1.5 * self.size as f64);
        QRView::ALL.into_iter().filter(|view| view.suits(module)).collect()
    }
}

/// Follows the symbols in images that come one after another, as from a camera.
///
/// The whole image is only searched from time to time. In between, each symbol is read
/// where it is expected, which takes a fraction of the time. To look for symbols that are hard
/// to see takes longer than to search the pixels as they are, so each search of a whole image
/// uses another one of the views of [`QRView::ALL`].
#[derive(Clone, Debug)]
pub struct RCQRTracker<V> {
    options: RCQRTrackerOptions,
    tracks: Vec<RCQRTrack>,
    next: u64,
    /// The images since the whole one was searched.
    age: usize,
    /// The number of the view ([`QRView::ALL`]) in which the whole image is searched next.
    view: usize,
    /// The images since a symbol was in sight, up to as many as are added up.
    burst: Option<Burst>,
    version: std::marker::PhantomData<fn() -> V>,
}

impl<V: RCQRBase> Default for RCQRTracker<V> {
    fn default() -> RCQRTracker<V> {
        RCQRTracker::new(RCQRTrackerOptions::default())
    }
}

impl<V: RCQRBase> RCQRTracker<V> {
    pub fn new(options: RCQRTrackerOptions) -> RCQRTracker<V> {
        RCQRTracker { options, tracks: Vec::new(), next: 0, age: 0, view: 0, burst: None, version: std::marker::PhantomData }
    }

    pub fn options(&self) -> &RCQRTrackerOptions {
        &self.options
    }

    /// Forgets all symbols. Those in the next image are new ones.
    pub fn forget(&mut self) {
        self.tracks.clear();
        self.burst = None;
    }

    /// The symbols in the next image, those that came first before the others. Only a
    /// failure of the device is an error.
    pub fn update(&mut self, raster: &Raster) -> Result<Vec<RCQRSight<V::Reading>>, Error> {
        // By the number of the track.
        let mut seen: Vec<Option<(RCQRArea, V::Reading)>> = self.tracks.iter().map(|_| None).collect();
        self.age += 1;
        // Those that were lost a moment ago may only have been blurred. They come last, as a
        // copy can have taken their place.
        let (current, lost): (Vec<usize>, Vec<usize>) = (0..self.tracks.len()).partition(|&number| self.tracks[number].missed == 0);
        let lost: Vec<usize> = lost.into_iter().filter(|&number| self.tracks[number].missed < self.options.interval).collect();
        let mut whole = self.age >= self.options.interval || self.tracks.iter().all(|track| track.missed > 0);
        for number in current.into_iter().chain(lost) {
            seen[number] = self.follow(&self.tracks[number], raster, &seen)?;
            // It went farther than expected, or is out of sight.
            whole |= seen[number].is_none() && self.tracks[number].missed == 0;
        }
        if whole {
            self.age = 0;
            self.search(raster, &mut seen)?;
            self.view = (self.view + 1) % QRView::ALL.len();
        }
        if seen.iter().any(Option::is_some) {
            self.burst = None;
        } else {
            self.gather(raster, &mut seen)?;
        }
        for (track, seen) in self.tracks.iter_mut().zip(&seen) {
            if let Some((area, _)) = seen {
                track.motion = if track.missed == 0 { track.area.way_to(area) } else { (0.0, 0.0) };
                (track.area, track.missed) = (*area, 0);
            } else {
                // Nobody knows where it goes from here.
                track.motion = (0.0, 0.0);
                track.missed += 1;
            }
        }
        let sights = self.tracks.iter().zip(seen).filter_map(|(track, seen)| Some(RCQRSight { id: track.id, reading: seen?.1 })).collect();
        self.tracks.retain(|track| track.missed <= self.options.patience);
        Ok(sights)
    }

    /// Reads a symbol where it is expected. `seen` has the others that were read already.
    fn follow(&self, track: &RCQRTrack, raster: &Raster, seen: &[Option<(RCQRArea, V::Reading)>]) -> Result<Option<(RCQRArea, V::Reading)>, Error> {
        let Some([x, y, width, height]) = track.area.pixels(track.motion, track.area.side() * self.options.margin, raster) else {
            return Ok(None);
        };
        let part = raster.part(x, y, width, height)?;
        let distance = |area: &RCQRArea| {
            let (dx, dy) = track.area.way_to(area);
            (dx - track.motion.0).hypot(dy - track.motion.1)
        };
        let is_it = |reading: V::Reading| {
            let reading = reading.moved(x as f64, y as f64);
            let area = RCQRArea::of(&reading)?;
            // A copy beside it has the same data, but is another one.
            let is_other = seen.iter().flatten().any(|(other, _)| other.distance(&area) < other.side() / 2.0);
            (reading.code().data() == track.data && !is_other).then_some((area, reading))
        };
        let views = track.views();
        let first = match V::read_in(&part, &views) {
            Ok(reading) => is_it(reading),
            Err(e) if e.is_of_device() => return Err(e),
            Err(_) => return Ok(None),
        };
        if first.as_ref().is_some_and(|(area, _)| distance(area) < area.side() / 2.0) {
            return Ok(first);
        }
        // Another symbol reaches into the part. Of copies, the nearest to the expected place is the same.
        Ok(V::read_all_in(&part, &views)?.into_iter().filter_map(is_it).min_by(|(a, _), (b, _)| distance(a).total_cmp(&distance(b))))
    }

    /// Searches the whole image, for symbols that are followed and for new ones.
    fn search(&mut self, raster: &Raster, seen: &mut Vec<Option<(RCQRArea, V::Reading)>>) -> Result<(), Error> {
        let readings = V::read_all_in(raster, &QRView::ALL[self.view..=self.view])?;
        self.assign(readings, seen);
        Ok(())
    }

    /// Adds the image to those before it, and looks for symbols in all of them together once there are enough.
    fn gather(&mut self, raster: &Raster, seen: &mut Vec<Option<(RCQRArea, V::Reading)>>) -> Result<(), Error> {
        if self.options.burst < 2 {
            return Ok(());
        }
        let is_added = match &mut self.burst {
            Some(burst) => burst.add(raster)?,
            None => false,
        };
        if !is_added {
            // Too small an image, or a failure of the device, which the next reading tells.
            self.burst = Burst::new(raster).ok();
        }
        let Some(burst) = self.burst.take_if(|burst| burst.count() >= self.options.burst) else {
            return Ok(());
        };
        let (x, y) = burst.shift();
        // Small modules are lost in the dark, and the view for them takes longer than the others together.
        let views = &QRView::ALL[..QRView::ALL.len() - 1];
        let readings = V::read_all_in(&burst.image()?, views)?.into_iter().map(|reading| reading.moved(f64::from(x), f64::from(y)));
        self.assign(readings.collect(), seen);
        Ok(())
    }

    /// Finds out which of the symbols that were read are followed already. The others are new.
    fn assign(&mut self, readings: Vec<V::Reading>, seen: &mut Vec<Option<(RCQRArea, V::Reading)>>) {
        let readings = readings.into_iter();
        let mut readings: Vec<_> = readings.filter_map(|reading| Some(Some((RCQRArea::of(&reading)?, reading.code().data(), reading)))).collect();
        // Of copies, those nearest to each other are the same. Where one was read in this very
        // image counts first, then where it is expected, and last where a lost one was.
        let mut pairs = Vec::new();
        for (number, track) in self.tracks.iter().enumerate() {
            let (order, from, motion) = match &seen[number] {
                Some((area, _)) => (0, area, (0.0, 0.0)),
                None => (1 + u8::from(track.missed > 0), &track.area, track.motion),
            };
            for (place, (area, data, _)) in readings.iter().enumerate().filter_map(|(place, reading)| Some((place, reading.as_ref()?))) {
                if *data == track.data {
                    let (x, y) = from.way_to(area);
                    let distance = (x - motion.0).hypot(y - motion.1);
                    // One that was read in this image cannot be somewhere else, too.
                    if order > 0 || distance < from.side() / 2.0 {
                        pairs.push((order, distance, number, place));
                    }
                }
            }
        }
        pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut is_known = vec![false; self.tracks.len()];
        for (_, _, number, place) in pairs {
            if !is_known[number]
                && let Some((area, _, reading)) = readings[place].take()
            {
                is_known[number] = true;
                seen[number] = Some((area, reading));
            }
        }
        for (area, data, reading) in readings.into_iter().flatten() {
            self.tracks.push(RCQRTrack { id: self.next, data, size: reading.code().size(), area, motion: (0.0, 0.0), missed: 0 });
            self.next += 1;
            seen.push(Some((area, reading)));
        }
    }
}

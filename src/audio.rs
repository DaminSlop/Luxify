//! Audio engine: GStreamer `playbin` (audio only), device listing and
//! metadata discovery. All decoding is done by the system's GStreamer plugins.

use gst::prelude::*;
use gst_pbutils::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Frequency bins delivered by the spectrum analyser (linear, 0 Hz to Nyquist).
pub const SPECTRUM_BINS: usize = 256;

#[derive(Debug)]
pub enum EngineEvent {
    Eos,
    Error(String),
}

pub struct Engine {
    playbin: gst::Element,
    _watch: gst::bus::BusWatchGuard,
    /// Latest spectrum magnitudes in dB (about -80 .. 0), updated ~30 times a second
    /// while audio plays. Empty when the `spectrum` plugin is not installed.
    pub spectrum: Rc<RefCell<Vec<f32>>>,
}

pub struct Meta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: u32,
}

pub fn init() -> Result<(), String> {
    gst::init().map_err(|e| {
        format!("GStreamer could not start: {e}. Install gstreamer and gst-plugins-base/good.")
    })
}

impl Engine {
    pub fn new(on_event: impl Fn(EngineEvent) + 'static) -> Result<Engine, String> {
        let playbin = gst::ElementFactory::make("playbin")
            .name("luxify-playbin")
            .build()
            .map_err(|_| {
                "The GStreamer \"playbin\" element is missing. Install gst-plugins-base.".to_string()
            })?;
        // Audio only (no video decoding, even for .mp4), software volume.
        playbin.set_property_from_str("flags", "audio+soft-volume");

        // Spectrum analyser for the Now Playing visualiser (gst-plugins-good).
        let spectrum: Rc<RefCell<Vec<f32>>> = Rc::new(RefCell::new(Vec::new()));
        match gst::ElementFactory::make("spectrum")
            .property("bands", SPECTRUM_BINS as u32)
            .property("threshold", -80i32)
            .property("interval", 33_000_000u64)
            .property("post-messages", true)
            .build()
        {
            Ok(el) => playbin.set_property("audio-filter", &el),
            Err(_) => crate::log_warn!(
                "GStreamer element \"spectrum\" is missing (install gst-plugins-good): the visualiser stays idle"
            ),
        }
        let spec_sink = spectrum.clone();

        let bus = playbin
            .bus()
            .ok_or_else(|| "GStreamer pipeline has no message bus".to_string())?;
        let watch = bus
            .add_watch_local(move |_, msg| {
                use gst::MessageView;
                match msg.view() {
                    MessageView::Eos(_) => on_event(EngineEvent::Eos),
                    MessageView::Element(el) => {
                        if let Some(s) = el.structure() {
                            if s.name() == "spectrum" {
                                if let Ok(mags) = s.get::<gst::List>("magnitude") {
                                    let mut v = spec_sink.borrow_mut();
                                    v.clear();
                                    v.extend(mags.iter().filter_map(|x| x.get::<f32>().ok()));
                                }
                            }
                        }
                    }
                    MessageView::Error(err) => {
                        let text = match err.debug() {
                            Some(d) => format!("{} ({})", err.error(), d),
                            None => err.error().to_string(),
                        };
                        on_event(EngineEvent::Error(text));
                    }
                    _ => {}
                }
                gst::glib::ControlFlow::Continue
            })
            .map_err(|e| format!("Could not watch the GStreamer bus: {e}"))?;
        Ok(Engine {
            playbin,
            _watch: watch,
            spectrum,
        })
    }

    pub fn play_file(&self, path: &str) -> Result<(), String> {
        let uri = gst::glib::filename_to_uri(path, None).map_err(|e| e.to_string())?;
        self.play_uri(uri.as_str())
    }

    /// Plays a file:// or https:// address.
    pub fn play_uri(&self, uri: &str) -> Result<(), String> {
        let _ = self.playbin.set_state(gst::State::Null);
        self.playbin.set_property("uri", uri);
        self.playbin
            .set_state(gst::State::Playing)
            .map_err(|_| "GStreamer could not start playback of this file.".to_string())?;
        Ok(())
    }

    pub fn resume(&self) {
        let _ = self.playbin.set_state(gst::State::Playing);
    }

    pub fn pause(&self) {
        let _ = self.playbin.set_state(gst::State::Paused);
    }

    pub fn stop(&self) {
        let _ = self.playbin.set_state(gst::State::Null);
    }

    pub fn position(&self) -> Option<f64> {
        self.playbin
            .query_position::<gst::ClockTime>()
            .map(|t| t.seconds_f64())
    }

    pub fn duration(&self) -> Option<f64> {
        self.playbin
            .query_duration::<gst::ClockTime>()
            .map(|t| t.seconds_f64())
    }

    pub fn seek(&self, secs: f64) {
        let t = gst::ClockTime::from_seconds_f64(secs.max(0.0));
        let _ = self.playbin.seek_simple(gst::SeekFlags::FLUSH, t);
    }

    /// `v` is the slider value 0..1; a cubic curve gives natural loudness steps.
    pub fn set_volume(&self, v: f64) {
        let v = v.clamp(0.0, 1.0);
        self.playbin.set_property("volume", v * v * v);
    }

    pub fn set_mute(&self, m: bool) {
        self.playbin.set_property("mute", m);
    }

    /// Empty name = system default output.
    pub fn set_device(&self, display_name: &str) -> Result<(), String> {
        let sink = if display_name.is_empty() {
            gst::ElementFactory::make("autoaudiosink")
                .build()
                .map_err(|_| "autoaudiosink is not available".to_string())?
        } else {
            let dev = collect_devices()
                .into_iter()
                .find(|d| d.display_name().as_str() == display_name)
                .ok_or_else(|| format!("The audio device \"{display_name}\" is not available."))?;
            dev.create_element(None)
                .map_err(|e| format!("Could not open \"{display_name}\": {e}"))?
        };
        let (_, current, _) = self.playbin.state(gst::ClockTime::ZERO);
        let pos = self.position();
        let _ = self.playbin.set_state(gst::State::Null);
        self.playbin.set_property("audio-sink", &sink);
        if current == gst::State::Playing || current == gst::State::Paused {
            let _ = self.playbin.set_state(gst::State::Paused);
            let _ = self.playbin.state(gst::ClockTime::from_seconds(2));
            if let Some(p) = pos {
                self.seek(p);
            }
            if current == gst::State::Playing {
                let _ = self.playbin.set_state(gst::State::Playing);
            }
        }
        Ok(())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.playbin.set_state(gst::State::Null);
    }
}

fn collect_devices() -> Vec<gst::Device> {
    let monitor = gst::DeviceMonitor::new();
    let _ = monitor.add_filter(Some("Audio/Sink"), None);
    if monitor.start().is_err() {
        return Vec::new();
    }
    let devices: Vec<gst::Device> = monitor.devices().into_iter().collect();
    monitor.stop();
    devices
}

/// Names of the available audio outputs (PipeWire / PulseAudio / ALSA).
pub fn list_output_devices() -> Vec<String> {
    let mut names: Vec<String> = collect_devices()
        .iter()
        .map(|d| d.display_name().to_string())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Reads tags and duration. Fails for files GStreamer cannot decode.
pub fn discover(path: &str) -> Result<Meta, String> {
    let uri = gst::glib::filename_to_uri(path, None).map_err(|e| e.to_string())?;
    let disc = gst_pbutils::Discoverer::new(gst::ClockTime::from_seconds(10))
        .map_err(|e| format!("Discoverer unavailable: {e}"))?;
    let info = disc
        .discover_uri(uri.as_str())
        .map_err(|e| format!("{e}"))?;
    let streams = info.audio_streams();
    let first = streams
        .iter()
        .next()
        .ok_or_else(|| "this file has no audio stream".to_string())?;
    let duration = info.duration().map(|d| d.seconds() as u32).unwrap_or(0);

    let tags = info.tags().or_else(|| first.tags());
    let (mut title, mut artist, mut album) = (String::new(), String::new(), String::new());
    if let Some(t) = tags {
        title = t
            .get::<gst::tags::Title>()
            .map(|v| v.get().to_string())
            .unwrap_or_default();
        artist = t
            .get::<gst::tags::Artist>()
            .map(|v| v.get().to_string())
            .unwrap_or_default();
        album = t
            .get::<gst::tags::Album>()
            .map(|v| v.get().to_string())
            .unwrap_or_default();
    }
    Ok(Meta {
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: album.trim().to_string(),
        duration,
    })
}

/// Lyrics stored inside the file's tags (ID3 USLT, Vorbis LYRICS, ...), if any.
pub fn embedded_lyrics(path: &str) -> Option<String> {
    let uri = gst::glib::filename_to_uri(path, None).ok()?;
    let disc = gst_pbutils::Discoverer::new(gst::ClockTime::from_seconds(10)).ok()?;
    let info = disc.discover_uri(uri.as_str()).ok()?;
    let tags = info.tags().or_else(|| info.audio_streams().iter().next().and_then(|s| s.tags()))?;
    let text = tags.get::<gst::tags::Lyrics>()?.get().to_string();
    let text = text.trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

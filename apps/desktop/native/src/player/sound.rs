//! The equalizer and how sound leaves the app.
use anyhow::Result;
use libmpv2::Mpv;
use serde::{Deserialize, Serialize};

/// The middle of each band in hertz, one octave apart.
pub(super) const BANDS: [u16; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// The strongest change of a band in decibels.
pub(super) const RANGE: f32 = 12.;
pub(super) const STEP: f32 = 0.5;
const LABEL: &str = "sassy-eq";
/// Formats that a TV or receiver can decode by itself.
const PASSTHROUGH: &str = "ac3,eac3,truehd,dts,dts-hd";

pub(super) type Gains = [f32; BANDS.len()];

pub(super) const PRESETS: [(&str, Gains); 7] = [
    ("flat", [0.; 10]),
    ("movie", [3.5, 3., 1.5, 0., -0.5, 0.5, 2., 2.5, 2., 1.5]),
    ("voices", [-4., -3., -1.5, 0., 2., 4., 4.5, 3., 0.5, -1.]),
    ("bass", [6., 5.5, 4., 2., 0., 0., 0., 0., 0., 0.]),
    ("music", [3., 2.5, 1., 0., -1., -0.5, 0.5, 2., 3., 3.5]),
    ("bright", [0., 0., 0., 0., 0., 1., 2.5, 4., 5., 5.5]),
    ("soft", [1., 1., 0.5, 0., 0., -1., -2., -3.5, -4.5, -5.]),
];
/// The name of the gains the viewer made.
pub(super) const OWN: &str = "own";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Sound {
    pub enabled: bool,
    pub gains: Gains,
    /// Kept while a preset is on, so trying one never loses the own sound.
    pub own: Gains,
    pub passthrough: bool,
}

impl Sound {
    pub fn restore(stored: Option<&String>) -> Self {
        let mut sound: Self = stored
            .and_then(|value| serde_json::from_str(value).ok())
            .unwrap_or_default();
        for gain in sound.gains.iter_mut().chain(&mut sound.own) {
            *gain = tidy(*gain);
        }
        sound
    }

    pub fn preset(&self) -> &'static str {
        PRESETS
            .iter()
            .find(|(_, gains)| *gains == self.gains)
            .map_or(OWN, |(name, _)| name)
    }

    pub fn has_own(&self) -> bool {
        self.own != [0.; 10]
    }

    /// The own sound is worth a choice once it exists.
    pub fn choices(&self) -> impl Iterator<Item = &'static str> {
        let presets = PRESETS.iter().map(|(name, _)| *name);
        presets.chain(self.has_own().then_some(OWN))
    }

    /// Picking a sound also turns the equalizer on. Flat changes nothing, so it
    /// leaves the switch alone.
    pub fn choose(mut self, name: &str) -> Self {
        let found = PRESETS.iter().find(|(id, _)| *id == name);
        if let Some(gains) = found
            .map(|(_, gains)| *gains)
            .or((name == OWN).then_some(self.own))
        {
            self.gains = gains;
            self.enabled |= name != "flat";
        }
        self
    }

    pub fn adjust(mut self, band: usize, gain: f32) -> Self {
        if let Some(slot) = self.gains.get_mut(band) {
            *slot = tidy(gain);
            self.own = self.gains;
            self.enabled = true;
        }
        self
    }

    /// What the sound really gets.
    fn effective(&self) -> Gains {
        if self.enabled { self.gains } else { [0.; 10] }
    }

    /// A strong boost needs headroom. The limiter catches what is left.
    fn headroom(&self) -> f32 {
        let highest = self.effective().into_iter().fold(0_f32, f32::max);
        10_f32.powf(-0.6 * highest / 20.)
    }

    fn filter(&self) -> String {
        let bands: String = BANDS
            .iter()
            .zip(self.effective())
            .enumerate()
            .map(|(index, (hz, gain))| format!("equalizer@band{index}=f={hz}:t=o:w=1:g={gain:.1},"))
            .collect();
        format!(
            "@{LABEL}:lavfi=[aformat=sample_fmts=fltp,{bands}volume@headroom=volume={:.4},alimiter=limit=0.97:level=0:latency=1]",
            self.headroom()
        )
    }
}

fn tidy(gain: f32) -> f32 {
    if !gain.is_finite() {
        return 0.;
    }
    ((gain / STEP).round() * STEP).clamp(-RANGE, RANGE)
}

/// Keeps the engine in step with the settings.
#[derive(Default)]
pub(super) struct Engine {
    applied: Sound,
    filtered: bool,
}

impl Engine {
    /// Bands move at once and without a gap. Returns true when `settle` must
    /// follow: a seek would otherwise bring the older gains back.
    pub fn apply(&mut self, mpv: &Mpv, next: Sound) -> Result<bool> {
        if next.passthrough != self.applied.passthrough {
            // A filter cannot change sound that is still packed.
            if next.passthrough {
                self.remove(mpv)?;
            }
            mpv.set_property(
                "audio-spdif",
                if next.passthrough { PASSTHROUGH } else { "" },
            )?;
            // The decoder is chosen when a track starts.
            if let Ok(track) = mpv.get_property::<i64>("aid") {
                mpv.set_property("aid", "no")?;
                mpv.set_property("aid", track)?;
            }
        }
        let old = std::mem::replace(&mut self.applied, next);
        if next.passthrough {
            return Ok(false);
        }
        if !self.filtered {
            if next.effective() != [0.; 10] {
                self.settle(mpv)?;
            }
            return Ok(false);
        }
        let command = |name: &str, value: String, target: String| {
            mpv.command("af-command", &[LABEL, name, &value, &target])
        };
        let mut live = true;
        for (index, (gain, before)) in next
            .effective()
            .into_iter()
            .zip(old.effective())
            .enumerate()
        {
            if gain != before {
                live &=
                    command("g", format!("{gain:.1}"), format!("equalizer@band{index}")).is_ok();
            }
        }
        if next.headroom() != old.headroom() {
            let volume = format!("{:.4}", next.headroom());
            live &= command("volume", volume, "volume@headroom".into()).is_ok();
        }
        if !live {
            self.settle(mpv)?;
        }
        Ok(live)
    }

    /// Store the current gains in the filter itself.
    pub fn settle(&mut self, mpv: &Mpv) -> Result<()> {
        if self.applied.effective() == [0.; 10] {
            // Untouched sound is the best flat setting.
            return self.remove(mpv);
        }
        if !self.applied.passthrough {
            mpv.command("af", &["add", &self.applied.filter()])?;
            self.filtered = true;
        }
        Ok(())
    }

    fn remove(&mut self, mpv: &Mpv) -> Result<()> {
        if std::mem::take(&mut self.filtered) {
            mpv.command("af", &["remove", &format!("@{LABEL}")])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_own_gains_survive_each_other() {
        let own = Sound::default().adjust(2, 4.26);
        assert!(own.enabled);
        assert_eq!((own.gains[2], own.preset()), (4.5, OWN));
        let bass = own.choose("bass");
        assert_eq!(bass.preset(), "bass");
        assert_eq!(bass.choose(OWN).gains, own.gains);
        assert_eq!(own.adjust(0, 99.).gains[0], RANGE);
        assert_eq!(own.adjust(0, f32::NAN).gains[0], 0.);
        assert_eq!(own.choose("unknown"), own);
        let text = serde_json::to_string(&own).unwrap();
        assert_eq!(Sound::restore(Some(&text)), own);
        assert_eq!(Sound::restore(Some(&"broken".into())), Sound::default());
        for (_, gains) in PRESETS {
            assert!(gains.iter().all(|gain| tidy(*gain) == *gain));
        }
    }

    #[test]
    fn the_engine_takes_live_changes_and_leaves_packed_sound_alone() -> Result<()> {
        let mpv = Mpv::with_initializer(|init| {
            init.set_option("vo", "null")?;
            init.set_option("ao", "null")
        })?;
        let mut engine = Engine::default();
        // Nothing to do, so the sound stays untouched.
        assert!(!engine.apply(&mpv, Sound::default())?);
        assert_eq!(mpv.get_property::<String>("af")?, "");
        mpv.command("loadfile", &["av://lavfi:sine=f=1000:r=48000:d=30"])?;
        let bass = Sound::default().choose("bass");
        engine.apply(&mpv, bass)?;
        assert!(mpv.get_property::<String>("af")?.contains("band9"));
        let started = std::time::Instant::now();
        while mpv.get_property::<i64>("audio-params/samplerate").is_err() {
            assert!(started.elapsed().as_secs() < 10, "no sound");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(engine.apply(&mpv, bass.adjust(5, -6.))?);
        engine.settle(&mpv)?;
        assert!(mpv.get_property::<String>("af")?.contains("g=-6.0"));
        let packed = Sound {
            passthrough: true,
            ..bass
        };
        assert!(!engine.apply(&mpv, packed)?);
        assert_eq!(mpv.get_property::<String>("af")?, "");
        assert!(mpv.get_property::<String>("audio-spdif")?.contains("eac3"));
        engine.apply(&mpv, bass)?;
        assert!(mpv.get_property::<String>("af")?.contains("band9"));
        engine.apply(&mpv, Sound::default())?;
        engine.settle(&mpv)?;
        assert_eq!(mpv.get_property::<String>("af")?, "");
        Ok(())
    }
}

// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::collections::HashMap;
use std::time::Duration;

use tomori_protocol::{AGENT_SOURCE, AudioFrame, Gate, REPLAY_SOURCE};

use super::ambience::Sounds;
use super::ambience::bus::Bus;
use super::spatial::{self, Ears, Placement, Scene};
use super::{Bank, Duck, Earcon, JitterBuffer, JitterOptions, Limiter, PlaybackStatistics, Shape};

/// How long a source may go without frames before its buffer is released.
const IDLE_LIMIT: Duration = Duration::from_secs(10);
/// How quickly a source's level falls once it plays more quietly: it drops to about a third over this time.
const LEVEL_RELEASE: Duration = Duration::from_millis(150);
/// How long playback takes to fade out when silenced, and back in afterwards, so that it does not click.
const FADE: Duration = Duration::from_millis(10);
/// The most sound cues that play at once; another replaces the one furthest through.
const VOICES: usize = 8;
/// The most ambient sounds that play at once, whatever an environment asks for; another replaces the one furthest
/// through.
const AMBIENT: usize = super::ambience::MOST_SOUNDS;
/// The most participants' voices measured at once without being played, for ducking alone; another is dropped until
/// one runs dry. See [`Mixer::measure`].
pub const MEASURED: usize = 4;

/// A sound an environment plays at a place in the scene, such as an animal calling: its samples, in `i16`
/// units, at `rate` samples a second, which the mixer plays at its own rate. See `design/spatial-audio.md`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub samples: std::sync::Arc<[f32]>,
    pub rate: u32,
}

impl Sound {
    pub fn new(samples: impl Into<std::sync::Arc<[f32]>>, rate: u32) -> Self {
        Self {
            samples: samples.into(),
            rate,
        }
    }
}

/// An ambient sound playing: what, from where, and how far through it is, in its own samples.
#[derive(Clone, Debug)]
struct Ambient {
    sound: Sound,
    position: spatial::Position,
    played: f64,
}
/// How far to the side a cue for one hand sounds.
const HAND_PAN: f32 = 0.4;

/// Where a sound cue sounds from, relative to the head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Centre,
    /// Towards the hand that acted.
    Left,
    Right,
    /// From the agent, for what the agent needs.
    Agent,
}

/// The output's channels: mono, or interleaved left and right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Mono,
    Stereo,
}

impl Layout {
    pub fn channels(self) -> usize {
        match self {
            Self::Mono => 1,
            Self::Stereo => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct MixerOptions {
    /// The output device rate.
    pub sample_rate: u32,
    pub jitter: JitterOptions,
}

impl Default for MixerOptions {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            jitter: JitterOptions::default(),
        }
    }
}

/// One buffered source and the level the mixer last measured for it, kept together so that [`Mixer::mix`] never inserts into a map on the audio thread.
struct Source {
    buffer: JitterBuffer,
    /// See [`Mixer::source_level`].
    level: f32,
    /// Whether the last mix of this source was at least [`super::duck::THRESHOLD`], which ducking follows.
    loud: bool,
    ears: Ears,
    /// When this source's current audio began to arrive, counted in [`Mixer::arrivals`], so that agent speech that came first plays first.
    arrived: u64,
    /// Set while a replay stopped here fades out and then plays silently until it runs dry: how far it has faded, in samples, from 0 at full volume to the length of a fade, silent.
    stopped: Option<u32>,
    /// Whether it is played, as its last frame was [`Mixer::push`]ed, or only measured for ducking, as its last frame was
    /// [`Mixer::measure`]d: never rendered, and given no level.
    heard: bool,
}

impl Source {
    fn new(sample_rate: u32, output_rate: u32, options: JitterOptions) -> Self {
        Self {
            buffer: JitterBuffer::new(sample_rate, options),
            level: 0.0,
            loud: false,
            ears: Ears::new(output_rate),
            arrived: 0,
            stopped: None,
            heard: true,
        }
    }
}

/// Whether `source` is the agent's speech, live or played again.
pub(crate) fn is_agent(source: u32) -> bool {
    source == AGENT_SOURCE || source == REPLAY_SOURCE
}

/// How `source` sounds now at `sample_rate`: where `scene` places it, or centred. Agent speech played again comes from where the agent is.
fn placement(scene: &Scene, sample_rate: u32, source: u32, layout: Layout) -> Placement {
    let falloff = if is_agent(source) {
        spatial::Falloff::AGENT
    } else {
        spatial::Falloff::PERSON
    };
    let position = scene.position(source).or_else(|| {
        is_agent(source)
            .then(|| scene.position(AGENT_SOURCE))
            .flatten()
    });
    match (scene.listener, position) {
        (Some(listener), Some(position)) => spatial::place(
            &listener,
            position,
            falloff,
            sample_rate,
            scene.mono || layout == Layout::Mono,
        ),
        _ => Placement::CENTRE,
    }
}

/// What one mix applies to each source it plays.
struct Pass<'a> {
    scene: &'a Scene,
    rate: u32,
    layout: Layout,
    frames: usize,
    /// How far a source's level falls over this mix.
    release: f32,
    /// The length of a fade, in samples.
    fade: u32,
    /// The length of this mix, in samples, as far as a fade goes in it.
    step: u32,
    /// The gain of agent speech from the start of this mix to its end, for its volume, mute, skip and ducking.
    agent: (f32, f32),
}

impl Pass<'_> {
    /// Add `source` to `accumulator`, mixed in `scratch`, after holding it back for its first `held` samples. Returns how many samples it played.
    fn mix(
        &self,
        id: u32,
        source: &mut Source,
        held: usize,
        scratch: &mut Vec<f32>,
        accumulator: &mut [f32],
        statistics: &mut PlaybackStatistics,
    ) -> usize {
        let frames = self.frames;
        let placement = placement(self.scene, self.rate, id, self.layout);
        let (stop_from, stop_to) = match source.stopped {
            Some(faded) => {
                let to = faded.saturating_add(self.step).min(self.fade);
                source.stopped = Some(to);
                (
                    1.0 - faded as f32 / self.fade as f32,
                    1.0 - to as f32 / self.fade as f32,
                )
            }
            None => (1.0, 1.0),
        };
        let gain = if is_agent(id) {
            (self.agent.0 * stop_from, self.agent.1 * stop_to)
        } else {
            (1.0, 1.0)
        };
        // Mixed at unity gain and measured before the gain is applied, so muted agent speech still shows as speaking.
        scratch.clear();
        scratch.resize(frames, 0.0);
        let held = held.min(frames);
        if held > 0 {
            source.buffer.wait(held, self.rate);
        }
        // Held for the whole mix, it does not start, even with nothing to play into.
        let played = if held < frames {
            source
                .buffer
                .mix_into(&mut scratch[held..], self.rate, 1.0, statistics)
        } else {
            0
        };
        // Faded out and run dry, a stopped replay is over, and what comes next of it is heard.
        if source.stopped == Some(self.fade) && !source.buffer.has_audio() {
            source.stopped = None;
        }
        let energy: f32 = scratch.iter().map(|sample| sample * sample).sum();
        let rms = (energy / frames.max(1) as f32).sqrt() / f32::from(i16::MAX);
        source.loud = rms >= super::duck::THRESHOLD;
        // A voice measured and not played ducks what it should, and nothing more: it has no level and is not heard.
        if !source.heard {
            source.level = 0.0;
            return played;
        }
        source.level = rms.min(1.0).max(source.level * self.release);
        match self.layout {
            Layout::Mono => source
                .ears
                .render_mono(scratch, placement, gain, accumulator),
            Layout::Stereo => source.ears.render(scratch, placement, gain, accumulator),
        }
        played
    }
}

/// A sound cue playing, and how far through it is.
#[derive(Clone, Copy, Debug)]
struct Voice {
    earcon: Earcon,
    direction: Direction,
    position: usize,
}

/// Mixes every remote participant and the agent speech stream into one `i16` stream at the device rate, mono or stereo, with this client's own sound cues.
///
/// Feed it every received [`AudioFrame`] with [`Self::push`] and pull output from the audio callback with [`Self::mix`] or [`Self::mix_stereo`]. In stereo, each source is placed where the [`Scene`] says it is, relative to its listener (see [`spatial::place`]); a source the scene does not place plays centred. Agent speech ducks while a person speaks ([`Duck`]). Each source has its own [`JitterBuffer`], so one late or bursty participant does not delay the others. Agent volume and mute are local to this mixer, and apply to agent speech played again from [`REPLAY_SOURCE`] as to live agent speech; muting still consumes agent audio in real time, so unmuting resumes live speech rather than replaying what was missed.
///
/// Sound cues ([`Self::play`]) are local: never sent, never a source, never muted with agent speech. They are rendered once when the mixer is created, so playing one allocates nothing. Silencing ([`Self::set_silenced`]) fades out everything but the cues that bypass it, then the limiter comes last.
pub struct Mixer {
    options: MixerOptions,
    sources: HashMap<u32, Source>,
    /// This client's own participant number, whose audio is never played back.
    local_source: Option<u32>,
    agent_volume: f32,
    agent_muted: bool,
    /// Whether the rest of what the agent is saying is skipped here, which fades it out rather than stopping it.
    agent_skipped: bool,
    /// How far agent speech has faded out for a skip, in samples: 0 is full volume, and the fade length is silent.
    skip_faded: u32,
    /// Whether agent speech was heard in the last mix, so that a skip fades out only what is heard.
    agent_heard: bool,
    limiter: Limiter,
    accumulator: Vec<f32>,
    /// One source's contribution to the current [`Self::mix`] call, so its level can be measured.
    scratch: Vec<f32>,
    statistics: PlaybackStatistics,
    bank: Bank,
    voices: [Option<Voice>; VOICES],
    /// The cues that play through silencing, for the current [`Self::mix`] call.
    bypass: Vec<f32>,
    silenced: bool,
    scene: Scene,
    duck: Duck,
    /// How far through the echo probe playback is, while it plays.
    probe: Option<usize>,
    /// The layout the limiter was made for, since it counts its release in samples.
    limited: Layout,
    /// How far playback has faded out, in samples: 0 is full volume, and the fade length is silent.
    faded: u32,
    /// The ambient sounds playing.
    ambient: [Option<Ambient>; AMBIENT],
    /// The environment's ambience, fed by its own thread, while there is one.
    bus: Option<Box<Bus>>,
    /// The ambience bus's mix, the ambient sounds' and the ambience's, for the current [`Self::mix`] call.
    bus_mix: Vec<f32>,
    /// The participant's ambience level, as a gain, and the gain the last mix ended at, before ducking.
    ambience_gain: f32,
    ambience_applied: f32,
    /// The ambience ducking under anyone speaking.
    ambience_duck: Duck,
    /// How many times a source's audio has begun to arrive, after running dry or for the first time.
    arrivals: u64,
}

impl Mixer {
    pub fn new(options: MixerOptions) -> Self {
        assert!(
            options.sample_rate > 0,
            "device sample rate must be positive"
        );
        Self {
            options,
            sources: HashMap::new(),
            local_source: None,
            agent_volume: 1.0,
            agent_muted: false,
            agent_skipped: false,
            skip_faded: 0,
            agent_heard: false,
            limiter: Limiter::new(options.sample_rate),
            accumulator: Vec::new(),
            scratch: Vec::new(),
            statistics: PlaybackStatistics::default(),
            bank: Bank::new(options.sample_rate),
            voices: [None; VOICES],
            bypass: Vec::new(),
            silenced: false,
            faded: 0,
            scene: Scene::default(),
            duck: Duck::default(),
            probe: None,
            limited: Layout::Mono,
            ambient: Default::default(),
            bus: None,
            bus_mix: Vec::new(),
            ambience_gain: 1.0,
            ambience_applied: 1.0,
            ambience_duck: Duck::new(Shape::AMBIENCE),
            arrivals: 0,
        }
    }

    /// Play `sound` from `position`, in the scene, unless someone can be heard speaking now, the agent or a person, so
    /// that it never plays over speech, or unless `sounds` lets it begin [through speech](Sounds::over_speech), ducked
    /// with the ambience. Placed and made quieter with distance as a person's voice is, but without its delay or
    /// shadow. When [`Sounds::most`] already play, it replaces the one furthest through.
    pub fn ambient(&mut self, sound: Sound, position: spatial::Position, sounds: Sounds) {
        let speaking = self.sources.iter().any(|(&id, source)| {
            if is_agent(id) {
                !self.agent_muted && !self.agent_skipped && source.buffer.is_playing()
            } else {
                source.loud
            }
        });
        if (speaking && !sounds.over_speech()) || sound.rate == 0 {
            return;
        }
        let most = sounds.most().clamp(1, AMBIENT);
        let slot = if self.playing_ambient() < most {
            self.ambient
                .iter()
                .position(Option::is_none)
                .expect("fewer play than there are slots")
        } else {
            self.furthest_ambient(None).expect("at least one plays")
        };
        self.ambient[slot] = Some(Ambient {
            sound,
            position,
            played: 0.0,
        });
        // A budget lowered since, as by another environment's, ends the furthest through beyond it.
        while self.playing_ambient() > most {
            let furthest = self
                .furthest_ambient(Some(slot))
                .expect("more play than the one begun");
            self.ambient[furthest] = None;
        }
    }

    /// The ambient sound playing furthest through but `except`, if any.
    fn furthest_ambient(&self, except: Option<usize>) -> Option<usize> {
        (0..AMBIENT)
            .filter(|index| Some(*index) != except)
            .filter_map(|index| Some((index, self.ambient[index].as_ref()?.played)))
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(index, _)| index)
    }

    /// How many ambient sounds are playing.
    pub fn playing_ambient(&self) -> usize {
        self.ambient.iter().flatten().count()
    }

    /// Mix the ambience its thread feeds `bus`, or none, at the mixer's rate. See [`super::ambience`].
    pub(crate) fn set_ambience_bus(&mut self, bus: Option<Box<Bus>>) {
        self.bus = bus.map(|mut bus| {
            bus.prepare(self.options.sample_rate);
            bus
        });
    }

    /// The ambience bus, taken for a mixer made again at another rate.
    pub(crate) fn take_ambience_bus(&mut self) -> Option<Box<Bus>> {
        self.bus.take()
    }

    /// How many of the ambience's voices are playing, and how many times one's next block was late.
    pub fn playing_ambience(&self) -> (usize, u64) {
        self.bus
            .as_ref()
            .map_or((0, 0), |bus| (bus.playing(), bus.late()))
    }

    /// Play the ambience bus, the ambience and the ambient sounds, at `gain`, the participant's level: the next mix
    /// glides to it. Negative values are treated as zero.
    pub fn set_ambience_gain(&mut self, gain: f32) {
        self.ambience_gain = gain.max(0.0);
    }

    pub fn ambience_gain(&self) -> f32 {
        self.ambience_gain
    }

    /// How far the ambience is ducked now, in decibels.
    pub fn ambience_duck_depth(&self) -> f32 {
        self.ambience_duck.depth()
    }

    /// Where the listener and the sources are, which the next mix glides to. The application keeps the scene current, typically once a frame; see [`super::PlayerControl::set_scene`].
    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    /// How far agent speech is ducked now, in decibels.
    pub fn duck_depth(&self) -> f32 {
        self.duck.depth()
    }

    /// Play a sound cue from its start, from `direction`. When [`VOICES`] already play, it replaces the one furthest through.
    pub fn play(&mut self, earcon: Earcon, direction: Direction) {
        let voice = Some(Voice {
            earcon,
            direction,
            position: 0,
        });
        let slot = match self.voices.iter().position(Option::is_none) {
            Some(free) => free,
            None => (0..VOICES)
                .max_by_key(|&index| self.voices[index].map_or(0, |voice| voice.position))
                .expect("there are voices"),
        };
        self.voices[slot] = voice;
    }

    /// Render the echo probe, so that [`Self::play_probe`] can play it. It is synthesized only for the echo test.
    pub fn load_probe(&mut self) {
        self.bank.load_probe();
    }

    /// Play the echo probe from its start, centred, once [`Self::load_probe`] has rendered it: the echo test measures how much of it the microphone hears. See [`super::probe`].
    pub fn play_probe(&mut self) {
        self.probe = (!self.bank.probe().is_empty()).then_some(0);
    }

    /// Whether the echo probe is playing.
    pub fn is_probing(&self) -> bool {
        self.probe.is_some()
    }

    /// How many sound cues are playing.
    pub fn playing_cues(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    /// Silence playback, fading out over [`FADE`], while still consuming what arrives in real time; cues that [`Earcon::bypasses_silence`] still play. Used while the microphone records push-to-talk; see `design/live-audio.md`.
    pub fn set_silenced(&mut self, silenced: bool) {
        self.silenced = silenced;
    }

    /// Silence playback at once, without fading out, as for a mixer made while playback is already silenced.
    pub fn silence_now(&mut self) {
        self.silenced = true;
        self.faded = self.fade_length();
    }

    pub fn sample_rate(&self) -> u32 {
        self.options.sample_rate
    }

    /// Ignore audio from this participant number: a client never hears its own microphone. Set from [`tomori_protocol::ServerMessage::Welcome`].
    pub fn set_local_source(&mut self, source: Option<u32>) {
        self.local_source = source;
        if let Some(source) = source {
            self.clear_source(source);
        }
    }

    pub fn agent_volume(&self) -> f32 {
        self.agent_volume
    }

    /// Set the local agent speech gain. Negative values are treated as zero.
    pub fn set_agent_volume(&mut self, volume: f32) {
        self.agent_volume = volume.max(0.0);
    }

    pub fn is_agent_muted(&self) -> bool {
        self.agent_muted
    }

    pub fn set_agent_muted(&mut self, muted: bool) {
        self.agent_muted = muted;
    }

    /// Skip the rest of what the agent is saying here, or stop skipping it: agent speech heard in the last mix fades out
    /// over [`FADE`], as silencing fades playback, so that it does not click, and back in when the skip ends; speech not
    /// heard, as when muted, changes at once. Skipped speech is still consumed in real time, as muted speech is. See
    /// `design/speech.md`.
    pub fn set_agent_skipped(&mut self, skipped: bool) {
        self.agent_skipped = skipped;
        if !self.agent_heard {
            self.skip_faded = if skipped { self.fade_length() } else { 0 };
        }
    }

    /// The length of a fade, in samples.
    fn fade_length(&self) -> u32 {
        (FADE.as_secs_f64() * f64::from(self.options.sample_rate))
            .ceil()
            .max(1.0) as u32
    }

    pub fn statistics(&self) -> PlaybackStatistics {
        self.statistics
    }

    /// The sources currently buffered, including those still filling.
    pub fn sources(&self) -> impl Iterator<Item = u32> + '_ {
        self.sources.keys().copied()
    }

    /// Discard all buffered audio. The application owns the mixer, so it calls this when the audio it hears changes context: on [`tomori_protocol::ServerMessage::Left`], before joining a different space, and after reconnecting. Sound cues keep playing: they are this client's own, such as the click as it leaves a space.
    pub fn clear(&mut self) {
        self.sources.clear();
    }

    /// Discard one source's buffered audio, for example when a participant leaves the space. Its next frame starts a new buffer.
    pub fn clear_source(&mut self, source: u32) {
        self.sources.remove(&source);
    }

    /// Stop the agent speech played again here, as the participant asked the server to: what is buffered of it, and what
    /// was already on its way, fades out over [`FADE`] and then plays silently until it runs dry, still consumed in real
    /// time, so that it neither stops on a step nor holds back the live speech that follows. See `design/speech.md`.
    pub fn stop_replay(&mut self) {
        if let Some(source) = self.sources.get_mut(&REPLAY_SOURCE)
            && source.buffer.has_audio()
        {
            source.stopped.get_or_insert(0);
        }
    }

    /// Whether `source` is contributing audio now, rather than buffering, stalled or absent. Agent speech that is muted still counts as playing, because it is consumed in real time.
    pub fn is_source_playing(&self, source: u32) -> bool {
        self.sources
            .get(&source)
            .is_some_and(|source| source.buffer.is_playing())
    }

    /// The others whose voices are contributing audio now, by their numbers: every source but the agent's speech, live or
    /// played again, and voices only measured, that [`Self::is_source_playing`] says plays.
    pub fn voices(&self) -> impl Iterator<Item = u32> + '_ {
        self.sources
            .iter()
            .filter(|(source, playing)| {
                !is_agent(**source) && playing.heard && playing.buffer.is_playing()
            })
            .map(|(source, _)| *source)
    }

    /// Whether `source` has played or buffered audio within `within`: true through the short silences of a stream, such as the breath between spoken segments, when [`Self::is_source_playing`] is false.
    pub fn is_source_recent(&self, source: u32, within: Duration) -> bool {
        let within = (within.as_secs_f64() * f64::from(self.options.sample_rate)) as u64;
        self.sources.get(&source).is_some_and(|source| {
            source.buffer.has_audio() || source.buffer.idle_samples() < within
        })
    }

    /// The recent loudness of what [`Self::mix`] played from `source`, before its gain, so that muted agent speech still has a level, from 0 (silent or absent) to 1 (full scale), for visuals such as a speaking indicator. It follows a louder signal at once and falls over about [`LEVEL_RELEASE`] when the source goes quiet.
    pub fn source_level(&self, source: u32) -> f32 {
        self.sources.get(&source).map_or(0.0, |source| source.level)
    }

    /// Queue a received frame for playback.
    pub fn push(&mut self, frame: AudioFrame) {
        self.queue(frame, true);
    }

    /// Queue a participant's frame that is not to be played, only measured, so that what ducks under people speaking
    /// ducks under them too: it is consumed in real time as a played voice is, but never rendered, given no level, nor
    /// counted among [`Self::voices`]. Its source is played again from its next [`Self::push`]ed frame. Agent speech is
    /// never only measured, and at most [`MEASURED`] voices are: a frame from another is dropped. See
    /// `design/spectator.md`.
    pub fn measure(&mut self, frame: AudioFrame) {
        let measured = self.sources.values().filter(|source| !source.heard).count();
        let known = self
            .sources
            .get(&frame.source)
            .is_some_and(|source| !source.heard);
        if is_agent(frame.source) || (!known && measured >= MEASURED) {
            return;
        }
        self.queue(frame, false);
    }

    fn queue(&mut self, frame: AudioFrame, heard: bool) {
        if frame.gate == Gate::Off || Some(frame.source) == self.local_source {
            return;
        }
        let source = self.sources.entry(frame.source).or_insert_with(|| {
            Source::new(
                frame.sample_rate,
                self.options.sample_rate,
                self.options.jitter,
            )
        });
        if source.buffer.sample_rate() != frame.sample_rate {
            // A new speech segment can change rate; restart the source rather than play mismatched audio.
            *source = Source::new(
                frame.sample_rate,
                self.options.sample_rate,
                self.options.jitter,
            );
        }
        if !source.buffer.has_audio() {
            source.arrived = self.arrivals;
            self.arrivals += 1;
        }
        source.heard = heard;
        source.buffer.push(frame, &mut self.statistics);
    }

    /// Fill mono `output` with the next mixed samples. Sources are not panned, but their distance still changes their loudness. Never blocks: missing audio is silence.
    pub fn mix(&mut self, output: &mut [i16]) {
        self.render(output, Layout::Mono);
    }

    /// Fill `output`, interleaved left and right, with the next mixed samples, each source placed by the scene. Never blocks: missing audio is silence.
    pub fn mix_stereo(&mut self, output: &mut [i16]) {
        self.render(output, Layout::Stereo);
    }

    /// Each ear's gain for a cue from `direction`.
    fn direction(&self, direction: Direction, layout: Layout) -> [f32; 2] {
        // Without a listener, as on the console, nothing is placed, cues included.
        if layout == Layout::Mono || self.scene.mono || self.scene.listener.is_none() {
            return [1.0, 1.0];
        }
        match direction {
            Direction::Centre => [1.0, 1.0],
            Direction::Left => Placement::panned(-HAND_PAN).gain,
            Direction::Right => Placement::panned(HAND_PAN).gain,
            Direction::Agent => match (self.scene.listener, self.scene.position(AGENT_SOURCE)) {
                (Some(listener), Some(agent)) => {
                    Placement::panned(spatial::pan(&listener, agent)).gain
                }
                _ => [1.0, 1.0],
            },
        }
    }

    fn render(&mut self, output: &mut [i16], layout: Layout) {
        let channels = layout.channels();
        let frames = output.len() / channels;
        self.accumulator.clear();
        self.accumulator.resize(output.len(), 0.0);
        let rate = self.options.sample_rate;
        if self.limited != layout {
            self.limited = layout;
            self.limiter = Limiter::new(rate * channels as u32);
        }
        let agent_gain = if self.agent_muted {
            0.0
        } else {
            self.agent_volume
        };
        // A skip fades agent speech out, and its end back in, across this mix, at most as quickly as over [`FADE`].
        let fade = self.fade_length();
        let skip_from = 1.0 - self.skip_faded as f32 / fade as f32;
        let step = u32::try_from(frames).unwrap_or(u32::MAX);
        self.skip_faded = if self.agent_skipped {
            self.skip_faded.saturating_add(step).min(fade)
        } else {
            self.skip_faded.saturating_sub(step)
        };
        let skip_to = 1.0 - self.skip_faded as f32 / fade as f32;
        // People speaking in the last mix, as measured then rather than by the slower speaking indicator, duck agent speech.
        let speaking = self
            .sources
            .iter()
            .any(|(&id, source)| !is_agent(id) && source.loud);
        let (duck_from, duck_to) = self.duck.update(speaking, frames, rate);
        let release =
            (-(frames as f64) / (LEVEL_RELEASE.as_secs_f64() * f64::from(rate))).exp() as f32;
        // Agent speech is one voice, live or played again: of its sources with audio to play, the one playing, or else
        // the one whose audio came first, plays, and the other is held back until it has played its last sample, and
        // then follows it from the next sample, rather than speaking over its end. A replay stopped here holds nothing
        // back. See `design/speech.md`.
        let first = self
            .sources
            .iter()
            .filter(|(id, source)| {
                is_agent(**id) && source.stopped.is_none() && source.buffer.has_audio()
            })
            .min_by_key(|(_, source)| (!source.buffer.is_playing(), source.arrived))
            .map(|(&id, _)| id);
        let held = self
            .sources
            .iter()
            .find(|(id, source)| {
                is_agent(**id)
                    && Some(**id) != first
                    && source.stopped.is_none()
                    && source.buffer.has_audio()
                    && !source.buffer.is_playing()
            })
            .map(|(&id, _)| id);
        let pass = Pass {
            scene: &self.scene,
            rate,
            layout,
            frames,
            release,
            fade,
            step,
            agent: (
                agent_gain * skip_from * duck_from,
                agent_gain * skip_to * duck_to,
            ),
        };
        let mut ended = None;
        for (&id, source) in self.sources.iter_mut() {
            if Some(id) == held {
                continue;
            }
            let played = pass.mix(
                id,
                source,
                0,
                &mut self.scratch,
                &mut self.accumulator,
                &mut self.statistics,
            );
            if Some(id) == first && !source.buffer.has_audio() {
                ended = Some(played);
            }
        }
        if let Some(id) = held {
            let source = self.sources.get_mut(&id).expect("found above");
            pass.mix(
                id,
                source,
                ended.unwrap_or(frames),
                &mut self.scratch,
                &mut self.accumulator,
                &mut self.statistics,
            );
        }
        // Heard if agent speech played in this mix and was not silent here.
        self.agent_heard = agent_gain * skip_to > 0.0
            && self.sources.iter().any(|(&id, source)| {
                is_agent(id) && source.buffer.is_playing() && source.stopped.is_none()
            });
        let idle_limit = (IDLE_LIMIT.as_secs_f64() * f64::from(rate)) as u64;
        self.sources.retain(|_, source| {
            source.buffer.has_audio() || source.buffer.idle_samples() < idle_limit
        });
        self.bypass.clear();
        self.bypass.resize(output.len(), 0.0);
        for index in 0..VOICES {
            let Some(voice) = self.voices[index] else {
                continue;
            };
            let gains = self.direction(voice.direction, layout);
            let samples = &self.bank.samples(voice.earcon)[voice.position..];
            let target = if voice.earcon.bypasses_silence() {
                &mut self.bypass
            } else {
                &mut self.accumulator
            };
            for (frame, sample) in target.chunks_exact_mut(channels).zip(samples) {
                for (total, gain) in frame.iter_mut().zip(gains) {
                    *total += sample * gain;
                }
            }
            let position = voice.position + samples.len().min(frames);
            self.voices[index] = (position < self.bank.samples(voice.earcon).len())
                .then_some(Voice { position, ..voice });
        }
        // The ambience bus: the environment's ambience and its ambient sounds, then its level and its ducking.
        self.bus_mix.clear();
        self.bus_mix.resize(output.len(), 0.0);
        if let Some(bus) = self.bus.as_mut() {
            bus.mix(&self.scene, layout, &mut self.bus_mix, &mut self.scratch);
        }
        for slot in &mut self.ambient {
            let Some(playing) = slot.as_mut() else {
                continue;
            };
            let gains = match self.scene.listener {
                Some(listener) => {
                    spatial::place(
                        &listener,
                        playing.position,
                        spatial::Falloff::SOUND,
                        rate,
                        self.scene.mono || layout == Layout::Mono,
                    )
                    .gain
                }
                None => [1.0, 1.0],
            };
            // Played at the mixer's rate, in a straight line between its own samples.
            let step = f64::from(playing.sound.rate) / f64::from(rate);
            let samples = &playing.sound.samples;
            for frame in self.bus_mix.chunks_exact_mut(channels) {
                let at = playing.played as usize;
                if at + 1 >= samples.len() {
                    playing.played = samples.len() as f64;
                    break;
                }
                let fraction = (playing.played - at as f64) as f32;
                let sample = samples[at] + (samples[at + 1] - samples[at]) * fraction;
                for (total, gain) in frame.iter_mut().zip(gains) {
                    *total += sample * gain;
                }
                playing.played += step;
            }
            if playing.played as usize + 1 >= samples.len() {
                *slot = None;
            }
        }
        // Anyone heard speaking ducks it: a person, or agent speech not silent here.
        let speaking = self.sources.iter().any(|(&id, source)| {
            source.loud && (!is_agent(id) || (self.agent_heard && source.stopped.is_none()))
        });
        let (duck_from, duck_to) = self.ambience_duck.update(speaking, frames, rate);
        let from = self.ambience_applied * duck_from;
        let to = self.ambience_gain * duck_to;
        self.ambience_applied = self.ambience_gain;
        for (index, (frame, mixed)) in self
            .accumulator
            .chunks_exact_mut(channels)
            .zip(self.bus_mix.chunks_exact(channels))
            .enumerate()
        {
            let gain = from + (to - from) * (index + 1) as f32 / frames as f32;
            for (total, sample) in frame.iter_mut().zip(mixed) {
                *total += sample * gain;
            }
        }
        if let Some(position) = self.probe {
            let samples = &self.bank.probe()[position..];
            for (frame, sample) in self.accumulator.chunks_exact_mut(channels).zip(samples) {
                frame.iter_mut().for_each(|total| *total += sample);
            }
            let position = position + samples.len().min(frames);
            self.probe = (position < self.bank.probe().len()).then_some(position);
        }
        let length = fade;
        if self.silenced || self.faded > 0 {
            for frame in self.accumulator.chunks_exact_mut(channels) {
                self.faded = if self.silenced {
                    (self.faded + 1).min(length)
                } else {
                    self.faded.saturating_sub(1)
                };
                let gain = 1.0 - self.faded as f32 / length as f32;
                for sample in frame {
                    *sample *= gain;
                }
            }
        }
        for (total, sample) in self.accumulator.iter_mut().zip(&self.bypass) {
            *total += sample;
        }
        self.limiter.process(&self.accumulator, output);
    }
}

#[cfg(test)]
mod tests;

//! Pure supervisor reducer over engine events (ADR-015 points 3, 7, 8).
//!
//! No threads, IO or clock reads: the caller passes `now` and executes the
//! returned [`Action`]s. A capture stream cannot be restarted after `stop()`,
//! so every "reopen" is `CloseStream` followed by `OpenStream`, and the engine
//! resets the channel pipeline (the first frame carries `discontinuity`).

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{
    AudioError, Channel, DeviceEvent, DeviceInfo, DeviceKind, DeviceSelection, EngineCommand,
    EngineEvent,
};

/// Debounce applied to `DefaultChanged` bursts.
pub const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(300);

/// Reconnect delays; the last one repeats.
pub const BACKOFF: [Duration; 5] = [
    Duration::from_millis(200),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
];

/// A channel must capture this long without error before the backoff resets.
pub const STABLE_AFTER: Duration = Duration::from_secs(5);

/// Delay before reconnect attempt `attempt` (1-based).
pub fn backoff_delay(attempt: u32) -> Duration {
    BACKOFF[(attempt.max(1) as usize - 1).min(BACKOFF.len() - 1)]
}

/// Whole-engine listening state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ListeningState {
    Idle,
    Listening,
    Paused,
}

/// State of one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChannelState {
    /// The channel is turned off by the user.
    Disabled,
    /// Enabled but no stream is open (engine Idle or Paused).
    Idle,
    Starting,
    Capturing,
    Reconnecting {
        attempt: u32,
    },
    Error {
        message: String,
    },
}

/// UI-facing status of one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelStatus {
    pub enabled: bool,
    pub state: ChannelState,
    pub device: Option<DeviceInfo>,
    pub fallback: bool,
}

/// Timers the reducer asks the executor to schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimerId {
    DefaultDebounce,
    Reconnect(Channel),
    /// The channel has been Capturing for [`STABLE_AFTER`]: reset the backoff.
    Stable(Channel),
}

/// Input of the reducer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Event(EngineEvent),
    Timer(TimerId),
    /// `OpenStream` succeeded and the stream is running.
    Opened {
        channel: Channel,
        device: DeviceInfo,
    },
    /// `OpenStream` failed.
    OpenFailed {
        channel: Channel,
        error: AudioError,
    },
}

/// Side effect requested by the reducer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open (and start) a fresh stream; answer with `Opened`/`OpenFailed`.
    OpenStream {
        channel: Channel,
        selection: DeviceSelection,
    },
    /// Stop and drop the channel's stream, if any. Always safe to execute.
    CloseStream { channel: Channel },
    /// Feed `Input::Timer(timer)` at `at` (stale firings are ignored).
    ScheduleTimer { timer: TimerId, at: Instant },
    /// The observable status changed.
    EmitStatus,
}

#[derive(Debug, Clone)]
struct ChannelCtl {
    enabled: bool,
    selection: DeviceSelection,
    state: ChannelState,
    device: Option<DeviceInfo>,
    fallback: bool,
    attempts: u32,
    retry_at: Option<Instant>,
    stable_at: Option<Instant>,
}

impl Default for ChannelCtl {
    fn default() -> Self {
        Self {
            enabled: true,
            selection: DeviceSelection::Default,
            state: ChannelState::Idle,
            device: None,
            fallback: false,
            attempts: 0,
            retry_at: None,
            stable_at: None,
        }
    }
}

impl ChannelCtl {
    fn status(&self) -> ChannelStatus {
        ChannelStatus {
            enabled: self.enabled,
            state: self.state.clone(),
            device: self.device.clone(),
            fallback: self.fallback,
        }
    }

    fn effective(&self) -> DeviceSelection {
        if self.fallback {
            DeviceSelection::Default
        } else {
            self.selection.clone()
        }
    }

    fn rest_state(&self) -> ChannelState {
        if self.enabled {
            ChannelState::Idle
        } else {
            ChannelState::Disabled
        }
    }
}

fn idx(channel: Channel) -> usize {
    match channel {
        Channel::System => 0,
        Channel::Microphone => 1,
    }
}

const CHANNELS: [Channel; 2] = [Channel::System, Channel::Microphone];

fn kind_of(channel: Channel) -> DeviceKind {
    match channel {
        Channel::System => DeviceKind::Render,
        Channel::Microphone => DeviceKind::Capture,
    }
}

/// Reducer state.
#[derive(Debug, Clone)]
pub struct State {
    listening: ListeningState,
    channels: [ChannelCtl; 2],
    debounce_at: Option<Instant>,
    /// Pending default-device change per kind: [Render, Capture].
    pending_default: [bool; 2],
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn new() -> Self {
        Self {
            listening: ListeningState::Idle,
            channels: [ChannelCtl::default(), ChannelCtl::default()],
            debounce_at: None,
            pending_default: [false; 2],
        }
    }

    pub fn listening(&self) -> ListeningState {
        self.listening
    }

    pub fn channel_status(&self, channel: Channel) -> ChannelStatus {
        self.channels[idx(channel)].status()
    }

    /// Selection the user asked for (before any fallback).
    pub fn selection(&self, channel: Channel) -> &DeviceSelection {
        &self.channels[idx(channel)].selection
    }

    fn view(&self) -> (ListeningState, [ChannelStatus; 2]) {
        (
            self.listening,
            [self.channels[0].status(), self.channels[1].status()],
        )
    }

    fn is_listening(&self) -> bool {
        self.listening == ListeningState::Listening
    }

    /// Opens a channel without a previous stream.
    fn open_channel(&mut self, channel: Channel, out: &mut Vec<Action>) {
        let c = &mut self.channels[idx(channel)];
        c.retry_at = None;
        c.stable_at = None;
        c.state = ChannelState::Starting;
        c.device = None;
        out.push(Action::OpenStream {
            channel,
            selection: c.effective(),
        });
    }

    fn reopen_channel(&mut self, channel: Channel, out: &mut Vec<Action>) {
        out.push(Action::CloseStream { channel });
        self.open_channel(channel, out);
    }

    fn close_channel(&mut self, channel: Channel, out: &mut Vec<Action>) {
        let c = &mut self.channels[idx(channel)];
        c.retry_at = None;
        c.stable_at = None;
        c.attempts = 0;
        c.device = None;
        c.state = c.rest_state();
        out.push(Action::CloseStream { channel });
    }

    fn open_all(&mut self, out: &mut Vec<Action>) {
        for ch in CHANNELS {
            if self.channels[idx(ch)].enabled {
                self.open_channel(ch, out);
            }
        }
    }

    fn close_all(&mut self, out: &mut Vec<Action>) {
        for ch in CHANNELS {
            self.close_channel(ch, out);
        }
        self.debounce_at = None;
        self.pending_default = [false; 2];
    }

    fn schedule_retry(&mut self, channel: Channel, now: Instant, out: &mut Vec<Action>) {
        let c = &mut self.channels[idx(channel)];
        c.attempts += 1;
        c.stable_at = None;
        c.state = ChannelState::Reconnecting {
            attempt: c.attempts,
        };
        c.device = None;
        let at = now + backoff_delay(c.attempts);
        c.retry_at = Some(at);
        out.push(Action::ScheduleTimer {
            timer: TimerId::Reconnect(channel),
            at,
        });
    }

    fn command(&mut self, cmd: EngineCommand, out: &mut Vec<Action>) {
        match cmd {
            EngineCommand::StartListening => {
                if self.listening == ListeningState::Idle {
                    self.listening = ListeningState::Listening;
                    self.open_all(out);
                }
            }
            EngineCommand::StopListening => {
                if self.listening != ListeningState::Idle {
                    self.listening = ListeningState::Idle;
                    self.close_all(out);
                }
            }
            EngineCommand::SetPaused(true) => {
                if self.is_listening() {
                    self.listening = ListeningState::Paused;
                    self.close_all(out);
                }
            }
            EngineCommand::SetPaused(false) => {
                if self.listening == ListeningState::Paused {
                    self.listening = ListeningState::Listening;
                    self.open_all(out);
                }
            }
            EngineCommand::SetChannelEnabled { channel, enabled } => {
                if self.channels[idx(channel)].enabled == enabled {
                    return;
                }
                self.channels[idx(channel)].enabled = enabled;
                if self.is_listening() {
                    if enabled {
                        self.open_channel(channel, out);
                    } else {
                        self.close_channel(channel, out);
                    }
                } else {
                    let c = &mut self.channels[idx(channel)];
                    c.state = c.rest_state();
                }
            }
            EngineCommand::SelectDevice { channel, selection } => {
                let c = &mut self.channels[idx(channel)];
                c.selection = selection;
                c.fallback = false;
                if self.is_listening() && self.channels[idx(channel)].enabled {
                    self.reopen_channel(channel, out);
                }
            }
        }
    }

    /// A specific device is gone: fall back to the default device.
    fn device_lost(&mut self, id: &str, out: &mut Vec<Action>) {
        for ch in CHANNELS {
            let c = &mut self.channels[idx(ch)];
            if c.selection == DeviceSelection::Specific(id.to_owned()) && !c.fallback {
                c.fallback = true;
                if self.is_listening() && self.channels[idx(ch)].enabled {
                    self.reopen_channel(ch, out);
                }
            }
        }
    }

    /// A specific device is back: leave the fallback.
    fn device_back(&mut self, id: &str, kind: Option<DeviceKind>, out: &mut Vec<Action>) {
        for ch in CHANNELS {
            if kind.is_some_and(|k| k != kind_of(ch)) {
                continue;
            }
            let c = &mut self.channels[idx(ch)];
            if c.selection == DeviceSelection::Specific(id.to_owned()) && c.fallback {
                c.fallback = false;
                if self.is_listening() && self.channels[idx(ch)].enabled {
                    self.reopen_channel(ch, out);
                }
            }
        }
    }

    fn event(&mut self, event: EngineEvent, now: Instant, out: &mut Vec<Action>) {
        match event {
            EngineEvent::Command(cmd) => self.command(cmd, out),
            EngineEvent::Device(DeviceEvent::Added(info)) => {
                self.device_back(&info.id, Some(info.kind), out)
            }
            EngineEvent::Device(DeviceEvent::Removed { id }) => self.device_lost(&id, out),
            EngineEvent::Device(DeviceEvent::StateChanged { id, active }) => {
                if active {
                    self.device_back(&id, None, out)
                } else {
                    self.device_lost(&id, out)
                }
            }
            EngineEvent::Device(DeviceEvent::DefaultChanged { kind }) => {
                if self.is_listening() {
                    self.pending_default[usize::from(kind == DeviceKind::Capture)] = true;
                    let at = now + DEFAULT_DEBOUNCE;
                    self.debounce_at = Some(at);
                    out.push(Action::ScheduleTimer {
                        timer: TimerId::DefaultDebounce,
                        at,
                    });
                }
            }
            EngineEvent::StreamError { channel, error } => {
                let c = &self.channels[idx(channel)];
                let streaming = matches!(c.state, ChannelState::Starting | ChannelState::Capturing);
                if self.is_listening() && c.enabled && streaming {
                    let _ = error;
                    out.push(Action::CloseStream { channel });
                    self.schedule_retry(channel, now, out);
                }
            }
        }
    }

    fn timer(&mut self, timer: TimerId, now: Instant, out: &mut Vec<Action>) {
        match timer {
            TimerId::DefaultDebounce => {
                if !self.debounce_at.is_some_and(|d| now >= d) {
                    return;
                }
                self.debounce_at = None;
                let pending = std::mem::take(&mut self.pending_default);
                if !self.is_listening() {
                    return;
                }
                for ch in CHANNELS {
                    let c = &self.channels[idx(ch)];
                    let kind_idx = usize::from(kind_of(ch) == DeviceKind::Capture);
                    let uses_default = c.selection == DeviceSelection::Default || c.fallback;
                    if pending[kind_idx] && uses_default && c.enabled {
                        self.reopen_channel(ch, out);
                    }
                }
            }
            TimerId::Stable(ch) => {
                let c = &mut self.channels[idx(ch)];
                if c.state == ChannelState::Capturing && c.stable_at.is_some_and(|t| now >= t) {
                    c.stable_at = None;
                    c.attempts = 0;
                }
            }
            TimerId::Reconnect(ch) => {
                let c = &self.channels[idx(ch)];
                let due = c.retry_at.is_some_and(|t| now >= t);
                if self.is_listening()
                    && c.enabled
                    && matches!(c.state, ChannelState::Reconnecting { .. })
                    && due
                {
                    self.open_channel(ch, out);
                }
            }
        }
    }
}

/// Advances the state machine. Pure: all effects are returned as actions.
pub fn step(state: &mut State, input: Input, now: Instant) -> Vec<Action> {
    let before = state.view();
    let mut out = Vec::new();
    match input {
        Input::Event(e) => state.event(e, now, &mut out),
        Input::Timer(t) => state.timer(t, now, &mut out),
        Input::Opened { channel, device } => {
            let c = &mut state.channels[idx(channel)];
            if c.state == ChannelState::Starting {
                c.state = ChannelState::Capturing;
                c.device = Some(device);
                let at = now + STABLE_AFTER;
                c.stable_at = Some(at);
                out.push(Action::ScheduleTimer {
                    timer: TimerId::Stable(channel),
                    at,
                });
            }
        }
        Input::OpenFailed { channel, error } => {
            if state.channels[idx(channel)].state == ChannelState::Starting {
                if let AudioError::UnsupportedFormat(m) = &error {
                    let c = &mut state.channels[idx(channel)];
                    c.state = ChannelState::Error { message: m.clone() };
                } else {
                    let c = &mut state.channels[idx(channel)];
                    if c.selection != DeviceSelection::Default {
                        c.fallback = true;
                    }
                    state.schedule_retry(channel, now, &mut out);
                }
            }
        }
    }
    if state.view() != before {
        out.push(Action::EmitStatus);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(c: EngineCommand) -> Input {
        Input::Event(EngineEvent::Command(c))
    }

    fn dev(id: &str, kind: DeviceKind) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            name: id.into(),
            kind,
            is_default: false,
        }
    }

    fn opens(actions: &[Action]) -> Vec<(Channel, DeviceSelection)> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::OpenStream { channel, selection } => Some((*channel, selection.clone())),
                _ => None,
            })
            .collect()
    }

    fn closes(actions: &[Action]) -> Vec<Channel> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::CloseStream { channel } => Some(*channel),
                _ => None,
            })
            .collect()
    }

    fn timer_at(actions: &[Action], t: TimerId) -> Option<Instant> {
        actions.iter().find_map(|a| match a {
            Action::ScheduleTimer { timer, at } if *timer == t => Some(*at),
            _ => None,
        })
    }

    /// Starts listening and completes both opens.
    fn listening(now: Instant) -> State {
        let mut s = State::new();
        step(&mut s, cmd(EngineCommand::StartListening), now);
        for (ch, k) in [
            (Channel::System, DeviceKind::Render),
            (Channel::Microphone, DeviceKind::Capture),
        ] {
            step(
                &mut s,
                Input::Opened {
                    channel: ch,
                    device: dev("d", k),
                },
                now,
            );
        }
        s
    }

    #[test]
    fn idle_opens_nothing_and_ignores_pause() {
        let now = Instant::now();
        let mut s = State::new();
        assert!(step(&mut s, cmd(EngineCommand::SetPaused(true)), now).is_empty());
        assert!(step(&mut s, cmd(EngineCommand::SetPaused(false)), now).is_empty());
        assert!(step(&mut s, cmd(EngineCommand::StopListening), now).is_empty());
        assert_eq!(s.listening(), ListeningState::Idle);
        assert_eq!(s.channel_status(Channel::System).state, ChannelState::Idle);
    }

    #[test]
    fn start_opens_both_enabled_channels_with_default() {
        let now = Instant::now();
        let mut s = State::new();
        let a = step(&mut s, cmd(EngineCommand::StartListening), now);
        assert_eq!(
            opens(&a),
            vec![
                (Channel::System, DeviceSelection::Default),
                (Channel::Microphone, DeviceSelection::Default)
            ]
        );
        assert!(a.contains(&Action::EmitStatus));
        assert_eq!(
            s.channel_status(Channel::System).state,
            ChannelState::Starting
        );
        // Second start ignored.
        assert!(step(&mut s, cmd(EngineCommand::StartListening), now).is_empty());
    }

    #[test]
    fn disabled_channel_is_not_opened() {
        let now = Instant::now();
        let mut s = State::new();
        step(
            &mut s,
            cmd(EngineCommand::SetChannelEnabled {
                channel: Channel::Microphone,
                enabled: false,
            }),
            now,
        );
        let a = step(&mut s, cmd(EngineCommand::StartListening), now);
        assert_eq!(opens(&a).len(), 1);
        assert_eq!(
            s.channel_status(Channel::Microphone).state,
            ChannelState::Disabled
        );
        // Enabling while listening opens it.
        let a = step(
            &mut s,
            cmd(EngineCommand::SetChannelEnabled {
                channel: Channel::Microphone,
                enabled: true,
            }),
            now,
        );
        assert_eq!(
            opens(&a),
            vec![(Channel::Microphone, DeviceSelection::Default)]
        );
    }

    #[test]
    fn pause_closes_streams_and_resume_reopens() {
        let now = Instant::now();
        let mut s = listening(now);
        let a = step(&mut s, cmd(EngineCommand::SetPaused(true)), now);
        assert_eq!(closes(&a), vec![Channel::System, Channel::Microphone]);
        assert!(opens(&a).is_empty());
        assert_eq!(s.listening(), ListeningState::Paused);
        assert_eq!(s.channel_status(Channel::System).state, ChannelState::Idle);
        let a = step(&mut s, cmd(EngineCommand::SetPaused(false)), now);
        assert_eq!(opens(&a).len(), 2);
        assert_eq!(s.listening(), ListeningState::Listening);
    }

    #[test]
    fn stop_from_paused_goes_idle() {
        let now = Instant::now();
        let mut s = listening(now);
        step(&mut s, cmd(EngineCommand::SetPaused(true)), now);
        step(&mut s, cmd(EngineCommand::StopListening), now);
        assert_eq!(s.listening(), ListeningState::Idle);
        // Resume from Idle is ignored.
        assert!(step(&mut s, cmd(EngineCommand::SetPaused(false)), now).is_empty());
    }

    #[test]
    fn stop_from_listening_closes_all() {
        let now = Instant::now();
        let mut s = listening(now);
        let a = step(&mut s, cmd(EngineCommand::StopListening), now);
        assert_eq!(closes(&a).len(), 2);
        assert_eq!(s.listening(), ListeningState::Idle);
    }

    #[test]
    fn default_changed_is_debounced_and_coalesced() {
        let t0 = Instant::now();
        let mut s = listening(t0);
        let ev = Input::Event(EngineEvent::Device(DeviceEvent::DefaultChanged {
            kind: DeviceKind::Render,
        }));
        let a1 = step(&mut s, ev.clone(), t0);
        let d1 = timer_at(&a1, TimerId::DefaultDebounce).unwrap();
        assert_eq!(d1, t0 + DEFAULT_DEBOUNCE);
        assert!(opens(&a1).is_empty());
        let t1 = t0 + Duration::from_millis(200);
        let a2 = step(&mut s, ev, t1);
        let d2 = timer_at(&a2, TimerId::DefaultDebounce).unwrap();
        assert_eq!(d2, t1 + DEFAULT_DEBOUNCE);
        // First (stale) timer: ignored.
        assert!(step(&mut s, Input::Timer(TimerId::DefaultDebounce), d1).is_empty());
        // Final timer: only the System channel (Render) reopens, once.
        let a3 = step(&mut s, Input::Timer(TimerId::DefaultDebounce), d2);
        assert_eq!(closes(&a3), vec![Channel::System]);
        assert_eq!(
            opens(&a3),
            vec![(Channel::System, DeviceSelection::Default)]
        );
        // Firing again does nothing.
        assert!(step(&mut s, Input::Timer(TimerId::DefaultDebounce), d2).is_empty());
    }

    #[test]
    fn default_changed_skips_specific_selection_and_idle() {
        let t0 = Instant::now();
        let mut s = listening(t0);
        step(
            &mut s,
            cmd(EngineCommand::SelectDevice {
                channel: Channel::Microphone,
                selection: DeviceSelection::Specific("m".into()),
            }),
            t0,
        );
        step(
            &mut s,
            Input::Opened {
                channel: Channel::Microphone,
                device: dev("m", DeviceKind::Capture),
            },
            t0,
        );
        let a = step(
            &mut s,
            Input::Event(EngineEvent::Device(DeviceEvent::DefaultChanged {
                kind: DeviceKind::Capture,
            })),
            t0,
        );
        let at = timer_at(&a, TimerId::DefaultDebounce).unwrap();
        assert!(opens(&step(&mut s, Input::Timer(TimerId::DefaultDebounce), at)).is_empty());

        let mut idle = State::new();
        let a = step(
            &mut idle,
            Input::Event(EngineEvent::Device(DeviceEvent::DefaultChanged {
                kind: DeviceKind::Render,
            })),
            t0,
        );
        assert!(a.is_empty());
    }

    #[test]
    fn specific_removed_falls_back_and_returns_when_added() {
        let t0 = Instant::now();
        let mut s = listening(t0);
        let sel = DeviceSelection::Specific("mic2".into());
        step(
            &mut s,
            cmd(EngineCommand::SelectDevice {
                channel: Channel::Microphone,
                selection: sel.clone(),
            }),
            t0,
        );
        step(
            &mut s,
            Input::Opened {
                channel: Channel::Microphone,
                device: dev("mic2", DeviceKind::Capture),
            },
            t0,
        );
        let a = step(
            &mut s,
            Input::Event(EngineEvent::Device(DeviceEvent::Removed {
                id: "mic2".into(),
            })),
            t0,
        );
        assert_eq!(closes(&a), vec![Channel::Microphone]);
        assert_eq!(
            opens(&a),
            vec![(Channel::Microphone, DeviceSelection::Default)]
        );
        assert!(s.channel_status(Channel::Microphone).fallback);
        assert_eq!(*s.selection(Channel::Microphone), sel);
        step(
            &mut s,
            Input::Opened {
                channel: Channel::Microphone,
                device: dev("def", DeviceKind::Capture),
            },
            t0,
        );
        let a = step(
            &mut s,
            Input::Event(EngineEvent::Device(DeviceEvent::Added(dev(
                "mic2",
                DeviceKind::Capture,
            )))),
            t0,
        );
        assert_eq!(opens(&a), vec![(Channel::Microphone, sel)]);
        assert!(!s.channel_status(Channel::Microphone).fallback);
    }

    #[test]
    fn state_changed_inactive_falls_back_and_active_returns() {
        let t0 = Instant::now();
        let mut s = listening(t0);
        step(
            &mut s,
            cmd(EngineCommand::SelectDevice {
                channel: Channel::System,
                selection: DeviceSelection::Specific("spk".into()),
            }),
            t0,
        );
        let a = step(
            &mut s,
            Input::Event(EngineEvent::Device(DeviceEvent::StateChanged {
                id: "spk".into(),
                active: false,
            })),
            t0,
        );
        assert_eq!(opens(&a), vec![(Channel::System, DeviceSelection::Default)]);
        let a = step(
            &mut s,
            Input::Event(EngineEvent::Device(DeviceEvent::StateChanged {
                id: "spk".into(),
                active: true,
            })),
            t0,
        );
        assert_eq!(
            opens(&a),
            vec![(Channel::System, DeviceSelection::Specific("spk".into()))]
        );
    }

    #[test]
    fn backoff_sequence_is_exact_and_open_alone_does_not_reset() {
        let mut now = Instant::now();
        let mut s = listening(now);
        let err = Input::Event(EngineEvent::StreamError {
            channel: Channel::System,
            error: AudioError::Backend("x".into()),
        });
        let fail = Input::OpenFailed {
            channel: Channel::System,
            error: AudioError::DeviceUnavailable("busy".into()),
        };
        let fire = Input::Timer(TimerId::Reconnect(Channel::System));
        let expected = [200u64, 500, 1000, 2000, 5000, 5000, 5000];
        let mut a = step(&mut s, err.clone(), now);
        for (i, ms) in expected.iter().enumerate() {
            let at = timer_at(&a, TimerId::Reconnect(Channel::System)).unwrap();
            assert_eq!(at - now, Duration::from_millis(*ms), "attempt {}", i + 1);
            assert_eq!(
                s.channel_status(Channel::System).state,
                ChannelState::Reconnecting {
                    attempt: i as u32 + 1
                }
            );
            // Early firing is ignored.
            assert!(step(&mut s, fire.clone(), now).is_empty());
            now = at;
            let o = step(&mut s, fire.clone(), now);
            assert_eq!(opens(&o), vec![(Channel::System, DeviceSelection::Default)]);
            a = step(&mut s, fail.clone(), now);
        }
        // A successful open alone does not reset the counter.
        step(&mut s, fire.clone(), now + Duration::from_secs(5));
        now += Duration::from_secs(5);
        step(
            &mut s,
            Input::Opened {
                channel: Channel::System,
                device: dev("d", DeviceKind::Render),
            },
            now,
        );
        let a = step(&mut s, err, now);
        assert_eq!(
            timer_at(&a, TimerId::Reconnect(Channel::System)).unwrap() - now,
            Duration::from_millis(5000)
        );
    }

    #[test]
    fn backoff_escalates_when_streams_die_quickly_and_resets_when_stable() {
        let mut now = Instant::now();
        let mut s = listening(now);
        let err = Input::Event(EngineEvent::StreamError {
            channel: Channel::System,
            error: AudioError::Backend("x".into()),
        });
        let fire = Input::Timer(TimerId::Reconnect(Channel::System));
        let stable = Input::Timer(TimerId::Stable(Channel::System));
        let opened = Input::Opened {
            channel: Channel::System,
            device: dev("d", DeviceKind::Render),
        };
        let mut delays = Vec::new();
        for _ in 0..4 {
            now += Duration::from_secs(1);
            let a = step(&mut s, err.clone(), now);
            let at = timer_at(&a, TimerId::Reconnect(Channel::System)).unwrap();
            delays.push((at - now).as_millis() as u64);
            now = at;
            step(&mut s, fire.clone(), now);
            let a = step(&mut s, opened.clone(), now);
            let st = timer_at(&a, TimerId::Stable(Channel::System)).unwrap();
            assert_eq!(st - now, STABLE_AFTER);
            // Stable timer firing too early is ignored.
            step(&mut s, stable.clone(), now + Duration::from_secs(1));
        }
        assert_eq!(delays, vec![200, 500, 1000, 2000]);
        // Stays up for 5 s: counter resets.
        now += STABLE_AFTER;
        step(&mut s, stable, now);
        let a = step(&mut s, err, now);
        assert_eq!(
            timer_at(&a, TimerId::Reconnect(Channel::System)).unwrap() - now,
            Duration::from_millis(200)
        );
    }

    #[test]
    fn backoff_delay_values() {
        let v: Vec<u64> = (1..=8)
            .map(|n| backoff_delay(n).as_millis() as u64)
            .collect();
        assert_eq!(v, vec![200, 500, 1000, 2000, 5000, 5000, 5000, 5000]);
    }

    #[test]
    fn stream_error_in_paused_is_ignored() {
        let t0 = Instant::now();
        let mut s = listening(t0);
        step(&mut s, cmd(EngineCommand::SetPaused(true)), t0);
        let a = step(
            &mut s,
            Input::Event(EngineEvent::StreamError {
                channel: Channel::System,
                error: AudioError::Backend("x".into()),
            }),
            t0,
        );
        assert!(a.is_empty());
    }

    #[test]
    fn unsupported_format_goes_to_error_without_retry() {
        let t0 = Instant::now();
        let mut s = State::new();
        step(&mut s, cmd(EngineCommand::StartListening), t0);
        let a = step(
            &mut s,
            Input::OpenFailed {
                channel: Channel::System,
                error: AudioError::UnsupportedFormat("8ch".into()),
            },
            t0,
        );
        assert!(timer_at(&a, TimerId::Reconnect(Channel::System)).is_none());
        assert!(matches!(
            s.channel_status(Channel::System).state,
            ChannelState::Error { .. }
        ));
    }

    #[test]
    fn failed_open_of_specific_device_falls_back() {
        let t0 = Instant::now();
        let mut s = State::new();
        step(
            &mut s,
            cmd(EngineCommand::SelectDevice {
                channel: Channel::System,
                selection: DeviceSelection::Specific("gone".into()),
            }),
            t0,
        );
        step(&mut s, cmd(EngineCommand::StartListening), t0);
        let a = step(
            &mut s,
            Input::OpenFailed {
                channel: Channel::System,
                error: AudioError::DeviceNotFound("gone".into()),
            },
            t0,
        );
        let at = timer_at(&a, TimerId::Reconnect(Channel::System)).unwrap();
        assert!(s.channel_status(Channel::System).fallback);
        let a = step(
            &mut s,
            Input::Timer(TimerId::Reconnect(Channel::System)),
            at,
        );
        assert_eq!(opens(&a), vec![(Channel::System, DeviceSelection::Default)]);
    }
}

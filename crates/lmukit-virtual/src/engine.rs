use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};

use anyhow::{Result, ensure};

use crate::{VirtualAxis, VirtualCapabilities, VirtualInputBackend};

const ENCODER_PULSE_DURATION: Duration = Duration::from_millis(32);
const ENCODER_PULSE_GAP: Duration = Duration::from_millis(8);
const MINIMUM_BUTTON_PRESS_DURATION: Duration = Duration::from_millis(32);
const MAX_QUEUED_ENCODER_PULSES: usize = 128;

/// Stable semantic action shared by every virtual profile and wheel.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LogicalAction(String);

impl LogicalAction {
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        ensure!(!value.trim().is_empty(), "logical action must not be empty");
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Opaque physical button identity supplied by a platform input adapter.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PhysicalButton {
    device_id: String,
    button_id: u32,
}

impl PhysicalButton {
    pub fn new(device_id: impl Into<String>, button_id: u32) -> Result<Self> {
        let device_id = device_id.into();
        ensure!(
            !device_id.trim().is_empty(),
            "physical device ID must not be empty"
        );
        ensure!(
            button_id > 0,
            "physical button ID must be greater than zero"
        );
        Ok(Self {
            device_id,
            button_id,
        })
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn button_id(&self) -> u32 {
        self.button_id
    }
}

/// Global logical-action to virtual-button assignment.
///
/// Both logical actions and virtual buttons are unique. Profiles reference the
/// actions and therefore cannot reinterpret the stable virtual layout.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VirtualLayout {
    outputs: BTreeMap<LogicalAction, u32>,
}

impl VirtualLayout {
    pub fn new(entries: impl IntoIterator<Item = (LogicalAction, u32)>) -> Result<Self> {
        let mut outputs = BTreeMap::new();
        let mut assigned_buttons = BTreeSet::new();
        for (action, button_id) in entries {
            ensure!(button_id > 0, "virtual button ID must be greater than zero");
            ensure!(
                !outputs.contains_key(&action),
                "logical action '{}' is assigned more than once",
                action.as_str()
            );
            ensure!(
                assigned_buttons.insert(button_id),
                "virtual button {button_id} is assigned more than once"
            );
            outputs.insert(action, button_id);
        }
        Ok(Self { outputs })
    }

    pub fn button_for(&self, action: &LogicalAction) -> Option<u32> {
        self.outputs.get(action).copied()
    }

    fn validate_capabilities(&self, capabilities: &VirtualCapabilities) -> Result<()> {
        if let Some(button_id) = self
            .outputs
            .values()
            .find(|button_id| **button_id > capabilities.button_count)
        {
            anyhow::bail!(
                "virtual layout button {button_id} exceeds the device's {} buttons",
                capabilities.button_count
            );
        }
        Ok(())
    }
}

/// One physical trigger plus optional hold modifiers owned by a profile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProfileBinding {
    trigger: PhysicalButton,
    modifiers: BTreeSet<PhysicalButton>,
    action: LogicalAction,
    hold: Option<HoldAction>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct HoldAction {
    action: LogicalAction,
    duration: Duration,
    hold_only: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncoderMode {
    name: String,
    clockwise_action: LogicalAction,
    counterclockwise_action: LogicalAction,
}

impl EncoderMode {
    pub fn new(
        name: impl Into<String>,
        clockwise_action: LogicalAction,
        counterclockwise_action: LogicalAction,
    ) -> Result<Self> {
        let name = name.into();
        ensure!(
            !name.trim().is_empty(),
            "encoder mode name must not be empty"
        );
        Ok(Self {
            name,
            clockwise_action,
            counterclockwise_action,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncoderGroup {
    name: String,
    clockwise: PhysicalButton,
    counterclockwise: PhysicalButton,
    cycle: Option<PhysicalButton>,
    modes: Vec<EncoderMode>,
}

impl EncoderGroup {
    pub fn new(
        name: impl Into<String>,
        clockwise: PhysicalButton,
        counterclockwise: PhysicalButton,
        cycle: Option<PhysicalButton>,
        modes: Vec<EncoderMode>,
    ) -> Result<Self> {
        let name = name.into();
        ensure!(!name.trim().is_empty(), "encoder name must not be empty");
        ensure!(!modes.is_empty(), "encoder must have at least one mode");
        ensure!(
            clockwise != counterclockwise,
            "encoder directions must differ"
        );
        if let Some(cycle) = &cycle {
            ensure!(
                &clockwise != cycle && &counterclockwise != cycle,
                "encoder directions and mode control must use different physical buttons"
            );
        }
        ensure!(
            modes.len() == 1 || cycle.is_some(),
            "an encoder with multiple modes requires a mode control"
        );
        let mut mode_names = BTreeSet::new();
        for mode in &modes {
            ensure!(
                mode_names.insert(mode.name.to_lowercase()),
                "encoder mode names must be unique"
            );
        }
        Ok(Self {
            name,
            clockwise,
            counterclockwise,
            cycle,
            modes,
        })
    }
}

impl ProfileBinding {
    pub fn new(
        trigger: PhysicalButton,
        modifiers: impl IntoIterator<Item = PhysicalButton>,
        action: LogicalAction,
    ) -> Result<Self> {
        let modifiers = modifiers.into_iter().collect::<BTreeSet<_>>();
        ensure!(
            !modifiers.contains(&trigger),
            "a physical button cannot modify itself"
        );
        Ok(Self {
            trigger,
            modifiers,
            action,
            hold: None,
        })
    }

    pub fn with_hold_action(mut self, action: LogicalAction, duration: Duration) -> Result<Self> {
        ensure!(!duration.is_zero(), "button hold duration must be positive");
        ensure!(
            action != self.action,
            "press and hold actions must be different"
        );
        self.hold = Some(HoldAction {
            action,
            duration,
            hold_only: false,
        });
        Ok(self)
    }

    /// Ignores a short tap and activates this binding only after the threshold.
    pub fn with_hold_only(mut self, duration: Duration) -> Result<Self> {
        ensure!(!duration.is_zero(), "button hold duration must be positive");
        self.hold = Some(HoldAction {
            action: self.action.clone(),
            duration,
            hold_only: true,
        });
        Ok(self)
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct BindingInput {
    trigger: PhysicalButton,
    modifiers: BTreeSet<PhysicalButton>,
}

/// Physical chord to logical-action mapping owned by one profile.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProfileMapping {
    actions: BTreeMap<BindingInput, BTreeSet<LogicalAction>>,
    holds: BTreeMap<BindingInput, HoldAction>,
    encoder_groups: BTreeMap<String, EncoderGroup>,
}

impl ProfileMapping {
    /// Hardware IDs required by ordinary button and encoder mappings.
    ///
    /// Routing uses this set to keep DirectInput discovery dormant while the
    /// active profile's devices are already present.
    pub fn device_ids(&self) -> BTreeSet<String> {
        let mut devices = BTreeSet::new();
        for input in self.actions.keys().chain(self.holds.keys()) {
            devices.insert(input.trigger.device_id.clone());
            devices.extend(
                input
                    .modifiers
                    .iter()
                    .map(|modifier| modifier.device_id.clone()),
            );
        }
        for encoder in self.encoder_groups.values() {
            devices.insert(encoder.clockwise.device_id.clone());
            devices.insert(encoder.counterclockwise.device_id.clone());
            if let Some(cycle) = &encoder.cycle {
                devices.insert(cycle.device_id.clone());
            }
        }
        devices
    }

    pub fn new(entries: impl IntoIterator<Item = (PhysicalButton, LogicalAction)>) -> Result<Self> {
        Self::from_bindings(
            entries
                .into_iter()
                .map(|(trigger, action)| ProfileBinding::new(trigger, [], action))
                .collect::<Result<Vec<_>>>()?,
        )
    }

    pub fn from_bindings(entries: impl IntoIterator<Item = ProfileBinding>) -> Result<Self> {
        let mut actions = BTreeMap::new();
        let mut holds = BTreeMap::new();
        for binding in entries {
            let input = BindingInput {
                trigger: binding.trigger,
                modifiers: binding.modifiers,
            };
            ensure!(
                actions
                    .entry(input.clone())
                    .or_insert_with(BTreeSet::new)
                    .insert(binding.action),
                "a physical chord cannot target the same action more than once"
            );
            if let Some(hold) = binding.hold {
                ensure!(
                    holds.insert(input, hold).is_none(),
                    "a physical chord cannot define more than one hold action"
                );
            }
        }
        for input in holds.keys() {
            ensure!(
                actions.get(input).is_some_and(|actions| actions.len() == 1),
                "a hold-enabled physical chord must target exactly one press action"
            );
        }
        Ok(Self {
            actions,
            holds,
            encoder_groups: BTreeMap::new(),
        })
    }

    pub fn with_encoder_groups(
        mut self,
        groups: impl IntoIterator<Item = EncoderGroup>,
    ) -> Result<Self> {
        let mut encoder_inputs = BTreeSet::new();
        for group in groups {
            let key = group.name.to_lowercase();
            ensure!(
                !self.encoder_groups.contains_key(&key),
                "encoder names must be unique"
            );
            for source in [&group.clockwise, &group.counterclockwise]
                .into_iter()
                .chain(group.cycle.iter())
            {
                ensure!(
                    !self.actions.keys().any(|input| {
                        &input.trigger == source || input.modifiers.contains(source)
                    }),
                    "encoder controls cannot also be regular profile controls"
                );
                ensure!(
                    encoder_inputs.insert(source.clone()),
                    "encoder controls cannot be shared between encoders"
                );
            }
            self.encoder_groups.insert(key, group);
        }
        Ok(self)
    }

    fn references(&self, source: &PhysicalButton) -> bool {
        self.actions
            .keys()
            .any(|input| &input.trigger == source || input.modifiers.contains(source))
            || self.encoder_groups.values().any(|group| {
                &group.clockwise == source
                    || &group.counterclockwise == source
                    || group.cycle.as_ref() == Some(source)
            })
    }

    fn active_bindings(
        &self,
        pressed: &BTreeSet<PhysicalButton>,
    ) -> BTreeMap<BindingInput, BTreeSet<LogicalAction>> {
        let mut selected = BTreeMap::<PhysicalButton, BindingInput>::new();
        for input in self.actions.keys() {
            if !pressed.contains(&input.trigger)
                || !input
                    .modifiers
                    .iter()
                    .all(|modifier| pressed.contains(modifier))
            {
                continue;
            }
            let replace = selected.get(&input.trigger).is_none_or(|current| {
                input.modifiers.len() > current.modifiers.len()
                    || (input.modifiers.len() == current.modifiers.len() && input > current)
            });
            if replace {
                selected.insert(input.trigger.clone(), input.clone());
            }
        }
        selected
            .into_values()
            .map(|input| {
                let actions = self
                    .actions
                    .get(&input)
                    .expect("selected input belongs to this profile")
                    .clone();
                (input, actions)
            })
            .collect()
    }

    fn active_modifier_count(
        &self,
        source: &PhysicalButton,
        pressed: &BTreeSet<PhysicalButton>,
    ) -> Option<usize> {
        self.actions
            .keys()
            .filter(|input| {
                &input.trigger == source
                    && pressed.contains(&input.trigger)
                    && input
                        .modifiers
                        .iter()
                        .all(|modifier| pressed.contains(modifier))
            })
            .map(|input| input.modifiers.len())
            .max()
    }

    fn encoder_action_for(
        &self,
        source: &PhysicalButton,
        encoder_modes: &BTreeMap<String, usize>,
    ) -> Option<LogicalAction> {
        self.encoder_groups.iter().find_map(|(key, group)| {
            let mode_index = encoder_modes.get(key).copied().unwrap_or(0);
            let mode = &group.modes[mode_index % group.modes.len()];
            if &group.clockwise == source {
                Some(mode.clockwise_action.clone())
            } else if &group.counterclockwise == source {
                Some(mode.counterclockwise_action.clone())
            } else {
                None
            }
        })
    }

    fn validate_layout(&self, layout: &VirtualLayout) -> Result<()> {
        for actions in self.actions.values() {
            for action in actions {
                ensure!(
                    layout.button_for(action).is_some(),
                    "profile action '{}' is missing from the virtual layout",
                    action.as_str()
                );
            }
        }
        for hold in self.holds.values() {
            ensure!(
                layout.button_for(&hold.action).is_some(),
                "profile hold action '{}' is missing from the virtual layout",
                hold.action.as_str()
            );
        }
        for mode in self
            .encoder_groups
            .values()
            .flat_map(|group| group.modes.iter())
        {
            for action in [&mode.clockwise_action, &mode.counterclockwise_action] {
                ensure!(
                    layout.button_for(action).is_some(),
                    "encoder action '{}' is missing from the virtual layout",
                    action.as_str()
                );
            }
        }
        Ok(())
    }
}

/// Button-only physical-to-virtual mapping engine.
///
/// Active physical sources own their virtual outputs. Several sources may hold
/// one output simultaneously; the output is released only after its last owner
/// releases it. Profile changes release every output before accepting new
/// input, preventing held controls from leaking across profiles.
pub struct MappingEngine<B: VirtualInputBackend> {
    backend: B,
    layout: VirtualLayout,
    profile: ProfileMapping,
    pressed_sources: BTreeSet<PhysicalButton>,
    competing_modifier_counts: BTreeMap<PhysicalButton, usize>,
    active_bindings: BTreeMap<BindingInput, BTreeSet<u32>>,
    active_holds: BTreeMap<BindingInput, ActiveHold>,
    output_owners: BTreeMap<u32, BTreeSet<BindingInput>>,
    regular_output_pressed_at: BTreeMap<u32, Instant>,
    pending_regular_releases: BTreeMap<u32, Instant>,
    encoder_modes: BTreeMap<String, usize>,
    queued_encoder_pulses: VecDeque<u32>,
    active_encoder_pulse: Option<(u32, Instant)>,
    next_encoder_pulse_at: Option<Instant>,
    connected: bool,
}

#[derive(Clone, Copy, Debug)]
struct ActiveHold {
    started_at: Instant,
    fired: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ButtonResolution {
    pub mapped: bool,
    pub profile_modifier_count: Option<usize>,
}

impl<B: VirtualInputBackend> MappingEngine<B> {
    pub fn connect(mut backend: B, layout: VirtualLayout, profile: ProfileMapping) -> Result<Self> {
        profile.validate_layout(&layout)?;
        backend.connect()?;
        let mut initialise = || -> Result<()> {
            let capabilities = backend.capabilities()?;
            layout.validate_capabilities(&capabilities)?;
            backend.release_all()?;
            Ok(())
        };
        if let Err(error) = initialise() {
            let _ = backend.disconnect();
            return Err(error);
        }

        Ok(Self {
            backend,
            layout,
            profile,
            pressed_sources: BTreeSet::new(),
            competing_modifier_counts: BTreeMap::new(),
            active_bindings: BTreeMap::new(),
            active_holds: BTreeMap::new(),
            output_owners: BTreeMap::new(),
            regular_output_pressed_at: BTreeMap::new(),
            pending_regular_releases: BTreeMap::new(),
            encoder_modes: BTreeMap::new(),
            queued_encoder_pulses: VecDeque::new(),
            active_encoder_pulse: None,
            next_encoder_pulse_at: None,
            connected: true,
        })
    }

    pub fn capabilities(&self) -> Result<VirtualCapabilities> {
        self.backend.capabilities()
    }

    pub fn set_axis_normalized(&mut self, axis: VirtualAxis, value: f64) -> Result<i32> {
        ensure!(self.connected, "mapping engine is disconnected");
        let range = self
            .backend
            .capabilities()?
            .axes
            .get(&axis)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("virtual axis {axis:?} is not configured"))?;
        let value = range.value_for(value);
        self.backend.set_axis(axis, value)?;
        Ok(value)
    }

    /// Returns true when the physical event belongs to the active profile.
    pub fn handle_button(&mut self, source: &PhysicalButton, pressed: bool) -> Result<bool> {
        self.handle_button_at_with_competing(source, pressed, None, Instant::now())
            .map(|resolution| resolution.mapped)
    }

    /// Routes a button while accounting for an action handled outside vJoy.
    ///
    /// A competing action with more modifiers suppresses a less-specific vJoy
    /// binding for the same trigger. Equal-specificity actions may run together.
    pub fn handle_button_with_competing_modifier_count(
        &mut self,
        source: &PhysicalButton,
        pressed: bool,
        competing_modifier_count: Option<usize>,
    ) -> Result<ButtonResolution> {
        self.handle_button_at_with_competing(
            source,
            pressed,
            competing_modifier_count,
            Instant::now(),
        )
    }

    #[cfg(test)]
    fn handle_button_at(
        &mut self,
        source: &PhysicalButton,
        pressed: bool,
        now: Instant,
    ) -> Result<ButtonResolution> {
        self.handle_button_at_with_competing(source, pressed, None, now)
    }

    fn handle_button_at_with_competing(
        &mut self,
        source: &PhysicalButton,
        pressed: bool,
        competing_modifier_count: Option<usize>,
        now: Instant,
    ) -> Result<ButtonResolution> {
        ensure!(self.connected, "mapping engine is disconnected");
        if self.advance_holds(now) {
            self.reconcile(now, None)?;
        }
        self.advance_encoder_pulses(now)?;
        self.advance_regular_releases(now)?;
        let mapped = self.profile.references(source);
        let short_press_actions = if pressed {
            Vec::new()
        } else {
            self.active_holds
                .iter()
                .filter(|(input, state)| {
                    &input.trigger == source
                        && !state.fired
                        && !self
                            .profile
                            .holds
                            .get(input)
                            .is_some_and(|hold| hold.hold_only)
                })
                .flat_map(|(input, _)| {
                    self.profile
                        .actions
                        .get(input)
                        .into_iter()
                        .flatten()
                        .cloned()
                })
                .collect::<Vec<_>>()
        };
        let changed = if pressed {
            if let Some(count) = competing_modifier_count {
                self.competing_modifier_counts.insert(source.clone(), count);
            } else {
                self.competing_modifier_counts.remove(source);
            }
            self.pressed_sources.insert(source.clone())
        } else {
            self.competing_modifier_counts.remove(source);
            self.pressed_sources.remove(source)
        };
        if changed && pressed {
            for (key, group) in &self.profile.encoder_groups {
                if group.cycle.as_ref() == Some(source) {
                    let current = self.encoder_modes.entry(key.clone()).or_default();
                    *current = (*current + 1) % group.modes.len();
                }
            }
            if let Some(action) = self.profile.encoder_action_for(source, &self.encoder_modes) {
                let button = self
                    .layout
                    .button_for(&action)
                    .expect("encoder mappings are validated against the layout");
                self.queue_output_pulse(button, now)?;
            }
        }
        if changed {
            self.reconcile(now, pressed.then_some(source))?;
        }
        for action in short_press_actions {
            let button = self
                .layout
                .button_for(&action)
                .expect("profile mappings are validated against the layout");
            self.queue_output_pulse(button, now)?;
        }
        Ok(ButtonResolution {
            mapped,
            profile_modifier_count: pressed
                .then(|| {
                    self.profile
                        .active_modifier_count(source, &self.pressed_sources)
                })
                .flatten(),
        })
    }

    /// Advances queued encoder outputs even when no physical input changes.
    pub fn tick(&mut self) -> Result<()> {
        self.tick_at(Instant::now())
    }

    fn tick_at(&mut self, now: Instant) -> Result<()> {
        ensure!(self.connected, "mapping engine is disconnected");
        if self.advance_holds(now) {
            self.reconcile(now, None)?;
        }
        self.advance_encoder_pulses(now)?;
        self.advance_regular_releases(now)
    }

    pub fn set_profile(&mut self, profile: ProfileMapping) -> Result<()> {
        ensure!(self.connected, "mapping engine is disconnected");
        profile.validate_layout(&self.layout)?;
        self.backend.release_all()?;
        self.pressed_sources.clear();
        self.competing_modifier_counts.clear();
        self.active_bindings.clear();
        self.active_holds.clear();
        self.output_owners.clear();
        self.regular_output_pressed_at.clear();
        self.pending_regular_releases.clear();
        self.encoder_modes.clear();
        self.clear_encoder_pulses();
        self.profile = profile;
        Ok(())
    }

    /// Drops every held source owned by a disconnected physical device.
    /// Pending press-or-hold controls are cancelled rather than interpreted as
    /// short presses because no physical release was observed.
    pub fn disconnect_physical_device(&mut self, device_id: &str) -> Result<bool> {
        ensure!(self.connected, "mapping engine is disconnected");
        let previous_len = self.pressed_sources.len();
        self.pressed_sources
            .retain(|source| source.device_id() != device_id);
        self.competing_modifier_counts
            .retain(|source, _| source.device_id() != device_id);
        let changed = previous_len != self.pressed_sources.len();
        if changed {
            self.reconcile(Instant::now(), None)?;
        }
        Ok(changed)
    }

    pub fn disconnect(&mut self) -> Result<()> {
        ensure!(self.connected, "mapping engine is disconnected");
        self.backend.disconnect()?;
        self.pressed_sources.clear();
        self.competing_modifier_counts.clear();
        self.active_bindings.clear();
        self.active_holds.clear();
        self.output_owners.clear();
        self.regular_output_pressed_at.clear();
        self.pending_regular_releases.clear();
        self.encoder_modes.clear();
        self.clear_encoder_pulses();
        self.connected = false;
        Ok(())
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn active_encoder_modes(&self) -> Vec<(&str, &str)> {
        self.profile
            .encoder_groups
            .iter()
            .map(|(key, group)| {
                let index = self.encoder_modes.get(key).copied().unwrap_or(0);
                (group.name.as_str(), group.modes[index].name.as_str())
            })
            .collect()
    }

    fn reconcile(
        &mut self,
        now: Instant,
        newly_pressed_trigger: Option<&PhysicalButton>,
    ) -> Result<()> {
        let selected_bindings = self
            .profile
            .active_bindings(&self.pressed_sources)
            .into_iter()
            .filter(|(input, _)| {
                self.competing_modifier_counts
                    .get(&input.trigger)
                    .is_none_or(|count| input.modifiers.len() >= *count)
            })
            .collect::<BTreeMap<_, _>>();
        self.active_holds
            .retain(|input, _| selected_bindings.contains_key(input));
        for input in selected_bindings.keys() {
            if self.profile.holds.contains_key(input)
                && newly_pressed_trigger == Some(&input.trigger)
            {
                self.active_holds
                    .entry(input.clone())
                    .or_insert(ActiveHold {
                        started_at: now,
                        fired: false,
                    });
            }
        }
        let desired_bindings = selected_bindings
            .into_iter()
            .map(|(input, actions)| {
                let actions = match (
                    self.profile.holds.get(&input),
                    self.active_holds.get(&input),
                ) {
                    (Some(hold), Some(state)) if state.fired => {
                        BTreeSet::from([hold.action.clone()])
                    }
                    (Some(_), Some(_)) => BTreeSet::new(),
                    (Some(_), None) => BTreeSet::new(),
                    _ => actions,
                };
                let buttons = actions
                    .into_iter()
                    .map(|action| {
                        self.layout
                            .button_for(&action)
                            .expect("profile mappings are validated against the layout")
                    })
                    .collect::<BTreeSet<u32>>();
                (input, buttons)
            })
            .collect::<BTreeMap<_, _>>();
        let mut desired_owners = BTreeMap::<u32, BTreeSet<BindingInput>>::new();
        for (input, buttons) in &desired_bindings {
            for button in buttons {
                desired_owners
                    .entry(*button)
                    .or_default()
                    .insert(input.clone());
            }
        }
        let mut release_now = Vec::new();
        let mut schedule_release = Vec::new();
        for (button, owners) in &self.output_owners {
            if !desired_owners.contains_key(button) && !self.encoder_pulse_holds(*button) {
                let remapped_trigger = owners.iter().any(|owner| {
                    desired_bindings
                        .keys()
                        .any(|desired| desired.trigger == owner.trigger)
                });
                if remapped_trigger {
                    release_now.push(*button);
                } else {
                    let pressed_at = self
                        .regular_output_pressed_at
                        .get(button)
                        .copied()
                        .unwrap_or(now);
                    let release_at = pressed_at + MINIMUM_BUTTON_PRESS_DURATION;
                    if now >= release_at {
                        release_now.push(*button);
                    } else {
                        schedule_release.push((*button, release_at));
                    }
                }
            }
        }
        for button in release_now {
            self.release_regular_output(button)?;
        }
        self.pending_regular_releases.extend(schedule_release);
        for button in desired_owners.keys() {
            if !self.output_owners.contains_key(button) && !self.encoder_pulse_holds(*button) {
                if self.pending_regular_releases.remove(button).is_none() {
                    self.backend.set_button(*button, true)?;
                    self.regular_output_pressed_at.insert(*button, now);
                }
            } else if !self.output_owners.contains_key(button) {
                self.pending_regular_releases.remove(button);
                self.regular_output_pressed_at.entry(*button).or_insert(now);
            }
        }
        self.active_bindings = desired_bindings;
        self.output_owners = desired_owners;
        Ok(())
    }

    fn advance_holds(&mut self, now: Instant) -> bool {
        let mut changed = false;
        for (input, state) in &mut self.active_holds {
            if !state.fired
                && let Some(hold) = self.profile.holds.get(input)
                && now.saturating_duration_since(state.started_at) >= hold.duration
            {
                state.fired = true;
                changed = true;
            }
        }
        changed
    }

    fn advance_regular_releases(&mut self, now: Instant) -> Result<()> {
        let due = self
            .pending_regular_releases
            .iter()
            .filter_map(|(button, release_at)| {
                (now >= *release_at
                    && !self.output_owners.contains_key(button)
                    && !self.encoder_pulse_holds(*button))
                .then_some(*button)
            })
            .collect::<Vec<_>>();
        for button in due {
            self.release_regular_output(button)?;
        }
        Ok(())
    }

    fn release_regular_output(&mut self, button: u32) -> Result<()> {
        self.backend.set_button(button, false)?;
        self.regular_output_pressed_at.remove(&button);
        self.pending_regular_releases.remove(&button);
        Ok(())
    }

    fn queue_output_pulse(&mut self, button: u32, now: Instant) -> Result<()> {
        ensure!(
            self.queued_encoder_pulses.len() < MAX_QUEUED_ENCODER_PULSES,
            "virtual button pulse queue is full; release controls more slowly"
        );
        self.queued_encoder_pulses.push_back(button);
        self.advance_encoder_pulses(now)
    }

    fn advance_encoder_pulses(&mut self, now: Instant) -> Result<()> {
        if let Some((button, release_at)) = self.active_encoder_pulse
            && now >= release_at
        {
            if !self.output_owners.contains_key(&button) {
                self.backend.set_button(button, false)?;
                self.regular_output_pressed_at.remove(&button);
                self.pending_regular_releases.remove(&button);
            }
            self.active_encoder_pulse = None;
            self.next_encoder_pulse_at = Some(now + ENCODER_PULSE_GAP);
        }

        if self.active_encoder_pulse.is_none()
            && self
                .next_encoder_pulse_at
                .is_none_or(|next_at| now >= next_at)
            && let Some(button) = self.queued_encoder_pulses.pop_front()
        {
            if !self.output_owners.contains_key(&button) {
                self.backend.set_button(button, true)?;
            }
            self.active_encoder_pulse = Some((button, now + ENCODER_PULSE_DURATION));
            self.next_encoder_pulse_at = None;
        }
        Ok(())
    }

    fn encoder_pulse_holds(&self, button: u32) -> bool {
        self.active_encoder_pulse
            .is_some_and(|(active, _)| active == button)
    }

    fn clear_encoder_pulses(&mut self) {
        self.queued_encoder_pulses.clear();
        self.active_encoder_pulse = None;
        self.next_encoder_pulse_at = None;
    }
}

impl<B: VirtualInputBackend> Drop for MappingEngine<B> {
    fn drop(&mut self) {
        if self.connected {
            let _ = self.backend.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ENCODER_PULSE_DURATION, ENCODER_PULSE_GAP, EncoderGroup, EncoderMode, LogicalAction,
        MINIMUM_BUTTON_PRESS_DURATION, MappingEngine, PhysicalButton, ProfileBinding,
        ProfileMapping, VirtualLayout,
    };
    use crate::{MockVirtualBackend, VirtualAxis, VirtualAxisRange};
    use std::time::{Duration, Instant};

    fn action(name: &str) -> LogicalAction {
        LogicalAction::new(name).unwrap()
    }

    fn button(device: &str, button_id: u32) -> PhysicalButton {
        PhysicalButton::new(device, button_id).unwrap()
    }

    fn layout() -> VirtualLayout {
        VirtualLayout::new([(action("pit_limiter"), 1), (action("headlights"), 2)]).unwrap()
    }

    fn profile(entries: &[(&str, u32, &str)]) -> ProfileMapping {
        ProfileMapping::new(
            entries
                .iter()
                .map(|(device, button_id, name)| (button(device, *button_id), action(name))),
        )
        .unwrap()
    }

    #[test]
    fn routes_press_and_release_through_the_stable_layout() {
        let source = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine.handle_button_at(&source, false, now).unwrap();
        assert_eq!(engine.backend().events(), [(1, true)]);
        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn one_physical_chord_can_trigger_multiple_virtual_actions() {
        let modifier = button("gt-neo", 4);
        let trigger = button("gt-neo", 5);
        let mapping = ProfileMapping::from_bindings([
            ProfileBinding::new(trigger.clone(), [modifier.clone()], action("pit_limiter"))
                .unwrap(),
            ProfileBinding::new(trigger.clone(), [modifier.clone()], action("headlights")).unwrap(),
        ])
        .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&modifier, true, now).unwrap();
        engine.handle_button_at(&trigger, true, now).unwrap();
        engine.handle_button_at(&trigger, false, now).unwrap();
        engine.handle_button_at(&modifier, false, now).unwrap();
        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();

        assert_eq!(
            engine.backend().events(),
            [(1, true), (2, true), (1, false), (2, false)]
        );
    }

    #[test]
    fn a_more_specific_external_action_suppresses_the_base_virtual_binding() {
        let trigger = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();

        let resolution = engine
            .handle_button_at_with_competing(&trigger, true, Some(1), now)
            .unwrap();
        engine
            .handle_button_at_with_competing(&trigger, false, None, now)
            .unwrap();

        assert_eq!(resolution.profile_modifier_count, Some(0));
        assert!(engine.backend().events().is_empty());
    }

    #[test]
    fn an_external_action_can_share_an_equally_specific_virtual_chord() {
        let modifier = button("gt-neo", 4);
        let trigger = button("gt-neo", 5);
        let mapping = ProfileMapping::from_bindings([ProfileBinding::new(
            trigger.clone(),
            [modifier.clone()],
            action("pit_limiter"),
        )
        .unwrap()])
        .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&modifier, true, now).unwrap();
        let resolution = engine
            .handle_button_at_with_competing(&trigger, true, Some(1), now)
            .unwrap();

        assert_eq!(resolution.profile_modifier_count, Some(1));
        assert_eq!(engine.backend().events(), [(1, true)]);
    }

    #[test]
    fn ignores_duplicate_states_and_unassigned_controls() {
        let mapped = button("gt-neo", 5);
        let unassigned = button("gt-neo", 6);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();

        engine.handle_button_at(&mapped, true, now).unwrap();
        engine.handle_button_at(&mapped, true, now).unwrap();
        engine.handle_button_at(&unassigned, true, now).unwrap();
        engine.handle_button_at(&unassigned, false, now).unwrap();
        engine.handle_button_at(&mapped, false, now).unwrap();
        engine.handle_button_at(&mapped, false, now).unwrap();
        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn a_short_hold_enabled_press_emits_only_the_press_action_after_release() {
        let source = button("gt-neo", 5);
        let binding = ProfileBinding::new(source.clone(), [], action("pit_limiter"))
            .unwrap()
            .with_hold_action(action("headlights"), Duration::from_millis(500))
            .unwrap();
        let mapping = ProfileMapping::from_bindings([binding]).unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        assert!(engine.backend().events().is_empty());
        engine
            .handle_button_at(&source, false, now + Duration::from_millis(200))
            .unwrap();
        engine
            .tick_at(now + Duration::from_millis(200) + ENCODER_PULSE_DURATION)
            .unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn crossing_the_hold_threshold_emits_only_the_hold_action() {
        let source = button("gt-neo", 5);
        let binding = ProfileBinding::new(source.clone(), [], action("pit_limiter"))
            .unwrap()
            .with_hold_action(action("headlights"), Duration::from_millis(500))
            .unwrap();
        let mapping = ProfileMapping::from_bindings([binding]).unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine.tick_at(now + Duration::from_millis(500)).unwrap();
        engine
            .handle_button_at(&source, false, now + Duration::from_millis(600))
            .unwrap();

        assert_eq!(engine.backend().events(), [(2, true), (2, false)]);
    }

    #[test]
    fn hold_only_ignores_taps_and_holds_the_action_after_the_threshold() {
        let source = button("gt-neo", 5);
        let binding = ProfileBinding::new(source.clone(), [], action("pit_limiter"))
            .unwrap()
            .with_hold_only(Duration::from_millis(500))
            .unwrap();
        let mapping = ProfileMapping::from_bindings([binding]).unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine
            .handle_button_at(&source, false, now + Duration::from_millis(200))
            .unwrap();
        assert!(engine.backend().events().is_empty());

        let second_press = now + Duration::from_secs(1);
        engine
            .handle_button_at(&source, true, second_press)
            .unwrap();
        engine
            .tick_at(second_press + Duration::from_millis(500))
            .unwrap();
        assert_eq!(engine.backend().events(), [(1, true)]);
        engine
            .handle_button_at(&source, false, second_press + Duration::from_millis(700))
            .unwrap();
        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn profile_change_cancels_a_pending_hold_without_emitting_either_action() {
        let source = button("gt-neo", 5);
        let binding = ProfileBinding::new(source.clone(), [], action("pit_limiter"))
            .unwrap()
            .with_hold_action(action("headlights"), Duration::from_millis(500))
            .unwrap();
        let mapping = ProfileMapping::from_bindings([binding]).unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine.set_profile(ProfileMapping::default()).unwrap();

        assert!(engine.backend().events().is_empty());
    }

    #[test]
    fn modifier_changes_do_not_start_a_hold_without_a_new_trigger_press() {
        let source = button("gt-neo", 5);
        let modifier = button("gt-neo", 4);
        let base = ProfileBinding::new(source.clone(), [], action("pit_limiter"))
            .unwrap()
            .with_hold_action(action("headlights"), Duration::from_millis(500))
            .unwrap();
        let modified =
            ProfileBinding::new(source.clone(), [modifier.clone()], action("pit_limiter"))
                .unwrap()
                .with_hold_action(action("headlights"), Duration::from_millis(500))
                .unwrap();
        let mapping = ProfileMapping::from_bindings([base, modified]).unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine
            .handle_button_at(&modifier, true, now + Duration::from_millis(100))
            .unwrap();
        engine
            .handle_button_at(&modifier, false, now + Duration::from_millis(200))
            .unwrap();
        engine
            .handle_button_at(&source, false, now + Duration::from_millis(300))
            .unwrap();
        assert!(engine.backend().events().is_empty());

        let second_press = now + Duration::from_secs(1);
        engine
            .handle_button_at(&modifier, true, second_press)
            .unwrap();
        engine
            .handle_button_at(&source, true, second_press)
            .unwrap();
        engine
            .tick_at(second_press + Duration::from_millis(500))
            .unwrap();
        engine
            .handle_button_at(&source, false, second_press + Duration::from_millis(600))
            .unwrap();

        assert_eq!(engine.backend().events(), [(2, true), (2, false)]);
    }

    #[test]
    fn physical_disconnect_cancels_pending_holds_and_releases_fired_holds() {
        let source = button("gt-neo", 5);
        let binding = ProfileBinding::new(source.clone(), [], action("pit_limiter"))
            .unwrap()
            .with_hold_action(action("headlights"), Duration::from_millis(500))
            .unwrap();
        let mapping = ProfileMapping::from_bindings([binding]).unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine.disconnect_physical_device("gt-neo").unwrap();
        assert!(engine.backend().events().is_empty());

        engine.handle_button_at(&source, true, now).unwrap();
        engine.tick_at(now + Duration::from_millis(500)).unwrap();
        engine.disconnect_physical_device("gt-neo").unwrap();
        engine
            .tick_at(now + Duration::from_millis(500) + MINIMUM_BUTTON_PRESS_DURATION)
            .unwrap();

        assert_eq!(engine.backend().events(), [(2, true), (2, false)]);
    }

    #[test]
    fn keeps_an_output_held_until_its_last_source_releases() {
        let first = button("gt-neo", 5);
        let second = button("gt-neo", 6);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter"), ("gt-neo", 6, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();

        engine.handle_button_at(&first, true, now).unwrap();
        engine.handle_button_at(&second, true, now).unwrap();
        engine.handle_button_at(&first, false, now).unwrap();
        assert_eq!(engine.backend().button(1), Some(true));
        engine.handle_button_at(&second, false, now).unwrap();
        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn profile_change_releases_held_outputs_before_using_new_mappings() {
        let source = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        engine.handle_button(&source, true).unwrap();

        engine
            .set_profile(profile(&[("gt-neo", 5, "headlights")]))
            .unwrap();
        engine.handle_button(&source, false).unwrap();
        engine.handle_button(&source, true).unwrap();

        assert_eq!(
            engine.backend().events(),
            [(1, true), (1, false), (2, true)]
        );
    }

    #[test]
    fn profile_change_preserves_virtual_axis_state_and_device_acquisition() {
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8).with_axis(
                VirtualAxis::Z,
                VirtualAxisRange::new(1_000, 31_000).unwrap(),
            ),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        engine.set_axis_normalized(VirtualAxis::Z, 0.4).unwrap();

        engine
            .set_profile(profile(&[("gte-pro", 6, "headlights")]))
            .unwrap();

        assert_eq!(engine.backend().axis(VirtualAxis::Z), Some(13_000));
        assert_eq!(engine.backend().axis_events(), [(VirtualAxis::Z, 13_000)]);
    }

    #[test]
    fn invalid_profile_change_preserves_the_current_mapping_and_state() {
        let source = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();
        engine.handle_button_at(&source, true, now).unwrap();
        let invalid = profile(&[("gt-neo", 5, "unknown_action")]);

        assert!(engine.set_profile(invalid).is_err());
        assert_eq!(engine.backend().button(1), Some(true));
        engine
            .handle_button_at(&source, false, now + MINIMUM_BUTTON_PRESS_DURATION)
            .unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn rejects_layout_buttons_outside_backend_capabilities() {
        let layout = VirtualLayout::new([(action("pit_limiter"), 9)]).unwrap();

        let result = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout,
            profile(&[("gt-neo", 5, "pit_limiter")]),
        );

        assert!(result.is_err());
    }

    #[test]
    fn disconnect_releases_every_held_output() {
        let source = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        engine.handle_button(&source, true).unwrap();

        engine.disconnect().unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn held_modifier_selects_the_more_specific_mapping() {
        let modifier = button("gt-neo", 4);
        let trigger = button("gt-neo", 5);
        let mapping = ProfileMapping::from_bindings([
            ProfileBinding::new(trigger.clone(), [], action("pit_limiter")).unwrap(),
            ProfileBinding::new(trigger.clone(), [modifier.clone()], action("headlights")).unwrap(),
        ])
        .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&modifier, true, now).unwrap();
        engine.handle_button_at(&trigger, true, now).unwrap();
        engine.handle_button_at(&trigger, false, now).unwrap();
        engine.handle_button_at(&modifier, false, now).unwrap();
        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();

        assert_eq!(engine.backend().events(), [(2, true), (2, false)]);
    }

    #[test]
    fn modifier_changes_reconcile_a_held_trigger_without_stuck_outputs() {
        let modifier = button("gt-neo", 4);
        let trigger = button("gt-neo", 5);
        let mapping = ProfileMapping::from_bindings([
            ProfileBinding::new(trigger.clone(), [], action("pit_limiter")).unwrap(),
            ProfileBinding::new(trigger.clone(), [modifier.clone()], action("headlights")).unwrap(),
        ])
        .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), layout(), mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&trigger, true, now).unwrap();
        engine.handle_button_at(&modifier, true, now).unwrap();
        engine.handle_button_at(&modifier, false, now).unwrap();
        engine.handle_button_at(&trigger, false, now).unwrap();
        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();

        assert_eq!(
            engine.backend().events(),
            [
                (1, true),
                (1, false),
                (2, true),
                (2, false),
                (1, true),
                (1, false)
            ]
        );
    }

    #[test]
    fn keeps_a_buffered_tap_visible_for_a_minimum_duration() {
        let source = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine.handle_button_at(&source, false, now).unwrap();
        engine
            .tick_at(now + MINIMUM_BUTTON_PRESS_DURATION - Duration::from_millis(1))
            .unwrap();
        assert_eq!(engine.backend().events(), [(1, true)]);

        engine.tick_at(now + MINIMUM_BUTTON_PRESS_DURATION).unwrap();
        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn repeated_taps_produce_distinct_virtual_presses() {
        let source = button("gt-neo", 5);
        let mut engine = MappingEngine::connect(
            MockVirtualBackend::new(8),
            layout(),
            profile(&[("gt-neo", 5, "pit_limiter")]),
        )
        .unwrap();
        let now = Instant::now();

        engine.handle_button_at(&source, true, now).unwrap();
        engine.handle_button_at(&source, false, now).unwrap();
        let second_press = now + MINIMUM_BUTTON_PRESS_DURATION + Duration::from_millis(1);
        engine
            .handle_button_at(&source, true, second_press)
            .unwrap();
        engine
            .handle_button_at(&source, false, second_press)
            .unwrap();
        engine
            .tick_at(second_press + MINIMUM_BUTTON_PRESS_DURATION)
            .unwrap();

        assert_eq!(
            engine.backend().events(),
            [(1, true), (1, false), (1, true), (1, false)]
        );
    }

    #[test]
    fn rejects_a_trigger_used_as_its_own_modifier() {
        let trigger = button("gt-neo", 5);
        assert!(ProfileBinding::new(trigger.clone(), [trigger], action("pit_limiter")).is_err());
    }

    #[test]
    fn cycles_encoder_modes_without_emitting_the_mode_control() {
        let encoder_layout = VirtualLayout::new([
            (action("front_arb_increase"), 1),
            (action("front_arb_decrease"), 2),
            (action("tc2_increase"), 3),
            (action("tc2_decrease"), 4),
        ])
        .unwrap();
        let clockwise = button("gt-neo", 10);
        let counterclockwise = button("gt-neo", 11);
        let cycle = button("gt-neo", 12);
        let mapping = ProfileMapping::default()
            .with_encoder_groups([EncoderGroup::new(
                "Encoder 1",
                clockwise.clone(),
                counterclockwise,
                Some(cycle.clone()),
                vec![
                    EncoderMode::new(
                        "Front ARB",
                        action("front_arb_increase"),
                        action("front_arb_decrease"),
                    )
                    .unwrap(),
                    EncoderMode::new("TC2", action("tc2_increase"), action("tc2_decrease"))
                        .unwrap(),
                ],
            )
            .unwrap()])
            .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), encoder_layout, mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&clockwise, true, now).unwrap();
        engine.handle_button_at(&clockwise, false, now).unwrap();
        engine.handle_button_at(&cycle, true, now).unwrap();
        engine.handle_button_at(&cycle, true, now).unwrap();
        engine.handle_button_at(&cycle, false, now).unwrap();
        engine.handle_button_at(&clockwise, true, now).unwrap();
        engine.handle_button_at(&clockwise, false, now).unwrap();
        engine.tick_at(now + ENCODER_PULSE_DURATION).unwrap();
        engine
            .tick_at(now + ENCODER_PULSE_DURATION + ENCODER_PULSE_GAP)
            .unwrap();
        engine
            .tick_at(now + ENCODER_PULSE_DURATION * 2 + ENCODER_PULSE_GAP)
            .unwrap();

        assert_eq!(
            engine.backend().events(),
            [(1, true), (1, false), (3, true), (3, false)]
        );
        assert_eq!(engine.active_encoder_modes(), [("Encoder 1", "TC2")]);
    }

    #[test]
    fn serializes_rapid_single_mode_encoder_detents() {
        let encoder_layout = VirtualLayout::new([
            (action("brake_bias_increase"), 1),
            (action("brake_bias_decrease"), 2),
        ])
        .unwrap();
        let clockwise = button("gt-neo", 10);
        let counterclockwise = button("gt-neo", 11);
        let mapping = ProfileMapping::default()
            .with_encoder_groups([EncoderGroup::new(
                "Brake bias",
                clockwise.clone(),
                counterclockwise.clone(),
                None,
                vec![
                    EncoderMode::new(
                        "Default",
                        action("brake_bias_increase"),
                        action("brake_bias_decrease"),
                    )
                    .unwrap(),
                ],
            )
            .unwrap()])
            .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), encoder_layout, mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&clockwise, true, now).unwrap();
        engine.handle_button_at(&clockwise, false, now).unwrap();
        engine
            .handle_button_at(&counterclockwise, true, now)
            .unwrap();
        engine
            .handle_button_at(&counterclockwise, false, now)
            .unwrap();
        assert_eq!(engine.backend().events(), [(1, true)]);
        engine.tick_at(now + ENCODER_PULSE_DURATION).unwrap();
        engine
            .tick_at(now + ENCODER_PULSE_DURATION + ENCODER_PULSE_GAP)
            .unwrap();
        engine
            .tick_at(now + ENCODER_PULSE_DURATION * 2 + ENCODER_PULSE_GAP)
            .unwrap();

        assert_eq!(
            engine.backend().events(),
            [(1, true), (1, false), (2, true), (2, false)]
        );
    }

    #[test]
    fn profile_change_clears_active_and_queued_encoder_pulses() {
        let encoder_layout = VirtualLayout::new([
            (action("brake_bias_increase"), 1),
            (action("brake_bias_decrease"), 2),
        ])
        .unwrap();
        let increase = button("gt-neo", 10);
        let decrease = button("gt-neo", 11);
        let mapping = ProfileMapping::default()
            .with_encoder_groups([EncoderGroup::new(
                "Brake bias",
                increase.clone(),
                decrease.clone(),
                None,
                vec![
                    EncoderMode::new(
                        "Default",
                        action("brake_bias_increase"),
                        action("brake_bias_decrease"),
                    )
                    .unwrap(),
                ],
            )
            .unwrap()])
            .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), encoder_layout, mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&increase, true, now).unwrap();
        engine.handle_button_at(&increase, false, now).unwrap();
        engine.handle_button_at(&decrease, true, now).unwrap();
        engine.handle_button_at(&decrease, false, now).unwrap();
        engine.set_profile(ProfileMapping::default()).unwrap();
        engine.tick_at(now + ENCODER_PULSE_DURATION * 3).unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn encoder_pulse_does_not_release_a_regular_owner_of_the_same_output() {
        let encoder_layout = VirtualLayout::new([
            (action("brake_bias_increase"), 1),
            (action("brake_bias_decrease"), 2),
        ])
        .unwrap();
        let increase = button("gt-neo", 10);
        let regular = button("gt-neo", 5);
        let mapping = ProfileMapping::new([(regular.clone(), action("brake_bias_increase"))])
            .unwrap()
            .with_encoder_groups([EncoderGroup::new(
                "Brake bias",
                increase.clone(),
                button("gt-neo", 11),
                None,
                vec![
                    EncoderMode::new(
                        "Default",
                        action("brake_bias_increase"),
                        action("brake_bias_decrease"),
                    )
                    .unwrap(),
                ],
            )
            .unwrap()])
            .unwrap();
        let mut engine =
            MappingEngine::connect(MockVirtualBackend::new(8), encoder_layout, mapping).unwrap();
        let now = Instant::now();

        engine.handle_button_at(&increase, true, now).unwrap();
        engine.handle_button_at(&increase, false, now).unwrap();
        engine.handle_button_at(&regular, true, now).unwrap();
        engine.tick_at(now + ENCODER_PULSE_DURATION).unwrap();
        assert_eq!(engine.backend().events(), [(1, true)]);
        engine
            .handle_button_at(&regular, false, now + ENCODER_PULSE_DURATION)
            .unwrap();

        assert_eq!(engine.backend().events(), [(1, true), (1, false)]);
    }

    #[test]
    fn requires_a_mode_control_for_multiple_encoder_modes() {
        assert!(
            EncoderGroup::new(
                "Encoder 1",
                button("gt-neo", 10),
                button("gt-neo", 11),
                None,
                vec![
                    EncoderMode::new("Front ARB", action("pit_limiter"), action("headlights"))
                        .unwrap(),
                    EncoderMode::new("TC2", action("headlights"), action("pit_limiter")).unwrap(),
                ],
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_shared_or_regular_encoder_controls() {
        let clockwise = button("gt-neo", 10);
        let mode =
            EncoderMode::new("Front ARB", action("pit_limiter"), action("headlights")).unwrap();
        let group = EncoderGroup::new(
            "Encoder 1",
            clockwise.clone(),
            button("gt-neo", 11),
            Some(button("gt-neo", 12)),
            vec![mode],
        )
        .unwrap();
        let mapping = profile(&[("gt-neo", 10, "pit_limiter")]);

        assert!(mapping.with_encoder_groups([group]).is_err());
    }
}

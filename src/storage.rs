use anyhow::{Context, Result, bail, ensure};
use directories::{BaseDirs, ProjectDirs};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub const CONFIG_FILE_NAME: &str = "direct input.json";
pub const LMU_WORKSPACE_ID: &str = "le-mans-ultimate";
pub const AC_WORKSPACE_ID: &str = "assetto-corsa";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub name: String,
    pub created_at: u64,
    #[serde(default = "default_profile_workspace_id")]
    pub workspace_id: String,
    #[serde(default)]
    pub assignments: Vec<String>,
    #[serde(default)]
    pub hotkey_slot: Option<u8>,
    #[serde(default)]
    pub wheel_image: Option<String>,
    #[serde(default)]
    pub wheel_tags: Vec<String>,
    #[serde(default)]
    pub wheel_brand: Option<String>,
    #[serde(default)]
    pub wheel_name: Option<String>,
    #[serde(default)]
    pub class_tags: Vec<String>,
    #[serde(default)]
    pub custom_tags: Vec<String>,
    #[serde(default)]
    pub wheel_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtual_mapping: Option<VirtualProfileMapping>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualProfileMapping {
    #[serde(default)]
    pub buttons: Vec<VirtualButtonMapping>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub encoder_groups: Vec<VirtualEncoderGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub system_actions: Vec<SystemActionBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clutch: Option<VirtualClutchMapping>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub analog_axes: Vec<VirtualAnalogAxisMapping>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualAnalogAxisMapping {
    pub name: String,
    pub input: VirtualAxisInput,
    pub virtual_axis: VirtualAxisId,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum VirtualClutchMapping {
    Direct {
        input: VirtualAxisInput,
    },
    Dual {
        full: VirtualClutchInput,
        bite: VirtualClutchInput,
        #[serde(default = "default_bite_point_percent")]
        bite_point_percent: u8,
        #[serde(default)]
        use_workspace_bite_point: bool,
    },
    Combined {
        input: VirtualAxisInput,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        firmware_bite_point_percent: Option<u8>,
        #[serde(default = "default_bite_point_percent")]
        bite_point_percent: u8,
        #[serde(default)]
        use_workspace_bite_point: bool,
    },
}

fn default_bite_point_percent() -> u8 {
    50
}

fn is_innovative_class_alias(tag: &str) -> bool {
    matches!(
        tag.trim().to_ascii_lowercase().as_str(),
        "ic" | "innovative" | "innovative car"
    )
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VirtualClutchInput {
    Button {
        device_id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        device_name: String,
        physical_button: u32,
    },
    Axis(VirtualAxisInput),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualAxisInput {
    pub device_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device_name: String,
    pub physical_axis: u32,
    pub calibration: VirtualAxisCalibration,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualAxisCalibration {
    pub minimum: i32,
    pub maximum: i32,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub released_deadzone_percent: u8,
    #[serde(default)]
    pub engaged_deadzone_percent: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SystemActionBinding {
    pub device_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device_name: String,
    pub physical_button: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<VirtualButtonModifier>,
    #[serde(
        default = "default_system_action_feedback_sound",
        skip_serializing_if = "is_true"
    )]
    pub play_feedback_sound: bool,
    pub action: SystemAction,
}

fn default_system_action_feedback_sound() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemAction {
    Microphone {
        operation: MicrophoneOperation,
        device: AudioDeviceTarget,
    },
    ApplicationVolume {
        operation: ApplicationVolumeOperation,
        executable: String,
        step_percent: u8,
    },
    Unsupported {
        action_type: String,
        fields: BTreeMap<String, serde_json::Value>,
    },
}

impl Serialize for SystemAction {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut fields = serde_json::Map::new();
        match self {
            Self::Microphone { operation, device } => {
                fields.insert(
                    "type".into(),
                    serde_json::Value::String("microphone".into()),
                );
                fields.insert(
                    "operation".into(),
                    serde_json::to_value(operation).map_err(serde::ser::Error::custom)?,
                );
                fields.insert(
                    "device".into(),
                    serde_json::to_value(device).map_err(serde::ser::Error::custom)?,
                );
            }
            Self::ApplicationVolume {
                operation,
                executable,
                step_percent,
            } => {
                fields.insert(
                    "type".into(),
                    serde_json::Value::String("application_volume".into()),
                );
                fields.insert(
                    "operation".into(),
                    serde_json::to_value(operation).map_err(serde::ser::Error::custom)?,
                );
                fields.insert(
                    "executable".into(),
                    serde_json::Value::String(executable.clone()),
                );
                fields.insert("step_percent".into(), (*step_percent).into());
            }
            Self::Unsupported {
                action_type,
                fields: stored_fields,
            } => {
                fields.extend(
                    stored_fields
                        .iter()
                        .map(|(name, value)| (name.clone(), value.clone())),
                );
                fields.insert(
                    "type".into(),
                    serde_json::Value::String(action_type.clone()),
                );
            }
        }
        fields.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SystemAction {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let mut fields = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        let action_type = fields
            .remove("type")
            .and_then(|value| value.as_str().map(str::to_owned))
            .ok_or_else(|| serde::de::Error::custom("system action type must be a string"))?;
        let required = |fields: &mut serde_json::Map<String, serde_json::Value>, name: &str| {
            fields
                .remove(name)
                .ok_or_else(|| format!("system action field '{name}' is missing"))
        };
        match action_type.as_str() {
            "microphone" => Ok(Self::Microphone {
                operation: serde_json::from_value(
                    required(&mut fields, "operation").map_err(serde::de::Error::custom)?,
                )
                .map_err(serde::de::Error::custom)?,
                device: serde_json::from_value(
                    required(&mut fields, "device").map_err(serde::de::Error::custom)?,
                )
                .map_err(serde::de::Error::custom)?,
            }),
            "application_volume" => Ok(Self::ApplicationVolume {
                operation: serde_json::from_value(
                    required(&mut fields, "operation").map_err(serde::de::Error::custom)?,
                )
                .map_err(serde::de::Error::custom)?,
                executable: serde_json::from_value(
                    required(&mut fields, "executable").map_err(serde::de::Error::custom)?,
                )
                .map_err(serde::de::Error::custom)?,
                step_percent: serde_json::from_value(
                    required(&mut fields, "step_percent").map_err(serde::de::Error::custom)?,
                )
                .map_err(serde::de::Error::custom)?,
            }),
            _ => Ok(Self::Unsupported {
                action_type,
                fields: fields.into_iter().collect(),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum MicrophoneOperation {
    Toggle,
    Mute,
    Unmute,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationVolumeOperation {
    Increase,
    Decrease,
    ToggleMute,
    Mute,
    Unmute,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AudioDeviceTarget {
    Default { role: AudioDeviceRole },
    Specific { device_id: String },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum AudioDeviceRole {
    Console,
    Communications,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualEncoderGroup {
    pub name: String,
    pub clockwise: VirtualEncoderControl,
    pub counterclockwise: VirtualEncoderControl,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle: Option<VirtualEncoderControl>,
    pub modes: Vec<VirtualEncoderMode>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct VirtualEncoderControl {
    pub device_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device_name: String,
    pub physical_button: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualEncoderMode {
    pub name: String,
    pub clockwise_action: String,
    pub counterclockwise_action: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualButtonMapping {
    pub device_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device_name: String,
    pub physical_button: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<VirtualButtonModifier>,
    pub logical_action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<VirtualButtonHold>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualButtonHold {
    pub logical_action: String,
    pub duration_ms: u32,
    #[serde(default)]
    pub hold_only: bool,
}

pub fn resolve_virtual_button_mappings<'a>(
    mapping: &'a VirtualProfileMapping,
    device_id: &str,
    physical_button: u32,
    held_modifiers: &[(String, u32)],
) -> Vec<&'a VirtualButtonMapping> {
    let matches = mapping
        .buttons
        .iter()
        .filter(|entry| {
            entry.device_id == device_id
                && entry.physical_button == physical_button
                && entry.modifiers.iter().all(|modifier| {
                    held_modifiers.iter().any(|(held_device, held_button)| {
                        held_device == &modifier.device_id
                            && *held_button == modifier.physical_button
                    })
                })
        })
        .collect::<Vec<_>>();
    let Some(specificity) = matches.iter().map(|entry| entry.modifiers.len()).max() else {
        return Vec::new();
    };
    matches
        .into_iter()
        .filter(|entry| entry.modifiers.len() == specificity)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VirtualButtonConflictResolution {
    Reject,
    Replace,
    AlsoTrigger,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct VirtualButtonModifier {
    pub device_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device_name: String,
    pub physical_button: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualMappingImportReport {
    pub mapping: VirtualProfileMapping,
    pub added: usize,
    pub already_mapped: usize,
    pub skipped_without_virtual_action: usize,
    pub skipped_non_button: usize,
    pub skipped_unknown_device: usize,
    pub conflicting_controls: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wheel {
    pub id: Uuid,
    pub brand: Option<String>,
    pub name: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub control_labels: Vec<WheelControlLabel>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WheelControlLabel {
    pub device_id: String,
    pub physical_button: u32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub action: String,
    pub device: String,
    pub input_id: u64,
    pub alternate: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingMatch {
    pub profile_name: String,
    pub action: String,
    pub alternate: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub lmu_config_path: PathBuf,
    #[serde(default)]
    pub lmu_settings_path: PathBuf,
    #[serde(default = "default_assetto_corsa_path")]
    pub assetto_corsa_path: PathBuf,
    #[serde(default)]
    pub active_profile: Option<Uuid>,
    #[serde(default, skip_serializing)]
    pub lmuffb_path: PathBuf,
    #[serde(default = "default_companion_apps")]
    pub companion_apps: Vec<CompanionApp>,
    #[serde(default = "default_companion_launch_presets")]
    pub companion_launch_presets: Vec<CompanionLaunchPreset>,
    #[serde(default = "default_ui_font_scale")]
    pub ui_font_scale: f32,
    #[serde(default)]
    pub classic_profile_layout: bool,
    #[serde(default = "default_log_retention_days")]
    pub log_retention_days: usize,
    #[serde(default)]
    pub lmu_launch_mode: LaunchMode,
    #[serde(default)]
    pub input_mode: InputMode,
    #[serde(default)]
    pub auto_start_virtual_profile: bool,
    #[serde(default)]
    pub start_on_boot: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_crash_restart_attempts")]
    pub crash_restart_attempts: u8,
    #[serde(default)]
    pub auto_profile_selection: bool,
    #[serde(default)]
    pub last_virtual_profile: Option<Uuid>,
    #[serde(default)]
    pub virtual_layout: Vec<VirtualLayoutEntry>,
    #[serde(default)]
    pub manual_virtual_actions: Vec<String>,
    #[serde(default)]
    pub workspace_virtual_layouts: Vec<WorkspaceVirtualLayout>,
    #[serde(default)]
    pub virtual_device_key: Option<String>,
    #[serde(default = "default_virtual_device_id")]
    pub virtual_device_id: u32,
    #[serde(default)]
    pub virtual_profile_defaults: Vec<VirtualProfileDefault>,
    #[serde(default)]
    pub class_profile_defaults: Vec<ClassProfileDefault>,
    #[serde(default = "default_workspaces")]
    pub workspaces: Vec<Workspace>,
    #[serde(default = "default_active_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default)]
    pub global_system_actions: Vec<SystemActionBinding>,
    #[serde(default)]
    pub workspace_clutch_settings: Vec<WorkspaceClutchSettings>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceClutchSettings {
    pub workspace_id: String,
    pub virtual_axis: VirtualAxisId,
    #[serde(default = "default_bite_point_percent")]
    pub shared_bite_point_percent: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum VirtualAxisId {
    X,
    Y,
    Z,
    Rx,
    Ry,
    Rz,
    Slider0,
    Slider1,
    Wheel,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub kind: WorkspaceKind,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKind {
    LeMansUltimate,
    AssettoCorsa,
    Generic,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualProfileDefault {
    pub wheel_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_tag: Option<String>,
    pub profile_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClassProfileDefault {
    #[serde(default = "default_profile_workspace_id")]
    pub workspace_id: String,
    pub class_tag: String,
    pub profile_id: Uuid,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InputMode {
    #[default]
    Legacy,
    Virtual,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VirtualLayoutEntry {
    pub logical_action: String,
    pub virtual_button: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceVirtualLayout {
    pub workspace_id: String,
    #[serde(default)]
    pub layout: Vec<VirtualLayoutEntry>,
    #[serde(default)]
    pub manual_actions: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LaunchMode {
    #[default]
    Desktop,
    Vr,
}

/// The three launch entries exposed by LMU's Steam configuration.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LmuLaunchPreset {
    #[default]
    Desktop,
    OpenXr,
    SteamVr,
}

impl LmuLaunchPreset {
    fn companion_mode(self) -> LaunchMode {
        match self {
            Self::Desktop => LaunchMode::Desktop,
            Self::OpenXr | Self::SteamVr => LaunchMode::Vr,
        }
    }

    pub fn argument(self) -> Option<&'static str> {
        match self {
            Self::Desktop => None,
            Self::OpenXr => Some("+XR"),
            Self::SteamVr => Some("+VR"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LmuLaunchPlan {
    pub launcher: PathBuf,
    pub argument: Option<&'static str>,
    pub companion_apps: Vec<LmuCompanionLaunch>,
    pub unavailable_companion_apps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LmuCompanionLaunch {
    pub name: String,
    pub path: PathBuf,
    pub close_with_lmu: bool,
    pub force_close_with_lmu: bool,
}

fn default_companion_launch_modes() -> Vec<LaunchMode> {
    vec![LaunchMode::Desktop, LaunchMode::Vr]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompanionApp {
    pub name: String,
    pub path: PathBuf,
    pub enabled: bool,
    /// Close this helper after LMU exits, but only when Pivot started it for
    /// that session. Existing settings remain safely opted out.
    #[serde(default, rename = "closeWithLmu", alias = "close_with_lmu")]
    pub close_with_lmu: bool,
    /// Force termination only when a normal close request did not stop the app.
    #[serde(default, rename = "forceCloseWithLmu", alias = "force_close_with_lmu")]
    pub force_close_with_lmu: bool,
    /// The launch modes in which this helper should start with LMU. Existing
    /// settings predate this field, so they continue to launch in both modes.
    #[serde(
        default = "default_companion_launch_modes",
        rename = "launchModes",
        alias = "launch_modes"
    )]
    pub launch_modes: Vec<LaunchMode>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompanionLaunchPreset {
    pub id: String,
    pub name: String,
    pub launch_mode: LmuLaunchPreset,
    #[serde(default)]
    pub companion_apps: Vec<String>,
    #[serde(default)]
    pub auto_enable_remapping: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LmuSessionSummary {
    pub ended_at_ms: u64,
    pub duration_seconds: u64,
    pub preset_name: String,
    pub launch_mode: LmuLaunchPreset,
    pub profile_name: Option<String>,
    pub companions: Vec<String>,
    pub cleanup_results: Vec<String>,
    #[serde(default)]
    pub routing_profile_name: Option<String>,
    #[serde(default)]
    pub routed_event_count: u64,
    #[serde(default)]
    pub routing_warnings: Vec<String>,
}

impl CompanionApp {
    fn launches_in(&self, mode: LaunchMode) -> bool {
        self.enabled && self.launch_modes.contains(&mode)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompanionAppIssue {
    pub index: usize,
    pub message: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lmu_config_path: default_lmu_path(),
            lmu_settings_path: default_lmu_settings_path(),
            assetto_corsa_path: default_assetto_corsa_path(),
            active_profile: None,
            lmuffb_path: PathBuf::new(),
            companion_apps: default_companion_apps(),
            companion_launch_presets: default_companion_launch_presets(),
            ui_font_scale: default_ui_font_scale(),
            classic_profile_layout: false,
            log_retention_days: default_log_retention_days(),
            lmu_launch_mode: LaunchMode::Desktop,
            input_mode: InputMode::Legacy,
            auto_start_virtual_profile: false,
            start_on_boot: false,
            start_minimized: false,
            crash_restart_attempts: default_crash_restart_attempts(),
            auto_profile_selection: false,
            last_virtual_profile: None,
            virtual_layout: Vec::new(),
            manual_virtual_actions: Vec::new(),
            workspace_virtual_layouts: Vec::new(),
            virtual_device_key: None,
            virtual_device_id: default_virtual_device_id(),
            virtual_profile_defaults: Vec::new(),
            class_profile_defaults: Vec::new(),
            workspaces: default_workspaces(),
            active_workspace_id: default_active_workspace_id(),
            global_system_actions: Vec::new(),
            workspace_clutch_settings: Vec::new(),
        }
    }
}

fn default_crash_restart_attempts() -> u8 {
    3
}

fn default_profile_workspace_id() -> String {
    LMU_WORKSPACE_ID.to_owned()
}

fn default_active_workspace_id() -> String {
    LMU_WORKSPACE_ID.to_owned()
}

fn default_workspaces() -> Vec<Workspace> {
    vec![
        Workspace {
            id: LMU_WORKSPACE_ID.to_owned(),
            name: "Le Mans Ultimate".to_owned(),
            kind: WorkspaceKind::LeMansUltimate,
        },
        Workspace {
            id: AC_WORKSPACE_ID.to_owned(),
            name: "Assetto Corsa".to_owned(),
            kind: WorkspaceKind::AssettoCorsa,
        },
    ]
}

fn ensure_builtin_workspaces(workspaces: &mut Vec<Workspace>) {
    for builtin in default_workspaces() {
        if let Some(existing) = workspaces
            .iter_mut()
            .find(|workspace| workspace.id == builtin.id)
        {
            existing.name = builtin.name;
            existing.kind = builtin.kind;
        } else {
            workspaces.push(builtin);
        }
    }
}

fn validate_workspaces(workspaces: &[Workspace], active_workspace_id: &str) -> Result<()> {
    ensure!(
        !workspaces.is_empty(),
        "At least one workspace is required."
    );
    let mut ids = BTreeSet::new();
    for workspace in workspaces {
        ensure!(
            !workspace.id.trim().is_empty() && workspace.id == workspace.id.trim(),
            "Workspace IDs must not be empty or contain outer spaces."
        );
        ensure!(
            !workspace.name.trim().is_empty(),
            "Workspace names must not be empty."
        );
        ensure!(
            workspace.name.chars().count() <= 80,
            "Workspace names must be 80 characters or shorter."
        );
        ensure!(
            ids.insert(workspace.id.to_lowercase()),
            "Workspace IDs must be unique."
        );
    }
    ensure!(
        workspaces
            .iter()
            .any(|workspace| workspace.id == active_workspace_id),
        "The active workspace no longer exists."
    );
    Ok(())
}

fn validate_workspace_name(
    name: &str,
    workspaces: &[Workspace],
    current_workspace_id: Option<&str>,
) -> Result<String> {
    let name = name.trim();
    ensure!(!name.is_empty(), "Workspace name must not be empty.");
    ensure!(
        name.chars().count() <= 80,
        "Workspace name must be 80 characters or shorter."
    );
    ensure!(
        !workspaces.iter().any(|workspace| {
            Some(workspace.id.as_str()) != current_workspace_id
                && workspace.name.eq_ignore_ascii_case(name)
        }),
        "A workspace with that name already exists."
    );
    Ok(name.to_owned())
}

fn default_ui_font_scale() -> f32 {
    1.0
}

fn default_log_retention_days() -> usize {
    5
}

fn default_virtual_device_id() -> u32 {
    1
}

fn default_companion_apps() -> Vec<CompanionApp> {
    vec![
        CompanionApp {
            name: "FFBHUB".into(),
            path: PathBuf::new(),
            enabled: true,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        },
        CompanionApp {
            name: "Crew Chief".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        },
        CompanionApp {
            name: "RaceLab".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        },
        CompanionApp {
            name: "SteamVR".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: vec![LaunchMode::Vr],
        },
        CompanionApp {
            name: "GoFast".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        },
        CompanionApp {
            name: "SimHub".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        },
        CompanionApp {
            name: "OBS Studio".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        },
    ]
}

fn default_companion_launch_presets() -> Vec<CompanionLaunchPreset> {
    vec![
        CompanionLaunchPreset {
            id: "race".into(),
            name: "Race".into(),
            launch_mode: LmuLaunchPreset::Desktop,
            companion_apps: vec![
                "FFBHUB".into(),
                "Crew Chief".into(),
                "RaceLab".into(),
                "GoFast".into(),
            ],
            auto_enable_remapping: true,
        },
        CompanionLaunchPreset {
            id: "practice".into(),
            name: "Practice".into(),
            launch_mode: LmuLaunchPreset::Desktop,
            companion_apps: vec!["FFBHUB".into(), "GoFast".into(), "SimHub".into()],
            auto_enable_remapping: true,
        },
        CompanionLaunchPreset {
            id: "vr".into(),
            name: "VR".into(),
            launch_mode: LmuLaunchPreset::SteamVr,
            companion_apps: vec!["FFBHUB".into(), "RaceLab".into(), "SteamVR".into()],
            auto_enable_remapping: true,
        },
        CompanionLaunchPreset {
            id: "streaming".into(),
            name: "Streaming".into(),
            launch_mode: LmuLaunchPreset::Desktop,
            companion_apps: vec![
                "FFBHUB".into(),
                "Crew Chief".into(),
                "SimHub".into(),
                "OBS Studio".into(),
            ],
            auto_enable_remapping: true,
        },
    ]
}

fn ensure_builtin_companion_apps(apps: &mut Vec<CompanionApp>) {
    if !apps
        .iter()
        .any(|app| app.name.trim().eq_ignore_ascii_case("FFBHUB"))
        && let Some(legacy) = apps
            .iter_mut()
            .find(|app| app.name.trim().eq_ignore_ascii_case("LMUFFB"))
    {
        legacy.name = "FFBHUB".into();
    }
    for default in default_companion_apps() {
        if !apps
            .iter()
            .any(|app| app.name.trim().eq_ignore_ascii_case(&default.name))
        {
            apps.push(default);
        }
    }
}

pub struct Store {
    root: PathBuf,
    launcher_root: PathBuf,
    pub settings: Settings,
}

impl Store {
    pub fn open() -> Result<Self> {
        if let Some(root) = std::env::var_os("LMUKIT_DATA_DIR") {
            return Self::open_at(PathBuf::from(root));
        }
        // Keep the legacy application-data identity so the product rename does
        // not make existing settings, profiles, wheels, or backups disappear.
        let dirs = ProjectDirs::from("app", "LMUKit", "LMUKit")
            .context("could not determine Pivot's application-data directory")?;
        let base_dirs = BaseDirs::new()
            .context("could not determine Pivot's local application-data directory")?;
        Self::open_at_with_launcher_root(
            dirs.data_local_dir().to_path_buf(),
            base_dirs.data_local_dir().join("Pivot"),
        )
    }

    pub fn open_at(root: PathBuf) -> Result<Self> {
        Self::open_at_with_launcher_root(root.clone(), root)
    }

    fn open_at_with_launcher_root(root: PathBuf, launcher_root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("profiles"))?;
        fs::create_dir_all(root.join("backups"))?;
        fs::create_dir_all(root.join("wheels"))?;
        let settings_path = root.join("settings.json");
        let mut settings = if settings_path.exists() {
            serde_json::from_slice(&fs::read(&settings_path)?)
                .context("Pivot's settings file is invalid")?
        } else {
            Settings::default()
        };
        if settings.lmu_settings_path.as_os_str().is_empty() {
            settings.lmu_settings_path = settings.lmu_config_path.with_file_name("Settings.JSON");
        }
        if !(0.85..=1.4).contains(&settings.ui_font_scale) {
            settings.ui_font_scale = default_ui_font_scale();
        }
        if !(1..=30).contains(&settings.log_retention_days) {
            settings.log_retention_days = default_log_retention_days();
        }
        if settings.crash_restart_attempts > 10 {
            settings.crash_restart_attempts = default_crash_restart_attempts();
        }
        ensure_builtin_companion_apps(&mut settings.companion_apps);
        ensure_builtin_workspaces(&mut settings.workspaces);
        if !settings
            .workspaces
            .iter()
            .any(|workspace| workspace.id == settings.active_workspace_id)
        {
            settings.active_workspace_id = default_active_workspace_id();
        }
        validate_workspaces(&settings.workspaces, &settings.active_workspace_id)?;
        if !settings.lmuffb_path.as_os_str().is_empty()
            && let Some(ffbhub) = settings
                .companion_apps
                .iter_mut()
                .find(|app| app.name == "FFBHUB")
        {
            ffbhub.path = std::mem::take(&mut settings.lmuffb_path);
            ffbhub.enabled = true;
        }
        let mut store = Self {
            root,
            launcher_root,
            settings,
        };
        store.migrate_innovative_class_tags()?;
        store.migrate_profile_wheels()?;
        store.migrate_class_profile_defaults()?;
        Ok(store)
    }

    pub fn save_settings(&self) -> Result<()> {
        validate_companion_launch_presets(&self.settings.companion_launch_presets)?;
        validate_virtual_layout(&self.settings.virtual_layout)?;
        validate_manual_virtual_actions(
            &self.settings.virtual_layout,
            &self.settings.manual_virtual_actions,
        )?;
        validate_workspace_virtual_layouts(
            &self.settings.workspace_virtual_layouts,
            &self.settings.workspaces,
        )?;
        validate_system_action_bindings(&self.settings.global_system_actions)?;
        validate_workspace_clutch_settings(
            &self.settings.workspace_clutch_settings,
            &self.settings.workspaces,
        )?;
        self.validate_virtual_profile_defaults()?;
        ensure!(
            (1..=16).contains(&self.settings.virtual_device_id),
            "Virtual device ID must be between 1 and 16."
        );
        ensure!(
            (1..=30).contains(&self.settings.log_retention_days),
            "Log retention must be between 1 and 30 days."
        );
        validate_workspaces(
            &self.settings.workspaces,
            &self.settings.active_workspace_id,
        )?;
        write_json(&self.root.join("settings.json"), &self.settings)
    }

    pub fn lmu_session_history(&self) -> Result<Vec<LmuSessionSummary>> {
        let path = self.root.join("lmu-session-history.json");
        if !path.is_file() {
            return Ok(Vec::new());
        }
        serde_json::from_slice(&fs::read(path)?).context("could not read LMU session history")
    }

    pub fn append_lmu_session_summary(&self, summary: LmuSessionSummary) -> Result<()> {
        let mut history = self.lmu_session_history()?;
        history.insert(0, summary);
        history.truncate(20);
        write_json(&self.root.join("lmu-session-history.json"), &history)
            .context("could not save LMU session history")
    }

    pub fn workspaces(&self) -> &[Workspace] {
        &self.settings.workspaces
    }

    pub fn workspace_clutch_settings(
        &self,
        workspace_id: &str,
    ) -> Option<&WorkspaceClutchSettings> {
        self.settings
            .workspace_clutch_settings
            .iter()
            .find(|entry| entry.workspace_id == workspace_id)
    }

    pub fn set_workspace_clutch_settings(
        &mut self,
        settings: WorkspaceClutchSettings,
    ) -> Result<()> {
        ensure!(
            self.settings
                .workspaces
                .iter()
                .any(|workspace| workspace.id == settings.workspace_id),
            "That workspace no longer exists."
        );
        ensure!(
            settings.shared_bite_point_percent <= 100,
            "Shared bite point must be between 0% and 100%."
        );
        for profile in self
            .profiles()?
            .into_iter()
            .filter(|profile| profile.workspace_id == settings.workspace_id)
        {
            if let Some(mapping) = profile.virtual_mapping
                && mapping.clutch.is_some()
                && mapping
                    .analog_axes
                    .iter()
                    .any(|analog| analog.virtual_axis == settings.virtual_axis)
            {
                bail!(
                    "Profile '{}' already uses that vJoy axis for another analog mapping.",
                    profile.name
                );
            }
        }
        self.settings
            .workspace_clutch_settings
            .retain(|entry| entry.workspace_id != settings.workspace_id);
        self.settings.workspace_clutch_settings.push(settings);
        self.settings
            .workspace_clutch_settings
            .sort_by(|left, right| left.workspace_id.cmp(&right.workspace_id));
        self.save_settings()
    }

    pub fn active_workspace(&self) -> &Workspace {
        self.settings
            .workspaces
            .iter()
            .find(|workspace| workspace.id == self.settings.active_workspace_id)
            .expect("active workspace is validated when the store opens")
    }

    pub fn virtual_layout(&self) -> &[VirtualLayoutEntry] {
        self.virtual_layout_for_workspace(&self.settings.active_workspace_id)
    }

    pub fn virtual_layout_for_workspace(&self, workspace_id: &str) -> &[VirtualLayoutEntry] {
        if workspace_id == LMU_WORKSPACE_ID {
            &self.settings.virtual_layout
        } else {
            self.settings
                .workspace_virtual_layouts
                .iter()
                .find(|entry| entry.workspace_id == workspace_id)
                .map(|entry| entry.layout.as_slice())
                .unwrap_or_default()
        }
    }

    fn active_virtual_layout_mut(&mut self) -> (&mut Vec<VirtualLayoutEntry>, &mut Vec<String>) {
        if self.settings.active_workspace_id == LMU_WORKSPACE_ID {
            return (
                &mut self.settings.virtual_layout,
                &mut self.settings.manual_virtual_actions,
            );
        }
        let workspace_id = self.settings.active_workspace_id.clone();
        let index = self
            .settings
            .workspace_virtual_layouts
            .iter()
            .position(|entry| entry.workspace_id == workspace_id)
            .unwrap_or_else(|| {
                self.settings
                    .workspace_virtual_layouts
                    .push(WorkspaceVirtualLayout {
                        workspace_id,
                        layout: Vec::new(),
                        manual_actions: Vec::new(),
                    });
                self.settings.workspace_virtual_layouts.len() - 1
            });
        let entry = &mut self.settings.workspace_virtual_layouts[index];
        (&mut entry.layout, &mut entry.manual_actions)
    }

    fn manual_virtual_action_names(&self) -> &[String] {
        if self.settings.active_workspace_id == LMU_WORKSPACE_ID {
            &self.settings.manual_virtual_actions
        } else {
            self.settings
                .workspace_virtual_layouts
                .iter()
                .find(|entry| entry.workspace_id == self.settings.active_workspace_id)
                .map(|entry| entry.manual_actions.as_slice())
                .unwrap_or_default()
        }
    }

    pub fn set_active_workspace(&mut self, workspace_id: &str) -> Result<()> {
        let workspace = self
            .settings
            .workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id)
            .context("That workspace no longer exists.")?;
        self.settings.active_workspace_id = workspace_id.to_owned();
        if workspace.kind != WorkspaceKind::LeMansUltimate {
            self.settings.input_mode = InputMode::Virtual;
        }
        self.save_settings()
    }

    pub fn create_workspace(&mut self, name: &str) -> Result<Workspace> {
        let name = validate_workspace_name(name, &self.settings.workspaces, None)?;
        let workspace = Workspace {
            id: format!("workspace-{}", Uuid::new_v4()),
            name,
            kind: WorkspaceKind::Generic,
        };
        self.settings.workspaces.push(workspace.clone());
        self.settings.active_workspace_id = workspace.id.clone();
        self.settings.input_mode = InputMode::Virtual;
        self.save_settings()?;
        Ok(workspace)
    }

    pub fn validate_new_workspace(&self, name: &str) -> Result<()> {
        validate_workspace_name(name, &self.settings.workspaces, None).map(|_| ())
    }

    pub fn rename_workspace(&mut self, workspace_id: &str, name: &str) -> Result<Workspace> {
        let index = self
            .settings
            .workspaces
            .iter()
            .position(|workspace| workspace.id == workspace_id)
            .context("That workspace no longer exists.")?;
        ensure!(
            self.settings.workspaces[index].kind == WorkspaceKind::Generic,
            "Built-in workspaces cannot be renamed."
        );
        let name = validate_workspace_name(name, &self.settings.workspaces, Some(workspace_id))?;
        self.settings.workspaces[index].name = name;
        let workspace = self.settings.workspaces[index].clone();
        self.save_settings()?;
        Ok(workspace)
    }

    pub fn delete_workspace(&mut self, workspace_id: &str) -> Result<()> {
        self.validate_workspace_deletion(workspace_id)?;
        let was_active = self.settings.active_workspace_id == workspace_id;
        self.settings
            .workspaces
            .retain(|candidate| candidate.id != workspace_id);
        self.settings
            .workspace_virtual_layouts
            .retain(|entry| entry.workspace_id != workspace_id);
        self.settings
            .workspace_clutch_settings
            .retain(|entry| entry.workspace_id != workspace_id);
        self.settings
            .class_profile_defaults
            .retain(|entry| entry.workspace_id != workspace_id);
        if was_active {
            self.settings.active_workspace_id = default_active_workspace_id();
        }
        self.save_settings()
    }

    pub fn validate_workspace_deletion(&self, workspace_id: &str) -> Result<()> {
        let workspace = self
            .settings
            .workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id)
            .cloned()
            .context("That workspace no longer exists.")?;
        ensure!(
            workspace.kind == WorkspaceKind::Generic,
            "Built-in workspaces cannot be deleted."
        );
        ensure!(
            !self
                .profiles()?
                .iter()
                .any(|profile| profile.workspace_id == workspace_id),
            "Delete this workspace's profiles before deleting it."
        );
        Ok(())
    }

    pub fn set_virtual_profile_default(
        &mut self,
        profile_id: Uuid,
        class_tag: String,
    ) -> Result<()> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let requested = class_tag.trim();
        let class_tag = profile
            .class_tags
            .iter()
            .find(|tag| tag.eq_ignore_ascii_case(requested))
            .cloned()
            .with_context(|| format!("This profile is not tagged for the {requested} class."))?;
        self.settings.class_profile_defaults.retain(|entry| {
            entry.workspace_id != profile.workspace_id
                || !entry.class_tag.eq_ignore_ascii_case(&class_tag)
        });
        self.settings
            .class_profile_defaults
            .push(ClassProfileDefault {
                workspace_id: profile.workspace_id,
                class_tag,
                profile_id,
            });
        self.sort_class_profile_defaults();
        self.save_settings()
    }

    pub fn clear_virtual_profile_default(&mut self, class_tag: String) -> Result<()> {
        let before = self.settings.class_profile_defaults.len();
        self.settings.class_profile_defaults.retain(|entry| {
            entry.workspace_id != self.settings.active_workspace_id
                || !entry.class_tag.eq_ignore_ascii_case(class_tag.trim())
        });
        ensure!(
            self.settings.class_profile_defaults.len() != before,
            "That default assignment no longer exists."
        );
        self.save_settings()
    }

    pub fn resolve_virtual_profile(&self, class_tag: &str) -> Result<Option<Profile>> {
        let profiles = self.profiles()?;
        let selected = self.settings.class_profile_defaults.iter().find(|entry| {
            entry.workspace_id == self.settings.active_workspace_id
                && entry.class_tag.eq_ignore_ascii_case(class_tag.trim())
        });
        Ok(selected.and_then(|entry| {
            profiles
                .iter()
                .find(|profile| profile.id == entry.profile_id)
                .cloned()
        }))
    }

    fn validate_virtual_profile_defaults(&self) -> Result<()> {
        let profiles = self.profiles()?;
        let wheels = self.wheels()?;
        let mut scopes = BTreeSet::new();
        for entry in &self.settings.virtual_profile_defaults {
            ensure!(
                wheels.iter().any(|wheel| wheel.id == entry.wheel_id),
                "A virtual profile default references a missing wheel."
            );
            let profile = profiles
                .iter()
                .find(|profile| profile.id == entry.profile_id)
                .context("A virtual profile default references a missing profile.")?;
            ensure!(
                profile.wheel_id == Some(entry.wheel_id),
                "A virtual profile default references a profile assigned to another wheel."
            );
            if let Some(class_tag) = &entry.class_tag {
                ensure!(
                    profile
                        .class_tags
                        .iter()
                        .any(|tag| tag.eq_ignore_ascii_case(class_tag)),
                    "A virtual profile default references a class missing from its profile."
                );
            }
            ensure!(
                scopes.insert((
                    entry.wheel_id,
                    entry.class_tag.as_deref().map(str::to_lowercase)
                )),
                "Only one default profile may be assigned per wheel and class."
            );
        }
        let mut class_scopes = BTreeSet::new();
        for entry in &self.settings.class_profile_defaults {
            let profile = profiles
                .iter()
                .find(|profile| profile.id == entry.profile_id)
                .context("A class profile default references a missing profile.")?;
            ensure!(
                profile.workspace_id == entry.workspace_id,
                "A class profile default references a profile in another workspace."
            );
            ensure!(
                profile
                    .class_tags
                    .iter()
                    .any(|tag| tag.eq_ignore_ascii_case(&entry.class_tag)),
                "A class profile default references a class missing from its profile."
            );
            ensure!(
                class_scopes.insert((entry.workspace_id.clone(), entry.class_tag.to_lowercase())),
                "Only one default profile may be assigned per workspace and class."
            );
        }
        Ok(())
    }

    fn sort_class_profile_defaults(&mut self) {
        self.settings.class_profile_defaults.sort_by(|left, right| {
            (left.workspace_id.as_str(), left.class_tag.to_lowercase())
                .cmp(&(right.workspace_id.as_str(), right.class_tag.to_lowercase()))
        });
    }

    pub fn set_profile_virtual_mapping(
        &self,
        profile_id: Uuid,
        mapping: Option<VirtualProfileMapping>,
    ) -> Result<()> {
        let mut profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        if let Some(mapping) = &mapping {
            validate_virtual_mapping(
                mapping,
                self.virtual_layout_for_workspace(&profile.workspace_id),
            )?;
            if mapping.clutch.is_some()
                && let Some(workspace) = self.workspace_clutch_settings(&profile.workspace_id)
            {
                ensure!(
                    !mapping
                        .analog_axes
                        .iter()
                        .any(|analog| analog.virtual_axis == workspace.virtual_axis),
                    "The clutch and another analog mapping cannot write the same vJoy axis."
                );
            }
        }
        profile.virtual_mapping = mapping;
        self.save_profile_metadata(&profile)
    }

    pub fn virtual_button_conflicts(
        &self,
        profile_id: Uuid,
        proposed: &VirtualButtonMapping,
    ) -> Result<Vec<String>> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        Ok(profile
            .virtual_mapping
            .as_ref()
            .map(|mapping| {
                mapping
                    .buttons
                    .iter()
                    .filter(|entry| same_virtual_button_control(entry, proposed))
                    .filter(|entry| entry.logical_action != proposed.logical_action)
                    .map(|entry| entry.logical_action.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn assign_profile_virtual_button(
        &self,
        profile_id: Uuid,
        proposed: VirtualButtonMapping,
        conflict_resolution: VirtualButtonConflictResolution,
    ) -> Result<VirtualProfileMapping> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let mut mapping = profile.virtual_mapping.unwrap_or_default();
        apply_virtual_button_mapping(&mut mapping, &proposed, conflict_resolution)?;
        self.set_profile_virtual_mapping(profile_id, Some(mapping.clone()))?;
        Ok(mapping)
    }

    pub fn configure_profile_virtual_button_hold(
        &self,
        profile_id: Uuid,
        proposed: VirtualButtonMapping,
    ) -> Result<VirtualProfileMapping> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let mut mapping = profile.virtual_mapping.unwrap_or_default();
        let matching_index = mapping
            .buttons
            .iter()
            .position(|entry| {
                same_virtual_button_control(entry, &proposed)
                    && entry.logical_action == proposed.logical_action
            })
            .context("That physical button mapping no longer exists.")?;
        if proposed.hold.is_some() {
            ensure!(
                mapping
                    .buttons
                    .iter()
                    .filter(|entry| same_virtual_button_control(entry, &proposed))
                    .count()
                    == 1,
                "A hold-enabled control cannot trigger multiple press actions. Remove the other actions or replace the mapping first."
            );
        }
        mapping.buttons[matching_index].hold = proposed.hold;
        self.set_profile_virtual_mapping(profile_id, Some(mapping.clone()))?;
        Ok(mapping)
    }

    pub fn assign_wheel_virtual_button(
        &self,
        profile_id: Uuid,
        proposed: VirtualButtonMapping,
        conflict_resolution: VirtualButtonConflictResolution,
        replace_existing_action: bool,
    ) -> Result<(VirtualProfileMapping, usize)> {
        let source = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let wheel_id = source
            .wheel_id
            .context("Assign this profile to a wheel before sharing its controls.")?;
        let workspace_id = source.workspace_id.clone();
        let layout = self.virtual_layout_for_workspace(&workspace_id);
        let profiles = self
            .profiles()?
            .into_iter()
            .filter(|profile| {
                profile.workspace_id == workspace_id && profile.wheel_id == Some(wheel_id)
            })
            .map(|mut profile| {
                let mut mapping = profile.virtual_mapping.take().unwrap_or_default();
                if replace_existing_action {
                    mapping
                        .buttons
                        .retain(|entry| entry.logical_action != proposed.logical_action);
                }
                apply_virtual_button_mapping(&mut mapping, &proposed, conflict_resolution)?;
                validate_virtual_mapping(&mapping, layout)?;
                profile.virtual_mapping = Some(mapping);
                Ok(profile)
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(!profiles.is_empty(), "No profiles use that wheel.");
        let selected_mapping = profiles
            .iter()
            .find(|profile| profile.id == profile_id)
            .and_then(|profile| profile.virtual_mapping.clone())
            .context("The selected profile was not included in the wheel update.")?;
        for profile in &profiles {
            self.save_profile_metadata(profile)?;
        }
        Ok((selected_mapping, profiles.len()))
    }

    pub fn set_profile_system_actions(
        &self,
        profile_id: Uuid,
        actions: Vec<SystemActionBinding>,
    ) -> Result<VirtualProfileMapping> {
        validate_system_action_bindings(&actions)?;
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let mut mapping = profile.virtual_mapping.unwrap_or_default();
        mapping.system_actions = actions;
        self.set_profile_virtual_mapping(profile_id, Some(mapping.clone()))?;
        Ok(mapping)
    }

    pub fn set_profile_clutch_mapping(
        &self,
        profile_id: Uuid,
        clutch: Option<VirtualClutchMapping>,
    ) -> Result<VirtualProfileMapping> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let mut mapping = profile.virtual_mapping.unwrap_or_default();
        mapping.clutch = clutch;
        self.set_profile_virtual_mapping(profile_id, Some(mapping.clone()))?;
        Ok(mapping)
    }

    pub fn set_profile_analog_axes(
        &self,
        profile_id: Uuid,
        analog_axes: Vec<VirtualAnalogAxisMapping>,
    ) -> Result<VirtualProfileMapping> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let mut mapping = profile.virtual_mapping.unwrap_or_default();
        mapping.analog_axes = analog_axes;
        self.set_profile_virtual_mapping(profile_id, Some(mapping.clone()))?;
        Ok(mapping)
    }

    pub fn set_global_system_actions(&mut self, actions: Vec<SystemActionBinding>) -> Result<()> {
        validate_system_action_bindings(&actions)?;
        self.settings.global_system_actions = actions;
        self.save_settings()
    }

    pub fn import_profile_virtual_mapping(
        &self,
        profile_id: Uuid,
    ) -> Result<VirtualMappingImportReport> {
        let profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let document = self.load_profile_document(&profile)?;
        let layout = self
            .virtual_layout_for_workspace(&profile.workspace_id)
            .iter()
            .map(|entry| {
                (
                    entry.logical_action.to_lowercase(),
                    entry.logical_action.clone(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        ensure!(
            !layout.is_empty(),
            "Set up and save this workspace's virtual-button layout before importing profile buttons."
        );

        let mut report = VirtualMappingImportReport {
            mapping: profile.virtual_mapping.unwrap_or_default(),
            ..Default::default()
        };
        let existing_sources = report
            .mapping
            .buttons
            .iter()
            .map(|entry| {
                (
                    entry.device_id.clone(),
                    entry.physical_button,
                    entry
                        .modifiers
                        .iter()
                        .map(|modifier| (modifier.device_id.clone(), modifier.physical_button))
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<BTreeSet<_>>();
        let mut candidates = BTreeMap::<(String, String, u32), BTreeSet<String>>::new();

        for binding in Self::bindings_from_document(&document) {
            if binding.input_id < 32 {
                report.skipped_non_button += 1;
                continue;
            }
            let Ok(physical_button) = u32::try_from(binding.input_id - 31) else {
                report.skipped_non_button += 1;
                continue;
            };
            if physical_button > 128 {
                report.skipped_non_button += 1;
                continue;
            }
            let Some(logical_action) = layout.get(&binding.action.to_lowercase()).cloned() else {
                report.skipped_without_virtual_action += 1;
                continue;
            };
            if self.settings.virtual_device_key.as_deref() == Some(binding.device.as_str()) {
                continue;
            }
            let Some((device_id, device_name)) =
                device_hardware_identity(&document, &binding.device)
            else {
                report.skipped_unknown_device += 1;
                continue;
            };
            if device_name.to_lowercase().contains("vjoy") {
                continue;
            }
            candidates
                .entry((device_id, device_name, physical_button))
                .or_default()
                .insert(logical_action);
        }

        for ((device_id, device_name, physical_button), actions) in candidates {
            if existing_sources.contains(&(device_id.clone(), physical_button, Vec::new())) {
                report.already_mapped += 1;
                continue;
            }
            if actions.len() != 1 {
                report.conflicting_controls += 1;
                continue;
            }
            report.mapping.buttons.push(VirtualButtonMapping {
                device_id,
                device_name,
                physical_button,
                modifiers: Vec::new(),
                logical_action: actions.into_iter().next().expect("one action"),
                hold: None,
            });
            report.added += 1;
        }
        report.mapping.buttons.sort_by(|left, right| {
            left.logical_action
                .to_lowercase()
                .cmp(&right.logical_action.to_lowercase())
                .then_with(|| left.device_id.cmp(&right.device_id))
                .then_with(|| left.physical_button.cmp(&right.physical_button))
        });
        let saved = (!report.mapping.buttons.is_empty()).then_some(report.mapping.clone());
        self.set_profile_virtual_mapping(profile_id, saved)?;
        Ok(report)
    }

    pub fn load_lmu_settings_document(&self) -> Result<serde_json::Value> {
        let path = &self.settings.lmu_settings_path;
        let document: serde_json::Value = serde_json::from_slice(
            &fs::read(path).with_context(|| format!("could not read {}", path.display()))?,
        )
        .with_context(|| format!("{} is not valid JSON", path.display()))?;
        if !document.is_object() {
            bail!("{} does not contain a JSON object", path.display());
        }
        Ok(document)
    }

    pub fn save_lmu_settings_document(&self, document: &serde_json::Value) -> Result<PathBuf> {
        if !document.is_object() {
            bail!("LMU settings must contain a JSON object.");
        }
        let destination = &self.settings.lmu_settings_path;
        if !destination.is_file() {
            bail!(
                "No LMU Settings.JSON was found at {}",
                destination.display()
            );
        }
        let parent = destination
            .parent()
            .context("LMU Settings.JSON path has no parent directory")?;
        let backup = self
            .root
            .join("backups")
            .join(format!("settings-{}.json", unix_time()?));
        fs::copy(destination, &backup).context("could not back up LMU's Settings.JSON")?;

        let staged = parent.join(".lmukit-settings.tmp");
        fs::write(&staged, serde_json::to_vec_pretty(document)?)
            .context("could not stage LMU's edited settings")?;
        if let Err(error) = replace_file(&staged, destination) {
            let _ = fs::copy(&backup, destination);
            return Err(error).context("could not save LMU's Settings.JSON");
        }
        Ok(backup)
    }

    pub fn companion_launch_option(&self, pivot_exe: &Path) -> Result<String> {
        let launcher = self.companion_launcher_path();
        self.write_companion_launcher(pivot_exe, &launcher)?;
        Ok(format!("cmd /c \"\"{}\" %command%\"", launcher.display()))
    }

    /// Builds a validated direct launch plan using LMU's protected launcher.
    /// SteamVR is omitted from the OpenXR preset even if it is enabled for VR.
    pub fn lmu_launch_plan(&self, preset: LmuLaunchPreset) -> Result<LmuLaunchPlan> {
        self.lmu_launch_plan_for_apps(preset, None)
    }

    /// Builds a direct launch plan for an optional named preset. Named presets
    /// may contain unconfigured starter apps; those are reported separately so
    /// one missing optional helper does not prevent LMU from starting.
    pub fn lmu_launch_plan_for_apps(
        &self,
        preset: LmuLaunchPreset,
        companion_names: Option<&[String]>,
    ) -> Result<LmuLaunchPlan> {
        let mode = preset.companion_mode();
        let selected = self
            .settings
            .companion_apps
            .iter()
            .enumerate()
            .filter(|(_, app)| {
                let selected = companion_names.map_or_else(
                    || app.launches_in(mode),
                    |names| {
                        names
                            .iter()
                            .any(|name| name.trim().eq_ignore_ascii_case(app.name.trim()))
                            && app.launch_modes.contains(&mode)
                    },
                );
                selected
                    && !(preset == LmuLaunchPreset::OpenXr
                        && app.name.trim().eq_ignore_ascii_case("SteamVR"))
            })
            .collect::<Vec<_>>();
        let configured = selected
            .iter()
            .filter(|(_, app)| companion_names.is_none() || app.path.is_file())
            .copied()
            .collect::<Vec<_>>();
        let selected_indices = configured
            .iter()
            .map(|(index, _)| *index)
            .collect::<BTreeSet<_>>();
        let issues = validate_companion_apps_where(&self.settings.companion_apps, |index, _| {
            selected_indices.contains(&index)
        });
        if !issues.is_empty() {
            bail!(
                "Companion app setup is invalid: {}",
                issues
                    .iter()
                    .map(|issue| format!("app {}: {}", issue.index + 1, issue.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
        }

        let user_data = self
            .settings
            .lmu_config_path
            .ancestors()
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case("UserData"))
            })
            .context(
                "The LMU bindings path is not inside an LMU UserData folder. Choose the game's direct input.json in Settings.",
            )?;
        let install_root = user_data
            .parent()
            .context("The LMU UserData folder has no installation parent.")?;
        let launcher = install_root.join("start_protected_game.exe");
        ensure!(
            launcher.is_file(),
            "LMU's protected launcher was not found at {}. Check the LMU bindings path in Settings.",
            launcher.display()
        );

        Ok(LmuLaunchPlan {
            launcher,
            argument: preset.argument(),
            companion_apps: configured
                .into_iter()
                .map(|(_, app)| LmuCompanionLaunch {
                    name: app.name.clone(),
                    path: app.path.clone(),
                    close_with_lmu: app.close_with_lmu,
                    force_close_with_lmu: app.force_close_with_lmu,
                })
                .collect(),
            unavailable_companion_apps: selected
                .into_iter()
                .filter(|(_, app)| companion_names.is_some() && !app.path.is_file())
                .map(|(_, app)| app.name.clone())
                .collect(),
        })
    }

    pub fn refresh_companion_launcher_if_exists(&self, pivot_exe: &Path) -> Result<bool> {
        let launchers = [
            self.companion_launcher_path(),
            self.legacy_companion_launcher_path(),
        ];
        let mut refreshed = false;
        for launcher in launchers {
            if launcher.is_file() {
                self.write_companion_launcher(pivot_exe, &launcher)?;
                refreshed = true;
            }
        }
        Ok(refreshed)
    }

    fn companion_launcher_path(&self) -> PathBuf {
        self.launcher_root.join("launch-lmu-with-companions.cmd")
    }

    fn legacy_companion_launcher_path(&self) -> PathBuf {
        // Keep an existing launcher working until the user copies the new
        // Pivot-named Steam command once.
        self.root.join("launch-lmu-with-companions.cmd")
    }

    fn write_companion_launcher(&self, pivot_exe: &Path, launcher: &Path) -> Result<()> {
        if !pivot_exe.is_file() {
            bail!(
                "Pivot's executable could not be found at {}",
                pivot_exe.display()
            );
        }
        let issues = validate_companion_apps_for_mode(
            &self.settings.companion_apps,
            self.settings.lmu_launch_mode,
        );
        if !issues.is_empty() {
            bail!(
                "Companion app setup is invalid: {}",
                issues
                    .iter()
                    .map(|issue| format!("app {}: {}", issue.index + 1, issue.message))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
        }
        let pivot = batch_path(pivot_exe);
        let pivot_working_dir = batch_path(
            pivot_exe
                .parent()
                .context("Pivot's executable has no parent directory")?,
        );
        let mut script = format!(
            "@echo off\r\n\
             tasklist /FI \"IMAGENAME eq Pivot.exe\" 2>NUL | find /I \"Pivot.exe\" >NUL\r\n\
             if errorlevel 1 (\r\n\
               tasklist /FI \"IMAGENAME eq lmukit.exe\" 2>NUL | find /I \"lmukit.exe\" >NUL\r\n\
             )\r\n\
             if errorlevel 1 start \"\" /D \"{pivot_working_dir}\" \"{pivot}\"\r\n"
        );
        let selected_apps = self
            .settings
            .companion_apps
            .iter()
            .filter(|app| app.launches_in(self.settings.lmu_launch_mode))
            .collect::<Vec<_>>();
        for (index, app) in selected_apps.iter().enumerate() {
            let executable = app
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .context("a companion app has no usable executable name")?;
            let path = batch_path(&app.path);
            let working_dir = batch_path(
                app.path
                    .parent()
                    .context("a companion app has no parent directory")?,
            );
            if app.close_with_lmu {
                script.push_str(&format!("set \"PIVOT_STARTED_{index}=\"\r\n"));
            }
            script.push_str(&format!(
                "tasklist /FI \"IMAGENAME eq {executable}\" 2>NUL | find /I \"{executable}\" >NUL\r\n\
                 if errorlevel 1 (\r\n\
                   start \"\" /D \"{working_dir}\" \"{path}\"\r\n{}\
                 )\r\n",
                if app.close_with_lmu {
                    format!("  set \"PIVOT_STARTED_{index}=1\"\r\n")
                } else {
                    String::new()
                }
            ));
        }
        let steam_vr_enabled = self.settings.companion_apps.iter().any(|app| {
            app.launches_in(LaunchMode::Vr) && app.name.trim().eq_ignore_ascii_case("SteamVR")
        });
        let close_helpers = selected_apps.iter().any(|app| app.close_with_lmu);
        script.push_str(match (self.settings.lmu_launch_mode, close_helpers) {
            (LaunchMode::Desktop, false) => "%*\r\n",
            (LaunchMode::Desktop, true) => "start \"\" %*\r\n",
            (LaunchMode::Vr, false) if steam_vr_enabled => "%* +VR\r\n",
            (LaunchMode::Vr, true) if steam_vr_enabled => "start \"\" %* +VR\r\n",
            (LaunchMode::Vr, false) => "%* +XR\r\n",
            (LaunchMode::Vr, true) => "start \"\" %* +XR\r\n",
        });
        if close_helpers {
            script.push_str(
                "set /A PIVOT_LMU_WAIT=0\r\n\
                 :PIVOT_WAIT_FOR_LMU_START\r\n\
                 tasklist /FI \"IMAGENAME eq Le Mans Ultimate.exe\" 2>NUL | find /I \"Le Mans Ultimate.exe\" >NUL\r\n\
                 if not errorlevel 1 goto PIVOT_WAIT_FOR_LMU_EXIT\r\n\
                 set /A PIVOT_LMU_WAIT+=1\r\n\
                 if %PIVOT_LMU_WAIT% GEQ 120 goto PIVOT_LAUNCHER_END\r\n\
                 timeout /T 1 /NOBREAK >NUL\r\n\
                 goto PIVOT_WAIT_FOR_LMU_START\r\n\
                 :PIVOT_WAIT_FOR_LMU_EXIT\r\n\
                 set /A PIVOT_LMU_MISSING=0\r\n\
                 :PIVOT_CHECK_LMU_EXIT\r\n\
                 timeout /T 1 /NOBREAK >NUL\r\n\
                 tasklist /FI \"IMAGENAME eq Le Mans Ultimate.exe\" 2>NUL | find /I \"Le Mans Ultimate.exe\" >NUL\r\n\
                 if not errorlevel 1 set /A PIVOT_LMU_MISSING=0\r\n\
                 if not errorlevel 1 goto PIVOT_CHECK_LMU_EXIT\r\n\
                 set /A PIVOT_LMU_MISSING+=1\r\n\
                 if %PIVOT_LMU_MISSING% LSS 3 goto PIVOT_CHECK_LMU_EXIT\r\n",
            );
            for (index, app) in selected_apps.iter().enumerate() {
                if !app.close_with_lmu {
                    continue;
                }
                let executable = app
                    .path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .context("a companion app has no usable executable name")?;
                let process_name = app
                    .path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .context("a companion app has no usable process name")?
                    .replace('\'', "''");
                script.push_str(&format!(
                    "if defined PIVOT_STARTED_{index} powershell.exe -NoProfile -NonInteractive -Command \"Get-Process -Name '{process_name}' -ErrorAction SilentlyContinue ^| ForEach-Object {{ $_.CloseMainWindow^(^) ^| Out-Null }}\" >NUL 2>&1\r\n"
                ));
                if app.force_close_with_lmu {
                    script.push_str(&format!(
                        "if defined PIVOT_STARTED_{index} timeout /T 5 /NOBREAK >NUL\r\n\
                         if defined PIVOT_STARTED_{index} tasklist /FI \"IMAGENAME eq {executable}\" 2>NUL | find /I \"{executable}\" >NUL && taskkill /IM \"{executable}\" /T /F >NUL 2>&1\r\n"
                    ));
                }
            }
            script.push_str(":PIVOT_LAUNCHER_END\r\n");
        }
        let launcher_parent = launcher
            .parent()
            .context("the companion launcher has no parent directory")?;
        fs::create_dir_all(launcher_parent)
            .context("could not create Pivot's launcher directory")?;
        let staged = launcher_parent.join(".launch-lmu-with-companions.tmp");
        fs::write(&staged, script).context("could not stage the companion launcher")?;
        if let Err(error) = replace_file(&staged, launcher) {
            let _ = fs::remove_file(&staged);
            return Err(error).context("could not refresh the companion launcher");
        }
        Ok(())
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.clone()
    }

    pub fn export_portable_bundle(&self, destination: &Path) -> Result<()> {
        ensure!(
            destination
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip")),
            "Choose a .zip filename for the Pivot backup."
        );
        let parent = destination
            .parent()
            .context("the Pivot backup has no parent directory")?;
        fs::create_dir_all(parent).context("could not create the backup destination")?;
        let staged = destination.with_extension("zip.tmp");
        if staged.exists() {
            fs::remove_file(&staged).context("could not replace a previous staged backup")?;
        }

        let result = (|| -> Result<()> {
            let file = File::create(&staged).context("could not create the Pivot backup")?;
            let mut archive = ZipWriter::new(file);
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .unix_permissions(0o644);
            let manifest = serde_json::json!({
                "format": "pivot-portable-settings",
                "formatVersion": 1,
                "product": "Pivot",
                "appVersion": env!("CARGO_PKG_VERSION"),
                "contents": ["settings.json", "profiles/", "wheels/"],
            });
            add_archive_bytes(
                &mut archive,
                "manifest.json",
                &serde_json::to_vec_pretty(&manifest)?,
                options,
            )?;
            add_archive_bytes(
                &mut archive,
                "settings.json",
                &serde_json::to_vec_pretty(&self.settings)?,
                options,
            )?;
            add_archive_bytes(
                &mut archive,
                "RESTORE.txt",
                b"Pivot portable settings backup\r\n\r\nClose Pivot on the destination PC, then extract settings.json, profiles, and wheels into Pivot's existing application-data folder. Start Pivot again and reselect any game or companion-app paths that differ on the new PC. Logs, diagnostics, recovery backups, game files, and drivers are intentionally not included.\r\n",
                options,
            )?;
            add_archive_directory(
                &mut archive,
                &self.root.join("profiles"),
                "profiles",
                options,
            )?;
            add_archive_directory(&mut archive, &self.root.join("wheels"), "wheels", options)?;
            archive
                .finish()
                .context("could not finish the Pivot backup")?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&staged);
            return Err(error);
        }
        replace_file(&staged, destination).context("could not save the Pivot backup")?;
        Ok(())
    }

    pub fn import_portable_bundle(&mut self, source: &Path) -> Result<PathBuf> {
        ensure!(
            source.is_file(),
            "The selected Pivot backup does not exist."
        );
        let file = File::open(source).context("could not open the Pivot backup")?;
        let mut archive = zip::ZipArchive::new(file).context("the selected file is not a ZIP")?;
        ensure!(
            archive.len() <= 4_096,
            "The Pivot backup contains too many files."
        );
        let mut files = BTreeMap::<String, Vec<u8>>::new();
        let mut canonical_names = BTreeSet::new();
        let mut total_size = 0_u64;
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .context("could not read the Pivot backup")?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_owned();
            validate_portable_entry_name(&name)?;
            ensure!(
                canonical_names.insert(name.to_ascii_lowercase()),
                "Backup entry '{name}' conflicts with another filename."
            );
            let entry_size = entry.size();
            ensure!(
                entry_size <= 32 * 1024 * 1024,
                "Backup entry '{name}' is too large."
            );
            total_size = total_size.saturating_add(entry_size);
            ensure!(
                total_size <= 128 * 1024 * 1024,
                "The Pivot backup is larger than the supported 128 MB limit."
            );
            let mut bytes = Vec::with_capacity(entry_size as usize);
            entry
                .by_ref()
                .take(entry_size.saturating_add(1))
                .read_to_end(&mut bytes)
                .with_context(|| format!("could not read backup entry '{name}'"))?;
            ensure!(
                bytes.len() as u64 == entry_size,
                "Backup entry '{name}' has an invalid size."
            );
            ensure!(
                files.insert(name.clone(), bytes).is_none(),
                "Backup entry '{name}' appears more than once."
            );
        }

        let manifest: serde_json::Value = serde_json::from_slice(
            files
                .get("manifest.json")
                .context("This is not a Pivot settings backup: manifest.json is missing.")?,
        )
        .context("The Pivot backup manifest is invalid")?;
        ensure!(
            manifest.get("format").and_then(serde_json::Value::as_str)
                == Some("pivot-portable-settings")
                && manifest
                    .get("formatVersion")
                    .and_then(serde_json::Value::as_u64)
                    == Some(1),
            "This Pivot backup format is not supported."
        );
        serde_json::from_slice::<Settings>(
            files
                .get("settings.json")
                .context("The Pivot backup does not contain settings.json.")?,
        )
        .context("The Pivot backup contains invalid settings")?;
        validate_portable_payloads(&files)?;

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let staged_root = self.root.join(format!(".portable-import-{nonce}.tmp"));
        ensure!(!staged_root.exists(), "Could not stage the Pivot backup.");
        fs::create_dir_all(staged_root.join("profiles"))?;
        fs::create_dir_all(staged_root.join("wheels"))?;
        for (name, bytes) in &files {
            let Some(relative) = portable_payload_path(name)? else {
                continue;
            };
            let destination = staged_root.join(relative);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(destination, bytes)?;
        }

        let validation = (|| -> Result<()> {
            let staged = Self::open_at(staged_root.clone())?;
            staged.save_settings()?;
            let profiles = staged.profiles()?;
            let wheels = staged
                .wheels()?
                .into_iter()
                .map(|wheel| wheel.id)
                .collect::<BTreeSet<_>>();
            for profile in profiles {
                if let Some(wheel_id) = profile.wheel_id {
                    ensure!(
                        wheels.contains(&wheel_id),
                        "Profile '{}' refers to a wheel missing from the backup.",
                        profile.name
                    );
                }
                if let Some(mapping) = &profile.virtual_mapping {
                    validate_virtual_mapping(
                        mapping,
                        staged.virtual_layout_for_workspace(&profile.workspace_id),
                    )?;
                }
            }
            Ok(())
        })();
        if let Err(error) = validation {
            let _ = fs::remove_dir_all(&staged_root);
            return Err(error.context("The Pivot backup failed validation"));
        }

        let backup = self
            .root
            .join("backups")
            .join(format!("pivot-settings-before-import-{nonce}.zip"));
        self.export_portable_bundle(&backup)
            .context("could not create a recovery backup before importing")?;

        let old_profiles = self.root.join(format!(".profiles-before-import-{nonce}"));
        let old_wheels = self.root.join(format!(".wheels-before-import-{nonce}"));
        let old_settings = self
            .root
            .join(format!(".settings-before-import-{nonce}.json"));
        let settings_path = self.root.join("settings.json");
        let had_settings = settings_path.exists();
        let mut old_profiles_moved = false;
        let mut old_wheels_moved = false;
        let mut old_settings_moved = false;
        let mut new_profiles_moved = false;
        let mut new_wheels_moved = false;
        let mut new_settings_moved = false;
        let imported = (|| -> Result<Self> {
            fs::rename(self.root.join("profiles"), &old_profiles)?;
            old_profiles_moved = true;
            fs::rename(self.root.join("wheels"), &old_wheels)?;
            old_wheels_moved = true;
            if had_settings {
                fs::rename(&settings_path, &old_settings)?;
                old_settings_moved = true;
            }
            fs::rename(staged_root.join("profiles"), self.root.join("profiles"))?;
            new_profiles_moved = true;
            fs::rename(staged_root.join("wheels"), self.root.join("wheels"))?;
            new_wheels_moved = true;
            fs::rename(staged_root.join("settings.json"), &settings_path)?;
            new_settings_moved = true;
            Self::open_at_with_launcher_root(self.root.clone(), self.launcher_root.clone())
        })();
        match imported {
            Ok(store) => {
                *self = store;
                let _ = fs::remove_dir_all(old_profiles);
                let _ = fs::remove_dir_all(old_wheels);
                let _ = fs::remove_file(old_settings);
                let _ = fs::remove_dir_all(staged_root);
                Ok(backup)
            }
            Err(error) => {
                if new_profiles_moved {
                    let _ = fs::remove_dir_all(self.root.join("profiles"));
                }
                if new_wheels_moved {
                    let _ = fs::remove_dir_all(self.root.join("wheels"));
                }
                if new_settings_moved {
                    let _ = fs::remove_file(&settings_path);
                }
                if old_profiles_moved {
                    let _ = fs::rename(old_profiles, self.root.join("profiles"));
                }
                if old_wheels_moved {
                    let _ = fs::rename(old_wheels, self.root.join("wheels"));
                }
                if old_settings_moved {
                    let _ = fs::rename(old_settings, &settings_path);
                }
                let _ = fs::remove_dir_all(staged_root);
                Err(error.context(format!(
                    "Could not activate the imported settings. Recovery backup: {}",
                    backup.display()
                )))
            }
        }
    }

    pub fn wheels(&self) -> Result<Vec<Wheel>> {
        let mut wheels: Vec<Wheel> = Vec::new();
        for entry in fs::read_dir(self.root.join("wheels"))? {
            let path = entry?.path().join("wheel.json");
            if path.is_file() {
                let wheel: Wheel = serde_json::from_slice(&fs::read(path)?)?;
                validate_wheel(&wheel)?;
                wheels.push(wheel);
            }
        }
        wheels.sort_by_key(|wheel| {
            format!("{} {}", wheel.brand.as_deref().unwrap_or(""), wheel.name).to_lowercase()
        });
        Ok(wheels)
    }

    pub fn create_wheel(&self, brand: Option<String>, name: String) -> Result<Wheel> {
        let name = normalize_optional_label(Some(name))?.context("Enter a wheel name.")?;
        let brand = normalize_optional_label(brand)?;
        if self.wheels()?.iter().any(|wheel| {
            wheel.name.eq_ignore_ascii_case(&name)
                && wheel
                    .brand
                    .as_deref()
                    .unwrap_or("")
                    .eq_ignore_ascii_case(brand.as_deref().unwrap_or(""))
        }) {
            bail!("That wheel already exists in the library.");
        }
        let wheel = Wheel {
            id: Uuid::new_v4(),
            brand,
            name,
            image: None,
            control_labels: Vec::new(),
        };
        self.save_wheel(&wheel)?;
        Ok(wheel)
    }

    pub fn update_wheel(&self, id: Uuid, brand: Option<String>, name: String) -> Result<()> {
        let name = normalize_optional_label(Some(name))?.context("Enter a wheel name.")?;
        let brand = normalize_optional_label(brand)?;
        if self.wheels()?.iter().any(|wheel| {
            wheel.id != id
                && wheel.name.eq_ignore_ascii_case(&name)
                && wheel
                    .brand
                    .as_deref()
                    .unwrap_or("")
                    .eq_ignore_ascii_case(brand.as_deref().unwrap_or(""))
        }) {
            bail!("That wheel already exists in the library.");
        }
        let mut wheel = self.wheel(id)?;
        wheel.brand = brand;
        wheel.name = name;
        self.save_wheel(&wheel)
    }

    pub fn delete_wheel(&mut self, id: Uuid) -> Result<()> {
        if self
            .profiles()?
            .iter()
            .any(|profile| profile.wheel_id == Some(id))
        {
            bail!("This wheel is still assigned to one or more profiles.");
        }
        let directory = self.wheel_dir(id);
        if !directory.is_dir() {
            bail!("That wheel no longer exists.");
        }
        fs::remove_dir_all(directory).context("could not delete the wheel")?;
        self.settings
            .virtual_profile_defaults
            .retain(|entry| entry.wheel_id != id);
        self.save_settings()
    }

    pub fn assign_profile_wheel(&mut self, profile_id: Uuid, wheel_id: Option<Uuid>) -> Result<()> {
        if let Some(id) = wheel_id
            && !self.wheels()?.iter().any(|wheel| wheel.id == id)
        {
            bail!("That wheel no longer exists.");
        }
        let mut profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        if profile.wheel_id != wheel_id {
            self.settings
                .virtual_profile_defaults
                .retain(|entry| entry.profile_id != profile_id);
        }
        profile.wheel_id = wheel_id;
        self.save_profile_metadata(&profile)?;
        self.save_settings()
    }

    pub fn wheel(&self, id: Uuid) -> Result<Wheel> {
        self.wheels()?
            .into_iter()
            .find(|wheel| wheel.id == id)
            .context("That wheel no longer exists.")
    }

    pub fn set_wheel_control_label(
        &self,
        id: Uuid,
        device_id: String,
        physical_button: u32,
        label: Option<String>,
    ) -> Result<Vec<WheelControlLabel>> {
        let device_id = device_id.trim();
        validate_virtual_label(device_id, "Input device ID")?;
        ensure!(
            physical_button > 0,
            "Physical button IDs must be greater than zero."
        );
        let label = label
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if let Some(label) = &label {
            ensure!(
                label.chars().count() <= 60,
                "Control labels must be 60 characters or shorter."
            );
        }
        let mut wheel = self.wheel(id)?;
        wheel.control_labels.retain(|entry| {
            !(entry.device_id == device_id && entry.physical_button == physical_button)
        });
        if let Some(label) = label {
            ensure!(
                wheel.control_labels.len() < 256,
                "A wheel cannot have more than 256 labelled controls."
            );
            wheel.control_labels.push(WheelControlLabel {
                device_id: device_id.to_owned(),
                physical_button,
                label,
            });
        }
        wheel.control_labels.sort_by(|left, right| {
            left.device_id
                .cmp(&right.device_id)
                .then(left.physical_button.cmp(&right.physical_button))
        });
        self.save_wheel(&wheel)?;
        Ok(wheel.control_labels)
    }

    pub fn save_wheel_image(&self, wheel: &mut Wheel, bytes: &[u8]) -> Result<()> {
        validate_image_bytes(bytes)?;
        let extension = image_extension(bytes).expect("validated wheel image");
        let filename = format!("wheel-image.{extension}");
        let directory = self.wheel_dir(wheel.id);
        fs::create_dir_all(&directory)?;
        let destination = directory.join(&filename);
        let staged = directory.join(format!(".wheel-image.{extension}.tmp"));
        fs::write(&staged, bytes).context("could not stage the wheel image")?;
        replace_file(&staged, &destination).context("could not save the wheel image")?;
        let previous = wheel.image.replace(filename);
        self.save_wheel(wheel)?;
        if let Some(previous) = previous
            && previous != wheel.image.as_deref().unwrap_or_default()
        {
            let path = self.safe_wheel_asset_path(wheel.id, &previous)?;
            if path.is_file() {
                fs::remove_file(path).context("could not remove the previous wheel image")?;
            }
        }
        Ok(())
    }

    pub fn wheel_image(&self, wheel: &Wheel) -> Result<Option<Vec<u8>>> {
        let Some(filename) = &wheel.image else {
            return Ok(None);
        };
        let path = self.safe_wheel_asset_path(wheel.id, filename)?;
        Ok(path.is_file().then(|| fs::read(path)).transpose()?)
    }

    pub fn remove_wheel_image(&self, wheel: &mut Wheel) -> Result<()> {
        if let Some(filename) = wheel.image.take() {
            let path = self.safe_wheel_asset_path(wheel.id, &filename)?;
            if path.is_file() {
                fs::remove_file(path).context("could not remove the wheel image")?;
            }
            self.save_wheel(wheel)?;
        }
        Ok(())
    }

    fn save_wheel(&self, wheel: &Wheel) -> Result<()> {
        validate_wheel(wheel)?;
        fs::create_dir_all(self.wheel_dir(wheel.id))?;
        write_json(&self.wheel_dir(wheel.id).join("wheel.json"), wheel)
            .context("could not save wheel metadata")
    }

    fn wheel_dir(&self, id: Uuid) -> PathBuf {
        self.root.join("wheels").join(id.to_string())
    }

    fn safe_wheel_asset_path(&self, id: Uuid, filename: &str) -> Result<PathBuf> {
        let path = Path::new(filename);
        if path.file_name().and_then(|name| name.to_str()) != Some(filename) {
            bail!("the wheel contains an invalid image filename");
        }
        Ok(self.wheel_dir(id).join(path))
    }

    fn migrate_profile_wheels(&self) -> Result<()> {
        let mut wheels = self.wheels()?;
        for mut profile in self.profiles()? {
            if profile.wheel_id.is_some() {
                continue;
            }
            let Some(name) = profile
                .wheel_name
                .clone()
                .or_else(|| profile.wheel_tags.first().cloned())
            else {
                continue;
            };
            let brand = profile.wheel_brand.clone();
            let wheel = if let Some(existing) = wheels.iter().find(|wheel| {
                wheel.name.eq_ignore_ascii_case(&name)
                    && wheel
                        .brand
                        .as_deref()
                        .unwrap_or("")
                        .eq_ignore_ascii_case(brand.as_deref().unwrap_or(""))
            }) {
                existing.clone()
            } else {
                let mut wheel = self.create_wheel(brand, name)?;
                if let Ok(Some(bytes)) = self.profile_wheel_image(&profile) {
                    self.save_wheel_image(&mut wheel, &bytes)?;
                }
                wheels.push(wheel.clone());
                wheel
            };
            profile.wheel_id = Some(wheel.id);
            self.save_profile_metadata(&profile)?;
        }
        Ok(())
    }

    fn migrate_innovative_class_tags(&mut self) -> Result<()> {
        for mut profile in self.profiles()? {
            if profile.workspace_id != LMU_WORKSPACE_ID {
                continue;
            }

            let has_legacy_alias = profile
                .custom_tags
                .iter()
                .chain(&profile.class_tags)
                .any(|tag| is_innovative_class_alias(tag));
            if !has_legacy_alias {
                continue;
            }
            profile
                .custom_tags
                .retain(|tag| !is_innovative_class_alias(tag));
            profile
                .class_tags
                .retain(|tag| !is_innovative_class_alias(tag));
            profile.class_tags.push("IC".to_owned());
            self.save_profile_metadata(&profile)?;
        }

        for default in &mut self.settings.class_profile_defaults {
            if default.workspace_id == LMU_WORKSPACE_ID
                && is_innovative_class_alias(&default.class_tag)
            {
                default.class_tag = "IC".to_owned();
            }
        }
        for default in &mut self.settings.virtual_profile_defaults {
            if let Some(class_tag) = &mut default.class_tag
                && is_innovative_class_alias(class_tag)
            {
                *class_tag = "IC".to_owned();
            }
        }
        Ok(())
    }

    fn migrate_class_profile_defaults(&mut self) -> Result<()> {
        if !self.settings.class_profile_defaults.is_empty() {
            return Ok(());
        }
        let profiles = self.profiles()?;
        let mut candidates = BTreeMap::<String, (String, BTreeSet<Uuid>)>::new();
        for legacy in &self.settings.virtual_profile_defaults {
            let Some(class_tag) = &legacy.class_tag else {
                continue;
            };
            let Some(profile) = profiles
                .iter()
                .find(|profile| profile.id == legacy.profile_id)
            else {
                continue;
            };
            let Some(canonical_tag) = profile
                .class_tags
                .iter()
                .find(|tag| tag.eq_ignore_ascii_case(class_tag))
            else {
                continue;
            };
            candidates
                .entry(canonical_tag.to_lowercase())
                .or_insert_with(|| (canonical_tag.clone(), BTreeSet::new()))
                .1
                .insert(profile.id);
        }
        self.settings.class_profile_defaults = candidates
            .into_values()
            .filter_map(|(class_tag, profile_ids)| {
                (profile_ids.len() == 1).then(|| ClassProfileDefault {
                    workspace_id: LMU_WORKSPACE_ID.to_owned(),
                    class_tag,
                    profile_id: *profile_ids.first().expect("one profile ID"),
                })
            })
            .collect();
        self.sort_class_profile_defaults();
        Ok(())
    }

    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let mut profiles: Vec<Profile> = Vec::new();
        for entry in fs::read_dir(self.profiles_dir())? {
            let path = entry?.path().join("profile.json");
            if path.is_file() {
                profiles.push(serde_json::from_slice(&fs::read(&path)?)?);
            }
        }
        profiles.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(profiles)
    }

    pub fn profiles_for_workspace(&self, workspace_id: &str) -> Result<Vec<Profile>> {
        Ok(self
            .profiles()?
            .into_iter()
            .filter(|profile| profile.workspace_id == workspace_id)
            .collect())
    }

    pub fn active_workspace_profiles(&self) -> Result<Vec<Profile>> {
        self.profiles_for_workspace(&self.settings.active_workspace_id)
    }

    pub fn save_profile_metadata(&self, profile: &Profile) -> Result<()> {
        write_json(&self.profile_dir(profile.id).join("profile.json"), profile)
            .context("could not save profile metadata")
    }

    pub fn set_profile_hotkey(&self, profile_id: Uuid, slot: Option<u8>) -> Result<()> {
        if slot.is_some_and(|slot| !(1..=9).contains(&slot)) {
            bail!("Profile shortcuts must use a number from 1 to 9.");
        }
        let mut profiles = self.profiles()?;
        if !profiles.iter().any(|profile| profile.id == profile_id) {
            bail!("That profile no longer exists.");
        }
        let workspace_id = profiles
            .iter()
            .find(|profile| profile.id == profile_id)
            .map(|profile| profile.workspace_id.clone())
            .expect("profile existence checked above");
        for profile in &mut profiles {
            let next = if profile.id == profile_id {
                slot
            } else if profile.workspace_id == workspace_id && profile.hotkey_slot == slot {
                None
            } else {
                profile.hotkey_slot
            };
            if next != profile.hotkey_slot {
                profile.hotkey_slot = next;
                self.save_profile_metadata(profile)?;
            }
        }
        Ok(())
    }

    pub fn rename_profile(&self, profile_id: Uuid, name: String) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Enter a profile name.");
        }
        if name.chars().count() > 100 {
            bail!("Profile names must be 100 characters or shorter.");
        }
        let profiles = self.profiles()?;
        let workspace_id = profiles
            .iter()
            .find(|profile| profile.id == profile_id)
            .map(|profile| profile.workspace_id.as_str())
            .context("That profile no longer exists.")?;
        if profiles.iter().any(|profile| {
            profile.id != profile_id
                && profile.workspace_id == workspace_id
                && profile.name.eq_ignore_ascii_case(name)
        }) {
            bail!("A profile with that name already exists.");
        }
        let mut profile = profiles
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        profile.name = name.to_owned();
        self.save_profile_metadata(&profile)
    }

    pub fn duplicate_profile(&self, profile_id: Uuid) -> Result<Profile> {
        let profiles = self.profiles()?;
        let source = profiles
            .iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        let source_config = self.profile_dir(source.id).join(CONFIG_FILE_NAME);
        validate_lmu_file(&source_config)?;

        let mut duplicate = source.clone();
        duplicate.id = Uuid::new_v4();
        duplicate.name = duplicate_profile_name(source, &profiles);
        duplicate.created_at = unix_time()?;
        duplicate.hotkey_slot = None;
        let duplicate_dir = self.profile_dir(duplicate.id);
        fs::create_dir_all(&duplicate_dir).context("could not create the duplicated profile")?;

        let result = (|| -> Result<()> {
            fs::copy(&source_config, duplicate_dir.join(CONFIG_FILE_NAME))
                .context("could not duplicate the saved profile bindings")?;
            if let Some(filename) = duplicate.wheel_image.clone() {
                let source_image = self.safe_profile_asset_path(source.id, &filename)?;
                if source_image.is_file() {
                    fs::copy(source_image, duplicate_dir.join(filename))
                        .context("could not duplicate the profile wheel image")?;
                } else {
                    duplicate.wheel_image = None;
                }
            }
            write_json(&duplicate_dir.join("profile.json"), &duplicate)
                .context("could not save the duplicated profile metadata")
        })();
        if let Err(error) = result {
            let _ = fs::remove_dir_all(&duplicate_dir);
            return Err(error);
        }
        Ok(duplicate)
    }

    pub fn set_profile_categories(
        &mut self,
        profile_id: Uuid,
        class_tags: Vec<String>,
        custom_tags: Vec<String>,
    ) -> Result<()> {
        let mut profile = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .context("That profile no longer exists.")?;
        profile.class_tags = normalize_tags(class_tags)?;
        profile.custom_tags = normalize_tags(custom_tags)?;
        profile.wheel_tags.clear();
        self.settings.virtual_profile_defaults.retain(|entry| {
            entry.profile_id != profile_id
                || entry.class_tag.as_ref().is_none_or(|class_tag| {
                    profile
                        .class_tags
                        .iter()
                        .any(|tag| tag.eq_ignore_ascii_case(class_tag))
                })
        });
        self.settings.class_profile_defaults.retain(|entry| {
            entry.profile_id != profile_id
                || profile
                    .class_tags
                    .iter()
                    .any(|tag| tag.eq_ignore_ascii_case(&entry.class_tag))
        });
        self.save_profile_metadata(&profile)?;
        self.save_settings()
    }

    pub fn save_profile_wheel_image(&self, profile: &mut Profile, bytes: &[u8]) -> Result<()> {
        validate_image_bytes(bytes)?;
        let extension = image_extension(bytes).expect("validated wheel image");
        if let Some(existing) = &profile.wheel_image {
            let existing = self.safe_profile_asset_path(profile.id, existing)?;
            if existing.is_file() {
                fs::remove_file(existing).context("could not replace the previous wheel image")?;
            }
        }
        let filename = format!("wheel-image.{extension}");
        fs::write(self.profile_dir(profile.id).join(&filename), bytes)
            .context("could not save the wheel image")?;
        profile.wheel_image = Some(filename);
        self.save_profile_metadata(profile)
    }

    pub fn profile_wheel_image(&self, profile: &Profile) -> Result<Option<Vec<u8>>> {
        let Some(filename) = &profile.wheel_image else {
            return Ok(None);
        };
        let path = self.safe_profile_asset_path(profile.id, filename)?;
        Ok(path.is_file().then(|| fs::read(path)).transpose()?)
    }

    pub fn remove_profile_wheel_image(&self, profile: &mut Profile) -> Result<()> {
        if let Some(filename) = profile.wheel_image.take() {
            let path = self.safe_profile_asset_path(profile.id, &filename)?;
            if path.is_file() {
                fs::remove_file(path).context("could not remove the wheel image")?;
            }
            self.save_profile_metadata(profile)?;
        }
        Ok(())
    }

    fn safe_profile_asset_path(&self, profile_id: Uuid, filename: &str) -> Result<PathBuf> {
        let path = Path::new(filename);
        if path.file_name().and_then(|name| name.to_str()) != Some(filename) {
            bail!("the profile contains an invalid image filename");
        }
        Ok(self.profile_dir(profile_id).join(path))
    }

    pub fn capture(&self, name: &str) -> Result<Profile> {
        let source = &self.settings.lmu_config_path;
        self.store_profile(source, name)
    }

    pub fn import_profile(&self, dropped: &Path) -> Result<Profile> {
        let source = if dropped.is_dir() {
            dropped.join(CONFIG_FILE_NAME)
        } else {
            dropped.to_path_buf()
        };
        let name = imported_profile_name(dropped)?;
        self.store_profile(&source, &name)
    }

    pub fn import_profile_bytes(&self, name: &str, bytes: &[u8]) -> Result<Profile> {
        validate_lmu_bytes(bytes, name)?;
        let name = Path::new(name.trim())
            .file_stem()
            .and_then(|name| name.to_str())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .context("The imported preset has no usable name.")?;
        let profile = Profile {
            id: Uuid::new_v4(),
            name: name.to_owned(),
            created_at: unix_time()?,
            workspace_id: self.settings.active_workspace_id.clone(),
            assignments: Vec::new(),
            hotkey_slot: None,
            wheel_image: None,
            wheel_tags: Vec::new(),
            wheel_brand: None,
            wheel_name: None,
            class_tags: Vec::new(),
            custom_tags: Vec::new(),
            wheel_id: None,
            virtual_mapping: None,
        };
        let dir = self.profile_dir(profile.id);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(CONFIG_FILE_NAME), bytes)
            .context("could not store the imported preset")?;
        write_json(&dir.join("profile.json"), &profile)?;
        Ok(profile)
    }

    pub fn create_virtual_profile(&self, name: &str) -> Result<Profile> {
        self.import_profile_bytes(name, br#"{"Input":{},"Alternative Input":{},"Devices":{}}"#)
    }

    pub fn bindings(&self, profile: &Profile) -> Result<Vec<Binding>> {
        let document = self.profile_document(profile)?;
        Ok(Self::bindings_from_document(&document))
    }

    pub fn load_live_bindings_document(&self) -> Result<serde_json::Value> {
        let path = &self.settings.lmu_config_path;
        let document: serde_json::Value = serde_json::from_slice(
            &fs::read(path).with_context(|| format!("could not read {}", path.display()))?,
        )
        .with_context(|| format!("{} is not valid JSON", path.display()))?;
        ensure!(
            document.is_object(),
            "{} does not contain a JSON object",
            path.display()
        );
        Ok(document)
    }

    pub fn save_virtual_layout(
        &mut self,
        device_key: String,
        mut layout: Vec<VirtualLayoutEntry>,
    ) -> Result<()> {
        ensure!(
            self.active_workspace().kind == WorkspaceKind::LeMansUltimate,
            "LMU binding rescans are available only in the Le Mans Ultimate workspace."
        );
        validate_virtual_label(&device_key, "Virtual device key")?;
        validate_virtual_layout(&layout)?;
        ensure!(
            !layout.is_empty(),
            "No virtual button bindings were found for that LMU device."
        );
        let manual_actions = self
            .settings
            .manual_virtual_actions
            .iter()
            .map(|action| action.to_lowercase())
            .collect::<BTreeSet<_>>();
        layout.extend(
            self.settings
                .virtual_layout
                .iter()
                .filter(|entry| manual_actions.contains(&entry.logical_action.to_lowercase()))
                .cloned(),
        );
        validate_virtual_layout(&layout)
            .context("LMU's saved bindings conflict with a manually named virtual action")?;
        self.settings.virtual_device_key = Some(device_key);
        self.settings.virtual_layout = layout;
        self.save_settings()
    }

    pub fn manual_virtual_layout(&self) -> Vec<VirtualLayoutEntry> {
        let manual_actions = self
            .manual_virtual_action_names()
            .iter()
            .map(|action| action.to_lowercase())
            .collect::<BTreeSet<_>>();
        self.virtual_layout()
            .iter()
            .filter(|entry| manual_actions.contains(&entry.logical_action.to_lowercase()))
            .cloned()
            .collect()
    }

    pub fn next_manual_virtual_button(
        &self,
        logical_action: &str,
        button_count: u32,
    ) -> Result<u32> {
        validate_virtual_label(logical_action, "Action name")?;
        ensure!(
            button_count > 0,
            "The configured virtual controller has no buttons."
        );
        ensure!(
            !self
                .virtual_layout()
                .iter()
                .any(|entry| entry.logical_action.eq_ignore_ascii_case(logical_action)),
            "An action named '{logical_action}' already exists."
        );
        let used = self
            .virtual_layout()
            .iter()
            .map(|entry| entry.virtual_button)
            .collect::<BTreeSet<_>>();
        (1..=button_count.min(128))
            .find(|button| !used.contains(button))
            .ok_or_else(|| anyhow::anyhow!("All available virtual buttons are already named."))
    }

    pub fn add_manual_virtual_action(
        &mut self,
        logical_action: String,
        virtual_button: u32,
    ) -> Result<()> {
        validate_virtual_label(&logical_action, "Action name")?;
        ensure!(
            !self
                .virtual_layout()
                .iter()
                .any(|entry| entry.logical_action.eq_ignore_ascii_case(&logical_action)),
            "An action named '{logical_action}' already exists."
        );
        ensure!(
            (1..=128).contains(&virtual_button),
            "Virtual button B{virtual_button} is outside the supported range."
        );
        ensure!(
            !self
                .virtual_layout()
                .iter()
                .any(|entry| entry.virtual_button == virtual_button),
            "Virtual button B{virtual_button} is already assigned."
        );
        let (layout, manual_actions) = self.active_virtual_layout_mut();
        layout.push(VirtualLayoutEntry {
            logical_action: logical_action.clone(),
            virtual_button,
        });
        manual_actions.push(logical_action);
        self.save_settings()
    }

    pub fn remove_manual_virtual_action(&mut self, logical_action: &str) -> Result<()> {
        ensure!(
            self.manual_virtual_action_names()
                .iter()
                .any(|action| action.eq_ignore_ascii_case(logical_action)),
            "That manually named action no longer exists."
        );
        let active_workspace_id = self.settings.active_workspace_id.clone();
        let referencing_profiles = self
            .profiles()?
            .into_iter()
            .filter(|profile| profile.workspace_id == active_workspace_id)
            .filter(|profile| {
                profile.virtual_mapping.as_ref().is_some_and(|mapping| {
                    mapping.buttons.iter().any(|entry| {
                        entry.logical_action.eq_ignore_ascii_case(logical_action)
                            || entry.hold.as_ref().is_some_and(|hold| {
                                hold.logical_action.eq_ignore_ascii_case(logical_action)
                            })
                    }) || mapping.encoder_groups.iter().any(|group| {
                        group.modes.iter().any(|mode| {
                            mode.clockwise_action.eq_ignore_ascii_case(logical_action)
                                || mode
                                    .counterclockwise_action
                                    .eq_ignore_ascii_case(logical_action)
                        })
                    })
                })
            })
            .map(|profile| profile.name)
            .collect::<Vec<_>>();
        ensure!(
            referencing_profiles.is_empty(),
            "Remove this action from these profiles first: {}.",
            referencing_profiles.join(", ")
        );
        let (layout, manual_actions) = self.active_virtual_layout_mut();
        layout.retain(|entry| !entry.logical_action.eq_ignore_ascii_case(logical_action));
        manual_actions.retain(|action| !action.eq_ignore_ascii_case(logical_action));
        self.save_settings()
    }

    pub fn rename_manual_virtual_action(
        &mut self,
        logical_action: &str,
        replacement: String,
    ) -> Result<()> {
        validate_virtual_label(&replacement, "Action name")?;
        ensure!(
            self.manual_virtual_action_names()
                .iter()
                .any(|action| action.eq_ignore_ascii_case(logical_action)),
            "That manually named action no longer exists."
        );
        ensure!(
            logical_action.eq_ignore_ascii_case(&replacement)
                || !self
                    .virtual_layout()
                    .iter()
                    .any(|entry| entry.logical_action.eq_ignore_ascii_case(&replacement)),
            "An action named '{replacement}' already exists."
        );

        let active_workspace_id = self.settings.active_workspace_id.clone();
        let changed_profiles = self
            .profiles()?
            .into_iter()
            .filter(|profile| profile.workspace_id == active_workspace_id)
            .filter_map(|mut profile| {
                let mapping = profile.virtual_mapping.as_mut()?;
                let mut changed = false;
                for button in &mut mapping.buttons {
                    if button.logical_action.eq_ignore_ascii_case(logical_action) {
                        button.logical_action = replacement.clone();
                        changed = true;
                    }
                    if let Some(hold) = &mut button.hold
                        && hold.logical_action.eq_ignore_ascii_case(logical_action)
                    {
                        hold.logical_action = replacement.clone();
                        changed = true;
                    }
                }
                for group in &mut mapping.encoder_groups {
                    for mode in &mut group.modes {
                        if mode.clockwise_action.eq_ignore_ascii_case(logical_action) {
                            mode.clockwise_action = replacement.clone();
                            changed = true;
                        }
                        if mode
                            .counterclockwise_action
                            .eq_ignore_ascii_case(logical_action)
                        {
                            mode.counterclockwise_action = replacement.clone();
                            changed = true;
                        }
                    }
                }
                changed.then_some(profile)
            })
            .collect::<Vec<_>>();

        for profile in &changed_profiles {
            self.save_profile_metadata(profile)?;
        }
        let (layout, manual_actions) = self.active_virtual_layout_mut();
        let entry = layout
            .iter_mut()
            .find(|entry| entry.logical_action.eq_ignore_ascii_case(logical_action))
            .context("The manually named action is missing from the virtual layout.")?;
        entry.logical_action = replacement.clone();
        let action = manual_actions
            .iter_mut()
            .find(|action| action.eq_ignore_ascii_case(logical_action))
            .context("The manually named action is missing from workspace metadata.")?;
        *action = replacement;
        self.save_settings()?;
        Ok(())
    }

    pub fn used_virtual_buttons_from_document(
        document: &serde_json::Value,
        virtual_device: &str,
    ) -> Result<Vec<u32>> {
        ensure!(
            document
                .get("Devices")
                .and_then(serde_json::Value::as_object)
                .is_some_and(|devices| devices.contains_key(virtual_device)),
            "The selected virtual device is not registered in this LMU binding file."
        );
        let mut buttons = BTreeSet::new();
        for binding in Self::bindings_from_document(document)
            .into_iter()
            .filter(|binding| binding.device == virtual_device && binding.input_id >= 32)
        {
            let virtual_button = u32::try_from(binding.input_id - 31)
                .context("LMU virtual button ID is too large")?;
            ensure!(
                virtual_button <= 128,
                "LMU action '{}' uses virtual button B{virtual_button}, outside the supported B1..B128 range.",
                binding.action
            );
            buttons.insert(virtual_button);
        }
        Ok(buttons.into_iter().collect())
    }

    pub fn bindings_from_document(document: &serde_json::Value) -> Vec<Binding> {
        let mut bindings = Vec::new();
        collect_bindings(document, "Input", false, &mut bindings);
        collect_bindings(document, "Alternative Input", true, &mut bindings);
        bindings.sort_by(|a, b| a.action.to_lowercase().cmp(&b.action.to_lowercase()));
        bindings
    }

    pub fn binding_actions_from_document(document: &serde_json::Value) -> Vec<String> {
        let mut actions = BTreeSet::new();
        for section in ["Input", "Alternative Input"] {
            if let Some(entries) = document.get(section).and_then(serde_json::Value::as_object) {
                actions.extend(entries.keys().cloned());
            }
        }
        actions.into_iter().collect()
    }

    pub fn virtual_layout_from_document(
        document: &serde_json::Value,
        virtual_device: &str,
    ) -> Result<Vec<VirtualLayoutEntry>> {
        ensure!(
            document
                .get("Devices")
                .and_then(serde_json::Value::as_object)
                .is_some_and(|devices| devices.contains_key(virtual_device)),
            "The selected virtual device is not registered in this LMU binding file."
        );

        let mut actions = BTreeMap::<String, u32>::new();
        let mut buttons = BTreeMap::<u32, String>::new();
        for binding in Self::bindings_from_document(document)
            .into_iter()
            .filter(|binding| binding.device == virtual_device && binding.input_id >= 32)
        {
            let virtual_button = u32::try_from(binding.input_id - 31)
                .context("LMU virtual button ID is too large")?;
            ensure!(
                virtual_button <= 128,
                "LMU action '{}' uses virtual button B{virtual_button}, outside the supported B1..B128 range.",
                binding.action
            );
            if let Some(existing_button) = actions.get(&binding.action) {
                ensure!(
                    *existing_button == virtual_button,
                    "LMU action '{}' is bound to both B{existing_button} and B{virtual_button} on the virtual device.",
                    binding.action
                );
            }
            if let Some(existing_action) = buttons.get(&virtual_button) {
                ensure!(
                    existing_action == &binding.action,
                    "Virtual button B{virtual_button} is bound to both '{}' and '{}' in LMU.",
                    existing_action,
                    binding.action
                );
            }
            actions.insert(binding.action.clone(), virtual_button);
            buttons.insert(virtual_button, binding.action);
        }

        let layout = buttons
            .into_iter()
            .map(|(virtual_button, logical_action)| VirtualLayoutEntry {
                logical_action,
                virtual_button,
            })
            .collect::<Vec<_>>();
        validate_virtual_layout(&layout)?;
        Ok(layout)
    }

    pub fn binding_action_catalogue(&self) -> Result<Vec<String>> {
        let mut actions = BTreeSet::new();
        for profile in self.profiles()? {
            actions.extend(Self::binding_actions_from_document(
                &self.load_profile_document(&profile)?,
            ));
        }
        if self.settings.lmu_config_path.is_file()
            && let Ok(bytes) = fs::read(&self.settings.lmu_config_path)
            && let Ok(document) = serde_json::from_slice::<serde_json::Value>(&bytes)
        {
            actions.extend(Self::binding_actions_from_document(&document));
        }
        Ok(actions.into_iter().collect())
    }

    pub fn load_profile_document(&self, profile: &Profile) -> Result<serde_json::Value> {
        self.profile_document(profile)
    }

    pub fn save_profile_document(
        &self,
        profile: &Profile,
        document: &serde_json::Value,
    ) -> Result<PathBuf> {
        if !document.is_object() {
            bail!("A profile must contain a JSON object.");
        }
        let destination = self.profile_dir(profile.id).join(CONFIG_FILE_NAME);
        if !destination.is_file() {
            bail!("The saved profile '{}' could not be found.", profile.name);
        }
        let backup = self.profile_backup_path(profile)?;
        fs::copy(&destination, &backup).context("could not back up the saved profile")?;

        let staged = self
            .profile_dir(profile.id)
            .join(".direct-input-editor.tmp");
        fs::write(&staged, serde_json::to_vec_pretty(document)?)
            .context("could not stage the edited profile")?;
        if let Err(error) = replace_file(&staged, &destination) {
            let _ = fs::copy(&backup, &destination);
            return Err(error).context("could not save the edited profile");
        }
        write_json(&self.profile_dir(profile.id).join("profile.json"), profile)
            .context("could not save the profile's editor metadata")?;
        Ok(backup)
    }

    pub fn matching_device(
        document: &serde_json::Value,
        vendor_id: u16,
        product_id: u16,
    ) -> Option<String> {
        document
            .get("Devices")?
            .as_object()?
            .keys()
            .find(|device| device_matches(document, device, vendor_id, product_id))
            .cloned()
    }

    pub fn set_binding(
        document: &mut serde_json::Value,
        action: &str,
        alternate: bool,
        device: &str,
        input_id: u64,
    ) -> Result<()> {
        let mapping = binding_section_mut(document, alternate)?
            .entry(action.to_owned())
            .or_insert_with(|| serde_json::json!({}));
        let mapping = mapping
            .as_object_mut()
            .context("the selected binding has an invalid JSON shape")?;
        mapping.insert("device".into(), serde_json::Value::String(device.into()));
        mapping.insert("id".into(), serde_json::Value::from(input_id));
        Ok(())
    }

    pub fn assign_profile_binding(
        &self,
        profile: &Profile,
        action: &str,
        alternate: bool,
        device: &str,
        input_id: u64,
    ) -> Result<PathBuf> {
        let mut document = self.load_profile_document(profile)?;
        let action = action.trim();
        if action.is_empty() || action.len() > 128 || action.chars().any(char::is_control) {
            bail!("enter a valid LMU action name of 128 characters or fewer");
        }
        let device_exists = document
            .get("Devices")
            .and_then(serde_json::Value::as_object)
            .is_some_and(|devices| devices.contains_key(device));
        if !device_exists {
            bail!("the detected device is not registered in this profile");
        }
        Self::set_binding(&mut document, action, alternate, device, input_id)?;
        self.save_profile_document(profile, &document)
    }

    pub fn clear_binding(
        document: &mut serde_json::Value,
        action: &str,
        alternate: bool,
    ) -> Result<()> {
        binding_section_mut(document, alternate)?.remove(action);
        Ok(())
    }

    pub fn remove_device(document: &mut serde_json::Value, device: &str) -> Result<usize> {
        let devices = document
            .get_mut("Devices")
            .and_then(serde_json::Value::as_object_mut)
            .context("the profile does not contain a valid Devices object")?;
        if devices.remove(device).is_none() {
            bail!("the selected device no longer exists in this profile");
        }

        let mut removed = 0;
        for section in ["Input", "Alternative Input"] {
            let Some(bindings) = document
                .get_mut(section)
                .and_then(serde_json::Value::as_object_mut)
            else {
                continue;
            };
            bindings.retain(|_, mapping| {
                let belongs_to_device =
                    mapping.get("device").and_then(serde_json::Value::as_str) == Some(device);
                removed += usize::from(belongs_to_device);
                !belongs_to_device
            });
        }
        Ok(removed)
    }

    pub fn binding_matches(
        &self,
        profiles: &[Profile],
        vendor_id: u16,
        product_id: u16,
        input_id: u64,
    ) -> Result<Vec<BindingMatch>> {
        let mut matches = Vec::new();
        for profile in profiles {
            let document = self.profile_document(profile)?;
            let mut bindings = Vec::new();
            collect_bindings(&document, "Input", false, &mut bindings);
            collect_bindings(&document, "Alternative Input", true, &mut bindings);
            for binding in bindings {
                if binding.input_id == input_id
                    && device_matches(&document, &binding.device, vendor_id, product_id)
                {
                    matches.push(BindingMatch {
                        profile_name: profile.name.clone(),
                        action: binding.action,
                        alternate: binding.alternate,
                    });
                }
            }
        }
        matches.sort_by(|a, b| a.profile_name.cmp(&b.profile_name));
        Ok(matches)
    }

    pub fn active_profile_has_unsaved_changes(&self) -> Result<Option<bool>> {
        let Some(active_id) = self.settings.active_profile else {
            return Ok(None);
        };
        let Some(profile) = self
            .profiles()?
            .into_iter()
            .find(|profile| profile.id == active_id)
        else {
            return Ok(None);
        };
        self.profile_has_live_changes(&profile)
    }

    pub fn profile_has_live_changes(&self, profile: &Profile) -> Result<Option<bool>> {
        let saved_path = self.profile_dir(profile.id).join(CONFIG_FILE_NAME);
        if !saved_path.is_file() || !self.settings.lmu_config_path.is_file() {
            return Ok(None);
        }
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&saved_path)?)
            .with_context(|| format!("{} is not valid JSON", saved_path.display()))?;
        let live: serde_json::Value = serde_json::from_slice(&fs::read(
            &self.settings.lmu_config_path,
        )?)
        .with_context(|| {
            format!(
                "{} is not valid JSON",
                self.settings.lmu_config_path.display()
            )
        })?;
        Ok(Some(saved != live))
    }

    fn profile_document(&self, profile: &Profile) -> Result<serde_json::Value> {
        let path = self.profile_dir(profile.id).join(CONFIG_FILE_NAME);
        serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("{} is not valid JSON", path.display()))
    }

    fn store_profile(&self, source: &Path, name: &str) -> Result<Profile> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Enter a profile name.");
        }
        validate_lmu_file(source)?;

        let profile = Profile {
            id: Uuid::new_v4(),
            name: name.to_owned(),
            created_at: unix_time()?,
            workspace_id: self.settings.active_workspace_id.clone(),
            assignments: Vec::new(),
            hotkey_slot: None,
            wheel_image: None,
            wheel_tags: Vec::new(),
            wheel_brand: None,
            wheel_name: None,
            class_tags: Vec::new(),
            custom_tags: Vec::new(),
            wheel_id: None,
            virtual_mapping: None,
        };
        let dir = self.profile_dir(profile.id);
        fs::create_dir_all(&dir)?;
        fs::copy(source, dir.join(CONFIG_FILE_NAME))
            .with_context(|| format!("could not copy {}", source.display()))?;
        write_json(&dir.join("profile.json"), &profile)?;
        Ok(profile)
    }

    pub fn activate(&mut self, profile: &Profile) -> Result<PathBuf> {
        let saved = self.profile_dir(profile.id).join(CONFIG_FILE_NAME);
        validate_lmu_file(&saved)?;

        let destination = self.settings.lmu_config_path.clone();
        let parent = destination
            .parent()
            .context("LMU path has no parent directory")?;
        fs::create_dir_all(parent)?;

        let backup = self
            .root
            .join("backups")
            .join(format!("direct input-{}.json", unix_time()?));
        if destination.exists() {
            fs::copy(&destination, &backup).context("could not create the safety backup")?;
        }

        let staged = parent.join(".lmukit-direct-input.tmp");
        fs::copy(&saved, &staged).context("could not stage the selected profile")?;
        if destination.exists() {
            fs::remove_file(&destination).context("could not replace LMU's current config")?;
        }
        if let Err(error) = fs::rename(&staged, &destination) {
            if backup.exists() {
                let _ = fs::copy(&backup, &destination);
            }
            return Err(error).context("could not install the selected profile");
        }

        self.settings.active_profile = Some(profile.id);
        self.save_settings()?;
        Ok(backup)
    }

    pub fn update_profile(&self, profile: &Profile) -> Result<PathBuf> {
        let source = &self.settings.lmu_config_path;
        validate_lmu_file(source)?;

        let destination = self.profile_dir(profile.id).join(CONFIG_FILE_NAME);
        if !destination.is_file() {
            bail!("The saved profile '{}' could not be found.", profile.name);
        }

        let backup = self.profile_backup_path(profile)?;
        fs::copy(&destination, &backup).context("could not back up the saved profile")?;

        let staged = self
            .profile_dir(profile.id)
            .join(".direct-input-update.tmp");
        fs::copy(source, &staged).context("could not stage LMU's current bindings")?;
        if let Err(error) = replace_file(&staged, &destination) {
            let _ = fs::copy(&backup, &destination);
            return Err(error).context("could not update the saved profile");
        }

        Ok(backup)
    }

    fn profile_backup_path(&self, profile: &Profile) -> Result<PathBuf> {
        Ok(self
            .root
            .join("backups")
            .join(format!("profile-{}-{}.json", profile.id, unix_time()?)))
    }

    pub fn delete(&mut self, profile: &Profile) -> Result<()> {
        fs::remove_dir_all(self.profile_dir(profile.id))?;
        let defaults_changed = self
            .settings
            .virtual_profile_defaults
            .iter()
            .any(|entry| entry.profile_id == profile.id)
            || self
                .settings
                .class_profile_defaults
                .iter()
                .any(|entry| entry.profile_id == profile.id);
        self.settings
            .virtual_profile_defaults
            .retain(|entry| entry.profile_id != profile.id);
        self.settings
            .class_profile_defaults
            .retain(|entry| entry.profile_id != profile.id);
        let active_changed = self.settings.active_profile == Some(profile.id);
        let last_virtual_changed = self.settings.last_virtual_profile == Some(profile.id);
        if active_changed {
            self.settings.active_profile = None;
        }
        if last_virtual_changed {
            self.settings.last_virtual_profile = None;
        }
        if active_changed || last_virtual_changed || defaults_changed {
            self.save_settings()?;
        }
        Ok(())
    }

    fn profile_dir(&self, id: Uuid) -> PathBuf {
        self.root.join("profiles").join(id.to_string())
    }
}

pub fn validate_companion_launch_presets(presets: &[CompanionLaunchPreset]) -> Result<()> {
    ensure!(presets.len() <= 24, "Keep at most 24 launch presets.");
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for preset in presets {
        let id = preset.id.trim();
        let name = preset.name.trim();
        ensure!(!id.is_empty(), "Every launch preset needs an ID.");
        ensure!(!name.is_empty(), "Every launch preset needs a name.");
        ensure!(
            name.chars().count() <= 40,
            "Launch preset names must be 40 characters or shorter."
        );
        ensure!(
            ids.insert(id.to_ascii_lowercase()),
            "Launch preset IDs must be unique."
        );
        ensure!(
            names.insert(name.to_ascii_lowercase()),
            "Launch preset names must be unique."
        );
        ensure!(
            preset.companion_apps.len() <= 32,
            "A launch preset can include at most 32 companion apps."
        );
    }
    Ok(())
}

pub fn validate_companion_apps(apps: &[CompanionApp]) -> Vec<CompanionAppIssue> {
    validate_companion_apps_where(apps, |_, app| app.enabled)
}

pub fn validate_companion_apps_for_mode(
    apps: &[CompanionApp],
    mode: LaunchMode,
) -> Vec<CompanionAppIssue> {
    validate_companion_apps_where(apps, |_, app| app.launches_in(mode))
}

fn validate_companion_apps_where(
    apps: &[CompanionApp],
    include: impl Fn(usize, &CompanionApp) -> bool,
) -> Vec<CompanionAppIssue> {
    let mut issues = Vec::new();
    let mut paths = BTreeMap::<String, usize>::new();

    for (index, app) in apps
        .iter()
        .enumerate()
        .filter(|(index, app)| include(*index, app))
    {
        if app.name.trim().is_empty() {
            issues.push(CompanionAppIssue {
                index,
                message: "Enter an app name.".to_owned(),
            });
        }

        if app.path.as_os_str().is_empty() {
            issues.push(CompanionAppIssue {
                index,
                message: "Choose the app's executable.".to_owned(),
            });
            continue;
        }

        let normalized_path = app
            .path
            .to_string_lossy()
            .trim()
            .replace('/', "\\")
            .to_lowercase();
        if let Some(first_index) = paths.insert(normalized_path, index) {
            issues.push(CompanionAppIssue {
                index,
                message: format!(
                    "This executable is already used by app {}.",
                    first_index + 1
                ),
            });
        }

        if !app.path.is_file() {
            issues.push(CompanionAppIssue {
                index,
                message: "The executable could not be found.".to_owned(),
            });
        } else if !app
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            issues.push(CompanionAppIssue {
                index,
                message: "Choose a Windows .exe file.".to_owned(),
            });
        }
    }

    issues
}

fn binding_section_mut(
    document: &mut serde_json::Value,
    alternate: bool,
) -> Result<&mut serde_json::Map<String, serde_json::Value>> {
    let section_name = if alternate {
        "Alternative Input"
    } else {
        "Input"
    };
    let root = document
        .as_object_mut()
        .context("the profile root is not a JSON object")?;
    root.entry(section_name)
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .with_context(|| format!("{section_name} is not a JSON object"))
}

fn replace_file(staged: &Path, destination: &Path) -> std::io::Result<()> {
    if destination.exists() {
        fs::remove_file(destination)?;
    }
    fs::rename(staged, destination)
}

fn add_archive_bytes(
    archive: &mut ZipWriter<File>,
    name: &str,
    bytes: &[u8],
    options: SimpleFileOptions,
) -> Result<()> {
    archive
        .start_file(name, options)
        .with_context(|| format!("could not add {name} to the Pivot backup"))?;
    archive
        .write_all(bytes)
        .with_context(|| format!("could not write {name} to the Pivot backup"))?;
    Ok(())
}

fn add_archive_directory(
    archive: &mut ZipWriter<File>,
    directory: &Path,
    archive_directory: &str,
    options: SimpleFileOptions,
) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)
        .with_context(|| format!("could not read {}", directory.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("a backup filename is not valid Unicode"))?;
        let archive_name = format!("{archive_directory}/{name}");
        if file_type.is_dir() {
            add_archive_directory(archive, &entry.path(), &archive_name, options)?;
        } else if file_type.is_file() {
            let mut bytes = Vec::new();
            File::open(entry.path())
                .with_context(|| format!("could not open {archive_name}"))?
                .read_to_end(&mut bytes)
                .with_context(|| format!("could not read {archive_name}"))?;
            add_archive_bytes(archive, &archive_name, &bytes, options)?;
        }
    }
    Ok(())
}

fn validate_portable_entry_name(name: &str) -> Result<()> {
    ensure!(
        !name.contains('\\') && !name.starts_with('/') && !name.contains('\0'),
        "Backup entry '{name}' has an unsafe filename."
    );
    ensure!(
        Path::new(name)
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_))),
        "Backup entry '{name}' has an unsafe path."
    );
    portable_payload_path(name)?;
    Ok(())
}

fn portable_payload_path(name: &str) -> Result<Option<PathBuf>> {
    if matches!(name, "manifest.json" | "RESTORE.txt") {
        return Ok(None);
    }
    if name == "settings.json" {
        return Ok(Some(PathBuf::from(name)));
    }
    let parts = name.split('/').collect::<Vec<_>>();
    ensure!(
        parts.len() == 3,
        "Backup entry '{name}' is not part of Pivot's portable settings format."
    );
    Uuid::parse_str(parts[1])
        .with_context(|| format!("Backup entry '{name}' has an invalid item ID."))?;
    match parts[0] {
        "profiles" => ensure!(
            matches!(parts[2], "profile.json" | CONFIG_FILE_NAME),
            "Backup entry '{name}' is not a supported profile file."
        ),
        "wheels" => ensure!(
            parts[2] == "wheel.json"
                || matches!(
                    parts[2],
                    "wheel-image.png" | "wheel-image.jpg" | "wheel-image.webp"
                ),
            "Backup entry '{name}' is not a supported wheel file."
        ),
        _ => bail!("Backup entry '{name}' is not part of Pivot's portable settings format."),
    }
    Ok(Some(PathBuf::from_iter(parts)))
}

fn validate_portable_payloads(files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    for (name, bytes) in files {
        let parts = name.split('/').collect::<Vec<_>>();
        if parts.len() != 3 {
            continue;
        }
        let directory_id = Uuid::parse_str(parts[1])?;
        match (parts[0], parts[2]) {
            ("profiles", "profile.json") => {
                let profile: Profile = serde_json::from_slice(bytes)
                    .with_context(|| format!("Profile metadata '{name}' is invalid."))?;
                ensure!(
                    profile.id == directory_id,
                    "Profile metadata '{name}' does not match its folder."
                );
            }
            ("profiles", CONFIG_FILE_NAME) => validate_lmu_bytes(bytes, name)?,
            ("wheels", "wheel.json") => {
                let wheel: Wheel = serde_json::from_slice(bytes)
                    .with_context(|| format!("Wheel metadata '{name}' is invalid."))?;
                ensure!(
                    wheel.id == directory_id,
                    "Wheel metadata '{name}' does not match its folder."
                );
                validate_wheel(&wheel)
                    .with_context(|| format!("Wheel metadata '{name}' is invalid."))?;
            }
            ("wheels", filename) if filename.starts_with("wheel-image.") => {
                validate_image_bytes(bytes)
                    .with_context(|| format!("Managed wheel image '{name}' is invalid."))?;
                ensure!(
                    image_extension(bytes).is_some_and(|extension| filename.ends_with(extension)),
                    "Managed wheel image '{name}' has the wrong file extension."
                );
            }
            _ => {}
        }
    }
    Ok(())
}

fn batch_path(path: &Path) -> String {
    path.display().to_string().replace('%', "%%")
}

fn device_matches(
    document: &serde_json::Value,
    device: &str,
    vendor_id: u16,
    product_id: u16,
) -> bool {
    device_usb_ids(document, device).is_some_and(|ids| ids == (vendor_id, product_id))
}

fn device_usb_ids(document: &serde_json::Value, device: &str) -> Option<(u16, u16)> {
    let guid = document
        .get("Devices")
        .and_then(|devices| devices.get(device))
        .and_then(|device| device.get("product guid"))
        .and_then(serde_json::Value::as_str)?;
    let data = guid.strip_prefix('{').and_then(|guid| guid.get(..8))?;
    let id = u32::from_str_radix(data, 16).ok()?;
    Some((id as u16, (id >> 16) as u16))
}

fn device_hardware_identity(
    document: &serde_json::Value,
    device: &str,
) -> Option<(String, String)> {
    let (vendor_id, product_id) = device_usb_ids(document, device)?;
    let name = document
        .get("Devices")
        .and_then(|devices| devices.get(device))
        .and_then(|device| device.get("name"))
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(device)
        .to_owned();
    Some((format!("hid:{vendor_id:04x}:{product_id:04x}"), name))
}

fn collect_bindings(
    document: &serde_json::Value,
    section: &str,
    alternate: bool,
    bindings: &mut Vec<Binding>,
) {
    let Some(entries) = document.get(section).and_then(serde_json::Value::as_object) else {
        return;
    };
    for (action, mapping) in entries {
        let Some(device) = mapping.get("device").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(input_id) = mapping.get("id").and_then(serde_json::Value::as_u64) else {
            continue;
        };
        bindings.push(Binding {
            action: action.clone(),
            device: device.to_owned(),
            input_id,
            alternate,
        });
    }
}

fn duplicate_profile_name(source: &Profile, profiles: &[Profile]) -> String {
    let existing = profiles
        .iter()
        .filter(|profile| profile.workspace_id == source.workspace_id)
        .map(|profile| profile.name.to_lowercase())
        .collect::<BTreeSet<_>>();
    for copy_number in 1.. {
        let suffix = if copy_number == 1 {
            " copy".to_owned()
        } else {
            format!(" copy {copy_number}")
        };
        let prefix_length = 100_usize.saturating_sub(suffix.chars().count());
        let candidate = format!(
            "{}{}",
            source.name.chars().take(prefix_length).collect::<String>(),
            suffix
        );
        if !existing.contains(&candidate.to_lowercase()) {
            return candidate;
        }
    }
    unreachable!("profile copy numbering cannot be exhausted")
}

fn imported_profile_name(path: &Path) -> Result<String> {
    if path.is_dir() {
        let metadata = path.join("profile.json");
        if metadata.is_file()
            && let Ok(profile) = serde_json::from_slice::<Profile>(&fs::read(metadata)?)
        {
            return Ok(profile.name);
        }
        return path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .context("the dropped profile folder has no usable name");
    }

    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .context("the dropped preset has no usable filename")?;
    if stem.eq_ignore_ascii_case("direct input") {
        return path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .context("place direct input.json in a named folder before importing it");
    }
    Ok(stem.to_owned())
}

pub fn default_lmu_path() -> PathBuf {
    PathBuf::from(
        r"C:\Program Files (x86)\Steam\steamapps\common\Le Mans Ultimate\UserData\player\direct input.json",
    )
}

pub fn default_lmu_settings_path() -> PathBuf {
    default_lmu_path().with_file_name("Settings.JSON")
}

pub fn default_assetto_corsa_path() -> PathBuf {
    PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\assettocorsa")
}

pub fn validate_assetto_corsa_root(path: &Path) -> Result<()> {
    ensure!(
        path.is_dir(),
        "The Assetto Corsa installation folder does not exist."
    );
    ensure!(
        path.join("acs.exe").is_file(),
        "The selected folder does not contain acs.exe. Choose Assetto Corsa's installation folder."
    );
    ensure!(
        path.join("content").join("cars").is_dir(),
        "The selected folder does not contain content\\cars. Choose Assetto Corsa's installation folder."
    );
    Ok(())
}

fn validate_lmu_file(path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!("No LMU config was found at {}", path.display());
    }
    validate_lmu_bytes(&fs::read(path)?, &path.display().to_string())
}

fn validate_lmu_bytes(bytes: &[u8], label: &str) -> Result<()> {
    let document: serde_json::Value =
        serde_json::from_slice(bytes).with_context(|| format!("{label} is not valid JSON"))?;
    if !document.is_object() {
        bail!("{label} does not contain a JSON object");
    }
    Ok(())
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let staged = path.with_extension("json.tmp");
    fs::write(&staged, serde_json::to_vec_pretty(value)?)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(staged, path)?;
    Ok(())
}

fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn validate_image_bytes(bytes: &[u8]) -> Result<()> {
    const MAX_IMAGE_SIZE: usize = 8 * 1024 * 1024;
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_SIZE {
        bail!("Wheel images must be between 1 byte and 8 MB.");
    }
    if image_extension(bytes).is_none() {
        bail!("Wheel images must be PNG, JPEG, or WebP files.");
    }
    Ok(())
}

fn validate_virtual_layout(layout: &[VirtualLayoutEntry]) -> Result<()> {
    ensure!(
        layout.len() <= 128,
        "Virtual layout cannot contain more than 128 actions."
    );
    let mut actions = BTreeSet::new();
    let mut buttons = BTreeSet::new();
    for entry in layout {
        validate_virtual_label(&entry.logical_action, "Logical action")?;
        ensure!(
            actions.insert(entry.logical_action.to_lowercase()),
            "Logical action '{}' appears more than once.",
            entry.logical_action
        );
        ensure!(
            (1..=128).contains(&entry.virtual_button),
            "Virtual button {} is outside the supported range 1..=128.",
            entry.virtual_button
        );
        ensure!(
            buttons.insert(entry.virtual_button),
            "Virtual button {} is assigned more than once.",
            entry.virtual_button
        );
    }
    Ok(())
}

fn validate_workspace_virtual_layouts(
    layouts: &[WorkspaceVirtualLayout],
    workspaces: &[Workspace],
) -> Result<()> {
    let workspace_ids = workspaces
        .iter()
        .map(|workspace| workspace.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    for entry in layouts {
        validate_virtual_label(&entry.workspace_id, "Workspace layout ID")?;
        ensure!(
            entry.workspace_id != LMU_WORKSPACE_ID,
            "The LMU virtual layout must remain in its compatibility fields."
        );
        ensure!(
            workspace_ids.contains(entry.workspace_id.as_str()),
            "A virtual layout references a missing workspace."
        );
        ensure!(
            seen.insert(entry.workspace_id.to_lowercase()),
            "A workspace has more than one virtual layout."
        );
        validate_virtual_layout(&entry.layout)?;
        validate_manual_virtual_actions(&entry.layout, &entry.manual_actions)?;
    }
    Ok(())
}

fn validate_workspace_clutch_settings(
    settings: &[WorkspaceClutchSettings],
    workspaces: &[Workspace],
) -> Result<()> {
    let workspace_ids = workspaces
        .iter()
        .map(|workspace| workspace.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    for entry in settings {
        ensure!(
            workspace_ids.contains(entry.workspace_id.as_str()),
            "Clutch settings reference a missing workspace."
        );
        ensure!(
            seen.insert(entry.workspace_id.to_lowercase()),
            "A workspace has more than one clutch output configuration."
        );
        ensure!(
            entry.shared_bite_point_percent <= 100,
            "Shared bite point must be between 0% and 100%."
        );
    }
    Ok(())
}

fn validate_manual_virtual_actions(
    layout: &[VirtualLayoutEntry],
    manual_actions: &[String],
) -> Result<()> {
    let layout_actions = layout
        .iter()
        .map(|entry| entry.logical_action.to_lowercase())
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    for action in manual_actions {
        validate_virtual_label(action, "Manually named action")?;
        let normalized = action.to_lowercase();
        ensure!(
            seen.insert(normalized.clone()),
            "Manually named action '{action}' appears more than once."
        );
        ensure!(
            layout_actions.contains(&normalized),
            "Manually named action '{action}' has no virtual button."
        );
    }
    Ok(())
}

fn validate_virtual_mapping(
    mapping: &VirtualProfileMapping,
    layout: &[VirtualLayoutEntry],
) -> Result<()> {
    validate_virtual_layout(layout)?;
    ensure!(
        mapping.buttons.len() <= 512,
        "A virtual profile cannot contain more than 512 button mappings."
    );
    let actions = layout
        .iter()
        .map(|entry| entry.logical_action.as_str())
        .collect::<BTreeSet<_>>();
    let mut sources = BTreeMap::<_, BTreeSet<_>>::new();
    let mut hold_sources = BTreeSet::new();
    let mut occupied_controls = BTreeSet::new();
    for entry in &mapping.buttons {
        validate_virtual_label(&entry.device_id, "Input device ID")?;
        validate_virtual_label(&entry.logical_action, "Logical action")?;
        ensure!(
            entry.physical_button > 0,
            "Physical button IDs must be greater than zero."
        );
        occupied_controls.insert((entry.device_id.clone(), entry.physical_button));
        ensure!(
            entry.modifiers.len() <= 4,
            "A button mapping cannot have more than four modifiers."
        );
        let mut modifiers = BTreeSet::new();
        for modifier in &entry.modifiers {
            validate_virtual_label(&modifier.device_id, "Modifier device ID")?;
            ensure!(
                modifier.physical_button > 0,
                "Modifier button IDs must be greater than zero."
            );
            occupied_controls.insert((modifier.device_id.clone(), modifier.physical_button));
            ensure!(
                !(modifier.device_id == entry.device_id
                    && modifier.physical_button == entry.physical_button),
                "A physical button cannot modify itself."
            );
            ensure!(
                modifiers.insert((modifier.device_id.clone(), modifier.physical_button)),
                "The same modifier button cannot appear twice."
            );
        }
        let source = (
            entry.device_id.clone(),
            entry.physical_button,
            modifiers.into_iter().collect::<Vec<_>>(),
        );
        if let Some(hold) = &entry.hold {
            validate_virtual_label(&hold.logical_action, "Hold logical action")?;
            if hold.hold_only {
                ensure!(
                    hold.logical_action == entry.logical_action,
                    "A hold-only mapping must activate its mapped action."
                );
            } else {
                ensure!(
                    hold.logical_action != entry.logical_action,
                    "Press and hold actions must be different."
                );
            }
            ensure!(
                (250..=3_000).contains(&hold.duration_ms),
                "Button hold duration must be between 250 and 3000 milliseconds."
            );
            ensure!(
                actions.contains(hold.logical_action.as_str()),
                "Hold logical action '{}' is missing from the shared virtual layout.",
                hold.logical_action
            );
            ensure!(
                hold_sources.insert(source.clone()),
                "A physical button chord cannot define more than one hold action."
            );
        }
        let source_actions = sources.entry(source).or_default();
        ensure!(
            source_actions.insert(entry.logical_action.to_lowercase()),
            "The same physical button chord cannot target the same action more than once."
        );
        ensure!(
            source_actions.len() <= 8,
            "A physical button chord cannot trigger more than eight actions."
        );
        ensure!(
            actions.contains(entry.logical_action.as_str()),
            "Logical action '{}' is missing from the shared virtual layout.",
            entry.logical_action
        );
    }
    for source in hold_sources {
        ensure!(
            sources
                .get(&source)
                .is_some_and(|actions| actions.len() == 1),
            "A hold-enabled control cannot trigger multiple press actions."
        );
    }
    validate_system_action_bindings(&mapping.system_actions)?;
    if let Some(clutch) = &mapping.clutch {
        validate_virtual_clutch_mapping(clutch)?;
    }
    ensure!(
        mapping.analog_axes.len() <= 8,
        "A profile cannot contain more than eight analog axis mappings."
    );
    let mut analog_names = BTreeSet::new();
    let mut analog_outputs = BTreeSet::new();
    for analog in &mapping.analog_axes {
        validate_virtual_label(&analog.name, "Analog mapping name")?;
        validate_axis_input(&analog.input)?;
        ensure!(
            analog_names.insert(analog.name.to_lowercase()),
            "Analog mapping names must be unique."
        );
        ensure!(
            analog_outputs.insert(analog.virtual_axis),
            "Two analog mappings cannot write the same virtual axis."
        );
    }
    ensure!(
        mapping.encoder_groups.len() <= 8,
        "A virtual profile cannot contain more than eight encoders."
    );
    let mut encoder_names = BTreeSet::new();
    for encoder in &mapping.encoder_groups {
        validate_virtual_label(&encoder.name, "Encoder name")?;
        ensure!(
            encoder_names.insert(encoder.name.to_lowercase()),
            "Encoder names must be unique."
        );
        ensure!(
            !encoder.modes.is_empty() && encoder.modes.len() <= 8,
            "An encoder must contain between one and eight modes."
        );
        ensure!(
            encoder.modes.len() == 1 || encoder.cycle.is_some(),
            "An encoder with multiple modes requires a mode control."
        );
        for control in [&encoder.clockwise, &encoder.counterclockwise]
            .into_iter()
            .chain(encoder.cycle.iter())
        {
            validate_virtual_label(&control.device_id, "Encoder device ID")?;
            ensure!(
                control.physical_button > 0,
                "Encoder button IDs must be greater than zero."
            );
            ensure!(
                occupied_controls.insert((control.device_id.clone(), control.physical_button)),
                "Encoder controls cannot be shared with another profile control."
            );
        }
        let mut mode_names = BTreeSet::new();
        for mode in &encoder.modes {
            validate_virtual_label(&mode.name, "Encoder mode name")?;
            ensure!(
                mode_names.insert(mode.name.to_lowercase()),
                "Encoder mode names must be unique within an encoder."
            );
            for action in [&mode.clockwise_action, &mode.counterclockwise_action] {
                validate_virtual_label(action, "Encoder logical action")?;
                ensure!(
                    actions.contains(action.as_str()),
                    "Encoder logical action '{action}' is missing from the shared virtual layout."
                );
            }
        }
    }
    Ok(())
}

fn validate_virtual_clutch_mapping(mapping: &VirtualClutchMapping) -> Result<()> {
    fn validate_input(input: &VirtualClutchInput) -> Result<()> {
        match input {
            VirtualClutchInput::Button {
                device_id,
                physical_button,
                ..
            } => {
                validate_virtual_label(device_id, "Clutch input device ID")?;
                ensure!(
                    *physical_button > 0,
                    "Physical button IDs must be greater than zero."
                );
                Ok(())
            }
            VirtualClutchInput::Axis(input) => validate_axis_input(input),
        }
    }
    fn source_key(input: &VirtualClutchInput) -> (&str, &'static str, u32) {
        match input {
            VirtualClutchInput::Button {
                device_id,
                physical_button,
                ..
            } => (device_id, "button", *physical_button),
            VirtualClutchInput::Axis(input) => (&input.device_id, "axis", input.physical_axis),
        }
    }
    match mapping {
        VirtualClutchMapping::Direct { input } => validate_axis_input(input),
        VirtualClutchMapping::Dual {
            full,
            bite,
            bite_point_percent,
            ..
        } => {
            validate_input(full)?;
            validate_input(bite)?;
            ensure!(
                source_key(full) != source_key(bite),
                "Full and bite clutch inputs must be independent."
            );
            ensure!(
                *bite_point_percent <= 100,
                "Bite point must be between 0% and 100%."
            );
            Ok(())
        }
        VirtualClutchMapping::Combined {
            input,
            firmware_bite_point_percent,
            bite_point_percent,
            ..
        } => {
            validate_axis_input(input)?;
            ensure!(
                *bite_point_percent <= 100,
                "Bite point must be between 0% and 100%."
            );
            ensure!(
                firmware_bite_point_percent.is_none_or(|value| value <= 100),
                "Firmware bite point must be between 0% and 100%."
            );
            Ok(())
        }
    }
}

fn validate_axis_input(input: &VirtualAxisInput) -> Result<()> {
    validate_virtual_label(&input.device_id, "Analog input device ID")?;
    ensure!(
        input.physical_axis > 0,
        "Physical axis IDs must be greater than zero."
    );
    ensure!(
        input.calibration.minimum < input.calibration.maximum,
        "Axis calibration minimum must be below its maximum."
    );
    ensure!(
        input.calibration.released_deadzone_percent < 50,
        "Released axis deadzone must be below 50%."
    );
    ensure!(
        input.calibration.engaged_deadzone_percent < 50,
        "Engaged axis deadzone must be below 50%."
    );
    ensure!(
        u16::from(input.calibration.released_deadzone_percent)
            + u16::from(input.calibration.engaged_deadzone_percent)
            < 100,
        "Axis deadzones consume the whole calibrated range."
    );
    Ok(())
}

fn validate_system_action_bindings(bindings: &[SystemActionBinding]) -> Result<()> {
    ensure!(
        bindings.len() <= 128,
        "There cannot be more than 128 system action bindings."
    );
    let mut seen = BTreeSet::new();
    for binding in bindings {
        validate_virtual_label(&binding.device_id, "Input device ID")?;
        ensure!(
            binding.physical_button > 0,
            "Physical button IDs must be greater than zero."
        );
        ensure!(
            binding.modifiers.len() <= 4,
            "A system action cannot have more than four modifiers."
        );
        let mut modifiers = BTreeSet::new();
        for modifier in &binding.modifiers {
            validate_virtual_label(&modifier.device_id, "Modifier device ID")?;
            ensure!(
                modifier.physical_button > 0,
                "Modifier button IDs must be greater than zero."
            );
            ensure!(
                !(modifier.device_id == binding.device_id
                    && modifier.physical_button == binding.physical_button),
                "A physical button cannot modify itself."
            );
            ensure!(
                modifiers.insert((modifier.device_id.clone(), modifier.physical_button)),
                "The same modifier button cannot appear twice."
            );
        }
        if let SystemAction::Microphone {
            device: AudioDeviceTarget::Specific { device_id },
            ..
        } = &binding.action
        {
            validate_virtual_label(device_id, "Microphone device ID")?;
        }
        if let SystemAction::ApplicationVolume {
            executable,
            step_percent,
            ..
        } = &binding.action
        {
            validate_virtual_label(executable, "Application executable")?;
            ensure!(
                executable.to_ascii_lowercase().ends_with(".exe"),
                "Application volume targets must be Windows executable names."
            );
            ensure!(
                (1..=25).contains(step_percent),
                "Application volume steps must be between 1% and 25%."
            );
        }
        ensure!(
            seen.insert((
                binding.device_id.clone(),
                binding.physical_button,
                modifiers.into_iter().collect::<Vec<_>>(),
                serde_json::to_string(&binding.action)?,
            )),
            "The same physical button chord cannot target the same system action more than once."
        );
    }
    Ok(())
}

fn same_virtual_button_control(left: &VirtualButtonMapping, right: &VirtualButtonMapping) -> bool {
    left.device_id == right.device_id
        && left.physical_button == right.physical_button
        && left
            .modifiers
            .iter()
            .map(|modifier| (&modifier.device_id, modifier.physical_button))
            .collect::<BTreeSet<_>>()
            == right
                .modifiers
                .iter()
                .map(|modifier| (&modifier.device_id, modifier.physical_button))
                .collect::<BTreeSet<_>>()
}

fn apply_virtual_button_mapping(
    mapping: &mut VirtualProfileMapping,
    proposed: &VirtualButtonMapping,
    conflict_resolution: VirtualButtonConflictResolution,
) -> Result<()> {
    let mut proposed = proposed.clone();
    if proposed.hold.is_none() {
        proposed.hold = mapping
            .buttons
            .iter()
            .find(|entry| {
                same_virtual_button_control(entry, &proposed)
                    && entry.logical_action == proposed.logical_action
            })
            .and_then(|entry| entry.hold.clone());
    }
    let same_control_has_hold = mapping
        .buttons
        .iter()
        .any(|entry| same_virtual_button_control(entry, &proposed) && entry.hold.is_some());
    let conflicting_actions = mapping
        .buttons
        .iter()
        .filter(|entry| same_virtual_button_control(entry, &proposed))
        .filter(|entry| entry.logical_action != proposed.logical_action)
        .map(|entry| entry.logical_action.clone())
        .collect::<BTreeSet<_>>();
    let has_conflicts = !conflicting_actions.is_empty();
    if has_conflicts {
        ensure!(
            conflict_resolution != VirtualButtonConflictResolution::Reject,
            "That control is already mapped to {}. Choose whether to also trigger or replace the existing mapping.",
            conflicting_actions
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    ensure!(
        conflict_resolution != VirtualButtonConflictResolution::AlsoTrigger
            || !has_conflicts
            || (!same_control_has_hold && proposed.hold.is_none()),
        "A hold-enabled control cannot trigger multiple press actions. Replace the existing mapping instead."
    );
    mapping.buttons.retain(|entry| {
        let same_control = same_virtual_button_control(entry, &proposed);
        if conflict_resolution == VirtualButtonConflictResolution::Replace {
            !same_control
        } else {
            !(same_control && entry.logical_action == proposed.logical_action)
        }
    });
    mapping.buttons.push(proposed);
    Ok(())
}

fn validate_virtual_label(value: &str, label: &str) -> Result<()> {
    ensure!(!value.trim().is_empty(), "{label} must not be empty.");
    ensure!(value == value.trim(), "{label} must not have outer spaces.");
    ensure!(
        value.chars().count() <= 120,
        "{label} must be 120 characters or shorter."
    );
    Ok(())
}

fn validate_wheel(wheel: &Wheel) -> Result<()> {
    ensure!(
        wheel.control_labels.len() <= 256,
        "A wheel cannot have more than 256 labelled controls."
    );
    let mut controls = BTreeSet::new();
    for entry in &wheel.control_labels {
        validate_virtual_label(&entry.device_id, "Input device ID")?;
        ensure!(
            entry.physical_button > 0,
            "Physical button IDs must be greater than zero."
        );
        ensure!(
            !entry.label.trim().is_empty() && entry.label == entry.label.trim(),
            "Control labels must not be empty or have outer spaces."
        );
        ensure!(
            entry.label.chars().count() <= 60,
            "Control labels must be 60 characters or shorter."
        );
        ensure!(
            controls.insert((entry.device_id.as_str(), entry.physical_button)),
            "A wheel cannot label the same physical control more than once."
        );
    }
    Ok(())
}

fn normalize_tags(tags: Vec<String>) -> Result<Vec<String>> {
    let mut normalized = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > 40 {
            bail!("Category names must be 40 characters or shorter.");
        }
        if !normalized
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(tag))
        {
            normalized.push(tag.to_owned());
        }
    }
    if normalized.len() > 12 {
        bail!("A profile can have at most 12 categories of each type.");
    }
    normalized.sort_by_key(|tag| tag.to_lowercase());
    Ok(normalized)
}

fn normalize_optional_label(value: Option<String>) -> Result<Option<String>> {
    let value = value.unwrap_or_default();
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.chars().count() > 60 {
        bail!("Wheel brand and name must be 60 characters or shorter.");
    }
    Ok(Some(value.to_owned()))
}

fn unix_time() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_virtual_mappings_load_without_system_actions() {
        let mapping: VirtualProfileMapping =
            serde_json::from_str(r#"{"buttons":[],"encoder_groups":[]}"#).unwrap();

        assert!(mapping.system_actions.is_empty());
        assert!(mapping.clutch.is_none());
        assert!(mapping.analog_axes.is_empty());
    }

    #[test]
    fn clutch_mapping_round_trips_with_profile_calibration() {
        let mapping = VirtualClutchMapping::Dual {
            full: VirtualClutchInput::Axis(VirtualAxisInput {
                device_id: "hid:3670:0500".into(),
                device_name: "Simagic wheelbase".into(),
                physical_axis: 3,
                calibration: VirtualAxisCalibration {
                    minimum: 240,
                    maximum: 65_100,
                    inverted: true,
                    released_deadzone_percent: 2,
                    engaged_deadzone_percent: 3,
                },
            }),
            bite: VirtualClutchInput::Button {
                device_id: "hid:3670:0500".into(),
                device_name: "Simagic wheelbase".into(),
                physical_button: 18,
            },
            bite_point_percent: 47,
            use_workspace_bite_point: false,
        };

        let json = serde_json::to_string(&mapping).unwrap();
        assert_eq!(
            serde_json::from_str::<VirtualClutchMapping>(&json).unwrap(),
            mapping
        );
    }

    #[test]
    fn rejects_clutch_and_generic_mapping_on_the_same_virtual_axis() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        let profile = store.create_virtual_profile("Dual clutch").unwrap();
        store
            .set_workspace_clutch_settings(WorkspaceClutchSettings {
                workspace_id: LMU_WORKSPACE_ID.into(),
                virtual_axis: VirtualAxisId::Z,
                shared_bite_point_percent: 50,
            })
            .unwrap();
        let input = |axis| VirtualAxisInput {
            device_id: "wheel".into(),
            device_name: "Wheel".into(),
            physical_axis: axis,
            calibration: VirtualAxisCalibration {
                minimum: 0,
                maximum: 65_535,
                inverted: false,
                released_deadzone_percent: 0,
                engaged_deadzone_percent: 0,
            },
        };
        let mapping = VirtualProfileMapping {
            clutch: Some(VirtualClutchMapping::Direct { input: input(1) }),
            analog_axes: vec![VirtualAnalogAxisMapping {
                name: "Handbrake".into(),
                input: input(2),
                virtual_axis: VirtualAxisId::Z,
            }],
            ..VirtualProfileMapping::default()
        };

        assert!(
            store
                .set_profile_virtual_mapping(profile.id, Some(mapping))
                .unwrap_err()
                .to_string()
                .contains("cannot write the same vJoy axis")
        );
    }

    #[test]
    fn system_microphone_actions_round_trip_without_transient_mute_state() {
        let binding = SystemActionBinding {
            device_id: "wheel".into(),
            device_name: "Wheel".into(),
            physical_button: 12,
            modifiers: vec![VirtualButtonModifier {
                device_id: "wheel".into(),
                device_name: "Wheel".into(),
                physical_button: 4,
            }],
            play_feedback_sound: true,
            action: SystemAction::Microphone {
                operation: MicrophoneOperation::Toggle,
                device: AudioDeviceTarget::Default {
                    role: AudioDeviceRole::Communications,
                },
            },
        };

        let json = serde_json::to_string(&binding).unwrap();
        assert!(!json.contains("muted"));
        assert_eq!(
            serde_json::from_str::<SystemActionBinding>(&json).unwrap(),
            binding
        );
    }

    #[test]
    fn older_system_actions_enable_feedback_sound_by_default() {
        let binding: SystemActionBinding = serde_json::from_str(
            r#"{"device_id":"wheel","physical_button":12,"action":{"type":"microphone","operation":"toggle","device":{"type":"default","role":"communications"}}}"#,
        )
        .unwrap();

        assert!(binding.play_feedback_sound);
    }

    #[test]
    fn application_volume_actions_round_trip_with_a_stable_executable_target() {
        let binding = SystemActionBinding {
            device_id: "wheel".into(),
            device_name: "Wheel".into(),
            physical_button: 7,
            modifiers: Vec::new(),
            play_feedback_sound: false,
            action: SystemAction::ApplicationVolume {
                operation: ApplicationVolumeOperation::Increase,
                executable: "Le Mans Ultimate.exe".into(),
                step_percent: 5,
            },
        };

        let json = serde_json::to_string(&binding).unwrap();
        assert_eq!(
            serde_json::from_str::<SystemActionBinding>(&json).unwrap(),
            binding
        );
        validate_system_action_bindings(&[binding]).unwrap();
    }

    #[test]
    fn preserves_unrecognised_future_system_actions_instead_of_rejecting_settings() {
        let json = r#"{"device_id":"wheel","physical_button":9,"action":{"type":"future_action","operation":"toggle","nested":{"enabled":true}}}"#;

        let binding: SystemActionBinding = serde_json::from_str(json).unwrap();

        assert!(matches!(
            &binding.action,
            SystemAction::Unsupported { action_type, fields }
                if action_type == "future_action"
                    && fields.get("operation") == Some(&serde_json::json!("toggle"))
                    && fields.get("nested") == Some(&serde_json::json!({"enabled": true}))
        ));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&serde_json::to_string(&binding).unwrap())
                .unwrap(),
            serde_json::from_str::<serde_json::Value>(json).unwrap()
        );
        validate_system_action_bindings(&[binding]).unwrap();
    }

    #[test]
    fn validates_an_assetto_corsa_installation_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("assettocorsa");
        fs::create_dir_all(root.join("content").join("cars")).unwrap();

        let missing_executable = validate_assetto_corsa_root(&root).unwrap_err();
        assert!(missing_executable.to_string().contains("acs.exe"));

        fs::write(root.join("acs.exe"), []).unwrap();
        validate_assetto_corsa_root(&root).unwrap();
        assert!(validate_assetto_corsa_root(&root.join("content")).is_err());
    }

    #[test]
    fn resolves_the_most_specific_virtual_button_mapping() {
        let mapping = VirtualProfileMapping {
            buttons: vec![
                VirtualButtonMapping {
                    device_id: "wheel".into(),
                    device_name: "Test wheel".into(),
                    physical_button: 5,
                    modifiers: Vec::new(),
                    logical_action: "pit_limiter".into(),
                    hold: None,
                },
                VirtualButtonMapping {
                    device_id: "wheel".into(),
                    device_name: "Test wheel".into(),
                    physical_button: 5,
                    modifiers: vec![VirtualButtonModifier {
                        device_id: "wheel".into(),
                        device_name: "Test wheel".into(),
                        physical_button: 1,
                    }],
                    logical_action: "recenter_vr".into(),
                    hold: None,
                },
            ],
            encoder_groups: Vec::new(),
            system_actions: Vec::new(),
            clutch: None,
            analog_axes: Vec::new(),
        };

        let base = resolve_virtual_button_mappings(&mapping, "wheel", 5, &[]);
        assert_eq!(base[0].logical_action, "pit_limiter");

        let modified =
            resolve_virtual_button_mappings(&mapping, "wheel", 5, &[("wheel".into(), 1)]);
        assert_eq!(modified[0].logical_action, "recenter_vr");

        let unrelated =
            resolve_virtual_button_mappings(&mapping, "wheel", 5, &[("wheel".into(), 9)]);
        assert_eq!(unrelated[0].logical_action, "pit_limiter");
        assert!(resolve_virtual_button_mappings(&mapping, "wheel", 8, &[]).is_empty());
    }

    #[test]
    fn requires_confirmation_before_replacing_a_virtual_button_mapping() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo", br#"{"Input":{}}"#)
            .unwrap();
        store.settings.virtual_layout = vec![
            VirtualLayoutEntry {
                logical_action: "pit_limiter".into(),
                virtual_button: 1,
            },
            VirtualLayoutEntry {
                logical_action: "headlights".into(),
                virtual_button: 2,
            },
        ];
        let mapping = |logical_action: &str| VirtualButtonMapping {
            device_id: "wheel".into(),
            device_name: "Test wheel".into(),
            physical_button: 5,
            modifiers: Vec::new(),
            logical_action: logical_action.into(),
            hold: None,
        };

        store
            .assign_profile_virtual_button(
                profile.id,
                mapping("pit_limiter"),
                VirtualButtonConflictResolution::Reject,
            )
            .unwrap();
        assert_eq!(
            store
                .virtual_button_conflicts(profile.id, &mapping("headlights"))
                .unwrap(),
            vec!["pit_limiter"]
        );
        assert!(
            store
                .assign_profile_virtual_button(
                    profile.id,
                    mapping("headlights"),
                    VirtualButtonConflictResolution::Reject,
                )
                .is_err()
        );
        let unchanged = store
            .profiles()
            .unwrap()
            .into_iter()
            .find(|entry| entry.id == profile.id)
            .unwrap()
            .virtual_mapping
            .unwrap();
        assert_eq!(unchanged.buttons[0].logical_action, "pit_limiter");

        let replaced = store
            .assign_profile_virtual_button(
                profile.id,
                mapping("headlights"),
                VirtualButtonConflictResolution::Replace,
            )
            .unwrap();
        assert_eq!(replaced.buttons.len(), 1);
        assert_eq!(replaced.buttons[0].logical_action, "headlights");
    }

    #[test]
    fn stores_and_validates_an_exclusive_button_hold_action() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo", br#"{"Input":{}}"#)
            .unwrap();
        store.settings.virtual_layout = vec![
            VirtualLayoutEntry {
                logical_action: "Ignition".into(),
                virtual_button: 1,
            },
            VirtualLayoutEntry {
                logical_action: "Starter".into(),
                virtual_button: 2,
            },
        ];
        let mut mapping = VirtualButtonMapping {
            device_id: "wheel".into(),
            device_name: "Test wheel".into(),
            physical_button: 5,
            modifiers: Vec::new(),
            logical_action: "Ignition".into(),
            hold: None,
        };
        store
            .assign_profile_virtual_button(
                profile.id,
                mapping.clone(),
                VirtualButtonConflictResolution::Reject,
            )
            .unwrap();

        mapping.hold = Some(VirtualButtonHold {
            logical_action: "Starter".into(),
            duration_ms: 600,
            hold_only: false,
        });
        let saved = store
            .configure_profile_virtual_button_hold(profile.id, mapping.clone())
            .unwrap();
        assert_eq!(saved.buttons[0].hold, mapping.hold);
        let recaptured = store
            .assign_profile_virtual_button(
                profile.id,
                VirtualButtonMapping {
                    hold: None,
                    ..mapping.clone()
                },
                VirtualButtonConflictResolution::Reject,
            )
            .unwrap();
        assert_eq!(recaptured.buttons[0].hold, mapping.hold);
        assert_eq!(
            Store::open_at(temp.path().join("lmukit"))
                .unwrap()
                .profiles()
                .unwrap()
                .into_iter()
                .find(|entry| entry.id == profile.id)
                .unwrap()
                .virtual_mapping
                .unwrap()
                .buttons[0]
                .hold,
            mapping.hold
        );

        mapping.hold = Some(VirtualButtonHold {
            logical_action: "Ignition".into(),
            duration_ms: 500,
            hold_only: true,
        });
        let hold_only = store
            .configure_profile_virtual_button_hold(profile.id, mapping.clone())
            .unwrap();
        assert_eq!(hold_only.buttons[0].hold, mapping.hold);

        mapping.hold = Some(VirtualButtonHold {
            logical_action: "Starter".into(),
            duration_ms: 100,
            hold_only: false,
        });
        assert!(
            store
                .configure_profile_virtual_button_hold(profile.id, mapping)
                .is_err()
        );
    }

    #[test]
    fn allows_a_control_to_explicitly_trigger_multiple_actions() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo", br#"{"Input":{}}"#)
            .unwrap();
        store.settings.virtual_layout = vec![
            VirtualLayoutEntry {
                logical_action: "Recenter VR".into(),
                virtual_button: 1,
            },
            VirtualLayoutEntry {
                logical_action: "RaceLab — Recenter VR".into(),
                virtual_button: 2,
            },
        ];
        let mapping = |logical_action: &str| VirtualButtonMapping {
            device_id: "wheel".into(),
            device_name: "Test wheel".into(),
            physical_button: 5,
            modifiers: vec![VirtualButtonModifier {
                device_id: "wheel".into(),
                device_name: "Test wheel".into(),
                physical_button: 4,
            }],
            logical_action: logical_action.into(),
            hold: None,
        };

        store
            .assign_profile_virtual_button(
                profile.id,
                mapping("Recenter VR"),
                VirtualButtonConflictResolution::Reject,
            )
            .unwrap();
        let shared = store
            .assign_profile_virtual_button(
                profile.id,
                mapping("RaceLab — Recenter VR"),
                VirtualButtonConflictResolution::AlsoTrigger,
            )
            .unwrap();

        assert_eq!(shared.buttons.len(), 2);
        assert_eq!(
            resolve_virtual_button_mappings(&shared, "wheel", 5, &[("wheel".into(), 4)])
                .into_iter()
                .map(|entry| entry.logical_action.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["RaceLab — Recenter VR", "Recenter VR"])
        );
    }

    #[test]
    fn shares_one_control_across_profiles_for_the_same_wheel_only() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();
        let other_wheel = store.create_wheel(None, "FX Pro".into()).unwrap();
        let first = store.create_virtual_profile("GT3").unwrap();
        let second = store.create_virtual_profile("Hypercar").unwrap();
        let unrelated = store.create_virtual_profile("Other wheel").unwrap();
        store
            .assign_profile_wheel(first.id, Some(wheel.id))
            .unwrap();
        store
            .assign_profile_wheel(second.id, Some(wheel.id))
            .unwrap();
        store
            .assign_profile_wheel(unrelated.id, Some(other_wheel.id))
            .unwrap();
        store.settings.virtual_layout = vec![VirtualLayoutEntry {
            logical_action: "FFBHub — Toggle overlay".into(),
            virtual_button: 1,
        }];
        let proposed = VirtualButtonMapping {
            device_id: "wheel".into(),
            device_name: "GT Neo".into(),
            physical_button: 12,
            modifiers: Vec::new(),
            logical_action: "FFBHub — Toggle overlay".into(),
            hold: None,
        };

        let (_, count) = store
            .assign_wheel_virtual_button(
                first.id,
                proposed.clone(),
                VirtualButtonConflictResolution::AlsoTrigger,
                false,
            )
            .unwrap();
        assert_eq!(count, 2);
        let profiles = store.profiles().unwrap();
        for id in [first.id, second.id] {
            assert_eq!(
                profiles
                    .iter()
                    .find(|profile| profile.id == id)
                    .unwrap()
                    .virtual_mapping
                    .as_ref()
                    .unwrap()
                    .buttons,
                vec![proposed.clone()]
            );
        }
        assert!(
            profiles
                .iter()
                .find(|profile| profile.id == unrelated.id)
                .unwrap()
                .virtual_mapping
                .is_none()
        );
    }

    #[test]
    fn replaces_one_actions_old_bindings_across_wheel_profiles() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let wheel = store.create_wheel(None, "Shared wheel".into()).unwrap();
        let first = store.create_virtual_profile("First").unwrap();
        let second = store.create_virtual_profile("Second").unwrap();
        store
            .assign_profile_wheel(first.id, Some(wheel.id))
            .unwrap();
        store
            .assign_profile_wheel(second.id, Some(wheel.id))
            .unwrap();
        store.settings.virtual_layout = vec![VirtualLayoutEntry {
            logical_action: "Pit limiter".into(),
            virtual_button: 1,
        }];
        for (profile_id, button) in [(first.id, 4), (second.id, 9)] {
            store
                .assign_profile_virtual_button(
                    profile_id,
                    VirtualButtonMapping {
                        device_id: "wheel".into(),
                        device_name: "Shared wheel".into(),
                        physical_button: button,
                        modifiers: Vec::new(),
                        logical_action: "Pit limiter".into(),
                        hold: None,
                    },
                    VirtualButtonConflictResolution::Reject,
                )
                .unwrap();
        }
        let replacement = VirtualButtonMapping {
            device_id: "wheel".into(),
            device_name: "Shared wheel".into(),
            physical_button: 12,
            modifiers: Vec::new(),
            logical_action: "Pit limiter".into(),
            hold: None,
        };

        store
            .assign_wheel_virtual_button(
                first.id,
                replacement.clone(),
                VirtualButtonConflictResolution::AlsoTrigger,
                true,
            )
            .unwrap();

        for profile in store
            .profiles()
            .unwrap()
            .into_iter()
            .filter(|profile| profile.wheel_id == Some(wheel.id))
        {
            assert_eq!(
                profile.virtual_mapping.unwrap().buttons,
                vec![replacement.clone()]
            );
        }
    }

    #[test]
    fn loads_profile_metadata_without_a_hotkey() {
        let profile: Profile = serde_json::from_value(serde_json::json!({
            "id": Uuid::nil(),
            "name": "Legacy profile",
            "created_at": 1,
            "assignments": []
        }))
        .unwrap();

        assert_eq!(profile.hotkey_slot, None);
        assert_eq!(profile.workspace_id, LMU_WORKSPACE_ID);
        assert!(profile.wheel_tags.is_empty());
        assert_eq!(profile.wheel_brand, None);
        assert_eq!(profile.wheel_name, None);
        assert!(profile.class_tags.is_empty());
        assert!(profile.custom_tags.is_empty());
        assert_eq!(profile.virtual_mapping, None);
    }

    #[test]
    fn migrates_legacy_settings_and_profiles_into_the_lmu_workspace() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        fs::create_dir_all(&root).unwrap();
        let mut legacy_settings = serde_json::to_value(Settings::default()).unwrap();
        legacy_settings
            .as_object_mut()
            .unwrap()
            .remove("workspaces");
        legacy_settings
            .as_object_mut()
            .unwrap()
            .remove("active_workspace_id");
        fs::write(
            root.join("settings.json"),
            serde_json::to_vec(&legacy_settings).unwrap(),
        )
        .unwrap();

        let store = Store::open_at(root).unwrap();

        assert_eq!(store.active_workspace().id, LMU_WORKSPACE_ID);
        assert_eq!(store.workspaces().len(), 2);
        assert!(
            store
                .workspaces()
                .iter()
                .any(|workspace| workspace.id == AC_WORKSPACE_ID)
        );
    }

    #[test]
    fn promotes_legacy_lmu_innovative_custom_tags_without_touching_other_workspaces() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();

        let mut lmu_profile = store.create_virtual_profile("Garage 56").unwrap();
        lmu_profile.class_tags = vec!["GT3".into(), "ic".into()];
        lmu_profile.custom_tags = vec!["Innovative".into(), "Night".into()];
        store.save_profile_metadata(&lmu_profile).unwrap();

        store.settings.active_workspace_id = AC_WORKSPACE_ID.into();
        let mut ac_profile = store.create_virtual_profile("AC custom tag").unwrap();
        ac_profile.custom_tags = vec!["Innovative Car".into()];
        store.save_profile_metadata(&ac_profile).unwrap();

        drop(store);
        let migrated = Store::open_at(root).unwrap();
        let profiles = migrated.profiles().unwrap();
        let lmu_profile = profiles
            .iter()
            .find(|profile| profile.id == lmu_profile.id)
            .unwrap();
        assert_eq!(lmu_profile.class_tags, ["GT3", "IC"]);
        assert_eq!(lmu_profile.custom_tags, ["Night"]);

        let ac_profile = profiles
            .iter()
            .find(|profile| profile.id == ac_profile.id)
            .unwrap();
        assert_eq!(ac_profile.custom_tags, ["Innovative Car"]);
        assert!(ac_profile.class_tags.is_empty());
    }

    #[test]
    fn adds_the_optional_steamvr_helper_to_existing_companion_settings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        fs::create_dir_all(&root).unwrap();
        let mut legacy_settings = serde_json::to_value(Settings::default()).unwrap();
        let apps = legacy_settings
            .get_mut("companion_apps")
            .and_then(serde_json::Value::as_array_mut)
            .unwrap();
        apps.retain(|app| app.get("name").and_then(serde_json::Value::as_str) != Some("SteamVR"));
        for app in apps {
            let app = app.as_object_mut().unwrap();
            app.remove("launchModes");
            app.remove("launch_modes");
        }
        fs::write(
            root.join("settings.json"),
            serde_json::to_vec(&legacy_settings).unwrap(),
        )
        .unwrap();

        let store = Store::open_at(root).unwrap();

        let steamvr = store
            .settings
            .companion_apps
            .iter()
            .find(|app| app.name == "SteamVR")
            .unwrap();
        assert!(!steamvr.enabled);
        assert_eq!(steamvr.launch_modes, vec![LaunchMode::Vr]);
        assert!(
            store.settings.companion_apps[0]
                .launch_modes
                .contains(&LaunchMode::Desktop)
        );
        assert!(
            store.settings.companion_apps[0]
                .launch_modes
                .contains(&LaunchMode::Vr)
        );
    }

    #[test]
    fn migrates_the_legacy_lmuffb_slot_to_ffbhub_without_losing_settings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        fs::create_dir_all(&root).unwrap();
        let configured_path = temp.path().join("LMUFFB.exe");
        let settings = Settings {
            companion_apps: vec![CompanionApp {
                name: "LMUFFB".into(),
                path: configured_path.clone(),
                enabled: false,
                close_with_lmu: true,
                force_close_with_lmu: false,
                launch_modes: vec![LaunchMode::Vr],
            }],
            ..Settings::default()
        };
        fs::write(
            root.join("settings.json"),
            serde_json::to_vec(&settings).unwrap(),
        )
        .unwrap();

        let store = Store::open_at(root).unwrap();
        let ffbhub = store
            .settings
            .companion_apps
            .iter()
            .find(|app| app.name == "FFBHUB")
            .unwrap();

        assert_eq!(ffbhub.path, configured_path);
        assert!(!ffbhub.enabled);
        assert!(ffbhub.close_with_lmu);
        assert_eq!(ffbhub.launch_modes, vec![LaunchMode::Vr]);
        assert!(
            !store
                .settings
                .companion_apps
                .iter()
                .any(|app| app.name == "LMUFFB")
        );
    }

    #[test]
    fn serializes_companion_launch_modes_for_the_frontend_and_reads_the_v0611_name() {
        let app = CompanionApp {
            name: "SteamVR".into(),
            path: PathBuf::new(),
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: vec![LaunchMode::Vr],
        };
        let value = serde_json::to_value(&app).unwrap();
        assert_eq!(value["launchModes"], serde_json::json!(["vr"]));
        assert_eq!(value["closeWithLmu"], serde_json::json!(false));
        assert_eq!(value["forceCloseWithLmu"], serde_json::json!(false));
        assert!(value.get("launch_modes").is_none());

        let legacy: CompanionApp = serde_json::from_value(serde_json::json!({
            "name": "SteamVR",
            "path": "",
            "enabled": false,
            "launch_modes": ["vr"]
        }))
        .unwrap();
        assert_eq!(legacy.launch_modes, vec![LaunchMode::Vr]);
        assert!(!legacy.close_with_lmu);
        assert!(!legacy.force_close_with_lmu);
    }

    #[test]
    fn keeps_profiles_separate_while_wheels_remain_shared_across_workspaces() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let lmu_profile = store
            .import_profile_bytes("LMU GT3", br#"{"Input":{}}"#)
            .unwrap();
        let wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();
        store
            .assign_profile_wheel(lmu_profile.id, Some(wheel.id))
            .unwrap();

        store.set_active_workspace(AC_WORKSPACE_ID).unwrap();
        let ac_profile = store.create_virtual_profile("AC GT3").unwrap();
        store
            .assign_profile_wheel(ac_profile.id, Some(wheel.id))
            .unwrap();

        assert_eq!(lmu_profile.workspace_id, LMU_WORKSPACE_ID);
        assert_eq!(ac_profile.workspace_id, AC_WORKSPACE_ID);
        let active_profiles = store.active_workspace_profiles().unwrap();
        assert_eq!(active_profiles.len(), 1);
        assert_eq!(active_profiles[0].id, ac_profile.id);
        let wheels = store.wheels().unwrap();
        assert_eq!(wheels.len(), 1);
        assert_eq!(wheels[0].id, wheel.id);
        assert_eq!(store.profiles().unwrap().len(), 2);
    }

    #[test]
    fn creates_renames_and_safely_deletes_generic_workspaces() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();

        let workspace = store.create_workspace("  RaceLab  ").unwrap();
        assert_eq!(workspace.name, "RaceLab");
        assert_eq!(workspace.kind, WorkspaceKind::Generic);
        assert_eq!(store.active_workspace().id, workspace.id);
        assert_eq!(store.settings.input_mode, InputMode::Virtual);

        let renamed = store.rename_workspace(&workspace.id, "Overlays").unwrap();
        assert_eq!(renamed.name, "Overlays");
        let profile = store.create_virtual_profile("Overlay controls").unwrap();
        assert!(store.delete_workspace(&workspace.id).is_err());

        store.delete(&profile).unwrap();
        store.delete_workspace(&workspace.id).unwrap();
        assert_eq!(store.active_workspace().id, LMU_WORKSPACE_ID);
        assert!(
            !store
                .workspaces()
                .iter()
                .any(|candidate| candidate.id == workspace.id)
        );

        let reopened = Store::open_at(root).unwrap();
        assert_eq!(reopened.active_workspace().id, LMU_WORKSPACE_ID);
        assert!(
            !reopened
                .workspaces()
                .iter()
                .any(|candidate| candidate.id == workspace.id)
        );
    }

    #[test]
    fn captures_and_restores_a_profile() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("game").join(CONFIG_FILE_NAME);
        fs::create_dir_all(live.parent().unwrap()).unwrap();
        fs::write(&live, br#"{"wheel":"neo"}"#).unwrap();

        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        store.settings.lmu_config_path = live.clone();
        let profile = store.capture("GT Neo").unwrap();
        fs::write(&live, br#"{"wheel":"other"}"#).unwrap();

        let backup = store.activate(&profile).unwrap();
        assert_eq!(fs::read_to_string(live).unwrap(), r#"{"wheel":"neo"}"#);
        assert_eq!(fs::read_to_string(backup).unwrap(), r#"{"wheel":"other"}"#);
    }

    #[test]
    fn imports_a_named_preset_file() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("Porsche 963.json");
        fs::write(&preset, br#"{"wheel":"formula"}"#).unwrap();

        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store.import_profile(&preset).unwrap();

        assert_eq!(profile.name, "Porsche 963");
        assert_eq!(store.profiles().unwrap().len(), 1);
        assert_eq!(
            fs::read_to_string(store.profile_dir(profile.id).join(CONFIG_FILE_NAME)).unwrap(),
            r#"{"wheel":"formula"}"#
        );
    }

    #[test]
    fn imports_uploaded_profile_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("First.json", br#"{"Input":{}}"#)
            .unwrap();
        assert_eq!(profile.name, "First");
        assert_eq!(store.profiles().unwrap().len(), 1);
        assert!(store.import_profile_bytes("bad", b"[]").is_err());
    }

    #[test]
    fn saves_normalized_profile_categories() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT3", br#"{"Input":{}}"#)
            .unwrap();

        let wheel = store
            .create_wheel(Some(" Simagic ".into()), " GT Neo ".into())
            .unwrap();
        store
            .assign_profile_wheel(profile.id, Some(wheel.id))
            .unwrap();
        store
            .set_profile_categories(
                profile.id,
                vec!["GT3".into(), "Hypercar".into()],
                vec!["Formula".into(), "formula".into()],
            )
            .unwrap();

        let saved = store.profiles().unwrap().remove(0);
        assert_eq!(saved.wheel_id, Some(wheel.id));
        assert_eq!(
            store.wheel(wheel.id).unwrap().brand.as_deref(),
            Some("Simagic")
        );
        assert_eq!(store.wheel(wheel.id).unwrap().name, "GT Neo");
        assert_eq!(saved.class_tags, ["GT3", "Hypercar"]);
        assert_eq!(saved.custom_tags, ["Formula"]);
    }

    #[test]
    fn stores_shared_wheel_control_labels_and_reads_older_wheels() {
        let older: Wheel = serde_json::from_str(&format!(
            r#"{{"id":"{}","brand":"Simagic","name":"GT Neo","image":null}}"#,
            Uuid::new_v4()
        ))
        .unwrap();
        assert!(older.control_labels.is_empty());

        let temp = tempfile::tempdir().unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();

        let labels = store
            .set_wheel_control_label(
                wheel.id,
                "hid:1234:5678".into(),
                43,
                Some("  Red thumb encoder  ".into()),
            )
            .unwrap();
        assert_eq!(
            labels,
            [WheelControlLabel {
                device_id: "hid:1234:5678".into(),
                physical_button: 43,
                label: "Red thumb encoder".into(),
            }]
        );
        assert_eq!(store.wheel(wheel.id).unwrap().control_labels, labels);

        let labels = store
            .set_wheel_control_label(wheel.id, "hid:1234:5678".into(), 43, None)
            .unwrap();
        assert!(labels.is_empty());
    }

    #[test]
    fn rejects_invalid_wheel_control_labels() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let wheel = store.create_wheel(None, "Test wheel".into()).unwrap();

        assert!(
            store
                .set_wheel_control_label(
                    wheel.id,
                    "hid:1234:5678".into(),
                    0,
                    Some("Invalid".into())
                )
                .is_err()
        );
        assert!(
            store
                .set_wheel_control_label(wheel.id, "hid:1234:5678".into(), 1, Some("x".repeat(61)))
                .is_err()
        );
    }

    #[test]
    fn reads_primary_and_alternate_bindings() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("Hypercar.json");
        fs::write(
            &preset,
            br#"{
                "Input":{"Shift Up":{"device":"Wheel-123","id":44}},
                "Alternative Input":{"Shift Up":{"device":"Wheel-123","id":45}}
            }"#,
        )
        .unwrap();

        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store.import_profile(&preset).unwrap();
        let bindings = store.bindings(&profile).unwrap();

        assert_eq!(bindings.len(), 2);
        assert_eq!(bindings[0].action, "Shift Up");
        assert!(!bindings[0].alternate);
        assert!(bindings[1].alternate);
    }

    #[test]
    fn derives_named_virtual_actions_from_lmu_button_bindings() {
        let document = serde_json::json!({
            "Devices": {
                "vJoy-1": {"name": "vJoy Device"},
                "Wheel-1": {"name": "SIMAGIC Alpha EVO Wheelbase"}
            },
            "Input": {
                "Pit Limiter": {"device": "vJoy-1", "id": 32},
                "Headlights": {"device": "vJoy-1", "id": 33},
                "Steer": {"device": "vJoy-1", "id": 0},
                "Ignition": {"device": "Wheel-1", "id": 34}
            },
            "Alternative Input": {
                "Wipers": {"device": "vJoy-1", "id": 35}
            }
        });

        let layout = Store::virtual_layout_from_document(&document, "vJoy-1").unwrap();
        let used = Store::used_virtual_buttons_from_document(&document, "vJoy-1").unwrap();

        assert_eq!(
            layout,
            vec![
                VirtualLayoutEntry {
                    logical_action: "Pit Limiter".into(),
                    virtual_button: 1,
                },
                VirtualLayoutEntry {
                    logical_action: "Headlights".into(),
                    virtual_button: 2,
                },
                VirtualLayoutEntry {
                    logical_action: "Wipers".into(),
                    virtual_button: 4,
                },
            ]
        );
        assert_eq!(used, [1, 2, 4]);
    }

    #[test]
    fn rejects_ambiguous_virtual_bindings_from_lmu() {
        let shared_button = serde_json::json!({
            "Devices": {"vJoy-1": {}},
            "Input": {
                "Pit Limiter": {"device": "vJoy-1", "id": 32},
                "Headlights": {"device": "vJoy-1", "id": 32}
            }
        });
        assert!(Store::virtual_layout_from_document(&shared_button, "vJoy-1").is_err());

        let shared_action = serde_json::json!({
            "Devices": {"vJoy-1": {}},
            "Input": {"Pit Limiter": {"device": "vJoy-1", "id": 32}},
            "Alternative Input": {"Pit Limiter": {"device": "vJoy-1", "id": 33}}
        });
        assert!(Store::virtual_layout_from_document(&shared_action, "vJoy-1").is_err());
    }

    #[test]
    fn matches_a_button_by_device_hardware_id_across_profiles() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("GT3.json");
        fs::write(
            &preset,
            br#"{
                "Devices":{"Wheel-123":{"product guid":"{05003670-0000-0000-0000-504944564944}"}},
                "Input":{"Shift Up":{"device":"Wheel-123","id":44}}
            }"#,
        )
        .unwrap();

        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store.import_profile(&preset).unwrap();
        let matches = store
            .binding_matches(&[profile], 0x3670, 0x0500, 44)
            .unwrap();

        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].profile_name, "GT3");
        assert_eq!(matches[0].action, "Shift Up");
    }

    #[test]
    fn detects_unsaved_changes_to_the_active_profile() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("game").join(CONFIG_FILE_NAME);
        fs::create_dir_all(live.parent().unwrap()).unwrap();
        fs::write(&live, br#"{"Input":{"Shift Up":1}}"#).unwrap();

        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        store.settings.lmu_config_path = live.clone();
        let profile = store.capture("Wheel").unwrap();
        store.settings.active_profile = Some(profile.id);

        assert_eq!(
            store.active_profile_has_unsaved_changes().unwrap(),
            Some(false)
        );
        fs::write(&live, br#"{"Input":{"Shift Up":2}}"#).unwrap();
        assert_eq!(
            store.active_profile_has_unsaved_changes().unwrap(),
            Some(true)
        );
    }

    #[test]
    fn updates_a_profile_from_live_bindings_with_a_backup() {
        let temp = tempfile::tempdir().unwrap();
        let live = temp.path().join("game").join(CONFIG_FILE_NAME);
        fs::create_dir_all(live.parent().unwrap()).unwrap();
        fs::write(&live, br#"{"Input":{"Shift Up":1}}"#).unwrap();

        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        store.settings.lmu_config_path = live.clone();
        let profile = store.capture("Wheel").unwrap();
        store.settings.active_profile = Some(profile.id);
        fs::write(&live, br#"{"Input":{"Shift Up":2}}"#).unwrap();

        let backup = store.update_profile(&profile).unwrap();

        assert_eq!(
            fs::read_to_string(backup).unwrap(),
            r#"{"Input":{"Shift Up":1}}"#
        );
        assert_eq!(
            fs::read_to_string(store.profile_dir(profile.id).join(CONFIG_FILE_NAME)).unwrap(),
            r#"{"Input":{"Shift Up":2}}"#
        );
        assert_eq!(
            store.active_profile_has_unsaved_changes().unwrap(),
            Some(false)
        );
    }

    #[test]
    fn edits_bindings_and_saves_with_a_backup() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("GT3.json");
        fs::write(
            &preset,
            br#"{
                "Devices":{"Wheel-123":{"product guid":"{05003670-0000-0000-0000-504944564944}"}},
                "Input":{"Shift Up":{"device":"Wheel-123","id":44}},
                "Alternative Input":{"Shift Up":{"device":"Wheel-123","id":45}}
            }"#,
        )
        .unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let mut profile = store.import_profile(&preset).unwrap();
        profile.assignments = vec!["Shift Up".into()];
        let mut document = store.load_profile_document(&profile).unwrap();

        Store::set_binding(&mut document, "Shift Up", false, "Wheel-123", 52).unwrap();
        Store::clear_binding(&mut document, "Shift Up", true).unwrap();
        let backup = store.save_profile_document(&profile, &document).unwrap();

        assert!(fs::read_to_string(backup).unwrap().contains(r#""id":44"#));
        let bindings = store.bindings(&profile).unwrap();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].input_id, 52);
        assert!(!bindings[0].alternate);
        assert_eq!(
            Store::matching_device(&document, 0x3670, 0x0500).as_deref(),
            Some("Wheel-123")
        );
        assert_eq!(store.profiles().unwrap()[0].assignments, ["Shift Up"]);
    }

    #[test]
    fn assigns_an_alternate_binding_with_a_backup() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("GT3.json");
        fs::write(
            &preset,
            br#"{
                "Devices":{"Wheel-123":{"name":"GT Wheel"}},
                "Input":{"Shift Up":{"device":"Wheel-123","id":44}},
                "Alternative Input":{},
                "Unknown":{"preserved":true}
            }"#,
        )
        .unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store.import_profile(&preset).unwrap();

        let backup = store
            .assign_profile_binding(&profile, "Shift Up", true, "Wheel-123", 52)
            .unwrap();
        let document = store.load_profile_document(&profile).unwrap();

        assert_eq!(document["Alternative Input"]["Shift Up"]["id"], 52);
        assert_eq!(
            document["Alternative Input"]["Shift Up"]["device"],
            "Wheel-123"
        );
        assert_eq!(document["Unknown"]["preserved"], true);
        assert!(fs::read_to_string(backup).unwrap().contains(r#""id":44"#));
    }

    #[test]
    fn creates_a_binding_for_a_new_action() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("GT3.json");
        fs::write(
            &preset,
            br#"{
                "Devices":{"Wheel-123":{"name":"GT Wheel"}},
                "Input":{"Shift Up":{"device":"Wheel-123","id":44}},
                "Alternative Input":{}
            }"#,
        )
        .unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store.import_profile(&preset).unwrap();

        store
            .assign_profile_binding(&profile, "Pit Request", false, "Wheel-123", 52)
            .unwrap();

        let document = store.load_profile_document(&profile).unwrap();
        assert_eq!(document["Input"]["Pit Request"]["id"], 52);
        assert_eq!(
            Store::binding_actions_from_document(&document),
            ["Pit Request", "Shift Up"]
        );
    }

    #[test]
    fn rejects_an_invalid_new_action_name() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("GT3.json");
        fs::write(&preset, br#"{"Devices":{"Wheel-123":{}},"Input":{}}"#).unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store.import_profile(&preset).unwrap();

        assert!(
            store
                .assign_profile_binding(&profile, "  ", false, "Wheel-123", 52)
                .is_err()
        );
    }

    #[test]
    fn removes_a_device_and_its_bindings_without_touching_unknown_data() {
        let mut document = serde_json::json!({
            "Devices": {
                "Moza-R9": {"name": "MOZA R9"},
                "Pedals": {"name": "MOZA CRP Pedals"}
            },
            "Input": {
                "Steer": {"device": "Moza-R9", "id": 0},
                "Brake": {"device": "Pedals", "id": 2}
            },
            "Alternative Input": {
                "Pause": {"device": "Moza-R9", "id": 40}
            },
            "Future LMU Field": {"keep": true}
        });

        assert_eq!(Store::remove_device(&mut document, "Moza-R9").unwrap(), 2);
        assert!(document["Devices"].get("Moza-R9").is_none());
        assert!(document["Input"].get("Steer").is_none());
        assert!(document["Alternative Input"].get("Pause").is_none());
        assert_eq!(document["Input"]["Brake"]["device"], "Pedals");
        assert_eq!(document["Future LMU Field"]["keep"], true);
    }

    #[test]
    fn stores_replaces_and_removes_a_managed_profile_wheel_image() {
        let temp = tempfile::tempdir().unwrap();
        let preset = temp.path().join("GT3.json");
        fs::write(&preset, br#"{"Devices":{},"Input":{}}"#).unwrap();
        let store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let mut profile = store.import_profile(&preset).unwrap();
        let png = b"\x89PNG\r\n\x1a\nsynthetic";

        store.save_profile_wheel_image(&mut profile, png).unwrap();
        assert_eq!(profile.wheel_image.as_deref(), Some("wheel-image.png"));
        assert_eq!(store.profile_wheel_image(&profile).unwrap().unwrap(), png);

        store.remove_profile_wheel_image(&mut profile).unwrap();
        assert_eq!(profile.wheel_image, None);
        assert_eq!(store.profile_wheel_image(&profile).unwrap(), None);
        assert_eq!(store.profiles().unwrap()[0].wheel_image, None);
    }

    #[test]
    fn shares_a_wheel_and_its_image_between_profiles() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();
        let first = store
            .import_profile_bytes("GT3", br#"{"Input":{}}"#)
            .unwrap();
        let second = store
            .import_profile_bytes("GTE", br#"{"Input":{}}"#)
            .unwrap();
        let mut wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();
        let png = b"\x89PNG\r\n\x1a\nsynthetic";
        store.save_wheel_image(&mut wheel, png).unwrap();
        let replacement = b"\x89PNG\r\n\x1a\nreplacement";
        store.save_wheel_image(&mut wheel, replacement).unwrap();
        store
            .assign_profile_wheel(first.id, Some(wheel.id))
            .unwrap();
        store
            .assign_profile_wheel(second.id, Some(wheel.id))
            .unwrap();

        let profiles = store.profiles().unwrap();
        assert!(
            profiles
                .iter()
                .all(|profile| profile.wheel_id == Some(wheel.id))
        );
        assert_eq!(store.wheel_image(&wheel).unwrap().unwrap(), replacement);

        drop(store);
        let reopened = Store::open_at(root).unwrap();
        assert_eq!(reopened.wheels().unwrap().len(), 1);
    }

    #[test]
    fn updates_and_only_deletes_unused_wheels() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT3", br#"{"Input":{}}"#)
            .unwrap();
        let wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();

        store
            .update_wheel(wheel.id, Some("SIMAGIC".into()), "Neo X".into())
            .unwrap();
        assert_eq!(store.wheel(wheel.id).unwrap().name, "Neo X");
        store
            .assign_profile_wheel(profile.id, Some(wheel.id))
            .unwrap();
        assert!(store.delete_wheel(wheel.id).is_err());
        store.assign_profile_wheel(profile.id, None).unwrap();
        store.delete_wheel(wheel.id).unwrap();
        assert!(store.wheels().unwrap().is_empty());
    }

    #[test]
    fn migrates_matching_legacy_profile_wheels_to_one_library_entry() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let store = Store::open_at(root.clone()).unwrap();
        for name in ["GT3", "GTE"] {
            let mut profile = store
                .import_profile_bytes(name, br#"{"Input":{}}"#)
                .unwrap();
            profile.wheel_brand = Some("Simagic".into());
            profile.wheel_name = Some("GT Neo".into());
            store.save_profile_metadata(&profile).unwrap();
        }
        drop(store);

        let migrated = Store::open_at(root).unwrap();
        let wheels = migrated.wheels().unwrap();
        assert_eq!(wheels.len(), 1);
        assert!(
            migrated
                .profiles()
                .unwrap()
                .iter()
                .all(|profile| profile.wheel_id == Some(wheels[0].id))
        );
    }

    #[test]
    fn edits_lmu_settings_with_descriptions_and_a_backup() {
        let temp = tempfile::tempdir().unwrap();
        let settings_path = temp.path().join("game").join("Settings.JSON");
        fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
        fs::write(
            &settings_path,
            br#"{
                "Visible Vehicles": 20,
                "Visible Vehicles#": "Maximum cars drawn",
                "Fullscreen": true
            }"#,
        )
        .unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        store.settings.lmu_settings_path = settings_path.clone();
        let mut document = store.load_lmu_settings_document().unwrap();
        document["Visible Vehicles"] = serde_json::json!(15);

        let backup = store.save_lmu_settings_document(&document).unwrap();

        let previous: serde_json::Value =
            serde_json::from_slice(&fs::read(backup).unwrap()).unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(settings_path).unwrap()).unwrap();
        assert_eq!(previous["Visible Vehicles"], 20);
        assert_eq!(saved["Visible Vehicles"], 15);
        assert_eq!(saved["Visible Vehicles#"], "Maximum cars drawn");
    }

    #[test]
    fn derives_the_lmu_settings_path_for_legacy_lmukit_settings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("settings.json"),
            br#"{
                "lmu_config_path": "D:/LMU/UserData/player/direct input.json",
                "companion_apps": []
            }"#,
        )
        .unwrap();

        let store = Store::open_at(root).unwrap();

        assert_eq!(
            store.settings.lmu_settings_path,
            PathBuf::from("D:/LMU/UserData/player/Settings.JSON")
        );
        assert_eq!(store.settings.ui_font_scale, 1.0);
        assert!(!store.settings.classic_profile_layout);
        assert_eq!(store.settings.log_retention_days, 5);
        assert_eq!(store.settings.input_mode, InputMode::Legacy);
        assert!(!store.settings.auto_start_virtual_profile);
        assert!(!store.settings.auto_profile_selection);
        assert_eq!(store.settings.last_virtual_profile, None);
        assert!(store.settings.virtual_layout.is_empty());
        assert!(store.settings.manual_virtual_actions.is_empty());
        assert!(store.settings.workspace_virtual_layouts.is_empty());
        assert_eq!(store.settings.virtual_device_key, None);
        assert_eq!(store.settings.virtual_device_id, 1);
    }

    #[test]
    fn persists_virtual_layout_and_profile_button_mappings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo GT3", br#"{"Input":{}}"#)
            .unwrap();
        store.settings.input_mode = InputMode::Virtual;
        store.settings.auto_start_virtual_profile = true;
        store.settings.auto_profile_selection = true;
        store.settings.last_virtual_profile = Some(profile.id);
        store.settings.virtual_layout = vec![
            VirtualLayoutEntry {
                logical_action: "pit_limiter".into(),
                virtual_button: 1,
            },
            VirtualLayoutEntry {
                logical_action: "headlights".into(),
                virtual_button: 2,
            },
        ];
        store.save_settings().unwrap();
        store
            .set_profile_virtual_mapping(
                profile.id,
                Some(VirtualProfileMapping {
                    buttons: vec![
                        VirtualButtonMapping {
                            device_id: "simagic-alpha-evo".into(),
                            device_name: "Simagic Alpha EVO".into(),
                            physical_button: 5,
                            modifiers: Vec::new(),
                            logical_action: "pit_limiter".into(),
                            hold: None,
                        },
                        VirtualButtonMapping {
                            device_id: "simagic-alpha-evo".into(),
                            device_name: "Simagic Alpha EVO".into(),
                            physical_button: 6,
                            modifiers: vec![VirtualButtonModifier {
                                device_id: "simagic-alpha-evo".into(),
                                device_name: "Simagic Alpha EVO".into(),
                                physical_button: 4,
                            }],
                            logical_action: "headlights".into(),
                            hold: None,
                        },
                    ],
                    encoder_groups: vec![VirtualEncoderGroup {
                        name: "Encoder 1".into(),
                        clockwise: VirtualEncoderControl {
                            device_id: "simagic-alpha-evo".into(),
                            device_name: "Simagic Alpha EVO".into(),
                            physical_button: 10,
                        },
                        counterclockwise: VirtualEncoderControl {
                            device_id: "simagic-alpha-evo".into(),
                            device_name: "Simagic Alpha EVO".into(),
                            physical_button: 11,
                        },
                        cycle: None,
                        modes: vec![VirtualEncoderMode {
                            name: "Race".into(),
                            clockwise_action: "pit_limiter".into(),
                            counterclockwise_action: "headlights".into(),
                        }],
                    }],
                    system_actions: Vec::new(),
                    clutch: None,
                    analog_axes: Vec::new(),
                }),
            )
            .unwrap();
        drop(store);

        let reopened = Store::open_at(root).unwrap();
        let saved_profile = reopened
            .profiles()
            .unwrap()
            .into_iter()
            .find(|saved| saved.id == profile.id)
            .unwrap();

        assert_eq!(reopened.settings.input_mode, InputMode::Virtual);
        assert!(reopened.settings.auto_start_virtual_profile);
        assert!(reopened.settings.auto_profile_selection);
        assert_eq!(reopened.settings.last_virtual_profile, Some(profile.id));
        assert_eq!(reopened.settings.virtual_layout.len(), 2);
        let saved_mapping = saved_profile.virtual_mapping.unwrap();
        assert_eq!(
            saved_mapping.buttons,
            vec![
                VirtualButtonMapping {
                    device_id: "simagic-alpha-evo".into(),
                    device_name: "Simagic Alpha EVO".into(),
                    physical_button: 5,
                    modifiers: Vec::new(),
                    logical_action: "pit_limiter".into(),
                    hold: None,
                },
                VirtualButtonMapping {
                    device_id: "simagic-alpha-evo".into(),
                    device_name: "Simagic Alpha EVO".into(),
                    physical_button: 6,
                    modifiers: vec![VirtualButtonModifier {
                        device_id: "simagic-alpha-evo".into(),
                        device_name: "Simagic Alpha EVO".into(),
                        physical_button: 4,
                    }],
                    logical_action: "headlights".into(),
                    hold: None,
                },
            ]
        );
        assert_eq!(saved_mapping.encoder_groups.len(), 1);
        assert_eq!(saved_mapping.encoder_groups[0].name, "Encoder 1");
        assert_eq!(saved_mapping.encoder_groups[0].modes[0].name, "Race");
    }

    #[test]
    fn keeps_virtual_action_layouts_separate_between_workspaces() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();
        store.settings.virtual_layout = vec![VirtualLayoutEntry {
            logical_action: "LMU Pit Limiter".into(),
            virtual_button: 1,
        }];
        store.save_settings().unwrap();

        store.set_active_workspace(AC_WORKSPACE_ID).unwrap();
        assert!(store.virtual_layout().is_empty());
        store
            .add_manual_virtual_action("AC Pit Limiter".into(), 1)
            .unwrap();
        let ac_profile = store.create_virtual_profile("AC GT3").unwrap();
        store
            .set_profile_virtual_mapping(
                ac_profile.id,
                Some(VirtualProfileMapping {
                    buttons: vec![VirtualButtonMapping {
                        device_id: "wheel".into(),
                        device_name: "Wheel".into(),
                        physical_button: 1,
                        modifiers: Vec::new(),
                        logical_action: "AC Pit Limiter".into(),
                        hold: None,
                    }],
                    encoder_groups: Vec::new(),
                    system_actions: Vec::new(),
                    clutch: None,
                    analog_axes: Vec::new(),
                }),
            )
            .unwrap();

        store.set_active_workspace(LMU_WORKSPACE_ID).unwrap();
        assert_eq!(store.virtual_layout()[0].logical_action, "LMU Pit Limiter");
        assert!(store.manual_virtual_layout().is_empty());
        drop(store);

        let mut reopened = Store::open_at(root).unwrap();
        reopened.set_active_workspace(AC_WORKSPACE_ID).unwrap();
        assert_eq!(
            reopened.virtual_layout()[0].logical_action,
            "AC Pit Limiter"
        );
        assert_eq!(reopened.manual_virtual_layout().len(), 1);
    }

    #[test]
    fn preserves_manually_named_actions_when_lmu_layout_is_rescanned() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();
        store.settings.virtual_layout = vec![VirtualLayoutEntry {
            logical_action: "Pit Limiter".into(),
            virtual_button: 1,
        }];
        store
            .add_manual_virtual_action("RaceLab — Recenter VR".into(), 2)
            .unwrap();

        store
            .save_virtual_layout(
                "vJoy-1".into(),
                vec![VirtualLayoutEntry {
                    logical_action: "Headlights".into(),
                    virtual_button: 3,
                }],
            )
            .unwrap();

        assert_eq!(
            store.settings.virtual_layout,
            vec![
                VirtualLayoutEntry {
                    logical_action: "Headlights".into(),
                    virtual_button: 3,
                },
                VirtualLayoutEntry {
                    logical_action: "RaceLab — Recenter VR".into(),
                    virtual_button: 2,
                },
            ]
        );
        assert_eq!(
            store.manual_virtual_layout(),
            vec![VirtualLayoutEntry {
                logical_action: "RaceLab — Recenter VR".into(),
                virtual_button: 2,
            }]
        );
        drop(store);

        let reopened = Store::open_at(root).unwrap();
        assert_eq!(
            reopened.settings.manual_virtual_actions,
            vec!["RaceLab — Recenter VR"]
        );
    }

    #[test]
    fn refuses_to_remove_a_manually_named_action_used_by_a_profile() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo", br#"{"Input":{}}"#)
            .unwrap();
        store
            .add_manual_virtual_action("RaceLab — Toggle overlay".into(), 1)
            .unwrap();
        store
            .set_profile_virtual_mapping(
                profile.id,
                Some(VirtualProfileMapping {
                    buttons: vec![VirtualButtonMapping {
                        device_id: "wheel".into(),
                        device_name: "Wheel".into(),
                        physical_button: 7,
                        modifiers: Vec::new(),
                        logical_action: "RaceLab — Toggle overlay".into(),
                        hold: None,
                    }],
                    encoder_groups: Vec::new(),
                    system_actions: Vec::new(),
                    clutch: None,
                    analog_axes: Vec::new(),
                }),
            )
            .unwrap();

        let error = store
            .remove_manual_virtual_action("RaceLab — Toggle overlay")
            .unwrap_err()
            .to_string();
        assert!(error.contains("GT Neo"));
        assert_eq!(store.manual_virtual_layout().len(), 1);
    }

    #[test]
    fn renames_a_manual_action_and_every_profile_reference() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lmukit");
        let mut store = Store::open_at(root.clone()).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo", br#"{"Input":{}}"#)
            .unwrap();
        store
            .add_manual_virtual_action("FFBHub — Toggle overlay".into(), 1)
            .unwrap();
        store
            .set_profile_virtual_mapping(
                profile.id,
                Some(VirtualProfileMapping {
                    buttons: vec![VirtualButtonMapping {
                        device_id: "wheel".into(),
                        device_name: "Wheel".into(),
                        physical_button: 7,
                        modifiers: Vec::new(),
                        logical_action: "FFBHub — Toggle overlay".into(),
                        hold: None,
                    }],
                    encoder_groups: vec![VirtualEncoderGroup {
                        name: "Overlay".into(),
                        clockwise: VirtualEncoderControl {
                            device_id: "wheel".into(),
                            device_name: "Wheel".into(),
                            physical_button: 8,
                        },
                        counterclockwise: VirtualEncoderControl {
                            device_id: "wheel".into(),
                            device_name: "Wheel".into(),
                            physical_button: 9,
                        },
                        cycle: None,
                        modes: vec![VirtualEncoderMode {
                            name: "Default".into(),
                            clockwise_action: "FFBHub — Toggle overlay".into(),
                            counterclockwise_action: "FFBHub — Toggle overlay".into(),
                        }],
                    }],
                    system_actions: Vec::new(),
                    clutch: None,
                    analog_axes: Vec::new(),
                }),
            )
            .unwrap();

        store
            .rename_manual_virtual_action(
                "FFBHub — Toggle overlay",
                "FFBHub — Recenter overlay".into(),
            )
            .unwrap();
        drop(store);

        let reopened = Store::open_at(root).unwrap();
        assert_eq!(
            reopened.manual_virtual_layout()[0].logical_action,
            "FFBHub — Recenter overlay"
        );
        let mapping = reopened
            .profiles()
            .unwrap()
            .into_iter()
            .find(|entry| entry.id == profile.id)
            .unwrap()
            .virtual_mapping
            .unwrap();
        assert_eq!(
            mapping.buttons[0].logical_action,
            "FFBHub — Recenter overlay"
        );
        assert_eq!(
            mapping.encoder_groups[0].modes[0].clockwise_action,
            "FFBHub — Recenter overlay"
        );
    }

    #[test]
    fn imports_legacy_profile_buttons_by_logical_action() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes(
                "GT Neo GT3",
                br#"{
                    "Devices": {
                        "Wheel-123": {
                            "name": "SIMAGIC GT Neo",
                            "product guid": "{05003670-0000-0000-0000-504944564944}"
                        }
                    },
                    "Input": {
                        "Pit Limiter": {"device": "Wheel-123", "id": 36},
                        "Shift Up": {"device": "Wheel-123", "id": 37},
                        "Steering": {"device": "Wheel-123", "id": 0},
                        "Unshared action": {"device": "Wheel-123", "id": 38}
                    },
                    "Alternative Input": {
                        "Headlights": {"device": "Wheel-123", "id": 37}
                    }
                }"#,
            )
            .unwrap();
        store.settings.virtual_layout = vec![
            VirtualLayoutEntry {
                logical_action: "Pit Limiter".into(),
                virtual_button: 1,
            },
            VirtualLayoutEntry {
                logical_action: "Shift Up".into(),
                virtual_button: 2,
            },
            VirtualLayoutEntry {
                logical_action: "Headlights".into(),
                virtual_button: 3,
            },
        ];
        store.save_settings().unwrap();

        let report = store.import_profile_virtual_mapping(profile.id).unwrap();

        assert_eq!(report.added, 1);
        assert_eq!(report.conflicting_controls, 1);
        assert_eq!(report.skipped_non_button, 1);
        assert_eq!(report.skipped_without_virtual_action, 1);
        assert_eq!(
            report.mapping.buttons,
            vec![VirtualButtonMapping {
                device_id: "hid:3670:0500".into(),
                device_name: "SIMAGIC GT Neo".into(),
                physical_button: 5,
                modifiers: Vec::new(),
                logical_action: "Pit Limiter".into(),
                hold: None,
            }]
        );

        let saved = store
            .profiles()
            .unwrap()
            .into_iter()
            .find(|saved| saved.id == profile.id)
            .unwrap();
        assert_eq!(saved.virtual_mapping.unwrap(), report.mapping);
    }

    #[test]
    fn rejects_invalid_virtual_layouts_and_profile_mappings() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("lmukit")).unwrap();
        let profile = store
            .import_profile_bytes("GT Neo", br#"{"Input":{}}"#)
            .unwrap();
        store.settings.virtual_layout = vec![VirtualLayoutEntry {
            logical_action: "pit_limiter".into(),
            virtual_button: 1,
        }];
        store.save_settings().unwrap();

        let missing_action = VirtualProfileMapping {
            buttons: vec![VirtualButtonMapping {
                device_id: "simagic-alpha-evo".into(),
                device_name: "Simagic Alpha EVO".into(),
                physical_button: 5,
                modifiers: Vec::new(),
                logical_action: "headlights".into(),
                hold: None,
            }],
            encoder_groups: Vec::new(),
            system_actions: Vec::new(),
            clutch: None,
            analog_axes: Vec::new(),
        };
        assert!(
            store
                .set_profile_virtual_mapping(profile.id, Some(missing_action))
                .is_err()
        );

        store.settings.virtual_layout.push(VirtualLayoutEntry {
            logical_action: "headlights".into(),
            virtual_button: 1,
        });
        assert!(store.save_settings().is_err());
    }

    #[test]
    fn creates_a_steam_companion_launcher() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("Pivot.exe");
        let lmuffb_dir = temp.path().join("LMUFFB");
        let lmuffb = lmuffb_dir.join("LMUFFB.exe");
        fs::create_dir(&lmuffb_dir).unwrap();
        fs::write(&pivot, []).unwrap();
        fs::write(&lmuffb, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps[0].path = lmuffb.clone();

        let option = store.companion_launch_option(&pivot).unwrap();
        let launcher = store.root.join("launch-lmu-with-companions.cmd");

        assert!(option.starts_with("cmd /c \"\""));
        assert!(option.ends_with(" %command%\""));
        let script = fs::read_to_string(launcher).unwrap();
        assert!(script.contains("LMUFFB.exe"));
        assert!(script.contains("IMAGENAME eq Pivot.exe"));
        assert!(script.contains("IMAGENAME eq lmukit.exe"));
        assert!(script.contains(&batch_path(&pivot)));
        assert!(script.contains("%*"));
        assert!(script.contains(&format!(
            "start \"\" /D \"{}\" \"{}\"",
            batch_path(&lmuffb_dir),
            batch_path(&lmuffb)
        )));
    }

    #[test]
    fn adds_openxr_to_the_generated_lmu_launch_command() {
        let temp = tempfile::tempdir().unwrap();
        let lmukit = temp.path().join("lmukit.exe");
        fs::write(&lmukit, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps.clear();
        store.settings.lmu_launch_mode = LaunchMode::Vr;

        store.companion_launch_option(&lmukit).unwrap();
        let script = fs::read_to_string(store.root.join("launch-lmu-with-companions.cmd")).unwrap();
        assert!(script.ends_with("%* +XR\r\n"));
    }

    #[test]
    fn launches_companions_only_in_their_selected_mode() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("Pivot.exe");
        let desktop = temp.path().join("DesktopHelper.exe");
        let steamvr = temp.path().join("vrstartup.exe");
        fs::write(&pivot, []).unwrap();
        fs::write(&desktop, []).unwrap();
        fs::write(&steamvr, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps = vec![
            CompanionApp {
                name: "Desktop helper".into(),
                path: desktop,
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: vec![LaunchMode::Desktop],
            },
            CompanionApp {
                name: "SteamVR".into(),
                path: steamvr,
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: vec![LaunchMode::Vr],
            },
        ];

        store.settings.lmu_launch_mode = LaunchMode::Desktop;
        store.companion_launch_option(&pivot).unwrap();
        let launcher = store.root.join("launch-lmu-with-companions.cmd");
        let desktop_script = fs::read_to_string(&launcher).unwrap();
        assert!(desktop_script.contains("DesktopHelper.exe"));
        assert!(!desktop_script.contains("vrstartup.exe"));

        store.settings.lmu_launch_mode = LaunchMode::Vr;
        assert!(store.refresh_companion_launcher_if_exists(&pivot).unwrap());
        let vr_script = fs::read_to_string(launcher).unwrap();
        assert!(!vr_script.contains("DesktopHelper.exe"));
        assert!(vr_script.contains("vrstartup.exe"));
        assert!(vr_script.ends_with("%* +VR\r\n"));
    }

    #[test]
    fn generated_launcher_closes_only_helpers_it_started() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("Pivot.exe");
        let helper = temp.path().join("RaceLab.exe");
        fs::write(&pivot, []).unwrap();
        fs::write(&helper, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps = vec![CompanionApp {
            name: "RaceLab".into(),
            path: helper,
            enabled: true,
            close_with_lmu: true,
            force_close_with_lmu: true,
            launch_modes: default_companion_launch_modes(),
        }];

        store.companion_launch_option(&pivot).unwrap();
        let script = fs::read_to_string(store.root.join("launch-lmu-with-companions.cmd")).unwrap();

        assert!(script.contains("set \"PIVOT_STARTED_0=1\""));
        assert!(script.contains(":PIVOT_WAIT_FOR_LMU_START"));
        assert!(script.contains("Get-Process -Name 'RaceLab'"));
        assert!(script.contains("taskkill /IM \"RaceLab.exe\" /T /F"));
    }

    #[test]
    fn builds_distinct_direct_lmu_launch_plans() {
        let temp = tempfile::tempdir().unwrap();
        let install_root = temp.path().join("Le Mans Ultimate");
        let player = install_root.join("UserData").join("player");
        let launcher = install_root.join("start_protected_game.exe");
        let helper = temp.path().join("RaceLab.exe");
        let steam_vr = temp.path().join("vrstartup.exe");
        fs::create_dir_all(&player).unwrap();
        fs::write(&launcher, []).unwrap();
        fs::write(&helper, []).unwrap();
        fs::write(&steam_vr, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.lmu_config_path = player.join("direct input.json");
        store.settings.companion_apps = vec![
            CompanionApp {
                name: "RaceLab".into(),
                path: helper.clone(),
                enabled: true,
                close_with_lmu: true,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
            CompanionApp {
                name: "SteamVR".into(),
                path: steam_vr.clone(),
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: vec![LaunchMode::Vr],
            },
        ];

        let desktop = store.lmu_launch_plan(LmuLaunchPreset::Desktop).unwrap();
        assert_eq!(desktop.launcher, launcher);
        assert_eq!(desktop.argument, None);
        assert_eq!(
            desktop.companion_apps,
            vec![LmuCompanionLaunch {
                name: "RaceLab".into(),
                path: helper.clone(),
                close_with_lmu: true,
                force_close_with_lmu: false,
            }]
        );

        let open_xr = store.lmu_launch_plan(LmuLaunchPreset::OpenXr).unwrap();
        assert_eq!(open_xr.argument, Some("+XR"));
        assert_eq!(
            open_xr.companion_apps,
            vec![LmuCompanionLaunch {
                name: "RaceLab".into(),
                path: helper.clone(),
                close_with_lmu: true,
                force_close_with_lmu: false,
            }]
        );

        let steam_vr_plan = store.lmu_launch_plan(LmuLaunchPreset::SteamVr).unwrap();
        assert_eq!(steam_vr_plan.argument, Some("+VR"));
        assert_eq!(
            steam_vr_plan.companion_apps,
            vec![
                LmuCompanionLaunch {
                    name: "RaceLab".into(),
                    path: helper,
                    close_with_lmu: true,
                    force_close_with_lmu: false,
                },
                LmuCompanionLaunch {
                    name: "SteamVR".into(),
                    path: steam_vr,
                    close_with_lmu: false,
                    force_close_with_lmu: false,
                },
            ]
        );
    }

    #[test]
    fn named_launch_presets_report_unconfigured_optional_apps() {
        let temp = tempfile::tempdir().unwrap();
        let install_root = temp.path().join("Le Mans Ultimate");
        let player = install_root.join("UserData").join("player");
        fs::create_dir_all(&player).unwrap();
        fs::write(install_root.join("start_protected_game.exe"), []).unwrap();
        let configured = temp.path().join("FFBHUB.exe");
        fs::write(&configured, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.lmu_config_path = player.join("direct input.json");
        store.settings.companion_apps = vec![
            CompanionApp {
                name: "FFBHUB".into(),
                path: configured.clone(),
                enabled: false,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
            CompanionApp {
                name: "GoFast".into(),
                path: PathBuf::new(),
                enabled: false,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
        ];

        let plan = store
            .lmu_launch_plan_for_apps(
                LmuLaunchPreset::Desktop,
                Some(&["FFBHUB".into(), "GoFast".into()]),
            )
            .unwrap();

        assert_eq!(plan.companion_apps.len(), 1);
        assert_eq!(plan.companion_apps[0].name, "FFBHUB");
        assert_eq!(plan.companion_apps[0].path, configured);
        assert_eq!(plan.unavailable_companion_apps, ["GoFast"]);
    }

    #[test]
    fn persists_recent_lmu_session_summaries_newest_first() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open_at(temp.path().join("data")).unwrap();
        for index in 0..22 {
            store
                .append_lmu_session_summary(LmuSessionSummary {
                    ended_at_ms: index,
                    duration_seconds: 60 + index,
                    preset_name: format!("Session {index}"),
                    launch_mode: LmuLaunchPreset::Desktop,
                    profile_name: Some("GT3".into()),
                    companions: vec!["FFBHUB".into()],
                    cleanup_results: vec!["FFBHUB: closed".into()],
                    routing_profile_name: Some("GT3".into()),
                    routed_event_count: index,
                    routing_warnings: Vec::new(),
                })
                .unwrap();
        }

        let history = store.lmu_session_history().unwrap();
        assert_eq!(history.len(), 20);
        assert_eq!(history[0].preset_name, "Session 21");
        assert_eq!(history[19].preset_name, "Session 2");
    }

    #[test]
    fn older_lmu_session_summaries_load_without_routing_diagnostics() {
        let summary: LmuSessionSummary = serde_json::from_value(serde_json::json!({
            "endedAtMs": 42,
            "durationSeconds": 90,
            "presetName": "Race",
            "launchMode": "desktop",
            "profileName": "LMGT3",
            "companions": ["FFBHUB"],
            "cleanupResults": []
        }))
        .unwrap();

        assert_eq!(summary.routing_profile_name, None);
        assert_eq!(summary.routed_event_count, 0);
        assert!(summary.routing_warnings.is_empty());
    }

    #[test]
    fn validates_only_companions_for_the_selected_mode() {
        let apps = vec![CompanionApp {
            name: "SteamVR".into(),
            path: PathBuf::new(),
            enabled: true,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: vec![LaunchMode::Vr],
        }];

        assert!(validate_companion_apps_for_mode(&apps, LaunchMode::Desktop).is_empty());
        assert_eq!(
            validate_companion_apps_for_mode(&apps, LaunchMode::Vr).len(),
            1
        );
    }

    #[test]
    fn refreshes_the_existing_launcher_when_launch_settings_change() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("lmukit.exe");
        let helper = temp.path().join("RaceLab.exe");
        fs::write(&pivot, []).unwrap();
        fs::write(&helper, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps = vec![CompanionApp {
            name: "RaceLab".into(),
            path: helper,
            enabled: true,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        }];
        store.settings.lmu_launch_mode = LaunchMode::Vr;
        let option = store.companion_launch_option(&pivot).unwrap();

        store.settings.companion_apps[0].enabled = false;
        store.settings.lmu_launch_mode = LaunchMode::Desktop;
        assert!(store.refresh_companion_launcher_if_exists(&pivot).unwrap());

        let launcher = store.root.join("launch-lmu-with-companions.cmd");
        let script = fs::read_to_string(&launcher).unwrap();
        assert!(!script.contains("RaceLab.exe"));
        assert!(!script.contains("+XR"));
        assert!(script.ends_with("%*\r\n"));
        assert_eq!(
            option,
            format!("cmd /c \"\"{}\" %command%\"", launcher.display())
        );
    }

    #[test]
    fn refreshes_the_launcher_with_the_current_pivot_executable() {
        let temp = tempfile::tempdir().unwrap();
        let old_dir = temp.path().join("LMUKit");
        let new_dir = temp.path().join("Pivot");
        let old_executable = old_dir.join("lmukit.exe");
        let current_executable = new_dir.join("Pivot.exe");
        fs::create_dir(&old_dir).unwrap();
        fs::create_dir(&new_dir).unwrap();
        fs::write(&old_executable, []).unwrap();
        fs::write(&current_executable, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps.clear();
        store.companion_launch_option(&old_executable).unwrap();

        assert!(
            store
                .refresh_companion_launcher_if_exists(&current_executable)
                .unwrap()
        );

        let script = fs::read_to_string(store.root.join("launch-lmu-with-companions.cmd")).unwrap();
        assert!(script.contains(&batch_path(&current_executable)));
        assert!(script.contains(&batch_path(&new_dir)));
        assert!(!script.contains(&batch_path(&old_executable)));
    }

    #[test]
    fn does_not_create_a_launcher_before_the_user_copies_the_steam_option() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("lmukit.exe");
        fs::write(&pivot, []).unwrap();
        let store = Store::open_at(temp.path().join("data")).unwrap();

        assert!(!store.refresh_companion_launcher_if_exists(&pivot).unwrap());
        assert!(!store.root.join("launch-lmu-with-companions.cmd").exists());
    }

    #[test]
    fn moves_new_steam_commands_to_a_pivot_named_launcher_path() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("lmukit.exe");
        fs::write(&pivot, []).unwrap();
        let legacy_root = temp.path().join("LMUKit/LMUKit/data");
        let launcher_root = temp.path().join("Pivot");
        let mut store =
            Store::open_at_with_launcher_root(legacy_root.clone(), launcher_root.clone()).unwrap();
        store.settings.companion_apps.clear();

        let option = store.companion_launch_option(&pivot).unwrap();

        assert!(option.contains(&batch_path(
            &launcher_root.join("launch-lmu-with-companions.cmd")
        )));
        assert!(
            launcher_root
                .join("launch-lmu-with-companions.cmd")
                .is_file()
        );
        assert!(!legacy_root.join("launch-lmu-with-companions.cmd").exists());
        store.save_settings().unwrap();
        assert!(legacy_root.join("settings.json").is_file());
    }

    #[test]
    fn keeps_the_legacy_launcher_synced_until_the_new_command_is_copied() {
        let temp = tempfile::tempdir().unwrap();
        let pivot = temp.path().join("lmukit.exe");
        fs::write(&pivot, []).unwrap();
        let legacy_root = temp.path().join("LMUKit/LMUKit/data");
        let launcher_root = temp.path().join("Pivot");
        let mut store =
            Store::open_at_with_launcher_root(legacy_root.clone(), launcher_root.clone()).unwrap();
        store.settings.companion_apps.clear();
        store.settings.lmu_launch_mode = LaunchMode::Desktop;
        let legacy_launcher = legacy_root.join("launch-lmu-with-companions.cmd");
        fs::write(&legacy_launcher, "old launcher").unwrap();

        assert!(store.refresh_companion_launcher_if_exists(&pivot).unwrap());

        let script = fs::read_to_string(legacy_launcher).unwrap();
        assert!(script.contains(&batch_path(&pivot)));
        assert!(!script.contains("+XR"));
        assert!(
            !launcher_root
                .join("launch-lmu-with-companions.cmd")
                .exists()
        );
    }

    #[test]
    fn assigns_unique_profile_hotkeys() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open_at(temp.path().join("data")).unwrap();
        let first = store
            .import_profile_bytes("GT3", br#"{"Input":{}}"#)
            .unwrap();
        let second = store
            .import_profile_bytes("GTE", br#"{"Input":{}}"#)
            .unwrap();
        store.set_profile_hotkey(first.id, Some(2)).unwrap();
        store.set_profile_hotkey(second.id, Some(2)).unwrap();

        let profiles = store.profiles().unwrap();
        assert_eq!(
            profiles
                .iter()
                .find(|profile| profile.id == first.id)
                .unwrap()
                .hotkey_slot,
            None
        );
        assert_eq!(
            profiles
                .iter()
                .find(|profile| profile.id == second.id)
                .unwrap()
                .hotkey_slot,
            Some(2)
        );
        assert!(store.set_profile_hotkey(second.id, Some(10)).is_err());
    }

    #[test]
    fn renames_profiles_without_allowing_duplicates() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open_at(temp.path().join("data")).unwrap();
        let first = store
            .import_profile_bytes("Old name", br#"{"Input":{}}"#)
            .unwrap();
        store
            .import_profile_bytes("Existing", br#"{"Input":{}}"#)
            .unwrap();

        store.rename_profile(first.id, " New name ".into()).unwrap();
        assert_eq!(store.profiles().unwrap()[1].name, "New name");
        assert!(store.rename_profile(first.id, "existing".into()).is_err());
    }

    #[test]
    fn duplicates_a_complete_profile_without_copying_identity_or_shortcut() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        let mut source = store
            .import_profile_bytes(
                "GT3 Race",
                br#"{"Input":{"Pit Limiter":{"device":"wheel","id":44}},"Unknown":{"kept":true}}"#,
            )
            .unwrap();
        source.assignments = vec!["legacy assignment".into()];
        store.save_profile_metadata(&source).unwrap();
        store.set_profile_hotkey(source.id, Some(3)).unwrap();
        store
            .set_profile_categories(source.id, vec!["GT3".into()], vec!["Race".into()])
            .unwrap();
        let wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();
        store
            .assign_profile_wheel(source.id, Some(wheel.id))
            .unwrap();
        store.settings.virtual_layout = vec![VirtualLayoutEntry {
            logical_action: "pit_limiter".into(),
            virtual_button: 1,
        }];
        let virtual_mapping = VirtualProfileMapping {
            buttons: vec![VirtualButtonMapping {
                device_id: "wheel".into(),
                device_name: "GT Neo".into(),
                physical_button: 12,
                modifiers: Vec::new(),
                logical_action: "pit_limiter".into(),
                hold: None,
            }],
            encoder_groups: Vec::new(),
            system_actions: Vec::new(),
            clutch: None,
            analog_axes: Vec::new(),
        };
        store
            .set_profile_virtual_mapping(source.id, Some(virtual_mapping.clone()))
            .unwrap();

        let duplicate = store.duplicate_profile(source.id).unwrap();
        let second_duplicate = store.duplicate_profile(source.id).unwrap();
        let refreshed_source = store
            .profiles()
            .unwrap()
            .into_iter()
            .find(|profile| profile.id == source.id)
            .unwrap();

        assert_ne!(duplicate.id, source.id);
        assert_eq!(duplicate.name, "GT3 Race copy");
        assert_eq!(second_duplicate.name, "GT3 Race copy 2");
        assert_eq!(duplicate.workspace_id, refreshed_source.workspace_id);
        assert_eq!(duplicate.assignments, refreshed_source.assignments);
        assert_eq!(duplicate.class_tags, vec!["GT3"]);
        assert_eq!(duplicate.custom_tags, vec!["Race"]);
        assert_eq!(duplicate.wheel_id, Some(wheel.id));
        assert_eq!(duplicate.virtual_mapping, Some(virtual_mapping));
        assert_eq!(duplicate.hotkey_slot, None);
        assert_eq!(refreshed_source.hotkey_slot, Some(3));
        assert_eq!(
            fs::read(store.profile_dir(duplicate.id).join(CONFIG_FILE_NAME)).unwrap(),
            fs::read(store.profile_dir(source.id).join(CONFIG_FILE_NAME)).unwrap()
        );
    }

    #[test]
    fn resolves_one_default_profile_per_class_across_wheels() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        let race = store
            .import_profile_bytes("GT3 Race", br#"{"Input":{}}"#)
            .unwrap();
        let alternate = store
            .import_profile_bytes("GT3 Alternate", br#"{"Input":{}}"#)
            .unwrap();
        let first_wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();
        let second_wheel = store
            .create_wheel(Some("Simagic".into()), "FX Pro".into())
            .unwrap();
        store
            .assign_profile_wheel(race.id, Some(first_wheel.id))
            .unwrap();
        store
            .assign_profile_wheel(alternate.id, Some(second_wheel.id))
            .unwrap();
        for profile in [&race, &alternate] {
            store
                .set_profile_categories(profile.id, vec!["GT3".into()], Vec::new())
                .unwrap();
        }

        store
            .set_virtual_profile_default(race.id, "gt3".into())
            .unwrap();
        store
            .set_virtual_profile_default(alternate.id, "GT3".into())
            .unwrap();

        assert_eq!(store.settings.class_profile_defaults.len(), 1);
        let resolved = store.resolve_virtual_profile("gt3").unwrap().unwrap();
        assert_eq!(resolved.id, alternate.id);
        assert!(store.resolve_virtual_profile("HY").unwrap().is_none());
    }

    #[test]
    fn scopes_automatic_profile_defaults_to_the_active_workspace() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        let lmu = store
            .import_profile_bytes("LMU GT3", br#"{"Input":{}}"#)
            .unwrap();
        store
            .set_profile_categories(lmu.id, vec!["GT3".into()], Vec::new())
            .unwrap();
        store
            .set_virtual_profile_default(lmu.id, "GT3".into())
            .unwrap();

        store.set_active_workspace(AC_WORKSPACE_ID).unwrap();
        let ac = store.create_virtual_profile("AC GT3").unwrap();
        store
            .set_profile_categories(ac.id, vec!["GT3".into()], Vec::new())
            .unwrap();
        store
            .set_virtual_profile_default(ac.id, "GT3".into())
            .unwrap();

        assert_eq!(store.settings.class_profile_defaults.len(), 2);
        assert_eq!(
            store.resolve_virtual_profile("GT3").unwrap().unwrap().id,
            ac.id
        );
        store.set_active_workspace(LMU_WORKSPACE_ID).unwrap();
        assert_eq!(
            store.resolve_virtual_profile("GT3").unwrap().unwrap().id,
            lmu.id
        );
    }

    #[test]
    fn migrates_only_unambiguous_legacy_wheel_class_defaults() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let mut store = Store::open_at(data.clone()).unwrap();
        let first = store
            .import_profile_bytes("First", br#"{"Input":{}}"#)
            .unwrap();
        let second = store
            .import_profile_bytes("Second", br#"{"Input":{}}"#)
            .unwrap();
        let first_wheel = store.create_wheel(None, "First wheel".into()).unwrap();
        let second_wheel = store.create_wheel(None, "Second wheel".into()).unwrap();
        store
            .assign_profile_wheel(first.id, Some(first_wheel.id))
            .unwrap();
        store
            .assign_profile_wheel(second.id, Some(second_wheel.id))
            .unwrap();
        store
            .set_profile_categories(first.id, vec!["GT3".into(), "HY".into()], Vec::new())
            .unwrap();
        store
            .set_profile_categories(second.id, vec!["HY".into()], Vec::new())
            .unwrap();
        store.settings.virtual_profile_defaults = vec![
            VirtualProfileDefault {
                wheel_id: first_wheel.id,
                class_tag: Some("GT3".into()),
                profile_id: first.id,
            },
            VirtualProfileDefault {
                wheel_id: first_wheel.id,
                class_tag: Some("HY".into()),
                profile_id: first.id,
            },
            VirtualProfileDefault {
                wheel_id: second_wheel.id,
                class_tag: Some("HY".into()),
                profile_id: second.id,
            },
        ];
        store.save_settings().unwrap();
        drop(store);

        let migrated = Store::open_at(data).unwrap();
        assert_eq!(migrated.settings.class_profile_defaults.len(), 1);
        assert_eq!(
            migrated.resolve_virtual_profile("GT3").unwrap().unwrap().id,
            first.id
        );
        assert!(migrated.resolve_virtual_profile("HY").unwrap().is_none());
        assert_eq!(migrated.settings.virtual_profile_defaults.len(), 3);
    }

    #[test]
    fn removes_defaults_when_profile_identity_changes_or_is_deleted() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        let profile = store
            .import_profile_bytes("GT3", br#"{"Input":{}}"#)
            .unwrap();
        let wheel = store.create_wheel(None, "GT Neo".into()).unwrap();
        store
            .assign_profile_wheel(profile.id, Some(wheel.id))
            .unwrap();
        store
            .set_profile_categories(profile.id, vec!["GT3".into()], Vec::new())
            .unwrap();
        store
            .set_virtual_profile_default(profile.id, "GT3".into())
            .unwrap();

        store
            .set_profile_categories(profile.id, vec!["HY".into()], Vec::new())
            .unwrap();
        assert!(store.settings.class_profile_defaults.is_empty());

        store
            .set_virtual_profile_default(profile.id, "HY".into())
            .unwrap();
        store.settings.last_virtual_profile = Some(profile.id);
        store.save_settings().unwrap();
        let saved = store
            .profiles()
            .unwrap()
            .into_iter()
            .find(|entry| entry.id == profile.id)
            .unwrap();
        store.delete(&saved).unwrap();
        assert!(store.settings.class_profile_defaults.is_empty());
        assert_eq!(store.settings.last_virtual_profile, None);
    }

    #[test]
    fn excludes_disabled_companion_apps() {
        let temp = tempfile::tempdir().unwrap();
        let lmukit = temp.path().join("lmukit.exe");
        let crew_chief = temp.path().join("CrewChiefV4.exe");
        fs::write(&lmukit, []).unwrap();
        fs::write(&crew_chief, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps = vec![CompanionApp {
            name: "Crew Chief".into(),
            path: crew_chief,
            enabled: false,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        }];

        store.companion_launch_option(&lmukit).unwrap();
        let script = fs::read_to_string(store.root.join("launch-lmu-with-companions.cmd")).unwrap();
        assert!(!script.contains("CrewChiefV4.exe"));
    }

    #[test]
    fn validates_enabled_companion_apps_before_creating_a_launcher() {
        let temp = tempfile::tempdir().unwrap();
        let valid = temp.path().join("RaceLab.exe");
        let wrong_type = temp.path().join("helper.cmd");
        fs::write(&valid, []).unwrap();
        fs::write(&wrong_type, []).unwrap();
        let apps = vec![
            CompanionApp {
                name: " ".into(),
                path: PathBuf::new(),
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
            CompanionApp {
                name: "RaceLab".into(),
                path: valid.clone(),
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
            CompanionApp {
                name: "RaceLab duplicate".into(),
                path: valid,
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
            CompanionApp {
                name: "Helper".into(),
                path: wrong_type,
                enabled: true,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
            CompanionApp {
                name: "Disabled draft".into(),
                path: temp.path().join("missing.exe"),
                enabled: false,
                close_with_lmu: false,
                force_close_with_lmu: false,
                launch_modes: default_companion_launch_modes(),
            },
        ];

        let issues = validate_companion_apps(&apps);

        assert_eq!(issues.iter().filter(|issue| issue.index == 0).count(), 2);
        assert!(
            issues.iter().any(|issue| {
                issue.index == 2 && issue.message.contains("already used by app 2")
            })
        );
        assert!(
            issues
                .iter()
                .any(|issue| { issue.index == 3 && issue.message.contains("Windows .exe") })
        );
        assert!(!issues.iter().any(|issue| issue.index == 4));
    }

    #[test]
    fn refuses_to_generate_a_launcher_for_an_invalid_enabled_app() {
        let temp = tempfile::tempdir().unwrap();
        let lmukit = temp.path().join("lmukit.exe");
        fs::write(&lmukit, []).unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        store.settings.companion_apps = vec![CompanionApp {
            name: "LMUFFB".into(),
            path: temp.path().join("missing.exe"),
            enabled: true,
            close_with_lmu: false,
            force_close_with_lmu: false,
            launch_modes: default_companion_launch_modes(),
        }];

        let error = store.companion_launch_option(&lmukit).unwrap_err();

        assert!(error.to_string().contains("executable could not be found"));
        assert!(!store.root.join("launch-lmu-with-companions.cmd").exists());
    }

    #[test]
    fn exports_portable_settings_without_logs_or_recovery_backups() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let mut store = Store::open_at(data.clone()).unwrap();
        let profile = store.create_virtual_profile("Portable profile").unwrap();
        let wheel = store
            .create_wheel(Some("Simagic".into()), "GT Neo".into())
            .unwrap();
        store
            .assign_profile_wheel(profile.id, Some(wheel.id))
            .unwrap();
        fs::write(
            data.join("wheels")
                .join(wheel.id.to_string())
                .join("wheel-image.png"),
            b"managed image",
        )
        .unwrap();
        fs::create_dir_all(data.join("logs")).unwrap();
        fs::write(data.join("logs").join("ignored.log"), b"private log").unwrap();
        fs::write(data.join("backups").join("ignored.json"), b"backup").unwrap();
        let destination = temp.path().join("pivot-settings.zip");

        store.export_portable_bundle(&destination).unwrap();

        let mut archive = zip::ZipArchive::new(File::open(destination).unwrap()).unwrap();
        let names = (0..archive.len())
            .map(|index| archive.by_index(index).unwrap().name().to_owned())
            .collect::<BTreeSet<_>>();
        assert!(names.contains("manifest.json"));
        assert!(names.contains("settings.json"));
        assert!(names.contains("RESTORE.txt"));
        assert!(names.contains(&format!("profiles/{}/profile.json", profile.id)));
        assert!(names.contains(&format!("wheels/{}/wheel.json", wheel.id)));
        assert!(names.contains(&format!("wheels/{}/wheel-image.png", wheel.id)));
        assert!(!names.iter().any(|name| name.starts_with("logs/")));
        assert!(!names.iter().any(|name| name.starts_with("backups/")));
    }

    #[test]
    fn imports_a_portable_backup_and_preserves_a_recovery_archive() {
        let temp = tempfile::tempdir().unwrap();
        let mut source = Store::open_at(temp.path().join("source")).unwrap();
        let imported = source.create_virtual_profile("Imported profile").unwrap();
        source.settings.ui_font_scale = 1.2;
        source.save_settings().unwrap();
        let archive = temp.path().join("portable.zip");
        source.export_portable_bundle(&archive).unwrap();

        let mut destination = Store::open_at(temp.path().join("destination")).unwrap();
        destination.create_virtual_profile("Old profile").unwrap();
        let recovery = destination.import_portable_bundle(&archive).unwrap();

        let profiles = destination.profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].id, imported.id);
        assert_eq!(destination.settings.ui_font_scale, 1.2);
        assert!(recovery.is_file());
        let recovery_archive = zip::ZipArchive::new(File::open(recovery).unwrap()).unwrap();
        assert!(recovery_archive.len() >= 3);
    }

    #[test]
    fn rejects_unknown_files_in_a_portable_backup_without_changing_the_store() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open_at(temp.path().join("data")).unwrap();
        let existing = store.create_virtual_profile("Keep me").unwrap();
        let archive_path = temp.path().join("unsafe.zip");
        let file = File::create(&archive_path).unwrap();
        let mut archive = ZipWriter::new(file);
        archive
            .start_file("manifest.json", SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(br#"{"format":"pivot-portable-settings","formatVersion":1}"#)
            .unwrap();
        archive
            .start_file("unrelated/private.txt", SimpleFileOptions::default())
            .unwrap();
        archive.write_all(b"not Pivot data").unwrap();
        archive.finish().unwrap();

        let error = store.import_portable_bundle(&archive_path).unwrap_err();

        assert!(error.to_string().contains("not part of Pivot"));
        assert_eq!(store.profiles().unwrap()[0].id, existing.id);
    }
}

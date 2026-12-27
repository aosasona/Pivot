export type Device = { key: string; name: string; bindingCount: number };

export type Profile = {
  id: string;
  name: string;
  hotkeySlot: number | null;
  bindingCount: number;
  devices: Device[];
  hasWheelImage: boolean;
  wheelTags: string[];
  wheelBrand: string | null;
  wheelName: string | null;
  classTags: string[];
  customTags: string[];
  differsFromLive: boolean | null;
  wheelId: string | null;
};

export type Wheel = {
  id: string;
  brand: string | null;
  name: string;
  hasImage: boolean;
  profileCount: number;
};

export type WheelControlLabel = {
  deviceId: string;
  physicalButton: number;
  label: string;
};

export type Workspace = {
  id: string;
  name: string;
  kind: "le_mans_ultimate" | "assetto_corsa" | "generic";
};

export type Binding = {
  action: string;
  deviceKey: string;
  deviceName: string;
  inputId: number;
  alternate: boolean;
};

export type BindingLookup = {
  control: string;
  inputId: number;
  matches: { profileName: string; action: string; alternate: boolean }[];
};

export type BindingAssignmentCandidate = {
  control: string;
  inputId: number;
  deviceKey: string;
  deviceName: string;
  conflicts: { action: string; alternate: boolean }[];
};

export type Snapshot = {
  profiles: Profile[];
  wheels: Wheel[];
  workspaces: Workspace[];
  activeWorkspaceId: string;
  activeWorkspaceKind: Workspace["kind"];
  activeProfile: string | null;
  lmuConfigPath: string;
  lmuSettingsPath: string;
  assettoCorsaPath: string;
  activeProfileDirty: boolean | null;
  uiFontScale: number;
  classicProfileLayout: boolean;
  inputMode: "legacy" | "virtual";
  autoStartVirtualProfile: boolean;
  startOnBoot: boolean;
  startMinimized: boolean;
  crashRestartAttempts: number;
  companionApps: CompanionApp[];
  companionLaunchPresets: CompanionLaunchPreset[];
  lmuLaunchMode: "desktop" | "vr";
};

export type CompanionApp = {
  name: string;
  path: string;
  enabled: boolean;
  closeWithLmu?: boolean;
  forceCloseWithLmu?: boolean;
  launchModes: Array<"desktop" | "vr">;
};
export type CompanionLaunchPreset = {
  id: string;
  name: string;
  launchMode: "desktop" | "open_xr" | "steam_vr";
  companionApps: string[];
  autoEnableRemapping: boolean;
};
export type LmuLaunchPreflight = {
  launcherReady: boolean;
  lmuRunning: boolean;
  apps: Array<{
    name: string;
    alreadyRunning: boolean;
    closeWithLmu: boolean;
    forceCloseWithLmu: boolean;
  }>;
  skippedCompanions: string[];
};
export type LmuSessionSummary = {
  endedAtMs: number;
  durationSeconds: number;
  presetName: string;
  launchMode: "desktop" | "open_xr" | "steam_vr";
  profileName: string | null;
  companions: string[];
  cleanupResults: string[];
  routingProfileName: string | null;
  routedEventCount: number;
  routingWarnings: string[];
};
export type LmuLaunchSessionStatus = {
  phase: "" | "starting" | "running" | "finished" | "failed";
  presetName: string | null;
  launchMode: "desktop" | "open_xr" | "steam_vr" | null;
  profileName: string | null;
  startedAtMs: number | null;
  elapsedSeconds: number;
  companions: string[];
  cleanupResults: string[];
  lastSummary: LmuSessionSummary | null;
};
export type VirtualBindingDevice = {
  key: string;
  name: string;
  buttonBindingCount: number;
  likelyVirtual: boolean;
};
export type VirtualAction = { action: string; virtualButton: number };
export type VirtualProfileMapping = {
  deviceId: string;
  deviceName: string;
  physicalButton: number;
  modifiers: VirtualButtonModifier[];
  logicalAction: string;
  hold: {
    logicalAction: string;
    durationMs: number;
    holdOnly: boolean;
  } | null;
};
export type VirtualAxisId =
  | "x"
  | "y"
  | "z"
  | "rx"
  | "ry"
  | "rz"
  | "slider0"
  | "slider1"
  | "wheel";
export type VirtualAxisCalibration = {
  minimum: number;
  maximum: number;
  inverted: boolean;
  released_deadzone_percent: number;
  engaged_deadzone_percent: number;
};
export type VirtualAxisInput = {
  device_id: string;
  device_name: string;
  physical_axis: number;
  calibration: VirtualAxisCalibration;
};
export type VirtualClutchInput =
  | {
      kind: "button";
      device_id: string;
      device_name: string;
      physical_button: number;
    }
  | ({ kind: "axis" } & VirtualAxisInput);
export type VirtualClutchMapping =
  | { mode: "direct"; input: VirtualAxisInput }
  | {
      mode: "dual";
      full: VirtualClutchInput;
      bite: VirtualClutchInput;
      bite_point_percent: number;
      use_workspace_bite_point: boolean;
    }
  | {
      mode: "combined";
      input: VirtualAxisInput;
      firmware_bite_point_percent: number | null;
      bite_point_percent: number;
      use_workspace_bite_point: boolean;
    };
export type VirtualAnalogAxisMapping = {
  name: string;
  input: VirtualAxisInput;
  virtual_axis: VirtualAxisId;
};
export type WorkspaceClutchSettings = {
  workspace_id: string;
  virtual_axis: VirtualAxisId;
  shared_bite_point_percent: number;
};
export type ClutchConfiguration = {
  mapping: VirtualClutchMapping | null;
  analogAxes: VirtualAnalogAxisMapping[];
  workspace: WorkspaceClutchSettings | null;
  availableVirtualAxes: VirtualAxisId[];
};
export type ClutchInputCapture =
  | {
      kind: "button";
      deviceId: string;
      deviceName: string;
      physicalButton: number;
    }
  | {
      kind: "axis";
      deviceId: string;
      deviceName: string;
      physicalAxis: number;
      minimum: number;
      maximum: number;
    };
export type VirtualButtonModifier = {
  deviceId: string;
  deviceName: string;
  physicalButton: number;
};
export type VirtualButtonCapture = {
  mapping: VirtualProfileMapping;
  conflictingActions: string[];
  holdConflict: boolean;
};
export type CaptureAudioDevice = {
  id: string;
  name: string;
  active: boolean;
  muted: boolean | null;
  default: boolean;
  defaultCommunications: boolean;
};
export type PlaybackApplication = {
  executable: string;
  volumePercent: number;
  muted: boolean;
  sessionCount: number;
};
export type SystemActionBinding = {
  scope: "profile" | "global";
  deviceId: string;
  deviceName: string;
  physicalButton: number;
  modifiers: VirtualButtonModifier[];
  actionType: "microphone" | "application_volume";
  operation:
    | "toggle"
    | "mute"
    | "unmute"
    | "increase"
    | "decrease"
    | "toggle_mute";
  targetType: "default" | "communications" | "specific" | "application";
  targetId: string | null;
  stepPercent: number;
  playFeedbackSound: boolean;
};
export type PhysicalControlCapture = Omit<
  SystemActionBinding,
  | "scope"
  | "actionType"
  | "operation"
  | "targetType"
  | "targetId"
  | "stepPercent"
  | "playFeedbackSound"
>;
export type VirtualControlInspection = {
  control: string;
  deviceId: string;
  deviceName: string;
  physicalButton: number;
  modifiers: VirtualButtonModifier[];
  matches: {
    logicalAction: string;
    virtualButton: number | null;
    systemAction: boolean;
    activation: "press" | "hold";
  }[];
};
export type VirtualMappingImport = {
  mappings: VirtualProfileMapping[];
  added: number;
  alreadyMapped: number;
  skippedWithoutVirtualAction: number;
  skippedNonButton: number;
  skippedUnknownDevice: number;
  conflictingControls: number;
};
export type WheelVirtualMapping = {
  mappings: VirtualProfileMapping[];
  profileCount: number;
};
export type LiveInputDevice = {
  deviceId: string;
  deviceName: string;
  buttonCount: number;
};
export type LiveInputEvent = {
  deviceId: string;
  deviceName: string;
  buttonId: number;
  pressed: boolean;
};
export type VirtualProfileDefault = {
  classTag: string;
  profileId: string;
  profileName: string;
};
export type VirtualEncoderControl = {
  deviceId: string;
  deviceName: string;
  physicalButton: number;
};
export type VirtualEncoderMode = {
  name: string;
  clockwiseAction: string;
  counterclockwiseAction: string;
};
export type VirtualEncoderGroup = {
  name: string;
  clockwise: VirtualEncoderControl;
  counterclockwise: VirtualEncoderControl;
  cycle: VirtualEncoderControl | null;
  modes: VirtualEncoderMode[];
};
export type VirtualRoutingStatus = {
  active: boolean;
  profileId: string | null;
  profileName: string | null;
  identity: string | null;
  routedEventCount: number;
  lastEvent: string | null;
  error: string | null;
  selectionReason: string | null;
  activeEncoderModes: { encoderName: string; modeName: string }[];
  clutchOutputPercent: number | null;
  clutchAxis: string | null;
  clutchPrimaryInputPercent: number | null;
  clutchBiteInputPercent: number | null;
  analogAxisOutputs: {
    name: string;
    inputPercent: number;
    outputPercent: number;
    virtualAxis: string;
  }[];
};
export type TemporaryRoutingPauseLease = {
  leaseId: string;
  status: VirtualRoutingStatus;
};
export type LmuCarContextStatus = {
  connected: boolean;
  gameVersion: number | null;
  vehicleId: string | null;
  vehicleName: string | null;
  classRaw: string | null;
  classId: string | null;
  classLabel: string | null;
  sessionState:
    | "menu"
    | "loading"
    | "session"
    | "realtime"
    | "replay"
    | "unknown";
  source: "rest" | "shared_memory" | "manual" | "unknown";
  observedAt: string | null;
  status: "confirmed" | "stale" | "unknown";
  message: string;
};
export type AcCarContextStatus = {
  connected: boolean;
  carId: string | null;
  carName: string | null;
  tags: string[];
  sessionState: "unknown" | "replay" | "live" | "paused";
  observedAt: string | null;
  message: string;
};
export type LmuRuntimeStatus = {
  running: boolean;
  processName: string | null;
};
export type AutoProfileSelectionStatus = {
  enabled: boolean;
  paused: boolean;
  candidateClass: string | null;
  confirmedObservations: number;
  requiredObservations: number;
  message: string;
};
export type VirtualSetupStatus = {
  identity: string;
  buttonCount: number;
  usedButtonCount: number;
  nextVirtualButton: number | null;
};
export type VirtualButtonPulse = {
  virtualButton: number;
  identity: string;
  nextVirtualButton: number | null;
};
export type VirtualSetupEvent = {
  pulse: VirtualButtonPulse | null;
  action: string | null;
  error: string | null;
};
export type DiagnosticDevice = {
  name: string;
  productName: string;
  buttonCount: number;
};
export type DiagnosticStatus = {
  appVersion: string;
  logDirectory: string;
  currentLogSize: number;
  retainedLogFiles: number;
  logRetentionDays: number;
  recentErrors: string[];
  activeProfile: string | null;
  inputMode: string;
  virtualHealth: string;
  routing: VirtualRoutingStatus;
  devices: DiagnosticDevice[];
};
export type StartupHealth = {
  level: "ready" | "warning" | "error";
  title: string;
  message: string;
  buttonCount: number | null;
};
export type VirtualProfileReadiness = {
  mappingCount: number;
  encoderCount: number;
  missingDevices: string[];
  warnings: string[];
};
export type JsonPrimitive = string | number | boolean | null;
export type JsonValue = JsonPrimitive | JsonObject | JsonValue[];
export type JsonObject = { [key: string]: JsonValue };

export type Page =
  | "home"
  | "profiles"
  | "automatic"
  | "wheels"
  | "bindings"
  | "virtual"
  | "game"
  | "settings"
  | "help";

export const emptySnapshot: Snapshot = {
  profiles: [],
  wheels: [],
  workspaces: [
    {
      id: "le-mans-ultimate",
      name: "Le Mans Ultimate",
      kind: "le_mans_ultimate",
    },
    {
      id: "assetto-corsa",
      name: "Assetto Corsa",
      kind: "assetto_corsa",
    },
  ],
  activeWorkspaceId: "le-mans-ultimate",
  activeWorkspaceKind: "le_mans_ultimate",
  activeProfile: null,
  lmuConfigPath: "",
  lmuSettingsPath: "",
  assettoCorsaPath: "",
  activeProfileDirty: null,
  uiFontScale: 1,
  classicProfileLayout: false,
  inputMode: "legacy",
  autoStartVirtualProfile: false,
  startOnBoot: false,
  startMinimized: false,
  crashRestartAttempts: 3,
  companionApps: [],
  companionLaunchPresets: [],
  lmuLaunchMode: "desktop",
};

export const emptyCarContextStatus: LmuCarContextStatus = {
  connected: false,
  gameVersion: null,
  vehicleId: null,
  vehicleName: null,
  classRaw: null,
  classId: null,
  classLabel: null,
  sessionState: "unknown",
  source: "unknown",
  observedAt: null,
  status: "unknown",
  message: "Waiting for LMU shared memory.",
};

export const emptyAcCarContextStatus: AcCarContextStatus = {
  connected: false,
  carId: null,
  carName: null,
  tags: [],
  sessionState: "unknown",
  observedAt: null,
  message: "Waiting for Assetto Corsa shared memory.",
};

export const emptyAutoProfileSelectionStatus: AutoProfileSelectionStatus = {
  enabled: false,
  paused: false,
  candidateClass: null,
  confirmedObservations: 0,
  requiredObservations: 2,
  message: "Automatic profile selection is off.",
};

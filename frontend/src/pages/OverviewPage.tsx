import {
  CarFront,
  ChevronRight,
  Radio,
  RefreshCw,
  Play,
  SlidersHorizontal,
  Sparkles,
  Upload,
  Wrench,
  Zap,
} from "lucide-react";
import { useState } from "react";
import { ConfirmDialog, type Confirmation } from "../components/ConfirmDialog";
import type { InputMode } from "../components/InputModeSwitch";
import { WheelImage } from "../components/WheelImage";
import type {
  AutoProfileSelectionStatus,
  CompanionLaunchPreset,
  LmuCarContextStatus,
  Profile,
  VirtualRoutingStatus,
} from "../models";

function contextStateLabel(context: LmuCarContextStatus) {
  if (context.connected && context.status === "confirmed") return "Live";
  if (context.connected) return "Waiting";
  if (context.status === "stale") return "Stale";
  return "Offline";
}

function displaySession(value: LmuCarContextStatus["sessionState"]) {
  if (value === "realtime") return "Driving";
  return value[0].toUpperCase() + value.slice(1);
}

function displayObservedAt(value: string | null) {
  if (!value) return "No observation yet";
  const date = new Date(value);
  if (Number.isNaN(date.valueOf())) return value;
  return `Observed ${date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" })}`;
}

type Props = {
  active?: Profile;
  activeDirty: boolean | null;
  selected?: Profile;
  wheelImageUrl: string | null;
  wheelImageRevision: number;
  profiles: Profile[];
  busy: boolean;
  inputMode: InputMode;
  routing: VirtualRoutingStatus;
  carContext: LmuCarContextStatus;
  autoProfileSelection: AutoProfileSelectionStatus;
  launchPresets: CompanionLaunchPreset[];
  selectedLaunchPresetId: string | null;
  launchMode: "desktop" | "open_xr" | "steam_vr";
  launchSessionActive: boolean;
  onNavigate: (page: "profiles" | "bindings" | "game") => void;
  onActivate: (profile: Profile) => void;
  onUpdate: (profile: Profile) => void;
  onDismissDirty: () => void;
  onSetAutoProfileSelection: (enabled: boolean) => void;
  onResumeAutoProfileSelection: () => void;
  onLaunchPresetSelect: (presetId: string) => void;
  onLaunchModeChange: (mode: "desktop" | "open_xr" | "steam_vr") => void;
  onReviewLaunch: () => void;
};

export function OverviewPage({
  active,
  activeDirty,
  selected,
  wheelImageUrl,
  wheelImageRevision,
  profiles,
  busy,
  inputMode,
  routing,
  carContext,
  autoProfileSelection,
  launchPresets,
  selectedLaunchPresetId,
  launchMode,
  launchSessionActive,
  onNavigate,
  onActivate,
  onUpdate,
  onDismissDirty,
  onSetAutoProfileSelection,
  onResumeAutoProfileSelection,
  onLaunchPresetSelect,
  onLaunchModeChange,
  onReviewLaunch,
}: Props) {
  const legacyMode = inputMode === "legacy";
  const hero = legacyMode ? (active ?? selected) : (selected ?? active);
  const heroIsLive =
    !legacyMode && routing.active && routing.profileId === hero?.id;
  const highlightedProfileId = legacyMode
    ? active?.id
    : routing.active
      ? routing.profileId
      : selected?.id;
  const wheelName = hero
    ? [hero.wheelBrand, hero.wheelName].filter(Boolean).join(" ") ||
      "Wheel not assigned"
    : "No profile selected";
  const routingLabel = legacyMode
    ? activeDirty
      ? "File changed"
      : active
        ? "Prepared"
        : "Not prepared"
    : routing.active
      ? "Remapping live"
      : "Remapping off";
  const autoLabel = !autoProfileSelection.enabled
    ? "Manual"
    : autoProfileSelection.paused
      ? "Manual hold"
      : "Automatic";
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const selectedLaunchPreset = launchPresets.find(
    (preset) => preset.id === selectedLaunchPresetId,
  );
  return (
    <>
      <div className="overview-command-center">
        <section className="overview-live-card">
          <div className="overview-live-main">
            <div className="overview-live-copy">
              <span className="overview-live-kicker">
                <i className={heroIsLive ? "active" : ""} />
                {legacyMode ? "Prepared LMU setup" : "Current live setup"}
              </span>
              <h2>{hero?.name ?? "Choose your race setup"}</h2>
              <p>{wheelName}</p>
              {hero && (
                <div className="overview-profile-facts">
                  <span>{hero.bindingCount} file bindings</span>
                  <span>{hero.devices.length} devices</span>
                  <span>{profiles.length} saved profiles</span>
                </div>
              )}
              <div className="overview-live-actions">
                {hero && (
                  <button
                    className="primary"
                    disabled={
                      busy ||
                      (legacyMode && hero.id === active?.id) ||
                      heroIsLive
                    }
                    onClick={() => onActivate(hero)}
                  >
                    <Zap size={17} fill="currentColor" />
                    {legacyMode
                      ? hero.id === active?.id
                        ? "Prepared"
                        : "Prepare profile"
                      : heroIsLive
                        ? "Live now"
                        : "Use profile live"}
                  </button>
                )}
                {legacyMode && active?.differsFromLive && activeDirty && (
                  <button
                    className="secondary"
                    onClick={() =>
                      setConfirmation({
                        title: `Update ${active.name} from LMU?`,
                        description:
                          "This replaces the saved profile with LMU's current bindings. Pivot will create a recovery backup first.",
                        confirmLabel: "Update from LMU",
                        onConfirm: () => {
                          onUpdate(active);
                          setConfirmation(null);
                        },
                      })
                    }
                  >
                    Update saved profile
                  </button>
                )}
                {legacyMode && activeDirty && (
                  <button className="secondary" onClick={onDismissDirty}>
                    Dismiss warning
                  </button>
                )}
                <button
                  className="secondary"
                  onClick={() => onNavigate("profiles")}
                >
                  Open garage <ChevronRight size={17} />
                </button>
              </div>
            </div>
            <div className="overview-wheel-stage">
              <div className="halo" />
              <img
                src={wheelImageUrl ?? "/wheel-hero.png"}
                alt={
                  wheelImageUrl
                    ? `Wheel assigned to ${hero?.name ?? "this profile"}`
                    : "A generic GT racing wheel and wheelbase"
                }
              />
            </div>
          </div>
          <div className="overview-status-rail">
            <span className={!legacyMode && routing.active ? "active" : ""}>
              <i />
              <small>Routing</small>
              <strong>{routingLabel}</strong>
            </span>
            <span
              className={
                autoProfileSelection.enabled && !autoProfileSelection.paused
                  ? "active"
                  : ""
              }
            >
              <i />
              <small>Selection</small>
              <strong>{autoLabel}</strong>
            </span>
            <span className={carContext.connected ? "active" : ""}>
              <i />
              <small>LMU</small>
              <strong>{displaySession(carContext.sessionState)}</strong>
            </span>
            <span className={routing.identity ? "active" : ""}>
              <i />
              <small>Virtual device</small>
              <strong>{routing.identity ?? "Not connected"}</strong>
            </span>
          </div>
        </section>

        <section className="overview-launcher-card">
          <div className="overview-launcher-copy">
            <span className="eyebrow">Race launcher</span>
            <h3>
              {launchSessionActive
                ? "LMU session in progress"
                : "Start Le Mans Ultimate"}
            </h3>
            <p>
              {launchSessionActive
                ? "Open the session view for elapsed time, started apps, and cleanup status."
                : "Choose what this session needs, review it, then launch LMU and its companion apps together."}
            </p>
          </div>
          {!launchSessionActive && (
            <div className="overview-launcher-fields">
              <label>
                <span>Preset</span>
                <select
                  value={selectedLaunchPresetId ?? ""}
                  onChange={(event) => onLaunchPresetSelect(event.target.value)}
                >
                  <option value="">Custom</option>
                  {launchPresets.map((preset) => (
                    <option key={preset.id} value={preset.id}>
                      {preset.name}
                    </option>
                  ))}
                </select>
                <small>
                  {selectedLaunchPreset
                    ? `${selectedLaunchPreset.companionApps.length} apps · ${selectedLaunchPreset.autoEnableRemapping ? "starts remapping" : "keeps remapping unchanged"}`
                    : "Uses the mode below without a preset app list"}
                </small>
              </label>
              <div className="overview-launch-mode">
                <span>Display mode</span>
                <div>
                  {(["desktop", "open_xr", "steam_vr"] as const).map((mode) => (
                    <button
                      type="button"
                      key={mode}
                      className={launchMode === mode ? "active" : ""}
                      onClick={() => onLaunchModeChange(mode)}
                    >
                      {mode === "open_xr"
                        ? "OpenXR"
                        : mode === "steam_vr"
                          ? "SteamVR"
                          : "Desktop"}
                    </button>
                  ))}
                </div>
                <small>
                  {launchMode === "open_xr"
                    ? "Native OpenXR using +XR"
                    : launchMode === "steam_vr"
                      ? "SteamVR using +VR"
                      : "Standard desktop launch"}
                </small>
              </div>
            </div>
          )}
          <button
            className="primary overview-launch-button"
            onClick={onReviewLaunch}
          >
            <Play fill="currentColor" />
            {launchSessionActive ? "View session" : "Review and launch"}
          </button>
        </section>

        <div className="overview-middle-grid">
          <section
            className={`overview-context-card context-${carContext.status}`}
          >
            <div className="car-context-heading">
              <div>
                <span className="eyebrow">LMU context</span>
                <h3>{carContext.vehicleName ?? "Waiting for LMU"}</h3>
              </div>
              <span
                className={`car-context-state ${carContext.connected ? "connected" : ""}`}
              >
                <i /> {contextStateLabel(carContext)}
              </span>
            </div>
            <div className="car-context-details">
              <CarFront />
              <span>
                <small>Vehicle</small>
                <strong>{carContext.vehicleId ?? "Not detected"}</strong>
                <em>
                  {carContext.vehicleId
                    ? "Player vehicle identifier"
                    : "Waiting for a player vehicle"}
                </em>
              </span>
              <span>
                <small>Class</small>
                <strong>
                  {carContext.classLabel ?? carContext.classRaw ?? "Unknown"}
                </strong>
                <em>
                  {carContext.classLabel && carContext.classRaw
                    ? `LMU reports ${carContext.classRaw}`
                    : "No matching profile tag"}
                </em>
              </span>
              <span>
                <small>Session</small>
                <strong>{displaySession(carContext.sessionState)}</strong>
                <em>
                  {carContext.source === "shared_memory"
                    ? "LMU shared memory"
                    : "Source unavailable"}
                </em>
              </span>
              <span>
                <small>Freshness</small>
                <strong>{contextStateLabel(carContext)}</strong>
                <em title={carContext.observedAt ?? undefined}>
                  {displayObservedAt(carContext.observedAt)}
                </em>
              </span>
            </div>
            <div className="car-context-footer">
              <div>
                <strong>Automatic profile selection</strong>
                <span>
                  {autoProfileSelection.enabled
                    ? autoProfileSelection.message
                    : carContext.message}
                </span>
              </div>
              <div className="car-context-actions">
                {autoProfileSelection.enabled &&
                  autoProfileSelection.paused && (
                    <button
                      type="button"
                      className="secondary compact"
                      disabled={busy || inputMode !== "virtual"}
                      onClick={onResumeAutoProfileSelection}
                    >
                      <RefreshCw /> Resume auto
                    </button>
                  )}
                <label className="inline-switch">
                  <span>Auto-select</span>
                  <input
                    type="checkbox"
                    checked={autoProfileSelection.enabled}
                    disabled={busy}
                    onChange={(event) =>
                      onSetAutoProfileSelection(event.target.checked)
                    }
                  />
                </label>
              </div>
            </div>
          </section>

          <section className="overview-session-card">
            <div className="section-head">
              <div>
                <span className="eyebrow">At a glance</span>
                <h3>Session controls</h3>
              </div>
              <Radio className={routing.active ? "active" : ""} />
            </div>
            <button onClick={() => onNavigate("bindings")}>
              <SlidersHorizontal />
              <span>
                <strong>Edit profile controls</strong>
                <small>Buttons, clutch and system actions</small>
              </span>
              <ChevronRight />
            </button>
            <button onClick={() => onNavigate("game")}>
              <Wrench />
              <span>
                <strong>Tune LMU settings</strong>
                <small>FFB, display and game options</small>
              </span>
              <ChevronRight />
            </button>
            <button onClick={() => onNavigate("profiles")}>
              <Upload />
              <span>
                <strong>Import a preset</strong>
                <small>Add an LMU profile to the garage</small>
              </span>
              <ChevronRight />
            </button>
          </section>
        </div>

        <section className="overview-garage">
          <div className="section-head">
            <div>
              <span className="eyebrow">Your garage</span>
              <h3>Quick profile switch</h3>
            </div>
            <button
              className="text-button"
              onClick={() => onNavigate("profiles")}
            >
              Manage all <ChevronRight size={16} />
            </button>
          </div>
          <div className="overview-profile-strip">
            {profiles.slice(0, 4).map((profile) => (
              <button
                key={profile.id}
                className={
                  profile.id === highlightedProfileId
                    ? "overview-mini-profile active"
                    : "overview-mini-profile"
                }
                onClick={() => onActivate(profile)}
              >
                <WheelImage
                  wheelId={profile.wheelId}
                  hasImage={profile.hasWheelImage}
                  alt={`${profile.wheelName ?? profile.name} wheel`}
                  className="mini-profile-wheel"
                  revision={wheelImageRevision}
                />
                <div>
                  <strong>{profile.name}</strong>
                  <small>
                    {profile.bindingCount} bindings ·{" "}
                    {profile.devices[0]?.name ?? "Input profile"}
                  </small>
                </div>
                {profile.hotkeySlot && <kbd>Ctrl Alt {profile.hotkeySlot}</kbd>}
              </button>
            ))}
            {!profiles.length && (
              <div className="empty">
                <Sparkles size={22} />
                <span>Your saved profiles will appear here.</span>
              </div>
            )}
          </div>
        </section>
      </div>
      <ConfirmDialog
        confirmation={confirmation}
        busy={busy}
        onClose={() => setConfirmation(null)}
      />
    </>
  );
}

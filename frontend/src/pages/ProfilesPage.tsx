import {
  CircleCheck,
  FolderOpen,
  Gauge,
  Gamepad2,
  IdCard,
  Mic2,
  Play,
  Search,
  TableProperties,
  Upload,
} from "lucide-react";
import { useState } from "react";
import { ActionMenu } from "../components/ActionMenu";
import { ConfirmDialog, type Confirmation } from "../components/ConfirmDialog";
import type { InputMode } from "../components/InputModeSwitch";
import { ProfileTagPicker } from "../components/ProfileTagPicker";
import { ProfileLegacyTools } from "../components/ProfileLegacyTools";
import {
  ProfileVirtualMappings,
  type ProfileInputSection,
} from "../components/ProfileVirtualMappings";
import { WheelImage } from "../components/WheelImage";
import { MappingCoverageDialog } from "../components/MappingCoverageDialog";
import { SearchSelect } from "../components/SearchSelect";
import { DEFAULT_LMU_CLASS_TAGS, displayClassTag } from "../lib/classTags";
import type {
  Device,
  Binding,
  BindingAssignmentCandidate,
  JsonObject,
  Profile,
  VirtualRoutingStatus,
  Wheel,
  Workspace,
} from "../models";

export type ProfileDetailTab = "overview" | ProfileInputSection | "lmu-file";

function wheelLabel(profile: Profile) {
  return (
    [profile.wheelBrand, profile.wheelName].filter(Boolean).join(" ") || null
  );
}

function classSlug(tag: string) {
  return tag.toLowerCase().replace(/[^a-z0-9]+/g, "-");
}

type Props = {
  profiles: Profile[];
  wheels: Wheel[];
  selected?: Profile;
  wheelImageRevision: number;
  activeId: string | null;
  activeDirty: boolean | null;
  selectedId: string | null;
  query: string;
  busy: boolean;
  inputMode: InputMode;
  routing: VirtualRoutingStatus;
  loading: boolean;
  classicLayout: boolean;
  setQuery: (value: string) => void;
  setSelectedId: (value: string) => void;
  onActivate: (profile: Profile) => void;
  detailTab: ProfileDetailTab;
  onDetailTabChange: (tab: ProfileDetailTab) => void;
  onImport: (file: File) => void;
  onCapture: (name: string) => void;
  onCreateVirtual: (name: string) => void;
  onUpdate: (profile: Profile) => void;
  onDuplicate: (profile: Profile) => void;
  onDelete: (profile: Profile) => void;
  onReveal: () => void;
  onRemoveDevice: (profile: Profile, device: Device) => void;
  onSaveCategories: (
    profile: Profile,
    profileName: string,
    classTags: string[],
    customTags: string[],
  ) => void;
  onCreateWheel: (profile: Profile, brand: string, name: string) => void;
  onAssignWheel: (profile: Profile, wheel: Wheel | null) => void;
  onNotice: (message: string) => void;
  onOpenVirtualInput: () => void;
  onDismissDirty: () => void;
  workspaceKind: Workspace["kind"];
  bindings: Binding[];
  profileDocument: JsonObject | null;
  profileDocumentBaseline: JsonObject | null;
  profileDocumentLoading: boolean;
  onClearBinding: (profile: Profile, binding: Binding) => void;
  onAssignBinding: (
    profile: Profile,
    action: string,
    alternate: boolean,
    candidate: BindingAssignmentCandidate,
  ) => Promise<void>;
  onProfileDocumentChange: (document: JsonObject) => void;
  onSaveProfileDocument: (activate: boolean) => void;
};

export function ProfilesPage(props: Props) {
  const {
    profiles,
    wheels,
    selected,
    wheelImageRevision,
    activeId,
    activeDirty,
    selectedId,
    query,
    busy,
    inputMode,
    routing,
    loading,
    classicLayout,
    setQuery,
    setSelectedId,
    onActivate,
    detailTab,
    onDetailTabChange,
    onImport,
    onCapture,
    onCreateVirtual,
    onUpdate,
    onDuplicate,
    onDelete,
    onReveal,
    onRemoveDevice,
    onSaveCategories,
    onCreateWheel,
    onAssignWheel,
    onNotice,
    onOpenVirtualInput,
    onDismissDirty,
    workspaceKind,
    bindings,
    profileDocument,
    profileDocumentBaseline,
    profileDocumentLoading,
    onClearBinding,
    onAssignBinding,
    onProfileDocumentChange,
    onSaveProfileDocument,
  } = props;
  const isLmu = workspaceKind === "le_mans_ultimate";
  const isGeneric = workspaceKind === "generic";
  const legacyMode = isLmu && inputMode === "legacy";
  const selectedIsLive =
    !legacyMode && routing.active && routing.profileId === selected?.id;
  const selectedIsPrepared =
    legacyMode && selected?.id === activeId && !activeDirty;
  const selectedIsReady = selectedIsLive || selectedIsPrepared;
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [captureName, setCaptureName] = useState("");
  const [wheelFilter, setWheelFilter] = useState<string | null>(null);
  const [classFilter, setClassFilter] = useState<string | null>(null);
  const [coverageOpen, setCoverageOpen] = useState(false);
  const wheelOptions = Array.from(
    new Set(
      profiles
        .map((profile) => wheelLabel(profile))
        .filter((label): label is string => Boolean(label)),
    ),
  ).sort();
  const classTags = Array.from(
    new Set(profiles.flatMap((profile) => profile.classTags)),
  ).sort();
  const visibleProfiles = profiles.filter(
    (profile) =>
      [
        profile.name,
        profile.wheelBrand,
        profile.wheelName,
        ...profile.classTags,
        ...profile.customTags,
      ]
        .filter(Boolean)
        .join(" ")
        .toLowerCase()
        .includes(query.trim().toLowerCase()) &&
      (!wheelFilter || wheelLabel(profile) === wheelFilter) &&
      (!classFilter || profile.classTags.includes(classFilter)),
  );
  const acceptFiles = (files: FileList | null) => {
    if (files?.[0]) onImport(files[0]);
  };
  return (
    <section
      className={`profiles-page panel ${classicLayout ? "classic-layout" : "gallery-layout"}`}
      onDragOver={(event) => event.preventDefault()}
      onDrop={(event) => {
        event.preventDefault();
        if (isLmu) acceptFiles(event.dataTransfer.files);
      }}
    >
      <div className="profiles-toolbar">
        <div className="search-box">
          <Search size={17} />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search your profiles"
          />
        </div>
        {!classicLayout &&
          (wheelOptions.length > 0 || classTags.length > 0) && (
            <div className="category-browser">
              <SearchSelect
                label="Wheel"
                value={wheelFilter}
                options={wheelOptions}
                onChange={setWheelFilter}
              />
              <SearchSelect
                label={isLmu ? "Class" : isGeneric ? "Tag" : "Car tag"}
                value={classFilter}
                options={classTags}
                formatOption={isLmu ? displayClassTag : undefined}
                onChange={setClassFilter}
              />
            </div>
          )}
        <div className="profile-tools">
          <div className="capture-box">
            <input
              value={captureName}
              onChange={(event) => setCaptureName(event.target.value)}
              placeholder="New profile name"
            />
            <button
              disabled={busy || !captureName.trim()}
              onClick={() => {
                if (isLmu) onCapture(captureName);
                else onCreateVirtual(captureName);
                setCaptureName("");
              }}
            >
              {isLmu ? "Capture LMU" : "Create profile"}
            </button>
          </div>
          <button className="secondary compact" onClick={onReveal}>
            <FolderOpen /> Folder
          </button>
          <button
            className="secondary compact"
            disabled={!profiles.length}
            onClick={() => setCoverageOpen(true)}
          >
            <TableProperties /> Compare mappings
          </button>
          {isLmu && (
            <label className="primary compact image-picker">
              <Upload /> Import
              <input
                type="file"
                accept="application/json,.json"
                disabled={busy}
                onChange={(event) => {
                  acceptFiles(event.target.files);
                  event.target.value = "";
                }}
              />
            </label>
          )}
        </div>
      </div>
      {classicLayout && (wheelOptions.length > 0 || classTags.length > 0) && (
        <div className="category-browser">
          <SearchSelect
            label="Wheel"
            value={wheelFilter}
            options={wheelOptions}
            onChange={setWheelFilter}
          />
          <SearchSelect
            label={isLmu ? "Class" : isGeneric ? "Tag" : "Car tag"}
            value={classFilter}
            options={classTags}
            formatOption={isLmu ? displayClassTag : undefined}
            onChange={setClassFilter}
          />
        </div>
      )}
      <div
        className={`profiles-workspace ${classicLayout ? "classic" : "gallery"}`}
      >
        <div className="profile-list-pane">
          <header className="profile-list-head">
            <div>
              <span className="eyebrow">Garage</span>
              <strong>
                {visibleProfiles.length === profiles.length
                  ? `${profiles.length} profile${profiles.length === 1 ? "" : "s"}`
                  : `${visibleProfiles.length} of ${profiles.length} profiles`}
              </strong>
            </div>
            {(query || wheelFilter || classFilter) && <span>Filtered</span>}
          </header>
          {loading &&
            Array.from({ length: 6 }, (_, index) => (
              <div className="profile-list-item skeleton" key={index} />
            ))}
          {visibleProfiles.map((profile) => {
            const profileIsLive =
              !legacyMode && routing.active && routing.profileId === profile.id;
            const profileIsPrepared =
              legacyMode && profile.id === activeId && !activeDirty;
            const profileIsChanged =
              legacyMode && profile.id === activeId && activeDirty;
            return (
              <button
                className={`profile-list-item${
                  selectedId === profile.id ? " selected" : ""
                }${profileIsLive || profileIsPrepared ? " active" : ""}`}
                key={profile.id}
                onClick={() => setSelectedId(profile.id)}
              >
                <WheelImage
                  wheelId={profile.wheelId}
                  hasImage={profile.hasWheelImage}
                  alt={`${profile.wheelName ?? profile.name} wheel`}
                  className="profile-list-wheel"
                  revision={wheelImageRevision}
                />
                <span className="profile-list-copy">
                  <span className="profile-list-title">
                    <strong>{profile.name}</strong>
                  </span>
                  <span className="profile-list-wheel-name">
                    {wheelLabel(profile) ?? "No wheel assigned"}
                  </span>
                  <span className="profile-tags compact-tags">
                    {profile.classTags.map((tag) => (
                      <span
                        className={`class-tag class-${classSlug(tag)}`}
                        key={`class-${tag}`}
                      >
                        {isLmu ? displayClassTag(tag) : tag}
                      </span>
                    ))}
                    {!profile.classTags.length && (
                      <span className="generic-tag">Generic</span>
                    )}
                    {profile.customTags.map((tag) => (
                      <span className="custom-tag" key={`custom-${tag}`}>
                        {tag}
                      </span>
                    ))}
                  </span>
                </span>
                <span className="profile-list-trailing">
                  {(profileIsLive || profileIsPrepared || profileIsChanged) && (
                    <em className={profileIsChanged ? "dirty" : ""}>
                      {profileIsChanged
                        ? "Changed"
                        : profileIsLive
                          ? "Live"
                          : "Prepared"}
                    </em>
                  )}
                  {profile.hotkeySlot && <kbd>⌃ ⎇ {profile.hotkeySlot}</kbd>}
                </span>
              </button>
            );
          })}
          {!loading && !visibleProfiles.length && (
            <div className="empty large">
              <Gamepad2 />
              <strong>
                {profiles.length
                  ? "No matching profiles"
                  : "Your garage is empty"}
              </strong>
              <span>
                {profiles.length
                  ? "Clear the search or adjust the filters."
                  : isLmu
                    ? "Drop a preset here, import one, or capture LMU."
                    : "Create a profile, assign a wheel, then map its physical controls."}
              </span>
            </div>
          )}
        </div>
        {selected ? (
          <aside className="profile-detail-pane">
            <div className="profile-detail-top">
              <header className="profile-detail-head">
                <WheelImage
                  wheelId={selected.wheelId}
                  hasImage={selected.hasWheelImage}
                  alt={`${selected.wheelName ?? selected.name} wheel`}
                  className="profile-detail-wheel"
                  revision={wheelImageRevision}
                />
                <div className="profile-detail-identity">
                  <span className="eyebrow">
                    {selectedIsLive
                      ? "Live profile"
                      : selectedIsPrepared
                        ? "Prepared profile"
                        : "Selected profile"}
                  </span>
                  <h3>{selected.name}</h3>
                  <div className="profile-detail-meta">
                    <small>{wheelLabel(selected) ?? "No wheel assigned"}</small>
                    <span className="profile-tags compact-tags">
                      {selected.classTags.map((tag) => (
                        <span
                          className={`class-tag class-${classSlug(tag)}`}
                          key={`detail-class-${tag}`}
                        >
                          {isLmu ? displayClassTag(tag) : tag}
                        </span>
                      ))}
                      {!selected.classTags.length && (
                        <span className="generic-tag">Generic</span>
                      )}
                    </span>
                  </div>
                </div>
                <div className="profile-detail-head-controls">
                  {selectedIsReady ? (
                    <span
                      className="profile-route-state"
                      title={
                        selectedIsLive
                          ? `${routing.identity ?? "vJoy"} · ${routing.selectionReason ?? "Active profile"}`
                          : "LMU will load this profile the next time it starts."
                      }
                    >
                      <CircleCheck /> {selectedIsLive ? "Live" : "Prepared"}
                    </span>
                  ) : (
                    <button
                      type="button"
                      className="primary compact"
                      disabled={busy}
                      onClick={() => onActivate(selected)}
                    >
                      <Play />{" "}
                      {legacyMode
                        ? selected.id === activeId && activeDirty
                          ? "Restore"
                          : "Prepare"
                        : "Use live"}
                    </button>
                  )}
                  <ActionMenu
                    items={[
                      {
                        label: "Edit button mappings",
                        onSelect: () => onDetailTabChange("buttons"),
                      },
                      {
                        label: "Open Legacy LMU file tools",
                        hidden: !isLmu,
                        onSelect: () => onDetailTabChange("lmu-file"),
                      },
                      {
                        label: "Duplicate profile",
                        onSelect: () => onDuplicate(selected),
                      },
                      {
                        label: "Show profiles folder",
                        onSelect: onReveal,
                      },
                      {
                        label: "Update from LMU",
                        hidden:
                          !legacyMode ||
                          !selected.differsFromLive ||
                          (selected.id === activeId && !activeDirty),
                        separatorBefore: true,
                        onSelect: () =>
                          setConfirmation({
                            title: `Update ${selected.name} from LMU?`,
                            description:
                              "This replaces the saved profile with LMU's current bindings. A recovery backup will be created first.",
                            confirmLabel: "Update from LMU",
                            onConfirm: () => {
                              onUpdate(selected);
                              setConfirmation(null);
                            },
                          }),
                      },
                      {
                        label: "Delete profile",
                        danger: true,
                        separatorBefore: !selected.differsFromLive,
                        onSelect: () =>
                          setConfirmation({
                            title: `Delete ${selected.name}?`,
                            description:
                              "This permanently removes the saved profile. LMU's live configuration and the shared wheel library are not changed.",
                            confirmLabel: "Delete profile",
                            danger: true,
                            onConfirm: () => {
                              onDelete(selected);
                              setConfirmation(null);
                            },
                          }),
                      },
                    ]}
                  />
                </div>
              </header>
              <nav className="profile-detail-tabs" aria-label="Profile section">
                <button
                  className={detailTab === "overview" ? "active" : ""}
                  onClick={() => onDetailTabChange("overview")}
                >
                  <IdCard /> Overview
                </button>
                <button
                  className={detailTab === "buttons" ? "active" : ""}
                  onClick={() => onDetailTabChange("buttons")}
                >
                  <Gamepad2 /> Buttons
                </button>
                <button
                  className={detailTab === "clutch" ? "active" : ""}
                  onClick={() => onDetailTabChange("clutch")}
                >
                  <Gauge /> Clutch
                </button>
                <button
                  className={detailTab === "system" ? "active" : ""}
                  onClick={() => onDetailTabChange("system")}
                >
                  <Mic2 /> System actions
                </button>
              </nav>
            </div>
            {detailTab === "overview" && (
              <div className="profile-detail-section">
                <div className="profile-detail-metrics">
                  {isLmu && (
                    <span>
                      <small>File bindings</small>
                      <strong>{selected.bindingCount}</strong>
                    </span>
                  )}
                  <span>
                    <small>Devices</small>
                    <strong>{selected.devices.length}</strong>
                  </span>
                  <span>
                    <small>Shortcut</small>
                    <strong>
                      {selected.hotkeySlot
                        ? `Ctrl Alt ${selected.hotkeySlot}`
                        : "Not assigned"}
                    </strong>
                  </span>
                </div>
                {legacyMode && selected.id === activeId && activeDirty && (
                  <div className="profile-dirty-notice">
                    <span>
                      LMU's live bindings differ from this profile. Update the
                      saved copy from the actions menu, or use this profile
                      again to restore its bindings.
                    </span>
                    <button type="button" onClick={onDismissDirty}>
                      Dismiss
                    </button>
                  </div>
                )}
                <CategoryEditor
                  key={selected.id}
                  profile={selected}
                  wheels={wheels}
                  busy={busy}
                  onSave={onSaveCategories}
                  onCreateWheel={onCreateWheel}
                  onAssignWheel={onAssignWheel}
                  isLmu={isLmu}
                  isGeneric={isGeneric}
                />
                {isLmu && (
                  <div className="profile-devices-head">
                    <div>
                      <span className="eyebrow">Connected hardware</span>
                      <h4>Profile devices</h4>
                    </div>
                    <small>Removing a device also removes its bindings.</small>
                  </div>
                )}
                {isLmu && (
                  <div className="device-list">
                    {selected.devices.map((device) => (
                      <div className="device-row" key={device.key}>
                        <span className="device-thumb">
                          <Gamepad2 />
                        </span>
                        <div>
                          <strong>{device.name}</strong>
                          <small>
                            {device.bindingCount} binding
                            {device.bindingCount === 1 ? "" : "s"} ·{" "}
                            {device.key}
                          </small>
                        </div>
                        <ActionMenu
                          label={`Actions for ${device.name}`}
                          items={[
                            {
                              label: "Delete device",
                              danger: true,
                              onSelect: () =>
                                setConfirmation({
                                  title: `Delete ${device.name}?`,
                                  description: `This removes the device and its ${device.bindingCount} binding${device.bindingCount === 1 ? "" : "s"} from ${selected.name}. A recovery backup will be created.`,
                                  confirmLabel: "Delete device",
                                  danger: true,
                                  onConfirm: () => {
                                    onRemoveDevice(selected, device);
                                    setConfirmation(null);
                                  },
                                }),
                            },
                          ]}
                        />
                      </div>
                    ))}
                    {!selected.devices.length && (
                      <div className="empty">
                        This profile has no registered devices.
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
            {(["buttons", "clutch", "system"] as const).includes(
              detailTab as ProfileInputSection,
            ) && (
              <div className="profile-detail-section profile-inputs-section">
                <ProfileVirtualMappings
                  key={`virtual-${selected.id}`}
                  profile={selected}
                  busy={busy}
                  inputMode={inputMode}
                  onNotice={onNotice}
                  presentation="workspace"
                  workspaceKind={workspaceKind}
                  workspaceSection={detailTab as ProfileInputSection}
                  onOpenVirtualInput={onOpenVirtualInput}
                />
              </div>
            )}
            {detailTab === "lmu-file" && isLmu && (
              <div className="profile-detail-section profile-file-section">
                <ProfileLegacyTools
                  profile={selected}
                  bindings={bindings}
                  document={profileDocument}
                  baseline={profileDocumentBaseline}
                  loading={profileDocumentLoading}
                  busy={busy}
                  onClear={onClearBinding}
                  onAssign={onAssignBinding}
                  onChange={onProfileDocumentChange}
                  onSave={onSaveProfileDocument}
                />
              </div>
            )}
          </aside>
        ) : (
          <div className="profile-detail-pane empty large">
            <Gamepad2 />
            <strong>Select a profile</strong>
          </div>
        )}
      </div>
      <ConfirmDialog
        confirmation={confirmation}
        busy={busy}
        onClose={() => setConfirmation(null)}
      />
      {coverageOpen && (
        <MappingCoverageDialog
          profiles={profiles}
          onClose={() => setCoverageOpen(false)}
        />
      )}
    </section>
  );
}

function CategoryEditor({
  profile,
  wheels,
  busy,
  onSave,
  onCreateWheel,
  onAssignWheel,
  isLmu,
  isGeneric,
}: {
  profile: Profile;
  wheels: Wheel[];
  busy: boolean;
  onSave: Props["onSaveCategories"];
  onCreateWheel: Props["onCreateWheel"];
  onAssignWheel: Props["onAssignWheel"];
  isLmu: boolean;
  isGeneric: boolean;
}) {
  const [creatingWheel, setCreatingWheel] = useState(false);
  const [profileName, setProfileName] = useState(profile.name);
  const [brand, setBrand] = useState("");
  const [wheelName, setWheelName] = useState("");
  const [classes, setClasses] = useState(profile.classTags);
  const [customTags, setCustomTags] = useState(profile.customTags);
  const changed =
    profileName.trim() !== profile.name ||
    JSON.stringify(classes) !== JSON.stringify(profile.classTags) ||
    JSON.stringify(customTags) !== JSON.stringify(profile.customTags);
  return (
    <section className="category-editor">
      <div>
        <span className="eyebrow">Identity</span>
        <h4>Profile details</h4>
        <p>
          {isLmu
            ? "Name this setup, choose its wheel, and mark the classes it suits."
            : "Name this setup, choose its controller, and add tags for quick filtering."}
        </p>
      </div>
      <div className="category-fields">
        <label className="identity-field wheel-library-field">
          <span>Profile name</span>
          <input
            value={profileName}
            maxLength={100}
            onChange={(event) => setProfileName(event.target.value)}
          />
        </label>
        <label className="identity-field wheel-library-field">
          <span>Wheel</span>
          <div>
            <select
              value={profile.wheelId ?? ""}
              disabled={busy}
              onChange={(event) => {
                const wheel =
                  wheels.find((entry) => entry.id === event.target.value) ??
                  null;
                onAssignWheel(profile, wheel);
              }}
            >
              <option value="">No wheel assigned</option>
              {wheels.map((wheel) => (
                <option value={wheel.id} key={wheel.id}>
                  {[wheel.brand, wheel.name].filter(Boolean).join(" ")}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="secondary compact"
              onClick={() => setCreatingWheel((current) => !current)}
            >
              {creatingWheel ? "Cancel" : "New wheel"}
            </button>
          </div>
        </label>
        {creatingWheel && (
          <div className="new-wheel-fields">
            <label className="identity-field">
              <span>Brand</span>
              <input
                value={brand}
                maxLength={60}
                placeholder="Simagic"
                onChange={(event) => setBrand(event.target.value)}
              />
            </label>
            <label className="identity-field">
              <span>Wheel name</span>
              <input
                value={wheelName}
                maxLength={60}
                placeholder="GT Neo"
                onChange={(event) => setWheelName(event.target.value)}
              />
            </label>
            <button
              type="button"
              className="primary compact"
              disabled={busy || !wheelName.trim()}
              onClick={() => onCreateWheel(profile, brand, wheelName)}
            >
              Create and assign
            </button>
          </div>
        )}
        <ProfileTagPicker
          classOptions={isLmu ? DEFAULT_LMU_CLASS_TAGS : []}
          classTags={classes}
          customTags={customTags}
          onChange={(tags) => {
            setClasses(tags.classTags);
            setCustomTags(tags.customTags);
          }}
          classNameFor={(tag) => `class-${classSlug(tag)}`}
          mode={
            isLmu ? "classes-and-custom" : isGeneric ? "custom" : "car-tags"
          }
        />
      </div>
      <button
        className="primary compact"
        disabled={busy || !changed}
        onClick={() => onSave(profile, profileName, classes, customTags)}
      >
        Save profile details
      </button>
    </section>
  );
}

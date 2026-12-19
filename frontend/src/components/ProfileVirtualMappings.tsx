import { invoke } from "@tauri-apps/api/core";
import {
  Crosshair,
  ArrowRight,
  Copy,
  Gamepad2,
  Gauge,
  LoaderCircle,
  Mic2,
  Radio,
  Search,
  SlidersHorizontal,
  Square,
  Timer,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  describePhysicalControl,
  describePhysicalControlIdentity,
  findControlLabel,
} from "../lib/controlLabels";
import type {
  Profile,
  TemporaryRoutingPauseLease,
  VirtualAction,
  VirtualButtonCapture,
  VirtualControlInspection,
  VirtualMappingImport,
  VirtualProfileMapping,
  VirtualProfileReadiness,
  VirtualRoutingStatus,
  WheelVirtualMapping,
  WheelControlLabel,
  Workspace,
} from "../models";
import { ActionMenu } from "./ActionMenu";
import { ConfirmDialog, type Confirmation } from "./ConfirmDialog";
import { LiveInputGrid } from "./LiveInputGrid";
import { ProfileEncoderMappings } from "./ProfileEncoderMappings";
import { ProfileClutchMapping } from "./ProfileClutchMapping";
import { SystemActionMappings } from "./SystemActionMappings";
import { SearchSelect } from "./SearchSelect";
import type { InputMode } from "./InputModeSwitch";

export type ProfileInputSection = "buttons" | "clutch" | "system";

function searchTokens(value: string) {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
}

function describeControl(
  mapping: VirtualProfileMapping,
  labels: WheelControlLabel[],
) {
  return [
    ...mapping.modifiers.map((modifier) =>
      describePhysicalControl(
        labels,
        modifier.deviceId,
        modifier.deviceName,
        modifier.physicalButton,
      ),
    ),
    describePhysicalControl(
      labels,
      mapping.deviceId,
      mapping.deviceName,
      mapping.physicalButton,
    ),
  ].join(" + ");
}

function describeControlIdentity(mapping: VirtualProfileMapping) {
  return [
    ...mapping.modifiers.map((modifier) =>
      describePhysicalControlIdentity(
        modifier.deviceName,
        modifier.physicalButton,
      ),
    ),
    describePhysicalControlIdentity(mapping.deviceName, mapping.physicalButton),
  ].join(" + ");
}

function controlKey(mapping: VirtualProfileMapping) {
  const modifiers = mapping.modifiers
    .map((modifier) => `${modifier.deviceId}:${modifier.physicalButton}`)
    .sort()
    .join("+");
  return `${mapping.deviceId}:${mapping.physicalButton}:${modifiers}`;
}

export function ProfileVirtualMappings({
  profile,
  busy,
  inputMode,
  onNotice,
  editorOpen,
  onEditorOpenChange,
  presentation = "card",
  workspaceKind,
  workspaceSection,
  onOpenVirtualInput,
}: {
  profile: Profile;
  busy: boolean;
  inputMode: InputMode;
  onNotice: (message: string) => void;
  editorOpen?: boolean;
  onEditorOpenChange?: (open: boolean) => void;
  presentation?: "card" | "workspace";
  workspaceKind: Workspace["kind"];
  workspaceSection?: ProfileInputSection;
  onOpenVirtualInput?: () => void;
}) {
  const isLmu = workspaceKind === "le_mans_ultimate";
  const [actions, setActions] = useState<VirtualAction[]>([]);
  const [mappings, setMappings] = useState<VirtualProfileMapping[]>([]);
  const [controlLabels, setControlLabels] = useState<WheelControlLabel[]>([]);
  const [loading, setLoading] = useState(true);
  const [migrating, setMigrating] = useState(false);
  const [learning, setLearning] = useState<string | null>(null);
  const [bindAction, setBindAction] = useState<string | null>(null);
  const [bindAsHold, setBindAsHold] = useState(false);
  const [bindHoldDuration, setBindHoldDuration] = useState(500);
  const [savingMapping, setSavingMapping] = useState(false);
  const [holdEditor, setHoldEditor] = useState<VirtualProfileMapping | null>(
    null,
  );
  const [holdAction, setHoldAction] = useState<string | null>(null);
  const [holdDuration, setHoldDuration] = useState(500);
  const [holdOnly, setHoldOnly] = useState(false);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [testing, setTesting] = useState(false);
  const [inspection, setInspection] = useState<VirtualControlInspection | null>(
    null,
  );
  const [routingBusy, setRoutingBusy] = useState(false);
  const routingPauseCount = useRef(0);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<"all" | "assigned" | "unassigned">(
    "all",
  );
  const [editorTab, setEditorTab] = useState<ProfileInputSection>("buttons");
  const activeSection =
    presentation === "workspace" && workspaceSection
      ? workspaceSection
      : editorTab;
  const [routing, setRouting] = useState<VirtualRoutingStatus>({
    active: false,
    profileId: null,
    profileName: null,
    identity: null,
    routedEventCount: 0,
    lastEvent: null,
    error: null,
    selectionReason: null,
    activeEncoderModes: [],
    clutchOutputPercent: null,
    clutchAxis: null,
    clutchPrimaryInputPercent: null,
    clutchBiteInputPercent: null,
    analogAxisOutputs: [],
  });
  const [error, setError] = useState<string | null>(null);
  const [systemActionCount, setSystemActionCount] = useState(0);
  const [hasClutch, setHasClutch] = useState(false);
  const assignedActions = new Set(
    mappings.flatMap((mapping) => [
      mapping.logicalAction,
      ...(mapping.hold ? [mapping.hold.logicalAction] : []),
    ]),
  );
  const inspectionControl = inspection
    ? [
        ...inspection.modifiers.map((modifier) =>
          describePhysicalControl(
            controlLabels,
            modifier.deviceId,
            modifier.deviceName,
            modifier.physicalButton,
          ),
        ),
        describePhysicalControl(
          controlLabels,
          inspection.deviceId,
          inspection.deviceName,
          inspection.physicalButton,
        ),
      ].join(" + ")
    : null;
  const inspectionControlIdentity = inspection
    ? [
        ...inspection.modifiers.map((modifier) =>
          describePhysicalControlIdentity(
            modifier.deviceName,
            modifier.physicalButton,
          ),
        ),
        describePhysicalControlIdentity(
          inspection.deviceName,
          inspection.physicalButton,
        ),
      ].join(" + ")
    : null;
  const queryTokens = searchTokens(query);
  const visibleActions = actions.filter((action) => {
    const assigned = assignedActions.has(action.action);
    const actionMappings = mappings.filter(
      (mapping) =>
        mapping.logicalAction === action.action ||
        mapping.hold?.logicalAction === action.action,
    );
    const candidateTokens = searchTokens(
      [
        action.action,
        `vjoy b${action.virtualButton}`,
        ...actionMappings.flatMap((mapping) => [
          mapping.deviceName,
          mapping.deviceId,
          `button ${mapping.physicalButton}`,
          `b${mapping.physicalButton}`,
          findControlLabel(
            controlLabels,
            mapping.deviceId,
            mapping.physicalButton,
          ) ?? "",
          mapping.hold?.logicalAction ?? "",
          mapping.hold ? `hold ${mapping.hold.durationMs} ms` : "",
          ...mapping.modifiers.flatMap((modifier) => [
            modifier.deviceName,
            modifier.deviceId,
            `modifier button ${modifier.physicalButton}`,
            `modifier b${modifier.physicalButton}`,
            findControlLabel(
              controlLabels,
              modifier.deviceId,
              modifier.physicalButton,
            ) ?? "",
          ]),
        ]),
      ].join(" "),
    );
    return (
      queryTokens.every((queryToken) =>
        candidateTokens.some((candidate) => candidate.includes(queryToken)),
      ) &&
      (filter === "all" ||
        (filter === "assigned" && assigned) ||
        (filter === "unassigned" && !assigned))
    );
  });

  useEffect(() => {
    let cancelled = false;
    setControlLabels([]);
    if (!profile.wheelId) {
      return;
    }
    void invoke<WheelControlLabel[]>("wheel_control_labels", {
      wheelId: profile.wheelId,
    })
      .then((labels) => {
        if (!cancelled) setControlLabels(labels);
      })
      .catch((reason) => {
        if (!cancelled) setError(String(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [profile.wheelId]);

  const withRoutingPaused = async <T,>(operation: () => Promise<T>) => {
    routingPauseCount.current += 1;
    setRoutingBusy(true);
    setError(null);
    let lease: TemporaryRoutingPauseLease | null = null;
    try {
      lease = await invoke<TemporaryRoutingPauseLease>(
        "begin_temporary_routing_pause",
      );
      setRouting(lease.status);
      return await operation();
    } finally {
      try {
        if (lease) {
          setRouting(
            await invoke<VirtualRoutingStatus>(
              "finish_temporary_routing_pause",
              { leaseId: lease.leaseId },
            ),
          );
        }
      } finally {
        routingPauseCount.current = Math.max(0, routingPauseCount.current - 1);
        setRoutingBusy(routingPauseCount.current > 0);
      }
    }
  };

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setInspection(null);
    setTesting(false);
    setBindAction(null);
    setHoldEditor(null);
    setConfirmation(null);
    void Promise.all([
      invoke<VirtualAction[]>("saved_virtual_layout"),
      invoke<VirtualProfileMapping[]>("virtual_profile_mapping", {
        profileId: profile.id,
      }),
      invoke<VirtualRoutingStatus>("virtual_routing_status"),
    ])
      .then(([nextActions, nextMappings, routing]) => {
        if (cancelled) return;
        setActions(nextActions);
        setMappings(nextMappings);
        setRouting(routing);
      })
      .catch((reason) => {
        if (!cancelled) setError(String(reason));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
      void invoke("cancel_binding_lookup");
    };
  }, [profile.id, profile.classTags.join(",")]);

  useEffect(() => {
    const refresh = () => {
      void invoke<VirtualRoutingStatus>("virtual_routing_status")
        .then(setRouting)
        .catch(() => undefined);
    };
    const timer = window.setInterval(refresh, 500);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (
      !holdEditor &&
      !bindAction &&
      !confirmation &&
      (!editorOpen || presentation === "workspace")
    )
      return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (holdEditor) {
        if (!savingMapping) setHoldEditor(null);
        return;
      }
      if (bindAction) {
        if (!learning) setBindAction(null);
        return;
      }
      if (confirmation) {
        if (!savingMapping) setConfirmation(null);
        return;
      }
      void closeEditor();
    };
    window.addEventListener("keydown", closeOnEscape);
    return () => window.removeEventListener("keydown", closeOnEscape);
  });

  const saveCapturedMapping = async (
    capture: VirtualButtonCapture,
    replaceConflict: boolean,
    alsoTrigger = false,
  ) => {
    setSavingMapping(true);
    setError(null);
    try {
      const next = await withRoutingPaused(() =>
        invoke<VirtualProfileMapping[]>("save_virtual_profile_button", {
          profileId: profile.id,
          proposed: capture.mapping,
          replaceConflict,
          alsoTrigger,
        }),
      );
      setMappings(next);
      setInspection(null);
      setConfirmation(null);
      onNotice(
        `${capture.mapping.logicalAction} mapped to ${describeControl(capture.mapping, controlLabels)}.`,
      );
    } catch (reason) {
      const message = String(reason);
      setError(message);
      onNotice(message);
    } finally {
      setSavingMapping(false);
    }
  };

  const learn = async (
    action: string,
    holdOnly = false,
    holdDurationMs = 500,
  ) => {
    setLearning(action);
    setError(null);
    onNotice(
      holdOnly
        ? `Press the control that should activate ${action} after a hold, or hold a modifier and press another button.`
        : `Press and release one button for ${action}, or hold a modifier and press another button.`,
    );
    try {
      const captured = await withRoutingPaused(() =>
        invoke<VirtualButtonCapture>("capture_virtual_profile_button", {
          profileId: profile.id,
          logicalAction: action,
        }),
      );
      const capture = holdOnly
        ? {
            ...captured,
            mapping: {
              ...captured.mapping,
              hold: {
                logicalAction: action,
                durationMs: holdDurationMs,
                holdOnly: true,
              },
            },
          }
        : captured;
      if (capture.conflictingActions.length) {
        const control = describeControl(capture.mapping, controlLabels);
        const existing = capture.conflictingActions
          .map((item) => `“${item}”`)
          .join(", ");
        setConfirmation(
          capture.holdConflict || holdOnly
            ? {
                title: "Replace this control's mapping?",
                description: holdOnly
                  ? `${control} currently triggers ${existing}. A hold-only control is exclusive, so using it for “${action}” will replace the existing mapping.`
                  : `${control} currently triggers ${existing} and has a hold action. Press-or-hold controls cannot also trigger another press action. Replacing it will remove both its current press and hold behavior.`,
                confirmLabel: "Replace mapping",
                danger: true,
                onConfirm: () => void saveCapturedMapping(capture, true),
              }
            : {
                title: "What should this control trigger?",
                description: `${control} currently triggers ${existing}. It can trigger those actions together with “${action}”, or replace them. This only changes the current profile.`,
                confirmLabel: "Trigger both",
                onConfirm: () => void saveCapturedMapping(capture, false, true),
                alternateLabel: "Replace mapping",
                onAlternate: () => void saveCapturedMapping(capture, true),
              },
        );
        onNotice(
          capture.holdConflict || holdOnly
            ? `${control} already has exclusive press-or-hold behavior. Replace it to use ${action}.`
            : `${control} already triggers ${capture.conflictingActions.join(", ")}. Choose whether to trigger both or replace it.`,
        );
      } else {
        await saveCapturedMapping(capture, false);
      }
      return true;
    } catch (reason) {
      const message = String(reason);
      if (!message.toLowerCase().includes("cancelled")) {
        setError(message);
        onNotice(message);
      }
      return false;
    } finally {
      setLearning(null);
    }
  };

  const openBindDialog = (action: string) => {
    setBindAction(action);
    setBindAsHold(false);
    setBindHoldDuration(500);
    setError(null);
  };

  const startBinding = async () => {
    if (!bindAction) return;
    const completed = await learn(bindAction, bindAsHold, bindHoldDuration);
    if (completed) setBindAction(null);
  };

  const shareMappingWithWheelProfiles = (mapping: VirtualProfileMapping) => {
    if (!profile.wheelId) return;
    const wheelName = profile.wheelName ?? "this wheel";
    const apply = (replaceExistingAction: boolean) => {
      setSavingMapping(true);
      setError(null);
      void withRoutingPaused(() =>
        invoke<WheelVirtualMapping>("save_wheel_virtual_profile_button", {
          profileId: profile.id,
          proposed: mapping,
          replaceConflict: false,
          replaceExistingAction,
        }),
      )
        .then((result) => {
          setMappings(result.mappings);
          setConfirmation(null);
          onNotice(
            replaceExistingAction
              ? `${mapping.logicalAction} now uses only ${describeControl(mapping, controlLabels)} across ${result.profileCount} ${wheelName} profile${result.profileCount === 1 ? "" : "s"}.`
              : `${mapping.logicalAction} now also uses ${describeControl(mapping, controlLabels)} across ${result.profileCount} ${wheelName} profile${result.profileCount === 1 ? "" : "s"}.`,
          );
        })
        .catch((reason) => {
          const message = String(reason);
          setError(message);
          onNotice(message);
        })
        .finally(() => setSavingMapping(false));
    };
    setConfirmation({
      title: `Use this control in all ${wheelName} profiles?`,
      description: `${describeControl(mapping, controlLabels)} can be added as another “${mapping.logicalAction}” control in every ${wheelName} profile, or it can replace every existing “${mapping.logicalAction}” binding for this wheel. Other actions are not changed.`,
      confirmLabel: "Add alongside existing",
      onConfirm: () => apply(false),
      alternateLabel: "Replace old bindings",
      onAlternate: () => apply(true),
    });
  };

  const cancelLearning = async () => {
    await invoke("cancel_binding_lookup");
    setLearning(null);
    setBindAction(null);
    setTesting(false);
    onNotice("Control capture cancelled.");
  };

  const testControl = async () => {
    setTesting(true);
    setInspection(null);
    setError(null);
    setQuery("");
    setFilter("all");
    onNotice(
      "Press and release a control, or hold a modifier and press its control.",
    );
    try {
      const result = await withRoutingPaused(() =>
        invoke<VirtualControlInspection>("inspect_virtual_profile_button", {
          profileId: profile.id,
        }),
      );
      setInspection(result);
      onNotice(
        result.matches.length
          ? `${[
              ...result.modifiers.map((modifier) =>
                describePhysicalControl(
                  controlLabels,
                  modifier.deviceId,
                  modifier.deviceName,
                  modifier.physicalButton,
                ),
              ),
              describePhysicalControl(
                controlLabels,
                result.deviceId,
                result.deviceName,
                result.physicalButton,
              ),
            ].join(
              " + ",
            )} maps to ${result.matches.map((match) => match.logicalAction).join(", ")}.`
          : `${describePhysicalControl(
              controlLabels,
              result.deviceId,
              result.deviceName,
              result.physicalButton,
            )} is not mapped in this profile.`,
      );
    } catch (reason) {
      const message = String(reason);
      if (!message.toLowerCase().includes("cancelled")) {
        setError(message);
        onNotice(message);
      }
    } finally {
      setTesting(false);
    }
  };

  const closeEditor = async () => {
    if (learning || testing) await invoke("cancel_binding_lookup");
    setLearning(null);
    setBindAction(null);
    setTesting(false);
    setHoldEditor(null);
    setConfirmation(null);
    onEditorOpenChange?.(false);
  };

  const remove = async (mapping: VirtualProfileMapping) => {
    try {
      setMappings(
        await withRoutingPaused(() =>
          invoke<VirtualProfileMapping[]>("remove_virtual_profile_button", {
            profileId: profile.id,
            deviceId: mapping.deviceId,
            physicalButton: mapping.physicalButton,
            modifiers: mapping.modifiers,
            logicalAction: mapping.logicalAction,
          }),
        ),
      );
      onNotice("Physical button mapping removed.");
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    }
  };

  const editHold = (mapping: VirtualProfileMapping) => {
    setHoldEditor(mapping);
    setHoldAction(mapping.hold?.logicalAction ?? null);
    setHoldDuration(mapping.hold?.durationMs ?? 500);
    setHoldOnly(mapping.hold?.holdOnly ?? false);
  };

  const saveHold = async (remove = false) => {
    if (!holdEditor) return;
    if (!remove && !holdAction) return;
    setSavingMapping(true);
    setError(null);
    try {
      const next = await withRoutingPaused(() =>
        invoke<VirtualProfileMapping[]>(
          "configure_virtual_profile_button_hold",
          {
            profileId: profile.id,
            proposed: {
              ...holdEditor,
              hold: remove
                ? null
                : {
                    logicalAction: holdOnly
                      ? holdEditor.logicalAction
                      : holdAction,
                    durationMs: holdDuration,
                    holdOnly,
                  },
            },
          },
        ),
      );
      setMappings(next);
      setHoldEditor(null);
      onNotice(
        remove
          ? "Hold action removed."
          : `Holding the control will trigger ${holdOnly ? holdEditor.logicalAction : holdAction} after ${holdDuration} ms.`,
      );
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    } finally {
      setSavingMapping(false);
    }
  };

  const migrate = async () => {
    setMigrating(true);
    setError(null);
    try {
      const report = await withRoutingPaused(() =>
        invoke<VirtualMappingImport>("import_profile_virtual_mapping", {
          profileId: profile.id,
        }),
      );
      setMappings(report.mappings);
      const warnings = [
        report.conflictingControls
          ? `${report.conflictingControls} conflicting control${report.conflictingControls === 1 ? "" : "s"} need manual assignment`
          : "",
        report.skippedUnknownDevice
          ? `${report.skippedUnknownDevice} binding${report.skippedUnknownDevice === 1 ? " has" : "s have"} no usable device ID`
          : "",
      ].filter(Boolean);
      onNotice(
        report.added
          ? `Reused ${report.added} existing LMU button${report.added === 1 ? "" : "s"}.${warnings.length ? ` ${warnings.join("; ")}.` : ""}`
          : warnings.length
            ? `No buttons were added. ${warnings.join("; ")}.`
            : "This profile's matching LMU buttons are already assigned.",
      );
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    } finally {
      setMigrating(false);
    }
  };

  const enableRouting = async () => {
    setRoutingBusy(true);
    setError(null);
    try {
      const next = await invoke<VirtualRoutingStatus>("start_virtual_routing", {
        profileId: profile.id,
      });
      setRouting(next);
      onNotice(`Wheel remapping enabled for ${profile.name}.`);
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    } finally {
      setRoutingBusy(false);
    }
  };

  const startRouting = async () => {
    if (!mappings.length && !systemActionCount && !hasClutch) return;
    setRoutingBusy(true);
    setError(null);
    try {
      const readiness = await invoke<VirtualProfileReadiness>(
        "virtual_profile_readiness",
        { profileId: profile.id },
      );
      if (readiness.warnings.length) {
        setRoutingBusy(false);
        setConfirmation({
          title: `Start ${profile.name} with missing devices?`,
          description: `${readiness.warnings.join(" ")} You can continue, but controls from unavailable devices will not work.`,
          confirmLabel: "Start anyway",
          onConfirm: () => {
            setConfirmation(null);
            void enableRouting();
          },
        });
        return;
      }
      setRoutingBusy(false);
      await enableRouting();
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
      setRoutingBusy(false);
    }
  };

  const stopRouting = async () => {
    setRoutingBusy(true);
    try {
      const next = await invoke<VirtualRoutingStatus>("stop_virtual_routing");
      setRouting(next);
      onNotice("Wheel remapping disabled and all buttons released.");
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    } finally {
      setRoutingBusy(false);
    }
  };

  return (
    <section
      className={
        presentation === "workspace"
          ? "profile-virtual-mappings workspace"
          : "profile-virtual-mappings"
      }
    >
      <header>
        <div>
          <span className="eyebrow">Virtual input</span>
          <h4>Wheel button mappings</h4>
          <p>
            {loading
              ? "Loading this profile's mappings…"
              : `${mappings.length} physical mapping${mappings.length === 1 ? "" : "s"} across ${assignedActions.size} of ${actions.length} named actions.`}
          </p>
        </div>
        <div className="profile-virtual-mapping-actions">
          <span>{mappings.length} assigned</span>
          {presentation === "card" && (
            <button
              type="button"
              className="secondary compact"
              disabled={busy || loading || !actions.length}
              onClick={() => onEditorOpenChange?.(true)}
            >
              <SlidersHorizontal /> Edit button mappings
            </button>
          )}
        </div>
      </header>

      {error && <div className="virtual-error">{error}</div>}
      {!loading && !actions.length && (
        <div className="profile-mapping-empty">
          <Gamepad2 />
          <span>
            <strong>No virtual actions configured</strong>
            <small>
              Create the named virtual controls this profile will map to.
            </small>
          </span>
          {onOpenVirtualInput && (
            <button
              type="button"
              className="secondary compact"
              onClick={onOpenVirtualInput}
            >
              Set up virtual input <ArrowRight />
            </button>
          )}
        </div>
      )}
      {presentation === "card" && (
        <div className="profile-remapping-bar">
          <span>
            <i className={routing.active ? "active" : ""} />
            <span>
              <strong>
                {routing.active
                  ? routing.profileId === profile.id
                    ? "Live remapping is on"
                    : `${routing.profileName ?? "Another profile"} is remapping`
                  : "Live remapping is off"}
              </strong>
              <small>
                {routing.profileId === profile.id && routing.lastEvent
                  ? routing.lastEvent
                  : `${mappings.length} physical mapping${mappings.length === 1 ? "" : "s"}`}
              </small>
            </span>
          </span>
          {routing.active && routing.profileId === profile.id ? (
            <button
              type="button"
              className="secondary compact"
              disabled={routingBusy}
              onClick={() => void stopRouting()}
            >
              <Square /> Disable remapping
            </button>
          ) : (
            <button
              type="button"
              className="primary compact"
              disabled={
                busy ||
                routingBusy ||
                (!mappings.length && !systemActionCount && !hasClutch) ||
                inputMode !== "virtual"
              }
              onClick={() => void startRouting()}
            >
              {routingBusy ? <LoaderCircle className="spin" /> : <Gamepad2 />}
              {inputMode !== "virtual"
                ? "Select Virtual Input above"
                : routing.active
                  ? "Switch to this profile"
                  : "Use this profile live"}
            </button>
          )}
        </div>
      )}
      {routing.profileId === profile.id &&
        !!routing.activeEncoderModes.length && (
          <div className="active-encoder-modes profile-active-encoder-modes">
            {routing.activeEncoderModes.map((mode) => (
              <span key={mode.encoderName}>
                {mode.encoderName} <strong>{mode.modeName}</strong>
              </span>
            ))}
          </div>
        )}

      {(editorOpen || presentation === "workspace") && (
        <div
          className={
            presentation === "workspace"
              ? "profile-mapping-inline"
              : "dialog-backdrop profile-mapping-backdrop"
          }
          role="presentation"
          onPointerDown={(event) => {
            if (presentation === "card" && event.target === event.currentTarget)
              void closeEditor();
          }}
        >
          <section
            className={
              presentation === "workspace"
                ? "profile-mapping-dialog inline"
                : "profile-mapping-dialog"
            }
            role={presentation === "card" ? "dialog" : undefined}
            aria-modal={presentation === "card" ? "true" : undefined}
            aria-labelledby="profile-mapping-title"
            onPointerDown={(event) => event.stopPropagation()}
          >
            <header>
              <div>
                <span className="eyebrow">{profile.name}</span>
                <h2 id="profile-mapping-title">Profile inputs</h2>
                <p>
                  Configure virtual buttons, clutch passthrough, and native
                  system actions without leaving this profile.
                </p>
              </div>
              {presentation === "card" && (
                <button
                  type="button"
                  className="dialog-close"
                  aria-label="Close mapping editor"
                  onClick={() => void closeEditor()}
                >
                  <X />
                </button>
              )}
            </header>

            {routingBusy && (
              <div className="profile-mapping-notice">
                Pivot has temporarily paused live remapping and will restore it
                when this operation finishes.
              </div>
            )}
            {error && <div className="virtual-error">{error}</div>}

            {presentation === "card" && (
              <nav
                className="profile-input-tabs"
                aria-label="Profile input type"
              >
                <button
                  type="button"
                  className={activeSection === "buttons" ? "active" : ""}
                  onClick={() => setEditorTab("buttons")}
                >
                  <Gamepad2 /> Virtual buttons
                </button>
                <button
                  type="button"
                  className={activeSection === "clutch" ? "active" : ""}
                  onClick={() => setEditorTab("clutch")}
                >
                  <Gauge /> Clutch axis
                </button>
                <button
                  type="button"
                  className={activeSection === "system" ? "active" : ""}
                  onClick={() => setEditorTab("system")}
                >
                  <Mic2 /> System actions
                </button>
                <ProfileEncoderMappings
                  profile={profile}
                  busy={busy}
                  withRoutingPaused={withRoutingPaused}
                  onNotice={onNotice}
                  controlLabels={controlLabels}
                />
              </nav>
            )}

            <div
              className="profile-mapping-tab-panel"
              hidden={activeSection !== "clutch"}
            >
              <ProfileClutchMapping
                profileId={profile.id}
                disabled={
                  busy ||
                  routingBusy ||
                  learning !== null ||
                  testing ||
                  savingMapping
                }
                routing={routing}
                onNotice={onNotice}
                onConfiguredChange={setHasClutch}
                onStartLive={() => void startRouting()}
              />
            </div>

            <div
              className="profile-mapping-tab-panel"
              hidden={activeSection !== "system"}
            >
              <SystemActionMappings
                profileId={profile.id}
                disabled={
                  busy ||
                  routingBusy ||
                  learning !== null ||
                  testing ||
                  savingMapping
                }
                withRoutingPaused={withRoutingPaused}
                onNotice={onNotice}
                onCountChange={setSystemActionCount}
                controlLabels={controlLabels}
              />
            </div>

            <div
              className="profile-mapping-button-tab"
              hidden={activeSection !== "buttons"}
            >
              <div className="profile-mapping-toolbar">
                <label className="profile-mapping-search">
                  <Search />
                  <input
                    autoFocus={presentation === "card"}
                    value={query}
                    placeholder="Search actions, buttons, or devices"
                    onChange={(event) => setQuery(event.target.value)}
                  />
                </label>
                <div className="profile-mapping-filters">
                  {(["all", "unassigned", "assigned"] as const).map(
                    (option) => (
                      <button
                        type="button"
                        className={filter === option ? "active" : ""}
                        key={option}
                        onClick={() => setFilter(option)}
                      >
                        {option[0].toUpperCase() + option.slice(1)}
                      </button>
                    ),
                  )}
                </div>
                <button
                  type="button"
                  className="secondary compact"
                  disabled={
                    !testing &&
                    (busy ||
                      routingBusy ||
                      migrating ||
                      learning !== null ||
                      savingMapping)
                  }
                  onClick={() =>
                    void (testing ? cancelLearning() : testControl())
                  }
                >
                  {testing ? <Square /> : <Crosshair />}
                  {testing ? "Cancel test" : "Test a control"}
                </button>
                <ActionMenu
                  label="Mapping tools"
                  items={[
                    {
                      label: "Import controls from LMU bindings…",
                      hidden:
                        !isLmu ||
                        busy ||
                        routingBusy ||
                        migrating ||
                        learning !== null ||
                        testing ||
                        savingMapping,
                      onSelect: () =>
                        setConfirmation({
                          title: "Import controls from this LMU profile?",
                          description:
                            "Pivot will add matching physical button controls from the profile's saved direct input configuration. Existing physical control assignments are kept, but you should review any newly added mappings afterward.",
                          confirmLabel: "Import controls",
                          onConfirm: () => {
                            setConfirmation(null);
                            void migrate();
                          },
                        }),
                    },
                  ]}
                />
                {presentation === "workspace" && (
                  <ProfileEncoderMappings
                    profile={profile}
                    busy={busy}
                    withRoutingPaused={withRoutingPaused}
                    onNotice={onNotice}
                    controlLabels={controlLabels}
                  />
                )}
              </div>

              <div className="profile-mapping-content">
                <div className="profile-mapping-list-pane">
                  {inspection && (
                    <div className="profile-control-inspection">
                      <Crosshair />
                      <span>
                        <strong>{inspectionControl}</strong>
                        {inspectionControl !== inspectionControlIdentity && (
                          <small className="profile-control-inspection-identity">
                            {inspectionControlIdentity}
                          </small>
                        )}
                        <small>
                          {inspection.matches.length
                            ? inspection.matches
                                .map((match) =>
                                  match.systemAction
                                    ? `${match.logicalAction} · System action`
                                    : `${match.logicalAction} · vJoy B${match.virtualButton}${match.activation === "hold" ? " · Hold" : ""}`,
                                )
                                .join(" · ")
                            : "Not mapped in this profile"}
                        </small>
                      </span>
                      <button
                        type="button"
                        aria-label="Clear tested control"
                        onClick={() => setInspection(null)}
                      >
                        <X />
                      </button>
                    </div>
                  )}

                  <div className="profile-mapping-dialog-list">
                    <div
                      className="profile-mapping-list-head"
                      aria-hidden="true"
                    >
                      <span>Action</span>
                      <span>Physical control</span>
                      <span />
                    </div>
                    {visibleActions.map((action) => {
                      const assigned = mappings.filter(
                        (mapping) =>
                          mapping.logicalAction === action.action &&
                          !mapping.hold?.holdOnly,
                      );
                      const heldBy = mappings.filter(
                        (mapping) =>
                          mapping.hold?.logicalAction === action.action,
                      );
                      return (
                        <div
                          className={
                            inspection?.matches.some(
                              (match) => match.logicalAction === action.action,
                            )
                              ? "profile-mapping-row tested"
                              : "profile-mapping-row"
                          }
                          key={action.action}
                        >
                          <span className="profile-mapping-action">
                            <strong>{action.action}</strong>
                            <small>
                              Virtual output B{action.virtualButton}
                            </small>
                          </span>
                          <div className="profile-mapping-sources">
                            {assigned.map((mapping) => (
                              <span
                                key={`${mapping.deviceId}-${mapping.physicalButton}-${mapping.modifiers
                                  .map(
                                    (modifier) =>
                                      `${modifier.deviceId}-${modifier.physicalButton}`,
                                  )
                                  .join("+")}`}
                              >
                                <span className="profile-mapping-source-copy">
                                  <span>
                                    {mapping.modifiers.map((modifier) => (
                                      <span
                                        className="profile-mapping-modifier"
                                        key={`${modifier.deviceId}-${modifier.physicalButton}`}
                                      >
                                        {describePhysicalControl(
                                          controlLabels,
                                          modifier.deviceId,
                                          modifier.deviceName,
                                          modifier.physicalButton,
                                        )}{" "}
                                        +
                                      </span>
                                    ))}
                                    {describePhysicalControl(
                                      controlLabels,
                                      mapping.deviceId,
                                      mapping.deviceName,
                                      mapping.physicalButton,
                                    )}
                                  </span>
                                  {describeControl(mapping, controlLabels) !==
                                    describeControlIdentity(mapping) && (
                                    <small className="profile-mapping-control-identity">
                                      {describeControlIdentity(mapping)}
                                    </small>
                                  )}
                                  {mapping.hold && (
                                    <small className="profile-mapping-hold-summary">
                                      <Timer /> Hold {mapping.hold.durationMs}{" "}
                                      ms → {mapping.hold.logicalAction}
                                    </small>
                                  )}
                                </span>
                                <span className="profile-mapping-source-actions">
                                  <button
                                    type="button"
                                    aria-label={`${mapping.hold ? "Edit" : "Add"} hold action for ${action.action}`}
                                    title={
                                      mappings.some(
                                        (other) =>
                                          other !== mapping &&
                                          controlKey(other) ===
                                            controlKey(mapping),
                                      )
                                        ? "A hold action requires this control to have one press action"
                                        : mapping.hold
                                          ? "Edit hold action"
                                          : "Add a hold action"
                                    }
                                    disabled={
                                      routingBusy ||
                                      savingMapping ||
                                      mappings.some(
                                        (other) =>
                                          other !== mapping &&
                                          controlKey(other) ===
                                            controlKey(mapping),
                                      )
                                    }
                                    onClick={() => editHold(mapping)}
                                  >
                                    <Timer />
                                  </button>
                                  {profile.wheelId && (
                                    <button
                                      type="button"
                                      aria-label={`Use this ${action.action} binding in all ${profile.wheelName ?? "wheel"} profiles`}
                                      title={`Use this binding in all ${profile.wheelName ?? "wheel"} profiles`}
                                      disabled={routingBusy || savingMapping}
                                      onClick={() =>
                                        shareMappingWithWheelProfiles(mapping)
                                      }
                                    >
                                      <Copy />
                                    </button>
                                  )}
                                  <button
                                    type="button"
                                    aria-label={`Remove ${action.action} mapping`}
                                    title="Remove this binding"
                                    disabled={routingBusy}
                                    onClick={() => void remove(mapping)}
                                  >
                                    <Trash2 />
                                  </button>
                                </span>
                              </span>
                            ))}
                            {heldBy.map((mapping) => (
                              <span
                                className="profile-mapping-held-source"
                                key={`hold-${mapping.deviceId}-${mapping.physicalButton}-${mapping.modifiers
                                  .map(
                                    (modifier) =>
                                      `${modifier.deviceId}-${modifier.physicalButton}`,
                                  )
                                  .join("+")}-${mapping.logicalAction}`}
                              >
                                <span className="profile-mapping-source-copy">
                                  <span>
                                    {describeControl(mapping, controlLabels)}
                                  </span>
                                  {describeControl(mapping, controlLabels) !==
                                    describeControlIdentity(mapping) && (
                                    <small className="profile-mapping-control-identity">
                                      {describeControlIdentity(mapping)}
                                    </small>
                                  )}
                                  <small className="profile-mapping-hold-summary">
                                    <Timer /> Hold {mapping.hold?.durationMs} ms
                                    from {mapping.logicalAction}
                                  </small>
                                </span>
                                <span className="profile-mapping-source-actions">
                                  <button
                                    type="button"
                                    aria-label={`Edit hold action for ${mapping.logicalAction}`}
                                    title="Edit hold action"
                                    disabled={routingBusy || savingMapping}
                                    onClick={() => editHold(mapping)}
                                  >
                                    <Timer />
                                  </button>
                                  {mapping.hold?.holdOnly && (
                                    <button
                                      type="button"
                                      aria-label={`Remove hold-only ${mapping.logicalAction} mapping`}
                                      title="Remove this binding"
                                      disabled={routingBusy}
                                      onClick={() => void remove(mapping)}
                                    >
                                      <Trash2 />
                                    </button>
                                  )}
                                </span>
                              </span>
                            ))}
                          </div>
                          <div className="profile-mapping-assign-actions">
                            <button
                              type="button"
                              className={
                                assigned.length || heldBy.length
                                  ? "secondary compact"
                                  : "primary compact"
                              }
                              disabled={
                                busy ||
                                routingBusy ||
                                learning !== null ||
                                migrating ||
                                testing ||
                                savingMapping
                              }
                              onClick={() => openBindDialog(action.action)}
                            >
                              {learning === action.action ? (
                                <>
                                  <Radio className="spin" /> Press control…
                                </>
                              ) : (
                                "Bind"
                              )}
                            </button>
                          </div>
                        </div>
                      );
                    })}
                    {!visibleActions.length && (
                      <div className="profile-mapping-no-results">
                        No actions match this search and filter.
                      </div>
                    )}
                  </div>

                  {presentation === "card" && (
                    <footer>
                      <span>
                        {visibleActions.length} of {actions.length} actions ·{" "}
                        {mappings.length} physical mappings
                      </span>
                      {learning || testing ? (
                        <button
                          type="button"
                          className="secondary"
                          onClick={() => void cancelLearning()}
                        >
                          <Square />
                          {testing ? "Cancel test" : "Cancel control capture"}
                        </button>
                      ) : (
                        <button
                          type="button"
                          className="primary"
                          disabled={savingMapping}
                          onClick={() => void closeEditor()}
                        >
                          Done
                        </button>
                      )}
                    </footer>
                  )}
                </div>
                <LiveInputGrid
                  wheelId={profile.wheelId}
                  labels={controlLabels}
                  onLabelsChange={setControlLabels}
                />
              </div>
            </div>
          </section>
        </div>
      )}
      {bindAction && (
        <div
          className="dialog-backdrop button-hold-backdrop"
          role="presentation"
          onPointerDown={(event) => {
            if (event.target === event.currentTarget && !learning)
              setBindAction(null);
          }}
        >
          <section
            className="button-hold-dialog button-bind-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="button-bind-title"
            aria-describedby="button-bind-description"
          >
            <header>
              <span>
                <Radio />
                <span>
                  <small>New binding</small>
                  <h3 id="button-bind-title">Bind a control</h3>
                </span>
              </span>
              <button
                type="button"
                className="ghost icon"
                aria-label="Close binding dialog"
                disabled={learning !== null}
                onClick={() => setBindAction(null)}
              >
                <X />
              </button>
            </header>
            <div className="button-bind-target">
              <small>Action</small>
              <strong>{bindAction}</strong>
            </div>
            <p id="button-bind-description">
              Press activates immediately by default. Turn on hold activation
              when this action should ignore quick taps.
            </p>
            <label className="button-bind-hold-toggle">
              <span>
                <strong>Activate on hold</strong>
                <small>
                  Quick taps do nothing; the action starts after the threshold.
                </small>
              </span>
              <input
                type="checkbox"
                checked={bindAsHold}
                disabled={learning !== null}
                onChange={(event) => setBindAsHold(event.target.checked)}
              />
            </label>
            {bindAsHold && (
              <label className="button-hold-duration">
                <span>Hold threshold</span>
                <div>
                  <input
                    type="range"
                    min={250}
                    max={3000}
                    step={50}
                    value={bindHoldDuration}
                    disabled={learning !== null}
                    onChange={(event) =>
                      setBindHoldDuration(Number(event.target.value))
                    }
                  />
                  <input
                    type="number"
                    min={250}
                    max={3000}
                    step={50}
                    value={bindHoldDuration}
                    disabled={learning !== null}
                    onChange={(event) =>
                      setBindHoldDuration(
                        Math.max(
                          250,
                          Math.min(3000, Number(event.target.value)),
                        ),
                      )
                    }
                  />
                  <span>ms</span>
                </div>
                <small>500 ms is a dependable starting point.</small>
              </label>
            )}
            <footer>
              <span />
              <button
                type="button"
                className="secondary"
                onClick={() =>
                  void (learning ? cancelLearning() : setBindAction(null))
                }
              >
                {learning ? "Cancel capture" : "Cancel"}
              </button>
              <button
                type="button"
                className="primary"
                disabled={learning !== null}
                onClick={() => void startBinding()}
              >
                {learning ? (
                  <>
                    <Radio className="spin" /> Listening…
                  </>
                ) : (
                  <>
                    <Radio /> Listen for control
                  </>
                )}
              </button>
            </footer>
          </section>
        </div>
      )}
      {holdEditor && (
        <div
          className="dialog-backdrop button-hold-backdrop"
          role="presentation"
          onPointerDown={(event) => {
            if (event.target === event.currentTarget && !savingMapping)
              setHoldEditor(null);
          }}
        >
          <section
            className="button-hold-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="button-hold-title"
          >
            <header>
              <span>
                <Timer />
                <span>
                  <small>Advanced control</small>
                  <h3 id="button-hold-title">
                    {holdOnly ? "Hold to activate" : "Press or hold"}
                  </h3>
                </span>
              </span>
              <button
                type="button"
                className="ghost icon"
                aria-label="Close hold action editor"
                disabled={savingMapping}
                onClick={() => setHoldEditor(null)}
              >
                <X />
              </button>
            </header>
            <p>
              {holdOnly ? (
                <>
                  A quick tap does nothing. After the threshold, Pivot holds{" "}
                  <strong>{holdEditor.logicalAction}</strong> until you release
                  the physical control.
                </>
              ) : (
                <>
                  A quick press triggers{" "}
                  <strong>{holdEditor.logicalAction}</strong>. Holding past the
                  threshold triggers only the action below.
                </>
              )}
            </p>
            <div
              className="button-hold-mode"
              role="group"
              aria-label="Hold behavior"
            >
              <button
                type="button"
                className={!holdOnly ? "active" : ""}
                onClick={() => {
                  setHoldOnly(false);
                  if (holdAction === holdEditor.logicalAction)
                    setHoldAction(null);
                }}
              >
                Press or hold
              </button>
              <button
                type="button"
                className={holdOnly ? "active" : ""}
                onClick={() => {
                  setHoldOnly(true);
                  setHoldAction(holdEditor.logicalAction);
                }}
              >
                Hold only
              </button>
            </div>
            <div className="button-hold-fields">
              {!holdOnly && (
                <SearchSelect
                  label="Hold action"
                  value={holdAction}
                  options={actions
                    .map((action) => action.action)
                    .filter((action) => action !== holdEditor.logicalAction)}
                  allLabel="Choose an action"
                  onChange={setHoldAction}
                />
              )}
              <label className="button-hold-duration">
                <span>Hold threshold</span>
                <div>
                  <input
                    type="range"
                    min={250}
                    max={3000}
                    step={50}
                    value={holdDuration}
                    onChange={(event) =>
                      setHoldDuration(Number(event.target.value))
                    }
                  />
                  <input
                    type="number"
                    min={250}
                    max={3000}
                    step={50}
                    value={holdDuration}
                    onChange={(event) =>
                      setHoldDuration(
                        Math.max(
                          250,
                          Math.min(3000, Number(event.target.value)),
                        ),
                      )
                    }
                  />
                  <span>ms</span>
                </div>
                <small>
                  500 ms is a good starting point for actions you do not want to
                  trigger accidentally.
                </small>
              </label>
            </div>
            <footer>
              {holdEditor.hold && (
                <button
                  type="button"
                  className="danger ghost"
                  disabled={savingMapping}
                  onClick={() => void saveHold(true)}
                >
                  <Trash2 /> Remove hold action
                </button>
              )}
              <span />
              <button
                type="button"
                className="secondary"
                disabled={savingMapping}
                onClick={() => setHoldEditor(null)}
              >
                Cancel
              </button>
              <button
                type="button"
                className="primary"
                disabled={savingMapping || (!holdOnly && !holdAction)}
                onClick={() => void saveHold()}
              >
                <Timer /> Save hold action
              </button>
            </footer>
          </section>
        </div>
      )}
      <ConfirmDialog
        confirmation={confirmation}
        busy={savingMapping || migrating}
        onClose={() => setConfirmation(null)}
      />
    </section>
  );
}

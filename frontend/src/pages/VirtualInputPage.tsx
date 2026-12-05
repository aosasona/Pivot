import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  AlertTriangle,
  Check,
  Download,
  Gamepad2,
  ListChecks,
  LoaderCircle,
  Pencil,
  Radio,
  RefreshCw,
  Send,
  Settings2,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { useConfirmDialog } from "../hooks/useConfirmDialog";
import { displayClassTag } from "../lib/classTags";
import type {
  Profile,
  VirtualAction,
  VirtualBindingDevice,
  VirtualButtonPulse,
  VirtualRoutingStatus,
  VirtualSetupEvent,
  VirtualSetupStatus,
  Workspace,
  StartupHealth,
} from "../models";
import type { InputMode } from "../components/InputModeSwitch";

const RECOMMENDED_VJOY_BUTTON_COUNT = 128;
const MANUAL_TEST_DELAY_MS = 5_000;

type VirtualPageSection = "status" | "setup" | "actions" | "layout";

function splitManualAction(value: string) {
  const separator = value.includes(" — ") ? " — " : " - ";
  const index = value.indexOf(separator);
  return index > 0
    ? {
        app: value.slice(0, index).trim(),
        action: value.slice(index + separator.length).trim(),
      }
    : { app: "", action: value };
}

function manualActionLabel(app: string, action: string) {
  return app.trim() ? `${app.trim()} — ${action.trim()}` : action.trim();
}

export function VirtualInputPage({
  busy,
  inputMode,
  profiles,
  onNotice,
  onOpenProfiles,
  workspaceKind,
}: {
  busy: boolean;
  inputMode: InputMode;
  profiles: Profile[];
  onNotice: (message: string) => void;
  onOpenProfiles: () => void;
  workspaceKind: Workspace["kind"];
}) {
  const isLmu = workspaceKind === "le_mans_ultimate";
  const setupTarget =
    workspaceKind === "assetto_corsa" ? "Assetto Corsa" : "the target app";
  const [devices, setDevices] = useState<VirtualBindingDevice[]>([]);
  const [selectedKey, setSelectedKey] = useState("");
  const [actions, setActions] = useState<VirtualAction[]>([]);
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [setup, setSetup] = useState<VirtualSetupStatus | null>(null);
  const [setupBusy, setSetupBusy] = useState(false);
  const [setupError, setSetupError] = useState<string | null>(null);
  const [vjoyHealth, setVjoyHealth] = useState<StartupHealth | null>(null);
  const [vjoyChecking, setVjoyChecking] = useState(false);
  const [lastPulse, setLastPulse] = useState<VirtualButtonPulse | null>(null);
  const [setupActionName, setSetupActionName] = useState("");
  const [setupActionArmed, setSetupActionArmed] = useState(false);
  const [manualActions, setManualActions] = useState<VirtualAction[]>([]);
  const [manualActionApp, setManualActionApp] = useState("");
  const [manualActionName, setManualActionName] = useState("");
  const [editingManualAction, setEditingManualAction] = useState<{
    original: string;
    app: string;
    action: string;
  } | null>(null);
  const [manualBusy, setManualBusy] = useState<string | null>(null);
  const [manualTest, setManualTest] = useState<{
    action: string;
    remaining: number;
  } | null>(null);
  const [manualError, setManualError] = useState<string | null>(null);
  const [routingBusy, setRoutingBusy] = useState(false);
  const confirmation = useConfirmDialog();
  const [activeSection, setActiveSection] =
    useState<VirtualPageSection>("status");
  const [selectedClass, setSelectedClass] = useState("");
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
  const availableClasses = Array.from(
    new Set(profiles.flatMap((profile) => profile.classTags)),
  ).sort();
  const availableClassesKey = availableClasses.join("\u0000");
  const knownManualApps = Array.from(
    new Set(
      manualActions
        .map((entry) => splitManualAction(entry.action).app)
        .filter(Boolean),
    ),
  ).sort();

  const openVjoyDownload = async () => {
    try {
      await invoke("open_vjoy_download_page");
    } catch (reason) {
      onNotice(String(reason));
    }
  };

  const checkVjoySetup = async () => {
    setVjoyChecking(true);
    try {
      setVjoyHealth(await invoke<StartupHealth>("vjoy_setup_health"));
    } catch (reason) {
      setVjoyHealth({
        level: "error",
        title: "The vJoy check failed",
        message: String(reason),
        buttonCount: null,
      });
    } finally {
      setVjoyChecking(false);
    }
  };

  useEffect(() => {
    if (!availableClasses.length) {
      setSelectedClass("");
    } else if (!availableClasses.includes(selectedClass)) {
      setSelectedClass(availableClasses[0]);
    }
  }, [availableClassesKey, selectedClass]);

  useEffect(() => {
    if (!isLmu && activeSection === "layout") setActiveSection("status");
  }, [activeSection, isLmu]);

  useEffect(() => {
    const refresh = () => {
      void invoke<VirtualRoutingStatus>("virtual_routing_status")
        .then(setRouting)
        .catch(() => undefined);
    };
    refresh();
    const timer = window.setInterval(refresh, 500);
    return () => window.clearInterval(timer);
  }, []);

  const recordPulse = useCallback(
    (pulse: VirtualButtonPulse, announce = true) => {
      setLastPulse(pulse);
      setSetup((current) =>
        current
          ? {
              ...current,
              usedButtonCount: current.usedButtonCount + 1,
              nextVirtualButton: pulse.nextVirtualButton,
            }
          : current,
      );
      setSetupError(null);
      if (announce) {
        onNotice(
          `Sent vJoy B${pulse.virtualButton} to ${isLmu ? "LMU" : setupTarget}.`,
        );
      }
    },
    [isLmu, onNotice, setupTarget],
  );

  const refreshManualActions = useCallback(() => {
    void invoke<VirtualAction[]>("manual_virtual_actions")
      .then(setManualActions)
      .catch((reason) => setManualError(String(reason)));
  }, []);

  const preview = useCallback(async (deviceKey: string) => {
    if (!deviceKey) {
      setActions([]);
      return;
    }
    setLoading(true);
    setError(null);
    setSaved(false);
    try {
      setActions(
        await invoke<VirtualAction[]>("preview_virtual_layout", { deviceKey }),
      );
    } catch (reason) {
      setActions([]);
      setError(String(reason));
    } finally {
      setLoading(false);
    }
  }, []);

  const scan = useCallback(
    async (autoSave = false): Promise<"saved" | "review" | "failed"> => {
      setLoading(true);
      setError(null);
      setSaved(false);
      try {
        const next = await invoke<VirtualBindingDevice[]>(
          "virtual_binding_devices",
        );
        setDevices(next);
        const candidates = next.filter(
          (device) => device.likelyVirtual && device.buttonBindingCount > 0,
        );
        const preferred =
          (autoSave && candidates.length === 1
            ? candidates[0].key
            : next.find((device) => device.likelyVirtual)?.key) ??
          next[0]?.key ??
          "";
        setSelectedKey(preferred);
        if (autoSave && candidates.length !== 1) {
          setActions([]);
          const reason = candidates.length
            ? "LMU contains more than one vJoy device with bindings. Select the current 128-button device below and save it once."
            : "No named vJoy button bindings were found after the rescan.";
          setError(reason);
          onNotice(reason);
          return "review";
        }
        if (preferred) {
          const previewed = await invoke<VirtualAction[]>(
            "preview_virtual_layout",
            {
              deviceKey: preferred,
            },
          );
          setActions(previewed);
        } else {
          setActions([]);
        }
        if (!autoSave) return "review";

        const deviceKey = candidates[0].key;
        const imported = await invoke<VirtualAction[]>(
          "import_virtual_layout",
          {
            deviceKey,
          },
        );
        setSelectedKey(deviceKey);
        setActions(imported);
        setSaved(true);
        onNotice(
          `${imported.length} named LMU actions rescanned and saved automatically.`,
        );
        return "saved";
      } catch (reason) {
        setDevices([]);
        setActions([]);
        setSelectedKey("");
        setError(String(reason));
        if (autoSave) onNotice(String(reason));
        return "failed";
      } finally {
        setLoading(false);
      }
    },
    [onNotice],
  );

  useEffect(() => {
    if (isLmu) void scan(false);
    else setLoading(false);
  }, [scan, isLmu]);

  useEffect(() => {
    refreshManualActions();
    return () => {
      void invoke("cancel_manual_virtual_action_test");
    };
  }, [refreshManualActions, workspaceKind]);

  useEffect(() => {
    const result = listen<VirtualSetupEvent>(
      "virtual-setup-result",
      (event) => {
        if (event.payload.pulse) {
          recordPulse(event.payload.pulse);
          if (event.payload.action) {
            setSetupActionName("");
            setSetupActionArmed(false);
            refreshManualActions();
            onNotice(
              `${event.payload.action} saved as vJoy B${event.payload.pulse.virtualButton}.`,
            );
          }
        } else if (event.payload.error) {
          setSetupError(event.payload.error);
          onNotice(event.payload.error);
        }
      },
    );
    return () => {
      void result.then((unlisten) => unlisten());
      void invoke("stop_virtual_binding_setup");
    };
  }, [onNotice, recordPulse, refreshManualActions]);

  useEffect(() => {
    setSetup(null);
    setSetupActionName("");
    setSetupActionArmed(false);
    setLastPulse(null);
    setSetupError(null);
  }, [workspaceKind]);

  const startSetup = async () => {
    setSetupBusy(true);
    setSetupError(null);
    setLastPulse(null);
    try {
      const status = await invoke<VirtualSetupStatus>(
        "start_virtual_binding_setup",
      );
      setSetup(status);
      setSetupActionArmed(false);
      if (status.buttonCount < RECOMMENDED_VJOY_BUTTON_COUNT) {
        onNotice(
          `vJoy device 1 exposes only ${status.buttonCount} buttons. Configure it for ${RECOMMENDED_VJOY_BUTTON_COUNT} before assigning actions.`,
        );
      } else {
        onNotice("Binding setup ready. Ctrl+Alt+V sends the next vJoy button.");
      }
    } catch (reason) {
      setSetupError(String(reason));
      onNotice(String(reason));
    } finally {
      setSetupBusy(false);
    }
  };

  const stopSetup = async (rescan: boolean) => {
    setSetupBusy(true);
    try {
      await invoke("stop_virtual_binding_setup");
      setSetup(null);
      setSetupActionArmed(false);
      if (rescan) {
        await scan(true);
      } else {
        onNotice("Binding setup stopped.");
      }
    } catch (reason) {
      setSetupError(String(reason));
      onNotice(String(reason));
    } finally {
      setSetupBusy(false);
    }
  };

  const armSetupAction = async () => {
    const action = setupActionName.trim();
    if (!action) {
      setSetupError("Enter the Assetto Corsa action name first.");
      return false;
    }
    setSetupBusy(true);
    setSetupError(null);
    try {
      await invoke("arm_virtual_binding_action", { action });
      setSetupActionArmed(true);
      onNotice(
        `${action} armed. Make Assetto Corsa listen for the binding, then press Ctrl+Alt+V.`,
      );
      return true;
    } catch (reason) {
      setSetupError(String(reason));
      onNotice(String(reason));
      return false;
    } finally {
      setSetupBusy(false);
    }
  };

  const sendNextButton = async () => {
    setSetupBusy(true);
    setSetupError(null);
    try {
      if (!isLmu && !setupActionArmed) {
        const action = setupActionName.trim();
        if (!action)
          throw new Error("Enter the Assetto Corsa action name first.");
        await invoke("arm_virtual_binding_action", { action });
        setSetupActionArmed(true);
      }
      recordPulse(await invoke<VirtualButtonPulse>("send_next_virtual_button"));
      if (!isLmu) {
        const action = setupActionName.trim();
        setSetupActionName("");
        setSetupActionArmed(false);
        refreshManualActions();
        onNotice(
          `${action} saved on the last vJoy button. Confirm Assetto Corsa accepted it, then name the next action.`,
        );
      }
    } catch (reason) {
      const message = reason instanceof Error ? reason.message : String(reason);
      setSetupError(message);
      onNotice(message);
    } finally {
      setSetupBusy(false);
    }
  };

  const importLayout = async () => {
    if (!selectedKey || !actions.length) return;
    setImporting(true);
    setError(null);
    try {
      const imported = await invoke<VirtualAction[]>("import_virtual_layout", {
        deviceKey: selectedKey,
      });
      setActions(imported);
      setSaved(true);
      onNotice(
        `${imported.length} named LMU actions saved for profile mapping.`,
      );
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    } finally {
      setImporting(false);
    }
  };

  const createManualAction = async () => {
    const action = manualActionLabel(manualActionApp, manualActionName);
    if (!action) return;
    setManualBusy("create");
    setManualError(null);
    try {
      const created = await invoke<VirtualAction>(
        "create_manual_virtual_action",
        { action },
      );
      setManualActions((current) => [...current, created]);
      setManualActionName("");
      onNotice(`Saved ${created.action} as vJoy B${created.virtualButton}.`);
    } catch (reason) {
      setManualError(String(reason));
      onNotice(String(reason));
    } finally {
      setManualBusy(null);
    }
  };

  const renameManualAction = async () => {
    if (!editingManualAction) return;
    const replacement = manualActionLabel(
      editingManualAction.app,
      editingManualAction.action,
    );
    if (!replacement) return;
    setManualBusy(editingManualAction.original);
    setManualError(null);
    try {
      setManualActions(
        await invoke<VirtualAction[]>("rename_manual_virtual_action", {
          action: editingManualAction.original,
          replacement,
        }),
      );
      onNotice(`Renamed ${editingManualAction.original} to ${replacement}.`);
      setEditingManualAction(null);
    } catch (reason) {
      setManualError(String(reason));
      onNotice(String(reason));
    } finally {
      setManualBusy(null);
    }
  };

  const testManualAction = async (action: VirtualAction, delayMs: number) => {
    setManualBusy(action.action);
    if (delayMs) {
      setManualTest({
        action: action.action,
        remaining: delayMs / 1_000,
      });
    }
    setManualError(null);
    const countdown = delayMs
      ? window.setInterval(() => {
          setManualTest((current) =>
            current?.action === action.action
              ? { ...current, remaining: Math.max(1, current.remaining - 1) }
              : current,
          );
        }, 1_000)
      : null;
    if (delayMs) {
      onNotice(
        `${action.action} will send vJoy B${action.virtualButton} in 5 seconds. Switch to Discord and open Edit Keybind now.`,
      );
    }
    try {
      await invoke<VirtualButtonPulse>("test_manual_virtual_action", {
        action: action.action,
        delayMs,
      });
      onNotice(`Sent ${action.action} on vJoy B${action.virtualButton}.`);
    } catch (reason) {
      const message = String(reason);
      if (!message.toLowerCase().includes("cancelled")) {
        setManualError(message);
        onNotice(message);
      }
    } finally {
      if (countdown !== null) window.clearInterval(countdown);
      setManualTest((current) =>
        current?.action === action.action ? null : current,
      );
      setManualBusy(null);
    }
  };

  const cancelManualTest = async (action: VirtualAction) => {
    await invoke("cancel_manual_virtual_action_test");
    setManualTest(null);
    onNotice(`Cancelled the delayed test for ${action.action}.`);
  };

  const removeManualAction = async (action: VirtualAction) => {
    if (
      !(await confirmation.requestConfirmation({
        title: `Remove ${action.action}?`,
        description:
          "This action will disappear from the workspace's virtual layout. Profiles still using it must be updated first.",
        confirmLabel: "Remove action",
        danger: true,
      }))
    ) {
      return;
    }
    setManualBusy(action.action);
    setManualError(null);
    try {
      setManualActions(
        await invoke<VirtualAction[]>("remove_manual_virtual_action", {
          action: action.action,
        }),
      );
      onNotice(
        `${action.action} removed from this workspace's virtual layout.`,
      );
    } catch (reason) {
      setManualError(String(reason));
      onNotice(String(reason));
    } finally {
      setManualBusy(null);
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

  const startDefaultRouting = async () => {
    if (!selectedClass) return;
    setRoutingBusy(true);
    setError(null);
    try {
      const next = await invoke<VirtualRoutingStatus>(
        "start_default_virtual_routing",
        { classTag: selectedClass },
      );
      setRouting(next);
      onNotice(
        `${next.profileName} selected as the ${displayClassTag(selectedClass)} default.`,
      );
    } catch (reason) {
      setError(String(reason));
      onNotice(String(reason));
    } finally {
      setRoutingBusy(false);
    }
  };

  return (
    <section className="virtual-input-page">
      <header className="virtual-mode-banner">
        <Gamepad2 />
        <div>
          <span className="eyebrow">Virtual controller</span>
          <h1>{isLmu ? "Routing hub" : `Routing hub for ${setupTarget}`}</h1>
          <p>
            One stable vJoy device, with profile-specific physical controls.
          </p>
          {!!routing.activeEncoderModes.length && (
            <div className="active-encoder-modes">
              {routing.activeEncoderModes.map((mode) => (
                <span key={mode.encoderName}>
                  {mode.encoderName} <strong>{mode.modeName}</strong>
                </span>
              ))}
            </div>
          )}
        </div>
        <div className="virtual-mode-guard">
          <AlertTriangle />
          <span>Steering, pedals, and FFB always remain direct.</span>
        </div>
      </header>

      <div className="virtual-status-strip">
        <span className={routing.active ? "ready" : ""}>
          <i />
          <small>Live routing</small>
          <strong>{routing.active ? routing.profileName : "Stopped"}</strong>
        </span>
        <span className={setup ? "active" : ""}>
          <i />
          <small>Binding setup</small>
          <strong>
            {setup ? `Next B${setup.nextVirtualButton ?? "—"}` : "Idle"}
          </strong>
        </span>
        <span className={vjoyHealth?.level === "ready" ? "ready" : ""}>
          <i />
          <small>vJoy device 1</small>
          <strong>
            {vjoyHealth?.buttonCount
              ? `${vjoyHealth.buttonCount} buttons`
              : "Not checked"}
          </strong>
        </span>
        <span>
          <i />
          <small>External actions</small>
          <strong>{manualActions.length} saved</strong>
        </span>
      </div>

      <nav className="virtual-section-tabs" aria-label="Virtual Input sections">
        <button
          type="button"
          className={activeSection === "status" ? "active" : ""}
          onClick={() => setActiveSection("status")}
        >
          <Activity /> Status
        </button>
        <button
          type="button"
          className={activeSection === "setup" ? "active" : ""}
          onClick={() => setActiveSection("setup")}
        >
          <Settings2 /> Setup
        </button>
        <button
          type="button"
          className={activeSection === "actions" ? "active" : ""}
          onClick={() => setActiveSection("actions")}
        >
          <Send /> External actions
        </button>
        {isLmu && (
          <button
            type="button"
            className={activeSection === "layout" ? "active" : ""}
            onClick={() => setActiveSection("layout")}
          >
            <ListChecks /> LMU layout
          </button>
        )}
      </nav>

      {activeSection === "setup" && (
        <>
          <details className="virtual-driver-details panel">
            <summary>
              <span>
                <strong>Install and configure vJoy</strong>
                <small>
                  Required once for Virtual Input · device 1 · 128 buttons
                </small>
              </span>
              <span>Open guide</span>
            </summary>
            <div className="vjoy-install-guide">
              <div className="vjoy-install-copy">
                <span className="eyebrow">External driver</span>
                <h2>Prepare the stable virtual controller</h2>
                <p>
                  Pivot uses vJoy but never installs or reconfigures its driver
                  silently. Complete these steps once before teaching a game its
                  virtual controls.
                </p>
              </div>
              <ol className="vjoy-install-steps">
                <li>
                  <b>1</b>
                  <span>
                    <strong>Download and install vJoy</strong>
                    <small>
                      Use the signed BrunnerInnovation release and approve its
                      Windows installer prompts.
                    </small>
                  </span>
                </li>
                <li>
                  <b>2</b>
                  <span>
                    <strong>Open Configure vJoy</strong>
                    <small>
                      Select device 1, enable it, and set Buttons to 128. Enable
                      an axis only if you plan to relay a clutch through Pivot.
                    </small>
                  </span>
                </li>
                <li>
                  <b>3</b>
                  <span>
                    <strong>Restart if asked, then verify</strong>
                    <small>
                      Keep the descriptor stable after binding games; changing
                      the button count later can make Windows enumerate a new
                      device.
                    </small>
                  </span>
                </li>
              </ol>
              <div className="vjoy-install-actions">
                <button
                  type="button"
                  className="secondary"
                  onClick={() => void openVjoyDownload()}
                >
                  <Download /> Open vJoy releases
                </button>
                <button
                  type="button"
                  className="primary"
                  disabled={vjoyChecking}
                  onClick={() => void checkVjoySetup()}
                >
                  {vjoyChecking ? (
                    <LoaderCircle className="spin" />
                  ) : (
                    <RefreshCw />
                  )}
                  Check device 1
                </button>
              </div>
              {vjoyHealth && (
                <div className={`vjoy-install-result ${vjoyHealth.level}`}>
                  {vjoyHealth.level === "ready" ? <Check /> : <AlertTriangle />}
                  <span>
                    <strong>{vjoyHealth.title}</strong>
                    <small>{vjoyHealth.message}</small>
                  </span>
                </div>
              )}
            </div>
          </details>

          <section className="virtual-setup-details panel">
            <section className="virtual-wizard">
              <header className="virtual-wizard-header">
                <div>
                  <span className="eyebrow">One-time setup</span>
                  <h2>
                    Teach {isLmu ? "LMU" : setupTarget} the virtual buttons
                  </h2>
                  <p>
                    Pivot advances through unused buttons and never edits the
                    game&apos;s files.
                  </p>
                </div>
                <span className={setup ? "active" : ""}>
                  <i /> {setup ? "Setup active" : "Setup stopped"}
                </span>
              </header>

              <div className="virtual-wizard-steps">
                <div>
                  <b>1</b>
                  <span>
                    <strong>
                      {isLmu ? "Listen in LMU" : "Name and arm the action"}
                    </strong>
                    <small>
                      {isLmu
                        ? "Choose the action you want to bind."
                        : `Use the same name you see in ${setupTarget}.`}
                    </small>
                  </span>
                </div>
                <div>
                  <b>2</b>
                  <span>
                    <strong>
                      {isLmu
                        ? "Send the next button"
                        : `Listen in ${setupTarget}`}
                    </strong>
                    <small>
                      {isLmu ? (
                        <>
                          Press <kbd>Ctrl Alt V</kbd> or use Send below.
                        </>
                      ) : (
                        `Open ${setupTarget}'s binding control and make it wait for input.`
                      )}
                    </small>
                  </span>
                </div>
                <div>
                  <b>3</b>
                  <span>
                    <strong>
                      {isLmu ? "Save and rescan" : "Send and repeat"}
                    </strong>
                    <small>
                      {isLmu ? (
                        "Pivot names only bindings LMU actually saved."
                      ) : (
                        <>
                          Press <kbd>Ctrl Alt V</kbd>, confirm the target
                          accepted it, then name the next action.
                        </>
                      )}
                    </small>
                  </span>
                </div>
              </div>

              <div className="virtual-wizard-console">
                {setupError && (
                  <div className="virtual-error">{setupError}</div>
                )}
                {setup ? (
                  <>
                    {setup.buttonCount < RECOMMENDED_VJOY_BUTTON_COUNT && (
                      <div className="virtual-capacity-warning">
                        <AlertTriangle />
                        <span>
                          <strong>
                            Device 1 has only {setup.buttonCount} virtual
                            buttons
                          </strong>
                          <small>
                            Close {isLmu ? "LMU" : setupTarget} and Pivot, open
                            Configure vJoy, set Buttons to
                            {` ${RECOMMENDED_VJOY_BUTTON_COUNT}`}, apply the
                            change, then reopen both apps. Windows may
                            re-enumerate the controller after its capacity
                            changes, so existing game assignments may need to be
                            registered again once.
                          </small>
                        </span>
                      </div>
                    )}
                    {!isLmu && (
                      <div className="virtual-manual-create virtual-setup-action">
                        <label>
                          <span>
                            {workspaceKind === "assetto_corsa"
                              ? "Assetto Corsa action name"
                              : "Action name"}
                          </span>
                          <input
                            type="text"
                            maxLength={120}
                            value={setupActionName}
                            placeholder="Pit limiter"
                            disabled={setupBusy || setupActionArmed}
                            onChange={(event) => {
                              setSetupActionName(event.target.value);
                              setSetupActionArmed(false);
                            }}
                            onKeyDown={(event) => {
                              if (event.key === "Enter") void armSetupAction();
                            }}
                          />
                        </label>
                        <button
                          type="button"
                          className={setupActionArmed ? "secondary" : "primary"}
                          disabled={
                            busy ||
                            setupBusy ||
                            setupActionArmed ||
                            !setupActionName.trim()
                          }
                          onClick={() => void armSetupAction()}
                        >
                          {setupActionArmed ? <Check /> : <Radio />}
                          {setupActionArmed ? "Armed" : "Arm hotkey"}
                        </button>
                      </div>
                    )}
                    <div className="virtual-wizard-status">
                      <Radio />
                      <span>
                        <strong>{setup.identity}</strong>
                        <small>
                          {setup.usedButtonCount} of {setup.buttonCount} buttons
                          reserved or already bound
                        </small>
                      </span>
                    </div>
                    <div className="virtual-next-button">
                      <span>Next output</span>
                      <strong>
                        {setup.nextVirtualButton
                          ? `B${setup.nextVirtualButton}`
                          : "None available"}
                      </strong>
                      {lastPulse && (
                        <small>Last sent: B{lastPulse.virtualButton}</small>
                      )}
                    </div>
                    <div className="virtual-wizard-actions">
                      <button
                        type="button"
                        className="primary"
                        disabled={
                          busy ||
                          setupBusy ||
                          setup.nextVirtualButton === null ||
                          (!isLmu && !setupActionName.trim())
                        }
                        onClick={() => void sendNextButton()}
                      >
                        {setupBusy ? (
                          <LoaderCircle className="spin" />
                        ) : (
                          <Send />
                        )}
                        {isLmu ? "Send next button" : "Send and save"}
                      </button>
                      <button
                        type="button"
                        className="secondary"
                        disabled={busy || setupBusy}
                        onClick={() => void stopSetup(isLmu)}
                      >
                        <Check /> {isLmu ? "Finish & rescan" : "Finish setup"}
                      </button>
                      <button
                        type="button"
                        className="ghost"
                        disabled={busy || setupBusy}
                        onClick={() => void stopSetup(false)}
                      >
                        <Square /> Stop
                      </button>
                    </div>
                  </>
                ) : (
                  <>
                    <div className="virtual-wizard-status idle">
                      <Gamepad2 />
                      <span>
                        <strong>Ready to check vJoy device 1</strong>
                        <small>
                          The global shortcut is enabled only while setup is
                          active.
                        </small>
                      </span>
                    </div>
                    <button
                      type="button"
                      className="primary virtual-start-button"
                      disabled={busy || setupBusy || routing.active}
                      onClick={() => void startSetup()}
                    >
                      {setupBusy && <LoaderCircle className="spin" />}
                      Start binding setup
                    </button>
                  </>
                )}
              </div>
            </section>
          </section>
        </>
      )}

      {activeSection === "status" && (
        <section className="virtual-router panel">
          {error && (
            <div className="virtual-error virtual-router-error">{error}</div>
          )}
          <div className="virtual-router-copy">
            <span className="eyebrow">Live wheel remapping</span>
            <h2>
              {routing.active
                ? routing.profileName
                : "Choose a profile from your garage"}
            </h2>
            <p>
              {routing.active
                ? `${routing.selectionReason ?? "Selected manually"}. Its assigned buttons are being sent through vJoy.`
                : inputMode === "virtual"
                  ? "Select and configure a profile in Profiles, then start it from the same detail pane."
                  : "Select Virtual Input in the global input-method switch before starting live remapping."}
            </p>
          </div>
          <div className="virtual-router-health">
            <i className={routing.active ? "active" : ""} />
            <span>
              <strong>
                {routing.active ? "Remapping on" : "Remapping off"}
              </strong>
              <small>
                {routing.selectionReason ??
                  routing.lastEvent ??
                  "No profile is currently being routed"}
              </small>
            </span>
          </div>
          {routing.active ? (
            <button
              type="button"
              className="secondary"
              disabled={routingBusy}
              onClick={() => void stopRouting()}
            >
              <Square /> Disable remapping
            </button>
          ) : (
            <button
              type="button"
              className="primary"
              disabled={setup !== null}
              onClick={onOpenProfiles}
            >
              <Gamepad2 /> Open profiles
            </button>
          )}
          {isLmu && (
            <div className="virtual-default-switcher">
              <span>
                <strong>Switch by car class</strong>
                <small>
                  Uses the single class default configured on Profiles.
                </small>
              </span>
              <label>
                <span>Class</span>
                <select
                  value={selectedClass}
                  onChange={(event) => setSelectedClass(event.target.value)}
                >
                  {availableClasses.map((classTag) => (
                    <option value={classTag} key={classTag}>
                      {displayClassTag(classTag)}
                    </option>
                  ))}
                </select>
              </label>
              <button
                type="button"
                className="primary"
                disabled={
                  busy ||
                  routingBusy ||
                  setup !== null ||
                  !selectedClass ||
                  inputMode !== "virtual"
                }
                onClick={() => void startDefaultRouting()}
              >
                {routingBusy ? (
                  <LoaderCircle className="spin" />
                ) : (
                  <RefreshCw />
                )}
                {routing.active ? "Switch profile" : "Use class default"}
              </button>
            </div>
          )}
        </section>
      )}

      {activeSection === "actions" && (
        <section className="virtual-manual-actions panel">
          <div className="section-heading">
            <div>
              <span className="eyebrow">External app actions</span>
              <h2>Name and send a virtual button</h2>
              <p>
                {isLmu
                  ? "Use the same profile mappings and modifiers for RaceLab, overlay tools, or any application that accepts vJoy buttons."
                  : "Create an action for Assetto Corsa or another app, then send its vJoy button while that app is listening."}
              </p>
            </div>
            <strong>{manualActions.length}</strong>
          </div>

          <div className="virtual-manual-flow">
            <div>
              <b>1</b>
              <span>
                <strong>Name and save the action</strong>
                <small>For example, RaceLab — Recenter VR.</small>
              </span>
            </div>
            <div>
              <b>2</b>
              <span>
                <strong>Test it with a delay</strong>
                <small>Start the test, then make the other app listen.</small>
              </span>
            </div>
            <div>
              <b>3</b>
              <span>
                <strong>Map it in Profiles</strong>
                <small>
                  Choose any button or modifier combination per profile.
                </small>
              </span>
            </div>
          </div>

          <div className="virtual-manual-create">
            <label>
              <span>Application</span>
              <input
                type="text"
                list="manual-action-apps"
                maxLength={60}
                value={manualActionApp}
                placeholder="FFBHub"
                disabled={manualBusy !== null}
                onChange={(event) => setManualActionApp(event.target.value)}
              />
              <datalist id="manual-action-apps">
                {knownManualApps.map((app) => (
                  <option value={app} key={app} />
                ))}
              </datalist>
            </label>
            <label>
              <span>Action</span>
              <input
                type="text"
                maxLength={120}
                value={manualActionName}
                placeholder="Toggle overlay"
                disabled={manualBusy !== null}
                onChange={(event) => setManualActionName(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void createManualAction();
                }}
              />
            </label>
            <button
              type="button"
              className="primary"
              disabled={
                busy ||
                manualBusy !== null ||
                setup !== null ||
                routing.active ||
                !manualActionName.trim()
              }
              onClick={() => void createManualAction()}
            >
              {manualBusy === "create" ? (
                <LoaderCircle className="spin" />
              ) : (
                <Send />
              )}
              Send &amp; save action
            </button>
          </div>

          {routing.active && (
            <div className="virtual-manual-note">
              Disable live remapping before sending or testing a virtual button.
            </div>
          )}
          {manualError && <div className="virtual-error">{manualError}</div>}

          <div className="virtual-manual-list">
            {manualActions.map((action) => (
              <div key={action.action}>
                {editingManualAction?.original === action.action ? (
                  <div className="virtual-manual-rename">
                    <input
                      value={editingManualAction.app}
                      list="manual-action-apps"
                      aria-label="Application name"
                      placeholder="Application"
                      onChange={(event) =>
                        setEditingManualAction((current) =>
                          current
                            ? { ...current, app: event.target.value }
                            : null,
                        )
                      }
                    />
                    <input
                      value={editingManualAction.action}
                      aria-label="Action name"
                      placeholder="Action"
                      onChange={(event) =>
                        setEditingManualAction((current) =>
                          current
                            ? { ...current, action: event.target.value }
                            : null,
                        )
                      }
                    />
                  </div>
                ) : (
                  <span>
                    {splitManualAction(action.action).app && (
                      <em>{splitManualAction(action.action).app}</em>
                    )}
                    <strong>{splitManualAction(action.action).action}</strong>
                    <small>Available to profiles in this workspace</small>
                  </span>
                )}
                <code>B{action.virtualButton}</code>
                <div className="virtual-manual-test-actions">
                  {editingManualAction?.original === action.action ? (
                    <>
                      <button
                        type="button"
                        className="primary"
                        disabled={
                          manualBusy !== null ||
                          !editingManualAction.action.trim()
                        }
                        onClick={() => void renameManualAction()}
                      >
                        <Check /> Save
                      </button>
                      <button
                        type="button"
                        className="secondary icon-button"
                        aria-label="Cancel rename"
                        disabled={manualBusy !== null}
                        onClick={() => setEditingManualAction(null)}
                      >
                        <X />
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="secondary"
                      disabled={manualBusy !== null}
                      onClick={() =>
                        setEditingManualAction({
                          original: action.action,
                          ...splitManualAction(action.action),
                        })
                      }
                    >
                      <Pencil /> Rename
                    </button>
                  )}
                  <button
                    type="button"
                    className="secondary"
                    disabled={
                      manualBusy !== null ||
                      setup !== null ||
                      routing.active ||
                      editingManualAction?.original === action.action
                    }
                    onClick={() => void testManualAction(action, 0)}
                  >
                    {manualBusy === action.action && !manualTest ? (
                      <LoaderCircle className="spin" />
                    ) : (
                      <Send />
                    )}
                    Send now
                  </button>
                  <button
                    type="button"
                    className="secondary"
                    disabled={
                      (manualBusy !== null &&
                        manualTest?.action !== action.action) ||
                      setup !== null ||
                      routing.active ||
                      editingManualAction?.original === action.action
                    }
                    onClick={() =>
                      void (manualTest?.action === action.action
                        ? cancelManualTest(action)
                        : testManualAction(action, MANUAL_TEST_DELAY_MS))
                    }
                  >
                    {manualTest?.action === action.action ? (
                      <Square />
                    ) : (
                      <Send />
                    )}
                    {manualTest?.action === action.action
                      ? `Cancel · ${manualTest.remaining}s`
                      : "In 5s"}
                  </button>
                </div>
                <button
                  type="button"
                  className="icon-button virtual-manual-remove"
                  aria-label={`Remove ${action.action}`}
                  disabled={manualBusy !== null}
                  onClick={() => void removeManualAction(action)}
                >
                  <Trash2 />
                </button>
              </div>
            ))}
            {!manualActions.length && (
              <p>
                No external-app actions yet. The next unused vJoy button will be
                selected automatically.
              </p>
            )}
          </div>
        </section>
      )}

      {activeSection === "layout" && isLmu && (
        <section className="virtual-layout-details">
          <div className="virtual-setup-grid">
            <section className="virtual-device-panel panel">
              <div className="section-heading">
                <div>
                  <span className="eyebrow">LMU devices</span>
                  <h3>Select the virtual controller</h3>
                </div>
                <button
                  type="button"
                  className="icon-button"
                  aria-label="Rescan LMU bindings"
                  disabled={loading || busy}
                  onClick={() => void scan(true)}
                >
                  <RefreshCw className={loading ? "spin" : ""} />
                </button>
              </div>
              <div className="virtual-device-list">
                {devices.map((device) => (
                  <button
                    type="button"
                    className={device.key === selectedKey ? "active" : ""}
                    key={device.key}
                    onClick={() => {
                      setSelectedKey(device.key);
                      void preview(device.key);
                    }}
                  >
                    <Gamepad2 />
                    <span>
                      <strong>{device.name}</strong>
                      <small>
                        {device.buttonBindingCount} virtual button bindings
                      </small>
                    </span>
                    {device.likelyVirtual && <em>Likely vJoy</em>}
                  </button>
                ))}
                {!loading && !devices.length && (
                  <p className="virtual-empty">
                    No devices were found in LMU&apos;s saved direct input.json.
                  </p>
                )}
              </div>
            </section>

            <section className="virtual-actions-panel panel">
              <div className="section-heading">
                <div>
                  <span className="eyebrow">Shared layout</span>
                  <h3>Actions LMU will receive</h3>
                </div>
                <strong>{actions.length}</strong>
              </div>
              {error && <div className="virtual-error">{error}</div>}
              {loading ? (
                <div className="virtual-loading">
                  <LoaderCircle className="spin" /> Reading LMU bindings…
                </div>
              ) : (
                <div className="virtual-action-list">
                  {actions.map((action) => (
                    <div key={`${action.virtualButton}-${action.action}`}>
                      <span>{action.action}</span>
                      <code>B{action.virtualButton}</code>
                    </div>
                  ))}
                  {!actions.length && !error && (
                    <p className="virtual-empty">
                      Bind some buttons from this device in LMU, let LMU save
                      the file, then rescan.
                    </p>
                  )}
                </div>
              )}
              <div className="virtual-import-bar">
                <span>
                  {saved ? (
                    <>
                      <Check /> Layout saved
                    </>
                  ) : (
                    "Rescans save automatically when the vJoy device is unambiguous."
                  )}
                </span>
                <button
                  type="button"
                  className="primary"
                  disabled={
                    busy ||
                    loading ||
                    importing ||
                    routing.active ||
                    !actions.length
                  }
                  onClick={() => void importLayout()}
                >
                  {importing && <LoaderCircle className="spin" />}
                  Save selected layout
                </button>
              </div>
            </section>
          </div>
        </section>
      )}
      <ConfirmDialog
        confirmation={confirmation.confirmation}
        busy={busy || manualBusy !== null}
        onClose={confirmation.closeConfirmation}
      />
    </section>
  );
}

import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  AlertCircle,
  Archive,
  Check,
  Copy,
  Download,
  FileJson,
  FolderOpen,
  Gamepad2,
  LayoutGrid,
  LoaderCircle,
  Minus,
  Plus,
  PlusCircle,
  RefreshCw,
  Rocket,
  Settings2,
  Trash2,
  Type,
  Upload,
  Workflow,
  Wrench,
} from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import type {
  CompanionApp,
  CompanionLaunchPreset,
  DiagnosticStatus,
  Profile,
  Workspace,
} from "../models";
import type { AppUpdateState } from "../hooks/useAppUpdater";
import { ConfirmDialog, type Confirmation } from "../components/ConfirmDialog";
import { InputModeSwitch, type InputMode } from "../components/InputModeSwitch";

const MIN_SCALE = 0.85;
const MAX_SCALE = 1.4;
const STEP = 0.05;

const formatBytes = (bytes: number) =>
  bytes < 1024
    ? `${bytes} B`
    : bytes < 1024 * 1024
      ? `${(bytes / 1024).toFixed(1)} KB`
      : `${(bytes / (1024 * 1024)).toFixed(1)} MB`;

type Props = {
  fontScale: number;
  classicProfileLayout: boolean;
  busy: boolean;
  profiles: Profile[];
  configPath: string;
  settingsPath: string;
  assettoCorsaPath: string;
  companionApps: CompanionApp[];
  launchPresets: CompanionLaunchPreset[];
  launchMode: "desktop" | "vr";
  autoStartVirtualProfile: boolean;
  startOnBoot: boolean;
  startMinimized: boolean;
  crashRestartAttempts: number;
  inputMode: InputMode;
  workspaceKind: Workspace["kind"];
  appUpdate: AppUpdateState;
  onSaveFontScale: (scale: number) => void;
  onSetClassicProfileLayout: (enabled: boolean) => void;
  onSetVirtualAutoStart: (enabled: boolean) => void;
  onSetStartupPreferences: (
    startOnBoot: boolean,
    startMinimized: boolean,
    crashRestartAttempts: number,
  ) => void;
  onInputModeChange: (mode: InputMode) => void;
  onSaveAssettoCorsaPath: (path: string) => void;
  onSaveSettings: (
    configPath: string,
    settingsPath: string,
    apps: CompanionApp[],
    launchMode: "desktop" | "vr",
  ) => Promise<void>;
  onSaveLaunchPresets: (presets: CompanionLaunchPreset[]) => Promise<void>;
  onSetHotkey: (profile: Profile, slot: number | null) => void;
  onCheckForUpdates: () => void;
  onRequestUpdateInstall: () => void;
  onCreateLaunchOption: (
    configPath: string,
    settingsPath: string,
    apps: CompanionApp[],
    launchMode: "desktop" | "vr",
  ) => Promise<string | null>;
  onBrowse: (
    kind:
      | "bindings"
      | "settings"
      | "executable"
      | "assetto_corsa_folder"
      | "pivot_export"
      | "pivot_import",
    initialPath?: string,
  ) => Promise<string | null>;
};

type CompanionAppIssue = {
  index: number;
  message: string;
};

type SettingsSection =
  | "general"
  | "launch"
  | "data"
  | "diagnostics"
  | "compatibility";

export function SettingsPage(props: Props) {
  const {
    fontScale,
    classicProfileLayout,
    busy,
    profiles,
    configPath,
    settingsPath,
    assettoCorsaPath,
    companionApps,
    launchPresets,
    launchMode,
    autoStartVirtualProfile,
    startOnBoot,
    startMinimized,
    crashRestartAttempts,
    inputMode,
    workspaceKind,
    appUpdate,
    onSaveFontScale,
    onSetClassicProfileLayout,
    onSetVirtualAutoStart,
    onSetStartupPreferences,
    onInputModeChange,
    onSaveAssettoCorsaPath,
    onSaveSettings,
    onSaveLaunchPresets,
    onSetHotkey,
    onCheckForUpdates,
    onRequestUpdateInstall,
    onCreateLaunchOption,
    onBrowse,
  } = props;
  const isLmu = workspaceKind === "le_mans_ultimate";
  const isAssettoCorsa = workspaceKind === "assetto_corsa";
  const hasGameSettings = isLmu || isAssettoCorsa;
  const [draftScale, setDraftScale] = useState(fontScale);
  const [bindings, setBindings] = useState(configPath);
  const [gameSettings, setGameSettings] = useState(settingsPath);
  const [assettoRoot, setAssettoRoot] = useState(assettoCorsaPath);
  const [apps, setApps] = useState(companionApps);
  const [presets, setPresets] = useState(launchPresets);
  const [mode, setMode] = useState(launchMode);
  const [vrRuntime, setVrRuntime] = useState<"openxr" | "steamvr">(() =>
    launchMode === "vr" &&
    companionApps.some(
      (app) =>
        app.name.trim().toLowerCase() === "steamvr" &&
        app.enabled &&
        (app.launchModes ?? ["vr"]).includes("vr"),
    )
      ? "steamvr"
      : "openxr",
  );
  const [saveState, setSaveState] = useState<
    "saved" | "pending" | "saving" | "error"
  >("saved");
  const [launchIssues, setLaunchIssues] = useState<Record<number, string[]>>(
    {},
  );
  const [launchCopyState, setLaunchCopyState] = useState<
    "idle" | "copying" | "copied" | "error"
  >("idle");
  const [diagnostics, setDiagnostics] = useState<DiagnosticStatus | null>(null);
  const [diagnosticsBusy, setDiagnosticsBusy] = useState(false);
  const [diagnosticsMessage, setDiagnosticsMessage] = useState<string | null>(
    null,
  );
  const [exportBusy, setExportBusy] = useState(false);
  const [importBusy, setImportBusy] = useState(false);
  const [exportMessage, setExportMessage] = useState<string | null>(null);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [activeSection, setActiveSection] =
    useState<SettingsSection>("general");
  const suspendAutosave = useRef(false);
  const saveRevision = useRef(0);
  const saveSettings = useRef(onSaveSettings);
  const saveQueue = useRef<Promise<void>>(Promise.resolve());
  const latestDraft = useRef({ bindings, gameSettings, apps, mode });
  const pendingSave = useRef(false);
  const dirty =
    bindings.trim() !== configPath ||
    gameSettings.trim() !== settingsPath ||
    JSON.stringify(apps) !== JSON.stringify(companionApps) ||
    mode !== launchMode;
  const steamVrIndex = apps.findIndex(
    (app) => app.name.trim().toLowerCase() === "steamvr",
  );
  const steamVrApp = steamVrIndex >= 0 ? apps[steamVrIndex] : null;
  const steamVrConfigured = Boolean(steamVrApp?.path.trim());

  useEffect(() => setDraftScale(fontScale), [fontScale]);
  useEffect(() => setAssettoRoot(assettoCorsaPath), [assettoCorsaPath]);
  useEffect(() => {
    if (
      (activeSection === "launch" && !hasGameSettings) ||
      (activeSection === "compatibility" && !isLmu)
    ) {
      setActiveSection("general");
    }
  }, [activeSection, hasGameSettings, isLmu]);
  useEffect(() => {
    saveSettings.current = onSaveSettings;
  }, [onSaveSettings]);
  useEffect(() => {
    latestDraft.current = { bindings, gameSettings, apps, mode };
  }, [bindings, gameSettings, apps, mode]);
  useEffect(() => {
    if (!dirty) {
      pendingSave.current = false;
      setSaveState("saved");
      return;
    }

    const revision = ++saveRevision.current;
    pendingSave.current = true;
    setSaveState("pending");
    const timeout = window.setTimeout(() => {
      if (suspendAutosave.current) return;
      setSaveState("saving");
      const request = saveQueue.current
        .catch(() => undefined)
        .then(() => saveSettings.current(bindings, gameSettings, apps, mode));
      saveQueue.current = request;
      void request
        .then(() => {
          if (revision === saveRevision.current) {
            pendingSave.current = false;
            setSaveState("saved");
          }
        })
        .catch(() => {
          if (revision === saveRevision.current) setSaveState("error");
        });
    }, 500);

    return () => window.clearTimeout(timeout);
  }, [bindings, gameSettings, apps, mode, dirty]);
  useEffect(
    () => () => {
      const draft = latestDraft.current;
      if (pendingSave.current) {
        saveQueue.current = saveQueue.current
          .catch(() => undefined)
          .then(() =>
            saveSettings.current(
              draft.bindings,
              draft.gameSettings,
              draft.apps,
              draft.mode,
            ),
          );
      }
    },
    [],
  );

  const loadDiagnostics = async () => {
    try {
      setDiagnostics(await invoke<DiagnosticStatus>("diagnostic_status"));
    } catch (error) {
      setDiagnosticsMessage(String(error));
    }
  };
  useEffect(() => {
    void loadDiagnostics();
    const timer = window.setInterval(() => void loadDiagnostics(), 3000);
    return () => window.clearInterval(timer);
  }, []);

  const openLogs = async () => {
    setDiagnosticsBusy(true);
    setDiagnosticsMessage(null);
    try {
      await invoke("reveal_logs");
    } catch (error) {
      setDiagnosticsMessage(String(error));
    } finally {
      setDiagnosticsBusy(false);
    }
  };
  const exportDiagnostics = async () => {
    setDiagnosticsBusy(true);
    setDiagnosticsMessage(null);
    try {
      const path = await invoke<string>("export_diagnostic_report");
      setDiagnosticsMessage(`Diagnostic report saved to ${path}`);
      await invoke("reveal_logs");
      await loadDiagnostics();
    } catch (error) {
      setDiagnosticsMessage(String(error));
    } finally {
      setDiagnosticsBusy(false);
    }
  };
  const exportPortableSettings = async () => {
    setExportBusy(true);
    setExportMessage(null);
    try {
      await saveQueue.current.catch(() => undefined);
      if (dirty || pendingSave.current) {
        await saveSettings.current(bindings, gameSettings, apps, mode);
        pendingSave.current = false;
        setSaveState("saved");
      }
      const destination = await onBrowse("pivot_export");
      if (!destination) return;
      const path = await invoke<string>("export_portable_settings", {
        destination,
      });
      setExportMessage(`Portable settings saved to ${path}`);
    } catch (error) {
      setExportMessage(String(error));
    } finally {
      setExportBusy(false);
    }
  };
  const importPortableSettings = async (source: string) => {
    setImportBusy(true);
    setExportMessage(null);
    setConfirmation(null);
    suspendAutosave.current = true;
    saveRevision.current += 1;
    pendingSave.current = false;
    try {
      await saveQueue.current.catch(() => undefined);
      const recoveryPath = await invoke<string>("import_portable_settings", {
        source,
      });
      window.sessionStorage.setItem(
        "pivot-import-notice",
        `Settings imported. Previous settings were preserved at ${recoveryPath}`,
      );
      window.location.reload();
    } catch (error) {
      suspendAutosave.current = false;
      setExportMessage(String(error));
      setImportBusy(false);
    }
  };
  const choosePortableImport = async () => {
    setExportMessage(null);
    try {
      await saveQueue.current.catch(() => undefined);
      if (dirty || pendingSave.current) {
        await saveSettings.current(bindings, gameSettings, apps, mode);
        pendingSave.current = false;
        setSaveState("saved");
      }
      const source = await onBrowse("pivot_import");
      if (!source) return;
      setConfirmation({
        title: "Replace Pivot settings from this backup?",
        description:
          "This replaces the current profiles, mappings, shared wheels, images, and app settings. Pivot will first preserve the current installation as a recovery ZIP. Live remapping must be disabled.",
        confirmLabel: "Import and replace",
        danger: true,
        onConfirm: () => void importPortableSettings(source),
      });
    } catch (error) {
      setExportMessage(String(error));
    }
  };
  const updateLogRetention = async (days: number) => {
    setDiagnosticsBusy(true);
    setDiagnosticsMessage(null);
    try {
      await invoke("set_log_retention_days", { retentionDays: days });
      await loadDiagnostics();
      setDiagnosticsMessage(
        `Daily logs will be kept for ${days} day${days === 1 ? "" : "s"}.`,
      );
    } catch (error) {
      setDiagnosticsMessage(String(error));
    } finally {
      setDiagnosticsBusy(false);
    }
  };

  const previewScale = (scale: number) => {
    const normalized = Math.min(MAX_SCALE, Math.max(MIN_SCALE, scale));
    setDraftScale(normalized);
    document.documentElement.style.setProperty(
      "--font-scale",
      normalized.toString(),
    );
  };
  const updateApp = (index: number, update: Partial<CompanionApp>) => {
    setApps((current) =>
      current.map((app, i) => (i === index ? { ...app, ...update } : app)),
    );
    setLaunchIssues((current) => {
      if (!(index in current)) return current;
      const next = { ...current };
      delete next[index];
      return next;
    });
    setLaunchCopyState("idle");
  };
  const savePresets = (next: CompanionLaunchPreset[]) => {
    setPresets(next);
    void onSaveLaunchPresets(next).catch(() => undefined);
  };
  const updatePresetDraft = (
    index: number,
    update: Partial<CompanionLaunchPreset>,
  ) =>
    setPresets((current) =>
      current.map((preset, currentIndex) =>
        currentIndex === index ? { ...preset, ...update } : preset,
      ),
    );
  const updatePreset = (
    index: number,
    update: Partial<CompanionLaunchPreset>,
  ) =>
    savePresets(
      presets.map((preset, currentIndex) =>
        currentIndex === index ? { ...preset, ...update } : preset,
      ),
    );
  const toggleAppLaunchMode = (index: number, targetMode: "desktop" | "vr") => {
    setApps((current) =>
      current.map((app, currentIndex) => {
        if (currentIndex !== index) return app;
        const currentModes = app.launchModes ?? ["desktop", "vr"];
        const launchModes = currentModes.includes(targetMode)
          ? currentModes.filter((entry) => entry !== targetMode)
          : [...currentModes, targetMode];
        return { ...app, launchModes };
      }),
    );
    setLaunchIssues((current) => {
      if (!(index in current)) return current;
      const next = { ...current };
      delete next[index];
      return next;
    });
    setLaunchCopyState("idle");
  };
  const selectLaunchPreset = async (
    preset: "desktop" | "openxr" | "steamvr",
  ) => {
    if (preset === "desktop") {
      setMode("desktop");
      return;
    }
    setMode("vr");
    if (preset === "openxr") {
      setVrRuntime("openxr");
      if (steamVrIndex >= 0) updateApp(steamVrIndex, { enabled: false });
      return;
    }
    setVrRuntime("steamvr");
    if (!steamVrConfigured) return;

    const launchModes = steamVrApp?.launchModes ?? ["vr"];
    const next = {
      name: "SteamVR",
      path: steamVrApp?.path ?? "",
      enabled: true,
      launchModes: launchModes.includes("vr")
        ? launchModes
        : [...launchModes, "vr" as const],
    };
    if (steamVrIndex >= 0) updateApp(steamVrIndex, next);
    else setApps((current) => [...current, next]);
  };

  const browseSteamVr = async () => {
    const path = await onBrowse("executable", steamVrApp?.path);
    if (!path) return;
    const next: CompanionApp = {
      name: "SteamVR",
      path,
      enabled: true,
      launchModes: ["vr"],
    };
    if (steamVrIndex >= 0) updateApp(steamVrIndex, next);
    else setApps((current) => [...current, next]);
    setMode("vr");
    setVrRuntime("steamvr");
  };

  const copyLaunchOption = async () => {
    setLaunchCopyState("copying");
    try {
      const issues = await invoke<CompanionAppIssue[]>(
        "validate_companion_launch_setup",
        { companionApps: apps, launchMode: mode },
      );
      if (issues.length) {
        setLaunchIssues(
          issues.reduce<Record<number, string[]>>((grouped, issue) => {
            (grouped[issue.index] ??= []).push(issue.message);
            return grouped;
          }, {}),
        );
        setLaunchCopyState("error");
        return;
      }

      setLaunchIssues({});
      const option = await onCreateLaunchOption(
        bindings,
        gameSettings,
        apps,
        mode,
      );
      if (!option) {
        setLaunchCopyState("error");
        return;
      }

      await navigator.clipboard.writeText(option);
      setLaunchCopyState("copied");
      window.setTimeout(() => setLaunchCopyState("idle"), 3500);
    } catch {
      setLaunchCopyState("error");
    }
  };

  return (
    <section className="settings-page settings-stack">
      <header className="settings-page-header">
        <div>
          <span className="eyebrow">Pivot preferences</span>
          <h1>Preferences</h1>
          <p>
            Keep the everyday controls close and the compatibility tools out of
            the way.
          </p>
        </div>
        <span className={`autosave-state ${saveState}`}>
          {saveState === "saved" && <Check />}
          {(saveState === "pending" || saveState === "saving") && (
            <LoaderCircle className="spin" />
          )}
          {saveState === "error" && <AlertCircle />}
          {saveState === "saved"
            ? "Settings saved"
            : saveState === "pending"
              ? "Changes pending…"
              : saveState === "saving"
                ? "Saving…"
                : "Save failed"}
        </span>
      </header>

      <nav className="settings-section-tabs" aria-label="Settings sections">
        <button
          type="button"
          className={activeSection === "general" ? "active" : ""}
          onClick={() => setActiveSection("general")}
        >
          <Settings2 />
          <span>General</span>
        </button>
        {hasGameSettings && (
          <button
            type="button"
            className={activeSection === "launch" ? "active" : ""}
            onClick={() => setActiveSection("launch")}
          >
            <Rocket />
            <span>{isLmu ? "Game & apps" : "Game"}</span>
          </button>
        )}
        <button
          type="button"
          className={activeSection === "data" ? "active" : ""}
          onClick={() => setActiveSection("data")}
        >
          <Archive />
          <span>Backup & updates</span>
        </button>
        <button
          type="button"
          className={activeSection === "diagnostics" ? "active" : ""}
          onClick={() => setActiveSection("diagnostics")}
        >
          <Activity />
          <span>Diagnostics</span>
        </button>
        {isLmu && (
          <button
            type="button"
            className={activeSection === "compatibility" ? "active" : ""}
            onClick={() => setActiveSection("compatibility")}
          >
            <Wrench />
            <span>Compatibility</span>
          </button>
        )}
      </nav>

      {activeSection === "general" && (
        <section className="settings-card">
          <SettingsHeading
            icon={<Type />}
            eyebrow="Appearance"
            title="Text size"
          >
            Scale every font in Pivot without changing your Windows settings.
          </SettingsHeading>
          <div className="font-scale-control">
            <button
              type="button"
              aria-label="Decrease text size"
              disabled={busy || draftScale <= MIN_SCALE}
              onClick={() => {
                const next = Math.max(MIN_SCALE, draftScale - STEP);
                previewScale(next);
                onSaveFontScale(next);
              }}
            >
              <Minus />
            </button>
            <input
              type="range"
              min={MIN_SCALE}
              max={MAX_SCALE}
              step={STEP}
              value={draftScale}
              style={
                {
                  "--range-progress": `${((draftScale - MIN_SCALE) / (MAX_SCALE - MIN_SCALE)) * 100}%`,
                } as CSSProperties
              }
              aria-label="Text size"
              onChange={(event) => previewScale(Number(event.target.value))}
              onPointerUp={() => onSaveFontScale(draftScale)}
              onKeyUp={() => onSaveFontScale(draftScale)}
              onBlur={() => onSaveFontScale(draftScale)}
            />
            <button
              type="button"
              aria-label="Increase text size"
              disabled={busy || draftScale >= MAX_SCALE}
              onClick={() => {
                const next = Math.min(MAX_SCALE, draftScale + STEP);
                previewScale(next);
                onSaveFontScale(next);
              }}
            >
              <Plus />
            </button>
            <strong>{Math.round(draftScale * 100)}%</strong>
          </div>
        </section>
      )}

      {activeSection === "general" && (
        <section className="settings-card">
          <SettingsHeading eyebrow="Windows" title="Startup and crash recovery">
            Keep Pivot available in the notification area and automatically
            recover the desktop after an unexpected native crash.
          </SettingsHeading>
          <label className="settings-toggle-row">
            <span>
              <strong>Start Pivot when I sign in</strong>
              <small>Registers Pivot for this Windows account only.</small>
            </span>
            <input
              type="checkbox"
              checked={startOnBoot}
              disabled={busy}
              onChange={(event) =>
                onSetStartupPreferences(
                  event.target.checked,
                  startMinimized,
                  crashRestartAttempts,
                )
              }
            />
          </label>
          <label className="settings-toggle-row">
            <span>
              <strong>Start minimized to the notification area</strong>
              <small>
                Live remapping can start without opening the window.
              </small>
            </span>
            <input
              type="checkbox"
              checked={startMinimized}
              disabled={busy}
              onChange={(event) =>
                onSetStartupPreferences(
                  startOnBoot,
                  event.target.checked,
                  crashRestartAttempts,
                )
              }
            />
          </label>
          <label className="settings-select-row">
            <span>
              <strong>Restart after a crash</strong>
              <small>
                Maximum consecutive desktop restart attempts. A stable minute
                resets the counter; choose Never to disable recovery.
              </small>
            </span>
            <select
              value={crashRestartAttempts}
              disabled={busy}
              onChange={(event) =>
                onSetStartupPreferences(
                  startOnBoot,
                  startMinimized,
                  Number(event.target.value),
                )
              }
            >
              <option value={0}>Never</option>
              {Array.from({ length: 10 }, (_, index) => index + 1).map(
                (attempts) => (
                  <option value={attempts} key={attempts}>
                    {attempts} {attempts === 1 ? "attempt" : "attempts"}
                  </option>
                ),
              )}
            </select>
          </label>
        </section>
      )}

      {activeSection === "general" && (
        <section className="settings-card">
          <SettingsHeading
            icon={<LayoutGrid />}
            eyebrow="Appearance"
            title="Profile workspace"
          >
            Choose how your garage and selected profile share the available
            space.
          </SettingsHeading>
          <label className="settings-toggle-row">
            <span>
              <strong>Use the classic sidebar layout</strong>
              <small>
                Places the garage in a vertical list beside the profile editor.
                Leave this off for the new image-led garage.
              </small>
            </span>
            <input
              type="checkbox"
              checked={classicProfileLayout}
              disabled={busy}
              onChange={(event) =>
                onSetClassicProfileLayout(event.target.checked)
              }
            />
          </label>
        </section>
      )}

      {activeSection === "launch" && isLmu && (
        <section className="settings-card">
          <SettingsHeading
            icon={<FileJson />}
            eyebrow="Files"
            title="LMU paths"
          >
            Choose the live binding and game-settings files Pivot should manage.
          </SettingsHeading>
          <div className="path-fields">
            <PathField
              label="direct input.json"
              value={bindings}
              onChange={setBindings}
              onBrowse={() =>
                void onBrowse("bindings").then(
                  (path) => path && setBindings(path),
                )
              }
            />
            <PathField
              label="Settings.JSON"
              value={gameSettings}
              onChange={setGameSettings}
              onBrowse={() =>
                void onBrowse("settings").then(
                  (path) => path && setGameSettings(path),
                )
              }
            />
          </div>
        </section>
      )}

      {activeSection === "launch" && isAssettoCorsa && (
        <section className="settings-card">
          <SettingsHeading
            icon={<FolderOpen />}
            eyebrow="Game files"
            title="Assetto Corsa installation"
          >
            Pivot reads the active car&apos;s Content Manager tags from this
            folder. It never edits them.
          </SettingsHeading>
          <div className="path-fields">
            <label className="identity-field">
              <span>Assetto Corsa folder</span>
              <div className="path-input">
                <input
                  value={assettoRoot}
                  placeholder="C:\\Program Files (x86)\\Steam\\steamapps\\common\\assettocorsa"
                  onChange={(event) => setAssettoRoot(event.target.value)}
                />
                <button
                  type="button"
                  disabled={busy}
                  onClick={() =>
                    void onBrowse("assetto_corsa_folder", assettoRoot).then(
                      (path) => {
                        if (!path) return;
                        setAssettoRoot(path);
                        onSaveAssettoCorsaPath(path);
                      },
                    )
                  }
                >
                  <FolderOpen /> Browse
                </button>
                <button
                  type="button"
                  disabled={
                    busy ||
                    !assettoRoot.trim() ||
                    assettoRoot.trim() === assettoCorsaPath
                  }
                  onClick={() => onSaveAssettoCorsaPath(assettoRoot)}
                >
                  Save
                </button>
              </div>
            </label>
          </div>
        </section>
      )}

      {activeSection === "general" && (
        <section className="settings-card">
          <SettingsHeading
            icon={<Gamepad2 />}
            eyebrow="Virtual input"
            title="Live profile startup"
          >
            Optionally resume the most recently used live profile when Pivot
            opens.
          </SettingsHeading>
          <label className="settings-toggle-row">
            <span>
              <strong>Start the last live profile automatically</strong>
              <small>
                Runs only when the global input method is Virtual Input. Pivot
                leaves live remapping stopped if this is disabled.
              </small>
            </span>
            <input
              type="checkbox"
              checked={autoStartVirtualProfile}
              disabled={busy}
              onChange={(event) => onSetVirtualAutoStart(event.target.checked)}
            />
          </label>
        </section>
      )}

      {activeSection === "general" && (
        <section className="settings-card">
          <SettingsHeading
            eyebrow="Shortcuts"
            title="Profile keyboard shortcuts"
          >
            Ctrl+Alt+Space opens Pivot. Assign Ctrl+Alt+1–9 for direct profile
            access.
          </SettingsHeading>
          <div className="shortcut-list">
            {profiles.map((profile) => (
              <label key={profile.id}>
                <span>{profile.name}</span>
                <select
                  value={profile.hotkeySlot ?? ""}
                  onChange={(event) =>
                    onSetHotkey(
                      profile,
                      event.target.value ? Number(event.target.value) : null,
                    )
                  }
                >
                  <option value="">No shortcut</option>
                  {Array.from({ length: 9 }, (_, index) => index + 1).map(
                    (slot) => (
                      <option value={slot} key={slot}>
                        Ctrl Alt {slot}
                      </option>
                    ),
                  )}
                </select>
              </label>
            ))}
            {!profiles.length && (
              <span className="settings-empty">
                Create a profile before assigning shortcuts.
              </span>
            )}
          </div>
        </section>
      )}

      {activeSection === "launch" && isLmu && (
        <section className="settings-card">
          <SettingsHeading eyebrow="Game & apps" title="LMU launcher setup">
            Build reusable launch presets, then configure the companion apps
            those presets can start.
          </SettingsHeading>
          <div className="launch-presets-editor">
            <div className="launch-presets-heading">
              <div>
                <span className="settings-section-kicker">Presets</span>
                <strong>Choose what starts for each kind of session</strong>
                <small>
                  Presets appear on Overview. Each one selects a display mode,
                  companion apps, and optional live remapping.
                </small>
              </div>
              <button
                type="button"
                className="secondary"
                onClick={() =>
                  savePresets([
                    ...presets,
                    {
                      id: crypto.randomUUID(),
                      name: "New preset",
                      launchMode: "desktop",
                      companionApps: [],
                      autoEnableRemapping: false,
                    },
                  ])
                }
              >
                <Plus /> Add preset
              </button>
            </div>
            <div className="launch-preset-grid">
              {presets.map((preset, presetIndex) => (
                <article className="launch-preset-card" key={preset.id}>
                  <div className="launch-preset-topline">
                    <input
                      value={preset.name}
                      aria-label="Launch preset name"
                      onChange={(event) =>
                        updatePresetDraft(presetIndex, {
                          name: event.target.value,
                        })
                      }
                      onBlur={() => savePresets(presets)}
                    />
                    <select
                      value={preset.launchMode}
                      aria-label={`${preset.name} launch mode`}
                      onChange={(event) =>
                        updatePreset(presetIndex, {
                          launchMode: event.target.value as
                            | "desktop"
                            | "open_xr"
                            | "steam_vr",
                        })
                      }
                    >
                      <option value="desktop">Desktop</option>
                      <option value="open_xr">OpenXR</option>
                      <option value="steam_vr">SteamVR</option>
                    </select>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={`Delete ${preset.name}`}
                      disabled={presets.length === 1}
                      onClick={() =>
                        savePresets(
                          presets.filter((_, index) => index !== presetIndex),
                        )
                      }
                    >
                      <Trash2 />
                    </button>
                  </div>
                  <div className="launch-preset-apps">
                    {apps.map((app) => {
                      const selected = preset.companionApps.some(
                        (name) =>
                          name.localeCompare(app.name, undefined, {
                            sensitivity: "accent",
                          }) === 0,
                      );
                      return (
                        <button
                          type="button"
                          className={selected ? "active" : ""}
                          key={app.name}
                          title={
                            app.path
                              ? app.path
                              : `${app.name} is not configured yet and will be skipped`
                          }
                          onClick={() =>
                            updatePreset(presetIndex, {
                              companionApps: selected
                                ? preset.companionApps.filter(
                                    (name) =>
                                      name.toLowerCase() !==
                                      app.name.toLowerCase(),
                                  )
                                : [...preset.companionApps, app.name],
                            })
                          }
                        >
                          {app.name}
                          {!app.path && <span>Not set</span>}
                        </button>
                      );
                    })}
                  </div>
                  <label className="launch-preset-remapping">
                    <input
                      type="checkbox"
                      checked={preset.autoEnableRemapping}
                      onChange={(event) =>
                        updatePreset(presetIndex, {
                          autoEnableRemapping: event.target.checked,
                        })
                      }
                    />
                    <span>Enable live remapping before launch</span>
                  </label>
                </article>
              ))}
            </div>
          </div>
          <div className="launch-settings-section-heading">
            <div>
              <span className="settings-section-kicker">Companion apps</span>
              <strong>Configure each executable once</strong>
              <small>
                Presets above choose from this library. App switches control
                where each companion may launch and whether it closes with LMU.
              </small>
            </div>
            <button
              type="button"
              className="secondary"
              onClick={() =>
                setApps((current) => [
                  ...current,
                  {
                    name: "Companion app",
                    path: "",
                    enabled: true,
                    closeWithLmu: false,
                    forceCloseWithLmu: false,
                    launchModes: ["desktop", "vr"],
                  },
                ])
              }
            >
              <PlusCircle /> Add app
            </button>
          </div>
          <div className="companion-list">
            {apps.map((app, index) => {
              const errors = launchIssues[index] ?? [];
              const appLaunchModes = app.launchModes ?? ["desktop", "vr"];
              return (
                <div className="companion-entry" key={index}>
                  <div
                    className={`companion-row ${errors.length ? "invalid" : ""}`}
                  >
                    <input
                      type="checkbox"
                      checked={app.enabled}
                      onChange={(event) =>
                        updateApp(index, { enabled: event.target.checked })
                      }
                      aria-label={`Enable ${app.name}`}
                    />
                    <input
                      value={app.name}
                      aria-label="Companion app name"
                      aria-invalid={errors.length > 0}
                      onChange={(event) =>
                        updateApp(index, { name: event.target.value })
                      }
                    />
                    <input
                      value={app.path}
                      placeholder="Executable path"
                      aria-label={`${app.name || "Companion app"} executable path`}
                      aria-invalid={errors.length > 0}
                      onChange={(event) =>
                        updateApp(index, { path: event.target.value })
                      }
                    />
                    <button
                      type="button"
                      onClick={() =>
                        void onBrowse("executable").then(
                          (path) =>
                            path && updateApp(index, { path, enabled: true }),
                        )
                      }
                    >
                      Browse
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={`Remove ${app.name}`}
                      onClick={() => {
                        setApps((current) =>
                          current.filter((_, i) => i !== index),
                        );
                        setLaunchIssues({});
                        setLaunchCopyState("idle");
                      }}
                    >
                      <Trash2 />
                    </button>
                  </div>
                  <div className="companion-launch-modes">
                    <span>Launch with</span>
                    <button
                      type="button"
                      className={
                        appLaunchModes.includes("desktop") ? "active" : ""
                      }
                      onClick={() => toggleAppLaunchMode(index, "desktop")}
                    >
                      Desktop
                    </button>
                    <button
                      type="button"
                      className={appLaunchModes.includes("vr") ? "active" : ""}
                      onClick={() => toggleAppLaunchMode(index, "vr")}
                    >
                      VR
                    </button>
                    <label className="companion-close-with-lmu">
                      <input
                        type="checkbox"
                        checked={Boolean(app.closeWithLmu)}
                        onChange={(event) =>
                          updateApp(index, {
                            closeWithLmu: event.target.checked,
                          })
                        }
                      />
                      <span>Close when LMU exits</span>
                    </label>
                    {app.closeWithLmu && (
                      <label
                        className="companion-close-with-lmu"
                        title="Ask the app to close normally first. Force termination is used only if it is still running five seconds later."
                      >
                        <input
                          type="checkbox"
                          checked={Boolean(app.forceCloseWithLmu)}
                          onChange={(event) =>
                            updateApp(index, {
                              forceCloseWithLmu: event.target.checked,
                            })
                          }
                        />
                        <span>Force if it does not close</span>
                      </label>
                    )}
                    {app.name.trim().toLowerCase() === "steamvr" && (
                      <small>Choose SteamVR&apos;s vrstartup.exe.</small>
                    )}
                  </div>
                  {errors.length > 0 && (
                    <div className="companion-errors" role="alert">
                      <AlertCircle />
                      <span>{errors.join(" ")}</span>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
          <div className="launch-steam-integration">
            <div className="launch-settings-section-heading">
              <div>
                <span className="settings-section-kicker">
                  Steam integration
                </span>
                <strong>Default mode for the Steam launch command</strong>
                <small>
                  This only controls launches started through LMU&apos;s Steam
                  launch option. Overview uses the preset selected there.
                </small>
              </div>
            </div>
            <div className="launch-mode">
              <button
                className={mode === "desktop" ? "active" : ""}
                onClick={() => void selectLaunchPreset("desktop")}
              >
                Desktop
              </button>
              <button
                className={
                  mode === "vr" && vrRuntime === "openxr" ? "active" : ""
                }
                onClick={() => void selectLaunchPreset("openxr")}
              >
                OpenXR
              </button>
              <button
                className={
                  mode === "vr" && vrRuntime === "steamvr" ? "active" : ""
                }
                onClick={() => void selectLaunchPreset("steamvr")}
              >
                SteamVR
              </button>
            </div>
            <p className="launch-mode-explanation">
              {mode === "desktop"
                ? "Starts LMU on the desktop without +XR."
                : vrRuntime === "steamvr"
                  ? "Starts SteamVR first, then launches LMU through its SteamVR +VR mode."
                  : "Launches LMU with +XR using your current Windows OpenXR runtime."}
            </p>
            {mode === "vr" && vrRuntime === "steamvr" && (
              <div className="steamvr-setup">
                <div>
                  <strong>
                    {steamVrConfigured
                      ? "SteamVR is configured"
                      : "Choose SteamVR's launcher"}
                  </strong>
                  <small>
                    {steamVrConfigured
                      ? steamVrApp?.path
                      : "Select vrstartup.exe. Pivot will start it before LMU and pass LMU its native +VR argument."}
                  </small>
                </div>
                <button
                  type="button"
                  className={steamVrConfigured ? "secondary" : "primary"}
                  onClick={() => void browseSteamVr()}
                >
                  <FolderOpen />
                  {steamVrConfigured ? "Change" : "Choose vrstartup.exe"}
                </button>
              </div>
            )}
            <div className="settings-actions">
              <button
                type="button"
                className="primary"
                disabled={busy || launchCopyState === "copying"}
                onClick={() => void copyLaunchOption()}
              >
                {launchCopyState === "copied" ? <Check /> : <Copy />}
                {launchCopyState === "copying"
                  ? "Checking setup…"
                  : launchCopyState === "copied"
                    ? "Copied to clipboard"
                    : launchCopyState === "error"
                      ? Object.keys(launchIssues).length
                        ? "Fix highlighted apps"
                        : "Try copying again"
                      : "Copy Steam launch option"}
              </button>
            </div>
          </div>
        </section>
      )}

      {activeSection === "data" && (
        <section className="settings-card settings-transfer-card">
          <SettingsHeading
            icon={<Archive />}
            eyebrow="Backup & transfer"
            title="Export Pivot settings"
          >
            Create one portable ZIP containing your profiles, mappings, shared
            wheels, images, and app settings.
          </SettingsHeading>
          <div className="settings-transfer-row">
            <span>
              <strong>
                {profiles.length} profile{profiles.length === 1 ? "" : "s"} and
                all shared wheels
              </strong>
              <small>
                Logs, recovery backups, game files, and vJoy are not included.
                Paths may need to be selected again on the other PC.
              </small>
            </span>
            <div className="settings-transfer-actions">
              <button
                type="button"
                className="secondary"
                disabled={busy || exportBusy || importBusy}
                onClick={() => void choosePortableImport()}
              >
                {importBusy ? <LoaderCircle className="spin" /> : <Upload />}
                {importBusy ? "Importing…" : "Import settings ZIP"}
              </button>
              <button
                type="button"
                className="primary"
                disabled={busy || exportBusy || importBusy}
                onClick={() => void exportPortableSettings()}
              >
                {exportBusy ? <LoaderCircle className="spin" /> : <Download />}
                {exportBusy ? "Creating backup…" : "Export settings ZIP"}
              </button>
            </div>
          </div>
          {exportMessage && (
            <div className="settings-transfer-message">{exportMessage}</div>
          )}
        </section>
      )}

      {activeSection === "compatibility" && isLmu && (
        <section className="settings-card compatibility-overview-card">
          <SettingsHeading
            icon={<Wrench />}
            eyebrow="LMU compatibility"
            title="Input method"
          >
            Virtual Input is the normal workflow. Legacy file switching stays
            available for older setups and recovery.
          </SettingsHeading>
          <div className="compatibility-mode-grid">
            <article className={inputMode === "virtual" ? "active" : ""}>
              <span className="compatibility-mode-icon">
                <Workflow />
              </span>
              <div>
                <strong>Virtual Input</strong>
                <small>
                  Switch profiles live through one stable vJoy controller. LMU
                  bindings stay unchanged.
                </small>
              </div>
              <em>{inputMode === "virtual" ? "Active" : "Recommended"}</em>
            </article>
            <article className={inputMode === "legacy" ? "active" : ""}>
              <span className="compatibility-mode-icon">
                <FileJson />
              </span>
              <div>
                <strong>Legacy JSON</strong>
                <small>
                  Replaces LMU&apos;s saved binding file. Changes take effect
                  after restarting the game.
                </small>
              </div>
              <em>{inputMode === "legacy" ? "Active" : "Fallback"}</em>
            </article>
          </div>

          <details className="compatibility-method-details">
            <summary>
              <span>
                <small>Advanced compatibility</small>
                <strong>Change the global input method</strong>
                <em>
                  {inputMode === "legacy" ? "Legacy JSON" : "Virtual Input"}
                </em>
              </span>
            </summary>
            <div className="legacy-compatibility-content">
              <p>
                Switching to Legacy stops live remapping and releases every
                virtual output. Legacy activation writes LMU&apos;s{" "}
                <code>direct input.json</code> only after creating a recovery
                backup.
              </p>
              <InputModeSwitch
                mode={inputMode}
                busy={busy}
                onChange={onInputModeChange}
              />
              <small>
                Your Virtual Input mappings and saved Legacy profiles are kept
                when switching methods.
              </small>
            </div>
          </details>
        </section>
      )}

      {activeSection === "data" && (
        <section className="settings-card app-update-card">
          <SettingsHeading
            icon={<Download />}
            eyebrow="Maintenance"
            title="App updates"
          >
            Pivot checks GitHub Releases for signed updates. Installation never
            changes your profiles or application-data identity.
          </SettingsHeading>
          <div className="app-update-summary">
            <span>
              <small>Installed version</small>
              <strong>
                {appUpdate.currentVersion
                  ? `Pivot ${appUpdate.currentVersion}`
                  : "Reading version…"}
              </strong>
            </span>
            <span className={`app-update-status ${appUpdate.phase}`}>
              {(appUpdate.phase === "checking" ||
                appUpdate.phase === "downloading" ||
                appUpdate.phase === "installing") && (
                <LoaderCircle className="spin" />
              )}
              {appUpdate.phase === "current" && <Check />}
              {appUpdate.phase === "available" && <Download />}
              {appUpdate.phase === "error" && <AlertCircle />}
              {appUpdate.phase === "idle"
                ? "Automatic checks enabled"
                : appUpdate.phase === "checking"
                  ? "Checking for updates…"
                  : appUpdate.phase === "current"
                    ? "You have the latest version"
                    : appUpdate.phase === "available"
                      ? `Pivot ${appUpdate.availableVersion} is ready`
                      : appUpdate.phase === "downloading"
                        ? "Downloading update…"
                        : appUpdate.phase === "installing"
                          ? "Starting the installer…"
                          : "Update check failed"}
            </span>
          </div>
          {appUpdate.phase === "downloading" && (
            <div className="app-update-progress">
              <span
                style={{
                  width: appUpdate.totalBytes
                    ? `${Math.min(100, (appUpdate.downloadedBytes / appUpdate.totalBytes) * 100)}%`
                    : "16%",
                }}
              />
            </div>
          )}
          {appUpdate.availableVersion && appUpdate.notes && (
            <div className="app-update-notes">
              <strong>What changed</strong>
              <p>{appUpdate.notes}</p>
            </div>
          )}
          {appUpdate.error && (
            <div className="app-update-error">{appUpdate.error}</div>
          )}
          <div className="app-update-actions">
            <button
              type="button"
              className="secondary"
              disabled={
                appUpdate.phase === "checking" ||
                appUpdate.phase === "downloading" ||
                appUpdate.phase === "installing"
              }
              onClick={onCheckForUpdates}
            >
              <RefreshCw /> Check for updates
            </button>
            {appUpdate.availableVersion && (
              <button
                type="button"
                className="primary"
                disabled={
                  appUpdate.phase === "downloading" ||
                  appUpdate.phase === "installing"
                }
                onClick={onRequestUpdateInstall}
              >
                <Download /> Download and install
              </button>
            )}
          </div>
        </section>
      )}

      {activeSection === "diagnostics" && (
        <section className="settings-card diagnostics-card">
          <SettingsHeading
            icon={<Activity />}
            eyebrow="Support"
            title="Diagnostics and logs"
          >
            Check virtual-input health and create a privacy-redacted report when
            something goes wrong.
          </SettingsHeading>
          {diagnostics ? (
            <>
              <div className="diagnostic-grid">
                <span>
                  <small>Virtual input</small>
                  <strong
                    className={diagnostics.routing.error ? "warning" : ""}
                  >
                    {diagnostics.virtualHealth}
                  </strong>
                </span>
                <span>
                  <small>Active profile</small>
                  <strong>{diagnostics.activeProfile ?? "None"}</strong>
                </span>
                <span>
                  <small>Input mode</small>
                  <strong>{diagnostics.inputMode}</strong>
                </span>
                <span>
                  <small>Controllers</small>
                  <strong>{diagnostics.devices.length} detected</strong>
                </span>
              </div>
              <div className="diagnostic-log-row">
                <span>
                  <small>Log storage</small>
                  <strong>
                    {formatBytes(diagnostics.currentLogSize)} ·{" "}
                    {diagnostics.retainedLogFiles} file
                    {diagnostics.retainedLogFiles === 1 ? "" : "s"}
                  </strong>
                  <code>{diagnostics.logDirectory}</code>
                </span>
                <div>
                  <button
                    type="button"
                    className="secondary"
                    disabled={diagnosticsBusy}
                    onClick={() => void loadDiagnostics()}
                  >
                    <RefreshCw /> Refresh
                  </button>
                  <button
                    type="button"
                    className="secondary"
                    disabled={diagnosticsBusy}
                    onClick={() => void openLogs()}
                  >
                    <FolderOpen /> Open logs folder
                  </button>
                  <button
                    type="button"
                    className="primary"
                    disabled={diagnosticsBusy}
                    onClick={() => void exportDiagnostics()}
                  >
                    {diagnosticsBusy ? (
                      <LoaderCircle className="spin" />
                    ) : (
                      <Download />
                    )}
                    Export report
                  </button>
                </div>
              </div>
              <div className="diagnostic-retention">
                <span>
                  <small>Log retention</small>
                  <strong>Keep daily logs for</strong>
                </span>
                <div>
                  <button
                    type="button"
                    aria-label="Keep logs for fewer days"
                    disabled={
                      diagnosticsBusy || diagnostics.logRetentionDays <= 1
                    }
                    onClick={() =>
                      void updateLogRetention(diagnostics.logRetentionDays - 1)
                    }
                  >
                    <Minus />
                  </button>
                  <strong>{diagnostics.logRetentionDays} days</strong>
                  <button
                    type="button"
                    aria-label="Keep logs for more days"
                    disabled={
                      diagnosticsBusy || diagnostics.logRetentionDays >= 30
                    }
                    onClick={() =>
                      void updateLogRetention(diagnostics.logRetentionDays + 1)
                    }
                  >
                    <Plus />
                  </button>
                </div>
              </div>
              {!!diagnostics.devices.length && (
                <details className="diagnostic-devices">
                  <summary>
                    Attached DirectInput controllers
                    <span>{diagnostics.devices.length}</span>
                  </summary>
                  <div>
                    {diagnostics.devices.map((device, index) => (
                      <span
                        key={`${device.name}-${device.productName}-${index}`}
                      >
                        <strong>{device.productName || device.name}</strong>
                        <small>{device.buttonCount} buttons</small>
                      </span>
                    ))}
                  </div>
                </details>
              )}
              {!!diagnostics.recentErrors.length && (
                <div className="diagnostic-errors">
                  <strong>Recent warnings and errors</strong>
                  {diagnostics.recentErrors.map((error, index) => (
                    <span key={`${index}-${error}`}>{error}</span>
                  ))}
                </div>
              )}
            </>
          ) : (
            <div className="diagnostic-loading">
              <LoaderCircle className="spin" /> Reading diagnostic status…
            </div>
          )}
          {diagnosticsMessage && (
            <div className="diagnostic-message">{diagnosticsMessage}</div>
          )}
        </section>
      )}
      <ConfirmDialog
        confirmation={confirmation}
        busy={importBusy}
        onClose={() => setConfirmation(null)}
      />
    </section>
  );
}

function PathField({
  label,
  value,
  onChange,
  onBrowse,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  onBrowse: () => void;
}) {
  return (
    <label className="identity-field">
      <span>{label}</span>
      <div className="path-input">
        <input
          value={value}
          onChange={(event) => onChange(event.target.value)}
        />
        <button type="button" onClick={onBrowse}>
          Browse
        </button>
      </div>
    </label>
  );
}

function SettingsHeading({
  icon,
  eyebrow,
  title,
  children,
}: {
  icon?: ReactNode;
  eyebrow: string;
  title: string;
  children: ReactNode;
}) {
  return (
    <header className={icon ? "" : "no-icon"}>
      {icon && <span className="settings-icon">{icon}</span>}
      <div>
        <span className="eyebrow">{eyebrow}</span>
        <h2>{title}</h2>
        <p>{children}</p>
      </div>
    </header>
  );
}

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { RefreshCw, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { ConfirmDialog, type Confirmation } from "./components/ConfirmDialog";
import type { InputMode } from "./components/InputModeSwitch";
import { TitleBar } from "./components/TitleBar";
import { LmuLaunchDialog } from "./components/LmuLaunchDialog";
import { QuickProfileSwitcher } from "./components/QuickProfileSwitcher";
import { PageErrorBoundary } from "./components/PageErrorBoundary";
import { StartupHealthBanner } from "./components/StartupHealthBanner";
import { UpdateDialog } from "./components/UpdateDialog";
import type {
  Binding,
  BindingAssignmentCandidate,
  AutoProfileSelectionStatus,
  AcCarContextStatus,
  CompanionApp,
  CompanionLaunchPreset,
  Device,
  JsonObject,
  LmuCarContextStatus,
  LmuLaunchPreflight,
  LmuLaunchSessionStatus,
  LmuSessionSummary,
  LmuRuntimeStatus,
  Page,
  Profile,
  Snapshot,
  StartupHealth,
  VirtualProfileReadiness,
  VirtualRoutingStatus,
  Wheel,
  Workspace,
} from "./models";
import {
  emptyAutoProfileSelectionStatus,
  emptyAcCarContextStatus,
  emptyCarContextStatus,
  emptySnapshot,
} from "./models";
import { pageTitle } from "./lib/navigation";
import { releaseNotesFor } from "./lib/releaseNotes";
import { useAppUpdater } from "./hooks/useAppUpdater";
import { useConfirmDialog } from "./hooks/useConfirmDialog";
import { GameSettingsPage } from "./pages/GameSettingsPage";
import { AutomaticSelectionPage } from "./pages/AutomaticSelectionPage";
import { HelpPage } from "./pages/HelpPage";
import { OverviewPage } from "./pages/OverviewPage";
import { ProfilesPage, type ProfileDetailTab } from "./pages/ProfilesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { VirtualInputPage } from "./pages/VirtualInputPage";
import { WheelsPage } from "./pages/WheelsPage";
import { WorkspaceOverviewPage } from "./pages/WorkspaceOverviewPage";

export default function App() {
  const updater = useAppUpdater();
  const [page, setPage] = useState<Page>("home");
  const [snapshot, setSnapshot] = useState<Snapshot>(emptySnapshot);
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
  const [carContext, setCarContext] = useState<LmuCarContextStatus>(
    emptyCarContextStatus,
  );
  const [acCarContext, setAcCarContext] = useState<AcCarContextStatus>(
    emptyAcCarContextStatus,
  );
  const [autoProfileSelection, setAutoProfileSelection] =
    useState<AutoProfileSelectionStatus>(emptyAutoProfileSelectionStatus);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [profileDetailTab, setProfileDetailTab] =
    useState<ProfileDetailTab>("buttons");
  const [busy, setBusy] = useState(false);
  const [lmuLaunchPreset, setLmuLaunchPreset] = useState<
    "desktop" | "open_xr" | "steam_vr"
  >("desktop");
  const [selectedLmuLaunchPresetId, setSelectedLmuLaunchPresetId] = useState<
    string | null
  >(null);
  const [lmuLaunchDialogOpen, setLmuLaunchDialogOpen] = useState(false);
  const [lmuLaunchPreflight, setLmuLaunchPreflight] =
    useState<LmuLaunchPreflight | null>(null);
  const [lmuVirtualHealth, setLmuVirtualHealth] =
    useState<StartupHealth | null>(null);
  const [lmuProfileReadiness, setLmuProfileReadiness] =
    useState<VirtualProfileReadiness | null>(null);
  const [lmuSession, setLmuSession] = useState<LmuLaunchSessionStatus>({
    phase: "",
    presetName: null,
    launchMode: null,
    profileName: null,
    startedAtMs: null,
    elapsedSeconds: 0,
    companions: [],
    cleanupResults: [],
    lastSummary: null,
  });
  const [lmuSessionHistory, setLmuSessionHistory] = useState<
    LmuSessionSummary[]
  >([]);
  const lmuLaunchPresetInitialised = useRef(false);
  const [loading, setLoading] = useState(true);
  const [notice, setNotice] = useState(() => {
    const restored = window.sessionStorage.getItem("pivot-import-notice");
    if (restored) window.sessionStorage.removeItem("pivot-import-notice");
    return restored ?? "Ready";
  });
  const [wheelImageUrl, setWheelImageUrl] = useState<string | null>(null);
  const wheelImageObjectUrl = useRef<string | null>(null);
  const lastLiveProfileId = useRef<string | null>(null);
  const [wheelImageRevision, setWheelImageRevision] = useState(0);
  const [bindings, setBindings] = useState<Binding[]>([]);
  const [profileDocument, setProfileDocument] = useState<JsonObject | null>(
    null,
  );
  const [profileDocumentBaseline, setProfileDocumentBaseline] =
    useState<JsonObject | null>(null);
  const [profileDocumentLoading, setProfileDocumentLoading] = useState(false);
  const [switcherOpen, setSwitcherOpen] = useState(false);
  const [exitRequested, setExitRequested] = useState(false);
  const [updateInstallRequested, setUpdateInstallRequested] = useState(false);
  const [updateDialogOpen, setUpdateDialogOpen] = useState(false);
  const [whatsNewOpen, setWhatsNewOpen] = useState(false);
  const [startupHealth, setStartupHealth] = useState<StartupHealth | null>(
    null,
  );
  const [startupHealthLoading, setStartupHealthLoading] = useState(false);
  const [gameSettings, setGameSettings] = useState<JsonObject | null>(null);
  const [gameSettingsBaseline, setGameSettingsBaseline] =
    useState<JsonObject | null>(null);
  const [gameSettingsLoading, setGameSettingsLoading] = useState(false);
  const [dismissedDirtyProfileId, setDismissedDirtyProfileId] = useState<
    string | null
  >(null);
  const selected =
    snapshot.profiles.find((profile) => profile.id === selectedId) ??
    snapshot.profiles[0];
  const active = snapshot.profiles.find(
    (profile) => profile.id === snapshot.activeProfile,
  );
  const overviewProfile =
    snapshot.inputMode === "virtual"
      ? (selected ?? active)
      : (active ?? selected);
  const visibleActiveDirty =
    snapshot.inputMode === "legacy" &&
    snapshot.activeProfileDirty === true &&
    active?.id !== dismissedDirtyProfileId;
  const activeWorkspace =
    snapshot.workspaces.find(
      (workspace) => workspace.id === snapshot.activeWorkspaceId,
    ) ?? snapshot.workspaces[0];
  const gameSettingsDirty = Boolean(
    gameSettings &&
      gameSettingsBaseline &&
      JSON.stringify(gameSettings) !== JSON.stringify(gameSettingsBaseline),
  );
  const profileDocumentDirty = Boolean(
    profileDocument &&
      profileDocumentBaseline &&
      JSON.stringify(profileDocument) !==
        JSON.stringify(profileDocumentBaseline),
  );
  const bundledRelease = releaseNotesFor(updater.state.currentVersion);
  const interactionConfirmation = useConfirmDialog();

  useEffect(() => {
    const version = updater.state.availableVersion;
    if (updater.state.phase !== "available" || !version) return;
    const key = "pivot.update-prompted-version";
    if (window.localStorage.getItem(key) === version) return;
    window.localStorage.setItem(key, version);
    setUpdateDialogOpen(true);
  }, [updater.state.availableVersion, updater.state.phase]);

  useEffect(() => {
    const version = updater.state.currentVersion;
    if (!version || !bundledRelease) return;
    const key = "pivot.whats-new-version";
    if (window.localStorage.getItem(key) === version) return;
    // Record the one-time release note as soon as it is offered. This keeps a
    // restart, update, or forced close during first launch from reopening the
    // same dialog forever.
    window.localStorage.setItem(key, version);
    setWhatsNewOpen(true);
  }, [bundledRelease, updater.state.currentVersion]);

  const dismissWhatsNew = () => setWhatsNewOpen(false);

  const navigate = async (requested: Page) => {
    const next = requested === "bindings" ? "profiles" : requested;
    if (
      requested === "bindings" &&
      profileDetailTab === "lmu-file" &&
      profileDocumentDirty &&
      !(await interactionConfirmation.requestConfirmation({
        title: "Discard unsaved profile changes?",
        description:
          "Your edits to this profile's LMU file have not been saved and will be lost.",
        confirmLabel: "Discard changes",
        danger: true,
      }))
    )
      return;
    if (
      page === "game" &&
      next !== "game" &&
      gameSettingsDirty &&
      !(await interactionConfirmation.requestConfirmation({
        title: "Discard unsaved game settings?",
        description:
          "Your Settings.JSON edits have not been saved and will be lost.",
        confirmLabel: "Discard changes",
        danger: true,
      }))
    )
      return;
    if (
      page === "profiles" &&
      profileDetailTab === "lmu-file" &&
      next !== "profiles" &&
      profileDocumentDirty &&
      !(await interactionConfirmation.requestConfirmation({
        title: "Discard unsaved profile changes?",
        description:
          "Your edits to this profile's LMU file have not been saved and will be lost.",
        confirmLabel: "Discard changes",
        danger: true,
      }))
    )
      return;
    if (requested === "bindings") setProfileDetailTab("buttons");
    setPage(next);
  };

  const selectProfile = async (profileId: string) => {
    if (
      profileId !== selected?.id &&
      profileDetailTab === "lmu-file" &&
      profileDocumentDirty &&
      !(await interactionConfirmation.requestConfirmation({
        title: "Switch profiles and discard changes?",
        description:
          "Your edits to the current profile's LMU file have not been saved.",
        confirmLabel: "Switch profile",
        danger: true,
      }))
    )
      return;
    setSelectedId(profileId);
  };

  const changeProfileDetailTab = async (tab: ProfileDetailTab) => {
    if (
      profileDetailTab === "lmu-file" &&
      tab !== "lmu-file" &&
      profileDocumentDirty &&
      !(await interactionConfirmation.requestConfirmation({
        title: "Leave the LMU file editor?",
        description: "Your unsaved profile-file changes will be discarded.",
        confirmLabel: "Discard changes",
        danger: true,
      }))
    )
      return;
    setProfileDetailTab(tab);
  };

  useEffect(() => {
    if (
      snapshot.activeWorkspaceKind !== "le_mans_ultimate" &&
      profileDetailTab === "lmu-file"
    ) {
      setProfileDetailTab("overview");
    }
  }, [profileDetailTab, snapshot.activeWorkspaceKind]);
  const reviewUpdate = () => {
    if (updater.state.phase === "available") setUpdateDialogOpen(true);
    else navigate("settings");
  };
  async function refresh() {
    try {
      const [
        next,
        nextRouting,
        nextCarContext,
        nextAcCarContext,
        nextAutoSelection,
      ] = await Promise.all([
        invoke<Snapshot>("snapshot"),
        invoke<VirtualRoutingStatus>("virtual_routing_status"),
        invoke<LmuCarContextStatus>("lmu_car_context_status"),
        invoke<AcCarContextStatus>("ac_car_context_status"),
        invoke<AutoProfileSelectionStatus>("auto_profile_selection_status"),
      ]);
      setSnapshot(next);
      setRouting(nextRouting);
      setCarContext(nextCarContext);
      setAcCarContext(nextAcCarContext);
      setAutoProfileSelection(nextAutoSelection);
      setSelectedId((current) =>
        next.profiles.some((profile) => profile.id === current)
          ? current
          : next.inputMode === "virtual" && nextRouting.active
            ? (nextRouting.profileId ?? next.profiles[0]?.id ?? null)
            : (next.activeProfile ?? next.profiles[0]?.id ?? null),
      );
    } catch (error) {
      setNotice(String(error));
    } finally {
      setLoading(false);
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  useEffect(() => {
    const timer = window.setInterval(() => {
      void Promise.all([
        invoke<LmuCarContextStatus>("lmu_car_context_status"),
        invoke<AcCarContextStatus>("ac_car_context_status"),
        invoke<AutoProfileSelectionStatus>("auto_profile_selection_status"),
      ])
        .then(([context, acContext, autoSelection]) => {
          setCarContext(context);
          setAcCarContext(acContext);
          setAutoProfileSelection(autoSelection);
        })
        .catch(() => undefined);
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => {
    const timer = window.setInterval(() => {
      void invoke<VirtualRoutingStatus>("virtual_routing_status")
        .then(setRouting)
        .catch(() => undefined);
    }, 500);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => {
    const nextLiveProfileId = routing.active ? routing.profileId : null;
    if (nextLiveProfileId && nextLiveProfileId !== lastLiveProfileId.current) {
      setSelectedId(nextLiveProfileId);
    }
    lastLiveProfileId.current = nextLiveProfileId;
  }, [routing.active, routing.profileId]);
  useEffect(() => {
    const switcher = listen("open-profile-switcher", () => {
      setSwitcherOpen(true);
    });
    const activation = listen<{ Ok?: string; Err?: string }>(
      "profile-shortcut-result",
      (event) => {
        if (event.payload.Ok) {
          setNotice(event.payload.Ok);
          void refresh();
        } else if (event.payload.Err) {
          setNotice(event.payload.Err);
        }
      },
    );
    const virtualAutoStart = listen<string>(
      "virtual-autostart-result",
      (event) => {
        setNotice(event.payload);
        void invoke<VirtualRoutingStatus>("virtual_routing_status")
          .then((next) => {
            setRouting(next);
            if (next.active && next.profileId) setSelectedId(next.profileId);
          })
          .catch(() => undefined);
      },
    );
    const exitRequest = listen("request-exit-confirmation", () => {
      setExitRequested(true);
    });
    const trayRouting = listen<{ Ok?: string; Err?: string }>(
      "tray-routing-result",
      (event) => {
        setNotice(event.payload.Ok ?? event.payload.Err ?? "Routing updated.");
        void invoke<VirtualRoutingStatus>("virtual_routing_status")
          .then(setRouting)
          .catch(() => undefined);
      },
    );
    const openUpdateSettings = listen("open-update-settings", () => {
      setPage("settings");
      void updater.checkForUpdates();
    });
    return () => {
      void switcher.then((unlisten) => unlisten());
      void activation.then((unlisten) => unlisten());
      void virtualAutoStart.then((unlisten) => unlisten());
      void exitRequest.then((unlisten) => unlisten());
      void trayRouting.then((unlisten) => unlisten());
      void openUpdateSettings.then((unlisten) => unlisten());
    };
  }, []);
  useEffect(() => {
    const openSearch = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSwitcherOpen(true);
      }
    };
    window.addEventListener("keydown", openSearch);
    return () => window.removeEventListener("keydown", openSearch);
  }, []);
  useEffect(() => {
    document.documentElement.style.setProperty(
      "--font-scale",
      snapshot.uiFontScale.toString(),
    );
  }, [snapshot.uiFontScale]);
  useEffect(() => {
    if (!snapshot.activeProfileDirty) setDismissedDirtyProfileId(null);
  }, [snapshot.activeProfileDirty]);
  useEffect(() => setDismissedDirtyProfileId(null), [snapshot.activeProfile]);
  useEffect(() => {
    let pendingUrl: string | null = null;
    let cancelled = false;
    if (!overviewProfile?.hasWheelImage) {
      const previousUrl = wheelImageObjectUrl.current;
      wheelImageObjectUrl.current = null;
      setWheelImageUrl(null);
      if (previousUrl) URL.revokeObjectURL(previousUrl);
      return;
    }
    void invoke<number[] | null>("profile_wheel_image", {
      profileId: overviewProfile.id,
    })
      .then(async (bytes) => {
        if (cancelled) return;
        if (!bytes) {
          const previousUrl = wheelImageObjectUrl.current;
          wheelImageObjectUrl.current = null;
          setWheelImageUrl(null);
          if (previousUrl) URL.revokeObjectURL(previousUrl);
          return;
        }
        const data = new Uint8Array(bytes);
        const type =
          data[0] === 0x89
            ? "image/png"
            : data[0] === 0xff
              ? "image/jpeg"
              : "image/webp";
        pendingUrl = URL.createObjectURL(new Blob([data], { type }));
        const image = new Image();
        image.src = pendingUrl;
        await image.decode();
        if (cancelled) return;

        const nextUrl = pendingUrl;
        const previousUrl = wheelImageObjectUrl.current;
        pendingUrl = null;
        wheelImageObjectUrl.current = nextUrl;
        setWheelImageUrl(nextUrl);
        if (previousUrl) URL.revokeObjectURL(previousUrl);
      })
      .catch((error) => {
        if (pendingUrl) {
          URL.revokeObjectURL(pendingUrl);
          pendingUrl = null;
        }
        if (!cancelled) setNotice(String(error));
      });
    return () => {
      cancelled = true;
      if (pendingUrl) {
        URL.revokeObjectURL(pendingUrl);
        pendingUrl = null;
      }
    };
  }, [overviewProfile?.id, overviewProfile?.hasWheelImage, wheelImageRevision]);
  useEffect(
    () => () => {
      if (wheelImageObjectUrl.current) {
        URL.revokeObjectURL(wheelImageObjectUrl.current);
      }
    },
    [],
  );

  async function loadBindings(profile = selected) {
    if (!profile) {
      setBindings([]);
      return;
    }
    try {
      setBindings(
        await invoke<Binding[]>("profile_bindings", { profileId: profile.id }),
      );
    } catch (error) {
      setNotice(String(error));
    }
  }
  async function loadProfileDocument(profile = selected) {
    if (!profile) {
      setProfileDocument(null);
      setProfileDocumentBaseline(null);
      return;
    }
    setProfileDocumentLoading(true);
    try {
      const document = await invoke<JsonObject>("load_profile_document", {
        profileId: profile.id,
      });
      setProfileDocument(document);
      setProfileDocumentBaseline(structuredClone(document));
    } catch (error) {
      setProfileDocument(null);
      setProfileDocumentBaseline(null);
      setNotice(String(error));
    } finally {
      setProfileDocumentLoading(false);
    }
  }
  useEffect(() => {
    if (
      page === "profiles" &&
      profileDetailTab === "lmu-file" &&
      snapshot.activeWorkspaceKind === "le_mans_ultimate"
    ) {
      void loadBindings();
      void loadProfileDocument();
    } else if (page === "profiles") {
      setBindings([]);
      setProfileDocument(null);
      setProfileDocumentBaseline(null);
    }
  }, [page, profileDetailTab, selected?.id, snapshot.activeWorkspaceKind]);
  async function loadGameSettings() {
    setGameSettingsLoading(true);
    try {
      const document = await invoke<JsonObject>("load_game_settings");
      setGameSettings(document);
      setGameSettingsBaseline(structuredClone(document));
    } catch (error) {
      setGameSettings(null);
      setGameSettingsBaseline(null);
      setNotice(String(error));
    } finally {
      setGameSettingsLoading(false);
    }
  }
  useEffect(() => {
    if (page === "game" && !gameSettings && !gameSettingsLoading)
      void loadGameSettings();
  }, [page]);
  async function withBusy(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
    } catch (error) {
      setNotice(String(error));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    if (loading || lmuLaunchPresetInitialised.current) return;
    const firstPreset = snapshot.companionLaunchPresets[0];
    if (firstPreset) {
      setSelectedLmuLaunchPresetId(firstPreset.id);
      setLmuLaunchPreset(firstPreset.launchMode);
      lmuLaunchPresetInitialised.current = true;
      return;
    }
    const steamVrEnabled = snapshot.companionApps.some(
      (app) =>
        app.enabled &&
        app.name.trim().toLowerCase() === "steamvr" &&
        app.launchModes.includes("vr"),
    );
    setLmuLaunchPreset(
      snapshot.lmuLaunchMode === "desktop"
        ? "desktop"
        : steamVrEnabled
          ? "steam_vr"
          : "open_xr",
    );
    lmuLaunchPresetInitialised.current = true;
  }, [
    loading,
    snapshot.companionApps,
    snapshot.companionLaunchPresets,
    snapshot.lmuLaunchMode,
  ]);

  const launchLmu = () =>
    withBusy(async () => {
      const selectedPreset = snapshot.companionLaunchPresets.find(
        (preset) => preset.id === selectedLmuLaunchPresetId,
      );
      if (
        selectedPreset?.autoEnableRemapping &&
        snapshot.inputMode === "virtual" &&
        !routing.active &&
        selected
      ) {
        if (!(await confirmVirtualReadiness(selected))) {
          setNotice(
            "LMU launch cancelled because live remapping was not ready.",
          );
          return;
        }
        setRouting(
          await invoke<VirtualRoutingStatus>("start_virtual_routing", {
            profileId: selected.id,
          }),
        );
      }
      const result = await invoke<{
        launchedCompanions: string[];
        skippedCompanions: string[];
      }>("launch_lmu", {
        preset: lmuLaunchPreset,
        companionApps: selectedPreset?.companionApps ?? null,
        presetName: selectedPreset?.name ?? "Custom",
        profileName: selected?.name ?? null,
      });
      const label =
        lmuLaunchPreset === "open_xr"
          ? "OpenXR"
          : lmuLaunchPreset === "steam_vr"
            ? "SteamVR"
            : "Desktop";
      const skipped = result.skippedCompanions.length
        ? ` Not configured: ${result.skippedCompanions.join(", ")}.`
        : "";
      setNotice(`Le Mans Ultimate launched in ${label} mode.${skipped}`);
      setLmuSession(
        await invoke<LmuLaunchSessionStatus>("lmu_launch_session_status"),
      );
    });

  const reviewLmuLaunch = async () => {
    setLmuLaunchDialogOpen(true);
    setLmuLaunchPreflight(null);
    setLmuVirtualHealth(null);
    setLmuProfileReadiness(null);
    try {
      const selectedPreset = snapshot.companionLaunchPresets.find(
        (preset) => preset.id === selectedLmuLaunchPresetId,
      );
      const [preflight, session, history, virtualHealth, profileReadiness] =
        await Promise.all([
          invoke<LmuLaunchPreflight>("lmu_launch_preflight", {
            preset: lmuLaunchPreset,
            companionApps: selectedPreset?.companionApps ?? null,
          }),
          invoke<LmuLaunchSessionStatus>("lmu_launch_session_status"),
          invoke<LmuSessionSummary[]>("lmu_session_history"),
          snapshot.inputMode === "virtual"
            ? invoke<StartupHealth>("startup_health")
            : Promise.resolve(null),
          snapshot.inputMode === "virtual" && selected && !routing.active
            ? invoke<VirtualProfileReadiness>("virtual_profile_readiness", {
                profileId: selected.id,
              })
            : Promise.resolve(null),
        ]);
      setLmuLaunchPreflight(preflight);
      setLmuSession(session);
      setLmuSessionHistory(history);
      setLmuVirtualHealth(virtualHealth);
      setLmuProfileReadiness(profileReadiness);
    } catch (error) {
      setNotice(String(error));
    }
  };

  useEffect(() => {
    if (snapshot.activeWorkspaceKind !== "le_mans_ultimate") return;
    const refreshSession = () =>
      void invoke<LmuLaunchSessionStatus>("lmu_launch_session_status")
        .then(setLmuSession)
        .catch(() => undefined);
    refreshSession();
    const interval = window.setInterval(refreshSession, 1_000);
    return () => window.clearInterval(interval);
  }, [snapshot.activeWorkspaceKind]);
  useEffect(() => {
    if (lmuSession.phase !== "finished") return;
    void invoke<LmuSessionSummary[]>("lmu_session_history")
      .then(setLmuSessionHistory)
      .catch(() => undefined);
  }, [lmuSession.phase, lmuSession.lastSummary?.endedAtMs]);

  const selectLmuLaunchPreset = (presetId: string) => {
    const preset = snapshot.companionLaunchPresets.find(
      (candidate) => candidate.id === presetId,
    );
    setSelectedLmuLaunchPresetId(preset?.id ?? null);
    if (preset) setLmuLaunchPreset(preset.launchMode);
  };

  const checkStartupHealth = async () => {
    setStartupHealthLoading(true);
    try {
      setStartupHealth(await invoke<StartupHealth>("startup_health"));
    } catch (error) {
      setStartupHealth({
        level: "error",
        title: "Virtual input check failed",
        message: String(error),
        buttonCount: null,
      });
    } finally {
      setStartupHealthLoading(false);
    }
  };
  useEffect(() => {
    if (page !== "home" || snapshot.inputMode !== "virtual") {
      setStartupHealth(null);
      return;
    }
    void checkStartupHealth();
  }, [
    page,
    snapshot.inputMode,
    snapshot.activeWorkspaceId,
    snapshot.profiles.length,
    routing.active,
    routing.profileId,
  ]);

  const confirmVirtualReadiness = async (profile: Profile) => {
    const readiness = await invoke<VirtualProfileReadiness>(
      "virtual_profile_readiness",
      { profileId: profile.id },
    );
    if (readiness.mappingCount === 0 && readiness.encoderCount === 0) {
      await interactionConfirmation.requestConfirmation({
        title: "This profile is not ready",
        description:
          readiness.warnings[0] ?? "This profile has no virtual mappings.",
        confirmLabel: "Got it",
        hideCancel: true,
      });
      return false;
    }
    if (!readiness.warnings.length) return true;
    return interactionConfirmation.requestConfirmation({
      title: `Start ${profile.name} with missing devices?`,
      description: `${readiness.warnings.join(" ")} You can continue, but controls from unavailable devices will not work.`,
      confirmLabel: "Start anyway",
    });
  };

  async function confirmLmuFileWrite(action: string) {
    const status = await invoke<LmuRuntimeStatus>("lmu_runtime_status");
    if (!status.running) return false;
    const process = status.processName ? ` (${status.processName})` : "";
    return (await interactionConfirmation.requestConfirmation({
      title: "Le Mans Ultimate is running",
      description: `Le Mans Ultimate is currently running${process}. ${action} LMU may overwrite the change when it exits, and bindings are not hot-reloaded. Close LMU first for the safest result.`,
      confirmLabel: "Continue anyway",
    }))
      ? true
      : null;
  }

  const activate = (profile: Profile) =>
    withBusy(async () => {
      setSelectedId(profile.id);
      if (snapshot.inputMode === "virtual") {
        if (!(await confirmVirtualReadiness(profile))) {
          setNotice(`Live remapping for ${profile.name} was not started.`);
          return;
        }
        setNotice(`Starting live remapping for ${profile.name}…`);
        setRouting(
          await invoke<VirtualRoutingStatus>("start_virtual_routing", {
            profileId: profile.id,
          }),
        );
        setNotice(`${profile.name} is now remapping live.`);
      } else {
        const allowWhileLmuRunning = await confirmLmuFileWrite(
          `Preparing ${profile.name} will replace the live direct input.json file.`,
        );
        if (allowWhileLmuRunning === null) {
          setNotice("Profile activation cancelled. No LMU files were changed.");
          return;
        }
        setNotice(`Preparing ${profile.name}…`);
        await invoke("activate_profile", {
          profileId: profile.id,
          allowWhileLmuRunning,
        });
        await refresh();
        setNotice(`${profile.name} is ready for the next LMU launch.`);
      }
    });
  const changeInputMode = (inputMode: InputMode) => {
    if (inputMode === snapshot.inputMode) return;
    void withBusy(async () => {
      await invoke("set_input_mode", { inputMode });
      setSnapshot((current) => ({ ...current, inputMode }));
      if (inputMode === "legacy") {
        setRouting(
          await invoke<VirtualRoutingStatus>("virtual_routing_status"),
        );
      }
      setNotice(
        inputMode === "virtual"
          ? "Virtual Input selected. Choose a mapped profile to start live remapping."
          : "Legacy JSON selected. Live remapping stopped and all virtual buttons were released.",
      );
    });
  };
  const changeWorkspace = async (workspaceId: string) => {
    if (workspaceId === snapshot.activeWorkspaceId) return;
    if (
      (gameSettingsDirty || profileDocumentDirty) &&
      !(await interactionConfirmation.requestConfirmation({
        title: "Switch workspaces and discard changes?",
        description:
          "The unsaved LMU profile or game-setting changes in this workspace will be lost.",
        confirmLabel: "Switch workspace",
        danger: true,
      }))
    )
      return;
    const workspace = snapshot.workspaces.find(
      (candidate) => candidate.id === workspaceId,
    );
    void withBusy(async () => {
      await invoke("set_active_workspace", { workspaceId });
      setSelectedId(null);
      setProfileDocument(null);
      setProfileDocumentBaseline(null);
      setGameSettings(null);
      setGameSettingsBaseline(null);
      if (
        page === "game" ||
        (page === "automatic" && workspace?.kind === "generic")
      )
        setPage("home");
      await refresh();
      setNotice(
        `${workspace?.name ?? "Workspace"} selected. Live remapping was stopped safely.`,
      );
    });
  };
  const createWorkspace = async (name: string) => {
    setBusy(true);
    try {
      await invoke<Workspace>("create_workspace", { name });
      setSelectedId(null);
      setProfileDocument(null);
      setProfileDocumentBaseline(null);
      setGameSettings(null);
      setGameSettingsBaseline(null);
      setPage("home");
      await refresh();
      setNotice(
        `${name.trim()} created. Add a profile or register its virtual actions.`,
      );
    } catch (error) {
      setNotice(String(error));
      throw error;
    } finally {
      setBusy(false);
    }
  };
  const renameWorkspace = async (workspaceId: string, name: string) => {
    setBusy(true);
    try {
      await invoke<Workspace>("rename_workspace", { workspaceId, name });
      await refresh();
      setNotice(`Workspace renamed to ${name.trim()}.`);
    } catch (error) {
      setNotice(String(error));
      throw error;
    } finally {
      setBusy(false);
    }
  };
  const deleteWorkspace = async (workspace: Workspace) => {
    setBusy(true);
    try {
      await invoke("delete_workspace", { workspaceId: workspace.id });
      setSelectedId(null);
      setPage("home");
      await refresh();
      setNotice(`${workspace.name} deleted.`);
    } catch (error) {
      setNotice(String(error));
      throw error;
    } finally {
      setBusy(false);
    }
  };
  const stopLiveRouting = () =>
    withBusy(async () => {
      setRouting(await invoke<VirtualRoutingStatus>("stop_virtual_routing"));
      setNotice("Live remapping disabled and all virtual buttons released.");
    });
  const changeAutoProfileSelection = (enabled: boolean) =>
    withBusy(async () => {
      setAutoProfileSelection(
        await invoke<AutoProfileSelectionStatus>("set_auto_profile_selection", {
          enabled,
        }),
      );
      setNotice(
        enabled
          ? snapshot.activeWorkspaceKind === "assetto_corsa"
            ? "Automatic profile selection enabled. Waiting for Assetto Corsa to confirm a car and its tags."
            : "Automatic profile selection enabled. Waiting for LMU to confirm a class."
          : "Automatic profile selection disabled. The current live profile is unchanged.",
      );
    });
  const resumeAutoProfileSelection = () =>
    withBusy(async () => {
      setAutoProfileSelection(
        await invoke<AutoProfileSelectionStatus>(
          "resume_auto_profile_selection",
        ),
      );
      setNotice("Automatic profile selection resumed.");
    });
  const removeDevice = (profile: Profile, device: Device) =>
    withBusy(async () => {
      const removed = await invoke<number>("remove_profile_device", {
        profileId: profile.id,
        deviceKey: device.key,
      });
      await refresh();
      setNotice(
        `${device.name} and ${removed} binding${removed === 1 ? "" : "s"} removed. Activate the profile again to apply it to LMU.`,
      );
    });
  const saveCategories = (
    profile: Profile,
    profileName: string,
    classTags: string[],
    customTags: string[],
  ) =>
    withBusy(async () => {
      if (profileName.trim() !== profile.name) {
        await invoke("rename_profile", {
          profileId: profile.id,
          name: profileName,
        });
      }
      await invoke("set_profile_categories", {
        profileId: profile.id,
        classTags,
        customTags,
      });
      await refresh();
      setNotice(`${profileName.trim()} details updated.`);
    });
  const createWheel = (profile: Profile, brand: string, name: string) =>
    withBusy(async () => {
      const wheelId = await invoke<string>("create_wheel", {
        brand: brand || null,
        name,
      });
      await invoke("assign_profile_wheel", {
        profileId: profile.id,
        wheelId,
      });
      await refresh();
      setNotice(
        `${[brand, name].filter(Boolean).join(" ")} added to your wheel library.`,
      );
    });
  const assignWheel = (profile: Profile, wheel: Wheel | null) =>
    withBusy(async () => {
      await invoke("assign_profile_wheel", {
        profileId: profile.id,
        wheelId: wheel?.id ?? null,
      });
      await refresh();
      setNotice(
        wheel
          ? `${wheel.name} assigned to ${profile.name}.`
          : `Wheel removed from ${profile.name}.`,
      );
    });
  const createLibraryWheel = (brand: string, name: string) =>
    withBusy(async () => {
      await invoke("create_wheel", { brand: brand || null, name });
      await refresh();
      setNotice(
        `${[brand, name].filter(Boolean).join(" ")} added to your wheel library.`,
      );
    });
  const updateLibraryWheel = (wheel: Wheel, brand: string, name: string) =>
    withBusy(async () => {
      await invoke("update_wheel", {
        wheelId: wheel.id,
        brand: brand || null,
        name,
      });
      await refresh();
      setNotice(`${name.trim()} updated.`);
    });
  const deleteLibraryWheel = (wheel: Wheel) =>
    withBusy(async () => {
      await invoke("delete_wheel", { wheelId: wheel.id });
      await refresh();
      setNotice(`${wheel.name} deleted from the wheel library.`);
    });
  const saveLibraryWheelImage = (wheel: Wheel, file: File) =>
    withBusy(async () => {
      if (file.size > 8 * 1024 * 1024)
        throw new Error("Wheel images must be 8 MB or smaller.");
      await invoke("save_wheel_library_image", {
        wheelId: wheel.id,
        imageBytes: Array.from(new Uint8Array(await file.arrayBuffer())),
      });
      setWheelImageRevision((revision) => revision + 1);
      await refresh();
      setNotice(`${wheel.name} image updated for every linked profile.`);
    });
  const removeLibraryWheelImage = (wheel: Wheel) =>
    withBusy(async () => {
      await invoke("remove_wheel_library_image", { wheelId: wheel.id });
      setWheelImageRevision((revision) => revision + 1);
      await refresh();
      setNotice(`${wheel.name} image removed.`);
    });
  const importPreset = (file: File) =>
    withBusy(async () => {
      setNotice(`Importing ${file.name}…`);
      await invoke("import_profile", {
        name: file.name,
        contents: Array.from(new Uint8Array(await file.arrayBuffer())),
      });
      await refresh();
      setNotice(`${file.name} imported.`);
    });
  const captureProfile = (name: string) =>
    withBusy(async () => {
      await invoke("capture_profile", { name });
      await refresh();
      setNotice(`${name.trim()} captured from LMU.`);
    });
  const createVirtualProfile = (name: string) =>
    withBusy(async () => {
      await invoke("create_virtual_profile", { name });
      await refresh();
      setNotice(`${name.trim()} created in this workspace.`);
    });
  const updateProfile = (profile: Profile) =>
    withBusy(async () => {
      await invoke("update_profile", { profileId: profile.id });
      await refresh();
      setNotice(
        `${profile.name} updated from LMU. The previous version was backed up.`,
      );
    });
  const duplicateProfile = (profile: Profile) =>
    withBusy(async () => {
      const duplicate = await invoke<{ id: string; name: string }>(
        "duplicate_profile",
        { profileId: profile.id },
      );
      await refresh();
      setSelectedId(duplicate.id);
      setNotice(`${duplicate.name} created from ${profile.name}.`);
    });
  const deleteProfile = (profile: Profile) =>
    withBusy(async () => {
      await invoke("delete_profile", { profileId: profile.id });
      await refresh();
      setNotice(`${profile.name} deleted.`);
    });
  const revealProfiles = async () => {
    try {
      await invoke("reveal_profiles");
      setNotice("Opened the managed profiles folder.");
    } catch (error) {
      setNotice(String(error));
    }
  };
  const clearBinding = (profile: Profile, binding: Binding) =>
    withBusy(async () => {
      await invoke("clear_profile_binding", {
        profileId: profile.id,
        action: binding.action,
        alternate: binding.alternate,
      });
      await Promise.all([
        refresh(),
        loadBindings(profile),
        loadProfileDocument(profile),
      ]);
      setNotice(
        `${binding.alternate ? "Alternate " : ""}${binding.action} binding cleared. A backup was created.`,
      );
    });
  const assignBinding = (
    profile: Profile,
    action: string,
    alternate: boolean,
    candidate: BindingAssignmentCandidate,
  ) =>
    withBusy(async () => {
      await invoke("assign_profile_binding", {
        profileId: profile.id,
        action,
        alternate,
        deviceKey: candidate.deviceKey,
        inputId: candidate.inputId,
      });
      await Promise.all([
        refresh(),
        loadBindings(profile),
        loadProfileDocument(profile),
      ]);
      setNotice(
        `${alternate ? "Alternate " : ""}${action} assigned to ${candidate.control}. A backup was created.`,
      );
    });
  const saveFontScale = (scale: number) =>
    withBusy(async () => {
      await invoke("set_ui_font_scale", { scale });
      setSnapshot((current) => ({ ...current, uiFontScale: scale }));
      setNotice(`Text size set to ${Math.round(scale * 100)}%.`);
    });
  const setClassicProfileLayout = (enabled: boolean) =>
    withBusy(async () => {
      await invoke("set_classic_profile_layout", { enabled });
      setSnapshot((current) => ({
        ...current,
        classicProfileLayout: enabled,
      }));
      setNotice(
        enabled
          ? "Classic profile sidebar enabled."
          : "Image-led profile garage enabled.",
      );
    });
  const setVirtualAutoStart = (enabled: boolean) =>
    withBusy(async () => {
      await invoke("set_virtual_auto_start", { enabled });
      setSnapshot((current) => ({
        ...current,
        autoStartVirtualProfile: enabled,
      }));
      setNotice(
        enabled
          ? "The last live profile will start automatically with Pivot."
          : "Automatic live-profile startup disabled.",
      );
    });
  const setStartupPreferences = (
    startOnBoot: boolean,
    startMinimized: boolean,
    crashRestartAttempts: number,
  ) =>
    withBusy(async () => {
      await invoke("set_startup_preferences", {
        startOnBoot,
        startMinimized,
        crashRestartAttempts,
      });
      setSnapshot((current) => ({
        ...current,
        startOnBoot,
        startMinimized,
        crashRestartAttempts,
      }));
      setNotice("Windows startup and crash recovery settings saved.");
    });
  const saveAssettoCorsaPath = (path: string) =>
    withBusy(async () => {
      await invoke("set_assetto_corsa_path", { path });
      setSnapshot((current) => ({
        ...current,
        assettoCorsaPath: path.trim(),
      }));
      setNotice("Assetto Corsa installation folder saved.");
    });
  const saveAppSettings = (
    configPath: string,
    settingsPath: string,
    companionApps: CompanionApp[],
    launchMode: "desktop" | "vr",
  ) =>
    (async () => {
      try {
        await invoke("save_app_settings", {
          lmuConfigPath: configPath,
          lmuSettingsPath: settingsPath,
          companionApps,
          launchMode,
        });
        setSnapshot((current) => ({
          ...current,
          lmuConfigPath: configPath.trim(),
          lmuSettingsPath: settingsPath.trim(),
          companionApps,
          lmuLaunchMode: launchMode,
        }));
        setGameSettings(null);
        setGameSettingsBaseline(null);
        setNotice("Settings saved automatically.");
      } catch (error) {
        setNotice(String(error));
        throw error;
      }
    })();
  const saveLaunchPresets = async (presets: CompanionLaunchPreset[]) => {
    try {
      await invoke("save_companion_launch_presets", { presets });
      setSnapshot((current) => ({
        ...current,
        companionLaunchPresets: presets,
      }));
      setNotice("Launch presets saved.");
    } catch (error) {
      setNotice(String(error));
      throw error;
    }
  };
  const setProfileHotkey = (profile: Profile, slot: number | null) =>
    withBusy(async () => {
      await invoke("set_profile_hotkey", { profileId: profile.id, slot });
      await refresh();
      setNotice(
        slot
          ? `${profile.name} assigned to Ctrl Alt ${slot}.`
          : `${profile.name} shortcut removed.`,
      );
    });
  const createLaunchOption = async (
    configPath: string,
    settingsPath: string,
    companionApps: CompanionApp[],
    launchMode: "desktop" | "vr",
  ) => {
    try {
      await invoke("save_app_settings", {
        lmuConfigPath: configPath,
        lmuSettingsPath: settingsPath,
        companionApps,
        launchMode,
      });
      const option = await invoke<string>("companion_launch_option");
      await refresh();
      setNotice("Steam launch option regenerated.");
      return option;
    } catch (error) {
      setNotice(String(error));
      return null;
    }
  };
  const browseForPath = async (
    kind:
      | "bindings"
      | "settings"
      | "executable"
      | "assetto_corsa_folder"
      | "pivot_export"
      | "pivot_import",
    initialPath?: string,
  ) => {
    try {
      return await invoke<string | null>("pick_file", { kind, initialPath });
    } catch (error) {
      setNotice(String(error));
      return null;
    }
  };
  const saveGameSettings = () =>
    withBusy(async () => {
      if (!gameSettings) return;
      const allowWhileLmuRunning = await confirmLmuFileWrite(
        "Saving Settings.JSON writes directly to LMU's live settings file.",
      );
      if (allowWhileLmuRunning === null) {
        setNotice("Settings save cancelled. No LMU files were changed.");
        return;
      }
      await invoke("save_game_settings", {
        document: gameSettings,
        allowWhileLmuRunning,
      });
      setGameSettingsBaseline(structuredClone(gameSettings));
      setNotice("Settings.JSON saved. A recovery backup was created.");
    });
  const saveProfileDocument = (activate: boolean) =>
    withBusy(async () => {
      if (!selected || !profileDocument) return;
      const allowWhileLmuRunning = activate
        ? await confirmLmuFileWrite(
            `Saving and preparing ${selected.name} will replace the live direct input.json file.`,
          )
        : false;
      if (allowWhileLmuRunning === null) {
        setNotice("Profile preparation cancelled. No LMU files were changed.");
        return;
      }
      await invoke("save_profile_document", {
        profileId: selected.id,
        document: profileDocument,
        activate,
        allowWhileLmuRunning,
      });
      setProfileDocumentBaseline(structuredClone(profileDocument));
      await refresh();
      setNotice(
        activate
          ? `${selected.name} saved and prepared for the next LMU launch.`
          : `${selected.name} saved. A recovery backup was created.`,
      );
    });
  const exitConfirmation: Confirmation | null = exitRequested
    ? {
        title: "Exit Pivot?",
        description: [
          routing.active
            ? "Live remapping will stop and every virtual button will be released."
            : "Pivot will stop running in the notification area.",
          gameSettingsDirty || profileDocumentDirty
            ? "Your unsaved editor changes will be discarded."
            : "",
        ]
          .filter(Boolean)
          .join(" "),
        confirmLabel: "Exit Pivot",
        danger: true,
        onConfirm: () => {
          setExitRequested(false);
          void invoke("exit_app").catch((error) => setNotice(String(error)));
        },
      }
    : null;
  const updateConfirmation: Confirmation | null = updateInstallRequested
    ? {
        title: `Install Pivot ${updater.state.availableVersion ?? "update"}?`,
        description: [
          "Pivot will download the signed Windows installer, verify it, and restart after installation.",
          routing.active
            ? "Live remapping will stop and every virtual button will be released immediately before installation."
            : "Your profiles and settings will remain in place.",
        ].join(" "),
        confirmLabel: "Download and install",
        onConfirm: () => {
          setUpdateInstallRequested(false);
          void updater.installUpdate();
        },
      }
    : null;
  const updateBusy =
    updater.state.phase === "downloading" ||
    updater.state.phase === "installing";
  const visibleConfirmation =
    exitConfirmation ??
    updateConfirmation ??
    interactionConfirmation.confirmation;
  const visibleConfirmationBusy = exitConfirmation
    ? busy
    : updateConfirmation
      ? updateBusy
      : false;

  return (
    <div className="window-shell">
      <TitleBar
        onError={setNotice}
        onExit={() => setExitRequested(true)}
        remappingVisible={snapshot.inputMode === "virtual"}
        remappingActive={snapshot.inputMode === "virtual" && routing.active}
        remappingProfile={routing.active ? routing.profileName : selected?.name}
        canEnableRemapping={Boolean(selected)}
        busy={busy}
        onEnableRemapping={() => {
          if (selected) void activate(selected);
        }}
        onDisableRemapping={() => void stopLiveRouting()}
        lmuLauncherVisible={snapshot.activeWorkspaceKind === "le_mans_ultimate"}
        lmuSessionActive={
          lmuSession.phase === "starting" || lmuSession.phase === "running"
        }
        onLaunchLmu={() => void reviewLmuLaunch()}
      />
      {lmuLaunchDialogOpen && (
        <LmuLaunchDialog
          presetName={
            snapshot.companionLaunchPresets.find(
              (preset) => preset.id === selectedLmuLaunchPresetId,
            )?.name ?? "Custom"
          }
          mode={lmuLaunchPreset}
          profileName={selected?.name ?? null}
          remappingActive={routing.active}
          autoEnableRemapping={Boolean(
            snapshot.companionLaunchPresets.find(
              (preset) => preset.id === selectedLmuLaunchPresetId,
            )?.autoEnableRemapping,
          )}
          preflight={lmuLaunchPreflight}
          virtualHealth={lmuVirtualHealth}
          profileReadiness={lmuProfileReadiness}
          session={lmuSession}
          history={lmuSessionHistory}
          busy={busy}
          onClose={() => setLmuLaunchDialogOpen(false)}
          onLaunch={() => void launchLmu()}
        />
      )}
      <div className="app-shell">
        <Sidebar
          page={page}
          profileCount={snapshot.profiles.length}
          workspaces={snapshot.workspaces}
          activeWorkspaceId={snapshot.activeWorkspaceId}
          activeWorkspaceKind={snapshot.activeWorkspaceKind}
          busy={busy}
          update={updater.state}
          onWorkspaceChange={changeWorkspace}
          onWorkspaceCreate={createWorkspace}
          onWorkspaceRename={renameWorkspace}
          onWorkspaceDelete={deleteWorkspace}
          onNavigate={navigate}
          onReviewUpdate={reviewUpdate}
          onExit={() => setExitRequested(true)}
        />
        <main>
          <header className="topbar">
            <div>
              <span className="eyebrow">
                {activeWorkspace?.name ?? "Pivot"}
              </span>
              <h1>{pageTitle(page)}</h1>
            </div>
            <div className="top-actions">
              {snapshot.inputMode === "virtual" &&
                routing.active &&
                autoProfileSelection.enabled &&
                autoProfileSelection.paused && (
                  <button
                    type="button"
                    className="ghost live-routing-resume"
                    disabled={busy}
                    onClick={() => void resumeAutoProfileSelection()}
                  >
                    <RefreshCw size={15} /> Resume auto
                  </button>
                )}
              <button
                type="button"
                className="ghost"
                onClick={() => setSwitcherOpen(true)}
              >
                <Search size={17} /> Search <kbd>Ctrl K</kbd>
              </button>
            </div>
          </header>
          <div
            className={
              page === "profiles" ? "content content-fixed" : "content"
            }
          >
            <PageErrorBoundary resetKey={page}>
              {page === "home" && snapshot.inputMode === "virtual" && (
                <StartupHealthBanner
                  health={startupHealth}
                  loading={startupHealthLoading}
                  onRefresh={() => void checkStartupHealth()}
                />
              )}
              {page === "home" &&
                snapshot.activeWorkspaceKind === "le_mans_ultimate" && (
                  <OverviewPage
                    active={active}
                    activeDirty={visibleActiveDirty}
                    selected={selected}
                    wheelImageUrl={wheelImageUrl}
                    wheelImageRevision={wheelImageRevision}
                    profiles={snapshot.profiles}
                    busy={busy}
                    inputMode={snapshot.inputMode}
                    routing={routing}
                    carContext={carContext}
                    autoProfileSelection={autoProfileSelection}
                    launchPresets={snapshot.companionLaunchPresets}
                    selectedLaunchPresetId={selectedLmuLaunchPresetId}
                    launchMode={lmuLaunchPreset}
                    launchSessionActive={
                      lmuSession.phase === "starting" ||
                      lmuSession.phase === "running"
                    }
                    onSetAutoProfileSelection={changeAutoProfileSelection}
                    onResumeAutoProfileSelection={resumeAutoProfileSelection}
                    onLaunchPresetSelect={selectLmuLaunchPreset}
                    onLaunchModeChange={(mode) => {
                      setLmuLaunchPreset(mode);
                      setSelectedLmuLaunchPresetId(null);
                    }}
                    onReviewLaunch={() => void reviewLmuLaunch()}
                    onDismissDirty={() =>
                      setDismissedDirtyProfileId(active?.id ?? null)
                    }
                    onNavigate={navigate}
                    onActivate={activate}
                    onUpdate={updateProfile}
                  />
                )}
              {page === "home" &&
                snapshot.activeWorkspaceKind !== "le_mans_ultimate" &&
                activeWorkspace && (
                  <WorkspaceOverviewPage
                    workspace={activeWorkspace}
                    profiles={snapshot.profiles}
                    routing={routing}
                    carContext={acCarContext}
                    autoProfileSelection={autoProfileSelection}
                    busy={busy}
                    onSetAutoProfileSelection={changeAutoProfileSelection}
                    onResumeAutoProfileSelection={resumeAutoProfileSelection}
                    onNavigate={navigate}
                  />
                )}
              {page === "profiles" && (
                <ProfilesPage
                  profiles={snapshot.profiles}
                  wheels={snapshot.wheels}
                  selected={selected}
                  wheelImageRevision={wheelImageRevision}
                  activeId={snapshot.activeProfile}
                  activeDirty={visibleActiveDirty}
                  selectedId={selectedId}
                  query={query}
                  busy={busy}
                  inputMode={snapshot.inputMode}
                  routing={routing}
                  onDismissDirty={() =>
                    setDismissedDirtyProfileId(active?.id ?? null)
                  }
                  loading={loading}
                  classicLayout={snapshot.classicProfileLayout}
                  setQuery={setQuery}
                  setSelectedId={selectProfile}
                  onActivate={activate}
                  detailTab={profileDetailTab}
                  onDetailTabChange={changeProfileDetailTab}
                  onImport={importPreset}
                  onCapture={captureProfile}
                  onCreateVirtual={createVirtualProfile}
                  onUpdate={updateProfile}
                  onDuplicate={duplicateProfile}
                  onDelete={deleteProfile}
                  onReveal={revealProfiles}
                  onRemoveDevice={removeDevice}
                  onSaveCategories={saveCategories}
                  onCreateWheel={createWheel}
                  onAssignWheel={assignWheel}
                  onNotice={setNotice}
                  onOpenVirtualInput={() => navigate("virtual")}
                  workspaceKind={snapshot.activeWorkspaceKind}
                  bindings={bindings}
                  profileDocument={profileDocument}
                  profileDocumentBaseline={profileDocumentBaseline}
                  profileDocumentLoading={profileDocumentLoading}
                  onClearBinding={clearBinding}
                  onAssignBinding={assignBinding}
                  onProfileDocumentChange={setProfileDocument}
                  onSaveProfileDocument={saveProfileDocument}
                />
              )}
              {page === "automatic" && (
                <AutomaticSelectionPage
                  profiles={snapshot.profiles}
                  workspaceKind={snapshot.activeWorkspaceKind}
                  inputMode={snapshot.inputMode}
                  status={autoProfileSelection}
                  busy={busy}
                  wheelImageRevision={wheelImageRevision}
                  onSetEnabled={changeAutoProfileSelection}
                  onResume={resumeAutoProfileSelection}
                  onNotice={setNotice}
                  onChanged={refresh}
                />
              )}
              {page === "wheels" && (
                <WheelsPage
                  wheels={snapshot.wheels}
                  profiles={snapshot.profiles}
                  busy={busy}
                  imageRevision={wheelImageRevision}
                  onCreate={createLibraryWheel}
                  onUpdate={updateLibraryWheel}
                  onDelete={deleteLibraryWheel}
                  onSaveImage={saveLibraryWheelImage}
                  onRemoveImage={removeLibraryWheelImage}
                />
              )}
              {page === "virtual" && (
                <VirtualInputPage
                  busy={busy}
                  inputMode={snapshot.inputMode}
                  profiles={snapshot.profiles}
                  onNotice={setNotice}
                  onOpenProfiles={() => navigate("profiles")}
                  workspaceKind={snapshot.activeWorkspaceKind}
                />
              )}
              {page === "game" && (
                <GameSettingsPage
                  document={gameSettings}
                  baseline={gameSettingsBaseline}
                  loading={gameSettingsLoading}
                  busy={busy}
                  onChange={setGameSettings}
                  onReload={() => void loadGameSettings()}
                  onSave={saveGameSettings}
                />
              )}
              {page === "settings" && (
                <SettingsPage
                  fontScale={snapshot.uiFontScale}
                  classicProfileLayout={snapshot.classicProfileLayout}
                  busy={busy}
                  profiles={snapshot.profiles}
                  configPath={snapshot.lmuConfigPath}
                  settingsPath={snapshot.lmuSettingsPath}
                  assettoCorsaPath={snapshot.assettoCorsaPath}
                  companionApps={snapshot.companionApps}
                  launchPresets={snapshot.companionLaunchPresets}
                  launchMode={snapshot.lmuLaunchMode}
                  autoStartVirtualProfile={snapshot.autoStartVirtualProfile}
                  startOnBoot={snapshot.startOnBoot}
                  startMinimized={snapshot.startMinimized}
                  crashRestartAttempts={snapshot.crashRestartAttempts}
                  inputMode={snapshot.inputMode}
                  workspaceKind={snapshot.activeWorkspaceKind}
                  appUpdate={updater.state}
                  onSaveFontScale={saveFontScale}
                  onSetClassicProfileLayout={setClassicProfileLayout}
                  onSetVirtualAutoStart={setVirtualAutoStart}
                  onSetStartupPreferences={setStartupPreferences}
                  onInputModeChange={changeInputMode}
                  onSaveAssettoCorsaPath={saveAssettoCorsaPath}
                  onSaveSettings={saveAppSettings}
                  onSaveLaunchPresets={saveLaunchPresets}
                  onSetHotkey={setProfileHotkey}
                  onCheckForUpdates={() => void updater.checkForUpdates()}
                  onRequestUpdateInstall={() => setUpdateInstallRequested(true)}
                  onCreateLaunchOption={createLaunchOption}
                  onBrowse={browseForPath}
                />
              )}
              {page === "help" && (
                <HelpPage
                  inputMode={snapshot.inputMode}
                  onNavigate={navigate}
                />
              )}
            </PageErrorBoundary>
          </div>
          <footer>
            <span className="status-dot" />
            {notice}
            <span className="footer-rule" />
            <span>Changes are backed up automatically</span>
          </footer>
        </main>
      </div>
      {switcherOpen && (
        <QuickProfileSwitcher
          profiles={snapshot.profiles}
          activeId={
            snapshot.inputMode === "virtual"
              ? routing.profileId
              : snapshot.activeProfile
          }
          inputMode={snapshot.inputMode}
          busy={busy}
          imageRevision={wheelImageRevision}
          onClose={() => setSwitcherOpen(false)}
          onActivate={activate}
        />
      )}
      {whatsNewOpen && bundledRelease && updater.state.currentVersion && (
        <UpdateDialog
          kind="whats-new"
          version={updater.state.currentVersion}
          release={bundledRelease}
          onClose={dismissWhatsNew}
        />
      )}
      {!whatsNewOpen && updateDialogOpen && updater.state.availableVersion && (
        <UpdateDialog
          kind="available"
          version={updater.state.availableVersion}
          notes={updater.state.notes}
          publishedAt={updater.state.publishedAt}
          busy={updateBusy}
          onClose={() => setUpdateDialogOpen(false)}
          onInstall={() => {
            setUpdateDialogOpen(false);
            setUpdateInstallRequested(true);
          }}
        />
      )}
      <ConfirmDialog
        confirmation={visibleConfirmation}
        busy={visibleConfirmationBusy}
        onClose={() => {
          setExitRequested(false);
          setUpdateInstallRequested(false);
          interactionConfirmation.closeConfirmation();
        }}
      />
    </div>
  );
}

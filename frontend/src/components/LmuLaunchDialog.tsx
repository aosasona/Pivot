import { AlertTriangle, Check, Clock3, Play, X } from "lucide-react";
import { useEffect } from "react";
import type {
  LmuLaunchPreflight,
  LmuLaunchSessionStatus,
  LmuSessionSummary,
  StartupHealth,
  VirtualProfileReadiness,
} from "../models";

export function LmuLaunchDialog({
  presetName,
  mode,
  profileName,
  remappingActive,
  autoEnableRemapping,
  preflight,
  virtualHealth,
  profileReadiness,
  session,
  history,
  busy,
  onClose,
  onLaunch,
}: {
  presetName: string;
  mode: "desktop" | "open_xr" | "steam_vr";
  profileName: string | null;
  remappingActive: boolean;
  autoEnableRemapping: boolean;
  preflight: LmuLaunchPreflight | null;
  virtualHealth: StartupHealth | null;
  profileReadiness: VirtualProfileReadiness | null;
  session: LmuLaunchSessionStatus;
  history: LmuSessionSummary[];
  busy: boolean;
  onClose: () => void;
  onLaunch: () => void;
}) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !busy) onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [busy, onClose]);

  const active = session.phase === "starting" || session.phase === "running";
  const lastSummary = session.lastSummary ?? history[0] ?? null;
  return (
    <div
      className="dialog-backdrop lmu-launch-dialog-backdrop"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <section
        className="lmu-launch-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="lmu-launch-title"
        onPointerDown={(event) => event.stopPropagation()}
      >
        <button className="dialog-close" aria-label="Close" onClick={onClose}>
          <X />
        </button>
        <header>
          <span className="eyebrow">
            {active ? "LMU launcher" : "Race Ready check"}
          </span>
          <h2 id="lmu-launch-title">
            {active ? "Session in progress" : `Ready for ${presetName}`}
          </h2>
          <p>
            {active
              ? `${session.profileName ?? "No routed profile"} · ${formatDuration(session.elapsedSeconds)}`
              : `${modeLabel(mode)} · ${profileName ?? "No profile selected"}`}
          </p>
        </header>

        {active ? (
          <div className="lmu-session-live">
            <div>
              <span className="status-dot" />
              <strong>
                {session.phase === "starting"
                  ? "Starting LMU"
                  : "LMU is running"}
              </strong>
            </div>
            <dl>
              <div>
                <dt>Preset</dt>
                <dd>{session.presetName}</dd>
              </div>
              <div>
                <dt>Companions started</dt>
                <dd>{session.companions.join(", ") || "None"}</dd>
              </div>
              <div>
                <dt>Elapsed</dt>
                <dd>{formatDuration(session.elapsedSeconds)}</dd>
              </div>
            </dl>
          </div>
        ) : (
          <>
            <div className="lmu-preflight-grid">
              {virtualHealth && (
                <PreflightLine
                  ready={virtualHealth.level === "ready"}
                  label="Virtual controller"
                  detail={virtualHealth.title}
                />
              )}
              <PreflightLine
                ready={Boolean(profileName)}
                label="Selected profile"
                detail={profileName ?? "Choose a profile before launching"}
              />
              {profileReadiness && (
                <PreflightLine
                  ready={profileReadiness.warnings.length === 0}
                  label="Profile controls"
                  detail={
                    profileReadiness.warnings[0] ??
                    `${profileReadiness.mappingCount} button mappings · ${profileReadiness.encoderCount} encoders · all devices detected`
                  }
                />
              )}
              <PreflightLine
                ready={Boolean(preflight?.launcherReady)}
                label="LMU protected launcher"
                detail={preflight?.launcherReady ? "Ready" : "Not found"}
              />
              <PreflightLine
                ready={
                  remappingActive ||
                  (autoEnableRemapping && Boolean(profileName))
                }
                label="Live remapping"
                detail={
                  remappingActive
                    ? "Active"
                    : autoEnableRemapping && profileName
                      ? "Will start with this preset"
                      : autoEnableRemapping
                        ? "No profile selected"
                        : "Not enabled by this preset"
                }
              />
              {preflight?.apps.map((app) => (
                <PreflightLine
                  key={app.name}
                  ready
                  label={app.name}
                  detail={
                    app.alreadyRunning
                      ? "Already running — Pivot will leave it open"
                      : app.closeWithLmu
                        ? app.forceCloseWithLmu
                          ? "Start · close after LMU · force if needed"
                          : "Start · close after LMU"
                        : "Start · leave open"
                  }
                />
              ))}
              {preflight?.skippedCompanions.map((name) => (
                <PreflightLine
                  key={name}
                  ready={false}
                  label={name}
                  detail="Not configured — skipped"
                />
              ))}
            </div>
            {preflight?.lmuRunning && (
              <div className="lmu-launch-warning">
                <AlertTriangle /> LMU is already running, so another session
                cannot be launched.
              </div>
            )}
            {virtualHealth?.level === "error" && (
              <div className="lmu-launch-warning">
                <AlertTriangle /> {virtualHealth.message}
              </div>
            )}
          </>
        )}

        {!active && lastSummary && (
          <section className="lmu-last-session">
            <div className="lmu-last-session-heading">
              <div>
                <span className="eyebrow">Post-session diagnostics</span>
                <strong>Last LMU session</strong>
              </div>
              <span>
                {lastSummary.presetName} ·{" "}
                {formatDuration(lastSummary.durationSeconds)}
              </span>
            </div>
            <dl>
              <div>
                <dt>Profile</dt>
                <dd>
                  {lastSummary.routingProfileName ??
                    lastSummary.profileName ??
                    "No routed profile"}
                </dd>
              </div>
              <div>
                <dt>Inputs routed</dt>
                <dd>{lastSummary.routedEventCount.toLocaleString()}</dd>
              </div>
              <div>
                <dt>Companions</dt>
                <dd>{lastSummary.companions.join(", ") || "None"}</dd>
              </div>
              <div>
                <dt>Cleanup</dt>
                <dd>
                  {lastSummary.cleanupResults.join(" · ") ||
                    "No managed apps to close"}
                </dd>
              </div>
            </dl>
            {lastSummary.routingWarnings.length > 0 ? (
              <div className="lmu-session-diagnostic-warning">
                <AlertTriangle /> {lastSummary.routingWarnings.join(" ")}
              </div>
            ) : (
              <div className="lmu-session-diagnostic-ok">
                <Check /> No routing interruption was detected.
              </div>
            )}
          </section>
        )}

        {!active && history.length > 1 && (
          <details className="lmu-session-history">
            <summary>Recent sessions ({history.length})</summary>
            {history.slice(0, 5).map((entry) => (
              <div key={`${entry.endedAtMs}-${entry.presetName}`}>
                <Clock3 />
                <span>{new Date(entry.endedAtMs).toLocaleString()}</span>
                <strong>{entry.presetName}</strong>
                <small>{formatDuration(entry.durationSeconds)}</small>
              </div>
            ))}
          </details>
        )}

        <footer>
          <button
            type="button"
            className="secondary"
            disabled={busy}
            onClick={onClose}
          >
            Close
          </button>
          {!active && (
            <button
              type="button"
              className="primary"
              disabled={
                busy || !preflight?.launcherReady || preflight.lmuRunning
              }
              onClick={onLaunch}
            >
              <Play /> {busy ? "Launching…" : "Launch LMU"}
            </button>
          )}
        </footer>
      </section>
    </div>
  );
}

function PreflightLine({
  ready,
  label,
  detail,
}: {
  ready: boolean;
  label: string;
  detail: string;
}) {
  return (
    <div className={ready ? "ready" : "warning"}>
      <span>{ready ? <Check /> : <AlertTriangle />}</span>
      <strong>{label}</strong>
      <small>{detail}</small>
    </div>
  );
}

function modeLabel(mode: "desktop" | "open_xr" | "steam_vr") {
  return mode === "open_xr"
    ? "OpenXR"
    : mode === "steam_vr"
      ? "SteamVR"
      : "Desktop";
}

function formatDuration(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const remaining = seconds % 60;
  return hours
    ? `${hours}h ${minutes}m`
    : minutes
      ? `${minutes}m ${remaining}s`
      : `${remaining}s`;
}

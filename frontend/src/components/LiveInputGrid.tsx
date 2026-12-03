import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Gamepad2, Save, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { findControlLabel } from "../lib/controlLabels";
import type {
  LiveInputDevice,
  LiveInputEvent,
  WheelControlLabel,
} from "../models";

type SelectedControl = Pick<
  LiveInputEvent,
  "deviceId" | "deviceName" | "buttonId"
>;

export function LiveInputGrid({
  wheelId,
  labels,
  onLabelsChange,
}: {
  wheelId: string | null;
  labels: WheelControlLabel[];
  onLabelsChange: (labels: WheelControlLabel[]) => void;
}) {
  const monitorId = useRef(
    Date.now() * 1000 + Math.floor(Math.random() * 1000),
  );
  const labelsRef = useRef(labels);
  const [devices, setDevices] = useState<LiveInputDevice[]>([]);
  const [pressed, setPressed] = useState<Record<string, number[]>>({});
  const [latest, setLatest] = useState<LiveInputEvent | null>(null);
  const [selected, setSelected] = useState<SelectedControl | null>(null);
  const [draftLabel, setDraftLabel] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    labelsRef.current = labels;
  }, [labels]);

  useEffect(() => {
    setSelected(null);
    setDraftLabel("");
  }, [wheelId]);

  useEffect(() => {
    let mounted = true;
    const subscriptions = Promise.all([
      listen<LiveInputEvent>("live-input-event", ({ payload }) => {
        if (!mounted) return;
        setLatest(payload);
        if (payload.pressed) {
          setSelected(payload);
          setDraftLabel(
            findControlLabel(
              labelsRef.current,
              payload.deviceId,
              payload.buttonId,
            ) ?? "",
          );
        }
        setPressed((current) => {
          const buttons = new Set(current[payload.deviceId] ?? []);
          if (payload.pressed) buttons.add(payload.buttonId);
          else buttons.delete(payload.buttonId);
          return { ...current, [payload.deviceId]: [...buttons] };
        });
      }),
      listen<LiveInputDevice[]>("live-input-devices", ({ payload }) => {
        if (mounted) setDevices(payload);
      }),
      listen<string>("live-input-error", ({ payload }) => {
        if (mounted) setError(payload);
      }),
    ]);

    void subscriptions.then(() =>
      invoke<LiveInputDevice[]>("start_live_input_monitor", {
        monitorId: monitorId.current,
      })
        .then((value) => {
          if (mounted) setDevices(value);
        })
        .catch((reason) => {
          if (mounted) setError(String(reason));
        }),
    );

    return () => {
      mounted = false;
      void subscriptions.then((unlisten) =>
        unlisten.forEach((remove) => remove()),
      );
      void invoke("stop_live_input_monitor", {
        monitorId: monitorId.current,
      });
    };
  }, []);

  const selectControl = (control: SelectedControl) => {
    setSelected(control);
    setDraftLabel(
      findControlLabel(labels, control.deviceId, control.buttonId) ?? "",
    );
  };

  const saveLabel = async (label: string | null = draftLabel) => {
    if (!wheelId || !selected) return;
    setSaving(true);
    setError(null);
    try {
      const next = await invoke<WheelControlLabel[]>(
        "set_wheel_control_label",
        {
          wheelId,
          deviceId: selected.deviceId,
          physicalButton: selected.buttonId,
          label: label?.trim() || null,
        },
      );
      onLabelsChange(next);
      setDraftLabel(label?.trim() ?? "");
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <aside className="live-input-rail" aria-label="Live controller inputs">
      <header>
        <span>
          <Gamepad2 />
          <strong>Live inputs</strong>
        </span>
        <small>Always listening</small>
      </header>
      {error && <p className="live-input-error">{error}</p>}
      {!error && !devices.length && (
        <div className="live-input-empty">
          <Gamepad2 />
          <span>
            <strong>No controller found</strong>
            <small>Connect a DirectInput wheel or controller.</small>
          </span>
        </div>
      )}
      <div className="live-input-devices">
        {devices.map((device) => {
          const held = new Set(pressed[device.deviceId] ?? []);
          const buttonCount = Math.max(
            device.buttonCount,
            latest?.deviceId === device.deviceId ? latest.buttonId : 0,
          );
          return (
            <section key={device.deviceId}>
              <div className="live-input-device-heading">
                <strong>{device.deviceName}</strong>
                <small>{buttonCount} buttons</small>
              </div>
              <div className="live-input-button-grid">
                {Array.from(
                  { length: buttonCount },
                  (_, index) => index + 1,
                ).map((button) => (
                  <button
                    type="button"
                    className={[
                      held.has(button) ? "pressed" : "",
                      latest?.deviceId === device.deviceId &&
                      latest.buttonId === button
                        ? "latest"
                        : "",
                      selected?.deviceId === device.deviceId &&
                      selected.buttonId === button
                        ? "selected"
                        : "",
                      findControlLabel(labels, device.deviceId, button)
                        ? "labelled"
                        : "",
                    ]
                      .filter(Boolean)
                      .join(" ")}
                    key={button}
                    title={
                      findControlLabel(labels, device.deviceId, button)
                        ? `${findControlLabel(labels, device.deviceId, button)} — ${device.deviceName} · Button ${button}`
                        : `${device.deviceName} · Button ${button}`
                    }
                    onClick={() =>
                      selectControl({
                        deviceId: device.deviceId,
                        deviceName: device.deviceName,
                        buttonId: button,
                      })
                    }
                  >
                    {button}
                  </button>
                ))}
              </div>
            </section>
          );
        })}
      </div>
      {selected && (
        <form
          className="live-input-label-editor"
          onSubmit={(event) => {
            event.preventDefault();
            void saveLabel();
          }}
        >
          <label>
            <span>
              Name {selected.deviceName} button {selected.buttonId}
            </span>
            <input
              value={draftLabel}
              maxLength={60}
              disabled={!wheelId || saving}
              placeholder={
                wheelId ? "e.g. Radio encoder" : "Assign a wheel first"
              }
              onChange={(event) => setDraftLabel(event.target.value)}
            />
          </label>
          <div>
            {!!findControlLabel(
              labels,
              selected.deviceId,
              selected.buttonId,
            ) && (
              <button
                type="button"
                className="ghost compact"
                disabled={!wheelId || saving}
                title="Remove this control name"
                onClick={() => void saveLabel(null)}
              >
                <X /> Clear
              </button>
            )}
            <button
              type="submit"
              className="primary compact"
              disabled={!wheelId || saving || !draftLabel.trim()}
            >
              <Save /> Save name
            </button>
          </div>
          {!wheelId && (
            <small>
              Assign this profile to a wheel before naming controls.
            </small>
          )}
        </form>
      )}
      {latest && (
        <footer>
          <span className={latest.pressed ? "pressed" : ""} />
          <div>
            <strong>
              {findControlLabel(labels, latest.deviceId, latest.buttonId)
                ? findControlLabel(labels, latest.deviceId, latest.buttonId)
                : `Button ${latest.buttonId}`}
            </strong>
            <small>
              {latest.deviceName}
              {findControlLabel(labels, latest.deviceId, latest.buttonId)
                ? ` · Button ${latest.buttonId}`
                : ""}
            </small>
          </div>
        </footer>
      )}
    </aside>
  );
}

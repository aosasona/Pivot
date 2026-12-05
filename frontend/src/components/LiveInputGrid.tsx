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
  const [deviceFilter, setDeviceFilter] = useState("all");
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
    if (
      deviceFilter !== "all" &&
      !devices.some((device) => device.deviceId === deviceFilter)
    ) {
      setDeviceFilter("all");
    }
  }, [deviceFilter, devices]);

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

  const visibleDevices =
    deviceFilter === "all"
      ? devices
      : devices.filter((device) => device.deviceId === deviceFilter);
  const namedControlCount = labels.filter((label) =>
    devices.some((device) => device.deviceId === label.deviceId),
  ).length;

  return (
    <aside className="live-input-rail" aria-label="Live controller inputs">
      <header>
        <span className="live-input-title">
          <Gamepad2 />
          <span>
            <strong>Input monitor</strong>
            <small>Press a control to identify or name it</small>
          </span>
        </span>
        <span className="live-input-listening">
          <i /> Live
        </span>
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
      {!!devices.length && (
        <div className="live-input-filter">
          <label>
            <span>Device</span>
            <select
              value={deviceFilter}
              onChange={(event) => setDeviceFilter(event.target.value)}
            >
              <option value="all">All connected devices</option>
              {devices.map((device) => (
                <option value={device.deviceId} key={device.deviceId}>
                  {device.deviceName}
                </option>
              ))}
            </select>
          </label>
          <span>
            {devices.length} connected · {namedControlCount} named
          </span>
        </div>
      )}
      <div className="live-input-devices">
        {visibleDevices.map((device) => {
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
                    <span>{button}</span>
                    {findControlLabel(labels, device.deviceId, button) && (
                      <i aria-hidden="true" />
                    )}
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
          <div className="live-input-selection">
            <span>Selected control</span>
            <strong>Button {selected.buttonId}</strong>
            <small>{selected.deviceName}</small>
          </div>
          <label>
            <span>Control name</span>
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
            <small>Last input</small>
            <strong>
              {findControlLabel(labels, latest.deviceId, latest.buttonId)
                ? findControlLabel(labels, latest.deviceId, latest.buttonId)
                : `Button ${latest.buttonId}`}
            </strong>
            <small className="live-input-identity">
              {latest.deviceName}
              {findControlLabel(labels, latest.deviceId, latest.buttonId)
                ? ` · Button ${latest.buttonId}`
                : ""}
            </small>
          </div>
          <em className={latest.pressed ? "pressed" : ""}>
            {latest.pressed ? "Pressed" : "Released"}
          </em>
        </footer>
      )}
    </aside>
  );
}

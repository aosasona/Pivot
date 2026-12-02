import type { WheelControlLabel } from "../models";

export function findControlLabel(
  labels: WheelControlLabel[],
  deviceId: string,
  physicalButton: number,
) {
  return (
    labels.find(
      (entry) =>
        entry.deviceId === deviceId && entry.physicalButton === physicalButton,
    )?.label ?? null
  );
}

export function describePhysicalControl(
  labels: WheelControlLabel[],
  deviceId: string,
  deviceName: string,
  physicalButton: number,
) {
  const label = findControlLabel(labels, deviceId, physicalButton);
  const identity = `${deviceName || "Physical controller"} · Button ${physicalButton}`;
  return label ? `${label} · ${identity}` : identity;
}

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
  return label ?? describePhysicalControlIdentity(deviceName, physicalButton);
}

export function describePhysicalControlIdentity(
  deviceName: string,
  physicalButton: number,
) {
  return `${deviceName || "Physical controller"} · Button ${physicalButton}`;
}

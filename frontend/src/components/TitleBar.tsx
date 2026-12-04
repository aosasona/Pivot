import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Play, Square, X } from "lucide-react";

export function TitleBar({
  onError,
  onExit,
  remappingVisible,
  remappingActive,
  remappingProfile,
  canEnableRemapping,
  busy,
  onEnableRemapping,
  onDisableRemapping,
}: {
  onError: (message: string) => void;
  onExit: () => void;
  remappingVisible: boolean;
  remappingActive: boolean;
  remappingProfile?: string | null;
  canEnableRemapping: boolean;
  busy: boolean;
  onEnableRemapping: () => void;
  onDisableRemapping: () => void;
}) {
  const run = (action: () => Promise<void>) =>
    void action().catch((error) =>
      onError(`Window action failed: ${String(error)}`),
    );
  return (
    <div
      className="titlebar"
      data-tauri-drag-region
      onMouseDown={(event) => {
        if (
          event.button === 0 &&
          !(event.target as HTMLElement).closest("button")
        )
          run(() => getCurrentWindow().startDragging());
      }}
    >
      <div className="titlebar-sidebar-extension" data-tauri-drag-region />
      <div className="titlebar-actions">
        {remappingVisible && (
          <button
            type="button"
            className={`titlebar-routing-toggle ${remappingActive ? "stop" : "start"}`}
            disabled={busy || (!remappingActive && !canEnableRemapping)}
            title={
              remappingActive
                ? remappingProfile
                  ? `Stop live remapping for ${remappingProfile}`
                  : "Stop live remapping and release every virtual output"
                : remappingProfile
                  ? `Start live remapping for ${remappingProfile}`
                  : "Select a profile before enabling live remapping"
            }
            onClick={
              remappingActive ? onDisableRemapping : onEnableRemapping
            }
          >
            {remappingActive ? <Square /> : <Play />}
            <span>
              {remappingActive ? "Disable remapping" : "Enable remapping"}
            </span>
          </button>
        )}
        <div className="window-controls">
          <button
            aria-label="Minimize"
            onClick={() => run(() => getCurrentWindow().minimize())}
          >
            <Minus />
          </button>
          <button
            className="close"
            aria-label="Hide to notification area"
            title="Hide to notification area · Right-click to exit"
            onClick={() => run(() => getCurrentWindow().close())}
            onContextMenu={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onExit();
            }}
          >
            <X />
          </button>
        </div>
      </div>
    </div>
  );
}

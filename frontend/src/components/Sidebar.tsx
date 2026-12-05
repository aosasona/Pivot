import {
  Gamepad2,
  Disc3,
  LayoutDashboard,
  CircleHelp,
  Download,
  LoaderCircle,
  Power,
  Settings,
  Sparkles,
  Workflow,
  Wrench,
} from "lucide-react";
import type { AppUpdateState } from "../hooks/useAppUpdater";
import type { Page } from "../models";
import type { Workspace } from "../models";
import { WorkspaceSwitcher } from "./WorkspaceSwitcher";

const sections = [
  {
    label: "Workspace",
    items: [
      ["home", "Overview", LayoutDashboard],
      ["profiles", "Profiles", Gamepad2],
      ["automatic", "Auto switch", Sparkles],
    ],
  },
  {
    label: "Setup",
    items: [
      ["wheels", "Devices", Disc3],
      ["virtual", "Virtual input", Workflow],
      ["game", "LMU settings", Wrench],
    ],
  },
] as const;

export function Sidebar({
  page,
  profileCount,
  workspaces,
  activeWorkspaceId,
  activeWorkspaceKind,
  busy,
  update,
  onWorkspaceChange,
  onWorkspaceCreate,
  onWorkspaceRename,
  onWorkspaceDelete,
  onNavigate,
  onReviewUpdate,
  onExit,
}: {
  page: Page;
  profileCount: number;
  workspaces: Workspace[];
  activeWorkspaceId: string;
  activeWorkspaceKind: Workspace["kind"];
  busy: boolean;
  update: AppUpdateState;
  onWorkspaceChange: (workspaceId: string) => void;
  onWorkspaceCreate: (name: string) => Promise<void>;
  onWorkspaceRename: (workspaceId: string, name: string) => Promise<void>;
  onWorkspaceDelete: (workspace: Workspace) => Promise<void>;
  onNavigate: (page: Page) => void;
  onReviewUpdate: () => void;
  onExit: () => void;
}) {
  return (
    <aside className="sidebar">
      <WorkspaceSwitcher
        workspaces={workspaces}
        activeId={activeWorkspaceId}
        busy={busy}
        onChange={onWorkspaceChange}
        onCreate={onWorkspaceCreate}
        onRename={onWorkspaceRename}
        onDelete={onWorkspaceDelete}
      />
      <nav>
        {sections.map((section) => {
          const visible = section.items.filter(
            ([id]) =>
              (id !== "game" || activeWorkspaceKind === "le_mans_ultimate") &&
              (id !== "automatic" || activeWorkspaceKind !== "generic"),
          );
          if (visible.length === 0) return null;
          return (
            <div className="nav-section" key={section.label}>
              <span className="nav-label">{section.label}</span>
              {visible.map(([id, label, Icon]) => (
                <button
                  className={page === id ? "nav-item active" : "nav-item"}
                  onClick={() => onNavigate(id)}
                  key={id}
                >
                  <Icon size={18} strokeWidth={1.8} />
                  <span>{label}</span>
                  {id === "profiles" && <em>{profileCount}</em>}
                </button>
              ))}
            </div>
          );
        })}
      </nav>
      <div className="sidebar-foot">
        {(update.phase === "available" ||
          update.phase === "downloading" ||
          update.phase === "installing") && (
          <button className="nav-item sidebar-update" onClick={onReviewUpdate}>
            {update.phase === "available" ? (
              <Download size={18} strokeWidth={1.8} />
            ) : (
              <LoaderCircle className="spin" size={18} strokeWidth={1.8} />
            )}
            <span>
              {update.phase === "available"
                ? "Update available"
                : update.phase === "downloading"
                  ? "Downloading update"
                  : "Installing update"}
            </span>
            {update.availableVersion && <em>{update.availableVersion}</em>}
          </button>
        )}
        <button
          className={page === "help" ? "nav-item active" : "nav-item"}
          onClick={() => onNavigate("help")}
        >
          <CircleHelp size={18} strokeWidth={1.8} />
          <span>Help & setup</span>
        </button>
        <button
          className={page === "settings" ? "nav-item active" : "nav-item"}
          onClick={() => onNavigate("settings")}
        >
          <Settings size={18} strokeWidth={1.8} />
          <span>Settings</span>
        </button>
        <button className="nav-item app-exit" onClick={onExit}>
          <Power size={18} strokeWidth={1.8} />
          <span>Exit Pivot</span>
        </button>
      </div>
    </aside>
  );
}

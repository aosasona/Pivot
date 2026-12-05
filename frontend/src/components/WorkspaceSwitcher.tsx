import {
  Check,
  ChevronDown,
  Flag,
  FolderKanban,
  Gauge,
  Pencil,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Workspace } from "../models";
import { ConfirmDialog, type Confirmation } from "./ConfirmDialog";

export function WorkspaceSwitcher({
  workspaces,
  activeId,
  busy,
  onChange,
  onCreate,
  onRename,
  onDelete,
}: {
  workspaces: Workspace[];
  activeId: string;
  busy: boolean;
  onChange: (workspaceId: string) => void;
  onCreate: (name: string) => Promise<void>;
  onRename: (workspaceId: string, name: string) => Promise<void>;
  onDelete: (workspace: Workspace) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [editor, setEditor] = useState<Workspace | "new" | null>(null);
  const [name, setName] = useState("");
  const [editorError, setEditorError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const active =
    workspaces.find((workspace) => workspace.id === activeId) ?? workspaces[0];

  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent | KeyboardEvent) => {
      if (event instanceof KeyboardEvent && event.key === "Escape") {
        setOpen(false);
        return;
      }
      if (
        event instanceof PointerEvent &&
        !root.current?.contains(event.target as Node)
      ) {
        setOpen(false);
      }
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("keydown", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("keydown", close);
    };
  }, [open]);

  if (!active) return null;

  const openEditor = (workspace: Workspace | "new") => {
    setOpen(false);
    setEditor(workspace);
    setName(workspace === "new" ? "" : workspace.name);
    setEditorError(null);
  };

  const save = async () => {
    if (!name.trim() || saving) return;
    setSaving(true);
    try {
      if (editor === "new") await onCreate(name);
      else if (editor) await onRename(editor.id, name);
      setEditor(null);
    } catch (error) {
      setEditorError(String(error));
    } finally {
      setSaving(false);
    }
  };

  const workspaceIcon = (workspace: Workspace) => {
    if (workspace.kind === "assetto_corsa") return <Gauge />;
    if (workspace.kind === "generic") return <FolderKanban />;
    return <Flag />;
  };

  return (
    <div className="workspace-switcher" ref={root}>
      <button
        type="button"
        className={
          open
            ? "workspace-switcher-trigger open"
            : "workspace-switcher-trigger"
        }
        aria-haspopup="listbox"
        aria-expanded={open}
        disabled={busy}
        onClick={() => setOpen((current) => !current)}
      >
        <span className="workspace-switcher-icon">{workspaceIcon(active)}</span>
        <span className="workspace-switcher-copy">
          <small>Current workspace</small>
          <strong>{active.name}</strong>
        </span>
        <ChevronDown />
      </button>
      {open && (
        <div className="workspace-switcher-menu" role="listbox">
          <span>Switch workspace</span>
          {workspaces.map((workspace) => (
            <div className="workspace-switcher-option" key={workspace.id}>
              <button
                type="button"
                role="option"
                aria-selected={workspace.id === active.id}
                className={workspace.id === active.id ? "active" : ""}
                onClick={() => {
                  setOpen(false);
                  if (workspace.id !== active.id) onChange(workspace.id);
                }}
              >
                <span>{workspaceIcon(workspace)}</span>
                <strong>{workspace.name}</strong>
                {workspace.id === active.id && <Check />}
              </button>
              {workspace.kind === "generic" && (
                <span className="workspace-switcher-option-actions">
                  <button
                    type="button"
                    aria-label={`Rename ${workspace.name}`}
                    title="Rename workspace"
                    onClick={() => openEditor(workspace)}
                  >
                    <Pencil />
                  </button>
                  <button
                    type="button"
                    aria-label={`Delete ${workspace.name}`}
                    title="Delete workspace"
                    onClick={() => {
                      setOpen(false);
                      setConfirmation({
                        title: `Delete ${workspace.name}?`,
                        description:
                          "Only empty custom workspaces can be deleted. Built-in workspaces, shared wheels, and profiles elsewhere are not affected.",
                        confirmLabel: "Delete workspace",
                        danger: true,
                        onConfirm: () => {
                          void onDelete(workspace)
                            .then(() => setConfirmation(null))
                            .catch(() => setConfirmation(null));
                        },
                      });
                    }}
                  >
                    <Trash2 />
                  </button>
                </span>
              )}
            </div>
          ))}
          <button
            type="button"
            className="workspace-switcher-add"
            onClick={() => openEditor("new")}
          >
            <Plus /> <strong>New workspace</strong>
          </button>
        </div>
      )}
      {editor && (
        <div
          className="dialog-backdrop"
          role="presentation"
          onPointerDown={(event) => {
            if (event.target === event.currentTarget && !saving)
              setEditor(null);
          }}
        >
          <form
            className="workspace-editor-dialog"
            onSubmit={(event) => {
              event.preventDefault();
              void save();
            }}
          >
            <button
              type="button"
              className="dialog-close"
              aria-label="Close"
              disabled={saving}
              onClick={() => setEditor(null)}
            >
              <X />
            </button>
            <span className="eyebrow">Custom workspace</span>
            <h2>{editor === "new" ? "New workspace" : "Rename workspace"}</h2>
            <p>
              Keep profiles and virtual actions for another simulator or app in
              their own workspace.
            </p>
            <label>
              <span>Name</span>
              <input
                autoFocus
                maxLength={80}
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="e.g. RaceLab"
              />
            </label>
            {editorError && (
              <div className="workspace-editor-error">{editorError}</div>
            )}
            <footer>
              <button
                type="button"
                className="secondary"
                disabled={saving}
                onClick={() => setEditor(null)}
              >
                Cancel
              </button>
              <button
                type="submit"
                className="primary"
                disabled={saving || !name.trim()}
              >
                {editor === "new" ? "Create workspace" : "Save name"}
              </button>
            </footer>
          </form>
        </div>
      )}
      <ConfirmDialog
        confirmation={confirmation}
        busy={busy}
        onClose={() => setConfirmation(null)}
      />
    </div>
  );
}

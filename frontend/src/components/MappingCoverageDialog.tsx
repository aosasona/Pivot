import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Check, LoaderCircle, Search, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type {
  Profile,
  VirtualAction,
  VirtualEncoderGroup,
  VirtualProfileMapping,
} from "../models";

type ProfileCoverage = {
  profile: Profile;
  assignments: Map<string, string[]>;
};

function controlName(mapping: VirtualProfileMapping) {
  const parts = [
    ...mapping.modifiers.map(
      (modifier) => `${modifier.deviceName} B${modifier.physicalButton + 1}`,
    ),
    `${mapping.deviceName} B${mapping.physicalButton + 1}`,
  ];
  return parts.join(" + ");
}

function addAssignment(
  assignments: Map<string, string[]>,
  action: string,
  control: string,
) {
  const current = assignments.get(action) ?? [];
  if (!current.includes(control)) current.push(control);
  assignments.set(action, current);
}

function matchesSearch(value: string, query: string) {
  const normalized = value.toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((token) => normalized.includes(token));
}

export function MappingCoverageDialog({
  profiles,
  onClose,
}: {
  profiles: Profile[];
  onClose: () => void;
}) {
  const [coverage, setCoverage] = useState<ProfileCoverage[]>([]);
  const [layout, setLayout] = useState<VirtualAction[]>([]);
  const [query, setQuery] = useState("");
  const [onlyGaps, setOnlyGaps] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  useEffect(() => {
    let cancelled = false;
    void Promise.all([
      invoke<VirtualAction[]>("saved_virtual_layout"),
      Promise.all(
        profiles.map(async (profile) => {
          const [mappings, encoders] = await Promise.all([
            invoke<VirtualProfileMapping[]>("virtual_profile_mapping", {
              profileId: profile.id,
            }),
            invoke<VirtualEncoderGroup[]>("virtual_profile_encoder_groups", {
              profileId: profile.id,
            }),
          ]);
          const assignments = new Map<string, string[]>();
          for (const mapping of mappings) {
            const control = controlName(mapping);
            addAssignment(assignments, mapping.logicalAction, control);
            if (mapping.hold)
              addAssignment(
                assignments,
                mapping.hold.logicalAction,
                `${control} · hold`,
              );
          }
          for (const encoder of encoders) {
            for (const mode of encoder.modes) {
              addAssignment(
                assignments,
                mode.clockwiseAction,
                `${encoder.name} · ${mode.name} · increase`,
              );
              addAssignment(
                assignments,
                mode.counterclockwiseAction,
                `${encoder.name} · ${mode.name} · decrease`,
              );
            }
          }
          return { profile, assignments };
        }),
      ),
    ])
      .then(([actions, profileCoverage]) => {
        if (cancelled) return;
        setLayout(actions);
        setCoverage(profileCoverage);
      })
      .catch((reason) => {
        if (!cancelled) setError(String(reason));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [profiles]);

  const actions = useMemo(() => {
    const names = new Set(layout.map((entry) => entry.action));
    for (const profile of coverage)
      for (const action of profile.assignments.keys()) names.add(action);
    return Array.from(names)
      .filter((action) => matchesSearch(action, query))
      .filter(
        (action) =>
          !onlyGaps ||
          coverage.some((profile) => !profile.assignments.has(action)),
      )
      .sort((left, right) => left.localeCompare(right));
  }, [coverage, layout, onlyGaps, query]);

  const fullyCovered = Array.from(
    new Set(layout.map((entry) => entry.action)),
  ).filter((action) =>
    coverage.every((profile) => profile.assignments.has(action)),
  ).length;

  return (
    <div
      className="dialog-backdrop mapping-coverage-backdrop"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <section
        className="mapping-coverage-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="mapping-coverage-title"
        onPointerDown={(event) => event.stopPropagation()}
      >
        <button className="dialog-close" aria-label="Close" onClick={onClose}>
          <X />
        </button>
        <header>
          <span className="eyebrow">Mapping coverage</span>
          <h2 id="mapping-coverage-title">Compare every profile</h2>
          <p>
            See missing actions and controls that intentionally differ between
            your profiles without opening each profile individually.
          </p>
        </header>

        <div className="mapping-coverage-toolbar">
          <label className="search-box">
            <Search />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Search actions"
            />
          </label>
          <label className="mapping-coverage-gaps">
            <input
              type="checkbox"
              checked={onlyGaps}
              onChange={(event) => setOnlyGaps(event.target.checked)}
            />
            <span>Only show gaps</span>
          </label>
          {!loading && !error && (
            <span className="mapping-coverage-summary">
              <Check /> {fullyCovered} actions covered by every profile
            </span>
          )}
        </div>

        {loading ? (
          <div className="mapping-coverage-state">
            <LoaderCircle className="spin" /> Comparing profile mappings…
          </div>
        ) : error ? (
          <div className="mapping-coverage-state error">
            <AlertTriangle /> {error}
          </div>
        ) : (
          <div className="mapping-coverage-table-wrap">
            <table className="mapping-coverage-table">
              <thead>
                <tr>
                  <th>Action</th>
                  {coverage.map(({ profile }) => (
                    <th key={profile.id}>{profile.name}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {actions.map((action) => {
                  const signatures = new Set(
                    coverage
                      .map(({ assignments }) =>
                        (assignments.get(action) ?? []).join(" | "),
                      )
                      .filter(Boolean),
                  );
                  return (
                    <tr key={action}>
                      <th>{action}</th>
                      {coverage.map(({ profile, assignments }) => {
                        const controls = assignments.get(action) ?? [];
                        return (
                          <td
                            className={
                              controls.length
                                ? signatures.size > 1
                                  ? "different"
                                  : "assigned"
                                : "missing"
                            }
                            key={profile.id}
                          >
                            {controls.length ? (
                              controls.map((control) => (
                                <span key={control}>{control}</span>
                              ))
                            ) : (
                              <span>Not mapped</span>
                            )}
                          </td>
                        );
                      })}
                    </tr>
                  );
                })}
              </tbody>
            </table>
            {!actions.length && (
              <div className="mapping-coverage-state">
                No actions match this view.
              </div>
            )}
          </div>
        )}
      </section>
    </div>
  );
}

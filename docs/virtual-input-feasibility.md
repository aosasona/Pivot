# Virtual Input Mode: audit and feasibility gate

Status: **end-to-end Simagic button routing, persisted profile switching, and multi-class driving-session acceptance passed on the recorded setup**
Audit date: 2026-10-11

This document records the repository audit and the evidence required before Pivot can describe Virtual Input Mode as compatible with LMU. The first implementation phase is deliberately isolated from the production UI and persistence model. It does not install a driver, alter LMU files, suppress physical controls, or replace the existing JSON profile-switching workflow.

The stable virtual layout, profile responsibilities, one-time LMU binding setup, and daily workflow are defined in the [Virtual Input profile model](virtual-input-mode.md).

## Repository audit

Pivot currently has one production operating model: a saved profile owns a validated copy of LMU's `direct input.json`, and activating it prepares that file for LMU's next launch. `lmukit-core` validates JSON and creates a timestamped recovery backup before replacing a live configuration. LMU does not hot-reload that file, so the existing restart guidance remains correct.

The current data model already supports the product concepts that should be reused:

- Profiles retain their UUID, name, settings, bindings, reusable `wheel_id`, and independent `class_tags` and `custom_tags`.
- A profile can carry several existing class tags. The built-in UI choices are `LMGT3`, `GTE`, `LMP3`, `LMP2`, `HY`, and `IC`; an empty class list means generic. LMGT3 retains the original persisted `GT3` identifier for compatibility.
- Several profiles can already reference the same reusable wheel, including several profiles for the same class.
- Legacy wheel metadata is migrated additively by matching brand and wheel name. Settings and profile additions use Serde defaults so older JSON remains readable.
- Physical input learning uses Windows `RawGameController`. Each capture listener starts on a fresh OS thread to avoid conflicting with the webview's WinRT apartment mode.

The repository now has an experimental continuous DirectInput press/release monitor, virtual-output backend, stable layout, persisted per-profile button, modifier, and encoder-mode mappings, one global default profile reference per class, manual start/stop or default-based routing, a read-only LMU car-context provider, and default-off debounced automatic class switching. It does not yet have layers or a reliable automatic rim identity provider. The legacy Windows Gaming Input learner remains separate from the DirectInput routing path.

### Existing class IDs and proposed context aliases

The stored IDs are `GT3`, `GTE`, `LMP3`, `LMP2`, `HY`, and `IC`, while the UI presents `GT3` as the technically correct current class name `LMGT3`. A context provider may compare a conservative alias to those IDs, but must not rewrite a profile's stored tags merely because an alias was observed.

| Observed value                                  | Existing class ID | Rule                                                                                     |
| ----------------------------------------------- | ----------------- | ---------------------------------------------------------------------------------------- |
| `GT3`, `LMGT3`                                  | `GT3`             | Presented as `LMGT3`; `GT3` remains the stable stored ID.                                |
| `GTE`                                           | `GTE`             | Kept distinct from GT3 for saved historic/content profiles.                              |
| `LMP3`, `LMP 3`                                 | `LMP3`            | Whitespace-only spelling alias.                                                          |
| `LMP2`, `LMP 2`, `LMP2_ELMS`, `LMP2_WEC`       | `LMP2`            | LMU reports `LMP2_ELMS` for ELMS; `LMP2_WEC` is an explicitly accepted WEC alias.        |
| `HY`, `Hyper`, `Hypercar`                       | `HY`              | LMU reports `Hyper` for the observed Hypercar entry; the others remain accepted aliases. |
| `IC`, `Innovative`, `Innovative Car`            | `IC`              | LMU reports `Innovative` for the Garage 56 Chevrolet Camaro entry.                       |

Matching should be case-insensitive and trim surrounding whitespace. Values such as `LMH`, `LMDh`, `GTP`, manufacturer names, and model identifiers remain **unknown** until actual LMU payloads establish their semantics; they must not be guessed into `HY`. Unknown or ambiguous values never cause an automatic profile change.

### Migration risks and intended boundaries

No persisted schema changes are part of the feasibility spike. Later phases should use additive, defaulted data and keep virtual configuration separate from transient device state:

- automatic defaults are global references keyed by a normalized existing class identifier, not an `is_default` flag on a profile;
- at most one profile may be the default for a class; manual profile selection handles a different attached rim and must take precedence over future automatic selection;
- existing `class_tags` remain authoritative—there will not be a second class-tag system;
- old JSON profiles must never be silently treated as complete virtual mappings;
- virtual button ranges and references must be validated during load/import;
- switching operating modes must release virtual outputs but must not rewrite LMU bindings without the existing explicit, backed-up legacy operation.

## Virtual-device candidate

The initial candidate was the [BrunnerInnovation vJoy fork](https://github.com/BrunnerInnovation/vJoy), used through its documented native interface. Its repository is MIT licensed and describes Windows 10/11 support. Its 2.2.2.0 release states that the driver and installer are Microsoft-attestation signed. The public API exposes acquisition, release, button-count queries, button state, and reset operations; its current public header permits up to 16 devices and 128 buttons per device.

This is a feasibility choice, not an endorsement or compatibility claim. The maintainer describes the fork as sponsored signing work rather than active feature development. Pivot does not redistribute or silently install vJoy in this phase. Installation and device configuration require explicit user action and any administrator consent requested by the driver's installer.

### Recorded vJoy result

The Windows DirectInput gate passed on 2026-10-11. vJoy 2.2.2.0 eventually registered after a prolonged installer flow and reboot. Windows reported the vJoy driver and HID device as healthy, and Pivot acquired device 1 with eight configured buttons. Early visual tests were unreliable: transient pulses were missed in `joy.cpl`, while vJoy's own Feeder left two buttons held after exit. This was not evidence of multi-second vJoy latency.

Pivot's automated verifier subsequently drove each button through the vJoy API and read it back through an independent DirectInput consumer. Button 1 press/release appeared after 1.52/1.49 ms and button 2 after 1.52/1.47 ms. The verifier also confirmed both buttons released after disconnect. This establishes working low-latency DirectInput output and cleanup on this machine.

LMU v1.4200 then detected `vJoy Device` and accepted controlled outputs as `B1` and `B2` for two separate bindings. This establishes that the current LMU build enumerates this vJoy configuration and can learn its button outputs.

The same device was subsequently reconfigured from eight to 128 buttons. DirectInput reported all 128 buttons and LMU's binding listener accepted a controlled 1.5-second button 128 output as `B128`. The capacity change caused Windows/LMU to re-enumerate the changed HID descriptor, leaving the previous eight-button incarnation shown as disconnected and requiring its LMU-side assignments to be registered again. This validates the full vJoy button range in the recorded environment and establishes that the configured capacity should remain fixed after initial setup.

![LMU controls showing vJoy bindings B1 and B2](lmu-vjoy-bindings.png)

The recorded environment was vJoy 2.2.2.0, vJoy device 1 configured with eight buttons, LMU v1.4200, and Windows build 26300.9550 (26H2). The initial binding-capture actions shown above were Time Acceleration (`B1`) and Place Replay Marker (`B2`). Both outputs were released by the probe after a 1.5-second hold.

The end-to-end test used a `SIMAGIC Alpha EVO Wheelbase` exposing 116 DirectInput buttons. Windows Gaming Input did not enumerate the wheelbase, so the probe used the DirectInput source adapter. Physical buttons 1 and 2 produced matched vJoy press/release events, and the user confirmed that LMU responded in a replay through the rebound Driving Cameras (`B1`) and Spectator Cameras (`B2`) actions. Rapid repeated button 2 events were delivered, and the probe cleared all virtual outputs when its bounded run ended. This confirmed the smallest physical-button -> virtual-button -> live LMU action pipeline on this machine.

The production routing path was subsequently validated on 2026-10-11 after enabling buffered DirectInput transitions, moving controller discovery off the latency-sensitive polling loop, enforcing a 32 ms minimum observable vJoy press, and reducing the normal polling interval to 1 ms. The user drove many laps in both LMP2 and LMGT3 with persisted per-profile mappings and reported no missed buttons or shifts. Profile and rim hot-swapping had already been confirmed without rebinding LMU. Steering and force feedback continued through the physical wheelbase during the driving sessions, while Pivot routed buttons only. This is hardware acceptance for the recorded Simagic/vJoy/LMU environment, not a universal guarantee for every controller or Windows installation.

Virtual Input Mode is button-focused with one explicit exception: a profile may capture a firmware-combined physical clutch axis and relay it to one persistent vJoy clutch axis. Steering, throttle, brake, and FFB always remain direct between the physical hardware and LMU. Pivot must not read, transform, suppress, or emit those unrelated axes and must not participate in force-feedback delivery. Clutch combination and bite-point behaviour belong to the wheel software, such as SimPro or SimHub; Pivot only calibrates endpoints and relays the finished signal. Editing LMU's saved FFB configuration values remains an independent legacy profile/settings feature.

Windows `RawGameController` did not enumerate either this vJoy device or the active Simagic wheelbase. That means the existing WGI-based physical-input reader is insufficient for this hardware; the production routing engine uses DirectInput for physical buttons. LMU's successful binding test confirms LMU is not limited to that same enumeration path. One additional inactive/unknown vJoy driver node appeared after reboot, and the difficult installer experience remains a product/distribution concern. Do not weaken Windows security settings. The backend remains explicitly experimental outside the recorded hardware and recovery scope.

[ViGEmBus](https://docs.nefarius.at/projects/ViGEm/End-of-Life/) is not the selected backend: it is retired and emulates a small set of console gamepads rather than a generic high-button-count DirectInput joystick. Writing or bundling a custom kernel driver is outside Pivot's current safety and maintenance boundary.

The adapter is intentionally replaceable. Its contract is limited to connecting, reporting capabilities and identity, setting a button, releasing all buttons, and disconnecting. A mock implementation is used for deterministic tests.

Build the isolated Windows probe from WSL with:

```sh
mise run build-virtual-probe
```

The executable is written to `target/x86_64-pc-windows-msvc/debug/lmukit-virtual-probe.exe`. Run it from Windows PowerShell using its Windows/UNC path:

```powershell
lmukit-virtual-probe.exe list
lmukit-virtual-probe.exe directinput-list
lmukit-virtual-probe.exe pulse 1 1500
lmukit-virtual-probe.exe button 1 1 1500
lmukit-virtual-probe.exe verify 1 1
lmukit-virtual-probe.exe mirror 1 0 30
lmukit-virtual-probe.exe directinput-mirror 1 0 30
```

`list` shows privacy-safe Windows Gaming Input controller metadata and a temporary selection index. `directinput-list` independently enumerates the DirectInput consumer view. `pulse` presses and releases virtual buttons 1 and 2, holding each for 1.5 seconds by default so the state is visible in Windows' controller panel. `button` emits one chosen button for controlled in-game binding tests. `verify` drives buttons 1 and 2 through vJoy and reads every press, release, and final cleanup state back through DirectInput, failing if a transition is not observed within two seconds. `mirror` routes physical buttons 1 and 2 from the selected Windows Gaming Input controller to the same stable virtual outputs for a bounded duration. `directinput-mirror` performs the same bounded test with a physical DirectInput controller and refuses to select vJoy itself as the source. Normal completion and Ctrl+C release every output before disconnecting. Device-instance identifiers are used only in memory to survive Windows Gaming Input enumeration-order changes and are not printed. DirectInput indices are temporary and must be checked immediately before a test. The probe virtualises no axes and never writes LMU configuration.

## LMU compatibility gate

Windows recognising vJoy does **not** prove that LMU will expose or accept it. Before this integration can leave experimental status, a real Windows/LMU test must establish all of the following:

1. Install the signed vJoy release manually and configure device 1 with at least two buttons.
2. Run `lmukit-virtual-probe.exe directinput-list`, locate vJoy's index, then run `lmukit-virtual-probe.exe verify 1 <index>`. Require observed press/release pairs and clean disconnect. `pulse 1 1500` plus Windows controller properties (`joy.cpl`) remains an optional visual check.
3. **Passed on 2026-10-11:** LMU v1.4200 detected `vJoy Device` and registered buttons 1 and 2 as `B1` and `B2`.
4. **Driving route passed on 2026-10-11:** production DirectInput routing was used for many laps in both LMP2 and LMGT3 without a missed button or shift; steering and FFB remained direct and operational.
5. **Restart stability passed on the recorded setup:** Pivot and LMU were restarted across setup and production iterations without recreating vJoy after its final 128-button configuration; the saved bindings remained usable.
6. **Live profile switching passed on 2026-10-11:** persisted LMP2 and LMGT3 mappings and a hot-swapped rim worked through the same virtual device without rebinding or restarting LMU.
7. Confirm that direct physical button bindings can coexist and document how users avoid accidental duplicate bindings. Pivot does not hide or suppress the physical device.

Record the vJoy version, Windows version, LMU version, virtual device ID/button count, and the result of every step. Compatibility may be reported only with the exact tested scope above. Other hardware, driver versions, disconnect/reconnect recovery, and simultaneous identical VID/PID devices still require their own validation.

## LMU car-context investigation

No selected-player vehicle/class REST endpoint has yet been verified from an authoritative LMU schema. LMU's official broadcast-overlay guide documents a local web service on port 6397, but that alone does not establish an endpoint or payload suitable for profile selection. Pivot must not invent one.

The installed LMU v1.4200 build was inspected on 2026-10-11. Its native `Support/SharedMemoryInterface/SharedMemoryInterface.hpp` defines the mapping as `LMU_Data`, with `LMU_Data_HoldEvent` and `LMU_Data_DataEvent` update gates and a separate `LMU_SharedMemoryLockData` lock. It exposes scoring updates containing an array of vehicles; the player entry is identified by `mIsPlayer` and includes `mVehicleName`, `mVehicleClass`, and `mVehFilename`. Session number, game phase, realtime state, and replay control are also present. The observed header SHA-256 values are `a82833d5e9e277a7c3af8802518e35ea62f4ec7c7c7c9083650282e4edf1f8bf` for `SharedMemoryInterface.hpp` and `9b6ee8cf610fa5049b18df580a9a9bc9ebb91346fc466584d576a6442abcf68f` for `InternalsPlugin.hpp`.

This confirms that the older `Local\\LMUSharedMem` assumption is wrong for the installed build and that the player/class fields needed by Pivot exist. The isolated `lmukit-context` reader uses explicit little-endian offsets and bounds/value checks, copies the mapping only while holding LMU's official shared lock, and keeps the proprietary game headers out of the repository.

The first live probe passed on 2026-10-11 against the installed LMU v1.4200 mapping. It read a selected BMW LMGT3 entry, the raw `GT3` class, the stable normalized `GT3` profile identifier, its vehicle identifier, and a confirmed non-realtime session state. This validates the mapping name, 324,820-byte payload layout, lock protocol, player-row selection, and consumed scoring offsets on that build. It does not yet prove behavior across every menu/loading transition or a future game update.

The first automatic-selection hardware pass also succeeded on 2026-10-11: with automatic selection explicitly enabled and global class defaults configured, Pivot detected the running game's class and loaded the expected live setups. This validates the shared-memory-to-class-default-to-live-routing path in the user's installed LMU, Simagic, and vJoy environment. The exact menu/loading/disconnect matrix, manual-override recovery, and behavior after an LMU update remain separate acceptance checks.

The desktop samples the provider off the UI thread every 1.5 seconds, closes the game-owned handles after each observation, retains the last successful result as stale when LMU disappears, and presents vehicle/class/session/source/freshness diagnostics on Overview. The optional selector requires two matching confirmed observations, ignores unknown and stale context, uses only the configured global class default, and holds a manual profile choice for the current class until that class changes or Resume Auto is selected. It changes only the active Virtual Input mapping. Menu/loading/replay/realtime transition behavior remains a hardware acceptance gate; no legacy rFactor 2 plugin installation is required.

## Phased implementation

1. **Feasibility:** isolated vJoy adapter, mock backend, two-button pulse/mirror probe, explicit hardware checklist. No persisted or production-UI changes.
2. **Core routing:** the platform-independent logical-action engine, source-owned outputs, output-range validation, minimum observable button presses, and safe profile-change/shutdown reconciliation are implemented with a mock backend. The profile/settings store preserves optional physical-to-logical mappings and the shared logical-to-virtual layout. The production UI can learn buttons through buffered DirectInput and manually start, stop, or switch a selected profile without changing LMU's JSON. Direct, modifier-combination, persisted profile, hot-swap, and multi-class driving-session routing have been confirmed with the recorded hardware.
3. **Class-aware resolution:** one global profile default per existing class tag, with referential-integrity and conservative legacy wheel-default migration tests.
4. **Advanced controls:** hold modifiers, unified learn-input capture, named digital encoder modes, serialised minimum-duration encoder pulses, and editor conflict diagnostics are implemented. Layers remain.
5. **Verified car context:** the provider, Overview diagnostics, two-observation selector, manual override, and Resume Auto use observed LMU data. Full menu/loading/replay/realtime transition validation and disagreement diagnostics remain.
6. **Rim discovery and polish:** rotating lifecycle logs and a privacy-redacted diagnostics panel/report are implemented. A fuller device inspector, conservative identity providers, setup wizard, latency/recovery diagnostics, and packaging guidance remain.

Each phase must preserve legacy JSON switching and its regression tests. Hardware-dependent gates are reported as manual results, never inferred from compilation or mocks.

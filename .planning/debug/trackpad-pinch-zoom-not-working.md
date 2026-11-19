---
status: investigating
trigger: "trackpad-pinch-zoom-not-working: Trackpad pinch zooms the map view (alongside wheel zoom and drag-pan) in the native tethys-viewer (Rust, eframe/egui) on macOS."
created: 2026-11-18T00:00:00Z
updated: 2026-11-18T00:40:00Z
goal: find_root_cause_only
---

## Current Focus

bug_class: Bohrbug (deterministic per user report: pinch never zooms; wheel/drag always work)
hypothesis: H2 — on this machine (macOS 27.0, winit 0.30.13) a physical pinch never produces egui::Event::Zoom, i.e. NSEventTypeMagnify is not delivered to / not dispatched by winit's view as WindowEvent::PinchGesture. Competing: H3 — Event::Zoom arrives but is masked by concurrent trackpad scroll deltas that Scene(scroll_zooms=true) adds to zoom_delta; H4 — Event::Zoom arrives and zooms (no defect in isolation)
test: Field diagnostic binary (scratchpad pinch-diag, eframe 0.37 same features + identical Scene) that logs (a) raw NSEvent Magnify/Gesture/ScrollWheel via an NSEvent local monitor, (b) egui raw Event::Zoom / MouseWheel, (c) zoom_delta, smooth_scroll_delta, scene_rect changes; user pinches over it
expecting: NSEvent magnify count 0 -> macOS not delivering (H2a); NSEvent magnify > 0 but egui Zoom 0 -> winit drops it (H2b); Zoom > 0 and scene zooms -> H4; Zoom > 0, scene unchanged/odd -> H3
next_action: AWAITING USER (human-action checkpoint). User (1) checks pinch in Preview/Maps, (2) runs /private/tmp/claude-501/-Users-cfanch06-repos-mine-JavaApps-Tethys/524a7ff9-afde-42eb-bd73-1eaf444c4453/scratchpad/pinch-diag-target/release/pinch-diag /private/tmp/claude-501/-Users-cfanch06-repos-mine-JavaApps-Tethys/524a7ff9-afde-42eb-bd73-1eaf444c4453/scratchpad/pinch-diag.log, pinches over the checkerboard, scrolls once, closes the window, and reports the SUMMARY line. Then classify per the decision table below.
diag_decision_table:
  - "Preview/Maps pinch also dead -> system-level macOS gesture fault (environment), not a viewer bug; known workaround: toggle Trackpad > Zoom in or out, or killall Dock"
  - "ns_magnify == 0 (Preview pinch works) -> H2a: AppKit not delivering NSEventTypeMagnify to winit's window on macOS 27 (winit 0.30.13 platform issue)"
  - "ns_magnify > 0, egui_zoom == 0 -> H2b: winit receives magnify but drops it (inspect logged phase values vs winit view.rs:710 `_ => return`)"
  - "egui_zoom > 0, frames_scene_changed_with_zoom > 0 -> H4: pinch path works in a minimal eframe app with identical Scene; look for a tethys-viewer runtime difference (re-test real viewer; compare logs)"
  - "egui_zoom > 0, scene never changed -> H3: Scene gating/interference (check contains_pointer and smooth_scroll fields in the [egui] lines)"
diag_source: "/private/tmp/claude-501/-Users-cfanch06-repos-mine-JavaApps-Tethys/524a7ff9-afde-42eb-bd73-1eaf444c4453/scratchpad/pinch-diag/src/main.rs (eframe 0.37 same features as tethys-viewer, repo Cargo.lock copied; NSEvent local monitor on Magnify|Gesture|ScrollWheel + per-frame egui raw Event::Zoom/MouseWheel, zoom_delta, smooth_scroll_delta, contains_pointer, scene_rect change; SUMMARY line on window close). Rebuild if scratchpad was cleared: CARGO_TARGET_DIR=<dir> cargo build --offline --release" 

## Symptoms

expected: In the tethys-viewer map view, drag pans, mouse wheel zooms, AND a trackpad pinch gesture zooms. (UAT test 2: "drag to pan, zoom with the wheel and a trackpad pinch; zoom far in, then far out and pan")
actual: User reported "Pass, one issue with pinch action isnt working but I am not hugely concerned with that" — drag-pan and wheel zoom work; trackpad pinch does nothing.
errors: None reported
reproduction: UAT test 2. Run `~/.cargo/bin/cargo run --release -p tethys-viewer -- --seed 42 --k 0,0` on macOS, pinch on the trackpad over the map.
started: Discovered during UAT of phase 01.1 (2026-11-18)

## Eliminated

- hypothesis: H1 — egui 0.37 Scene (with the app's exact config: zoom_range 0.05..=64, max_inner_size, scroll_zooms(true), inside CentralPanel) ignores Event::Zoom
  evidence: Headless egui 0.37.0 harness (scratchpad pinch-harness) fed 5 frames of Event::Zoom(1.1) with pointer hovering -> scene_rect went from [0,0]-[512,512] to [7.1,97.0]-[504.9,415.0] (~1.61x zoom-in, = 1.1^5). MouseWheel control also changed scene_rect. egui/Scene layer zooms correctly when Event::Zoom arrives
  timestamp: 2026-11-18T00:20:00Z

- hypothesis: H-env-1 — macOS trackpad "Zoom in or out" (pinch) disabled in System Settings
  evidence: defaults read com.apple.AppleMultitouchTrackpad / com.apple.driver.AppleBluetoothMultitouch.trackpad -> TrackpadPinch = 1 (enabled). macOS 27.0 (26A428)
  timestamp: 2026-11-18T00:22:00Z

## Evidence

- timestamp: 2026-11-18T00:05:00Z
  checked: Phase 0 knowledge base (.planning/debug/knowledge-base.md)
  found: No knowledge base file exists (debug dir was empty)
  implication: No known-pattern candidate; investigate from scratch

- timestamp: 2026-11-18T00:06:00Z
  checked: tethys-viewer/src/app.rs App::map (lines 289-313)
  found: Map uses egui::Scene::new().zoom_range(0.05..=64.0).max_inner_size(size).scroll_zooms(true).show(ui, &mut self.scene_rect, ..). No custom zoom code; no input_mut/consume calls anywhere in tethys-viewer; scene_rect only reset in apply_frame when map size changes (next_scene_rect)
  implication: All pan/zoom is delegated to egui's Scene; the app adds no zoom handling of its own

- timestamp: 2026-11-18T00:07:00Z
  checked: Cargo.lock / tethys-viewer/Cargo.toml
  found: eframe/egui/egui-winit/egui-wgpu 0.37.0, winit 0.30.13; eframe features wgpu, accesskit, clipboard, system_fonts, x11, wayland
  implication: Version set to audit for pinch support

- timestamp: 2026-11-18T00:10:00Z
  checked: egui-0.37.0/src/containers/scene.rs register_pan_and_zoom
  found: Scene reads ui.ctx().input(|i| i.zoom_delta()) (includes pinch Event::Zoom) and, when scroll_zooms is true, ADDS smooth_scroll_delta * scroll_zoom_speed to it; gated on pointer latest_pos Some && resp.contains_pointer()
  implication: On paper Scene supports pinch independent of scroll_zooms

- timestamp: 2026-11-18T00:11:00Z
  checked: egui-0.37.0 InputState::begin_pass / zoom_delta; egui-winit-0.37.0 lib.rs:597; eframe-0.37.0 epi_integration.rs:304; winit-0.30.13 macos/view.rs:703
  found: winit macOS magnifyWithEvent: -> WindowEvent::PinchGesture (phases Began/Changed/Ended/Cancelled; other phases dropped); eframe forwards every WindowEvent to egui_winit; egui-winit maps PinchGesture -> Event::Zoom(exp(delta)); InputState multiplies Event::Zoom into zoom_factor_delta returned by zoom_delta() (unless a multi_touch is active)
  implication: Static reading shows a complete pinch chain macOS -> winit -> egui-winit -> egui -> Scene; need an experiment to find where it breaks

- timestamp: 2026-11-18T00:20:00Z
  checked: Headless egui 0.37.0 harness reproducing App::map Scene config
  found: Event::Zoom(1.1) x5 zooms the scene 1.61x; MouseWheel zooms too
  implication: Fault is NOT in tethys-viewer code or egui's Scene/InputState; it is upstream of egui::Event::Zoom (macOS -> winit PinchGesture -> egui-winit), or the real-world event stream differs (e.g. pinch arrives with interfering scroll events)

- timestamp: 2026-11-18T00:24:00Z
  checked: egui-winit-0.37.0 macos_scroll_momentum.rs (NSEvent local monitor), accesskit_macos-0.27.2 subclass.rs, eframe wgpu_integration.rs on_window_event, egui-winit on_window_event entry
  found: Momentum monitor masks only NSEventMask::ScrollWheel and passes events through; accesskit subclass overrides only superclass/accessibilityChildren/accessibilityFocusedUIElement/accessibilityHitTest:; eframe forwards every WindowEvent unfiltered; winit macOS emits no WindowEvent::Touch (so InputState::multi_touch() cannot shadow zoom_factor_delta)
  implication: No code path found that swallows magnify events; static analysis exhausted -> need a live event log during a physical pinch

- timestamp: 2026-11-18T00:40:00Z
  checked: Built field diagnostic pinch-diag (/private/tmp/claude-501/-Users-cfanch06-repos-mine-JavaApps-Tethys/524a7ff9-afde-42eb-bd73-1eaf444c4453/scratchpad/pinch-diag) against the repo's exact lockfile versions (eframe/egui/egui-winit 0.37.0, winit 0.30.13, accesskit_macos 0.27.2); 4 s smoke run
  found: Builds offline; launches; log shows "NSEvent local monitor installed: true"
  implication: Ready to discriminate H2a/H2b/H3/H4 with one physical pinch; a physical trackpad gesture cannot be produced by the agent (synthesising gesture NSEvents into the user's live session was rejected as intrusive and ambiguous)

## Resolution

root_cause:
fix:
verification:
files_changed: []

# Plan: frame rate while flying and while a world loads

Status: **complete — stopped at 1.0.96 as a stable release; no further work is planned.** P0 landed (bounded `FrameStats`, no `world.fill` counter build, no empty-upload sort); P1 landed (`UPLOAD_SHARE_OF_FRAME` and the `requeue` rate limit; the mesh cap and view-direction ranking deferred with reasons below). The phone then answered every open render question itself: the frame is GPU-bound (13–25 ms of GPU against 5–6 ms of CPU), the `World` pass was 19.07 of a 24.66 ms GPU frame, and rendered pixels were the term that moved — a 50 % resolution scale took `World` to 8.41 of 11.60 ms and the frame to 13.3 ms, so the scale is now a setting the player has (the Recommended tab's resolution card). The draw trials never settled flat (17.3 against 16.4 ms dropped, 9.0 against 12.4 ms kept, 10.6 against 10.9 ms dropped — the same view measured differently run to run) while indirect multi-draws with occlusion culling lost every honest comparison (20.7 against 16.5 ms with 39 % of the solid indices hidden; its one "keep" was a baseline taken while the view changed, fixed in 1.0.95). The last change (1.0.96) therefore removed the trials and every log line they produced — they only ever toggled rendering mid-run and wrote to logcat, and both had answered — leaving the platform's own stable draw path (a call a section on Mali) with manual A/B still available (`horizon-ctl section-draws`, `HORIZON_FLAT_DRAWS`, `HORIZON_GPU_CULL`) and the per-pass timers behind the F3 overlay. P2 items 7 and 8 were never done and are not planned.

## 1. The problem

Players report two slow situations on the Mali-G57 MC2 device:

| Situation | Symptom |
|---|---|
| Flying / elytra, or sprinting across new terrain | frame rate drops below 60 and stays there until the view settles |
| Entering a world, until the view is filled | frame rate is low the whole time the chunks arrive |

"Base" (vanilla) keeps above 60 in both. So the gap is in what this tree does per
frame while terrain is arriving, not in steady-state rendering (steady state was
already brought to vanilla level by the earlier ports).

Two separate causes are suspected, and the plan treats them separately:

1. **Per-frame work nobody reads.** Diagnostics, counters and sample logs that run
   every frame even though no consumer is attached (no control socket, no trace,
   no telemetry consent). This is what the report calls "logging/collecting".
2. **Pacing of terrain while it arrives.** Uploads and mesh jobs are budgeted per
   frame; when the view moves, the budget is what decides whether the frame time
   holds. This is what decides flying frame rate.

## 2. How we measure (before any change)

Every candidate is judged on the same three numbers, taken on the phone:

- **Steady-state FPS** in a settled world (baseline sanity: must not regress).
- **Flying FPS**: same flight path each time, e.g. creative flight in a straight
  line over fresh terrain for 20 s.
- **World-load FPS**: from pressing Play to the view being filled.

Instruments already in the tree:

- `FPS` in the debug overlay, plus the frame-time chart (F3+2).
- `HORIZON_SPIKES=MS` in `horizon-args.txt` → one logcat line per slow frame with
  the spans it spent its time in (`crates/horizon-client-render/src/spans.rs`).
- `HORIZON_STARTUP_TRACE=FILE` → the load timeline, per step
  (`spans::startup`, read by `tools/startup_trace.py`).
- Desktop A/B, where the control socket exists:
  `horizon-ctl fly X1 Y1 Z1 X2 Y2 Z2 SECONDS PITCH raw` returns every frame time,
  so a change can be accepted or rejected on numbers instead of impressions.

**Acceptance rule** (same as the existing culling trial in `gfx/cull.rs`): a change
ships only if the targeted situation improves by more than the run-to-run noise
(≥ 3 % on the p95 frame time over three runs), and steady-state FPS does not drop
more than 2 %. Otherwise it is reverted in the same branch.

## 3. Audit findings

### 3.1 Per-frame collection that has no consumer

| Where | What runs every frame | Cost | Verdict |
|---|---|---|---|
| `crates/horizon-client/src/game.rs:18650` → `control.rs:564` | `FrameStats::record` pushes one `f32` into a `Vec` that is allowed to grow to `1 << 20` entries (~4 MB), forever, on every platform | a push + a length check; the real cost is 4 MB of resident memory and 4 MB of growth | **gate it**: record only while a `stats`/`fly` consumer is attached, or keep a bounded ring (last ~8 k frames) |
| `crates/horizon-client/src/game.rs:18667-18672` | while `startup::filling()`, builds a `Vec` of 10 counters and calls `streaming.stages()` — which scans **every** proto chunk (`streaming.rs:1559-1571`) | one heap allocation + O(#protos) scan **per frame**, exactly during world load; `startup::counters` then throws it away because tracing is off | **move the construction inside the `startup::on()` check** |
| `crates/horizon-client/src/game.rs:16923-16939` | builds an `FxHashSet` of fresh keys and `sort_unstable_by_key`s the whole pending upload list, even when `uploads` is empty and nothing changed | allocation + O(n log n) per frame with a long pending list (a flying player keeps one) | **skip when nothing arrived**, reuse the set/sort buffers between frames |
| `crates/horizon-client/src/game.rs:16904` | `view_arrival.arriving()` walks the view ring | O(r) until the ring is complete, then O(1) | leave; it self-disables |
| `crates/horizon-client/src/game/diagnostics.rs:47` | heartbeat | `try_lock` + phase compare, writes at most every 5 s | leave |
| `crates/horizon-client/src/game/perf.rs:23` | GPU allocator walk for the overlay | 1 s interval, only while the stats overlay is drawn | leave (already opt-in) |
| `crates/horizon-client-render/src/spans.rs:164` | `spans::time` around each phase | one TLS read when off; `heap_tag` folds to nothing without the `alloc-census` feature | leave |
| `crates/horizon-client/src/game.rs:18651` | `debug_charts.frame_times.log` | bounded 240-entry ring; vanilla parity (F3 chart) | leave |

Conclusion: the unconditional collection is smaller than expected. The two real
items are `FrameStats` (memory, not FPS) and the `world.fill` counter build
(allocation + scan during load). Both are cheap to fix and risk-free.

### 3.2 Terrain pacing while the view moves

- Uploads are paced by `AUTO_UPLOAD_TIME` = 2 ms per frame, `AUTO_UPLOAD_TIME_ARRIVING`
  = 6 ms while the view is arriving, at most `AUTO_UPLOADS_AT_ONCE` = 8
  (`game.rs:471-477`). A 60 Hz frame is 16.6 ms; spending 6 ms of it on uploads
  leaves little for the rest, and the cap of 8 meshes keeps the queue long.
- Meshes in flight are capped at `workers * 32` (`streaming.rs:2016`). On a phone
  that is a few hundred small jobs competing with generation and lighting in the
  same pool.
- `Renderer::upload` (`gfx.rs:4925`) is synchronous: it writes staging buffers and
  clones block-entity and light lists per section. That is the per-upload cost the
  budget is protecting against.
- Occlusion culling is off on this device (`indirect_draws_wanted()` is false
  without `VERTEX_WRITABLE_STORAGE`), so distant sections are still drawn while
  flying; only frustum + the culling trial apply.

## 4. Work items, in order

Each item is one commit with its own version bump, its own APK, and its own
`SYNC.md` note. Items are independent; any of them can be dropped.

### P0 — stop collecting what nothing reads (no visual change, no risk)

1. `FrameStats`: bounded ring (keep the last 8 k frames) and record only while a
   control consumer is attached. Keeps `stats`/`fly` working on desktop, removes
   the unbounded growth and the per-frame push on Android.
2. `world.fill` counters: build the counter slice only when `startup::on()`.
3. Upload path: skip the `fresh` set and the sort when `uploads` is empty; keep
   the set and the sort key buffer on `Game` so a flying frame does not allocate.

Expected: small but free. Mainly removes load-time allocation churn.

### P1 — terrain pacing (the flying fix)

4. ~~Make the arriving budget adaptive~~ **done** (`UPLOAD_SHARE_OF_FRAME`): while
   `arriving`, the upload share is what is left of a 10 ms frame after the update
   and the ticks, within `[AUTO_UPLOAD_TIME, AUTO_UPLOAD_TIME_ARRIVING]`. It can
   only ever reduce the share, so steady state is untouched.
5. ~~Raise the mesh in-flight cap~~ **deferred**: `room = workers * 32` already
   limits *columns* per frame (`streaming.rs:2016`) and self-limits once
   `meshing` grows, so more in flight mostly means more stale jobs.
6. ~~Prioritise mesh jobs by view direction~~ **deferred**: `nearest_first` is
   radial on purpose; weighting by the facing would starve what the player turns
   towards mid-turn. Worth revisiting only with measurements.

Also landed with P1: `requeue` ranks the generation queue at most every 250 ms
(`RANK_EVERY`) instead of on every block the player moves.

### P2 — render path while moving

7. Entity culling: currently `EntityCullingMode::Off` by default
   (`graphics.rs`). Turning it on for the mobile preset is a one-line default
   change with a measurable draw-count effect; check it against the acceptance rule.
   **Not done; the plan closed at 1.0.96.**
8. Review the per-frame `flatten` prepare (`gfx.rs:7599`): it rebuilds instance
   data for every visible section each frame. If a section's instances did not
   change, they should not be rebuilt. **Not done; the plan closed at 1.0.96.**
9. ~~Try flat section draws on Mali~~ **answered, harness removed at 1.0.96.** The auto-trial
   timed two 60-frame windows on a still view. Flat flip-flopped across runs — dropped at 17.3
   against 16.4 ms with a call a section (275 sections, 589 draw calls), kept at 9.0 against
   12.4 ms, dropped again at 10.6 against 10.9 ms — so this device has no stable answer and
   ships the platform's own choice (a call a section; Adreno's Vulkan, 46.05 against 22.30 ms
   flat, stays the one device flat paid for). Indirect multi-draws with occlusion culling lost
   every honest comparison (20.7 against 16.5 ms with 39 % of the solid indices hidden; 19.7
   against 15.7 with 77 %), and its one keep was a baseline taken while the view changed —
   fixed in 1.0.95, which measured it the same way as flat. The trial machinery, its state and
   its log lines were removed in 1.0.96 once both had answered: it toggled rendering mid-run
   (not stable behaviour to ship) and only ever wrote to logcat. Manual A/B stays —
   `horizon-ctl section-draws flat|indirect|direct` and `HORIZON_FLAT_DRAWS=1` /
   `HORIZON_GPU_CULL=0` in `horizon-args.txt`.
10. ~~What a pass costs~~ **answered; its logger removed at 1.0.96.** The trial's line named
    `World` at 19.07 of a 24.66 ms GPU frame (Flatten 1.73, Hand 1.24, Screen effects 1.10,
    Post 0.88, HUD 0.49), then at a 50 % resolution scale 8.41 of 11.60 ms with the frame at
    13.3 ms — a quarter of the pixels took two thirds of the `World` time, and what is left is
    mostly per-section cost, which is why the fewer-draws trials lost. The per-pass medians
    remain behind the F3 overlay's "Horizon GPU" lines (`own_pass_times`, timed while the
    debug overlay or `gpu-passes on` is in force); nothing logs them on its own any more.

### P3 — explicitly not in this plan

- Per-section GPU occlusion culling on Mali: needs indirect multi-draw, measured
  46 ms vs 22 ms on this device. Large renderer change, negative on this hardware.
- Shader-pack, worldgen and mesher rewrites: ported or rejected already, see
  `SYNC.md`; a blind rewrite risks a worse regression than the one being fixed.

## 5. Validation protocol per commit

1. `rustfmt --check` on each changed file (this tree is not `cargo fmt` clean).
2. `cargo check -p <touched crate>` + that crate's tests.
3. `cargo check -p horizon-client --no-default-features`.
4. `python3 tools/pr_ready.py --quick`.
5. Bump `VERSION_NAME`/`VERSION_CODE` in `packaging/android/build_apk.py` and the
   fallbacks in `crates/horizon-client/src/game/update_offer.rs`.
6. `SYNC.md`: what changed, why, and what was measured.
7. Push; confirm the CI release tag and the `arm64-v8a` APK.
8. Report the before/after numbers for the situation the commit targets.

## 6. Rollback

Every item is a separate commit, so a regression is reverted by reverting one
commit. None of the landed ones can change what is drawn, so a revert is only
about frame time or how fast the view fills.

## 7. What the next step needs from a run on the phone

The plan is closed at 1.0.96: nothing is queued to measure, and the auto-trials and
their log lines are gone. The end state on the Mali-G57 MC2 is a GPU-bound frame
sitting at the 60 Hz edge, with the draw-side options measured and dropped and
resolution scale as the lever the player already has.

If work ever resumes, the instruments that remain are enough to start from data:

1. Turn the performance overlay on (`overlay stats`, or the setting) and read
   `cpu` and `gpu` milliseconds while flying, and again while a world loads.
2. With `gpu` the larger one, the per-pass split is on the F3 screen ("Horizon
   GPU" lines, `own_pass_times`) while the debug overlay or `gpu-passes on` is in
   force; the flat/indirect question is answered for this device (dropped, item 9)
   and re-asked only through the manual A/B (`section-draws`,
   `HORIZON_FLAT_DRAWS=1`, `HORIZON_GPU_CULL=0`).
3. If `cpu` is the larger one, `HORIZON_SPIKES=8` in `horizon-args.txt` writes
   one logcat line per slow frame naming the spans it spent its time in; that
   line is enough to pick the next span to attack.

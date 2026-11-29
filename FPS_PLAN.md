# Plan: frame rate while flying and while a world loads

Status: in progress. P0 landed; P1 item 4 (upload share of a frame) and the `requeue` rate limit landed. The phone's overlay then answered section 7: 13–25 ms of GPU time against 5–6 ms of CPU. P2's flat-draws trial landed to make the phone measure the render side itself, and it has now answered: on a Mali-G57 MC2 neither flat section draws (17.3 ms against 16.4 ms) nor indirect multi-draws with occlusion culling (20.7 ms against 16.5 ms, 39% of indices hidden) pay for themselves. The frame is pass-bound, so P2 item 10 makes the next run log what each of Horizon's own passes costs; that run came back with `World` at 19.07 of a 24.66 ms GPU frame (Flatten 1.73, Hand 1.24, Screen effects 1.10, Post 0.88, HUD 0.49, Animated sprites 0.15; CPU 18.2 ms), so the terrain pass's own filling is the target and rendered pixels are the lever the phone can pull. The Recommended tab's resolution card now sets it (it used to name the wrong settings page and change nothing). The next run (1.0.91) put a still view of 356 sections at 14.3 ms a frame against 24.66 ms of passes and a 33.6 ms frame in 1.0.90: rendered pixels are the term that moved, so scaling them further is now a setting the player has, and the pass breakdown on the next run will say what is left. That run (1.0.92, scale 50%, 800x360 of a 1600x720 window) says `World 8.41 of 11.60 ms`, frame 13.3 ms (cpu 5.7, gpu 12.1, 240 sections); a quarter of the pixels took two thirds of the `World` time, so the pass left is now mostly per-section cost, not filling, and the next change should draw fewer sections or fewer vertices rather than fewer pixels. The 1.0.93 run (same phone, still view, 241 sections) then put flat section draws ahead for the first time — 9.0 ms a frame against 12.4 ms with a call a section over two 60-frame windows, kept — and dropped indirect multi-draws with occlusion culling again (19.7 ms against 15.7 ms, 77 % of the solid indices hidden); its pass split, measured before flat was on, was `World 4.94` of 8.30 ms of passes against a 13.2 ms GPU frame, leaving 4.9 ms in no pass timer.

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
8. Review the per-frame `flatten` prepare (`gfx.rs:7599`): it rebuilds instance
   data for every visible section each frame. If a section's instances did not
   change, they should not be rebuilt.
9. ~~Try flat section draws on Mali~~ **landed** (`game.rs trial_flat_draws`):
   a frame without a shader pack draws a call a section on Mali while flat
   exists (vertex storage and compute are there), the threshold aside. Adreno's
   Vulkan measured 46.05 ms against 22.30 ms flat, so Android tries flat for
   ten seconds after the world warms up, keeps it only when the frame time held
   within 2 %, and logs the answer; the culling trial waits for that answer.
   `section-draws flat` / `HORIZON_FLAT_DRAWS=1` force it for a manual A/B.
   Its first phone run (Mali-G57 MC2) reported nothing: `triable` turns false as soon as
   flat is on, so the trial marked itself done on the next frame, and its baseline was
   taken while the world was still loading. Fixed to time two 60-frame windows of its own
   samples on a view that holds still, and to give up on the per-section draws after 60 s
   without a comparison. That run also re-measured indirect multi-draws on Mali:
   15.2 ms against 18.5 ms with 79% of solid indices hidden — dropped again.
   Its second phone run (1.0.89) reported both: flat 17.3 ms against 16.4 ms with a call a
   section over 60 frames of a still view (275 sections, 589 draw calls) — **dropped**; indirect
   multi-draws with occlusion culling 20.7 ms against 16.5 ms with 39% of the solid indices
   hidden — **dropped**. Draw-call overhead is therefore not what the frame spends its 16.4 ms
   on, and the same run shows the phone sitting exactly at the 60 Hz edge, which is why flying
   drops below it.
10. What a pass costs (landed with 1.0.90): `trial_pass_costs` (`game.rs`) lets the view hold
    still for 2 s, then times Horizon's own passes for 60 frames (`own_pass_times`, the F3
    overlay's "Horizon GPU" lines) and logs one line:
    `a settled frame's GPU time by pass (median ms of 60 frames): World 12.3, ... = 16.4;
    frame 17.1 ms, cpu 6.2 ms, gpu 16.4 ms (275 sections in view)`. The largest term names the
    next change; nothing that is drawn changes, and the timers are off outside that window.
    Since 1.0.92 it runs **before** the two draw trials (they each need a minute of still
    frames and used to eat the whole session), skips a frame with no sections drawn (the title
    screen) and gives up after 90 s of a moving view so the other trials still run. The same
    run logs the size a rebuilt world target is drawn at, so a resolution-scale change can be
    read straight from the log. Since 1.0.93 the same line names the frame's draw calls, whether
    it drew flat, and the size the world was drawn at, so a `World` time can be read against the
    draws that made it. The 1.0.93 run showed that "flat" flag only said flat was available: 493
    calls for 241 sections is a call a section, and the trial 45 s later kept flat at 12.4 ms
    against 9.0 ms. Since 1.0.94 the flag is the flat branch the frame took, and the window is
    taken a second time (`... (median ms of 60 frames, after the draw trials)`) once both draw
    trials have answered, so the split describes the draws a run ends up with. That run also
    left 4.9 ms of a 13.2 ms GPU frame in no pass timer (8.30 ms of passes), the largest term
    still unnamed. Since 1.0.95 the line names it (`= 8.20 (6.2 ms outside the passes)`): the
    copies a frame records outside any pass live there, so the next change measures those
    instead of a pass. The same run showed the indirect multi-draw trial deciding on two
    different measures — a 17.4 ms baseline from `FrameGraph::summary` (160 frames) against a
    14.7 ms trial — while the view grew 317 to 333 sections; it kept the pair and the pass sum
    went 8.20 to 12.54 ms for the same 14.8 and 14.4 ms GPU frames. That trial now times two
    60-frame windows on a still view with the flat trial's measure, like flat, so a keep needs
    the same view to actually be faster, not a baseline taken while the world was still filling.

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

The changes above remove work that provably had no reader and work that ran
every frame for a queue the workers had already taken. Whether the frame rate
then reaches 60 depends on what is actually spending the 16.6 ms, and that
cannot be guessed from a desk: the last measurement of this device put a frame
at about 22 ms with occlusion culling off, which is a **GPU** bound, and no CPU
change reaches 60 past it.

Two numbers decide the next change, and the game already reports both:

1. Turn the performance overlay on (`overlay stats`, or the setting) and read
   `cpu` and `gpu` milliseconds while flying, and again while a world loads.
2. If `gpu` is the larger one, the next work is render-side (what is drawn per
   section, not how fast the sections arrive): the draw count per section on
   Mali, and whether `flat` batching (`gfx/flat.rs`) can be enabled there with
   a sane `min_sections`. `trial_flat_draws` now answers the `flat` half on the
   phone itself — its logcat line says "kept flat section draws" or "dropped
   flat section draws" with both frame times; with those numbers, and the F3
   screen's "Horizon GPU" per-pass lines (`own_pass_times`), the next span is
   picked from data rather than guesses.
3. If `cpu` is the larger one, `HORIZON_SPIKES=8` in `horizon-args.txt` writes
   one logcat line per slow frame naming the spans it spent its time in; that
   line is enough to pick the next span to attack.

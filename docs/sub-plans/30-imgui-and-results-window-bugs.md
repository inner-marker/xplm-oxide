# The results window's clipping and `ImguiWindow`'s horizontal scrolling

From the Bugs list in [TODO.md](../TODO.md): "Results window text isn't clipped when the window is very small" and "Horizontal scrolling in `ImguiWindow` doesn't work, even with Shift + scroll". Both were seen in-sim on 2026-10-23.

**Status: in progress.** Approved 2026-12-14; chunk 1 built 2026-12-14, its in-sim run is next.

## What's wrong

**The results window** (`examples/ex0_testbench/results_window.rs`, a plain Panel Graphics window):

- `draw_header` draws outside any `ScissorScope`, so on a narrow window "65 passed, 0 failed, 0 queued" and the status line run past the window's right edge. Only the list below it is clipped.
- `draw_row` right-aligns each duration to the window's edge, without looking at the test name, so on a narrow window the duration is drawn over the name.

**Horizontal scrolling in `ImguiWindow`:**

- Two-finger sideways swipes never reach the plugin: X-Plane sends plugin windows no horizontal wheel events (found in [plan 01](archive/01-testbench.md), lessons from Phase 4).
- As a workaround, `platform::wheel_delta` turns Shift + vertical wheel into a horizontal delta, reading Shift with `get_modifier_keys()` in `State::wheel`. It doesn't scroll either.
- **The likely cause, to confirm:** macOS itself turns Shift + mouse wheel into a horizontal scroll, before X-Plane sees it. X-Plane drops horizontal scrolls, so the event never reaches `State::wheel`, and the mapping never runs. If so, no change in our code can make Shift + wheel work on a Mac. The other possibilities in the TODO (Shift isn't seen; `ImGui` ignores the delta) are checked by the same run.
- The `ImguiWindow` docs (`src/imgui/window.rs`) say "Shift + mouse wheel scrolls horizontally", which isn't true.

## Chunks

1. **Clipping fix, and a wheel diagnostic.**
   - Results window: one `ScissorScope` for the whole window (so the header is clipped too), and the list's clip becomes a `push_intersect` inside it.
   - Durations: measure the test name (`Font::measure`) and the duration; when they'd overlap (with a small gap), leave the duration out. A small helper does the arithmetic, with saturating maths.
   - Diagnostic (removed in chunk 2): the results window's wheel callback logs every event X-Plane sends it, `[testbench] wheel: wheel W, clicks C, shift S, option O`, once per event (no logging per frame). The results window is a plain window, so it shows what X-Plane delivers to any plugin window, without `ImGui` in between.
   - In-sim checklist (below) for both.
2. **Horizontal scrolling, depending on the run.** Decided after it:
   - **If Shift + wheel never arrives** (the likely case): make the docs true (no horizontal wheel scrolling on a Mac; drag the scrollbar), and **decide** whether to map another modifier instead (Option + wheel, if macOS leaves it alone, would be checked in-sim first), or to keep only the scrollbar. The [plan 01](archive/01-testbench.md) lessons and the TODO entry are corrected either way.
   - **If it arrives with Shift seen,** the problem is between us and `ImGui`: check `ImGui`'s horizontal wheel handling for child windows in `dear-imgui-rs` 0.23.0, and fix the delta.
   - **If it arrives without Shift,** read the modifier from the event's own key state instead (the window's key callback gets the flags).
   - Remove the diagnostic logging.

Each chunk ends with the full check list. No library API changes are expected; chunk 2 may change `src/imgui` internals and docs.

## As built

Chunk 1 (2026-12-14), all in `examples/ex0_testbench/results_window.rs`:

- `draw` pushes a `ScissorScope` for the whole window first; the list's clip is now `ScissorScope::push_intersect` inside it.
- `duration_fits` measures the test name and the duration with `Font::measure`; the duration is drawn only with at least `DURATION_GAP` (12 px) between them.
- `log_wheel` (temporary): every wheel event the results window gets, with `get_modifier_keys()`'s Shift and Option.

## In-sim checklist

1. **Intended behaviour:** the results window's text never runs past its edges, durations never cover test names, and the log shows exactly what wheel events X-Plane sends a plugin window.
2. **Setup:** `cargo xtask install ex0_testbench --global`. Any aircraft. A mouse with a wheel, and the trackpad if there is one.
3. **Steps:** change `[ ]` to `[x]` as each passes.

| Done | Step | Action | Expected result |
|---|---|---|---|
| [ ] | 1 | Test bench → **Run all tests**, then show the results window. | The results, as before. |
| [ ] | 2 | Make the results window very narrow (about the width of "65 passed"). | The header text is cut off at the window's right edge, not drawn past it. (Screenshot.) |
| [ ] | 3 | Look at the rows in the narrow window. | Where a test name would run into its duration, the duration isn't drawn; no text overlaps. Wide again: every duration is back. (Screenshot.) |
| [ ] | 4 | Over the results window, scroll the mouse wheel up one click, then down one click. | Two lines: `[testbench] wheel: wheel 0, clicks 1, shift false, option false`, then `clicks -1`. The list scrolls (if it's longer than the window). |
| [ ] | 5 | Hold Shift and scroll the mouse wheel. | Note what's logged: nothing (the likely case), a line with `wheel 1`, or a line with `wheel 0` and `shift true` or `false`. |
| [ ] | 6 | Swipe sideways with two fingers on the trackpad (if there is one). | Note what's logged (nothing expected). |
| [ ] | 7 | Hold Option and scroll the mouse wheel. | Note what's logged (for chunk 2's choice): `option true` with `wheel 0` would make Option + wheel usable. |

4. **If a step fails, capture:** `Log.txt` (search `[testbench]`), and screenshots of steps 2 and 3.

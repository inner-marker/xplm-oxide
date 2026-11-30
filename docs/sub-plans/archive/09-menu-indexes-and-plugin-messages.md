# Menu item indexes with separators; `send_plugin_message` leak

Two bugs found while doing [08-shared-data.md](08-shared-data.md), from the Bugs list in [TODO.md](../../TODO.md).

**Status: done.** Approved 2026-11-26 (see [Decisions](#decisions)); in-sim checklist passed 2026-11-26 (every step, all tests).

## Status

| Chunk | Status |
| --- | --- |
| 1. `Menu` tracks every X-Plane index; failing test bench tests first | Done (7 unit tests, 2 test bench tests); in-sim checklist passed 2026-11-26 |
| 2. `send_plugin_message` fix; test bench test | Done (2 test bench tests); in-sim checklist passed 2026-11-26 |
| 3. Examples, docs, `PROGRESS.md`, in-sim checklist | Done; in-sim checklist passed 2026-11-26 |

## Bug 1: a menu's item indexes don't match its handler's

**Today** (`src/wrappers/xplmwrap_menus.rs`):

- X-Plane numbers every row of a menu: items, command items and separators. `append_item` and `append_item_with_command` return X-Plane's number (the `menus` test bench test `append_separator_and_enable_do_not_disturb_items` shows a separator takes one).
- `Menu` keeps `item_refcons: Vec<*mut c_void>`, one per **regular item only**. Each refcon holds the item's position in that `Vec`, and the handler is given that position as its `MenuItemIndex`.
- So in a menu with separators or command items, the index `append_item` returned and the index the handler gets are different numbers. `Some(item) == self.my_item` in a handler picks the wrong item, or none.
- **`remove_item` has the same mix-up:** it checks and removes `item_refcons[index]` using X-Plane's number, so with a separator or command item before it, it frees the wrong refcon (or refuses a valid index). Its range check also refuses removing command items.
- The test bench's own menu only works because its constants (0–4) are the refcon numbering. It logs `unexpected menu item indices` on every start, because X-Plane's numbers are 0, 2, 4, 5, 7.

**Fix:** one numbering, X-Plane's.

- Replace `item_refcons` with one entry per X-Plane row, in order:
  ```rust
  enum Row {
      /// A regular item; its refcon holds its X-Plane index, and is what the handler receives.
      Item(NonNull<i32>),
      /// A command item or a separator: no refcon (X-Plane runs the command; separators can't
      /// be chosen).
      Other,
  }
  ```
- `append_item`, `append_item_with_command` and `append_separator` push a row. Each item's refcon holds its X-Plane index; after `remove_item` every later row's refcon is renumbered (X-Plane shifts them down by one, as it does now for regular items).
- `remove_item` checks the index against all rows, so it can remove command items too, and it frees only an `Item`'s refcon.
- `clear_all_items` and `Drop` free every `Item` refcon (as now).
- Every `unsafe` block touched gets a `// SAFETY:` comment (most in this file have none today; the ones this change touches will).
- **The test bench menu:** its constants become X-Plane's numbers, and the mismatch check then holds. Better still, the handler compares with the indexes `append_item` returned, so the constants go (question 1 decides how it gets them; probably a `thread_local` like the results window's state, since the handler doesn't borrow the plugin).
- **Examples:** `ex7`, `ex9`, `ex13` and `ex14` already compare with the returned index; none has a separator, so their behaviour doesn't change. I'll check each.

**Tests (written first, failing on today's code):**

- **Unit tests of the bookkeeping.** A click can't be simulated, and the SDK can't read an item's refcon back, so the row list is split out of the X-Plane calls into a small pure-Rust type (`MenuRows`), which is the cleaner design anyway. Tests: for "item, separator, item, command, item", each item's handler index equals the index it was appended at; removing the separator shifts the later ones down by one; removing a command item works; an out-of-range index is refused.
- Test bench: `remove_item_after_separator_removes_the_right_item` (check marks show which item went), `remove_command_item_works`.
- By hand, in the in-sim checklist: the test bench menu's items each do the right thing, and no `unexpected menu item indices` line.

## Bug 2: `send_plugin_message` leaks its parameter

**Today** (`src/wrappers/xplmwrap_plugin.rs`):

```rust
pub fn send_plugin_message<T>(plugin_id: XPLMPluginID, message: u32, parameter: Option<T>)
```

With `Some(data)`, it boxes the data and passes the box's pointer, and never frees it. The doc has a `# Safety` section though the function is safe, and tells the *receiver* to manage the memory, which it can't (it doesn't know `T`, and broadcasts reach many plugins).

**What the SDK says:** `inParam` is a `void *` passed to each receiver's `XPluginReceiveMessage`. The header doesn't say whether delivery is synchronous; it's widely relied on that it is (X-Plane calls each receiver before `XPLMSendMessageToPlugin` returns). The fix depends on that, so chunk 2 adds a test bench test that checks it (send to `ex14`, read its counter straight after the call).

**Fix options** (question 2):

- **A. Lend the data for the call.** `send_plugin_message<T>(id, message, parameter: Option<&mut T>)`: passes a pointer to the caller's data, valid while the receivers run. Nothing is allocated or leaked. Breaking (the parameter type changes); the only caller in the repo passes `None`.
- **B. Raw pointer, as the SDK does.** `send_plugin_message(id, message, parameter: *mut c_void)`. Most flexible (receivers expecting a pointer-sized integer work too), but callers write the casts. Breaking.
- **C. Keep the signature, free the box after the call.** Not breaking. The receiver gets a pointer to a copy that's freed when the send returns; the docs say so. Can't pass a pointer-sized integer, and the copy is surprising.

Whichever: the docs say delivery is synchronous (once the test shows it), that the pointer is valid only while the receiver runs, that `XPLM_NO_PLUGIN_ID` broadcasts, and that sending to this plugin from inside its own callback gets `StateError::Busy` (the receive goes through `with_state`). The `# Safety` section goes.

## As built

Chunk 1:

- **Test bench tests first** (`examples/ex0_testbench/tests/menus.rs`), both failing on the old code with `InvalidIndex`: `remove_item_after_separator_removes_the_right_item` (removes the last item, index 3, after a separator; check marks show the right rows stay) and `remove_command_item_works`.
- **`MenuRows`** (private, in `xplmwrap_menus.rs`): one `Row` (`Item(NonNull<i32>)` or `Other`) per X-Plane index. It owns the item refcons, keeps each equal to its row's index (renumbering after a removal), and frees them on `remove`, `clear` and drop. A row appended at an index past the end (rows added with `append_item_to(menu.id(), …)`) is padded with `Other` rows, so later indexes still match.
- `Menu` uses it: `append_item`, `append_item_with_command` and `append_separator` record a row; `remove_item` checks against every row (so command items and separators can be removed); `clear_all_items` clears it; the refcons are freed after `Drop` destroys the menu. The `unsafe` blocks touched have `// SAFETY:` comments.
- **Breaking:** `append_separator` and `append_item_with_command` take `&mut self`. The handler's index is now X-Plane's (it counted only regular items before).
- Unit tests: `handler_indexes_count_separators_and_command_items`, `removing_a_separator_moves_later_items_up`, `removing_an_item_moves_later_items_up`, `removing_a_command_item_moves_later_items_up`, `removing_out_of_range_changes_nothing`, `rows_added_elsewhere_are_padded`, `clear_empties_the_list`.
- **The test bench menu** compares the chosen item with the indexes `append_item` returned (a `MenuItems` struct, filled in through an `Rc<Cell<…>>` the handler captures, since the handler exists before the items). The constants and the `unexpected menu item indices` check are gone.
- Examples: `ex7`, `ex9`, `ex13` and `ex14` have no separators or command items, so nothing changes for them.
- No new lint overrides.

Chunk 2:

- **`send_plugin_message<T>(plugin_id, message, parameter: Option<&mut T>)`** (breaking): passes a pointer to the caller's value, or null; nothing is allocated, so nothing leaks. The `# Safety` section is gone; the docs say delivery is synchronous, the pointer is valid only while receivers run, `XPLM_NO_PLUGIN_ID` broadcasts, messages must be above `0x00FF_FFFF`, and a message to this plugin from its own callback gets `StateError::Busy`. With a `no_run` example. `PluginMessage::data`'s docs say the pointer is lent for the call.
- **Test bench tests:**
  - `plugin::message_lends_data_to_the_receiver`: sends `ADD_ONE_MESSAGE` (`0x0100_0E01`) to the test bench itself with `Some(&mut 41)`; the test bench's `plugin_receive_message` adds 1, and the value is 42 when the send returns. (Tests run from a flight loop that doesn't hold the plugin struct, so the receiver isn't `Busy`.) Whether X-Plane delivers a plugin's message to itself isn't documented; this run finds out.
  - `data_access::message_to_ex14_is_handled_before_send_returns`: `ex14`'s counter has gone up by the time the send returns.
- The test bench's receiver casts the pointer back in an `unsafe` block with a `// SAFETY:` comment.
- `PROGRESS.md`: the `XPLMSendMessageToPlugin` row's note.
- No new lint overrides.

Chunk 3:

- `docs/testbench.md`: the `menus` row (removal after a separator; command items), the `plugin` row (messages), and the note on checking the test bench's menu by hand.
- `ex7_menus`'s module docs: keep the index `append_item` returns; separators and command items take one too.
- No code changes; no new lint overrides.

## In-sim checklist

Run once, after chunk 3. **Passed 2026-11-26:** every step; X-Plane does deliver a plugin's message to itself.

1. **Intended behaviour:**
   - Every test passes, including the 4 new ones: `menus::remove_item_after_separator_removes_the_right_item`, `menus::remove_command_item_works`, `plugin::message_lends_data_to_the_receiver`, `data_access::message_to_ex14_is_handled_before_send_returns`.
   - Each item of the test bench's menu, which has separators, does its own action (not a neighbour's). No `unexpected menu item indices` line (the check is gone).
   - `ex7`'s items still do their own actions (no separators there; nothing should change).
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex7_menus
   ```
   XJet (or any Java plugin) moved out of `Resources/plugins`, for the reload step. Start any flight.
3. **Steps** (expected result after each):
   1. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics; the 4 new tests pass. If `message_lends_data_to_the_receiver` fails with `41 != 42`, X-Plane doesn't deliver a plugin's message to itself: send `Log.txt`.
   2. **Show/hide Test Bench**. Expected: the ImGui window opens. Again: it closes.
   3. **Show/hide results window**. Expected: the Panel Graphics results window opens. Again: it closes.
   4. **Show/hide draw calls demo**. Expected: the draw calls demo opens. Again: it closes.
   5. **Reload plugins**. Expected: `[testbench] reloading all plugins`, X-Plane's "place your new plugin" dialog; after it, the plugins load again with no crash.
   6. Plugins → Menus Example Plugin → **Say Hello**. Expected: its hello line in `Log.txt`. **Battery On?** Expected: the battery toggles and the check mark follows.
4. **If a step fails, capture:** `Log.txt` (search for `[testbench]` and `[xplm-oxide]`), the test bench's `results.json`, and which item did what.

## Chunks

1. **Menus.** The test bench tests first (they fail on today's code), then `MenuRows` with unit tests, and `Menu` uses it. The test bench menu uses the returned indexes.
2. **`send_plugin_message`.** The chosen fix, the synchronous-delivery test bench test, docs.
3. **Docs and checklist.** `PROGRESS.md` notes, `docs/TODO.md`, the in-sim checklist (test bench menu items by hand; `ex7` menus; all tests).

## Decisions

Answered 2026-11-26:

1. **Menu receivers:** `append_separator` and `append_item_with_command` take `&mut self` (breaking, consistent with `append_item`).
2. **`send_plugin_message`:** option A, `Option<&mut T>`: lend the caller's data for the call (breaking).

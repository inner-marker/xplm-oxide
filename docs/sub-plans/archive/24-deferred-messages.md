# Deliver X-Plane's messages that arrive while the plugin is busy

From the task list in [TODO.md](../../TODO.md) ("X-Plane's messages are dropped during the plugin's own callbacks"), found in [plan 23](23-quick-in-sim-checks.md).

**Status: done.** Decisions made 2026-12-05 (see [Decisions](#decisions-2026-12-05)); approved 2026-12-05; chunks 1–2 built; in-sim checklist passed 2026-12-10 (run 2).

## The problem

The crate hands the plugin struct to one callback at a time (`with_state`, a `RefCell`). When plugin code inside a callback makes X-Plane send a message straight away, the message's `XPluginReceiveMessage` finds the struct in use (`StateError::Busy`), logs `the plugin is already in use (re-entrant call)`, and drops it. `plugin_receive_message` never sees it.

Seen in plan 23: `set_users_aircraft` from a menu handler dropped 8 messages (plane unloaded, plane loaded, livery loaded, …); `set_aircraft_model` dropped 2. The same happens for any X-Plane call that sends messages synchronously (starting a flight, reloading scenery), and during `plugin_start` (the struct is in use while it runs).

## What can be kept for later

A message has a sender, a number and a parameter (a pointer-sized value).

- **X-Plane's own messages** (sender `XPLM_PLUGIN_XPLANE`, numbers 101–115). For all but one, the parameter is a plain number bit-cast to a pointer (a plane index, a bank ID, 0/1) or ignored (`XPLMPlugin.h`). Those can be stored and delivered later unchanged.
- **The exception, `XPLM_MSG_DATAREFS_ADDED` (114):** the header says the parameter is "a pointer to an integer containing the new number of datarefs": X-Plane's memory, only valid during the call. It can't be kept as it is (decision 2).
- **Other plugins' messages:** the parameter is usually a pointer to the sender's data, lent for the call only (`send_plugin_message`'s docs; checked by the test bench). The crate can't know its size or meaning, so it **can't** keep them. They stay dropped while the plugin is busy, with a clearer log line.

## Design

1. **Queue:** `run_plugin_receive_message` (behind the generated `XPluginReceiveMessage`) gets `Busy`. If the message is from X-Plane and keepable, it goes on a per-thread queue (`VecDeque<PluginMessage>`), and a line is logged at debug level only (not every time). Otherwise it's dropped as now, with the reason in the log line ("from plugin N: its data can't be kept").
2. **Delivery:** `with_state`, after its closure returns and the struct is free again, delivers anything queued: each message through `plugin_receive_message`, in arrival order, each inside `catch_panic`. A message handled then can cause more messages; they're queued and delivered in the same loop, up to a limit (e.g. 64 in a row, then the rest wait for the next `with_state`), so a feedback loop can't hang X-Plane.
   - So a message arrives **just after** the callback that caused it finishes, still before control goes back to X-Plane. For `set_users_aircraft` from a menu handler: the handler finishes, then `plugin_receive_message` gets the plane loaded messages.
   - It needs the `Plugin` impl, which `with_state` (in `PluginState`) doesn't know about. `run_plugin_receive_message::<T>` registers the delivering function (`fn()`, for its `T`) when it queues, and `with_state` calls it.
   - `XPluginStop` clears the queue; nothing is delivered to a stopped plugin.
3. **No API change:** `Plugin`, `PluginMessage` and `with_state` keep their signatures. The docs of `plugin_receive_message`, `with_state` and the planes module say messages can arrive late, and which are still dropped.

## Testing

- **Unit tests** (`src/plugin.rs`, a test plugin, no X-Plane calls): a message from X-Plane received while busy is delivered when `with_state` returns, in order; a message from another plugin while busy isn't queued; a message delivered later that causes another is delivered too; the limit stops a loop; `XPluginStop` clears the queue. (Logging calls X-Plane, so the queued path must not log in tests; decision 3 covers how.)
- **Test bench:** X-Plane can't be made to send a message on demand from a test without side effects, so the cross-check is a message this plugin sends itself while busy (from another plugin's ID it isn't possible): it's dropped, with the new log line.
- **In-sim checklist:** `ex15`: **Reload this aircraft** and **AI aircraft 1: load this aircraft** log the plane loaded / unloaded / livery messages they cause (`ex15` gains a `plugin_receive_message` that logs X-Plane's messages), and no `re-entrant call` lines for them.

## Chunks

1. The queue and delivery in `src/plugin.rs`, the clearer log line, unit tests, docs.
2. `XPLM_MSG_DATAREFS_ADDED` per decision 2; `XPLMMessage::WeatherDelivered` (decision 4); `ex15` logs messages; test bench tests; in-sim checklist.

## As built

Chunk 1 (`src/plugin.rs`):

- **`waiting_messages`** (crate-private module): a per-thread `VecDeque<PluginMessage>` and the function that delivers it (`fn()`, registered by `run_plugin_receive_message::<T>` when it queues). `can_wait(msg)`: sender `XPLM_PLUGIN_XPLANE`, number below `0x0100_0000`, not `XPLM_MSG_DATAREFS_ADDED` (decisions 1 and 2). No log line when one is queued (decision 3).
- **`run_plugin_receive_message`:** on `Busy`, queues a message that can wait; otherwise drops it with a log line saying why ("a message from another plugin can't be kept for later (its data is only lent for the call)").
- **`PluginState::with_state`:** when its closure has run (the outermost call; a nested one is `Busy`), delivers what's waiting. **`deliver_waiting::<T>`** goes through the cell directly, not `with_state`, so it's the only loop delivering; each message in `catch_panic`; a message that arrives meanwhile joins the queue and is delivered in the same loop, up to `MAX_IN_A_ROW` (64), after which the rest wait for the next `with_state`. If the plugin is gone (`NotLoaded`), the queue is cleared.
- **`run_plugin_stop`:** clears the queue, calls `plugin_stop` through the cell directly (so nothing it causes is delivered), and clears again.
- **`run_plugin_start`** goes through `with_state`, so messages X-Plane sends during `plugin_start` are delivered just after it.
- **Docs:** `Plugin::plugin_receive_message` (which messages arrive late, which are dropped), `with_state`, the planes module docs, `set_users_aircraft` and `set_aircraft_model`.
- **Unit tests (5):** X-Plane's messages while busy arrive, in order, when the plugin is free; a message delivered later can cause another, delivered in the same go; a loop stops at the limit with one left waiting; stopping forgets waiting messages (and what `plugin_stop` causes); only X-Plane's own messages can wait (not another plugin's, not a plugin-defined number, not `DATAREFS_ADDED`).

Chunk 2:

- **`XPLMMessage::WeatherDelivered { sync }`** (decision 4), behind `xplm430`; `XPLMMessage` now derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`. 3 unit tests for the decoding (the first for `from_raw`).
- **`XPLM_MSG_DATAREFS_ADDED` check (decision 2):** test bench `plugin::datarefs_added_message_carries_the_count` (async, 3 s) turns on `XPLM_WANTS_DATAREF_NOTIFICATIONS` (restored afterwards), registers a dataref with a name new to the session, and waits for the message. The test bench's `plugin_receive_message` records the parameter as a number, what it points to (read only if it can be a pointer: above 4 GiB on 64-bit macOS, aligned) and `count_datarefs()`. The test passes if either reading is the count, and logs which. `from_raw` is fixed after the run if the header is right.
- **Test bench `plugin::message_from_a_plugin_while_busy_is_dropped`:** this plugin sends itself `ADD_ONE_MESSAGE` from inside `with_state`; the receiver runs neither then nor later.
- **`ex15`:** `plugin_receive_message` logs every message from X-Plane (`planes: X-Plane says PlaneLoaded(1)`); the module docs say they arrive just after a menu action.
- `docs/testbench.md`: the `plugin` row.

## In-sim checklist

1. **Intended behaviour:** X-Plane's messages sent during the plugin's own callbacks reach `plugin_receive_message` just after the callback; other plugins' messages while busy are dropped with a reason; `DATAREFS_ADDED`'s parameter is identified.
2. **Setup:** install all three (`ex14` for the `data_access` tests that talk to it):
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex15_planes
   ```
   Start a flight (AI aircraft not needed, but at least 1 makes step 4 possible).
3. **Steps:**
   1. Test bench → **Run all tests**. Expected: 0 failed (182 tests), including `plugin::message_from_a_plugin_while_busy_is_dropped` and `plugin::datarefs_added_message_carries_the_count`. In `Log.txt`: one `dropped: the plugin is in use` line, and `XPLM_MSG_DATAREFS_ADDED carried …`.
   2. **Planes Example → Reload this aircraft.** Expected: `planes: X-Plane says …` lines (e.g. `PlaneUnloaded(0)`, `PlaneLoaded(0)`, `LiveryLoaded(0)`) right after `planes: ReloadAircraft`, and **no** `XPluginReceiveMessage: the plugin is already in use` lines.
   3. **Take AI aircraft: this aircraft as entry 0**, then **AI aircraft 1: load this aircraft.** Expected: `X-Plane says PlaneLoaded(1)` (and any others) after the action, no `already in use` lines. Then **Release AI aircraft**.
   4. Optional: if the weather changes (e.g. **Update flight: real weather**), a `X-Plane says WeatherDelivered { sync: … }` line.
4. **If a step fails, capture:** `Log.txt` (search `planes:`, `[testbench]`, `[xplm-oxide]`) and the test bench's `results.json`.

## In-sim run 1 (2026-12-05)

- **Test bench: 179 passed, 3 failed.** The three were `data_access` tests that need `ex14_shared_data`, which wasn't installed (setup, not code). Both new tests passed.
- **`DATAREFS_ADDED`:** `DatarefsAddedSeen { raw: 6094744680, pointed_to: Some(7579), count: 7579 }`: the parameter **points to** the count, as the header says. So `XPLMMessage::DatarefsAdded(u32)` always held the pointer's address cut to `u32::MAX`: a bug. **Fix (decided 2026-12-05):** `DatarefsAdded` carries no value (breaking); its docs say to call `count_datarefs()`. `from_raw` can't read through the pointer soundly (it's a safe function taking any pointer). The test bench test now requires the pointer reading, and fails with a specific message if X-Plane ever passes the number instead. Unit test `datarefs_added_ignores_its_pointer`.
- **Dropped while busy:** `message 0x1000e01 from plugin 5 dropped: the plugin is in use, and a message from another plugin can't be kept for later …`, as designed.
- **`ex15`'s logging:** during flight start, `WeatherDelivered { sync: true }`, `PlaneUnloaded(0)`, `FmodBankUnloading`, `PlaneLoaded(0)`, `FmodBankLoaded` (×2), `LiveryLoaded(0)`, `SceneryLoaded`, `AirportLoaded`, `PlaneLoaded(1)`/`LiveryLoaded(1)`, `PlaneLoaded(2)`/`LiveryLoaded(2)`; later `WillWritePrefs` and `WeatherDelivered { sync: false }`. So `WeatherDelivered` decodes both ways.
- **Undocumented message 116 (`0x74`)** from X-Plane at start-up: [SDK discrepancy 19](../../sdk-discrepancies.md#19-x-plane-sends-an-undocumented-message-116).
- **Not run yet:** checklist steps 2 and 3 (messages during `ex15`'s menu actions), the point of the plan. Next run, with `ex14` installed.

## In-sim run 2 (2026-12-10): passed

- **Test bench: 182 passed, 0 failed** (with `ex14` installed). `DatarefsAddedSeen { raw: 6104362104, pointed_to: Some(7580), count: 7580 }`: the pointer again. One `dropped: the plugin is in use` line, as expected.
- **Reload this aircraft:** X-Plane reloaded the aircraft inside the menu handler (its own log lines come between `planes: ReloadAircraft` and the messages). Then `PlaneUnloaded(0)`, `FmodBankUnloading` (×2), `PlaneLoaded(0)`, `FmodBankLoaded` (×2), `LiveryLoaded(0)` and `AirportLoaded` reached `plugin_receive_message` just after the handler finished. There were no `XPluginReceiveMessage: the plugin is already in use` lines. In plan 23, the same action dropped 8 messages.
- **AI aircraft 1: load this aircraft:** the handler's own slot listing comes first, then `PlaneLoaded(1)` and `LiveryLoaded(1)`: delivered after the handler, as designed. **Release AI aircraft** worked.
- **`WeatherDelivered`:** `{ sync: true }` and `{ sync: false }` both seen again.
- The only `already in use` lines were the test bench's own re-entrancy tests (`command handler`, and the `plugin_busy` published dataref), which are expected.

## Decisions (2026-12-05)

1. **Which messages to keep:** all of X-Plane's (sender `XPLM_PLUGIN_XPLANE`, number below `0x0100_0000`), except `XPLM_MSG_DATAREFS_ADDED`.
2. **`XPLM_MSG_DATAREFS_ADDED`:** check in-sim whether the parameter is the count or a pointer to it (a test bench test with `XPLM_WANTS_DATAREF_NOTIFICATIONS` on); fix `XPLMMessage::from_raw` if the header is right. Not queued: dropped while busy, as now.
3. **Logging:** no line when a message is queued (it will be delivered). Dropped messages are still logged, with the reason.
4. **`XPLM_MSG_WEATHER_DELIVERED`:** add `XPLMMessage::WeatherDelivered` behind `xplm430` (breaking for exhaustive `match`es on `XPLMMessage`; fine before release).

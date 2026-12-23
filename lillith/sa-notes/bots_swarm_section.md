
## Swarm (slice 1, feat/swarm-bots): engine only, no UI yet

Lillith's own local bots, coordinated by her. Code: `crates/lillith-learn/src/swarm/`.
Everything runs on the local GGUF through llama-server at `http://127.0.0.1:8080`; any other
endpoint is refused. No cloud, no telemetry, no hosted fallback.

### What slice 1 has

- **Bots:** id, name, persona, instructions, toolset (files / shell / build / web_fetch, all
  off unless set), model alias, declared file `scope`, capped memory (one line per note) and a
  task list.
- **Store:** `<data>/swarm/bots.json`, schema 2 (adds `scope`), private 0600 file in a 0700
  dir, atomic writes, reloaded on start. Schema 1 files load with an empty scope (every edit
  needs a click). Newer, corrupt or non-loopback files are refused and left untouched.
- **Sandbox:** one folder per project under `<data>/swarm/projects/`. `..`, symlink escapes
  and reads outside the sandbox are refused.
- **File scope:** edits (`write_file`, `mkdir`) inside the bot's scope (paths relative to the
  sandbox) run directly. Edits outside the scope, or outside the sandbox, become a one-item
  Soul Contract plan that only a clicked Yes runs. An empty scope means every edit needs a
  click. Every delete goes through the existing deletion rules: Trash is click-only, and a
  permanent delete also needs the typed phrase. Deletes are never batched.
- **Command batches:** `shell` / `test` commands go on one card that lists every command in
  order. One click approves the batch. The click must carry a value taken from SHA-256 over
  one JSON object holding the batch kind, a fresh nonce, the cwd, the timeout and the exact
  ordered command list. The binding and nonce are private fields, and the nonce is single-use.
  An edited, reordered, added or removed command, or a replayed click, runs nothing. Removal
  commands (`rm` and friends) are refused in batches. Approved commands run through the
  existing command runner (timeout, output cap, process-tree kill on stop). Swarm code never
  mints click tokens; only the UI's pointer handler does.
- **web_fetch:** refused in slice 1, even for a bot that has it switched on.
- **Model queue:** one request at a time (one llama-server), FIFO and cancellable. Chat goes
  first through the shared LLM gate.
- **Coordinator:** Lillith splits a goal (a model plan, or a deterministic split when the
  model can't plan), assigns tasks (named bot, then builders, then round robin), runs bots in
  parallel within a CPU / free-RAM budget (hard cap 16), retries failures with backoff, emits
  events, and writes `SWARM` audit lines. If the audit log can't be written, the swarm stops
  (fail closed). Command text is never written to the audit log.
- **Stopping:** Ctrl-C, Stop all, SIGTERM, the kill switch and a cross-process stop cancel
  every bot, every queued model request and the in-flight call, and kill running approved
  commands. "red" / "OOC: stop" only hushes her voice and does **not** stop bots.

### Feature matrix

| Feature | State |
|---|---|
| Bot model, schema-2 store, reload | Done, unit-tested (synthetic temp dirs) |
| Sandbox: `..`, symlink and outside-path refusal | Done, unit-tested |
| Per-bot file scope plus click for out-of-scope edits | Done, unit-tested with a recording approval surface |
| Batch approval: SHA-256 over JSON, nonce, single-use | Done, tested (edit, reorder, add, remove, replay, injection) |
| Batch run with a real click token (unix) | Done, integration-tested (`tests/swarm_stop.rs`) |
| Model queue, planner, assignment, retries, worker budget | Done, tested with a fake model |
| Real stop cancels all bots; red does not | Done, integration-tested (`tests/swarm_stop.rs`) |
| Against a real llama-server / real GGUF | **Untested** |
| Command batches on Windows | **Not started** (refused with a message, nothing runs) |
| Approval card surface (UI) | **Not started**: the default surface runs nothing gated (slice 2) |
| Bots panel, task board, live logs | **Not started** (slice 2) |
| Forge templates, building, packaging | **Not started** (slices 3 and 4) |
| web_fetch | **Not started**: refused |
| Real Arch / Plasma or Windows desktop runs | **Untested** |

### Models: the default 3B is weak at code

The default brain (Dolphin 3.0 Llama 3.2 3B Q4_K_M) is fine for chat but weak at writing code
and at sticking to the one-JSON-object tool protocol. Expect coder bots on it to fail, retry,
or give up on anything non-trivial. To give a coder bot a stronger **local** model:

1. Put a coder GGUF on disk (for example a Qwen2.5-Coder 7B Q4_K_M) next to your other models,
   such as `~/AI/models`. Nothing is downloaded for you.
2. Serve it from llama-server on `127.0.0.1:8080`. The swarm never talks to any other host or
   port. One llama-server serves one loaded model, so either switch the server to the coder
   GGUF while the swarm works, or use a llama-server setup that serves several models under
   names.
3. Set that bot's model alias to the model's name. It goes in the `model` field of the
   request. With no alias, a bot uses the chat model.

A 7B model on a CPU-only laptop is slow, and bots wait in one queue because there is one model.

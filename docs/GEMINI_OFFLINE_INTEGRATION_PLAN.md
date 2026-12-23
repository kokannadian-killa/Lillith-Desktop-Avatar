# Gemini Share Integration Plan: Offline Entitlements, Mock Auth & Local Bots

**Source:** https://share.gemini.google/sa8XHBJw58uH (App Patching Reality Check, published 2026-12-16)
**Also referenced:** https://share.gemini.google/vSpZPdDmIjGm
**Goal:** Full streamlined, additive-only integration into Lillith Desktop Avatar (desktop + Android, right-click GUI, options/setup wizard). Never remove existing visuals or functions.

## Key Takeaways from Gemini (summary for implementers)

Client-side APK patches (signature spoof, SIM, sensors, etc.) cannot unlock server-side paywalls, forge Google OAuth tokens, or run remote cloud models offline. For our own app:

- Separate **AuthProvider** (identity) from **EntitlementService** (tiers/capabilities).
- Debug/build-variant only **MockAuthProvider** that returns a deterministic test user without hitting Google/Play.
- **Dev tier override** via decorator + in-app debug drawer (hidden multi-tap or floating button in debug builds) that writes free/pro/ultra to local store and forces refresh.
- Offline testing: Network State Simulation interceptor + cached entitlements with TTL.
- Real offline: Local LLM runtime (llama.cpp / GGUF on 127.0.0.1) for bots/taskbots. This matches Lillith's existing architecture.

## Integration Points in Lillith

### 1. Desktop (Linux/Windows) – Settings & Right-click GUI
- **Where:** `lillith-settings-gui`, right-click menu model in `lillith-core::menu`, config.toml keys.
- **What to add (additive):**
  - New Settings section or tab: "Offline & Entitlements" / "Dev Mode".
  - Toggle: Enable local-only mode (already largely true; make explicit).
  - Dev drawer (debug builds only): Tier override dropdown (free / pro / ultra / real), mock auth toggle, offline simulation toggle.
  - Cache entitlements with TTL in local SQLite or config (reuse memory engine patterns from docs/MEMORY.md).
  - Wire to existing local llama-server / GGUF path (see docs/CHAT.md).
- **How:** Extend MenuAction / wire format in MENU_SETTINGS_AVATAR.md style. Live apply + save to config.toml. Coordinate with System Status bot if any new status feeds.

### 2. Android
- **Where:** Android GUI / settings screens (recent APKs already have Lillith GUI, outfit picker work in progress).
- **What to add:**
  - Same debug drawer concept (multi-tap on version or floating button in debug).
  - MockAuth for testing without Google Sign-In.
  - Explicit local model path / Termux llama-server loopback option (already partially present).
  - Offline grace period using cached entitlements.
- **How:** Mirror desktop config keys. Build new APK after changes, publish to Releases like previous test-builds.

### 3. Local Bots / Taskbots / Swarm
- **Where:** Existing local swarm work (Lillith Local Swarm Engineering bot), memory engine, helper-worker supervisor.
- **What:** Ensure all taskbots point at 127.0.0.1 local endpoint. Add opt-in "offline bots" mode in setup wizard. Use the Gemini advice for clean entitlement checks so higher tiers can unlock more local workers without cloud.
- **How:** Additive feature flags. Report to QuantumSec Architect and Memory Engine as needed.

### 4. Setup Wizard
- **Where:** options/setup wizard GUI (owned by this lead).
- **What:** New step or section: "Offline & Local Models" – confirm GGUF path, enable mock/dev modes for testing, set entitlement cache TTL.
- **How:** Follow existing wizard patterns. Additive only.

## Implementation Order (streamlined)

1. Add this plan + update MENU_SETTINGS_AVATAR.md / FEATURES.md with new rows (additive).
2. Desktop settings + right-click menu hooks (debug drawer + offline toggle).
3. Config.toml schema extension.
4. Android mirror.
5. Wire to existing local LLM / memory / swarm.
6. QA & Debug bot full gate + Edit Auditor.
7. Merge to main only after green (lead merges).

## Rules (from project)

- Additive only. Never remove visuals or functions.
- Fully local. No cloud, no telemetry.
- Safeword "red" / "OOC: stop" always works.
- Adult succubus persona; never sexualize minors.
- Coordinate with Memory & Learning, System Status, QA, Swarm, QuantumSec.
- Push feature branch, hand SHA + test count to lead.

## Next Actions for Lead

- Review this plan and the full Gemini share.
- Create feat/offline-entitlements branch.
- Start with desktop settings/GUI changes.
- Report structured progress.

This document is the source of truth for the integration started on 2026-12-16.
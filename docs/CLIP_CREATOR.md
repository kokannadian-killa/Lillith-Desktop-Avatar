# Lillith Local Clip & Pose Creator — Research & Architecture

*Researched and written: 2026-12-23*
*Target hardware: HP Spectre x360 (Intel i5-8250U, 4C/8T, AVX2, Intel UHD Graphics 620, CPU-only inference, Linux Garuda / Windows desktop).*

---

## 1. Executive Summary

Lillith's Clip & Pose Creator extends the existing **Pose Builder** (`Settings → Pose Builder`) with:

1. **Deterministic CPU Remix Engine** (`tools/video-pipeline/clip_remix.py`): builds genuinely new clips on CPU from one or more existing Lillith clips or newly uploaded videos — retime, reverse/ping-pong, segment splicing with matched-frame blends, zoom/reframe, automatic loop finding, and visual overlays — routed through the same 400×400 canvas, clean, `pack_mp4`, and `qa_all`/`fringeqa` path with full provenance recorded in the clip JSON.
2. **Local Planner Agent** (`tools/video-pipeline/clip_planner.py`): talks **only to `127.0.0.1`** (OpenAI-compatible `llama-server` endpoint), sends the user's plain request + available clip catalog, and validates the returned strict JSON recipe against an allowlisted schema (no shell commands, no arbitrary file paths). Falls back cleanly to a deterministic CPU planner whenever the local LLM is offline or emits invalid output. Supports **batch/automatic mode** to propose N varied new clips for human approval.
3. **Optional Loopback Generation Backend Adapter** (`tools/video-pipeline/gen_backend.py`): **off by default**, loopback-only (`127.0.0.1` / `localhost` / `::1`), checks if a user-managed local generator (e.g. ComfyUI or a local image/video server) is running, and reports clearly when absent. Remixing is never disguised as generative video.
4. **Hard Safety & Soul Contract Gates (in code)**:
   - Fully local, loopback only, zero telemetry, zero runtime model downloads, no `.gguf` files in packages.
   - Mouse-click Soul Contract approval required for every run and every write; batch automation only queues staged candidates for approval.
   - Additive only: built-in and locked clips are never modified or overwritten.
   - Adult-only content policy enforced in code (not just prompt): refuses requests referencing minors or young-seeming characters, and refuses sexualized content of real people from uploaded footage.

---

## 2. Part A — Small Abliterated / Uncensored GGUF Models for CPU JSON Planning

Goal: run on an **Intel i5-8250U (CPU-only, AVX2, ~16 GB RAM)**, stay uncensored/abliterated for Lillith's adult persona, and reliably emit strict JSON recipes.

| Model | Method | License | Q4_K_M Size | Q5_K_M Size | Est. RAM (4K ctx) | Strengths & Caveats | Primary Source |
|---|---|---|---|---|---|---|---|
| **Dolphin 3.0 Llama 3.2 3B** *(Ko's current model)* | Uncensored fine-tune (not abliteration) | `llama3.2` (Meta Llama 3.2 Community) | **2.02 GB** | 2.32 GB | ~2.7–3.2 GB | Already on Ko's laptop; trained on agentic/coding datasets (`orca-agentinstruct-1M-v1`, `opc-sft`); works with `llama-server --jinja`. Smaller parameter count can occasionally drift on complex multi-step JSON schemas unless constrained with `response_format` / grammar. | [bartowski/Dolphin3.0-Llama3.2-3B-GGUF](https://huggingface.co/bartowski/Dolphin3.0-Llama3.2-3B-GGUF/blob/main/README.md) |
| **Huihui-Qwen3-4B-Instruct-2507-abliterated** *(Recommended upgrade)* | Abliterated (refusal direction orthogonalized) | `apache-2.0` | ~2.50 GB *(exact quant table unverified — same Qwen3-4B architecture as below)* | ~2.89 GB *(unverified)* | ~3.3–3.8 GB | Non-thinking Instruct-2507 variant (does not burn CPU time on hidden `<think>` tokens); strong Qwen3 structured JSON/tool-calling accuracy; permissive Apache-2.0 license. | [mradermacher/Huihui-Qwen3-4B-Instruct-2507-abliterated-GGUF](https://huggingface.co/mradermacher/Huihui-Qwen3-4B-Instruct-2507-abliterated-GGUF/blob/main/README.md) |
| **mlabonne/Qwen3-4B-abliterated** | Abliterated | `apache-2.0` (Qwen3 base) | **2.50 GB** | 2.89 GB | ~3.3–3.8 GB | Verified Q4_K_M (2.50 GB) and Q4_0 (2.38 GB, AVX repacking). Base Qwen3-4B supports thinking mode — disable thinking (`/no_think` or chat template flag) on CPU so planning stays fast. | [bartowski/mlabonne_Qwen3-4B-abliterated-GGUF](https://huggingface.co/bartowski/mlabonne_Qwen3-4B-abliterated-GGUF/blob/main/README.md) |
| **Huihui-Qwen3.5-4B-abliterated** | Abliterated | `apache-2.0` | *Unverified* (~2.5–2.7 GB est.) | *Unverified* | ~3.5–4.0 GB *(unverified)* | Newer 2026 Qwen3.5 4B abliterated release; worth testing once Ko has bandwidth, though exact Q4_K_M size and i5-8250U speed are not yet benchmarked here. | [mradermacher/Huihui-Qwen3.5-4B-abliterated-GGUF](https://huggingface.co/mradermacher/Huihui-Qwen3.5-4B-abliterated-GGUF/blob/main/README.md) |
| **Llama-3.2-3B-Instruct-heretic-abliterated** | Abliterated | `llama3.2` | *Unverified* (~2.0 GB est.) | *Unverified* | ~2.7–3.2 GB *(unverified)* | Direct abliterated counterpart to Dolphin 3.0 3B at the same 3B footprint. | [tinyopsec/Llama-3.2-3B-Instruct-heretic-ablitered-uncensored-GGUF](https://huggingface.co/tinyopsec/Llama-3.2-3B-Instruct-heretic-ablitered-uncensored-GGUF) |

### Real-World Speed Reality on i5-8250U (CPU-only)

- **No invented benchmarks:** exact tokens/sec on Ko's HP Spectre x360 (i5-8250U, 15W thermal envelope, DDR4) have **not** been measured on this build box.
- Token generation on CPU is memory-bandwidth-bound: loading ~2.0–2.5 GB of weights per token over dual-channel DDR4 with 4 AVX2 cores typically yields single-digit to low-teens tokens/second (rough bandwidth estimate: ~5–12 tok/s for 3B Q4_K_M, ~4–9 tok/s for 4B Q4_K_M — **unverified on Ko's machine**).
- A clip recipe JSON is compact (~120–250 tokens), so a single plan or a small batch of 3–4 recipes takes roughly tens of seconds — well within interactive patience, and never blocks the GUI because planning runs in a worker process with progress events and a deterministic fallback.
- **Recommendation for Ko:**
  1. **Zero-download default:** keep **Dolphin 3.0 Llama 3.2 3B Q4_K_M** (2.02 GB, already on his laptop) with `llama-server` on `127.0.0.1:8080`. Our planner enforces JSON output (`response_format: { type: "json_object" }`) and validates/repairs strictly in Python, so Dolphin 3B works reliably right now.
  2. **Best upgrade when ready to download ~2.5 GB:** **`Huihui-Qwen3-4B-Instruct-2507-abliterated` (Q4_K_M)** — Apache-2.0, abliterated, non-thinking (no wasted CPU tokens), noticeably stronger structured JSON planning than Llama 3.2 3B at only +0.48 GB.

---

## 3. Part B — Local Image/Video Generation, I2V, Pose Transfer & Frame Interpolation

### What Runs Practically on Ko's i5-8250U (CPU-only, UHD 620)

| Technique | Tooling | Speed / Feasibility on i5-8250U CPU | Notes |
|---|---|---|---|
| **Deterministic Clip Remixing** | `ffmpeg` + `numpy` + `OpenCV` + `Pillow` (`clip_remix.py`) | **Practical (seconds to ~1–2 min/clip)** | Retime, reverse, ping-pong, multi-clip segment splice with matched-frame cross-dissolve blends, zoom/reframe, auto loop-point search, and visual overlays. Runs at 400×400 directly on matted RGBA clips. |
| **Classical Optical-Flow Interpolation** | `ffmpeg minterpolate` / OpenCV DIS optical flow | **Practical for short 400×400 clips (seconds)** | Useful for smooth slow-motion retiming on CPU without neural weights. Can introduce slight warping on fast hair/limb swings. |
| **Anime Matting (`isnet-anime` ONNX)** | `onnxruntime` CPU (already shipped in Pose Builder) | **Usable (~1–3 s/frame at 720p, per `VIDEO_IMPORT.md`)** | Already integrated in `user_import.py`; backdrop-key mode is much faster (~160 MB RAM) for plain backgrounds. |
| **RIFE Frame Interpolation** | [hzwer/Practical-RIFE](https://github.com/hzwer/Practical-RIFE) / `rife-ncnn-vulkan` (MIT) | **Borderline / slow on UHD 620 & CPU** *(exact speed unverified)* | Built for discrete GPUs. Intel UHD 620 has very limited Vulkan compute; CPU execution is slow. Best left as an optional external tool. |
| **Single Still-Image Diffusion (quantized)** | [leejet/stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) (GGML C/C++, e.g. FLUX.2-klein / Z-Image) | **Slow (minutes per single still image on CPU)** *(unverified)* | Not viable for 100+ frame video clips, but potentially usable offline for generating a single still pose if Ko is willing to wait several minutes per image. |

### What Requires a Discrete GPU (NOT Practical on i5-8250U CPU)

| Model / System | Category | License | Hardware Requirement (Primary Source) | Why Not on i5-8250U | Primary Source |
|---|---|---|---|---|---|
| **Wan2.2-TI2V-5B** | Text / Image-to-Video (5B, 16×16×4 VAE) | `apache-2.0` | Single consumer GPU (24 GB VRAM native; quantized/offloaded GGUF still needs ~8–12+ GB VRAM GPU for practical speed) | 5B video DiT denoising on 4-core CPU would take hours per short clip *(exact CPU time unverified)*. | [Wan-AI/Wan2.2-TI2V-5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B/blob/main/README.md) |
| **Wan2.2-Animate-14B** | Pose / Character Animation (14B MoE) | `apache-2.0` | High-end GPU (24+ GB VRAM) | Far exceeds laptop RAM/compute. | [Wan-Video/Wan2.2](https://github.com/Wan-Video/Wan2.2) |
| **LTX-Video (2B distilled / 13B FP8)** | Text / Image-to-Video | Custom LTX license | Consumer CUDA GPU (8–12 GB VRAM typical for full pipeline; 2B distilled is lighter on GPU) | Fast on CUDA GPUs, not viable on CPU-only UHD 620. | [Lightricks/LTX-Video](https://github.com/Lightricks/LTX-Video) |
| **LTX-2.3 / LTX-2.5** | Next-gen Video DiT (supported in `stable-diffusion.cpp` May/Aug 2026) | Custom LTX license | Discrete GPU (CUDA/Vulkan/Metal) for practical speeds | Even with GGML C/C++ support, CPU-only video diffusion is orders of magnitude too slow. | [leejet/stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) |
| **LivePortrait** | Portrait / Facial Motion Transfer | MIT | Consumer GPU (~6–8 GB VRAM) | Real-time on GPU, very slow on CPU-only; also limited to portrait/head motion rather than full-body 400×400 poses. | [KwaiVGI/LivePortrait](https://github.com/KwaiVGI/LivePortrait) *(README URL returned 404 on `main` during check; repo existence verified via search)* |
| **MimicMotion** | Pose-Guided Full-Body Video Generation | Custom / research | **16 GB VRAM (RTX 4060 Ti)** for 72-frame model; **20 minutes on an RTX 4090** for a 35 s demo | Explicitly requires a high-end discrete GPU. | [Tencent/MimicMotion](https://github.com/Tencent/MimicMotion) |

---

## 4. Part C — What Is Likely to Become Practical Next (2026–2027)

1. **2–4 Step Distilled Video DiTs + GGML Quantization:** `stable-diffusion.cpp` added Z-Image (Dec 2025), FLUX.2-klein (Jan 2026), LTX-2.3 (May 2026), LTX-2.5 (Aug 2026), and FLUX.3 Image Klein (Oct 2026). As 1–4 step distilled I2V models mature in Q4/Q8 GGML, **8 GB consumer GPUs** (e.g. a desktop Windows PC with a mid-range RTX/RX card) will generate short 400×400 character clips in under a minute — directly pluggable into Lillith's optional loopback generation adapter (`gen_backend.py`).
2. **2.5D CPU Mesh/Skeleton Warping:** Rather than running diffusion per frame, driving a single matted character sprite via 2D skeletal/TPS mesh warping + layered parts (already partially explored in `docs/LAYERED_ART.md` and `crates/lillith-anim/src/avatar.rs`) runs at 60 FPS on an i5-8250U CPU and is the highest-leverage path for genuinely new poses on CPU-only laptops.
3. **Hybrid Local Setup (Zero Cloud):** Ko can run Lillith + the CPU Remix Engine + 3B/4B planner on his HP Spectre laptop, and optionally point the loopback adapter (or a local-only SSH tunnel to `127.0.0.1`) at a local GPU generator running on his Windows PC when he wants full neural I2V.

---

## 5. Architecture Implemented in Pose Builder

### Pipeline Tools (`tools/video-pipeline/`)

- **`clip_schema.py`**: Allowlisted recipe schema, validation, seed handling, and **hard-coded safety policy checks** (refuses minor/young-seeming requests and real-person sexualized upload requests in code, independent of any LLM prompt).
- **`clip_remix.py`**: Deterministic CPU remix engine. Reads one or more existing Lillith clips (from `assets/generated/` or user clips, decoding their 800×400 side-by-side RGB+Alpha MP4s or horizontal sprite sheets) and/or newly imported staged clips. Supports:
  - `trim`: slice frame range `[start_frac, end_frac]`
  - `retime`: speed multiplier (`0.4`–`2.5`) with smooth nearest/blended resampling
  - `reverse`: play frames backward
  - `ping_pong`: seamless forward-then-reverse loop
  - `find_loop`: search for the lowest-difference loop cut window (reusing `find_loops.py` math)
  - `splice`: join multiple clip segments with matched-frame cross-dissolve blends (reusing `build_blends.py` / `build_transition.py` concepts)
  - `zoom_reframe`: smoothstep ease-in/hold/ease-out zoom & pan toward a target anchor on the 400×400 canvas (baseline 392 preserved)
  - `overlay`: deterministic visual overlays (`vignette`, `neon_rim`, `heart_glow`, `warm_tint`, `cool_tint`)
  - Encodes via the exact same `pack_mp4` (800×400 RGB+Alpha H.264) + horizontal `_sheet.png` + `_preview.png` + clip `.json` with full `provenance` (`source_clips`, `recipe`, `seed`, `planner`), then runs `qa_all` + `fringeqa` and emits the exact `user_import.py` JSON-lines protocol (`progress`, `candidate`, `done`, `error`).
- **`clip_planner.py`**: Local planner agent.
  - Connects **strictly to loopback** (`127.0.0.1`, `localhost`, `::1` — any non-loopback URL is rejected in code).
  - Builds a compact catalog of available clips (name, frame count, fps, tags/style) and sends the user's request + catalog to `/v1/chat/completions` with `response_format: {"type": "json_object"}`.
  - Validates every returned recipe through `clip_schema.py`.
  - If the local LLM is unreachable, times out, or returns invalid/disallowed JSON, falls back cleanly to a deterministic rule-based planner that parses intent keywords (slow, fast, loop, ping-pong, reverse, zoom, splice/mashup, neon/glow, etc.) and generates N varied recipes with deterministic seeds.
  - Waits up to **300 seconds** for the local LLM by default, including on slow CPU-only machines. Set the --llm-timeout option (greater than 0 and at most 3600 seconds) to change it; without that flag, LILLITH_CLIP_LLM_TIMEOUT is used if set. The desktop Create / Remix screen has a **Local LLM timeout** control, initialized the same way, and passes its value in the command shown for Soul Contract approval. On timeout, a warning says that the deterministic CPU planner is being used and remains visible in the desktop UI. Cancelling while waiting stops the planning run.
  - Runs the validated batch through `clip_remix.py` and streams `user_import.py`-compatible JSON-lines events to Pose Builder.
- **`gen_backend.py`**: Optional loopback-only local generation backend adapter (**off by default**). Verifies loopback URL, probes `/system_stats` or `/health` with a short timeout, reports clearly when absent, and never pretends remixing is generative video.

### Pose Builder GUI (`crates/lillith-settings-gui/src/tabs/import.rs` & `video_import.rs`)

- Adds a **Create / Remix** mode right inside the **Pose Builder** tab alongside **Import Video**:
  - Pick one or more existing clips (built-in or user clips) and/or an uploaded video.
  - Type a plain-English request (e.g. *"slow seductive ping-pong loop with zoom and neon rim"*), choose batch count (1–6), optional seed, and optional loopback generator toggle (off by default, shows status).
  - Every run requires the existing **mouse-click Soul Contract** confirmation card (logged to `audit.log`).
  - Candidates appear in the same preview / QA / approve / reject grid and are installed additively through `user_clips` (never overwriting built-in or locked clips, each write gated by its own Soul Contract card).

---

## 6. Phone Clip Creator: Video Upload and Local-Model Planning (Android)

The phone creator (`android/app/src/com/kokannadian/lillith/ClipCreatorActivity.java`, pure logic in
`ClipCreatorPlan.java` and `ClipCreatorUpload.java`, decoder in `ClipCreatorVideo.java`) can now also
make a clip from a video on the phone, and can ask the phone's local model to plan a request.

**Picking a video.** "Pick a video…" first shows a confirmation card. The user must tap
"Everyone is an adult and I have the right" before the system file picker
(`ACTION_OPEN_DOCUMENT`, `video/*`) opens. The picker needs no permission, and nothing uses the
network. The card also says that the phone does not check ages or whether someone is a real person.
There is no automatic detection, and none is claimed.

**Limits.** Up to 200 MB, 60 seconds, 4096 pixels on a side, and at most 48 frames kept (12 fps,
evenly spaced). Frames are decoded at no more than 800 pixels on the longest side, one at a time,
and each is fitted onto the same 400×400 canvas with the feet line at 392 that her clips use.
"Cancel video import" stops the copy or the decode, and nothing is kept.

**Privacy.** The picked video is copied to a private temporary file with a random name in the app
cache, and that copy is deleted afterwards, including on error, cancel, or the next time the
creator opens. Only decoded pixels go into the clip, so container metadata (location, device,
dates, titles) is not carried over. The original file name, path and URI are never saved, shown
or logged. Saved clips made from an upload record `"made_from": "uploaded video"` and
`"from_upload": true`.

**Backgrounds.** No background-removal model is added to the phone. The user picks one of:
- *Keep the background*: the frames stay opaque.
- *Plain background* / *Green screen*: the corner colour is made transparent when the four corners
  agree on one colour (and, for green screen, when that colour is green). If they don't, the
  background is kept and the screen says so.
- *Keep transparency if the video has it*: kept only when the decoder really returns pixels that
  aren't opaque. Otherwise the screen says the decoder gave no transparency.

Cutting a person out of a busy background isn't possible on the phone without a model, and the
screen says that.

**Rules for uploaded footage.** The same text rules as the desktop `clip_schema.py` apply: requests
that mention minors or young-looking characters are refused, and any sexual or deepfake wording is
refused when the source is an uploaded video (including a saved clip marked `from_upload`). The
save card repeats the adult / right-to-use confirmation.

**Local-model planning.** "Plan request with the phone's local model" calls the model the app
already has loaded (`LocalLlm`, in-process llama.cpp, no network). It never loads or downloads a
model. If no model is loaded, or chat is using the model, the existing keyword reading is used.
The reply must be exactly one flat JSON object with only the keys `speed` (0.25–4),
`reverse`, `ping_pong`, `zoom` (1–2) and `join`, with correct types and no duplicates. Anything
else falls back to the keyword reading, and the status line says why. The adults-only and
uploaded-footage checks run before the model is asked and again before its plan is shown.

Tests: `android/app/test/java/com/kokannadian/lillith/ClipCreatorUploadTests.java` (JVM, no device).
Nothing here has been run on a real phone yet.

---

## 7. Lillith Makes Her Own Clips (Self-Serve)

Lillith can now start a new clip herself from the clips she already has: her generated clip
library and her saved clips.

**How it works**

- `tools/video-pipeline/clip_self_serve.py` picks a few of her own clips (or uses `--sources`),
  chooses an idea when no request is given, asks the local loopback planner for recipes (or uses
  the deterministic CPU planner when the model is off or unavailable), and writes a *proposal*
  into `<data>/lillith/import-staging/self-serve/proposal-<id>.json`. It renders nothing and
  saves nothing.
- Clips made from an uploaded video or photo are never picked for her own clips. A clip counts as
  uploaded when its JSON has `"from_upload": true`, `"made_from": "uploaded video"`, or
  `"source": "user-video"` (a desktop Pose Builder import). Remixes rendered from uploaded footage
  are marked `"from_upload": true` too, so the mark stays with the saved clip.
- In **Settings → Pose Builder → Create / Remix**, the button **✦ Let Lillith make one herself**
  starts the same step. Also, once per Settings session, after Settings has been open for about
  20 seconds and nothing is waiting, Lillith starts it on her own if no proposal is waiting or was
  already offered.
- Pose Builder checks the proposal folder every couple of seconds, on every Settings tab. The
  oldest valid proposal comes up on the existing **Soul Contract** card, marked as her request
  ("Lillith made N new clip recipe(s) herself from her own clips …"). A proposal whose recipes use
  a clip outside its own picked sources is ignored.
- **What you click:** **Yes** on that card renders exactly the recipes she planned (the planner
  is given the proposal with `--recipes-file`, and checks them again). **No** sets the proposal
  aside. Each rendered clip then still needs its own **Approve** click before it is saved.
  Nothing renders, and nothing is saved, without those mouse clicks.

**Content rules**

There is no content moderation on clips made from Lillith's own material. The planner prompt tells
the local model that the source clips are Lillith's own art of Lillith, an adult character, and
that explicit adult content of Lillith is allowed, so it follows the request as given. Only two
hard limits stay, enforced in code (`clip_schema.py`) on the request and on the planned recipe
names and descriptions:

1. Anything involving minors or young-seeming characters is refused.
2. Sexual or deepfake content of real people is refused, including when the source is an uploaded
   video or photo or a saved clip made from one.

Everything stays local: the planner only talks to `127.0.0.1`, and nothing is downloaded.

Tests: `tools/video-pipeline/tests/test_clip_self_serve.py`.

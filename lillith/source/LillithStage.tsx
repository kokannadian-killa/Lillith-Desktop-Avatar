"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import manifest from "@/lib/motion-manifest.json";

type Reel = "rock" | "stage" | "city";

const REELS: { id: Reel; label: string; note: string }[] = [
  { id: "rock", label: "Void Rock", note: "moving4 · expression cycle" },
  { id: "stage", label: "White Stage", note: "moving5 · gesture loop" },
  { id: "city", label: "Neon Deck", note: "moving6 · city sample" },
];

const EVENTS: { id: string; label: string; line: string; mood: string }[] = [
  { id: "alert", label: "Alert", line: "Something just pinged. I'm on it.", mood: "alert" },
  { id: "busy", label: "CPU hot", line: "System's getting sharp… I like the heat.", mood: "excited" },
  { id: "sleep", label: "Idle", line: "You've been quiet. I'll stay close.", mood: "sleepy" },
  { id: "help", label: "Help", line: "Tell me what broke. I'll poke it.", mood: "playful" },
  { id: "vpn", label: "VPN", line: "Tunnel's up. Nobody sees us.", mood: "mischief" },
  { id: "battery", label: "Battery", line: "Power's low. Don't fade on me.", mood: "alert" },
  { id: "sync", label: "Sync", line: "Cloud's catching up. Twirl while we wait.", mood: "playful" },
  { id: "error", label: "Error", line: "That stack trace looked rude.", mood: "alert" },
];

const MOOD_COLOR: Record<string, string> = {
  playful: "#f472b6",
  alert: "#fb7185",
  sleepy: "#a78bfa",
  mischief: "#22d3ee",
  excited: "#f97316",
  warm: "#f9a8d4",
};

export function LillithStage() {
  const frames = manifest as {
    rock: string[];
    stage: string[];
    city: string[];
    sheets: string[];
    poses: { src: string; name: string }[];
  };

  const [reel, setReel] = useState<Reel>("rock");
  const [frame, setFrame] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState(1);
  const [sway, setSway] = useState(0.55);
  const [bounce, setBounce] = useState(0.45);
  const [mood, setMood] = useState("warm");
  const [line, setLine] = useState("2029 build. Motion samples are live — poke an event.");
  const [pose, setPose] = useState<string | null>(null);
  const [sheet, setSheet] = useState<string | null>(null);
  const [t, setT] = useState(0);
  const [sparks, setSparks] = useState<{ id: number; x: number; y: number }[]>([]);
  const idRef = useRef(1);

  const list = frames[reel];

  useEffect(() => {
    setFrame(0);
  }, [reel]);

  useEffect(() => {
    let raf = 0;
    let last = performance.now();
    let acc = 0;
    const step = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      last = now;
      setT((v) => v + dt);
      if (playing && !pose) {
        acc += dt * speed;
        const fps = reel === "city" ? 8 : reel === "stage" ? 10 : 12;
        const hop = 1 / fps;
        if (acc >= hop) {
          const hops = Math.floor(acc / hop);
          acc -= hops * hop;
          setFrame((f) => (f + hops) % list.length);
        }
      }
      raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [playing, speed, reel, list.length, pose]);

  const src = pose ?? list[frame] ?? list[0];

  const transform = useMemo(() => {
    const y = Math.sin(t * 1.6) * (6 + bounce * 10);
    const r = Math.sin(t * 0.9) * sway * 2.2;
    const s = 1 + Math.sin(t * 2.1) * bounce * 0.018;
    return `translateY(${y.toFixed(2)}px) rotate(${r.toFixed(2)}deg) scale(${s.toFixed(4)})`;
  }, [t, sway, bounce]);

  function burst() {
    const batch = Array.from({ length: 8 }, () => ({
      id: idRef.current++,
      x: 30 + Math.random() * 40,
      y: 20 + Math.random() * 50,
    }));
    setSparks((s) => [...s.slice(-24), ...batch]);
  }

  function reactTo(ev: (typeof EVENTS)[number]) {
    setMood(ev.mood);
    setLine(ev.line);
    setPose(null);
    setPlaying(true);
    burst();
  }

  return (
    <div className="min-h-screen bg-[#07010c] text-[#f8ecff]">
      <div className="pointer-events-none fixed inset-0 bg-[radial-gradient(ellipse_at_top,_rgba(192,38,211,0.22),_transparent_55%),radial-gradient(ellipse_at_bottom_right,_rgba(34,211,238,0.12),_transparent_40%)]" />
      <div className="relative mx-auto grid max-w-6xl gap-4 p-4 lg:grid-cols-[minmax(0,1fr)_320px]">
        <section className="stage-glow relative overflow-hidden rounded-3xl bg-black/70">
          <header className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
            <div>
              <p className="text-[11px] uppercase tracking-[0.28em] text-fuchsia-300/80">Companion · 2029</p>
              <h1 className="text-xl font-semibold">Lillith</h1>
            </div>
            <span
              className="rounded-full px-3 py-1 text-xs font-medium"
              style={{ background: `${MOOD_COLOR[mood] ?? "#f9a8d4"}22`, color: MOOD_COLOR[mood] ?? "#f9a8d4" }}
            >
              {mood}
            </span>
          </header>

          <div className="relative mx-auto flex h-[62vh] min-h-[420px] max-h-[760px] items-end justify-center">
            <img
              src={src}
              alt="Lillith motion frame"
              className="max-h-full w-auto max-w-[92%] select-none object-contain drop-shadow-[0_20px_40px_rgba(192,38,211,0.35)]"
              style={{ transform }}
              draggable={false}
            />
            {sparks.map((s) => (
              <span
                key={s.id}
                className="pointer-events-none absolute h-1.5 w-1.5 rounded-full bg-cyan-300 shadow-[0_0_8px_#67e8f9]"
                style={{ left: `${s.x}%`, top: `${s.y}%` }}
              />
            ))}
            <div className="absolute left-4 top-2 max-w-[70%] rounded-2xl rounded-bl-sm border border-white/10 bg-black/55 px-3 py-2 text-sm backdrop-blur">
              {line}
            </div>
          </div>

          <footer className="flex flex-wrap items-center gap-2 border-t border-white/10 px-4 py-3 text-sm">
            <button
              className="rounded-full bg-fuchsia-500 px-4 py-2 font-medium text-white"
              onClick={() => {
                setPlaying((p) => !p);
                setPose(null);
              }}
            >
              {playing && !pose ? "Pause" : "Play"}
            </button>
            <button
              className="rounded-full border border-white/15 px-4 py-2"
              onClick={() => {
                setFrame((f) => (f + 1) % list.length);
                setPlaying(false);
                setPose(null);
              }}
            >
              Step
            </button>
            <span className="text-xs text-white/50">
              frame {frame + 1}/{list.length}
            </span>
          </footer>
        </section>

        <aside className="flex flex-col gap-3">
          <div className="rounded-2xl border border-white/10 bg-white/5 p-3">
            <p className="mb-2 text-xs uppercase tracking-widest text-white/50">Motion samples</p>
            <div className="grid gap-2">
              {REELS.map((r) => (
                <button
                  key={r.id}
                  onClick={() => {
                    setReel(r.id);
                    setPose(null);
                    setPlaying(true);
                    setLine(r.note);
                  }}
                  className={`rounded-xl px-3 py-2 text-left ${reel === r.id ? "bg-fuchsia-500/30 ring-1 ring-fuchsia-300" : "bg-black/30"}`}
                >
                  <div className="text-sm font-medium">{r.label}</div>
                  <div className="text-[11px] text-white/50">{r.note}</div>
                </button>
              ))}
            </div>
          </div>

          <div className="rounded-2xl border border-white/10 bg-white/5 p-3">
            <p className="mb-2 text-xs uppercase tracking-widest text-white/50">Spring feel</p>
            <label className="mb-2 block text-xs text-white/70">
              Playback {speed.toFixed(2)}×
              <input
                className="mt-1 w-full accent-fuchsia-400"
                type="range"
                min={0.35}
                max={2.2}
                step={0.05}
                value={speed}
                onChange={(e) => setSpeed(Number(e.target.value))}
              />
            </label>
            <label className="mb-2 block text-xs text-white/70">
              Sway {sway.toFixed(2)}
              <input
                className="mt-1 w-full accent-cyan-300"
                type="range"
                min={0}
                max={1.4}
                step={0.02}
                value={sway}
                onChange={(e) => setSway(Number(e.target.value))}
              />
            </label>
            <label className="block text-xs text-white/70">
              Breath bounce {bounce.toFixed(2)}
              <input
                className="mt-1 w-full accent-pink-400"
                type="range"
                min={0}
                max={1.2}
                step={0.02}
                value={bounce}
                onChange={(e) => setBounce(Number(e.target.value))}
              />
            </label>
          </div>

          <div className="rounded-2xl border border-white/10 bg-white/5 p-3">
            <p className="mb-2 text-xs uppercase tracking-widest text-white/50">System events</p>
            <div className="grid grid-cols-2 gap-2">
              {EVENTS.map((ev) => (
                <button
                  key={ev.id}
                  className="rounded-lg bg-black/40 px-2 py-2 text-xs hover:bg-fuchsia-500/20"
                  onClick={() => reactTo(ev)}
                >
                  {ev.label}
                </button>
              ))}
            </div>
          </div>
        </aside>

        <section className="lg:col-span-2">
          <p className="mb-2 text-xs uppercase tracking-widest text-white/50">Pose stills</p>
          <div className="flex gap-2 overflow-x-auto pb-2">
            {frames.poses.map((p) => (
              <button
                key={p.src}
                onClick={() => {
                  setPose(p.src);
                  setPlaying(false);
                  setLine(p.name.replace(/([A-Z])/g, " $1").trim());
                  burst();
                }}
                className="shrink-0 overflow-hidden rounded-xl border border-white/10 bg-black/40"
              >
                <img src={p.src} alt={p.name} className="h-28 w-24 object-cover" />
              </button>
            ))}
          </div>
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            {frames.sheets.map((s, i) => (
              <button key={s} onClick={() => setSheet(s)} className="overflow-hidden rounded-2xl border border-white/10">
                <img src={s} alt={`Pose sheet ${i + 1}`} className="h-40 w-full object-cover object-top" />
                <span className="block px-3 py-2 text-left text-xs text-white/60">Reference sheet {i + 1}</span>
              </button>
            ))}
          </div>
        </section>
      </div>

      {sheet && (
        <button
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4"
          onClick={() => setSheet(null)}
        >
          <img src={sheet} alt="Pose sheet" className="max-h-[90vh] max-w-full rounded-xl" />
        </button>
      )}
    </div>
  );
}

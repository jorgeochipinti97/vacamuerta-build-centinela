"use client";

import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { ArrowLeft, ArrowRight, Compass, Eye, RotateCcw } from "lucide-react";
import {
  ThreeDeckCanvas,
  type NodeLabelProjection,
} from "@/components/ThreeDeckCanvas";

const TONE_DOT: Record<NodeLabelProjection["tone"], string> = {
  white: "bg-white",
  amber: "bg-amber-400",
  rose: "bg-rose-500",
  emerald: "bg-emerald-400",
};

export default function PitchDeckPage() {
  const [slide, setSlide] = useState(0);
  const [seconds, setSeconds] = useState(0);
  const [running, setRunning] = useState(false);
  const [freeExplore, setFreeExplore] = useState(false);
  const [nodeLabels, setNodeLabels] = useState<NodeLabelProjection[]>([]);

  const TOTAL_SLIDES = 4;

  const handleProjectLabels = useCallback((next: NodeLabelProjection[]) => {
    setNodeLabels(next);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "ArrowRight" || e.key === " ") {
        e.preventDefault();
        setSlide((s) => Math.min(TOTAL_SLIDES - 1, s + 1));
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setSlide((s) => Math.max(0, s - 1));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(id);
  }, [running]);

  const mins = String(Math.floor(seconds / 60)).padStart(2, "0");
  const secs = String(seconds % 60).padStart(2, "0");

  return (
    <div className="relative min-h-screen overflow-hidden bg-black text-white flex flex-col justify-between">
      <div className="fixed inset-0 z-[1] pointer-events-none bg-[radial-gradient(circle_at_75%_45%,rgba(56,189,248,0.06),transparent_50%),linear-gradient(90deg,#000000_0%,rgba(0,0,0,0.82)_42%,rgba(0,0,0,0.1)_100%)]" />

      <ThreeDeckCanvas
        slideIndex={slide}
        freeExplore={freeExplore}
        onProjectLabels={handleProjectLabels}
      />

      {/* Crisp Vercel-style Node Labels */}
      <div className="fixed inset-0 z-[5] pointer-events-none overflow-hidden">
        {nodeLabels
          .filter((l) => l.visible)
          .map((l) => (
            <div
              key={l.id}
              style={{
                transform: `translate3d(${l.x}px, ${l.y}px, 0) translate(-50%, -155%)`,
              }}
              className="absolute top-0 left-0 rounded-md border border-white/15 bg-black/75 backdrop-blur-sm px-2 py-1 whitespace-nowrap"
            >
              <div className="flex items-center gap-1.5">
                <span className={`h-1.5 w-1.5 rounded-full ${TONE_DOT[l.tone]}`} />
                <span className="font-mono text-[10px] font-semibold text-white">
                  {l.title}
                </span>
              </div>
              <div className="font-mono text-[9px] text-neutral-400">
                {l.sub}
              </div>
            </div>
          ))}
      </div>

      <header className="relative z-10 px-8 py-5 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <span className="h-2.5 w-2.5 rounded-full bg-white" />
          <span className="text-sm font-semibold tracking-tight">NexoCert</span>
          <span className="font-mono text-xs text-neutral-500">
            0{slide + 1} / 0{TOTAL_SLIDES}
          </span>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => setFreeExplore((v) => !v)}
            className={`inline-flex items-center gap-1.5 rounded-full border px-3.5 py-1.5 text-xs font-medium transition ${
              freeExplore
                ? "border-white bg-white text-black"
                : "border-white/15 bg-black/60 text-neutral-300 hover:border-white/40"
            }`}
          >
            {freeExplore ? <Eye className="h-3.5 w-3.5" /> : <Compass className="h-3.5 w-3.5" />}
            {freeExplore ? "Ver pitch" : "Vista 3D"}
          </button>

          <div className="hidden sm:inline-flex items-center gap-2 rounded-full border border-white/15 bg-black/60 px-3 py-1.5 font-mono text-xs">
            <span className={seconds > 120 ? "text-rose-400" : "text-white"}>
              {mins}:{secs}
            </span>
            <span className="text-neutral-600">/ 02:00</span>
            <button
              type="button"
              onClick={() => setRunning((r) => !r)}
              className="text-neutral-300 hover:text-white underline-offset-2 hover:underline"
            >
              {running ? "pausa" : "play"}
            </button>
            <button
              type="button"
              onClick={() => {
                setRunning(false);
                setSeconds(0);
              }}
              className="text-neutral-500 hover:text-white"
              title="Reset"
            >
              <RotateCcw className="h-3 w-3" />
            </button>
          </div>

          <Link
            href="/"
            className="inline-flex items-center gap-1.5 rounded-full bg-white text-black hover:bg-neutral-200 px-4 py-1.5 text-xs font-medium transition"
          >
            Demo en vivo
            <ArrowRight className="h-3.5 w-3.5" />
          </Link>
        </div>
      </header>

      <main className="relative z-10 flex-1 flex items-center px-8 md:px-16 pointer-events-none">
        {freeExplore ? (
          <div className="pointer-events-auto rounded-full border border-white/15 bg-black/75 px-4 py-2 font-mono text-xs text-neutral-300">
            Arrastrá para rotar · Rueda para zoom
          </div>
        ) : (
          <div className="pointer-events-auto max-w-xl">
            {/* 1. PORTADA */}
            {slide === 0 && (
              <>
                <p className="font-mono text-xs tracking-[0.16em] uppercase text-neutral-500 mb-5">
                  Vaca Muerta Build · L08 + L22
                </p>
                <h1 className="text-6xl md:text-8xl font-semibold tracking-[-0.05em] leading-[0.95] bg-gradient-to-b from-white via-white to-neutral-500 bg-clip-text text-transparent">
                  NexoCert
                </h1>
                <p className="mt-6 text-lg text-neutral-300 leading-relaxed max-w-md">
                  ¿Cómo conciliás cientos de partes de campo sin frenar la operación ni tocar el ERP?
                </p>
                <p className="mt-2 text-sm text-neutral-500">
                  Conciliación N-a-N con Grafos, MCP y WhatsApp.
                </p>
              </>
            )}

            {/* 2. EL PROBLEMA */}
            {slide === 1 && (
              <>
                <p className="text-sm text-neutral-400 mb-4">
                  ¿Cuánto tiempo y plata se pierde hoy cruzando papeles en Excel?
                </p>
                <h1 className="text-5xl md:text-7xl font-semibold tracking-[-0.045em] leading-[0.98] bg-gradient-to-b from-white via-white to-neutral-500 bg-clip-text text-transparent">
                  1 Orden de Compra.
                  <br />
                  200 papeles sueltos.
                </h1>
                <p className="mt-6 text-lg text-neutral-400 leading-relaxed max-w-md">
                  En campo mandan remitos, standby y partes por WhatsApp.
                  Conciliarlos a mano traba pagos y deja trabajo firmado sin cobrar.
                </p>
              </>
            )}

            {/* 3. LA SOLUCIÓN */}
            {slide === 2 && (
              <>
                <p className="text-sm text-neutral-400 mb-4">
                  ¿Qué pasa si la IA solo lee WhatsApp y un grafo exacto calcula cada centavo?
                </p>
                <h1 className="text-4xl md:text-6xl font-semibold tracking-[-0.045em] leading-[1.02] bg-gradient-to-b from-white via-white to-neutral-500 bg-clip-text text-transparent">
                  La IA lee WhatsApp.
                  <br />
                  El grafo hace las cuentas.
                </h1>

                <div className="mt-8 space-y-4 border-l border-white/15 pl-5">
                  <div>
                    <div className="text-sm font-medium text-white flex items-center gap-2">
                      <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                      1. WhatsApp real (Baileys)
                    </div>
                    <p className="text-sm text-neutral-400 mt-0.5">
                      Foto de remito, audio de standby o PDF sin tocar el ERP.
                    </p>
                  </div>

                  <div>
                    <div className="text-sm font-medium text-white flex items-center gap-2">
                      <span className="h-1.5 w-1.5 rounded-full bg-sky-400" />
                      2. Grafo determinista en Rust + MCP
                    </div>
                    <p className="text-sm text-neutral-400 mt-0.5">
                      Cruza relaciones N-a-N al centavo: detecta doble facturación (L08) y trabajo huérfano sin certificar (L22).
                    </p>
                  </div>

                  <div>
                    <div className="text-sm font-medium text-white flex items-center gap-2">
                      <span className="h-1.5 w-1.5 rounded-full bg-rose-500" />
                      3. Reclamo inmediato
                    </div>
                    <p className="text-sm text-neutral-400 mt-0.5">
                      Dispara la observación por WhatsApp citando IDs y monto exacto.
                    </p>
                  </div>
                </div>
              </>
            )}

            {/* 4. ENDING + DEMO EN VIVO */}
            {slide === 3 && (
              <>
                <p className="text-sm text-neutral-400 mb-4">
                  ¿Qué encuentra hoy sobre 12 pozos reales y cuándo arrancamos un piloto?
                </p>
                <h1 className="text-5xl md:text-7xl font-semibold tracking-[-0.045em] leading-[0.98] bg-gradient-to-b from-white via-white to-neutral-500 bg-clip-text text-transparent">
                  Cero alucinaciones.
                  <br />
                  Cero plata trabada.
                </h1>

                <div className="mt-8 flex flex-wrap gap-10">
                  <div>
                    <div className="text-3xl font-semibold tracking-[-0.04em] tabular-nums text-white">
                      12
                    </div>
                    <div className="font-mono text-[11px] text-neutral-500 mt-1">
                      Pozos reales Neuquén
                    </div>
                  </div>
                  <div>
                    <div className="text-3xl font-semibold tracking-[-0.04em] tabular-nums text-rose-400">
                      $90k
                    </div>
                    <div className="font-mono text-[11px] text-neutral-500 mt-1">
                      Desvíos (L08)
                    </div>
                  </div>
                  <div>
                    <div className="text-3xl font-semibold tracking-[-0.04em] tabular-nums text-amber-400">
                      $22.5k
                    </div>
                    <div className="font-mono text-[11px] text-neutral-500 mt-1">
                      Sin certificar (L22)
                    </div>
                  </div>
                </div>

                <div className="mt-8 flex flex-wrap items-center gap-4">
                  <Link
                    href="/"
                    className="inline-flex items-center gap-2 rounded-full bg-white text-black hover:bg-neutral-200 px-6 py-3 text-sm font-medium transition"
                  >
                    Abrir Demo en Vivo
                    <ArrowRight className="h-4 w-4" />
                  </Link>
                  <span className="font-mono text-xs text-neutral-500">
                    Piloto en 48h sin tocar el ERP
                  </span>
                </div>
              </>
            )}
          </div>
        )}
      </main>

      <footer className="relative z-10 px-8 py-6 flex items-center justify-between">
        <button
          type="button"
          disabled={slide === 0}
          onClick={() => setSlide((s) => Math.max(0, s - 1))}
          className="inline-flex items-center gap-1.5 text-xs text-neutral-400 hover:text-white disabled:opacity-20 transition"
        >
          <ArrowLeft className="h-3.5 w-3.5" />
          Anterior
        </button>

        <div className="flex items-center gap-2">
          {[0, 1, 2, 3].map((idx) => (
            <button
              key={idx}
              type="button"
              onClick={() => setSlide(idx)}
              className={`h-1 rounded-full transition-all ${
                idx === slide ? "w-8 bg-white" : "w-2 bg-white/25 hover:bg-white/50"
              }`}
            />
          ))}
        </div>

        <button
          type="button"
          disabled={slide === TOTAL_SLIDES - 1}
          onClick={() => setSlide((s) => Math.min(TOTAL_SLIDES - 1, s + 1))}
          className="inline-flex items-center gap-1.5 text-xs text-neutral-300 hover:text-white disabled:opacity-20 transition"
        >
          Siguiente
          <ArrowRight className="h-3.5 w-3.5" />
        </button>
      </footer>
    </div>
  );
}

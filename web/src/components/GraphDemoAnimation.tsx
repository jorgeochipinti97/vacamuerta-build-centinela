"use client";

import { useEffect, useMemo, useState } from "react";
import {
  Background,
  MarkerType,
  ReactFlow,
  type Edge,
  type Node,
} from "@xyflow/react";
import { Pause, Play, RotateCcw, SkipForward, Sparkles } from "lucide-react";
import { GraphNodeCard } from "@/components/GraphNodeCard";
import type { ConciliationStatus, NodeKind } from "@/lib/types";

const nodeTypes = { nexocertNode: GraphNodeCard };

interface DemoStep {
  title: string;
  badge: string;
  explanation: string;
  nodes: {
    id: string;
    kind: NodeKind;
    label: string;
    subtitle: string;
    amount_cents: number;
    status: ConciliationStatus;
    column: number;
    x: number;
    y: number;
    highlighted?: boolean;
  }[];
  edges: {
    id: string;
    source: string;
    target: string;
    label: string;
    color: "green" | "yellow" | "red";
    dashed?: boolean;
    animated?: boolean;
  }[];
}

const DEMO_STEPS: DemoStep[] = [
  {
    title: "1. Contrato base en el grafo (OC Marco)",
    badge: "COLUMNA 1 · CONTRATO",
    explanation:
      "Todo arranca con la Orden de Compra Marco (OC-9041) en La Calera: fija tope (USD 180k) y tarifas vigentes (Arena USD 140/tn · Standby USD 320/h).",
    nodes: [
      {
        id: "OC-9041",
        kind: "OC_MARCO",
        label: "OC-9041",
        subtitle: "Transportes del Sur · USD 140/tn",
        amount_cents: 18000000,
        status: "OK",
        column: 0,
        x: 30,
        y: 190,
        highlighted: true,
      },
    ],
    edges: [],
  },
  {
    title: "2. Ingresan partes y remitos desde campo",
    badge: "ARISTAS [AUTORIZA]",
    explanation:
      "Los supervisores mandan partes diarios y remitos por WhatsApp o planilla. El grafo conecta la OC con cada respaldo físico ejecutado en el pozo.",
    nodes: [
      {
        id: "OC-9041",
        kind: "OC_MARCO",
        label: "OC-9041",
        subtitle: "Transportes del Sur · USD 140/tn",
        amount_cents: 18000000,
        status: "OK",
        column: 0,
        x: 20,
        y: 190,
      },
      {
        id: "PD-405",
        kind: "PARTE_DIARIO",
        label: "PD-405",
        subtitle: "10.0h op · Doble firma OK",
        amount_cents: 450000,
        status: "OK",
        column: 1,
        x: 290,
        y: 30,
        highlighted: true,
      },
      {
        id: "REM-891",
        kind: "REMITO",
        label: "REM-891",
        subtitle: "60 tn Arena · USD 140/tn",
        amount_cents: 840000,
        status: "OK",
        column: 1,
        x: 290,
        y: 175,
        highlighted: true,
      },
      {
        id: "REM-890",
        kind: "REMITO",
        label: "REM-890",
        subtitle: "60 tn Arena · USD 140/tn",
        amount_cents: 840000,
        status: "OK",
        column: 1,
        x: 290,
        y: 320,
        highlighted: true,
      },
    ],
    edges: [
      { id: "e1", source: "OC-9041", target: "PD-405", label: "AUTORIZA", color: "green", animated: true },
      { id: "e2", source: "OC-9041", target: "REM-891", label: "AUTORIZA", color: "green", animated: true },
      { id: "e3", source: "OC-9041", target: "REM-890", label: "AUTORIZA", color: "green", animated: true },
    ],
  },
  {
    title: "3. Motor detecta trabajo ejecutado sin cobrar (L22)",
    badge: "GRADO DE SALIDA = 0",
    explanation:
      "PD-405 tiene firma de contratista y comitente, pero 0 aristas hacia Certificaciones. NexoCert lo marca en AMARILLO: USD 4.500 hechos que nadie certificó.",
    nodes: [
      {
        id: "OC-9041",
        kind: "OC_MARCO",
        label: "OC-9041",
        subtitle: "Transportes del Sur · USD 140/tn",
        amount_cents: 18000000,
        status: "OK",
        column: 0,
        x: 20,
        y: 190,
      },
      {
        id: "PD-405",
        kind: "PARTE_DIARIO",
        label: "PD-405 (HUÉRFANO)",
        subtitle: "Firmado sin certificar · L22",
        amount_cents: 450000,
        status: "OBSERVADO",
        column: 1,
        x: 290,
        y: 30,
        highlighted: true,
      },
      {
        id: "REM-891",
        kind: "REMITO",
        label: "REM-891",
        subtitle: "60 tn Arena · USD 140/tn",
        amount_cents: 840000,
        status: "OK",
        column: 1,
        x: 290,
        y: 175,
      },
      {
        id: "REM-890",
        kind: "REMITO",
        label: "REM-890",
        subtitle: "60 tn Arena · USD 140/tn",
        amount_cents: 840000,
        status: "OK",
        column: 1,
        x: 290,
        y: 320,
      },
      {
        id: "CERT-01",
        kind: "CERTIFICACION",
        label: "CERT-9041-01",
        subtitle: "Semana 1 · APROBADA",
        amount_cents: 840000,
        status: "OK",
        column: 2,
        x: 560,
        y: 175,
      },
      {
        id: "FAC-18105",
        kind: "FACTURA",
        label: "0004-00018105",
        subtitle: "Facturada semana pasada",
        amount_cents: 840000,
        status: "OK",
        column: 3,
        x: 820,
        y: 175,
      },
    ],
    edges: [
      { id: "e1", source: "OC-9041", target: "PD-405", label: "SIN RESPALDO L22", color: "yellow", animated: true },
      { id: "e2", source: "OC-9041", target: "REM-891", label: "AUTORIZA", color: "green" },
      { id: "e3", source: "OC-9041", target: "REM-890", label: "AUTORIZA", color: "green" },
      { id: "e4", source: "REM-891", target: "CERT-01", label: "RESPALDA", color: "green" },
      { id: "e5", source: "CERT-01", target: "FAC-18105", label: "FACTURADA_EN", color: "green" },
    ],
  },
  {
    title: "4. Alerta ROJA: Doble facturación + Desvío de 30 tn (L08)",
    badge: "GRADO DE SALIDA > 1",
    explanation:
      "Entra FAC-18291 cobrando 210 tn. El grafo ve que REM-891 tiene grado de salida 2 (ya fue facturado en FAC-18105) y que hay 30 tn sin respaldo (USD 4.200).",
    nodes: [
      {
        id: "OC-9041",
        kind: "OC_MARCO",
        label: "OC-9041",
        subtitle: "Transportes del Sur · USD 140/tn",
        amount_cents: 18000000,
        status: "OK",
        column: 0,
        x: 20,
        y: 190,
      },
      {
        id: "PD-405",
        kind: "PARTE_DIARIO",
        label: "PD-405",
        subtitle: "Firmado sin certificar · L22",
        amount_cents: 450000,
        status: "OBSERVADO",
        column: 1,
        x: 290,
        y: 25,
      },
      {
        id: "REM-891",
        kind: "REMITO",
        label: "REM-891 (DUPLICADO)",
        subtitle: "Aparece en 2 facturas · USD 8.400",
        amount_cents: 840000,
        status: "BLOQUEADO",
        column: 1,
        x: 290,
        y: 170,
        highlighted: true,
      },
      {
        id: "REM-890",
        kind: "REMITO",
        label: "REM-890",
        subtitle: "60 tn Arena · USD 140/tn",
        amount_cents: 840000,
        status: "OK",
        column: 1,
        x: 290,
        y: 315,
      },
      {
        id: "CERT-01",
        kind: "CERTIFICACION",
        label: "CERT-9041-01",
        subtitle: "Semana 1 · APROBADA",
        amount_cents: 840000,
        status: "OK",
        column: 2,
        x: 560,
        y: 150,
      },
      {
        id: "CERT-02",
        kind: "CERTIFICACION",
        label: "CERT-9041-02",
        subtitle: "Semana 2 · OBSERVADA",
        amount_cents: 2940000,
        status: "BLOQUEADO",
        column: 2,
        x: 560,
        y: 300,
        highlighted: true,
      },
      {
        id: "FAC-18105",
        kind: "FACTURA",
        label: "0004-00018105",
        subtitle: "Facturada S1",
        amount_cents: 840000,
        status: "OK",
        column: 3,
        x: 820,
        y: 150,
      },
      {
        id: "FAC-18291",
        kind: "FACTURA",
        label: "0004-00018291",
        subtitle: "Cobra 210t (+30t = USD 4.200)",
        amount_cents: 2940000,
        status: "BLOQUEADO",
        column: 3,
        x: 820,
        y: 300,
        highlighted: true,
      },
    ],
    edges: [
      { id: "e1", source: "OC-9041", target: "PD-405", label: "L22", color: "yellow" },
      { id: "e2", source: "OC-9041", target: "REM-891", label: "AUTORIZA", color: "red", dashed: true, animated: true },
      { id: "e3", source: "OC-9041", target: "REM-890", label: "AUTORIZA", color: "green" },
      { id: "e4", source: "REM-891", target: "CERT-01", label: "RESPALDA (1)", color: "red", dashed: true, animated: true },
      { id: "e5", source: "REM-891", target: "CERT-02", label: "DOBLE (2)", color: "red", dashed: true, animated: true },
      { id: "e6", source: "REM-890", target: "CERT-02", label: "RESPALDA", color: "green" },
      { id: "e7", source: "CERT-01", target: "FAC-18105", label: "FACTURADA_EN", color: "green" },
      { id: "e8", source: "CERT-02", target: "FAC-18291", label: "BLOQUEADA", color: "red", dashed: true, animated: true },
    ],
  },
  {
    title: "5. Audio/Foto por WhatsApp: Standby sin firma al instante",
    badge: "IA EXTRAE · GRAFO CALCULA",
    explanation:
      "Llega un audio por WhatsApp: '3 hs de standby en LCav-12'. La IA extrae el JSON, el grafo suma PD-408 (USD 960), detecta falta de firma de comitente y responde pidiendo el aval.",
    nodes: [
      {
        id: "OC-9041",
        kind: "OC_MARCO",
        label: "OC-9041",
        subtitle: "Transportes del Sur · USD 140/tn",
        amount_cents: 18000000,
        status: "OK",
        column: 0,
        x: 20,
        y: 190,
      },
      {
        id: "PD-408",
        kind: "PARTE_DIARIO",
        label: "PD-408 (WHATSAPP LIVE)",
        subtitle: "3.0h standby · Falta firma sup.",
        amount_cents: 96000,
        status: "OBSERVADO",
        column: 1,
        x: 290,
        y: 10,
        highlighted: true,
      },
      {
        id: "PD-405",
        kind: "PARTE_DIARIO",
        label: "PD-405",
        subtitle: "Firmado sin certificar · L22",
        amount_cents: 450000,
        status: "OBSERVADO",
        column: 1,
        x: 290,
        y: 145,
      },
      {
        id: "REM-891",
        kind: "REMITO",
        label: "REM-891 (DUPLICADO)",
        subtitle: "Aparece en 2 facturas · USD 8.400",
        amount_cents: 840000,
        status: "BLOQUEADO",
        column: 1,
        x: 290,
        y: 280,
      },
      {
        id: "CERT-02",
        kind: "CERTIFICACION",
        label: "CERT-9041-02",
        subtitle: "Semana 2 · OBSERVADA",
        amount_cents: 2940000,
        status: "BLOQUEADO",
        column: 2,
        x: 560,
        y: 280,
      },
      {
        id: "FAC-18291",
        kind: "FACTURA",
        label: "0004-00018291",
        subtitle: "Cobra 210t (+30t = USD 4.200)",
        amount_cents: 2940000,
        status: "BLOQUEADO",
        column: 3,
        x: 820,
        y: 280,
      },
    ],
    edges: [
      { id: "e0", source: "OC-9041", target: "PD-408", label: "STANDBY SIN AVAL", color: "yellow", animated: true },
      { id: "e1", source: "OC-9041", target: "PD-405", label: "L22", color: "yellow" },
      { id: "e2", source: "OC-9041", target: "REM-891", label: "AUTORIZA", color: "red", dashed: true, animated: true },
      { id: "e5", source: "REM-891", target: "CERT-02", label: "DOBLE (2)", color: "red", dashed: true, animated: true },
      { id: "e8", source: "CERT-02", target: "FAC-18291", label: "BLOQUEADA", color: "red", dashed: true, animated: true },
    ],
  },
];

export function GraphDemoAnimation() {
  const [stepIdx, setStepIdx] = useState(0);
  const [playing, setPlaying] = useState(true);

  useEffect(() => {
    if (!playing) return;
    const timer = setInterval(() => {
      setStepIdx((prev) => (prev + 1) % DEMO_STEPS.length);
    }, 3200);
    return () => clearInterval(timer);
  }, [playing]);

  const step = DEMO_STEPS[stepIdx];

  const { nodes, edges } = useMemo(() => {
    const rfNodes: Node[] = step.nodes.map((n) => ({
      id: n.id,
      type: "nexocertNode",
      position: { x: n.x, y: n.y },
      data: {
        id: n.id,
        kind: n.kind,
        oc_id: "OC-9041",
        label: n.label,
        subtitle: n.subtitle,
        amount_cents: n.amount_cents,
        status: n.status,
        column: n.column,
        meta: {},
        highlighted: n.highlighted,
      },
    }));

    const rfEdges: Edge[] = step.edges.map((e) => {
      const stroke =
        e.color === "red"
          ? "#f43f5e"
          : e.color === "yellow"
            ? "#f59e0b"
            : "#10b981";
      return {
        id: e.id,
        source: e.source,
        target: e.target,
        label: e.label,
        animated: Boolean(e.animated),
        style: {
          stroke,
          strokeWidth: e.color === "red" ? 2.6 : 2,
          strokeDasharray: e.dashed ? "6 4" : undefined,
        },
        labelStyle: { fill: "#e2e8f0", fontSize: 9, fontWeight: 700 },
        labelBgStyle: { fill: "#0f172a", fillOpacity: 0.9 },
        markerEnd: { type: MarkerType.ArrowClosed, color: stroke },
      };
    });

    return { nodes: rfNodes, edges: rfEdges };
  }, [step]);

  return (
    <div className="flex flex-col h-full">
      <div className="px-4 py-2.5 border-b border-slate-800 bg-slate-900/80 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Sparkles className="h-4 w-4 text-amber-400" />
          <span className="text-xs font-bold text-white">{step.title}</span>
          <span className="text-[10px] font-mono px-2 py-0.5 rounded bg-sky-500/15 text-sky-300 border border-sky-500/30">
            {step.badge}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setPlaying((p) => !p)}
            className="inline-flex items-center gap-1 text-[11px] font-semibold px-2.5 py-1 rounded-lg bg-emerald-600/80 hover:bg-emerald-500 text-white transition"
          >
            {playing ? <Pause className="h-3 w-3" /> : <Play className="h-3 w-3" />}
            {playing ? "Pausar" : "Reproducir"}
          </button>
          <button
            type="button"
            onClick={() => {
              setPlaying(false);
              setStepIdx((prev) => (prev + 1) % DEMO_STEPS.length);
            }}
            className="inline-flex items-center gap-1 text-[11px] px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-slate-200"
          >
            <SkipForward className="h-3 w-3" />
            Paso
          </button>
          <button
            type="button"
            onClick={() => {
              setStepIdx(0);
              setPlaying(true);
            }}
            className="inline-flex items-center gap-1 text-[11px] px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-slate-200"
            title="Reiniciar animación"
          >
            <RotateCcw className="h-3 w-3" />
          </button>
        </div>
      </div>

      {/* Step progress dots */}
      <div className="px-4 py-1.5 bg-slate-950/80 border-b border-slate-800/70 flex items-center gap-1.5">
        {DEMO_STEPS.map((s, idx) => (
          <button
            key={s.title}
            type="button"
            onClick={() => {
              setPlaying(false);
              setStepIdx(idx);
            }}
            className={`h-1.5 flex-1 rounded-full transition-all ${
              idx === stepIdx
                ? "bg-emerald-400"
                : idx < stepIdx
                  ? "bg-emerald-700/70"
                  : "bg-slate-800"
            }`}
            title={s.title}
          />
        ))}
      </div>

      <div className="flex-1 min-h-[380px]">
        <ReactFlow
          key={stepIdx}
          nodes={nodes}
          edges={edges}
          nodeTypes={nodeTypes}
          fitView
          fitViewOptions={{ padding: 0.16 }}
          proOptions={{ hideAttribution: true }}
        >
          <Background color="#1e293b" gap={20} />
        </ReactFlow>
      </div>

      <div className="px-4 py-2.5 border-t border-slate-800 bg-slate-900/90 text-xs text-slate-200 leading-relaxed">
        {step.explanation}
      </div>
    </div>
  );
}

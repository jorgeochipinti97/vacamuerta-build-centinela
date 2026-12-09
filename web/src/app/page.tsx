"use client";

import Link from "next/link";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Background,
  Controls,
  MarkerType,
  ReactFlow,
  type Edge,
  type Node,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import {
  AlertTriangle,
  Box,
  CheckCircle2,
  Copy,
  Database,
  Network,
  Play,
  RefreshCw,
  Send,
  ShieldAlert,
} from "lucide-react";
import { GraphNodeCard } from "@/components/GraphNodeCard";
import { GraphDemoAnimation } from "@/components/GraphDemoAnimation";
import { FieldIngestionPanel } from "@/components/FieldIngestionPanel";
import {
  formatUsd,
  type Anomaly,
  type ClaimDraft,
  type ConciliationStatus,
  type OCSummary,
  type RiskSummary,
  type SendClaimResponse,
  type SubgraphResponse,
  type SystemCapabilities,
} from "@/lib/types";

const API_BASE =
  process.env.NEXT_PUBLIC_API_URL?.replace(/\/$/, "") ?? "http://localhost:8080";

const nodeTypes = { nexocertNode: GraphNodeCard };

const BADGE_CLASS: Record<ConciliationStatus, string> = {
  OK: "bg-emerald-500/15 text-emerald-300 border-emerald-500/40",
  OBSERVADO: "bg-amber-500/15 text-amber-300 border-amber-500/40",
  BLOQUEADO: "bg-rose-500/15 text-rose-300 border-rose-500/40",
};

function layoutFlow(
  subgraph: SubgraphResponse | null,
  highlightedDocs: Set<string>
): { nodes: Node[]; edges: Edge[] } {
  if (!subgraph) return { nodes: [], edges: [] };

  const byCol = new Map<number, typeof subgraph.nodes>();
  for (const n of subgraph.nodes) {
    const arr = byCol.get(n.column) ?? [];
    arr.push(n);
    byCol.set(n.column, arr);
  }

  const colX = [20, 290, 570, 840];
  const nodes: Node[] = [];

  for (const [col, list] of byCol.entries()) {
    const startY = Math.max(20, 230 - (list.length * 130) / 2);
    list.forEach((n, idx) => {
      nodes.push({
        id: n.id,
        type: "nexocertNode",
        position: { x: colX[col] ?? col * 270, y: startY + idx * 132 },
        data: { ...n, highlighted: highlightedDocs.has(n.id) },
      });
    });
  }

  const edges: Edge[] = subgraph.edges.map((e) => {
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
      animated: e.color === "red",
      style: {
        stroke,
        strokeWidth: e.color === "red" ? 2.5 : 1.8,
        strokeDasharray: e.dashed ? "6 4" : undefined,
      },
      labelStyle: { fill: "#94a3b8", fontSize: 9, fontWeight: 600 },
      labelBgStyle: { fill: "#0f172a", fillOpacity: 0.85 },
      markerEnd: { type: MarkerType.ArrowClosed, color: stroke },
    };
  });

  return { nodes, edges };
}

export default function NexoCertDashboard() {
  const [summary, setSummary] = useState<RiskSummary | null>(null);
  const [capabilities, setCapabilities] = useState<SystemCapabilities | null>(null);
  const [ocs, setOcs] = useState<OCSummary[]>([]);
  const [selectedOcId, setSelectedOcId] = useState<string>("OC-9041");
  const [subgraph, setSubgraph] = useState<SubgraphResponse | null>(null);
  const [selectedAnomaly, setSelectedAnomaly] = useState<Anomaly | null>(null);
  const [claim, setClaim] = useState<ClaimDraft | null>(null);
  const [claimTo, setClaimTo] = useState<string>("");
  const [claimStatusMsg, setClaimStatusMsg] = useState<string | null>(null);
  const [rightTab, setRightTab] = useState<"anomalies" | "ingest">("anomalies");
  const [centerMode, setCenterMode] = useState<"live" | "demo">("live");
  const [onlyRisk, setOnlyRisk] = useState(false);
  const [sseConnected, setSseConnected] = useState(false);
  const [copied, setCopied] = useState(false);

  const loadPortfolio = useCallback(async () => {
    const [sRes, oRes, cRes] = await Promise.all([
      fetch(`${API_BASE}/api/summary`),
      fetch(`${API_BASE}/api/ocs`),
      fetch(`${API_BASE}/api/capabilities`),
    ]);
    if (sRes.ok) setSummary(await sRes.json());
    if (oRes.ok) setOcs(await oRes.json());
    if (cRes.ok) setCapabilities(await cRes.json());
  }, []);

  const loadSubgraph = useCallback(async (ocId: string) => {
    const res = await fetch(`${API_BASE}/api/graph/${encodeURIComponent(ocId)}`);
    if (res.ok) {
      const data: SubgraphResponse = await res.json();
      setSubgraph(data);
      setSelectedAnomaly(data.anomalies[0] ?? null);
      setClaim(null);
      setClaimStatusMsg(null);
    }
  }, []);

  useEffect(() => {
    loadPortfolio();
    loadSubgraph(selectedOcId);
  }, [loadPortfolio, loadSubgraph, selectedOcId]);

  useEffect(() => {
    const es = new EventSource(`${API_BASE}/api/events`);
    es.onopen = () => setSseConnected(true);
    es.onerror = () => setSseConnected(false);

    const handleUpdate = (ev: MessageEvent) => {
      try {
        const payload = JSON.parse(ev.data) as { oc_id?: string };
        loadPortfolio();
        const targetOc = payload.oc_id ?? selectedOcId;
        setSelectedOcId(targetOc);
        loadSubgraph(targetOc);
      } catch {
        loadPortfolio();
      }
    };

    es.addEventListener("graph_updated", handleUpdate);
    es.addEventListener("document_ingested", handleUpdate);
    es.addEventListener("graph_reset", handleUpdate);

    return () => es.close();
  }, [loadPortfolio, loadSubgraph, selectedOcId]);

  async function handleGenerateClaim(ocId: string, anomalyId?: string) {
    setClaimStatusMsg(null);
    const res = await fetch(`${API_BASE}/api/reclamo`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ oc_id: ocId, anomaly_id: anomalyId ?? null }),
    });
    if (res.ok) {
      setClaim(await res.json());
    }
  }

  async function handleSendClaimTwilio() {
    if (!claim) return;
    setClaimStatusMsg("Enviando...");
    try {
      const res = await fetch(`${API_BASE}/api/reclamo/send`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          oc_id: claim.oc_id,
          to: claimTo.trim() || null,
          message: claim.mensaje_whatsapp,
        }),
      });
      if (!res.ok) {
        setClaimStatusMsg(await res.text());
        return;
      }
      const data: SendClaimResponse = await res.json();
      setClaimStatusMsg(data.detail);
    } catch {
      setClaimStatusMsg("Error conectando con el backend.");
    }
  }

  async function handleReset() {
    await fetch(`${API_BASE}/api/reset`, { method: "POST" });
    setClaim(null);
    setClaimStatusMsg(null);
    await loadPortfolio();
    await loadSubgraph("OC-9041");
    setSelectedOcId("OC-9041");
  }

  const visibleOcs = useMemo(() => {
    return onlyRisk ? ocs.filter((o) => o.status !== "OK") : ocs;
  }, [ocs, onlyRisk]);

  const highlightedDocs = useMemo(() => {
    return new Set(selectedAnomaly?.documentos_relacionados ?? []);
  }, [selectedAnomaly]);

  const { nodes, edges } = useMemo(
    () => layoutFlow(subgraph, highlightedDocs),
    [subgraph, highlightedDocs]
  );

  return (
    <div className="min-h-screen flex flex-col bg-[#090d16] text-slate-100">
      <header className="border-b border-slate-800/90 bg-slate-950/90 px-5 py-3 flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="h-9 w-9 rounded-lg bg-emerald-500/15 border border-emerald-500/40 flex items-center justify-center">
            <Network className="h-5 w-5 text-emerald-400" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-bold tracking-tight text-white">
                NexoCert
              </h1>
              <span className="text-[10px] font-semibold uppercase tracking-wider px-2 py-0.5 rounded-full bg-sky-500/15 text-sky-300 border border-sky-500/30">
                Rust + petgraph + MCP
              </span>
              <span
                className={`text-[10px] font-medium px-2 py-0.5 rounded-full border ${
                  sseConnected
                    ? "bg-emerald-500/10 text-emerald-300 border-emerald-500/30"
                    : "bg-slate-800 text-slate-400 border-slate-700"
                }`}
              >
                {sseConnected ? "● SSE en vivo" : "○ SSE reconectando"}
              </span>
            </div>
            <p className="text-xs text-slate-400">
              Conciliador N-a-N de Certificaciones, Remitos y Standby · Vaca Muerta (Adjunto IV 2026)
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-3">
          <div className="rounded-lg border border-emerald-500/30 bg-emerald-950/20 px-3.5 py-1.5">
            <div className="text-[10px] uppercase tracking-wider text-emerald-300/80">
              Conciliado OK
            </div>
            <div className="text-base font-bold tabular-nums text-emerald-300">
              {summary ? formatUsd(summary.total_conciliado_cents) : "—"}
            </div>
          </div>

          <div className="rounded-lg border border-rose-500/40 bg-rose-950/25 px-3.5 py-1.5">
            <div className="text-[10px] uppercase tracking-wider text-rose-300/80">
              En Disputa (L08)
            </div>
            <div className="text-base font-bold tabular-nums text-rose-300">
              {summary ? formatUsd(summary.total_en_disputa_cents) : "—"}
            </div>
          </div>

          <div className="rounded-lg border border-amber-500/40 bg-amber-950/25 px-3.5 py-1.5">
            <div className="text-[10px] uppercase tracking-wider text-amber-300/80">
              Sin Certificar (L22)
            </div>
            <div className="text-base font-bold tabular-nums text-amber-300">
              {summary ? formatUsd(summary.total_sin_certificar_cents) : "—"}
            </div>
          </div>

          <Link
            href="/deck"
            className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/40 bg-sky-500/15 hover:bg-sky-500/25 px-3 py-2 text-xs font-semibold text-sky-200 transition"
          >
            <Box className="h-3.5 w-3.5" />
            Deck 3D
          </Link>

          <button
            type="button"
            onClick={handleReset}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 hover:bg-slate-800 px-3 py-2 text-xs font-medium text-slate-200 transition"
            title="Restaurar dataset base"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            Reset Demo
          </button>
        </div>
      </header>

      <main className="flex-1 grid grid-cols-12 gap-3 p-3 overflow-hidden">
        <section className="col-span-12 lg:col-span-3 flex flex-col rounded-xl border border-slate-800 bg-slate-950/80 overflow-hidden max-h-[calc(100vh-105px)]">
          <div className="px-3.5 py-2.5 border-b border-slate-800 flex items-center justify-between">
            <div className="flex items-center gap-1.5 text-xs font-bold text-slate-200">
              <Database className="h-3.5 w-3.5 text-sky-400" />
              Bandeja de OCs ({visibleOcs.length})
            </div>
            <button
              type="button"
              onClick={() => setOnlyRisk((v) => !v)}
              className={`text-[11px] px-2 py-0.5 rounded border ${
                onlyRisk
                  ? "bg-rose-500/20 border-rose-500/40 text-rose-200"
                  : "bg-slate-900 border-slate-700 text-slate-300"
              }`}
            >
              {onlyRisk ? "Solo conflictos" : "Ver todas"}
            </button>
          </div>

          <div className="flex-1 overflow-y-auto divide-y divide-slate-800/70">
            {visibleOcs.map((item) => {
              const active = item.oc.id === selectedOcId;
              return (
                <button
                  key={item.oc.id}
                  type="button"
                  onClick={() => setSelectedOcId(item.oc.id)}
                  className={`w-full text-left px-3.5 py-2.5 transition ${
                    active
                      ? "bg-sky-950/40 border-l-2 border-l-sky-400"
                      : "hover:bg-slate-900/70"
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-bold text-white">
                      {item.oc.numero}
                    </span>
                    <span
                      className={`text-[10px] font-semibold px-1.5 py-0.5 rounded border ${
                        BADGE_CLASS[item.status]
                      }`}
                    >
                      {item.status}
                    </span>
                  </div>
                  <div className="text-[11px] text-slate-300 truncate mt-0.5">
                    {item.pozo?.id ?? item.oc.pozo_id} · {item.pozo?.yacimiento ?? ""}
                  </div>
                  <div className="text-[11px] text-slate-400 truncate">
                    {item.oc.proveedor}
                  </div>
                  {(item.desvio_cents > 0 || item.sin_certificar_cents > 0) && (
                    <div className="mt-1.5 flex items-center gap-2 text-[11px] font-semibold tabular-nums">
                      {item.desvio_cents > 0 && (
                        <span className="text-rose-300">
                          Disputa: {formatUsd(item.desvio_cents)}
                        </span>
                      )}
                      {item.sin_certificar_cents > 0 && (
                        <span className="text-amber-300">
                          L22: {formatUsd(item.sin_certificar_cents)}
                        </span>
                      )}
                    </div>
                  )}
                </button>
              );
            })}
          </div>
        </section>

        <section className="col-span-12 lg:col-span-5 flex flex-col rounded-xl border border-slate-800 bg-slate-950/80 overflow-hidden min-h-[520px] max-h-[calc(100vh-105px)]">
          <div className="px-4 py-2.5 border-b border-slate-800 flex flex-wrap items-center justify-between gap-2 bg-slate-900/60">
            <div>
              <div className="text-xs font-bold text-white flex items-center gap-2">
                <span>
                  {centerMode === "demo"
                    ? "Animación: Cómo trabaja el grafo N-a-N"
                    : `Subgrafo ${subgraph?.oc.numero ?? selectedOcId}`}
                </span>
                {centerMode === "live" && subgraph?.pozo && (
                  <span className="text-[11px] font-normal text-slate-300">
                    ({subgraph.pozo.id} · {subgraph.pozo.yacimiento})
                  </span>
                )}
              </div>
              <div className="text-[10px] text-slate-400 mt-0.5">
                Col 1: OC Marco → Col 2: Partes / Remitos → Col 3: Certificación → Col 4: Factura
              </div>
            </div>

            <div className="flex items-center gap-2">
              <div className="inline-flex rounded-lg border border-slate-700 bg-slate-950 p-0.5 text-[11px]">
                <button
                  type="button"
                  onClick={() => setCenterMode("live")}
                  className={`px-2 py-0.5 rounded-md font-medium transition ${
                    centerMode === "live"
                      ? "bg-sky-600 text-white"
                      : "text-slate-300 hover:text-white"
                  }`}
                >
                  En vivo
                </button>
                <button
                  type="button"
                  onClick={() => setCenterMode("demo")}
                  className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md font-medium transition ${
                    centerMode === "demo"
                      ? "bg-amber-500 text-slate-950 font-bold"
                      : "text-amber-300 hover:text-amber-200"
                  }`}
                >
                  <Play className="h-3 w-3" />
                  Animación
                </button>
              </div>
            </div>
          </div>

          <div className="flex-1 overflow-hidden">
            {centerMode === "demo" ? (
              <GraphDemoAnimation />
            ) : (
              <ReactFlow
                nodes={nodes}
                edges={edges}
                nodeTypes={nodeTypes}
                fitView
                fitViewOptions={{ padding: 0.18 }}
                proOptions={{ hideAttribution: true }}
              >
                <Background color="#1e293b" gap={20} />
                <Controls className="!bg-slate-900 !border-slate-700 !text-slate-200" />
              </ReactFlow>
            )}
          </div>
        </section>

        <section className="col-span-12 lg:col-span-4 flex flex-col rounded-xl border border-slate-800 bg-slate-950/80 overflow-hidden max-h-[calc(100vh-105px)]">
          <div className="grid grid-cols-2 border-b border-slate-800 bg-slate-900/70">
            <button
              type="button"
              onClick={() => setRightTab("anomalies")}
              className={`py-2.5 text-xs font-semibold border-b-2 transition ${
                rightTab === "anomalies"
                  ? "border-sky-400 text-white bg-slate-950/60"
                  : "border-transparent text-slate-400 hover:text-slate-200"
              }`}
            >
              Observaciones ({subgraph?.anomalies.length ?? 0}) & Reclamo
            </button>
            <button
              type="button"
              onClick={() => setRightTab("ingest")}
              className={`py-2.5 text-xs font-semibold border-b-2 transition ${
                rightTab === "ingest"
                  ? "border-emerald-400 text-emerald-300 bg-slate-950/60"
                  : "border-transparent text-slate-400 hover:text-slate-200"
              }`}
            >
              Ingesta Multimodal & Campo
            </button>
          </div>

          {rightTab === "ingest" ? (
            <div className="flex-1 p-2.5 overflow-hidden">
              <FieldIngestionPanel
                apiBase={API_BASE}
                capabilities={capabilities}
                onGraphChanged={(ocId) => {
                  loadPortfolio();
                  const next = ocId ?? selectedOcId;
                  setSelectedOcId(next);
                  loadSubgraph(next);
                }}
              />
            </div>
          ) : (
            <div className="flex-1 overflow-y-auto p-3 space-y-3">
              {subgraph && subgraph.anomalies.length === 0 ? (
                <div className="rounded-xl border border-emerald-500/30 bg-emerald-950/20 p-4 text-xs text-emerald-200 flex items-center gap-2.5">
                  <CheckCircle2 className="h-5 w-5 text-emerald-400 shrink-0" />
                  <div>
                    <div className="font-bold">Orden 100% conciliada</div>
                    <div className="text-emerald-300/80 mt-0.5">
                      Cantidades, tarifas, firmas y certificaciones totales coinciden en el grafo.
                    </div>
                  </div>
                </div>
              ) : (
                subgraph?.anomalies.map((anom) => {
                  const isSel = selectedAnomaly?.id === anom.id;
                  return (
                    <div
                      key={anom.id}
                      onClick={() => setSelectedAnomaly(anom)}
                      className={`cursor-pointer rounded-xl border p-3 transition ${
                        isSel
                          ? "border-sky-400/70 bg-slate-900"
                          : "border-slate-800 bg-slate-900/50 hover:border-slate-700"
                      }`}
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="flex items-center gap-1.5">
                          {anom.severidad === "BLOQUEADO" ? (
                            <ShieldAlert className="h-4 w-4 text-rose-400 shrink-0" />
                          ) : (
                            <AlertTriangle className="h-4 w-4 text-amber-400 shrink-0" />
                          )}
                          <span className="text-xs font-bold text-white">
                            {anom.titulo}
                          </span>
                        </div>
                        <span className="text-xs font-bold tabular-nums text-rose-300 shrink-0">
                          {formatUsd(anom.monto_en_riesgo_cents)}
                        </span>
                      </div>

                      <p className="text-[11px] text-slate-300 mt-1.5 leading-relaxed">
                        {anom.descripcion}
                      </p>

                      <div className="mt-2 flex flex-wrap items-center justify-between gap-1.5 text-[10px]">
                        <span className="px-1.5 py-0.5 rounded bg-slate-800 text-slate-300 font-mono">
                          {anom.codigo_desafio} · {anom.rule_id}
                        </span>
                        <span className="text-slate-400">{anom.fuente_regla}</span>
                      </div>

                      <div className="mt-2.5 flex justify-end">
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            handleGenerateClaim(subgraph.oc.id, anom.id);
                          }}
                          className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600/90 hover:bg-rose-500 px-2.5 py-1 text-[11px] font-semibold text-white transition"
                        >
                          <Send className="h-3 w-3" />
                          Armar reclamo WhatsApp
                        </button>
                      </div>
                    </div>
                  );
                })
              )}

              {claim && (
                <div className="rounded-xl border border-emerald-500/40 bg-emerald-950/20 p-3 space-y-2.5">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-bold text-emerald-300">
                      Reclamo formal · {claim.proveedor}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        navigator.clipboard.writeText(claim.mensaje_whatsapp);
                        setCopied(true);
                        setTimeout(() => setCopied(false), 1800);
                      }}
                      className="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded bg-emerald-700/60 hover:bg-emerald-600 text-white"
                    >
                      <Copy className="h-3 w-3" />
                      {copied ? "Copiado" : "Copiar"}
                    </button>
                  </div>
                  <pre className="whitespace-pre-wrap text-[11px] font-sans text-slate-200 bg-slate-950/80 border border-slate-800 rounded-lg p-2.5 leading-relaxed">
                    {claim.mensaje_whatsapp}
                  </pre>

                  <div className="flex gap-2 items-center">
                    <input
                      value={claimTo}
                      onChange={(e) => setClaimTo(e.target.value)}
                      placeholder="Teléfono destino (vacío = tu WhatsApp vinculado)"
                      className="flex-1 rounded-lg bg-slate-950 border border-slate-700 px-2.5 py-1.5 text-[11px] text-white placeholder:text-slate-500 focus:outline-none focus:border-emerald-500"
                    />
                    <button
                      type="button"
                      onClick={handleSendClaimTwilio}
                      className="inline-flex items-center gap-1 rounded-lg bg-emerald-600 hover:bg-emerald-500 px-3 py-1.5 text-[11px] font-semibold text-white transition"
                    >
                      <Send className="h-3 w-3" />
                      Enviar WhatsApp
                    </button>
                  </div>
                  {claimStatusMsg && (
                    <div className="text-[11px] text-amber-200 bg-slate-900/90 border border-slate-700 rounded-lg px-2.5 py-1.5">
                      {claimStatusMsg}
                    </div>
                  )}
                </div>
              )}
            </div>
          )}
        </section>
      </main>
    </div>
  );
}

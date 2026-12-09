"use client";

import { Handle, Position, type NodeProps } from "@xyflow/react";
import {
  FileCheck2,
  FileSpreadsheet,
  FileText,
  Receipt,
  Truck,
} from "lucide-react";
import { formatUsd, type ConciliationStatus, type NodeKind, type GraphNodeData } from "@/lib/types";

const KIND_META: Record<
  NodeKind,
  { title: string; badgeClass: string; Icon: typeof FileText }
> = {
  OC_MARCO: {
    title: "OC MARCO",
    badgeClass: "bg-sky-500/20 text-sky-300 border-sky-500/30",
    Icon: FileSpreadsheet,
  },
  PARTE_DIARIO: {
    title: "PARTE DIARIO",
    badgeClass: "bg-indigo-500/20 text-indigo-300 border-indigo-500/30",
    Icon: FileText,
  },
  REMITO: {
    title: "REMITO",
    badgeClass: "bg-cyan-500/20 text-cyan-300 border-cyan-500/30",
    Icon: Truck,
  },
  CERTIFICACION: {
    title: "CERTIFICACIÓN",
    badgeClass: "bg-violet-500/20 text-violet-300 border-violet-500/30",
    Icon: FileCheck2,
  },
  FACTURA: {
    title: "FACTURA",
    badgeClass: "bg-slate-500/20 text-slate-200 border-slate-500/40",
    Icon: Receipt,
  },
};

const STATUS_STYLES: Record<ConciliationStatus, string> = {
  OK: "border-emerald-500/60 bg-slate-900/95 shadow-emerald-950/40",
  OBSERVADO: "border-amber-400/80 bg-amber-950/30 shadow-amber-950/50",
  BLOQUEADO: "border-rose-500/90 bg-rose-950/40 shadow-rose-950/60",
};

const STATUS_DOT: Record<ConciliationStatus, string> = {
  OK: "bg-emerald-400",
  OBSERVADO: "bg-amber-400",
  BLOQUEADO: "bg-rose-500",
};

export function GraphNodeCard({ data }: NodeProps) {
  const node = data as unknown as GraphNodeData & { highlighted?: boolean };
  const meta = KIND_META[node.kind] ?? KIND_META.PARTE_DIARIO;
  const Icon = meta.Icon;

  return (
    <div
      className={`w-[220px] rounded-xl border-2 px-3 py-2.5 shadow-lg transition-all ${
        STATUS_STYLES[node.status]
      } ${node.highlighted ? "ring-2 ring-white/80 scale-[1.02]" : ""}`}
    >
      <Handle
        type="target"
        position={Position.Left}
        className="!h-2.5 !w-2.5 !border-slate-900 !bg-slate-400"
      />

      <div className="flex items-center justify-between gap-1.5 mb-1.5">
        <span
          className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10px] font-semibold tracking-wide ${meta.badgeClass}`}
        >
          <Icon className="h-3 w-3" />
          {meta.title}
        </span>
        <span className="inline-flex items-center gap-1 text-[10px] font-medium text-slate-300">
          <span className={`h-2 w-2 rounded-full ${STATUS_DOT[node.status]}`} />
          {node.status}
        </span>
      </div>

      <div className="text-sm font-bold text-white truncate">{node.label}</div>
      <div className="text-[11px] text-slate-300/90 leading-snug mt-0.5 line-clamp-2">
        {node.subtitle}
      </div>

      <div className="mt-2 pt-1.5 border-t border-white/10 flex items-center justify-between">
        <span className="text-[10px] uppercase tracking-wider text-slate-400">
          Valor
        </span>
        <span className="text-xs font-bold tabular-nums text-white">
          {formatUsd(node.amount_cents)}
        </span>
      </div>

      <Handle
        type="source"
        position={Position.Right}
        className="!h-2.5 !w-2.5 !border-slate-900 !bg-slate-400"
      />
    </div>
  );
}

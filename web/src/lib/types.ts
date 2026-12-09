export type ConciliationStatus = "OK" | "OBSERVADO" | "BLOQUEADO";
export type NodeKind =
  | "OC_MARCO"
  | "PARTE_DIARIO"
  | "REMITO"
  | "CERTIFICACION"
  | "FACTURA";
export type EdgeColor = "green" | "yellow" | "red";

export interface Pozo {
  id: string;
  id_pozo: number;
  alias: string;
  yacimiento: string;
  concesion: string;
  operadora: string;
  etapas_programadas: number;
  arena_total_tn: number;
  agua_m3: number;
  fecha_inicio: string;
  fecha_fin: string;
}

export interface OCMarco {
  id: string;
  numero: string;
  operadora: string;
  proveedor: string;
  pozo_id: string;
  vigencia_desde: string;
  vigencia_hasta: string;
  tope_monetario_cents: number;
  tarifa_arena_tn_cents: number;
  tarifa_hora_op_cents: number;
  tarifa_standby_h_cents: number;
}

export interface GraphNodeData {
  id: string;
  kind: NodeKind;
  oc_id: string;
  label: string;
  subtitle: string;
  amount_cents: number;
  status: ConciliationStatus;
  column: number;
  meta: Record<string, unknown>;
}

export interface GraphEdgeData {
  id: string;
  source: string;
  target: string;
  kind: string;
  color: EdgeColor;
  dashed: boolean;
  label: string;
}

export interface Anomaly {
  id: string;
  rule_id: string;
  codigo_desafio: string;
  oc_id: string;
  severidad: ConciliationStatus;
  titulo: string;
  descripcion: string;
  fuente_regla: string;
  monto_en_riesgo_cents: number;
  documentos_relacionados: string[];
}

export interface OCSummary {
  oc: OCMarco;
  pozo: Pozo | null;
  status: ConciliationStatus;
  total_facturado_cents: number;
  total_respaldado_cents: number;
  desvio_cents: number;
  sin_certificar_cents: number;
  anomaly_count: number;
  node_count: number;
}

export interface SubgraphResponse {
  oc: OCMarco;
  pozo: Pozo | null;
  status: ConciliationStatus;
  total_facturado_cents: number;
  total_respaldado_cents: number;
  desvio_cents: number;
  sin_certificar_cents: number;
  anomalies: Anomaly[];
  nodes: GraphNodeData[];
  edges: GraphEdgeData[];
}

export interface RiskSummary {
  total_conciliado_cents: number;
  total_en_disputa_cents: number;
  total_sin_certificar_cents: number;
  total_ocs: number;
  ocs_ok: number;
  ocs_observadas: number;
  ocs_bloqueadas: number;
  total_anomalies: number;
  total_documents: number;
  anomalies_by_rule: Record<string, number>;
}

export interface ClaimDraft {
  oc_id: string;
  proveedor: string;
  operadora: string;
  asunto: string;
  mensaje_whatsapp: string;
  monto_en_riesgo_cents: number;
  documentos_citados: string[];
}

export interface SendClaimResponse {
  ok: boolean;
  sent_via_whatsapp: boolean;
  to: string | null;
  message_id: string | null;
  detail: string;
  draft: ClaimDraft;
}

export interface WhatsAppResponse {
  intent: string;
  oc_id: string | null;
  doc_id: string | null;
  reply: string;
  extracted: Record<string, unknown>;
  updated: boolean;
}

export interface FileIngestResponse {
  ok: boolean;
  mode: string;
  documents_ingested: number;
  results: {
    doc_id: string;
    oc_id: string;
    friendly_reply: string;
  }[];
  summary: string;
  provider_used: string;
}

export interface SystemCapabilities {
  gemini_configured: boolean;
  baileys_connected: boolean;
  baileys_jid: string | null;
  pdftotext_available: boolean;
}

export function formatUsd(cents: number): string {
  return new Intl.NumberFormat("es-AR", {
    style: "currency",
    currency: "USD",
    maximumFractionDigits: 0,
  }).format(cents / 100);
}

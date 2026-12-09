use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedMetadata {
    pub generated_at: String,
    pub source_csv: String,
    pub total_wells: usize,
    pub total_documents: usize,
    pub currency_default: String,
    pub bna_fx_rate_ars: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pozo {
    pub id: String,
    pub id_pozo: i64,
    pub alias: String,
    pub yacimiento: String,
    pub concesion: String,
    pub operadora: String,
    pub etapas_programadas: i32,
    pub arena_total_tn: f64,
    pub agua_m3: f64,
    pub fecha_inicio: String,
    pub fecha_fin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OCMarco {
    pub id: String,
    pub numero: String,
    pub operadora: String,
    pub proveedor: String,
    pub pozo_id: String,
    pub vigencia_desde: String,
    pub vigencia_hasta: String,
    pub tope_monetario_cents: i64,
    pub tarifa_arena_tn_cents: i64,
    pub tarifa_hora_op_cents: i64,
    pub tarifa_standby_h_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParteDiario {
    pub id: String,
    pub oc_id: String,
    pub pozo_id: String,
    pub fecha: String,
    pub horas_operativas: f64,
    pub horas_standby: f64,
    pub firma_contratista: Option<String>,
    pub firma_comitente: Option<String>,
    pub asistencia_validada: bool,
    pub monto_calculado_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Remito {
    pub id: String,
    pub oc_id: String,
    pub pozo_id: String,
    pub fecha: String,
    pub tipo_insumo_servicio: String,
    pub cantidad: f64,
    pub unidad: String,
    pub tarifa_unitaria_cents: i64,
    pub firma_recepcion: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Certificacion {
    pub id: String,
    pub oc_id: String,
    pub periodo: String,
    pub monto_declarado_cents: i64,
    pub estado: String,
    pub es_parcial: bool,
    #[serde(default)]
    pub respaldo_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Factura {
    pub id: String,
    pub numero: String,
    pub oc_id: String,
    pub proveedor: String,
    pub fecha: String,
    pub monto_neto_cents: i64,
    pub impuestos_cents: i64,
    pub monto_total_cents: i64,
    pub moneda: String,
    #[serde(default)]
    pub cantidad_facturada_arena_tn: f64,
    #[serde(default)]
    pub certificacion_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedData {
    pub metadata: SeedMetadata,
    pub pozos: Vec<Pozo>,
    pub ocs: Vec<OCMarco>,
    pub partes: Vec<ParteDiario>,
    pub remitos: Vec<Remito>,
    pub certificaciones: Vec<Certificacion>,
    pub facturas: Vec<Factura>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleDef {
    pub id: String,
    pub codigo_desafio: String,
    pub severidad: String,
    pub titulo: String,
    pub descripcion: String,
    pub fuente: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesFile {
    pub version: String,
    pub generated_from: Vec<String>,
    pub rules: Vec<RuleDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NodeKind {
    OcMarco,
    ParteDiario,
    Remito,
    Certificacion,
    Factura,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EdgeKind {
    Autoriza,
    Respalda,
    FacturadaEn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeColor {
    Green,
    Yellow,
    Red,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConciliationStatus {
    Ok,
    Observado,
    Bloqueado,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub kind: NodeKind,
    pub oc_id: String,
    pub label: String,
    pub subtitle: String,
    pub amount_cents: i64,
    pub status: ConciliationStatus,
    pub column: u8,
    pub meta: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub kind: EdgeKind,
    pub color: EdgeColor,
    pub dashed: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Anomaly {
    pub id: String,
    pub rule_id: String,
    pub codigo_desafio: String,
    pub oc_id: String,
    pub severidad: ConciliationStatus,
    pub titulo: String,
    pub descripcion: String,
    pub fuente_regla: String,
    pub monto_en_riesgo_cents: i64,
    pub documentos_relacionados: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OCSummary {
    pub oc: OCMarco,
    pub pozo: Option<Pozo>,
    pub status: ConciliationStatus,
    pub total_facturado_cents: i64,
    pub total_respaldado_cents: i64,
    pub desvio_cents: i64,
    pub sin_certificar_cents: i64,
    pub anomaly_count: usize,
    pub node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubgraphResponse {
    pub oc: OCMarco,
    pub pozo: Option<Pozo>,
    pub status: ConciliationStatus,
    pub total_facturado_cents: i64,
    pub total_respaldado_cents: i64,
    pub desvio_cents: i64,
    pub sin_certificar_cents: i64,
    pub anomalies: Vec<Anomaly>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskSummary {
    pub total_conciliado_cents: i64,
    pub total_en_disputa_cents: i64,
    pub total_sin_certificar_cents: i64,
    pub total_ocs: usize,
    pub ocs_ok: usize,
    pub ocs_observadas: usize,
    pub ocs_bloqueadas: usize,
    pub total_anomalies: usize,
    pub total_documents: usize,
    pub anomalies_by_rule: HashMap<String, usize>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct IngestDocRequest {
    pub tipo_doc: String, // "parte_diario" | "remito" | "certificacion" | "factura"
    pub id: Option<String>,
    pub oc_id: Option<String>,
    pub pozo: Option<String>,
    pub proveedor: Option<String>,
    pub fecha: Option<String>,
    pub horas_operativas: Option<f64>,
    pub horas_standby: Option<f64>,
    pub cantidad: Option<f64>,
    pub unidad: Option<String>,
    pub tarifa_unitaria_cents: Option<i64>,
    pub monto_cents: Option<i64>,
    pub monto_neto_cents: Option<i64>,
    pub impuestos_cents: Option<i64>,
    pub monto_total_cents: Option<i64>,
    pub cantidad_facturada_arena_tn: Option<f64>,
    pub firma_contratista: Option<String>,
    pub firma_comitente: Option<String>,
    pub respaldo_ids: Option<Vec<String>>,
    pub certificacion_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestResult {
    pub doc_id: String,
    pub oc_id: String,
    pub resolved_pozo: String,
    pub status: ConciliationStatus,
    pub anomalies: Vec<Anomaly>,
    pub friendly_reply: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClaimRequest {
    pub oc_id: String,
    pub anomaly_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClaimDraft {
    pub oc_id: String,
    pub proveedor: String,
    pub operadora: String,
    pub asunto: String,
    pub mensaje_whatsapp: String,
    pub monto_en_riesgo_cents: i64,
    pub documentos_citados: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SendClaimRequest {
    pub oc_id: String,
    pub anomaly_id: Option<String>,
    pub to: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendClaimResponse {
    pub ok: bool,
    pub sent_via_whatsapp: bool,
    pub to: Option<String>,
    pub message_id: Option<String>,
    pub detail: String,
    pub draft: ClaimDraft,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WhatsAppRequest {
    #[allow(dead_code)]
    pub from: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WhatsAppResponse {
    pub intent: String,
    pub oc_id: Option<String>,
    pub doc_id: Option<String>,
    pub reply: String,
    pub extracted: serde_json::Value,
    pub updated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileIngestResponse {
    pub ok: bool,
    pub mode: String,
    pub documents_ingested: usize,
    pub results: Vec<IngestResult>,
    pub summary: String,
    pub provider_used: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemCapabilities {
    pub gemini_configured: bool,
    pub baileys_connected: bool,
    pub baileys_jid: Option<String>,
    pub pdftotext_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveEvent {
    pub kind: String,
    pub oc_id: Option<String>,
    pub doc_id: Option<String>,
    pub message: String,
}

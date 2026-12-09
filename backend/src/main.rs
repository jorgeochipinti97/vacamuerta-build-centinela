mod graph_engine;
mod llm_agent;
mod mcp;
mod models;

use axum::{
    extract::{Multipart, Path, State},
    http::StatusCode,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Json,
    },
    routing::{get, post},
    Router,
};
use graph_engine::NexoGraph;
use llm_agent::AgentInterpretation;
use mcp::{handle_mcp_request, JsonRpcRequest};
use models::*;
use std::{
    convert::Infallible,
    fs,
    net::SocketAddr,
    path::PathBuf,
    process::Command,
    sync::{Arc, RwLock},
};
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, Stream, StreamExt};
use tower_http::cors::{Any, CorsLayer};

#[derive(Clone)]
struct AppState {
    engine: Arc<RwLock<NexoGraph>>,
    tx: broadcast::Sender<LiveEvent>,
}

fn resolve_data_paths() -> (PathBuf, PathBuf) {
    let seed_env = std::env::var("SEED_PATH").ok().map(PathBuf::from);
    let rules_env = std::env::var("RULES_PATH").ok().map(PathBuf::from);

    let seed_path = seed_env.unwrap_or_else(|| {
        let p1 = PathBuf::from("../data-prep/seed_data.json");
        if p1.exists() {
            p1
        } else {
            PathBuf::from("data-prep/seed_data.json")
        }
    });
    let rules_path = rules_env.unwrap_or_else(|| {
        let p1 = PathBuf::from("../data-prep/rules.json");
        if p1.exists() {
            p1
        } else {
            PathBuf::from("data-prep/rules.json")
        }
    });
    (seed_path, rules_path)
}

fn load_engine() -> NexoGraph {
    let (seed_path, rules_path) = resolve_data_paths();
    let seed_raw = fs::read_to_string(&seed_path)
        .unwrap_or_else(|e| panic!("No se pudo leer {:?}: {}", seed_path, e));
    let rules_raw = fs::read_to_string(&rules_path)
        .unwrap_or_else(|e| panic!("No se pudo leer {:?}: {}", rules_path, e));

    let seed: SeedData = serde_json::from_str(&seed_raw).expect("seed_data.json inválido");
    let rules: RulesFile = serde_json::from_str(&rules_raw).expect("rules.json inválido");
    NexoGraph::from_seed(seed, rules)
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let engine = Arc::new(RwLock::new(load_engine()));
    let (tx, _) = broadcast::channel::<LiveEvent>(128);
    let state = AppState { engine, tx };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/capabilities", get(get_capabilities))
        .route("/api/summary", get(get_summary))
        .route("/api/ocs", get(get_ocs))
        .route("/api/anomalies", get(get_anomalies))
        .route("/api/graph/{oc_id}", get(get_graph))
        .route("/api/events", get(sse_events))
        .route("/api/ingest", post(post_ingest))
        .route("/api/ingest/file", post(post_ingest_file))
        .route("/api/reclamo", post(post_reclamo))
        .route("/api/reclamo/send", post(post_send_reclamo))
        .route("/api/reset", post(post_reset))
        .route("/webhook/whatsapp", post(post_whatsapp))
        .route("/mcp", post(post_mcp))
        .layer(cors)
        .with_state(state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    println!("NexoCert Rust backend escuchando en http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "ok": true, "service": "nexocert-backend" }))
}

fn baileys_url() -> String {
    env_nonempty("BAILEYS_BRIDGE_URL")
        .unwrap_or_else(|| "http://127.0.0.1:8081".to_string())
        .trim_end_matches('/')
        .to_string()
}

async fn get_capabilities() -> impl IntoResponse {
    let gemini_configured = env_nonempty("GEMINI_API_KEY").is_some();
    let pdftotext_available = Command::new("pdftotext").arg("-v").output().is_ok();

    let mut baileys_connected = false;
    let mut baileys_jid = None;
    if let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(700))
        .build()
    {
        if let Ok(resp) = client.get(format!("{}/status", baileys_url())).send().await {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                baileys_connected = val["connected"].as_bool().unwrap_or(false);
                baileys_jid = val["jid"].as_str().map(|s| s.to_string());
            }
        }
    }

    Json(SystemCapabilities {
        gemini_configured,
        baileys_connected,
        baileys_jid,
        pdftotext_available,
    })
}

async fn get_summary(State(state): State<AppState>) -> impl IntoResponse {
    let g = state.engine.read().unwrap();
    Json(g.risk_summary())
}

async fn get_ocs(State(state): State<AppState>) -> impl IntoResponse {
    let g = state.engine.read().unwrap();
    Json(g.list_ocs())
}

async fn get_anomalies(State(state): State<AppState>) -> impl IntoResponse {
    let g = state.engine.read().unwrap();
    Json(g.all_anomalies())
}

async fn get_graph(
    State(state): State<AppState>,
    Path(oc_id): Path<String>,
) -> Result<Json<SubgraphResponse>, StatusCode> {
    let g = state.engine.read().unwrap();
    g.conciliar_oc(&oc_id)
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn sse_events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => {
            let data = serde_json::to_string(&ev).unwrap_or_default();
            Some(Ok(Event::default().event(ev.kind).data(data)))
        }
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn post_ingest(
    State(state): State<AppState>,
    Json(req): Json<IngestDocRequest>,
) -> impl IntoResponse {
    let res = {
        let mut g = state.engine.write().unwrap();
        g.ingest_document(req)
    };
    let _ = state.tx.send(LiveEvent {
        kind: "graph_updated".to_string(),
        oc_id: Some(res.oc_id.clone()),
        doc_id: Some(res.doc_id.clone()),
        message: res.friendly_reply.clone(),
    });
    Json(res)
}

fn infer_mime(filename: &str, content_type: Option<&str>) -> String {
    if let Some(ct) = content_type {
        if !ct.is_empty() && ct != "application/octet-stream" {
            return ct.split(';').next().unwrap_or(ct).trim().to_string();
        }
    }
    let lower = filename.to_lowercase();
    if lower.ends_with(".csv") {
        "text/csv".to_string()
    } else if lower.ends_with(".pdf") {
        "application/pdf".to_string()
    } else if lower.ends_with(".png") {
        "image/png".to_string()
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg".to_string()
    } else if lower.ends_with(".webp") {
        "image/webp".to_string()
    } else if lower.ends_with(".ogg") {
        "audio/ogg".to_string()
    } else if lower.ends_with(".mp3") {
        "audio/mpeg".to_string()
    } else if lower.ends_with(".wav") {
        "audio/wav".to_string()
    } else if lower.ends_with(".m4a") {
        "audio/mp4".to_string()
    } else if lower.ends_with(".webm") {
        "audio/webm".to_string()
    } else {
        "application/octet-stream".to_string()
    }
}

async fn post_ingest_file(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<FileIngestResponse>, (StatusCode, String)> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut filename = String::from("upload");
    let mut mime_type = String::from("application/octet-stream");
    let mut caption: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Multipart inválido: {}", e)))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "caption" || name == "message" {
            if let Ok(txt) = field.text().await {
                if !txt.trim().is_empty() {
                    caption = Some(txt);
                }
            }
        } else if name == "file" || file_bytes.is_none() {
            if let Some(fname) = field.file_name() {
                filename = fname.to_string();
            }
            let ct = field.content_type().map(|s| s.to_string());
            mime_type = infer_mime(&filename, ct.as_deref());
            let bytes = field
                .bytes()
                .await
                .map_err(|e| (StatusCode::BAD_REQUEST, format!("Error leyendo archivo: {}", e)))?;
            file_bytes = Some(bytes.to_vec());
        }
    }

    let bytes = file_bytes.ok_or((StatusCode::BAD_REQUEST, "Falta el campo 'file'".to_string()))?;

    // Mode 1: CSV batch ingestion
    if mime_type == "text/csv" || filename.to_lowercase().ends_with(".csv") {
        let results = {
            let mut g = state.engine.write().unwrap();
            g.ingest_csv_batch(&bytes)
                .map_err(|e| (StatusCode::BAD_REQUEST, e))?
        };
        let last_oc = results.last().map(|r| r.oc_id.clone());
        let count = results.len();
        let _ = state.tx.send(LiveEvent {
            kind: "graph_updated".to_string(),
            oc_id: last_oc,
            doc_id: None,
            message: format!("Lote CSV procesado: {} documentos incorporados al grafo.", count),
        });
        return Ok(Json(FileIngestResponse {
            ok: true,
            mode: "csv_batch".to_string(),
            documents_ingested: count,
            summary: format!("Se procesaron {} documentos desde {}.", count, filename),
            results,
            provider_used: "deterministic_csv_parser".to_string(),
        }));
    }

    // Mode 2: Multimodal (Image, Audio, PDF)
    let parsed = llm_agent::interpret_multimodal(caption.as_deref(), &bytes, &mime_type)
        .await
        .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;

    let summary = parsed
        .transcription_summary
        .clone()
        .unwrap_or_else(|| format!("Archivo {} procesado.", filename));
    let provider_used = parsed.provider_used.clone();

    let result = apply_interpretation(&state, parsed);
    Ok(Json(FileIngestResponse {
        ok: true,
        mode: mime_type,
        documents_ingested: if result.updated { 1 } else { 0 },
        results: vec![IngestResult {
            doc_id: result.doc_id.unwrap_or_else(|| filename.clone()),
            oc_id: result.oc_id.unwrap_or_else(|| "OC-9041".to_string()),
            resolved_pozo: String::new(),
            status: ConciliationStatus::Observado,
            anomalies: vec![],
            friendly_reply: result.reply,
        }],
        summary,
        provider_used,
    }))
}

async fn post_reclamo(
    State(state): State<AppState>,
    Json(req): Json<ClaimRequest>,
) -> Result<Json<ClaimDraft>, StatusCode> {
    let g = state.engine.read().unwrap();
    g.generar_reclamo(&req.oc_id, req.anomaly_id.as_deref())
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn post_send_reclamo(
    State(state): State<AppState>,
    Json(req): Json<SendClaimRequest>,
) -> Result<Json<SendClaimResponse>, (StatusCode, String)> {
    let draft = {
        let g = state.engine.read().unwrap();
        g.generar_reclamo(&req.oc_id, req.anomaly_id.as_deref())
            .ok_or((StatusCode::NOT_FOUND, "OC no encontrada".to_string()))?
    };

    let text = req
        .message
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| draft.mensaje_whatsapp.clone());
    let to_raw = req.to.filter(|s| !s.trim().is_empty());

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let send_url = format!("{}/send", baileys_url());
    let resp = match client
        .post(&send_url)
        .json(&serde_json::json!({
            "to": to_raw,
            "message": text,
        }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return Ok(Json(SendClaimResponse {
                ok: false,
                sent_via_whatsapp: false,
                to: to_raw,
                message_id: None,
                detail: "El bridge de Baileys no está corriendo en :8081. Iniciá 'cd whatsapp-bridge && npm start' y escaneá el QR para enviar por WhatsApp real.".to_string(),
                draft,
            }));
        }
    };

    let status = resp.status();
    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    if !status.is_success() {
        let err_msg = body["error"]
            .as_str()
            .unwrap_or("Baileys aún no está conectado")
            .to_string();
        return Ok(Json(SendClaimResponse {
            ok: false,
            sent_via_whatsapp: false,
            to: to_raw,
            message_id: None,
            detail: err_msg,
            draft,
        }));
    }

    let jid = body["jid"].as_str().map(|s| s.to_string());
    let message_id = body["message_id"].as_str().map(|s| s.to_string());
    Ok(Json(SendClaimResponse {
        ok: true,
        sent_via_whatsapp: true,
        to: jid.clone(),
        message_id,
        detail: format!("Reclamo enviado por WhatsApp (Baileys) a {}", jid.unwrap_or_default()),
        draft,
    }))
}

async fn post_reset(State(state): State<AppState>) -> impl IntoResponse {
    {
        let mut g = state.engine.write().unwrap();
        g.reset();
    }
    let _ = state.tx.send(LiveEvent {
        kind: "graph_reset".to_string(),
        oc_id: Some("OC-9041".to_string()),
        doc_id: None,
        message: "Grafo reiniciado al estado base.".to_string(),
    });
    Json(serde_json::json!({ "ok": true }))
}

fn apply_interpretation(state: &AppState, parsed: AgentInterpretation) -> WhatsAppResponse {
    let extracted_json = serde_json::to_value(&parsed).unwrap_or_default();

    match parsed.intent.as_str() {
        "query_factura" => {
            let g = state.engine.read().unwrap();
            let fac_num = parsed.factura_numero.as_deref().unwrap_or("");
            if let Some(fac) = g
                .facturas
                .values()
                .find(|f| f.numero == fac_num || f.id.contains(fac_num))
            {
                let sub = g.conciliar_oc(&fac.oc_id);
                let reply = if let Some(s) = sub {
                    let anom_txt: Vec<String> = s
                        .anomalies
                        .iter()
                        .filter(|a| a.codigo_desafio != "L22")
                        .map(|a| a.descripcion.clone())
                        .collect();
                    if anom_txt.is_empty() {
                        format!(
                            "La factura {} ({}) está conciliada OK por USD {:.2}.",
                            fac.numero,
                            fac.proveedor,
                            fac.monto_neto_cents as f64 / 100.0
                        )
                    } else {
                        format!(
                            "La factura {} de {} está {:?} por USD {:.2}. Detalle en grafo: {} ¿Te armo el borrador de rechazo?",
                            fac.numero,
                            fac.proveedor,
                            s.status,
                            s.desvio_cents as f64 / 100.0,
                            anom_txt.join(" | ")
                        )
                    }
                } else {
                    format!("Factura {} encontrada.", fac.numero)
                };
                WhatsAppResponse {
                    intent: parsed.intent,
                    oc_id: Some(fac.oc_id.clone()),
                    doc_id: Some(fac.id.clone()),
                    reply,
                    extracted: extracted_json,
                    updated: false,
                }
            } else {
                WhatsAppResponse {
                    intent: parsed.intent,
                    oc_id: None,
                    doc_id: None,
                    reply: "No encontré esa factura en el grafo actual. ¿Me confirmás el número completo?".to_string(),
                    extracted: extracted_json,
                    updated: false,
                }
            }
        }
        "aprobar_firma" => {
            let pid = parsed.parte_id.clone().unwrap_or_else(|| "PD-408".to_string());
            let mut updated = false;
            let mut target_oc = None;
            {
                let mut g = state.engine.write().unwrap();
                if let Some(pd) = g.partes.get_mut(&pid) {
                    pd.firma_comitente = Some("Supervisor Operadora (WhatsApp)".to_string());
                    target_oc = Some(pd.oc_id.clone());
                    updated = true;
                }
            }
            let reply = if updated {
                let _ = state.tx.send(LiveEvent {
                    kind: "graph_updated".to_string(),
                    oc_id: target_oc.clone(),
                    doc_id: Some(pid.clone()),
                    message: format!("Firma registrada para {}", pid),
                });
                format!(
                    "Perfecto, registré el aval de supervisión para el parte {} en {}. Ya quedó habilitado para certificación.",
                    pid,
                    target_oc.clone().unwrap_or_default()
                )
            } else {
                format!("No encontré el parte {} para registrar la firma.", pid)
            };
            WhatsAppResponse {
                intent: parsed.intent,
                oc_id: target_oc,
                doc_id: Some(pid),
                reply,
                extracted: extracted_json,
                updated,
            }
        }
        "query_oc" => {
            let g = state.engine.read().unwrap();
            let (oc_id, _) = g.resolve_oc_and_pozo(parsed.oc_id.as_deref(), parsed.pozo.as_deref());
            let sub = g.conciliar_oc(&oc_id).unwrap();
            let reply = format!(
                "{} ({}) está {:?}: USD {:.2} en disputa y USD {:.2} ejecutado sin certificar.",
                sub.oc.numero,
                sub.oc.proveedor,
                sub.status,
                sub.desvio_cents as f64 / 100.0,
                sub.sin_certificar_cents as f64 / 100.0
            );
            WhatsAppResponse {
                intent: parsed.intent,
                oc_id: Some(oc_id),
                doc_id: None,
                reply,
                extracted: extracted_json,
                updated: false,
            }
        }
        _ => {
            let doc = parsed.ingest_doc.unwrap_or(IngestDocRequest {
                tipo_doc: "parte_diario".to_string(),
                id: Some("PD-408".to_string()),
                oc_id: parsed.oc_id,
                pozo: parsed.pozo,
                fecha: Some("2026-06-22".to_string()),
                horas_operativas: Some(0.0),
                horas_standby: Some(3.0),
                firma_contratista: Some("Supervisor Campo".to_string()),
                ..Default::default()
            });
            let res = {
                let mut g = state.engine.write().unwrap();
                g.ingest_document(doc)
            };
            let _ = state.tx.send(LiveEvent {
                kind: "graph_updated".to_string(),
                oc_id: Some(res.oc_id.clone()),
                doc_id: Some(res.doc_id.clone()),
                message: res.friendly_reply.clone(),
            });
            WhatsAppResponse {
                intent: "ingest".to_string(),
                oc_id: Some(res.oc_id),
                doc_id: Some(res.doc_id),
                reply: res.friendly_reply,
                extracted: extracted_json,
                updated: true,
            }
        }
    }
}

async fn post_whatsapp(
    State(state): State<AppState>,
    Json(req): Json<WhatsAppRequest>,
) -> impl IntoResponse {
    let parsed = llm_agent::interpret_message(&req.message).await;
    let resp = apply_interpretation(&state, parsed);
    Json(resp)
}

async fn post_mcp(
    State(state): State<AppState>,
    Json(req): Json<JsonRpcRequest>,
) -> impl IntoResponse {
    Json(handle_mcp_request(req, &state.engine, &state.tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_detects_all_five_anomaly_types_deterministically() {
        let g = load_engine();
        let summary = g.risk_summary();
        assert_eq!(summary.total_ocs, 12);
        assert!(summary.anomalies_by_rule.contains_key("R01_DOBLE_FACTURACION"));
        assert!(summary.anomalies_by_rule.contains_key("R02_CERTIFICACION_TOTAL_NO_PARCIAL"));
        assert!(summary.anomalies_by_rule.contains_key("R03_STANDBY_CON_AVAL"));
        assert!(summary.anomalies_by_rule.contains_key("R04_TOPE_Y_TARIFA_OC"));
        assert!(summary.anomalies_by_rule.contains_key("R05_TRABAJO_SIN_CERTIFICAR"));

        let star = g.conciliar_oc("OC-9041").expect("OC-9041 exists");
        assert_eq!(star.status, ConciliationStatus::Bloqueado);
        assert!(star.anomalies.iter().any(|a| a.rule_id == "R01_DOBLE_FACTURACION"));
        assert!(star.anomalies.iter().any(|a| a.rule_id == "R04_TOPE_Y_TARIFA_OC" && a.monto_en_riesgo_cents == 420000));
        assert!(star.anomalies.iter().any(|a| a.codigo_desafio == "L22"));
    }

    #[test]
    fn entity_resolution_and_csv_batch_ingest_work() {
        let mut g = load_engine();
        let csv = "\
tipo_doc,id,oc_id,pozo,fecha,horas_operativas,horas_standby,cantidad,unidad,firma_contratista,firma_comitente
parte_diario,PD-408,,LCav-12,2026-06-22,0,3,,,Capataz,
remito,REM-999,OC-9041,LCav-12,2026-06-22,,,45,tn,,Sup. Campo";
        let res = g.ingest_csv_batch(csv.as_bytes()).expect("CSV batch ok");
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].oc_id, "OC-9041");
        assert_eq!(res[0].doc_id, "PD-408");
        assert!(res[0].anomalies.iter().any(|a| a.id == "ANOM-R03-PD-408"));

        let claim = g.generar_reclamo("OC-9041", None).expect("Claim generated");
        assert!(claim.documentos_citados.contains(&"REM-891".to_string()));
        assert!(claim.monto_en_riesgo_cents > 0);
    }

    #[test]
    fn mcp_tools_and_resources_work() {
        let engine = Arc::new(RwLock::new(load_engine()));
        let (tx, _) = broadcast::channel(16);

        let list_resp = handle_mcp_request(
            JsonRpcRequest {
                jsonrpc: Some("2.0".to_string()),
                id: Some(serde_json::json!(1)),
                method: "tools/list".to_string(),
                params: serde_json::json!({}),
            },
            &engine,
            &tx,
        );
        assert!(list_resp.error.is_none());
        assert_eq!(list_resp.result.unwrap()["tools"].as_array().unwrap().len(), 4);

        let call_resp = handle_mcp_request(
            JsonRpcRequest {
                jsonrpc: Some("2.0".to_string()),
                id: Some(serde_json::json!(2)),
                method: "tools/call".to_string(),
                params: serde_json::json!({
                    "name": "conciliar_nodo",
                    "arguments": { "oc_id": "OC-9041" }
                }),
            },
            &engine,
            &tx,
        );
        assert!(call_resp.error.is_none());
    }
}

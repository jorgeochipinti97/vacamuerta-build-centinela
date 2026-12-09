use crate::graph_engine::NexoGraph;
use crate::models::{IngestDocRequest, LiveEvent};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    #[allow(dead_code)]
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

pub fn handle_mcp_request(
    req: JsonRpcRequest,
    engine: &Arc<RwLock<NexoGraph>>,
    tx: &broadcast::Sender<LiveEvent>,
) -> JsonRpcResponse {
    let id = req.id.unwrap_or(Value::Null);

    match req.method.as_str() {
        "initialize" => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({
                "protocolVersion": "2024-11-05",
                "serverInfo": {
                    "name": "nexocert-mcp",
                    "version": "0.1.0"
                },
                "capabilities": {
                    "tools": {},
                    "resources": {}
                }
            })),
            error: None,
        },
        "tools/list" => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({
                "tools": [
                    {
                        "name": "ingestar_documento",
                        "description": "Recibe JSON extraído (parte_diario, remito, certificacion), crea los nodos y los vincula en el grafo determinista.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "tipo_doc": { "type": "string" },
                                "id": { "type": "string" },
                                "oc_id": { "type": "string" },
                                "pozo": { "type": "string" },
                                "horas_standby": { "type": "number" },
                                "horas_operativas": { "type": "number" },
                                "cantidad": { "type": "number" }
                            },
                            "required": ["tipo_doc"]
                        }
                    },
                    {
                        "name": "conciliar_nodo",
                        "description": "Corre la conciliación N-a-N determinista sobre una OC Marco y devuelve estado exacto (OK, OBSERVADO, BLOQUEADO) y desvíos en USD.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "oc_id": { "type": "string" } },
                            "required": ["oc_id"]
                        }
                    },
                    {
                        "name": "detectar_anomalias",
                        "description": "Detecta patrones de grafo: doble facturación, partes sin certificar (L22), standby sin aval y certificaciones parciales.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "oc_id": { "type": "string" } }
                        }
                    },
                    {
                        "name": "generar_reclamo",
                        "description": "Redacta el borrador formal de observación citando los IDs exactos de documentos en conflicto y el desvío en USD.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "oc_id": { "type": "string" },
                                "anomaly_id": { "type": "string" }
                            },
                            "required": ["oc_id"]
                        }
                    }
                ]
            })),
            error: None,
        },
        "resources/list" => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(json!({
                "resources": [
                    {
                        "uri": "nexocert://grafo/{oc_id}",
                        "name": "Subgrafo NexoCert por OC",
                        "description": "Subgrafo completo de una Orden de Compra con nodos, aristas y anomalías.",
                        "mimeType": "application/json"
                    },
                    {
                        "uri": "nexocert://resumen/riesgo",
                        "name": "Resumen de Riesgo NexoCert",
                        "description": "Totales conciliados vs en disputa vs sin certificar (L22).",
                        "mimeType": "application/json"
                    }
                ]
            })),
            error: None,
        },
        "resources/read" => {
            let uri = req.params["uri"].as_str().unwrap_or("");
            let g = engine.read().unwrap();
            let payload = if uri == "nexocert://resumen/riesgo" {
                serde_json::to_string_pretty(&g.risk_summary()).unwrap_or_default()
            } else if let Some(oc_id) = uri.strip_prefix("nexocert://grafo/") {
                match g.conciliar_oc(oc_id) {
                    Some(sub) => serde_json::to_string_pretty(&sub).unwrap_or_default(),
                    None => return err_resp(id, -32602, "OC no encontrada"),
                }
            } else {
                return err_resp(id, -32602, "URI de recurso no soportada");
            };

            JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": payload
                    }]
                })),
                error: None,
            }
        }
        "tools/call" => {
            let name = req.params["name"].as_str().unwrap_or("");
            let args = &req.params["arguments"];
            match name {
                "ingestar_documento" => {
                    let parsed: Result<IngestDocRequest, _> = serde_json::from_value(args.clone());
                    let Ok(doc) = parsed else {
                        return err_resp(id, -32602, "Argumentos inválidos para ingestar_documento");
                    };
                    let res = {
                        let mut g = engine.write().unwrap();
                        g.ingest_document(doc)
                    };
                    let _ = tx.send(LiveEvent {
                        kind: "document_ingested".to_string(),
                        oc_id: Some(res.oc_id.clone()),
                        doc_id: Some(res.doc_id.clone()),
                        message: res.friendly_reply.clone(),
                    });
                    tool_ok(id, serde_json::to_value(&res).unwrap_or_default())
                }
                "conciliar_nodo" => {
                    let oc_id = args["oc_id"].as_str().unwrap_or("OC-9041");
                    let g = engine.read().unwrap();
                    match g.conciliar_oc(oc_id) {
                        Some(sub) => tool_ok(id, serde_json::to_value(&sub).unwrap_or_default()),
                        None => err_resp(id, -32602, "OC no encontrada"),
                    }
                }
                "detectar_anomalias" => {
                    let g = engine.read().unwrap();
                    let list = if let Some(oc_id) = args["oc_id"].as_str() {
                        g.detectar_anomalias_oc(oc_id)
                    } else {
                        g.all_anomalies()
                    };
                    tool_ok(id, serde_json::to_value(&list).unwrap_or_default())
                }
                "generar_reclamo" => {
                    let oc_id = args["oc_id"].as_str().unwrap_or("OC-9041");
                    let anomaly_id = args["anomaly_id"].as_str();
                    let g = engine.read().unwrap();
                    match g.generar_reclamo(oc_id, anomaly_id) {
                        Some(claim) => tool_ok(id, serde_json::to_value(&claim).unwrap_or_default()),
                        None => err_resp(id, -32602, "OC no encontrada"),
                    }
                }
                _ => err_resp(id, -32601, "Tool MCP no encontrada"),
            }
        }
        _ => err_resp(id, -32601, "Método MCP no soportado"),
    }
}

fn tool_ok(id: Value, data: Value) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&data).unwrap_or_default()
            }],
            "structuredContent": data
        })),
        error: None,
    }
}

fn err_resp(id: Value, code: i32, msg: &str) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(json!({ "code": code, "message": msg })),
    }
}

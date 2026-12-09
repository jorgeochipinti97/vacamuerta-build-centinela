use crate::models::IngestDocRequest;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentInterpretation {
    pub intent: String, // "ingest" | "query_factura" | "query_oc" | "aprobar_firma"
    pub oc_id: Option<String>,
    pub pozo: Option<String>,
    pub factura_numero: Option<String>,
    pub parte_id: Option<String>,
    pub firma_comitente: Option<String>,
    pub transcription_summary: Option<String>,
    pub ingest_doc: Option<IngestDocRequest>,
    pub provider_used: String,
}

fn extract_number_after_keywords(lower: &str, keywords: &[&str]) -> Option<f64> {
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != ',');
        if keywords.iter().any(|k| clean.contains(k)) {
            if i > 0 {
                if let Ok(n) = tokens[i - 1].replace(',', ".").parse::<f64>() {
                    return Some(n);
                }
            }
            if i + 1 < tokens.len() {
                if let Ok(n) = tokens[i + 1].replace(',', ".").parse::<f64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn extract_id_after_hash_or_prefix(text: &str, prefix: &str) -> Option<String> {
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| c == ',' || c == '.' || c == '?' || c == '!' || c == '"');
        if let Some(rest) = clean.strip_prefix('#') {
            if rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
                return Some(format!("{}{}", prefix, rest));
            }
        }
        let up = clean.to_uppercase();
        if up.starts_with("PD-") || up.starts_with("REM-") || up.starts_with("FAC-") {
            return Some(up);
        }
    }
    None
}

fn extract_oc(text: &str) -> Option<String> {
    for tok in text.split_whitespace() {
        let clean = tok
            .trim_matches(|c: char| c == ',' || c == '.' || c == '?' || c == '!' || c == '(' || c == ')')
            .to_uppercase();
        if clean.starts_with("OC-") && clean.len() >= 6 {
            return Some(clean);
        }
    }
    None
}

fn extract_factura_num(text: &str) -> Option<String> {
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| c == ',' || c == '.' || c == '?' || c == '!');
        if clean.contains('-') && clean.chars().filter(|c| c.is_ascii_digit()).count() >= 8 {
            return Some(clean.to_string());
        }
    }
    None
}

fn extract_pozo(lower: &str, original: &str) -> Option<String> {
    if lower.contains("lcav-12") || lower.contains("la calera") || lower.contains("lca-3057") {
        return Some("LCav-12".to_string());
    }
    for tok in original.split_whitespace() {
        let clean = tok.trim_matches(|c: char| c == ',' || c == '.' || c == '?' || c == '!');
        if clean.contains(".Nq.") || clean.starts_with("LACh") || clean.starts_with("LLL") {
            return Some(clean.to_string());
        }
    }
    None
}

pub fn deterministic_parse(message: &str) -> AgentInterpretation {
    let lower = message.to_lowercase();
    let oc_id = extract_oc(message);
    let pozo = extract_pozo(&lower, message);
    let fac = extract_factura_num(message);

    if lower.contains("como venimos")
        || lower.contains("cómo venimos")
        || lower.contains("estado")
        || (lower.contains("factura") && fac.is_some() && !lower.contains("cargar") && !lower.contains("ingresar"))
    {
        return AgentInterpretation {
            intent: if fac.is_some() {
                "query_factura".to_string()
            } else {
                "query_oc".to_string()
            },
            oc_id,
            pozo,
            factura_numero: fac,
            parte_id: None,
            firma_comitente: None,
            transcription_summary: None,
            ingest_doc: None,
            provider_used: "deterministic_nlu".to_string(),
        };
    }

    if (lower.contains("firma") || lower.contains("aval") || lower.contains("aprob"))
        && !lower.contains("standby")
        && !lower.contains("parado")
    {
        let pid = extract_id_after_hash_or_prefix(message, "PD-");
        return AgentInterpretation {
            intent: "aprobar_firma".to_string(),
            oc_id,
            pozo,
            factura_numero: None,
            parte_id: pid,
            firma_comitente: Some(message.trim().to_string()),
            transcription_summary: None,
            ingest_doc: None,
            provider_used: "deterministic_nlu".to_string(),
        };
    }

    if lower.contains("remito") {
        let rid = extract_id_after_hash_or_prefix(message, "REM-");
        let qty = extract_number_after_keywords(&lower, &["tn", "tonelada", "arena", "t "]).or(Some(60.0));
        return AgentInterpretation {
            intent: "ingest".to_string(),
            oc_id: oc_id.clone(),
            pozo: pozo.clone(),
            factura_numero: None,
            parte_id: None,
            firma_comitente: None,
            transcription_summary: Some(message.to_string()),
            ingest_doc: Some(IngestDocRequest {
                tipo_doc: "remito".to_string(),
                id: rid,
                oc_id,
                pozo,
                fecha: Some("2026-06-22".to_string()),
                cantidad: qty,
                unidad: Some("tn".to_string()),
                firma_comitente: if lower.contains("firmado") {
                    Some("Sup. Campo".to_string())
                } else {
                    None
                },
                ..Default::default()
            }),
            provider_used: "deterministic_nlu".to_string(),
        };
    }

    let pid = extract_id_after_hash_or_prefix(message, "PD-").or_else(|| Some("PD-408".to_string()));
    let h_sb = if lower.contains("standby") || lower.contains("parado") || lower.contains("espera") {
        extract_number_after_keywords(&lower, &["hora", "hs", "hr", "h"]).or(Some(3.0))
    } else {
        Some(0.0)
    };
    let h_op = if h_sb.unwrap_or(0.0) > 0.0 {
        Some(0.0)
    } else {
        extract_number_after_keywords(&lower, &["hora", "hs", "hr"]).or(Some(8.0))
    };

    AgentInterpretation {
        intent: "ingest".to_string(),
        oc_id: oc_id.clone(),
        pozo: pozo.clone(),
        factura_numero: None,
        parte_id: pid.clone(),
        firma_comitente: None,
        transcription_summary: Some(message.to_string()),
        ingest_doc: Some(IngestDocRequest {
            tipo_doc: "parte_diario".to_string(),
            id: pid,
            oc_id,
            pozo,
            fecha: Some("2026-06-22".to_string()),
            horas_operativas: h_op,
            horas_standby: h_sb,
            firma_contratista: Some("Supervisor Campo".to_string()),
            ..Default::default()
        }),
        provider_used: "deterministic_nlu".to_string(),
    }
}

pub async fn interpret_message(message: &str) -> AgentInterpretation {
    if let Ok(api_key) = std::env::var("GEMINI_API_KEY") {
        if !api_key.trim().is_empty() {
            if let Ok(parsed) = call_gemini(&api_key, message, None).await {
                return parsed;
            }
        }
    }
    deterministic_parse(message)
}

pub async fn interpret_multimodal(
    caption: Option<&str>,
    media_bytes: &[u8],
    mime_type: &str,
) -> Result<AgentInterpretation, String> {
    if let Ok(api_key) = std::env::var("GEMINI_API_KEY") {
        if !api_key.trim().is_empty() {
            let prompt = caption.unwrap_or("Analizá este documento/audio de campo de Vaca Muerta.");
            return call_gemini(&api_key, prompt, Some((media_bytes, mime_type))).await;
        }
    }

    // Without GEMINI_API_KEY: support real local text PDF extraction via pdftotext
    if mime_type == "application/pdf" {
        let txt = extract_pdf_text_local(media_bytes).await?;
        let combined = match caption {
            Some(c) if !c.trim().is_empty() => format!("{}\n{}", c, txt),
            _ => txt,
        };
        let mut parsed = deterministic_parse(&combined);
        parsed.provider_used = "local_pdftotext".to_string();
        parsed.transcription_summary = Some(combined.chars().take(400).collect());
        return Ok(parsed);
    }

    Err(format!(
        "Falta configurar GEMINI_API_KEY en backend/.env para transcribir/leer archivos {} reales.",
        mime_type
    ))
}

async fn extract_pdf_text_local(pdf_bytes: &[u8]) -> Result<String, String> {
    let mut child = tokio::process::Command::new("pdftotext")
        .arg("-")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar pdftotext: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(pdf_bytes)
            .await
            .map_err(|e| format!("Error enviando PDF a pdftotext: {}", e))?;
    }
    let out = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Error leyendo salida de pdftotext: {}", e))?;

    if !out.status.success() {
        return Err("pdftotext falló al extraer texto del PDF".to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return Err("El PDF no contiene texto seleccionable (es escaneado); configurá GEMINI_API_KEY para OCR.".to_string());
    }
    Ok(text)
}

async fn call_gemini(
    api_key: &str,
    message: &str,
    media: Option<(&[u8], &str)>,
) -> Result<AgentInterpretation, String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key={}",
        api_key
    );
    let instruction = format!(
        "Sos el extractor de entidades de NexoCert (Vaca Muerta). Leé el mensaje y cualquier imagen/audio/PDF adjunto y devolvé JSON estricto con: \
        intent ('ingest'|'query_factura'|'query_oc'|'aprobar_firma'), oc_id, pozo, proveedor, factura_numero, parte_id, firma_comitente, \
        tipo_doc ('parte_diario'|'remito'|'certificacion'|'factura'), doc_id, fecha (YYYY-MM-DD), horas_operativas (number|null), \
        horas_standby (number|null), cantidad (number|null), unidad ('tn'|'m3'|'hs'|null), monto_neto_usd (number|null), \
        impuestos_usd (number|null), monto_total_usd (number|null), transcription_summary (string con resumen o transcripción exacta). \
        Regla de oro: si es un audio o imagen, transcribí los valores tal cual aparecen; si falta firma del comitente dejá firma_comitente en null. Mensaje/Contexto: {}",
        message
    );

    let mut parts = vec![serde_json::json!({ "text": instruction })];
    if let Some((bytes, mime)) = media {
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        parts.push(serde_json::json!({
            "inline_data": {
                "mime_type": mime,
                "data": b64
            }
        }));
    }

    let body = serde_json::json!({
        "contents": [{ "parts": parts }],
        "generationConfig": { "responseMimeType": "application/json" }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let status = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Gemini HTTP {}: {}", status, err_body));
    }
    let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let raw_text = val["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or("Gemini no devolvió contenido JSON")?;
    let extracted: serde_json::Value = serde_json::from_str(raw_text).map_err(|e| e.to_string())?;

    let intent = extracted["intent"]
        .as_str()
        .unwrap_or("ingest")
        .to_string();
    let oc_id = extracted["oc_id"].as_str().map(|s| s.to_string());
    let pozo = extracted["pozo"].as_str().map(|s| s.to_string());
    let factura_numero = extracted["factura_numero"].as_str().map(|s| s.to_string());
    let parte_id = extracted["parte_id"].as_str().map(|s| s.to_string());
    let firma_comitente = extracted["firma_comitente"].as_str().map(|s| s.to_string());
    let transcription_summary = extracted["transcription_summary"]
        .as_str()
        .map(|s| s.to_string());

    let to_cents = |key: &str| extracted[key].as_f64().map(|v| (v * 100.0).round() as i64);

    let ingest_doc = if intent == "ingest" {
        Some(IngestDocRequest {
            tipo_doc: extracted["tipo_doc"]
                .as_str()
                .unwrap_or("parte_diario")
                .to_string(),
            id: extracted["doc_id"]
                .as_str()
                .map(|s| s.to_string())
                .or_else(|| parte_id.clone()),
            oc_id: oc_id.clone(),
            pozo: pozo.clone(),
            proveedor: extracted["proveedor"].as_str().map(|s| s.to_string()),
            fecha: extracted["fecha"].as_str().map(|s| s.to_string()),
            horas_operativas: extracted["horas_operativas"].as_f64(),
            horas_standby: extracted["horas_standby"].as_f64(),
            cantidad: extracted["cantidad"].as_f64(),
            unidad: extracted["unidad"].as_str().map(|s| s.to_string()),
            monto_neto_cents: to_cents("monto_neto_usd"),
            impuestos_cents: to_cents("impuestos_usd"),
            monto_total_cents: to_cents("monto_total_usd"),
            firma_contratista: Some("Extraído vía IA".to_string()),
            firma_comitente: firma_comitente.clone(),
            ..Default::default()
        })
    } else {
        None
    };

    Ok(AgentInterpretation {
        intent,
        oc_id,
        pozo,
        factura_numero,
        parte_id,
        firma_comitente,
        transcription_summary,
        ingest_doc,
        provider_used: "gemini-2.5-flash".to_string(),
    })
}

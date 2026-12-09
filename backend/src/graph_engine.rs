use crate::models::*;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;
use petgraph::Direction;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct EdgeData {
    pub kind: EdgeKind,
}

#[derive(Debug, Clone)]
pub struct NodeData {
    pub id: String,
    #[allow(dead_code)]
    pub kind: NodeKind,
    #[allow(dead_code)]
    pub oc_id: String,
}

pub struct NexoGraph {
    pub seed_backup: SeedData,
    pub rules: HashMap<String, RuleDef>,
    pub graph: DiGraph<NodeData, EdgeData>,
    pub node_idx: HashMap<String, NodeIndex>,
    pub pozos: HashMap<String, Pozo>,
    pub ocs: HashMap<String, OCMarco>,
    pub oc_order: Vec<String>,
    pub partes: HashMap<String, ParteDiario>,
    pub remitos: HashMap<String, Remito>,
    pub certificaciones: HashMap<String, Certificacion>,
    pub facturas: HashMap<String, Factura>,
}

impl NexoGraph {
    pub fn from_seed(seed: SeedData, rules_file: RulesFile) -> Self {
        let mut rules = HashMap::new();
        for r in rules_file.rules {
            rules.insert(r.id.clone(), r);
        }

        let mut engine = Self {
            seed_backup: seed.clone(),
            rules,
            graph: DiGraph::new(),
            node_idx: HashMap::new(),
            pozos: HashMap::new(),
            ocs: HashMap::new(),
            oc_order: Vec::new(),
            partes: HashMap::new(),
            remitos: HashMap::new(),
            certificaciones: HashMap::new(),
            facturas: HashMap::new(),
        };

        engine.load_seed_data(seed);
        engine
    }

    pub fn reset(&mut self) {
        let seed = self.seed_backup.clone();
        self.graph.clear();
        self.node_idx.clear();
        self.pozos.clear();
        self.ocs.clear();
        self.oc_order.clear();
        self.partes.clear();
        self.remitos.clear();
        self.certificaciones.clear();
        self.facturas.clear();
        self.load_seed_data(seed);
    }

    fn load_seed_data(&mut self, seed: SeedData) {
        for p in seed.pozos {
            self.pozos.insert(p.id.clone(), p);
        }
        for oc in seed.ocs {
            self.oc_order.push(oc.id.clone());
            self.ensure_node(&oc.id, NodeKind::OcMarco, &oc.id);
            self.ocs.insert(oc.id.clone(), oc);
        }
        for pd in seed.partes {
            let oc_id = pd.oc_id.clone();
            let id = pd.id.clone();
            self.ensure_node(&id, NodeKind::ParteDiario, &oc_id);
            self.add_edge_unique(&oc_id, &id, EdgeKind::Autoriza);
            self.partes.insert(id, pd);
        }
        for rem in seed.remitos {
            let oc_id = rem.oc_id.clone();
            let id = rem.id.clone();
            self.ensure_node(&id, NodeKind::Remito, &oc_id);
            self.add_edge_unique(&oc_id, &id, EdgeKind::Autoriza);
            self.remitos.insert(id, rem);
        }
        for cert in seed.certificaciones {
            let oc_id = cert.oc_id.clone();
            let id = cert.id.clone();
            let respaldos = cert.respaldo_ids.clone();
            self.ensure_node(&id, NodeKind::Certificacion, &oc_id);
            for rid in respaldos {
                if self.node_idx.contains_key(&rid) {
                    self.add_edge_unique(&rid, &id, EdgeKind::Respalda);
                }
            }
            self.certificaciones.insert(id, cert);
        }
        for fac in seed.facturas {
            let oc_id = fac.oc_id.clone();
            let id = fac.id.clone();
            let cert_ids = fac.certificacion_ids.clone();
            self.ensure_node(&id, NodeKind::Factura, &oc_id);
            for cid in cert_ids {
                if self.node_idx.contains_key(&cid) {
                    self.add_edge_unique(&cid, &id, EdgeKind::FacturadaEn);
                }
            }
            self.facturas.insert(id, fac);
        }
    }

    fn ensure_node(&mut self, id: &str, kind: NodeKind, oc_id: &str) -> NodeIndex {
        if let Some(&idx) = self.node_idx.get(id) {
            return idx;
        }
        let idx = self.graph.add_node(NodeData {
            id: id.to_string(),
            kind,
            oc_id: oc_id.to_string(),
        });
        self.node_idx.insert(id.to_string(), idx);
        idx
    }

    fn add_edge_unique(&mut self, src_id: &str, dst_id: &str, kind: EdgeKind) {
        let (Some(&src), Some(&dst)) = (self.node_idx.get(src_id), self.node_idx.get(dst_id)) else {
            return;
        };
        let exists = self
            .graph
            .edges_connecting(src, dst)
            .any(|e| e.weight().kind == kind);
        if !exists {
            self.graph.add_edge(src, dst, EdgeData { kind });
        }
    }

    pub fn resolve_oc_and_pozo(&self, oc_hint: Option<&str>, pozo_hint: Option<&str>) -> (String, String) {
        if let Some(hint) = oc_hint {
            let up = hint.trim().to_uppercase();
            if let Some(oc) = self.ocs.get(&up) {
                return (oc.id.clone(), oc.pozo_id.clone());
            }
            for oc in self.ocs.values() {
                if oc.id.to_uppercase() == up || oc.numero.to_uppercase() == up {
                    return (oc.id.clone(), oc.pozo_id.clone());
                }
            }
        }
        if let Some(ph) = pozo_hint {
            let norm = ph.trim().to_lowercase();
            for p in self.pozos.values() {
                if p.id.to_lowercase() == norm
                    || p.alias.to_lowercase() == norm
                    || p.id.to_lowercase().contains(&norm)
                    || p.yacimiento.to_lowercase().contains(&norm)
                    || (norm.contains("calera") && p.yacimiento.to_lowercase().contains("calera"))
                    || (norm.contains("lcav") && p.alias.to_lowercase().contains("lcav"))
                {
                    if let Some(oc) = self.ocs.values().find(|o| o.pozo_id == p.id) {
                        return (oc.id.clone(), p.id.clone());
                    }
                }
            }
        }
        // Default to star case OC-9041
        let fallback_oc = self
            .ocs
            .get("OC-9041")
            .or_else(|| self.ocs.values().next())
            .expect("At least one OC in seed");
        (fallback_oc.id.clone(), fallback_oc.pozo_id.clone())
    }

    fn rule_source(&self, rule_id: &str) -> String {
        self.rules
            .get(rule_id)
            .map(|r| r.fuente.clone())
            .unwrap_or_else(|| "Regla NexoCert".to_string())
    }

    fn remito_amount_cents(r: &Remito) -> i64 {
        (r.cantidad * r.tarifa_unitaria_cents as f64).round() as i64
    }

    pub fn detectar_anomalias_oc(&self, oc_id: &str) -> Vec<Anomaly> {
        let Some(oc) = self.ocs.get(oc_id) else {
            return Vec::new();
        };
        let mut anomalies = Vec::new();

        // 1. R01: Doble facturacion distribuida (out-degree RESPALDA > 1)
        for pd in self.partes.values().filter(|p| p.oc_id == oc_id) {
            if let Some(&idx) = self.node_idx.get(&pd.id) {
                let certs: Vec<String> = self
                    .graph
                    .edges_directed(idx, Direction::Outgoing)
                    .filter(|e| e.weight().kind == EdgeKind::Respalda)
                    .map(|e| self.graph[e.target()].id.clone())
                    .collect();
                if certs.len() > 1 {
                    let mut docs = vec![pd.id.clone()];
                    docs.extend(certs.clone());
                    anomalies.push(Anomaly {
                        id: format!("ANOM-R01-{}", pd.id),
                        rule_id: "R01_DOBLE_FACTURACION".to_string(),
                        codigo_desafio: "L08".to_string(),
                        oc_id: oc_id.to_string(),
                        severidad: ConciliationStatus::Bloqueado,
                        titulo: format!("Doble imputación en parte {}", pd.id),
                        descripcion: format!(
                            "El parte {} respalda {} certificaciones simultáneas ({}).",
                            pd.id,
                            certs.len(),
                            certs.join(", ")
                        ),
                        fuente_regla: self.rule_source("R01_DOBLE_FACTURACION"),
                        monto_en_riesgo_cents: pd.monto_calculado_cents,
                        documentos_relacionados: docs,
                    });
                }
            }
        }

        for rem in self.remitos.values().filter(|r| r.oc_id == oc_id) {
            if let Some(&idx) = self.node_idx.get(&rem.id) {
                let certs: Vec<String> = self
                    .graph
                    .edges_directed(idx, Direction::Outgoing)
                    .filter(|e| e.weight().kind == EdgeKind::Respalda)
                    .map(|e| self.graph[e.target()].id.clone())
                    .collect();
                if certs.len() > 1 {
                    let mut facs = Vec::new();
                    for cid in &certs {
                        if let Some(&cidx) = self.node_idx.get(cid) {
                            for fe in self
                                .graph
                                .edges_directed(cidx, Direction::Outgoing)
                                .filter(|e| e.weight().kind == EdgeKind::FacturadaEn)
                            {
                                facs.push(self.graph[fe.target()].id.clone());
                            }
                        }
                    }
                    let mut docs = vec![rem.id.clone()];
                    docs.extend(certs.clone());
                    docs.extend(facs.clone());
                    anomalies.push(Anomaly {
                        id: format!("ANOM-R01-{}", rem.id),
                        rule_id: "R01_DOBLE_FACTURACION".to_string(),
                        codigo_desafio: "L08".to_string(),
                        oc_id: oc_id.to_string(),
                        severidad: ConciliationStatus::Bloqueado,
                        titulo: format!("Doble facturación del remito {}", rem.id),
                        descripcion: format!(
                            "El remito {} ({:.0} {}) aparece en {} certificaciones ({}) asociadas a facturas ({}).",
                            rem.id,
                            rem.cantidad,
                            rem.unidad,
                            certs.len(),
                            certs.join(", "),
                            if facs.is_empty() { "pendientes".to_string() } else { facs.join(", ") }
                        ),
                        fuente_regla: self.rule_source("R01_DOBLE_FACTURACION"),
                        monto_en_riesgo_cents: Self::remito_amount_cents(rem),
                        documentos_relacionados: docs,
                    });
                }
            }
        }

        // 2. R02: Certificacion parcial invalida y Saldo != 0
        for cert in self.certificaciones.values().filter(|c| c.oc_id == oc_id) {
            if cert.es_parcial {
                anomalies.push(Anomaly {
                    id: format!("ANOM-R02-PARCIAL-{}", cert.id),
                    rule_id: "R02_CERTIFICACION_TOTAL_NO_PARCIAL".to_string(),
                    codigo_desafio: "L08".to_string(),
                    oc_id: oc_id.to_string(),
                    severidad: ConciliationStatus::Bloqueado,
                    titulo: format!("Certificación parcial inválida ({})", cert.id),
                    descripcion: format!(
                        "La certificación {} está marcada como parcial; las facturas deben vincular certificaciones totales.",
                        cert.id
                    ),
                    fuente_regla: self.rule_source("R02_CERTIFICACION_TOTAL_NO_PARCIAL"),
                    monto_en_riesgo_cents: cert.monto_declarado_cents,
                    documentos_relacionados: vec![cert.id.clone()],
                });
            }
        }

        for fac in self.facturas.values().filter(|f| f.oc_id == oc_id) {
            let saldo_diff = (fac.monto_total_cents - (fac.monto_neto_cents + fac.impuestos_cents)).abs();
            if saldo_diff > 0 {
                anomalies.push(Anomaly {
                    id: format!("ANOM-R02-SALDO-{}", fac.id),
                    rule_id: "R02_CERTIFICACION_TOTAL_NO_PARCIAL".to_string(),
                    codigo_desafio: "L08".to_string(),
                    oc_id: oc_id.to_string(),
                    severidad: ConciliationStatus::Bloqueado,
                    titulo: format!("Saldo distinto de $0 en factura {}", fac.numero),
                    descripcion: format!(
                        "Factura {} declara total USD {:.2} vs neto+impuestos USD {:.2} (diferencia USD {:.2}).",
                        fac.numero,
                        fac.monto_total_cents as f64 / 100.0,
                        (fac.monto_neto_cents + fac.impuestos_cents) as f64 / 100.0,
                        saldo_diff as f64 / 100.0
                    ),
                    fuente_regla: self.rule_source("R02_CERTIFICACION_TOTAL_NO_PARCIAL"),
                    monto_en_riesgo_cents: saldo_diff,
                    documentos_relacionados: vec![fac.id.clone()],
                });
            }
        }

        // 3. R03: Standby sin aval de comitente / asistencia
        for pd in self.partes.values().filter(|p| p.oc_id == oc_id) {
            let missing_comitente = pd
                .firma_comitente
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true);
            if pd.horas_standby > 0.0 && (missing_comitente || !pd.asistencia_validada) {
                let standby_cents = (pd.horas_standby * oc.tarifa_standby_h_cents as f64).round() as i64;
                let linked_to_cert = self
                    .node_idx
                    .get(&pd.id)
                    .map(|&idx| {
                        self.graph
                            .edges_directed(idx, Direction::Outgoing)
                            .any(|e| e.weight().kind == EdgeKind::Respalda)
                    })
                    .unwrap_or(false);
                anomalies.push(Anomaly {
                    id: format!("ANOM-R03-{}", pd.id),
                    rule_id: "R03_STANDBY_CON_AVAL".to_string(),
                    codigo_desafio: "L08".to_string(),
                    oc_id: oc_id.to_string(),
                    severidad: if linked_to_cert {
                        ConciliationStatus::Bloqueado
                    } else {
                        ConciliationStatus::Observado
                    },
                    titulo: format!("Standby sin firma de supervisor ({})", pd.id),
                    descripcion: format!(
                        "El parte {} registra {:.1} hs de standby (USD {:.2}) sin firma del comitente para habilitar su certificación.",
                        pd.id,
                        pd.horas_standby,
                        standby_cents as f64 / 100.0
                    ),
                    fuente_regla: self.rule_source("R03_STANDBY_CON_AVAL"),
                    monto_en_riesgo_cents: standby_cents,
                    documentos_relacionados: vec![pd.id.clone()],
                });
            }
        }

        // 4. R04: Desvio de cantidades, tarifa o tope de OC
        for fac in self.facturas.values().filter(|f| f.oc_id == oc_id) {
            if fac.cantidad_facturada_arena_tn > 0.0 {
                if let Some(&fidx) = self.node_idx.get(&fac.id) {
                    let mut linked_rems = Vec::new();
                    let mut rem_tn_sum = 0.0;
                    for ce in self.graph.edges_directed(fidx, Direction::Incoming) {
                        if ce.weight().kind == EdgeKind::FacturadaEn {
                            let cidx = ce.source();
                            for re in self.graph.edges_directed(cidx, Direction::Incoming) {
                                if re.weight().kind == EdgeKind::Respalda {
                                    let rid = &self.graph[re.source()].id;
                                    if let Some(rem) = self.remitos.get(rid) {
                                        if rem.unidad == "tn" {
                                            rem_tn_sum += rem.cantidad;
                                            linked_rems.push(rem.id.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if fac.cantidad_facturada_arena_tn > rem_tn_sum + 0.01 {
                        let diff_tn = fac.cantidad_facturada_arena_tn - rem_tn_sum;
                        let diff_cents = (diff_tn * oc.tarifa_arena_tn_cents as f64).round() as i64;
                        let mut docs = vec![fac.id.clone()];
                        docs.extend(linked_rems);
                        anomalies.push(Anomaly {
                            id: format!("ANOM-R04-CANT-{}", fac.id),
                            rule_id: "R04_TOPE_Y_TARIFA_OC".to_string(),
                            codigo_desafio: "L08".to_string(),
                            oc_id: oc_id.to_string(),
                            severidad: ConciliationStatus::Bloqueado,
                            titulo: format!("Desvío de cantidad en factura {}", fac.numero),
                            descripcion: format!(
                                "Factura {} cobra {:.0} t de arena, pero los remitos vinculados suman {:.0} t (desvío de {:.0} t = USD {:.2}).",
                                fac.numero,
                                fac.cantidad_facturada_arena_tn,
                                rem_tn_sum,
                                diff_tn,
                                diff_cents as f64 / 100.0
                            ),
                            fuente_regla: self.rule_source("R04_TOPE_Y_TARIFA_OC"),
                            monto_en_riesgo_cents: diff_cents,
                            documentos_relacionados: docs,
                        });
                    }
                }
            }
        }

        for rem in self.remitos.values().filter(|r| r.oc_id == oc_id) {
            if rem.unidad == "tn" && rem.tarifa_unitaria_cents > oc.tarifa_arena_tn_cents {
                let delta_cents =
                    ((rem.tarifa_unitaria_cents - oc.tarifa_arena_tn_cents) as f64 * rem.cantidad).round() as i64;
                anomalies.push(Anomaly {
                    id: format!("ANOM-R04-TARIFA-{}", rem.id),
                    rule_id: "R04_TOPE_Y_TARIFA_OC".to_string(),
                    codigo_desafio: "L08".to_string(),
                    oc_id: oc_id.to_string(),
                    severidad: ConciliationStatus::Bloqueado,
                    titulo: format!("Tarifa fuera de contrato en {}", rem.id),
                    descripcion: format!(
                        "Remito {} aplica USD {:.2}/tn vs tarifario vigente de {} (USD {:.2}/tn). Desvío: USD {:.2}.",
                        rem.id,
                        rem.tarifa_unitaria_cents as f64 / 100.0,
                        oc.numero,
                        oc.tarifa_arena_tn_cents as f64 / 100.0,
                        delta_cents as f64 / 100.0
                    ),
                    fuente_regla: self.rule_source("R04_TOPE_Y_TARIFA_OC"),
                    monto_en_riesgo_cents: delta_cents,
                    documentos_relacionados: vec![oc.id.clone(), rem.id.clone()],
                });
            }
        }

        let total_neto_oc: i64 = self
            .facturas
            .values()
            .filter(|f| f.oc_id == oc_id)
            .map(|f| f.monto_neto_cents)
            .sum();
        if total_neto_oc > oc.tope_monetario_cents {
            let excess = total_neto_oc - oc.tope_monetario_cents;
            anomalies.push(Anomaly {
                id: format!("ANOM-R04-TOPE-{}", oc_id),
                rule_id: "R04_TOPE_Y_TARIFA_OC".to_string(),
                codigo_desafio: "L08".to_string(),
                oc_id: oc_id.to_string(),
                severidad: ConciliationStatus::Bloqueado,
                titulo: format!("Exceso de tope monetario en {}", oc.numero),
                descripcion: format!(
                    "Facturación neta acumulada (USD {:.2}) supera el tope de la OC (USD {:.2}) por USD {:.2}.",
                    total_neto_oc as f64 / 100.0,
                    oc.tope_monetario_cents as f64 / 100.0,
                    excess as f64 / 100.0
                ),
                fuente_regla: self.rule_source("R04_TOPE_Y_TARIFA_OC"),
                monto_en_riesgo_cents: excess,
                documentos_relacionados: vec![oc.id.clone()],
            });
        }

        // 5. R05 (L22): Trabajo ejecutado y firmado sin certificar (out-degree RESPALDA == 0)
        for pd in self.partes.values().filter(|p| p.oc_id == oc_id) {
            let has_both_sigs = pd
                .firma_contratista
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
                && pd
                    .firma_comitente
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
            if has_both_sigs {
                let out_respalda = self
                    .node_idx
                    .get(&pd.id)
                    .map(|&idx| {
                        self.graph
                            .edges_directed(idx, Direction::Outgoing)
                            .filter(|e| e.weight().kind == EdgeKind::Respalda)
                            .count()
                    })
                    .unwrap_or(0);
                if out_respalda == 0 {
                    anomalies.push(Anomaly {
                        id: format!("ANOM-R05-{}", pd.id),
                        rule_id: "R05_TRABAJO_SIN_CERTIFICAR".to_string(),
                        codigo_desafio: "L22".to_string(),
                        oc_id: oc_id.to_string(),
                        severidad: ConciliationStatus::Observado,
                        titulo: format!("Trabajo ejecutado sin certificar ({})", pd.id),
                        descripcion: format!(
                            "Parte {} ({:.1} hs op) está firmado en campo pero no se vinculó a ninguna certificación ni factura.",
                            pd.id, pd.horas_operativas
                        ),
                        fuente_regla: self.rule_source("R05_TRABAJO_SIN_CERTIFICAR"),
                        monto_en_riesgo_cents: pd.monto_calculado_cents,
                        documentos_relacionados: vec![pd.id.clone()],
                    });
                }
            }
        }

        anomalies
    }

    pub fn conciliar_oc(&self, oc_id: &str) -> Option<SubgraphResponse> {
        let oc = self.ocs.get(oc_id)?.clone();
        let pozo = self.pozos.get(&oc.pozo_id).cloned();
        let anomalies = self.detectar_anomalias_oc(oc_id);

        let mut blocked_docs: HashSet<String> = HashSet::new();
        let mut observed_docs: HashSet<String> = HashSet::new();
        let mut status = ConciliationStatus::Ok;
        let mut desvio_cents: i64 = 0;
        let mut sin_certificar_cents: i64 = 0;

        for a in &anomalies {
            if a.severidad > status {
                status = a.severidad;
            }
            if a.codigo_desafio == "L22" {
                sin_certificar_cents += a.monto_en_riesgo_cents;
            } else {
                desvio_cents += a.monto_en_riesgo_cents;
            }
            for doc in &a.documentos_relacionados {
                if a.severidad == ConciliationStatus::Bloqueado {
                    blocked_docs.insert(doc.clone());
                } else {
                    observed_docs.insert(doc.clone());
                }
            }
        }

        let node_status = |id: &str| -> ConciliationStatus {
            if blocked_docs.contains(id) {
                ConciliationStatus::Bloqueado
            } else if observed_docs.contains(id) {
                ConciliationStatus::Observado
            } else {
                ConciliationStatus::Ok
            }
        };

        let mut nodes = Vec::new();
        let mut oc_node_ids = HashSet::new();

        // Column 0: OC Marco
        nodes.push(GraphNode {
            id: oc.id.clone(),
            kind: NodeKind::OcMarco,
            oc_id: oc.id.clone(),
            label: oc.numero.clone(),
            subtitle: format!("{} · Tope USD {:.0}", oc.proveedor, oc.tope_monetario_cents as f64 / 100.0),
            amount_cents: oc.tope_monetario_cents,
            status: node_status(&oc.id),
            column: 0,
            meta: serde_json::to_value(&oc).unwrap_or_default(),
        });
        oc_node_ids.insert(oc.id.clone());

        // Column 1: Partes & Remitos
        let mut oc_partes: Vec<&ParteDiario> = self.partes.values().filter(|p| p.oc_id == oc_id).collect();
        oc_partes.sort_by(|a, b| a.id.cmp(&b.id));
        for pd in oc_partes {
            let sig_txt = if pd.firma_comitente.is_some() { "Firmado" } else { "Sin firma sup." };
            nodes.push(GraphNode {
                id: pd.id.clone(),
                kind: NodeKind::ParteDiario,
                oc_id: oc.id.clone(),
                label: pd.id.clone(),
                subtitle: format!("{:.1}h op · {:.1}h sb · {}", pd.horas_operativas, pd.horas_standby, sig_txt),
                amount_cents: pd.monto_calculado_cents,
                status: node_status(&pd.id),
                column: 1,
                meta: serde_json::to_value(pd).unwrap_or_default(),
            });
            oc_node_ids.insert(pd.id.clone());
        }

        let mut oc_remitos: Vec<&Remito> = self.remitos.values().filter(|r| r.oc_id == oc_id).collect();
        oc_remitos.sort_by(|a, b| a.id.cmp(&b.id));
        for rem in oc_remitos {
            let amt = Self::remito_amount_cents(rem);
            nodes.push(GraphNode {
                id: rem.id.clone(),
                kind: NodeKind::Remito,
                oc_id: oc.id.clone(),
                label: rem.id.clone(),
                subtitle: format!("{:.0} {} · USD {:.0}/{}", rem.cantidad, rem.unidad, rem.tarifa_unitaria_cents as f64 / 100.0, rem.unidad),
                amount_cents: amt,
                status: node_status(&rem.id),
                column: 1,
                meta: serde_json::to_value(rem).unwrap_or_default(),
            });
            oc_node_ids.insert(rem.id.clone());
        }

        // Column 2: Certificaciones
        let mut oc_certs: Vec<&Certificacion> = self.certificaciones.values().filter(|c| c.oc_id == oc_id).collect();
        oc_certs.sort_by(|a, b| a.id.cmp(&b.id));
        for cert in oc_certs {
            nodes.push(GraphNode {
                id: cert.id.clone(),
                kind: NodeKind::Certificacion,
                oc_id: oc.id.clone(),
                label: cert.id.clone(),
                subtitle: format!(
                    "{}{}",
                    cert.periodo,
                    if cert.es_parcial { " · PARCIAL" } else { "" }
                ),
                amount_cents: cert.monto_declarado_cents,
                status: node_status(&cert.id),
                column: 2,
                meta: serde_json::to_value(cert).unwrap_or_default(),
            });
            oc_node_ids.insert(cert.id.clone());
        }

        // Column 3: Facturas
        let mut oc_facs: Vec<&Factura> = self.facturas.values().filter(|f| f.oc_id == oc_id).collect();
        oc_facs.sort_by(|a, b| a.id.cmp(&b.id));
        let total_facturado_cents: i64 = oc_facs.iter().map(|f| f.monto_neto_cents).sum();
        for fac in oc_facs {
            nodes.push(GraphNode {
                id: fac.id.clone(),
                kind: NodeKind::Factura,
                oc_id: oc.id.clone(),
                label: fac.numero.clone(),
                subtitle: format!("Neto USD {:.0} · {}", fac.monto_neto_cents as f64 / 100.0, fac.fecha),
                amount_cents: fac.monto_neto_cents,
                status: node_status(&fac.id),
                column: 3,
                meta: serde_json::to_value(fac).unwrap_or_default(),
            });
            oc_node_ids.insert(fac.id.clone());
        }

        // Total respaldado (unique remitos + partes linked to certs)
        let mut backed_ids: HashSet<String> = HashSet::new();
        for cert in self.certificaciones.values().filter(|c| c.oc_id == oc_id) {
            for rid in &cert.respaldo_ids {
                backed_ids.insert(rid.clone());
            }
        }
        let mut total_respaldado_cents: i64 = 0;
        for id in &backed_ids {
            if let Some(r) = self.remitos.get(id) {
                total_respaldado_cents += Self::remito_amount_cents(r);
            } else if let Some(p) = self.partes.get(id) {
                total_respaldado_cents += p.monto_calculado_cents;
            }
        }

        // Edges within OC subgraph
        let mut edges = Vec::new();
        for e in self.graph.edge_references() {
            let src = &self.graph[e.source()].id;
            let dst = &self.graph[e.target()].id;
            if oc_node_ids.contains(src) && oc_node_ids.contains(dst) {
                let kind = e.weight().kind;
                let (color, dashed) = if blocked_docs.contains(src) && blocked_docs.contains(dst) {
                    (EdgeColor::Red, true)
                } else if (kind == EdgeKind::Autoriza && blocked_docs.contains(dst))
                    || (kind == EdgeKind::FacturadaEn && (blocked_docs.contains(src) || blocked_docs.contains(dst)))
                {
                    (EdgeColor::Red, true)
                } else if observed_docs.contains(src) || observed_docs.contains(dst) {
                    (EdgeColor::Yellow, false)
                } else {
                    (EdgeColor::Green, false)
                };

                let label = match kind {
                    EdgeKind::Autoriza => "AUTORIZA",
                    EdgeKind::Respalda => "RESPALDA",
                    EdgeKind::FacturadaEn => "FACTURADA_EN",
                }
                .to_string();

                edges.push(GraphEdge {
                    id: format!("{}-{}-{}", src, label, dst),
                    source: src.clone(),
                    target: dst.clone(),
                    kind,
                    color,
                    dashed,
                    label,
                });
            }
        }

        Some(SubgraphResponse {
            oc,
            pozo,
            status,
            total_facturado_cents,
            total_respaldado_cents,
            desvio_cents,
            sin_certificar_cents,
            anomalies,
            nodes,
            edges,
        })
    }

    pub fn list_ocs(&self) -> Vec<OCSummary> {
        let mut out = Vec::new();
        for oc_id in &self.oc_order {
            if let Some(sub) = self.conciliar_oc(oc_id) {
                out.push(OCSummary {
                    oc: sub.oc,
                    pozo: sub.pozo,
                    status: sub.status,
                    total_facturado_cents: sub.total_facturado_cents,
                    total_respaldado_cents: sub.total_respaldado_cents,
                    desvio_cents: sub.desvio_cents,
                    sin_certificar_cents: sub.sin_certificar_cents,
                    anomaly_count: sub.anomalies.len(),
                    node_count: sub.nodes.len(),
                });
            }
        }
        out
    }

    pub fn all_anomalies(&self) -> Vec<Anomaly> {
        let mut all = Vec::new();
        for oc_id in &self.oc_order {
            all.extend(self.detectar_anomalias_oc(oc_id));
        }
        all
    }

    pub fn risk_summary(&self) -> RiskSummary {
        let summaries = self.list_ocs();
        let all_anom = self.all_anomalies();

        let mut total_conciliado_cents: i64 = 0;
        let mut total_en_disputa_cents: i64 = 0;
        let mut total_sin_certificar_cents: i64 = 0;
        let mut ocs_ok = 0;
        let mut ocs_observadas = 0;
        let mut ocs_bloqueadas = 0;

        for s in &summaries {
            total_en_disputa_cents += s.desvio_cents;
            total_sin_certificar_cents += s.sin_certificar_cents;
            let clean_part = (s.total_facturado_cents - s.desvio_cents).max(0);
            total_conciliado_cents += clean_part;
            match s.status {
                ConciliationStatus::Ok => ocs_ok += 1,
                ConciliationStatus::Observado => ocs_observadas += 1,
                ConciliationStatus::Bloqueado => ocs_bloqueadas += 1,
            }
        }

        let mut anomalies_by_rule: HashMap<String, usize> = HashMap::new();
        for a in &all_anom {
            *anomalies_by_rule.entry(a.rule_id.clone()).or_insert(0) += 1;
        }

        let total_documents = self.ocs.len()
            + self.partes.len()
            + self.remitos.len()
            + self.certificaciones.len()
            + self.facturas.len();

        RiskSummary {
            total_conciliado_cents,
            total_en_disputa_cents,
            total_sin_certificar_cents,
            total_ocs: summaries.len(),
            ocs_ok,
            ocs_observadas,
            ocs_bloqueadas,
            total_anomalies: all_anom.len(),
            total_documents,
            anomalies_by_rule,
        }
    }

    pub fn ingest_document(&mut self, req: IngestDocRequest) -> IngestResult {
        let (oc_id, pozo_id) = self.resolve_oc_and_pozo(req.oc_id.as_deref(), req.pozo.as_deref());
        let oc = self.ocs.get(&oc_id).cloned().expect("OC exists");
        let tipo = req.tipo_doc.to_lowercase();

        let doc_id = match tipo.as_str() {
            "remito" => {
                let id = req.id.unwrap_or_else(|| format!("REM-{}", 950 + self.remitos.len()));
                let qty = req.cantidad.unwrap_or(60.0);
                let rate = req.tarifa_unitaria_cents.unwrap_or(oc.tarifa_arena_tn_cents);
                let rem = Remito {
                    id: id.clone(),
                    oc_id: oc_id.clone(),
                    pozo_id: pozo_id.clone(),
                    fecha: req.fecha.unwrap_or_else(|| "2026-06-22".to_string()),
                    tipo_insumo_servicio: "Arena silícea 40/70".to_string(),
                    cantidad: qty,
                    unidad: req.unidad.unwrap_or_else(|| "tn".to_string()),
                    tarifa_unitaria_cents: rate,
                    firma_recepcion: req.firma_comitente,
                };
                self.ensure_node(&id, NodeKind::Remito, &oc_id);
                self.add_edge_unique(&oc_id, &id, EdgeKind::Autoriza);
                self.remitos.insert(id.clone(), rem);
                id
            }
            "certificacion" => {
                let id = req.id.unwrap_or_else(|| format!("CERT-LIVE-{}", self.certificaciones.len() + 1));
                let respaldos = req.respaldo_ids.unwrap_or_default();
                let monto = req.monto_cents.unwrap_or(0);
                let cert = Certificacion {
                    id: id.clone(),
                    oc_id: oc_id.clone(),
                    periodo: req.fecha.unwrap_or_else(|| "2026-06".to_string()),
                    monto_declarado_cents: monto,
                    estado: "PENDIENTE".to_string(),
                    es_parcial: false,
                    respaldo_ids: respaldos.clone(),
                };
                self.ensure_node(&id, NodeKind::Certificacion, &oc_id);
                for rid in respaldos {
                    self.add_edge_unique(&rid, &id, EdgeKind::Respalda);
                }
                self.certificaciones.insert(id.clone(), cert);
                id
            }
            "factura" => {
                let raw_id = req.id.unwrap_or_else(|| format!("FAC-LIVE-{}", self.facturas.len() + 1));
                let id = if raw_id.starts_with("FAC-") {
                    raw_id.clone()
                } else {
                    format!("FAC-{}", raw_id)
                };
                let numero = raw_id.strip_prefix("FAC-").unwrap_or(&raw_id).to_string();
                let neto = req.monto_neto_cents.or(req.monto_cents).unwrap_or(0);
                let imp = req.impuestos_cents.unwrap_or_else(|| (neto as f64 * 0.21).round() as i64);
                let total = req.monto_total_cents.unwrap_or(neto + imp);
                let cert_ids = req.certificacion_ids.unwrap_or_default();
                let fac = Factura {
                    id: id.clone(),
                    numero,
                    oc_id: oc_id.clone(),
                    proveedor: req.proveedor.unwrap_or_else(|| oc.proveedor.clone()),
                    fecha: req.fecha.unwrap_or_else(|| "2026-06-22".to_string()),
                    monto_neto_cents: neto,
                    impuestos_cents: imp,
                    monto_total_cents: total,
                    moneda: "USD".to_string(),
                    cantidad_facturada_arena_tn: req
                        .cantidad_facturada_arena_tn
                        .or(req.cantidad)
                        .unwrap_or(0.0),
                    certificacion_ids: cert_ids.clone(),
                };
                self.ensure_node(&id, NodeKind::Factura, &oc_id);
                for cid in cert_ids {
                    self.add_edge_unique(&cid, &id, EdgeKind::FacturadaEn);
                }
                self.facturas.insert(id.clone(), fac);
                id
            }
            _ => {
                // Default: parte_diario
                let id = req.id.unwrap_or_else(|| format!("PD-{}", 408 + self.partes.len()));
                let h_op = req.horas_operativas.unwrap_or(0.0);
                let h_sb = req.horas_standby.unwrap_or(3.0);
                let monto = req.monto_cents.unwrap_or_else(|| {
                    (h_op * oc.tarifa_hora_op_cents as f64 + h_sb * oc.tarifa_standby_h_cents as f64).round() as i64
                });
                let pd = ParteDiario {
                    id: id.clone(),
                    oc_id: oc_id.clone(),
                    pozo_id: pozo_id.clone(),
                    fecha: req.fecha.unwrap_or_else(|| "2026-06-22".to_string()),
                    horas_operativas: h_op,
                    horas_standby: h_sb,
                    firma_contratista: req.firma_contratista.or_else(|| Some("Supervisor Campo".to_string())),
                    firma_comitente: req.firma_comitente,
                    asistencia_validada: true,
                    monto_calculado_cents: monto,
                };
                self.ensure_node(&id, NodeKind::ParteDiario, &oc_id);
                self.add_edge_unique(&oc_id, &id, EdgeKind::Autoriza);
                self.partes.insert(id.clone(), pd);
                id
            }
        };

        let sub = self.conciliar_oc(&oc_id).expect("Subgraph exists");
        let missing_standby_sig = self
            .partes
            .get(&doc_id)
            .map(|p| p.horas_standby > 0.0 && p.firma_comitente.is_none())
            .unwrap_or(false);

        let friendly_reply = if missing_standby_sig {
            let pd = self.partes.get(&doc_id).unwrap();
            format!(
                "Recibido el parte {} para {} ({:.0} hs de standby). Ya lo crucé con la {} y veo que falta la firma del supervisor de operadora para certificar standby. ¿Me pasás el nombre o foto de la firma así no queda trabado al cierre?",
                pd.id, pozo_id, pd.horas_standby, oc_id
            )
        } else {
            format!(
                "Documento {} vinculado a {} ({}). Estado de la OC: {:?} con {} observaciones activas.",
                doc_id,
                oc_id,
                pozo_id,
                sub.status,
                sub.anomalies.len()
            )
        };

        IngestResult {
            doc_id,
            oc_id,
            resolved_pozo: pozo_id,
            status: sub.status,
            anomalies: sub.anomalies,
            friendly_reply,
        }
    }

    pub fn ingest_csv_batch(&mut self, csv_bytes: &[u8]) -> Result<Vec<IngestResult>, String> {
        let text = String::from_utf8_lossy(csv_bytes);
        let text = text.trim_start_matches('\u{feff}');
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header_line = lines.next().ok_or("El CSV está vacío")?;
        let sep = if header_line.contains(';') && !header_line.contains(',') {
            ';'
        } else {
            ','
        };
        let headers: Vec<String> = header_line
            .split(sep)
            .map(|h| h.trim().trim_matches('"').to_lowercase())
            .collect();
        let idx_of = |name: &str| headers.iter().position(|h| h == name);

        let mut results = Vec::new();
        for line in lines {
            let cols: Vec<String> = line
                .split(sep)
                .map(|c| c.trim().trim_matches('"').to_string())
                .collect();
            let get = |name: &str| -> Option<String> {
                idx_of(name)
                    .and_then(|i| cols.get(i))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            let get_f64 = |name: &str| -> Option<f64> {
                get(name).and_then(|s| s.replace(',', ".").parse::<f64>().ok())
            };
            let get_cents = |name_usd: &str, name_cents: &str| -> Option<i64> {
                if let Some(c) = get(name_cents).and_then(|s| s.parse::<i64>().ok()) {
                    return Some(c);
                }
                get_f64(name_usd).map(|u| (u * 100.0).round() as i64)
            };

            let tipo_doc = get("tipo_doc").unwrap_or_else(|| "parte_diario".to_string());
            let split_ids = |name: &str| -> Option<Vec<String>> {
                get(name).map(|s| {
                    s.split('|')
                        .flat_map(|p| p.split('+'))
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect()
                })
            };

            let req = IngestDocRequest {
                tipo_doc,
                id: get("id"),
                oc_id: get("oc_id"),
                pozo: get("pozo"),
                proveedor: get("proveedor"),
                fecha: get("fecha"),
                horas_operativas: get_f64("horas_operativas"),
                horas_standby: get_f64("horas_standby"),
                cantidad: get_f64("cantidad"),
                unidad: get("unidad"),
                tarifa_unitaria_cents: get_cents("tarifa_unitaria_usd", "tarifa_unitaria_cents"),
                monto_cents: get_cents("monto_usd", "monto_cents"),
                monto_neto_cents: get_cents("monto_neto_usd", "monto_neto_cents"),
                impuestos_cents: get_cents("impuestos_usd", "impuestos_cents"),
                monto_total_cents: get_cents("monto_total_usd", "monto_total_cents"),
                cantidad_facturada_arena_tn: get_f64("cantidad_facturada_arena_tn"),
                firma_contratista: get("firma_contratista"),
                firma_comitente: get("firma_comitente"),
                respaldo_ids: split_ids("respaldo_ids"),
                certificacion_ids: split_ids("certificacion_ids"),
            };
            results.push(self.ingest_document(req));
        }

        if results.is_empty() {
            return Err("El CSV no contiene filas de datos después del encabezado".to_string());
        }
        Ok(results)
    }

    pub fn generar_reclamo(&self, oc_id: &str, anomaly_id: Option<&str>) -> Option<ClaimDraft> {
        let sub = self.conciliar_oc(oc_id)?;
        let target_anoms: Vec<&Anomaly> = if let Some(aid) = anomaly_id {
            sub.anomalies.iter().filter(|a| a.id == aid).collect()
        } else {
            sub.anomalies.iter().collect()
        };

        let mut docs: Vec<String> = Vec::new();
        let mut total_risk: i64 = 0;
        let mut bullets = Vec::new();

        for a in target_anoms {
            total_risk += a.monto_en_riesgo_cents;
            for d in &a.documentos_relacionados {
                if !docs.contains(d) {
                    docs.push(d.clone());
                }
            }
            bullets.push(format!(
                "- [{} / {}] {}: {} (Monto en disputa: USD {:.2} | Ref: {})",
                a.codigo_desafio,
                a.rule_id,
                a.titulo,
                a.descripcion,
                a.monto_en_riesgo_cents as f64 / 100.0,
                a.fuente_regla
            ));
        }

        let asunto = format!(
            "Observación automática {} · {} ({})",
            sub.oc.numero,
            sub.oc.proveedor,
            sub.pozo.as_ref().map(|p| p.id.as_str()).unwrap_or(&sub.oc.pozo_id)
        );

        let mensaje_whatsapp = format!(
            "Hola equipo de {}, informamos observación sobre la {} (Pozo {}):\n{}\n\nDocumentos citados: {}.\nMonto total observado/pendiente: USD {:.2}.\nPor favor regularizar respaldo o emitir Nota de Crédito antes del cierre de certificación.",
            sub.oc.proveedor,
            sub.oc.numero,
            sub.pozo.as_ref().map(|p| p.id.as_str()).unwrap_or(&sub.oc.pozo_id),
            if bullets.is_empty() {
                "- Sin desvíos activos.".to_string()
            } else {
                bullets.join("\n")
            },
            if docs.is_empty() { sub.oc.id.clone() } else { docs.join(", ") },
            total_risk as f64 / 100.0
        );

        Some(ClaimDraft {
            oc_id: sub.oc.id,
            proveedor: sub.oc.proveedor,
            operadora: sub.oc.operadora,
            asunto,
            mensaje_whatsapp,
            monto_en_riesgo_cents: total_risk,
            documentos_citados: docs,
        })
    }
}

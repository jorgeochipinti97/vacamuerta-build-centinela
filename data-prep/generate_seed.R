# Generates deterministic Vaca Muerta seed data from real Secretaria de Energia CSV (Adjunto IV)
# Output: data-prep/seed_data.json (zero external R packages required)

set.seed(20261209)

# --- Minimal base-R JSON serializer ---
escape_json_str <- function(s) {
  s <- gsub("\\\\", "\\\\\\\\", s)
  s <- gsub("\"", "\\\\\"", s)
  s <- gsub("\n", "\\\\n", s)
  s <- gsub("\r", "\\\\r", s)
  s <- gsub("\t", "\\\\t", s)
  paste0("\"", s, "\"")
}

to_json <- function(x, indent = 0) {
  pad <- paste(rep("  ", indent), collapse = "")
  pad_in <- paste(rep("  ", indent + 1), collapse = "")

  if (is.null(x)) return("null")
  if (is.logical(x) && length(x) == 1) {
    if (is.na(x)) return("null")
    return(if (x) "true" else "false")
  }
  if (is.numeric(x) && length(x) == 1) {
    if (is.na(x)) return("null")
    if (abs(x - round(x)) < 1e-9 && abs(x) < 9e15) {
      return(sprintf("%.0f", x))
    }
    return(formatC(x, format = "fg", digits = 6))
  }
  if (is.character(x) && length(x) == 1) {
    if (is.na(x)) return("null")
    return(escape_json_str(x))
  }

  # Atomic vector of length != 1 -> JSON array
  if (is.atomic(x) && !is.list(x)) {
    if (length(x) == 0) return("[]")
    items <- vapply(seq_along(x), function(i) to_json(x[i], indent + 1), character(1))
    return(paste0("[", paste(items, collapse = ", "), "]"))
  }

  # List: named -> object, unnamed -> array
  nms <- names(x)
  if (!is.null(nms) && any(nzchar(nms))) {
    if (length(x) == 0) return("{}")
    entries <- vapply(seq_along(x), function(i) {
      k <- escape_json_str(nms[i])
      v <- to_json(x[[i]], indent + 1)
      paste0(pad_in, k, ": ", v)
    }, character(1))
    return(paste0("{\n", paste(entries, collapse = ",\n"), "\n", pad, "}"))
  } else {
    if (length(x) == 0) return("[]")
    entries <- vapply(seq_along(x), function(i) {
      paste0(pad_in, to_json(x[[i]], indent + 1))
    }, character(1))
    return(paste0("[\n", paste(entries, collapse = ",\n"), "\n", pad, "]"))
  }
}

# Helper to mark explicit JSON arrays even when length 1
as_array <- function(x) {
  if (length(x) == 0) return(list())
  as.list(x)
}

# --- 1. Load and clean real CSV ---
csv_path <- "data-prep/raw/fractura_adjunto_iv.csv"
lines <- readLines(csv_path, encoding = "UTF-8", warn = FALSE)
lines[1] <- sub("^\ufeff", "", lines[1])
df <- read.csv(text = paste(lines, collapse = "\n"), stringsAsFactors = FALSE)

df$arena_total_tn <- as.numeric(df$arena_bombeada_nacional_tn) + as.numeric(df$arena_bombeada_importada_tn)
df$cantidad_fracturas <- as.integer(df$cantidad_fracturas)
df$agua_inyectada_m3 <- as.numeric(df$agua_inyectada_m3)

vm <- df[
  tolower(df$formacion_productiva) == "vaca muerta" &
    df$cuenca == "NEUQUINA" &
    df$anio >= 2025 &
    !is.na(df$arena_total_tn) & df$arena_total_tn > 500 &
    !is.na(df$fecha_inicio_fractura) & !is.na(df$fecha_fin_fractura) &
    df$fecha_inicio_fractura <= df$fecha_fin_fractura,
]
vm <- vm[!duplicated(vm$sigla), ]

pick_first <- function(pattern_emp = NULL, pattern_yac = NULL, exclude = character(0)) {
  sub_df <- vm[!(vm$sigla %in% exclude), ]
  if (!is.null(pattern_emp)) sub_df <- sub_df[grepl(pattern_emp, toupper(sub_df$empresa_informante)), ]
  if (!is.null(pattern_yac)) sub_df <- sub_df[grepl(pattern_yac, toupper(sub_df$yacimiento)), ]
  sub_df <- sub_df[order(-sub_df$anio, -sub_df$mes), ]
  if (nrow(sub_df) == 0) return(NULL)
  sub_df[1, ]
}

# Pick 12 representative real wells across major Vaca Muerta operators
selected <- list()
chosen <- character(0)

targets <- list(
  list(emp = "PLUSPETROL", yac = "LA CALERA", alias = "LCav-12"),
  list(emp = "YPF", yac = "LA AMARGA CHICA", alias = "LACh-856"),
  list(emp = "YPF", yac = "LOMA CAMPANA", alias = "LLL-1833"),
  list(emp = "YPF", yac = "LA ANGOSTURA SUR II", alias = "LajE-158"),
  list(emp = "PAMPA ENERGIA", yac = NULL, alias = "PAM-01"),
  list(emp = "VISTA", yac = NULL, alias = "VIS-01"),
  list(emp = "PAN AMERICAN", yac = NULL, alias = "PAE-01"),
  list(emp = "PLUSPETROL", yac = "BAJO DEL CHOIQUE", alias = "BdC-1056"),
  list(emp = "SHELL", yac = NULL, alias = "SHE-01"),
  list(emp = "TECPETROL", yac = NULL, alias = "TEC-01"),
  list(emp = "YPF", yac = "BANDURRIA SUR", alias = "BS-01"),
  list(emp = "PAMPA ENERGIA", yac = NULL, alias = "PAM-02")
)

for (t in targets) {
  row <- pick_first(t$emp, t$yac, chosen)
  if (is.null(row)) row <- pick_first(NULL, NULL, chosen)
  chosen <- c(chosen, row$sigla)
  selected[[length(selected) + 1]] <- list(row = row, alias = t$alias)
}

pozos <- lapply(selected, function(item) {
  r <- item$row
  list(
    id = r$sigla,
    id_pozo = as.integer(r$idpozo),
    alias = item$alias,
    yacimiento = r$yacimiento,
    concesion = r$areapermisoconcesion,
    operadora = r$empresa_informante,
    etapas_programadas = as.integer(r$cantidad_fracturas),
    arena_total_tn = round(r$arena_total_tn, 2),
    agua_m3 = round(r$agua_inyectada_m3, 2),
    fecha_inicio = r$fecha_inicio_fractura,
    fecha_fin = r$fecha_fin_fractura
  )
})

proveedores <- c(
  "Transportes del Sur S.R.L.",
  "Servicios Petroleros Neuquén S.A.",
  "Logística Añelo S.A.",
  "Vial & Arenas Patagónicas S.R.L.",
  "Ingeniería de Pozo Austral S.A.",
  "Grupo Bombeo Cuenca S.A."
)

ocs <- list()
partes <- list()
remitos <- list()
certificaciones <- list()
facturas <- list()

# --- 2. Star Case OC-9041 (La Calera / LCav-12) ---
p1 <- pozos[[1]]
ocs[[1]] <- list(
  id = "OC-9041",
  numero = "OC-9041",
  operadora = p1$operadora,
  proveedor = "Transportes del Sur S.R.L.",
  pozo_id = p1$id,
  vigencia_desde = "2026-05-01",
  vigencia_hasta = "2026-08-31",
  tope_monetario_cents = 18000000,   # USD 180,000.00
  tarifa_arena_tn_cents = 14000,     # USD 140.00 / tn
  tarifa_hora_op_cents = 45000,      # USD 450.00 / h
  tarifa_standby_h_cents = 32000     # USD 320.00 / h
)

# Historical legitimate remitos & invoice for OC-9041
remitos[[length(remitos) + 1]] <- list(
  id = "REM-888", oc_id = "OC-9041", pozo_id = p1$id, fecha = "2026-06-02",
  tipo_insumo_servicio = "Arena silícea 40/70", cantidad = 100.0, unidad = "tn",
  tarifa_unitaria_cents = 14000, firma_recepcion = "Ing. M. Pereyra"
)
remitos[[length(remitos) + 1]] <- list(
  id = "REM-891", oc_id = "OC-9041", pozo_id = p1$id, fecha = "2026-06-05",
  tipo_insumo_servicio = "Arena silícea 40/70", cantidad = 60.0, unidad = "tn",
  tarifa_unitaria_cents = 14000, firma_recepcion = "Ing. M. Pereyra"
)
remitos[[length(remitos) + 1]] <- list(
  id = "REM-889", oc_id = "OC-9041", pozo_id = p1$id, fecha = "2026-06-11",
  tipo_insumo_servicio = "Arena silícea 40/70", cantidad = 60.0, unidad = "tn",
  tarifa_unitaria_cents = 14000, firma_recepcion = "Ing. R. Gómez"
)
remitos[[length(remitos) + 1]] <- list(
  id = "REM-890", oc_id = "OC-9041", pozo_id = p1$id, fecha = "2026-06-13",
  tipo_insumo_servicio = "Arena silícea 40/70", cantidad = 60.0, unidad = "tn",
  tarifa_unitaria_cents = 14000, firma_recepcion = "Ing. R. Gómez"
)

# Signed daily logs (PD-401..PD-404 certified, PD-405 ORPHAN L22)
for (d in 1:4) {
  pid <- sprintf("PD-%d", 400 + d)
  partes[[length(partes) + 1]] <- list(
    id = pid, oc_id = "OC-9041", pozo_id = p1$id,
    fecha = sprintf("2026-06-%02d", 2 + d * 2),
    horas_operativas = 10.0, horas_standby = 0.0,
    firma_contratista = "J. Morales", firma_comitente = "Ing. M. Pereyra",
    asistencia_validada = TRUE, monto_calculado_cents = 450000
  )
}
# Orphan approved Parte Diario (L22: executed & signed, NOT connected to any certification)
partes[[length(partes) + 1]] <- list(
  id = "PD-405", oc_id = "OC-9041", pozo_id = p1$id,
  fecha = "2026-06-16",
  horas_operativas = 10.0, horas_standby = 0.0,
  firma_contratista = "J. Morales", firma_comitente = "Ing. R. Gómez",
  asistencia_validada = TRUE, monto_calculado_cents = 450000
)

# CERT-9041-01 (already invoiced last week in FAC-0004-00018105)
certificaciones[[length(certificaciones) + 1]] <- list(
  id = "CERT-9041-01", oc_id = "OC-9041", periodo = "2026-06-S1",
  monto_declarado_cents = 2240000 + 1800000, # 160 tn (22,400) + 40h op (18,000) = USD 40,400
  estado = "APROBADA", es_parcial = FALSE,
  respaldo_ids = as_array(c("REM-888", "REM-891", "PD-401", "PD-402", "PD-403", "PD-404"))
)
facturas[[length(facturas) + 1]] <- list(
  id = "FAC-0004-00018105", numero = "0004-00018105", oc_id = "OC-9041",
  proveedor = "Transportes del Sur S.R.L.", fecha = "2026-06-14",
  monto_neto_cents = 4040000, impuestos_cents = 848400, monto_total_cents = 4888400,
  moneda = "USD", cantidad_facturada_arena_tn = 160.0,
  certificacion_ids = as_array(c("CERT-9041-01"))
)

# CERT-9041-02 (links REM-889 + REM-890 + DUPLICATE REM-891 = 180 tn = USD 25,200)
# AND FAC-0004-00018291 bills 210 tn = USD 29,400 (+ USD 4,200 over 180 tn, plus REM-891 double-billed!)
certificaciones[[length(certificaciones) + 1]] <- list(
  id = "CERT-9041-02", oc_id = "OC-9041", periodo = "2026-06-S2",
  monto_declarado_cents = 2940000, # declares 210 tn @ USD 140 = USD 29,400
  estado = "OBSERVADA", es_parcial = FALSE,
  respaldo_ids = as_array(c("REM-889", "REM-890", "REM-891"))
)
facturas[[length(facturas) + 1]] <- list(
  id = "FAC-0004-00018291", numero = "0004-00018291", oc_id = "OC-9041",
  proveedor = "Transportes del Sur S.R.L.", fecha = "2026-06-21",
  monto_neto_cents = 2940000, impuestos_cents = 617400, monto_total_cents = 3557400,
  moneda = "USD", cantidad_facturada_arena_tn = 210.0,
  certificacion_ids = as_array(c("CERT-9041-02"))
)

# --- 3. Remaining 11 OCs (mix of clean OK and targeted anomalies) ---
parte_seq <- 500
rem_seq <- 900
fac_seq <- 18300

for (idx in 2:length(pozos)) {
  p <- pozos[[idx]]
  oc_num <- sprintf("OC-%d", 9040 + idx)
  prov <- proveedores[((idx - 1) %% length(proveedores)) + 1]

  tope_cents <- 16000000
  if (idx == 4) tope_cents <- 6000000 # OC-9044 will exceed cap

  ocs[[length(ocs) + 1]] <- list(
    id = oc_num, numero = oc_num, operadora = p$operadora, proveedor = prov,
    pozo_id = p$id, vigencia_desde = "2026-01-01", vigencia_hasta = "2026-12-31",
    tope_monetario_cents = tope_cents, tarifa_arena_tn_cents = 14000,
    tarifa_hora_op_cents = 45000, tarifa_standby_h_cents = 32000
  )

  # Each OC gets 5 remitos + 6 partes diarios
  oc_rem_ids <- character(0)
  oc_pd_ids <- character(0)
  oc_rem_sum <- 0
  oc_pd_sum <- 0

  for (j in 1:5) {
    rem_seq <- rem_seq + 1
    rid <- sprintf("REM-%d", rem_seq)
    qty <- 80.0
    rate <- 14000
    if (idx == 4 && j == 5) rate <- 16800 # Tariff deviation on OC-9044 (+20%)
    remitos[[length(remitos) + 1]] <- list(
      id = rid, oc_id = oc_num, pozo_id = p$id,
      fecha = sprintf("2026-07-%02d", j * 3),
      tipo_insumo_servicio = "Arena silícea 40/70", cantidad = qty, unidad = "tn",
      tarifa_unitaria_cents = rate, firma_recepcion = "Sup. Campo"
    )
    oc_rem_ids <- c(oc_rem_ids, rid)
    oc_rem_sum <- oc_rem_sum + round(qty * rate)
  }

  for (k in 1:6) {
    parte_seq <- parte_seq + 1
    pid <- sprintf("PD-%d", parte_seq)
    h_op <- 10.0
    h_sb <- 0.0
    firma_com <- "Sup. Operadora"
    asist <- TRUE

    # Inject Standby without signature on OC-9043 (idx == 3, k == 6)
    if (idx == 3 && k == 6) {
      h_sb <- 4.5
      firma_com <- NULL
    }

    monto <- round(h_op * 45000 + h_sb * 32000)
    partes[[length(partes) + 1]] <- list(
      id = pid, oc_id = oc_num, pozo_id = p$id,
      fecha = sprintf("2026-07-%02d", k * 2),
      horas_operativas = h_op, horas_standby = h_sb,
      firma_contratista = "Capataz Contratista", firma_comitente = firma_com,
      asistencia_validada = asist, monto_calculado_cents = monto
    )

    # Inject L22 orphan signed Partes on OC-9045 (idx == 5) and OC-9046 (idx == 6)
    if ((idx == 5 || idx == 6) && k >= 5) {
      next
    }
    oc_pd_ids <- c(oc_pd_ids, pid)
    oc_pd_sum <- oc_pd_sum + monto
  }

  cid1 <- sprintf("CERT-%s-01", 9040 + idx)
  cid2 <- sprintf("CERT-%s-02", 9040 + idx)

  # Split into 2 clean certs unless idx == 7 (partial cert + saldo != 0) or idx == 4 (over cap)
  half_rem <- oc_rem_ids[1:3]
  rest_rem <- oc_rem_ids[4:5]
  half_pd <- oc_pd_ids[1:3]
  rest_pd <- oc_pd_ids[4:length(oc_pd_ids)]

  sum_r1 <- sum(vapply(remitos[(length(remitos)-4):(length(remitos)-2)], function(x) round(x$cantidad * x$tarifa_unitaria_cents), numeric(1)))
  sum_r2 <- oc_rem_sum - sum_r1
  sum_p1 <- length(half_pd) * 450000
  sum_p2 <- oc_pd_sum - sum_p1

  cert1_amt <- sum_r1 + sum_p1
  cert2_amt <- sum_r2 + sum_p2

  certificaciones[[length(certificaciones) + 1]] <- list(
    id = cid1, oc_id = oc_num, periodo = "2026-07-Q1",
    monto_declarado_cents = cert1_amt,
    estado = if (idx == 7) "OBSERVADA" else "APROBADA",
    es_parcial = (idx == 7), # Anomaly 5: Partial certification
    respaldo_ids = as_array(c(half_rem, half_pd))
  )

  certificaciones[[length(certificaciones) + 1]] <- list(
    id = cid2, oc_id = oc_num, periodo = "2026-07-Q2",
    monto_declarado_cents = cert2_amt,
    estado = if (idx %in% c(3, 4)) "OBSERVADA" else "APROBADA",
    es_parcial = FALSE,
    respaldo_ids = as_array(c(rest_rem, rest_pd))
  )

  fac_seq <- fac_seq + 1
  tax1 <- round(cert1_amt * 0.21)
  total1 <- cert1_amt + tax1
  if (idx == 7) total1 <- total1 + 150000 # Saldo != 0 mismatch (USD 1,500)

  facturas[[length(facturas) + 1]] <- list(
    id = sprintf("FAC-0002-%08d", fac_seq),
    numero = sprintf("0002-%08d", fac_seq),
    oc_id = oc_num, proveedor = prov, fecha = "2026-07-18",
    monto_neto_cents = cert1_amt, impuestos_cents = tax1, monto_total_cents = total1,
    moneda = "USD", cantidad_facturada_arena_tn = 240.0,
    certificacion_ids = as_array(c(cid1))
  )

  fac_seq <- fac_seq + 1
  tax2 <- round(cert2_amt * 0.21)
  facturas[[length(facturas) + 1]] <- list(
    id = sprintf("FAC-0002-%08d", fac_seq),
    numero = sprintf("0002-%08d", fac_seq),
    oc_id = oc_num, proveedor = prov, fecha = "2026-07-31",
    monto_neto_cents = cert2_amt, impuestos_cents = tax2, monto_total_cents = cert2_amt + tax2,
    moneda = "USD", cantidad_facturada_arena_tn = 160.0,
    certificacion_ids = as_array(c(cid2))
  )
}

total_docs <- length(ocs) + length(partes) + length(remitos) + length(certificaciones) + length(facturas)

seed <- list(
  metadata = list(
    generated_at = format(Sys.time(), "%Y-%m-%dT%H:%M:%SZ", tz = "UTC"),
    source_csv = "datos.energia.gob.ar / datos_de_fractura_de_pozos_adjunto_iv (2026-12-04)",
    total_wells = length(pozos),
    total_documents = total_docs,
    currency_default = "USD",
    bna_fx_rate_ars = 1050.0
  ),
  pozos = pozos,
  ocs = ocs,
  partes = partes,
  remitos = remitos,
  certificaciones = certificaciones,
  facturas = facturas
)

out_path <- "data-prep/seed_data.json"
writeLines(to_json(seed), out_path, useBytes = TRUE)

cat("Generated", out_path, "\n")
cat("Wells:", length(pozos), "| OCs:", length(ocs), "| Partes:", length(partes),
    "| Remitos:", length(remitos), "| Certificaciones:", length(certificaciones),
    "| Facturas:", length(facturas), "| TOTAL docs:", total_docs, "\n")

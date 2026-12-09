lines <- readLines("data-prep/raw/fractura_adjunto_iv.csv", encoding = "UTF-8", warn = FALSE)
lines[1] <- sub("^\ufeff", "", lines[1])
df <- read.csv(text = paste(lines, collapse = "\n"), stringsAsFactors = FALSE)

cat("Total rows:", nrow(df), "\n")
cat("Total cols:", ncol(df), "\n")
cat("Cuencas:\n")
print(sort(table(df$cuenca), decreasing = TRUE))

vm <- df[tolower(df$formacion_productiva) == "vaca muerta" & df$cuenca == "NEUQUINA", ]
cat("\nVaca Muerta (Neuquina) rows:", nrow(vm), "\n")
cat("Anios recientes (2023-2026):\n")
print(table(vm$anio[vm$anio >= 2023]))

recent <- vm[vm$anio >= 2025, ]
cat("\nTop 10 empresas informantes (2025-2026):\n")
print(head(sort(table(recent$empresa_informante), decreasing = TRUE), 10))

cat("\nTop 15 yacimientos (2025-2026):\n")
print(head(sort(table(recent$yacimiento), decreasing = TRUE), 15))

lacalera <- vm[grepl("CALERA", toupper(vm$yacimiento)) | grepl("CALERA", toupper(vm$areapermisoconcesion)), ]
cat("\nLa Calera rows:", nrow(lacalera), "\n")
if (nrow(lacalera) > 0) {
  print(tail(lacalera[, c("idpozo", "sigla", "yacimiento", "cantidad_fracturas", "arena_bombeada_nacional_tn", "arena_bombeada_importada_tn", "agua_inyectada_m3", "fecha_inicio_fractura", "fecha_fin_fractura", "empresa_informante")], 5))
}

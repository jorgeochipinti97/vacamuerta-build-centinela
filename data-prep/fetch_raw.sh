#!/usr/bin/env bash
set -u

OUT_DIR="data-prep/raw"
mkdir -p "$OUT_DIR"

fetch_item() {
  local name="$1"
  local url="$2"
  local out="$OUT_DIR/$name"
  local meta
  meta=$(curl -sS -L --max-time 30 -A "Mozilla/5.0" -o "$out" -w "code=%{http_code} type=%{content_type} size=%{size_download} final_url=%{url_effective}" "$url" || echo "curl_error")
  echo "$name | $meta"
}

fetch_item "ypf_autogestion.pdf" "https://proveedores.ypf.com/documents/Instructivos/Instructivo%20Portal%20Autogestion%202%201.pdf"
fetch_item "ypf_condiciones.pdf" "https://proveedores.ypf.com/documents/proveedores/ypf-condiciones-generales-de-compras-y-contrataciones.pdf"
fetch_item "pampa_proveedores.pdf" "https://pampa.com/wp-content/uploads/2024/01/Gestion-de-contratos-Manual-Proveedores.pdf"
fetch_item "ypf_contratistas.pdf" "https://proveedores.ypf.com/documents/proveedores/instructivo-contratistas.pdf"
fetch_item "energia_adjunto_iv_recurso" "https://datos.gob.ar/dataset/energia-datos-fractura-pozos-hidrocarburos-adjunto-iv/archivo/energia_2280ad92-6ed3-403e-a095-50139863ab0d"
fetch_item "unsj_la_calera.pdf" "https://huru.unsj.edu.ar/bitstream/handle/123456789/535/TF%20TORRES%20FRANCISCO.pdf?sequence=1&isAllowed=y"
fetch_item "ypf_standby_suplemento.pdf" "https://investors.ypf.com/documents/emisiones/locales/Clase-XIV-Suplemento-de-Precio-2020Dec01.pdf"

# Session — Centinela (Vaca Muerta Build, HSE, H07)

## 2026-12-09

**Qué cambió**
- Dashboard de administración nuevo (`base/static/admin.html` + `kit.css`): locaciones, conversaciones, permisos, turno, personas, catálogos, tema claro/oscuro, descargas CSV/JSONL/TOML.
- Centinela AI en el panel derecho: Claude si hay `base/anthropic.key`, si no OpenAI con `base/openai.key` (clave de Tienda Propia). Cinco herramientas de alta con confirmación.
- Deck (`deck-copiloto/index.html`): cards "Qué atacamos" y "Hacia 2030" rehechas, toasts de desafíos y dolores, tecla F para pantalla completa, cambio de alto animado.
- Comentarios quitados del código; respaldo en `respaldo-antes-de-quitar-comentarios.tgz`.
- README raíz reescrito.
- Registro de llamadas vaciado para la demo; las 15 anteriores en `base/registro.antes-demo.jsonl`.

**Cómo levantar**
- `cd base && ADMIN_PIN=<pin> ./target/release/copiloto-base` (tarda ~14 s). Dashboard 8091, consola 8090, handy 8443.
- Cada cambio en `base/static/*` necesita `cargo build --release` y reinicio.

**Próximo**
- Probar en vivo la cadena handy → conversación en el dashboard.
- Probar la tecla F en deck y dashboard.

**Pendientes / sin confirmar**
- "Hoy son 37 mil" y el "77 mil" derivado en la card Hacia 2030.
- Clave de Anthropic: no está en esta máquina; SSH a rumen-02 bloqueado desde la red del hackathon.
- ElevenLabs figura como opcional en el deck pero no está implementado.
- Puente de WhatsApp sin correr y sin número de supervisor.
- `base/README.md` tiene comandos viejos.

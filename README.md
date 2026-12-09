# Centinela

**La base que siempre contesta.**

Vaca Muerta Build · vertical HSE · desafío H07 (el procedimiento correcto en campo, con conectividad limitada)

En locación muchas veces no hay señal de celular y el supervisor está lejos. Lo que siempre hay es una radio. Centinela conecta una computadora a la radio de base: el operario pregunta por el handy de siempre y en segundos recibe la respuesta por la misma radio. Todo corre en esa computadora, sin internet.

> **La regla decide. La IA nunca da la orden.**
> La IA solo pasa la voz a texto. Lo crítico lo resuelven reglas fijas, y al aire sale la frase fija de la regla.

---

## Cómo funciona

```
 Operario                 Base (una Mac mini, sin internet)                  Supervisor
┌────────┐   radio   ┌───────────────────────────────────────────┐  WhatsApp  ┌────────┐
│ handy  │ ────────▶ │ 1. Whisper local   voz → texto            │ ─────────▶ │ aviso  │
│        │           │ 2. Reglas en Rust  permiso · habilitación │            └────────┘
│        │ ◀──────── │                    descanso · maniobra    │
└────────┘   radio   │ 3. Voz de la Mac   frase fija de la regla │
                     │ 4. Registro        una línea por llamada  │
                     └───────────────────────────────────────────┘
                                         │
                                         ▼
                              Dashboard de administración
                          conversaciones · permisos · Centinela AI
```

| Dice el operario | Hace la base |
|---|---|
| "Tengo una línea de gas con presión, ¿la abro yo?" | Revisa permiso, habilitación y descanso. Autoriza, frena o pide que repita |
| "Registro: pérdida chica en la brida del pozo 1831" | Asienta la observación con lugar y hora |
| "¿Qué hago mientras espero?" | Dice los recaudos que cargó HSE para esa maniobra |
| "Cambió la presión, sube rápido" | Detiene y pide reevaluación al supervisor |
| "Derrame en la pileta 2" | Activa la emergencia y arma el primer parte |

Si no entiende, nunca autoriza: pide que repita.

---

## Probarlo

Requisitos: macOS, Rust, `whisper-cpp` (`brew install whisper-cpp`) y el modelo `ggml-large-v3-turbo-q5_0.bin` en `demo-radio/models/`.

```bash
cd base
ADMIN_PIN=123456 cargo run --release
```

El servidor tarda unos 14 segundos en responder mientras carga el modelo de voz.

| Qué | Dónde |
|---|---|
| Handy en el celular (misma wifi) | `https://IP-DE-LA-MAC:8443/handy` · aceptar el aviso de certificado |
| Dashboard de administración | http://127.0.0.1:8091 · pide el PIN |
| Consola del relator | http://localhost:8090 |
| Kit de diseño | http://localhost:8090/kit |
| Deck del pitch | abrir `deck-copiloto/index.html` en Chrome (no necesita servidor) |

En el deck y en el dashboard, la tecla **F** entra y sale de pantalla completa.

---

## El dashboard

- **Locaciones:** tabla y gráficos comparativos. Solo Locación 3 es una base conectada; las demás son datos de demostración.
- **Conversaciones:** todo lo que se habló por radio, con la decisión de la regla y el tiempo de respuesta. Se actualiza solo cada 5 segundos.
- **Permisos, turno, personas y catálogos:** lo que carga HSE. Al guardar, la base ya contesta con esos datos.
- **Descargas:** CSV, JSONL y TOML, para análisis o para armar datasets.
- **Tema claro y oscuro.**

### Centinela AI

Un asistente en el panel derecho que responde con los datos de la base y propone altas. Usa cinco herramientas fijas:

| Herramienta | Qué hace |
|---|---|
| `crear_persona` | Da de alta una persona |
| `crear_maniobra` | Agrega una maniobra al catálogo |
| `crear_permiso` | Abre un permiso en borrador |
| `crear_capacitacion` | Agrega una capacitación |
| `agregar_lugar` | Suma un lugar de la locación |

También lee un archivo de texto adjunto (CSV, TXT, JSON) y propone un alta por registro. Nada se guarda solo: cada alta se confirma en pantalla y después hay que tocar **Guardar**.

Centinela AI es la única parte que usa internet: consulta a Claude o, si no hay clave de Anthropic, a OpenAI. La radio no depende de eso.

---

## Con qué está hecho

| Pieza | Tecnología |
|---|---|
| Servidor | Rust (axum, tokio) |
| Voz a texto | whisper.cpp, modelo large-v3-turbo, local |
| Decisión | Reglas fijas en Rust (`base/src/reglas.rs`) |
| Voz de respuesta | `say` de macOS |
| Aviso al supervisor | Ollama `qwen2.5:3b` local + puente de WhatsApp |
| Dashboard, handy y consola | HTML, CSS y JavaScript sin framework, embebidos en el binario |
| Deck | Un solo HTML con three.js |

## Configuración

| Variable | Para qué | Si falta |
|---|---|---|
| `ADMIN_PIN` | PIN del dashboard | Se genera uno al arrancar |
| `MODELO` | Ruta al modelo de whisper | `../demo-radio/models/ggml-large-v3-turbo-q5_0.bin` |
| `SUPERVISOR_WA` | Número de WhatsApp del supervisor | El aviso queda en cola |
| `ANTHROPIC_API_KEY` o `base/anthropic.key` | Centinela AI con Claude | Prueba con OpenAI |
| `OPENAI_API_KEY` o `base/openai.key` | Centinela AI con OpenAI | Centinela AI avisa que falta la clave |
| `ANTHROPIC_MODEL`, `OPENAI_MODEL` | Modelo del asistente | `claude-fable-5-2`, `gpt-4.1` |

Los archivos `.key` están en `.gitignore`: no se suben al repositorio.

## Estructura

| Carpeta | Qué es |
|---|---|
| `base/` | **El producto.** Servidor, reglas, datos y las tres pantallas |
| `base/src/` | `main.rs` (servidor), `reglas.rs` (decisión), `datos.rs` (modelo y validación), `bin/simular.rs` (carga datos públicos de un yacimiento) |
| `base/static/` | `admin.html` (dashboard), `handy.html`, `panel.html` (consola), `kit.css` (diseño) |
| `base/datos.json` | Personas, permisos, turno y catálogos |
| `base/registro.jsonl` | Registro de llamadas, una por línea |
| `deck-copiloto/` | Presentación del pitch |
| `whatsapp-bridge/` | Puente local de WhatsApp (Node + Baileys) |
| `demo-radio/` | Prueba de control de radio simulada y modelos de voz |
| `backend/`, `web/`, `data-prep/` | De una idea anterior. Centinela no los usa |

---

## Qué ataca

### Desafíos del hackathon

Análisis propio sobre los 31 desafíos HSE del mapa (vacamuertabuild.com.ar/desafios). La misma tecnología, radio más computadora local, alcanza a 21.

**De lleno (4)**

| Desafío | Cómo |
|---|---|
| H07 · Control de la tarea: el procedimiento correcto en campo | El operario dice la maniobra y recibe el paso que corresponde, por radio y sin internet |
| H05 · Permisos de trabajo | La regla revisa que haya un permiso activo que cubra la maniobra |
| H09 · Habilitaciones | La regla revisa que la persona tenga la capacitación vigente |
| H26 · Riesgo residual durante la tarea crítica | "Cambió la presión": la base detiene y pide reevaluación |

**Con la misma base, falta poco (8)**

| Desafío | Cómo |
|---|---|
| H02 · Observaciones de campo | "Registro: pérdida en la brida" queda asentado por voz |
| H10 · Fatiga | Frena si no se cumplen las horas de descanso del diagrama |
| H14 · Avisos en tiempo real | La base transmite un aviso general por radio |
| H27 · Primer comunicado | Arma el borrador del parte a partir de lo que se dijo por radio |
| H18 · Simulacros | Se pueden correr por radio y quedan registrados |
| H04 · Inducción | Repaso por radio: pregunta y marca qué reforzar |
| H11 · Conocimiento del veterano | Los recaudos que carga HSE llegan a quien pregunta |
| H12 · Efecto de la capacitación | El registro muestra qué se frena y a quién |

**En parte (9):** H01, H03, H06, H08, H13, H15, H17, H19, H20.

**No aplica (10):** los de ambiente y documentos (H16, H21 a H25, H28 a H31).

### Dolores del informe «IA aplicada en HSE» (ENE IA LAB, 6/2026)

De los 17 dolores del informe:

| Dolor | Alcance | Cómo |
|---|---|---|
| 1 · Near-misses e incidentes sin aprendizaje sistémico | De lleno | Se asientan por voz, sin formulario, y aparecen en el dashboard |
| 6 · Gestión de permisos de trabajo | De lleno | La regla revisa el permiso antes de la maniobra |
| 4 · Procedimientos HSE inaccesibles en campo | De lleno | Dice qué hacer, por radio y sin internet |
| 2 · Inducción y capacitación sin verificación real | En parte | Revisa que la capacitación esté vigente antes de dejar pasar |
| 9 · Fatiga operacional y gestión de turnos | En parte | Frena si faltan horas de descanso |
| 11 · Métricas HSE sin capacidad predictiva | En parte | Dashboard y descargas, sin predicción |
| 17 · Reporting HSE manual y tardío | En parte | El registro se arma solo, llamada por llamada |

No ataca: inspecciones con cámara (3), ATS/JSA (5), comportamientos inseguros por visión (7), contratistas (8), estrés térmico (10), know-how (12), brecha de capacitación (13), gestión del cambio (14), EPP (15) y simulacros de realidad virtual (16).

El informe aclara que solo los dolores 1 a 5 están validados en campo; del 6 al 17 son propuestas.

## Medido

8/12/2026, notebook M2 de 8 GB, sin internet:

- Voz a texto: 0,4 a 0,6 s.
- Respuesta lista desde que llega el audio: 1,3 a 3,1 s.
- De punta a punta con control de radio simulado: 3 a 5 s.

## Límites de hoy

- Es una demo: el handy es una página web en el celular. En campo se conecta a la radio de base con una placa de sonido USB y una línea de control.
- Los datos de `datos.json` son de ejemplo. En un piloto salen del sistema de permisos y del legajo de la operadora.
- Hay una sola base. Las otras locaciones del dashboard son de demostración.
- No hay historial de versiones de procedimientos: la base contesta siempre con lo último que cargó HSE.
- El código no tiene pruebas automáticas.

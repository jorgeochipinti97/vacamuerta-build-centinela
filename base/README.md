# Centinela · servidor de la base (Rust)

Una PC en la base escucha la radio, entiende, decide con reglas fijas y contesta por voz. Todo local, sin internet.

## Correr

```bash
ollama serve &            # IA local (qwen2.5:3b) para el aviso al supervisor
cd base && cargo run --release
```

- Panel de la base (proyector): http://localhost:8090
- Handy en el celular (misma red wifi o hotspot de la laptop): https://IP:8443/handy. Aceptar el aviso de certificado; hace falta https para usar el micrófono.
- Handy en la laptop (plan B): http://localhost:8090/handy. Barra espaciadora para hablar.
- WhatsApp real: `cd whatsapp-bridge && npm start` y `SUPERVISOR_WA=549299XXXXXXX cargo run --release`. Sin número, el aviso queda "en cola".

## Qué entiende por radio

| Dice el operario | Hace la base | Desafío |
|---|---|---|
| "¿Puedo despresurizar la línea 3?" | Chequea permiso, habilitación y diagrama → AUTORIZAR / FRENAR / REPETIR | H07 · H05 · H09 · H10 |
| "Registro: pérdida en la brida del pozo 12" | Crea la observación con lugar y hora | H02 |
| "Cambió la presión, sube rápido" | Detiene y pide reevaluación al supervisor | H26 |
| "Derrame en la pileta 2" | Arma el borrador del primer parte y marca lo que falta | H27 |
| Botón "Transmitir" del panel | La base transmite el aviso por radio | H14 |
| Botón "Repaso" del panel | Pregunta por radio y marca qué reforzar | H04 · H12 |

La IA nunca da la orden al aire: la respuesta es la frase fija de la regla. La IA local solo redacta el aviso al supervisor.

## Datos

`datos.json`: personas, permisos, habilitaciones, maniobras y repaso. Son datos de ejemplo; en el piloto salen del sistema de permisos y del legajo de la operadora.

## Medido (8/12/2026, Mac M2 8 GB, sin internet)

- Voz a texto: 0,4–0,6 s.
- De que termina de hablar a la respuesta lista: 1,3–3,1 s.

## En campo

La radio de base se conecta a la PC con una placa de sonido USB (audio) y una línea de control para el botón de hablar. La demo con `../demo-radio/` simula esa línea de control por puerto serie.

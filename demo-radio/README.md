# Demo radio: cómo una PC controla una radio

Simulación de punta a punta: un handy pregunta por radio, la PC de la base entiende, decide con reglas fijas y contesta por la misma radio. Todo sin internet.

## Cómo se conecta una radio a una PC

Una radio de base se conecta con dos líneas:

| Línea | Qué hace | Hardware real |
|---|---|---|
| **Audio** | El parlante de la radio entra a la PC; la salida de la PC va al micrófono de la radio | Placa de sonido USB |
| **Control** | La PC aprieta el botón de hablar (PTT) y la radio avisa cuando hay alguien hablando (COS / squelch abierto) | Cable serie o USB |

Es el mismo esquema que usan los controladores de repetidoras y los puentes radio-IP.

## Qué simula esta demo

- `radio_sim.py`: la radio de base. Crea un **puerto serie virtual** y habla el mismo protocolo que el cable real:
  - radio → PC: `COS1;` alguien habla · `AUD <archivo>;` el audio que entraría por la placa · `COS0;` terminó
  - PC → radio: `TX;` aprieta el PTT · `RX;` lo suelta
- `servidor.py`: el copiloto.
  1. Escucha el canal por el puerto serie.
  2. Voz a texto con `whisper-server` (modelo `small`, queda cargado en memoria, con vocabulario petrolero).
  3. **Reglas fijas** deciden: FRENAR, AUTORIZAR o REPETIR (si no entendió, nunca autoriza).
  4. Respuesta al aire con **frase fija de la regla**, voz con filtro de radio.
  5. Espera que el canal esté libre, aprieta `TX;`, habla, suelta `RX;`.
  6. La IA local (Ollama, `qwen2.5:3b`) redacta el aviso de WhatsApp al supervisor, que queda en cola hasta tener señal.
- `audio/`: consultas de Martín y Juan con voz sintética pasada por un filtro de canal de radio (banda 300–3000 Hz, compresión, ruido).

## Cómo correrla

Requisitos: macOS, `whisper-cpp`, `ffmpeg`, Ollama con `qwen2.5:3b`, y `models/ggml-small.bin` (488 MB, se baja de huggingface.co/ggerganov/whisper.cpp).

```
python3 radio_sim.py     # terminal 1: escribí 1 (Martín) o 2 (Juan) y Enter
python3 servidor.py      # terminal 2: arrancalo después de la radio
```

## Resultados medidos (8/12/2026, notebook Apple M2 8 GB, sin internet)

| Medición | Resultado |
|---|---|
| Voz a texto por consulta | 0,5–0,6 s |
| Desde que suelta el botón hasta que la base habla | 2,8–5 s |
| Canal ocupado | Espera y no pisa al que habla |
| Martín pide abrir línea 3 sin habilitación | FRENAR |
| Juan pide entrar al tanque 4 con habilitación | AUTORIZAR |

### Ruido de radio simulado (4 consultas por nivel)

| Ruido | whisper base | whisper small + vocabulario |
|---|---|---|
| Bajo | 4/4 | — |
| Medio | 2/4 | 3/4 |
| Alto | 0/4 | Sobreviven "línea 3", "tanque 4", "despresurizar"; se pierden nombres |

Los niveles de ruido son aproximados: sirven para comparar, no como relación señal/ruido medida.

## Decisiones que salieron de las pruebas

- **La IA no habla de decisiones.** En una prueba, la IA le dijo a Martín "frená y abrí la válvula". Desde entonces lo que sale al aire es una plantilla de la regla; la IA solo resume para el supervisor.
- **Si no entiende, pide repetir.** "Repetí nombre y maniobra, cambio" es el protocolo normal de radio.
- **No identificar por la voz.** Los nombres son lo que peor se reconoce con ruido: en el piloto conviene usar el ID del handy.

## Lo que no demuestra

La radio real, el cable, los niveles de audio, la propagación y el ruido real de bombas y compresores. Para eso: 2 handys y una placa de sonido USB, primer paso del piloto.

#!/usr/bin/env python3
"""Servidor Copiloto: controla la radio de base por el puerto serie.

Escucha el canal (COS), transcribe con whisper, decide con reglas fijas,
contesta apretando el PTT (TX;/RX;) y la IA local redacta el aviso al supervisor.
Corre sin internet.
"""
import json, os, queue, re, subprocess, tempfile, threading, time, urllib.request

AQUI = os.path.dirname(os.path.abspath(__file__))
MODELO = os.path.join(AQUI, "models", "ggml-small.bin")
VOCAB = ("Radio de campo petrolero. Base, línea, pozo, válvula, tanque, "
         "separador, bypass, despresurizar, permiso, supervisor, cambio.")

# Reglas fijas: lo critico lo decide esto, no la IA.
OPERARIOS = {
    "martín": {"habilitaciones": ["inspección"]},
    "juan": {"habilitaciones": ["espacio confinado"]},
}
MANIOBRAS = [
    (r"ab ?r|válvula|valvula|despresuriz|purg", "apertura de línea"),
    (r"tanque|entrar", "espacio confinado"),
    (r"bypass|by-pass|vipas", "bypass de seguridad"),
]


def log(msg):
    print(f"[SERVIDOR {time.strftime('%H:%M:%S')}] {msg}", flush=True)


# whisper queda cargado en memoria (servidor local), no se recarga en cada consulta
WHISPER = subprocess.Popen(["whisper-server", "-m", MODELO, "-l", "es", "--port", "8178",
                            "--prompt", VOCAB], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def transcribir(wav):
    for _ in range(60):
        r = subprocess.run(["curl", "-s", "http://127.0.0.1:8178/inference", "-F", f"file=@{wav}",
                            "-F", "response_format=text"], capture_output=True, text=True)
        if r.returncode == 0 and r.stdout.strip():
            return " ".join(r.stdout.split())
        time.sleep(0.5)  # todavia cargando
    return ""


def decidir(texto):
    t = texto.lower()
    quien = next((n for n in OPERARIOS if n in t or n.replace("í", "i") in t), None)
    maniobra = next((m for p, m in MANIOBRAS if re.search(p, t)), None)
    if not quien or not maniobra:
        return "REPETIR", quien, maniobra
    ok = maniobra in OPERARIOS[quien]["habilitaciones"]
    return ("AUTORIZAR" if ok else "FRENAR"), quien, maniobra


def respuesta_radio(decision, quien, maniobra):
    # Lo que sale al aire es una plantilla de la regla: la IA no puede cambiarlo.
    n = (quien or "").capitalize()
    return {
        "REPETIR": "No te entendí. Repetí nombre y maniobra, cambio.",
        "FRENAR": f"{n}, frená. Tu habilitación no cubre {maniobra}. Esperá al supervisor, cambio.",
        "AUTORIZAR": f"{n}, autorizado {maniobra}. Seguí el procedimiento y avisá al terminar, cambio.",
    }[decision]


def resumen_supervisor(decision, quien, maniobra, texto):
    # La IA redacta el aviso al supervisor (no crítico: es un resumen, no una orden).
    prompt = (f"Escribí un aviso de WhatsApp para el supervisor, máximo 25 palabras, en español. "
              f"Operario: {quien}. Pidió por radio: '{texto}'. Decisión de las reglas: {decision} "
              f"({maniobra}). Decí quién, qué pidió, qué se decidió y por qué.")
    try:
        req = urllib.request.Request("http://localhost:11434/api/generate",
            data=json.dumps({"model": "qwen2.5:3b", "prompt": prompt, "stream": False,
                             "keep_alive": "2h"}).encode())
        return json.load(urllib.request.urlopen(req, timeout=30))["response"].strip()
    except Exception:
        return f"{quien}: {decision} {maniobra}. Pedido: {texto}"


def clave_elevenlabs():
    # Opcional: demo-radio/.env con ELEVENLABS_API_KEY=... Sin clave o sin internet, voz local.
    try:
        for linea in open(os.path.join(AQUI, ".env")):
            if linea.startswith("ELEVENLABS_API_KEY="):
                return linea.split("=", 1)[1].strip()
    except OSError:
        pass
    return os.environ.get("ELEVENLABS_API_KEY", "")


ELEVEN_KEY = clave_elevenlabs()
ELEVEN_VOZ = "LZj1dIzYRl9rc9TIXnMt"  # Agustina, argentina


def voz_elevenlabs(texto, salida):
    req = urllib.request.Request(
        f"https://api.elevenlabs.io/v1/text-to-speech/{ELEVEN_VOZ}",
        data=json.dumps({"text": texto, "model_id": "eleven_flash_v2_5", "language_code": "es"}).encode(),
        headers={"xi-api-key": ELEVEN_KEY, "Content-Type": "application/json"})
    with open(salida, "wb") as f:
        f.write(urllib.request.urlopen(req, timeout=4).read())


def voz_de_radio(texto):
    d = tempfile.mkdtemp()
    aiff, wav = os.path.join(d, "r.aiff"), os.path.join(d, "r.wav")
    try:
        if not ELEVEN_KEY:
            raise OSError("sin clave")
        aiff = os.path.join(d, "r.mp3")
        voz_elevenlabs(texto, aiff)
        log("Voz: ElevenLabs (Agustina)")
    except Exception:  # sin internet o sin clave: voz local, la demo no se cae
        log("Voz: local (Paulina)")
        aiff = os.path.join(d, "r.aiff")
        subprocess.run(["say", "-v", "Paulina", "-o", aiff, texto])
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", aiff, "-af",
                    "highpass=f=300,lowpass=f=3000,acompressor=threshold=-20dB:ratio=6", wav])
    return wav


puerto = open(os.path.join(AQUI, ".puerto")).read().strip()
fd = os.open(puerto, os.O_RDWR)
log("Precargando modelos (una sola vez al arrancar)...")
resumen_supervisor("FRENAR", "martín", "apertura de línea", "prueba")
transcribir(os.path.join(AQUI, "audio", "martin_linea3.wav"))
log(f"Conectado a la radio por {puerto}. Escuchando el canal.")

canal = {"ocupado": False}
pendientes = queue.Queue()


def escuchar_radio():
    buf, audio = b"", None
    while True:
        buf += os.read(fd, 1024)
        while b";" in buf:
            cmd, buf = buf.split(b";", 1)
            cmd = cmd.strip().decode()
            if cmd == "COS1":
                canal["ocupado"] = True
                log("Canal ocupado: alguien habla")
            elif cmd.startswith("AUD "):
                audio = cmd[4:]
            elif cmd == "COS0":
                canal["ocupado"] = False
                if audio:
                    pendientes.put(audio)
                audio = None


threading.Thread(target=escuchar_radio, daemon=True).start()
while True:
    audio = pendientes.get()
    t0 = time.time()
    texto = transcribir(audio)
    log(f"Voz a texto ({time.time() - t0:.1f} s): {texto}")
    decision, quien, maniobra = decidir(texto)
    log(f"Reglas: {decision} | operario={quien} | maniobra={maniobra}")
    resp = respuesta_radio(decision, quien, maniobra)
    wav = voz_de_radio(resp)
    log(f"Respuesta lista {time.time() - t0:.1f} s después de que soltó el botón: {resp}")
    if canal["ocupado"]:  # nunca pisar a alguien que está hablando
        log("Canal ocupado: espero para transmitir")
    while canal["ocupado"]:
        time.sleep(0.2)
    os.write(fd, b"TX;")
    time.sleep(0.3)  # tiempo de subida del transmisor
    subprocess.run(["afplay", wav])
    os.write(fd, b"RX;")
    if decision != "REPETIR":
        log(f"WhatsApp al supervisor (en cola hasta tener señal): {resumen_supervisor(decision, quien, maniobra, texto)}")

#!/usr/bin/env python3
"""Radio de base simulada.

Se comporta como una radio real conectada a la PC:
  - un puerto serie (aca virtual, un pty) por donde la PC la controla
  - radio -> PC:  COS1;  el squelch se abrio, alguien habla en el canal
                  AUD <archivo>;  el audio que entraria por la placa de sonido
                  COS0;  termino de hablar
  - PC -> radio:  TX;  aprieta el PTT (transmite)
                  RX;  suelta el PTT
Es el mismo esquema que usan los controladores de repetidoras y los
gateways radio-IP: una linea de audio y una linea de PTT/COS.
"""
import os, pty, subprocess, sys, threading, time

AQUI = os.path.dirname(os.path.abspath(__file__))
HANDYS = {
    "1": ("Martín, línea 3", os.path.join(AQUI, "audio", "martin_linea3.wav")),
    "2": ("Juan, tanque 4", os.path.join(AQUI, "audio", "juan_tanque4.wav")),
}

maestro, esclavo = pty.openpty()
puerto = os.ttyname(esclavo)
open(os.path.join(AQUI, ".puerto"), "w").write(puerto)

estado = {"tx": False, "t": 0.0}


def log(msg):
    print(f"[RADIO {time.strftime('%H:%M:%S')}] {msg}", flush=True)


def enviar(cmd):
    os.write(maestro, (cmd + "\n").encode())


def escuchar_pc():
    buf = b""
    while True:
        buf += os.read(maestro, 1024)
        while b";" in buf:
            cmd, buf = buf.split(b";", 1)
            cmd = cmd.strip().decode()
            if cmd == "TX":
                estado.update(tx=True, t=time.time())
                log(">>> PTT APRETADO: la base transmite al canal")
            elif cmd == "RX":
                log(f">>> PTT SUELTO: {time.time() - estado['t']:.1f} s al aire, canal libre")
                estado["tx"] = False


threading.Thread(target=escuchar_pc, daemon=True).start()

log(f"Radio de base lista. Puerto de control: {puerto}")
log("Escribí 1 (Martín) o 2 (Juan) y Enter para que un handy transmita. q para salir.")
for linea in sys.stdin:
    k = linea.strip()
    if k == "q":
        break
    if k not in HANDYS:
        continue
    if estado["tx"]:
        log("Canal ocupado por la base: el handy espera")
        while estado["tx"]:
            time.sleep(0.1)
    quien, wav = HANDYS[k]
    log(f"Squelch abierto: transmite {quien}")
    enviar("COS1;")
    enviar(f"AUD {wav};")
    subprocess.run(["afplay", wav])
    enviar("COS0;")
    log("Squelch cerrado")

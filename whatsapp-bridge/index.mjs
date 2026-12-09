import http from "node:http";
import makeWASocket, {
  DisconnectReason,
  downloadMediaMessage,
  fetchLatestBaileysVersion,
  useMultiFileAuthState,
} from "@whiskeysockets/baileys";
import pino from "pino";
import qrcode from "qrcode-terminal";

const PORT = Number(process.env.BAILEYS_PORT || 8081);
const BACKEND_URL = (process.env.BACKEND_URL || "http://127.0.0.1:8090").replace(/\/$/, "");
const ALLOWED_JID = process.env.WHATSAPP_ALLOWED_JID || "";
const LISTEN_DMS = process.env.WHATSAPP_LISTEN_DMS === "true";

let sock = null;
let connected = false;
let currentQr = null;
let myJid = null;
const sentByBot = new Set();
const avisados = new Set();

function normalizeJid(raw) {
  if (!raw) return myJid;
  const trimmed = raw.trim();
  if (!trimmed) return myJid;
  if (trimmed.includes("@")) return trimmed;
  const digits = trimmed.replace(/\D/g, "");
  return digits ? `${digits}@s.whatsapp.net` : myJid;
}

function ownBareJid() {
  if (!myJid) return "";
  return myJid.replace(/:.*@/, "@");
}

function shouldProcessMessage(msg) {
  if (!msg.message || msg.key.remoteJid === "status@broadcast") return false;
  if (msg.key.id && sentByBot.has(msg.key.id)) return false;

  const remote = msg.key.remoteJid || "";
  if (remote.endsWith("@g.us")) return false;

  if (ALLOWED_JID && remote === normalizeJid(ALLOWED_JID)) return true;
  if (!msg.key.fromMe && [remote, msg.key.remoteJidAlt, msg.key.senderPn].some((j) => j && avisados.has(j))) return true;

  const bareSelf = ownBareJid();
  if (bareSelf && remote === bareSelf) return true;

  if (!msg.key.fromMe && LISTEN_DMS) return true;

  return false;
}

function extractText(m) {
  return (
    m.conversation ||
    m.extendedTextMessage?.text ||
    m.imageMessage?.caption ||
    m.documentMessage?.caption ||
    ""
  );
}

async function forwardToBackend(msg) {
  const m = msg.message;
  const remote = msg.key.remoteJid;
  const caption = extractText(m);

  const mediaInfo = m.imageMessage
    ? {
        mime: m.imageMessage.mimetype || "image/jpeg",
        filename: "whatsapp_foto.jpg",
      }
    : m.audioMessage
      ? {
          mime: (m.audioMessage.mimetype || "audio/ogg").split(";")[0].trim(),
          filename: "whatsapp_audio.ogg",
        }
      : m.documentMessage
        ? {
            mime: m.documentMessage.mimetype || "application/pdf",
            filename: m.documentMessage.fileName || "whatsapp_doc.pdf",
          }
        : null;

  let replyText = "";

  if (mediaInfo) {
    const buffer = await downloadMediaMessage(msg, "buffer", {});
    const form = new FormData();
    form.append("file", new Blob([buffer], { type: mediaInfo.mime }), mediaInfo.filename);
    if (caption) form.append("caption", caption);

    const res = await fetch(`${BACKEND_URL}/api/ingest/file`, {
      method: "POST",
      body: form,
    });
    if (!res.ok) {
      const err = await res.text();
      replyText = `No pude procesar el adjunto (${mediaInfo.filename}): ${err}`;
    } else {
      const data = await res.json();
      replyText = data.results?.[0]?.friendly_reply || data.summary;
    }
  } else if (caption.trim()) {
    const t = caption.trim().toLowerCase();
    const decision = /^(ok|okey|okay|si|sí|dale|autoriz|aprob)/.test(t) ? "autoriza" : /^(no|neg)/.test(t) ? "niega" : null;
    if (decision) {
      const res = await fetch(`${BACKEND_URL}/api/supervisor`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ quien: "", decision }),
      });
      const data = await res.json();
      replyText = data.ok ? (decision === "autoriza" ? "Autorizado. Ya se le avisó por radio." : "Negado. Ya se le avisó por radio.") : `No se pudo: ${data.error}`;
    }
  }

  if (replyText && sock) {
    const sent = await sock.sendMessage(remote, { text: replyText });
    if (sent?.key?.id) sentByBot.add(sent.key.id);
  }
}

async function startWhatsApp() {
  const { state, saveCreds } = await useMultiFileAuthState("./auth_info");
  const { version } = await fetchLatestBaileysVersion();

  sock = makeWASocket({
    version,
    auth: state,
    logger: pino({ level: "silent" }),
    printQRInTerminal: false,
  });

  sock.ev.on("creds.update", saveCreds);

  sock.ev.on("connection.update", (update) => {
    const { connection, lastDisconnect, qr } = update;
    if (qr) {
      currentQr = qr;
      connected = false;
      console.log("\n[NexoCert Baileys] Escaneá este QR desde WhatsApp > Dispositivos vinculados:\n");
      qrcode.generate(qr, { small: true });
    }
    if (connection === "open") {
      connected = true;
      currentQr = null;
      myJid = sock.user?.id || null;
      console.log(`[NexoCert Baileys] Conectado a WhatsApp como ${myJid}`);
    }
    if (connection === "close") {
      connected = false;
      const code = lastDisconnect?.error?.output?.statusCode;
      const shouldReconnect = code !== DisconnectReason.loggedOut;
      console.log(`[NexoCert Baileys] Conexión cerrada (code=${code}). Reintento=${shouldReconnect}`);
      if (shouldReconnect) {
        setTimeout(startWhatsApp, 3000);
      }
    }
  });

  sock.ev.on("messages.upsert", async ({ messages, type }) => {
    if (type !== "notify") return;
    for (const msg of messages) {
      if (!shouldProcessMessage(msg)) continue;
      try {
        await forwardToBackend(msg);
      } catch (err) {
        console.error("[NexoCert Baileys] Error procesando mensaje:", err);
      }
    }
  });
}

const server = http.createServer(async (req, res) => {
  res.setHeader("Content-Type", "application/json");

  if (req.method === "GET" && req.url === "/status") {
    res.end(
      JSON.stringify({
        connected,
        jid: myJid,
        has_qr: Boolean(currentQr),
        qr: currentQr,
      })
    );
    return;
  }

  if (req.method === "POST" && req.url === "/send") {
    let body = "";
    for await (const chunk of req) body += chunk;
    try {
      const { to, message } = JSON.parse(body || "{}");
      if (!connected || !sock) {
        res.statusCode = 503;
        res.end(JSON.stringify({ ok: false, error: "Baileys no está conectado a WhatsApp todavía" }));
        return;
      }
      const target = normalizeJid(to);
      if (!target || !message) {
        res.statusCode = 400;
        res.end(JSON.stringify({ ok: false, error: "Falta destinatario o mensaje" }));
        return;
      }
      const sent = await sock.sendMessage(target, { text: message });
      if (sent?.key?.id) sentByBot.add(sent.key.id);
      avisados.add(target);
      res.end(
        JSON.stringify({
          ok: true,
          jid: target,
          message_id: sent?.key?.id || null,
        })
      );
    } catch (err) {
      res.statusCode = 500;
      res.end(JSON.stringify({ ok: false, error: String(err) }));
    }
    return;
  }

  res.statusCode = 404;
  res.end(JSON.stringify({ ok: false, error: "Not found" }));
});

server.listen(PORT, "127.0.0.1", () => {
  console.log(`[NexoCert Baileys] Bridge HTTP escuchando en http://127.0.0.1:${PORT}`);
  startWhatsApp().catch((err) => {
    console.error("[NexoCert Baileys] Error iniciando:", err);
  });
});

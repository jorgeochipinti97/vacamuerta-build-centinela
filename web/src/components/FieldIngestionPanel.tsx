"use client";

import { useRef, useState } from "react";
import {
  FileSpreadsheet,
  Image as ImageIcon,
  MessageSquare,
  Mic,
  Send,
  Square,
  Upload,
} from "lucide-react";
import type {
  FileIngestResponse,
  SystemCapabilities,
  WhatsAppResponse,
} from "@/lib/types";

interface ChatMsg {
  role: "user" | "bot";
  text: string;
  meta?: string;
}

const SAMPLE_CSV = `tipo_doc,id,oc_id,pozo,fecha,horas_operativas,horas_standby,cantidad,unidad,tarifa_unitaria_usd,monto_usd,firma_contratista,firma_comitente
parte_diario,PD-409,OC-9041,LCav-12,2026-06-23,10,0,,,,4500,J. Morales,Ing. R. Gómez
remito,REM-995,OC-9041,LCav-12,2026-06-23,,,75,tn,165,,,`;

export function FieldIngestionPanel({
  apiBase,
  capabilities,
  onGraphChanged,
}: {
  apiBase: string;
  capabilities: SystemCapabilities | null;
  onGraphChanged: (ocId?: string | null) => void;
}) {
  const [messages, setMessages] = useState<ChatMsg[]>([
    {
      role: "bot",
      text: "Canal operativo listo. Podés subir una foto de remito/parte, grabar un audio real de campo, cargar un PDF/CSV o escribir desde tu WhatsApp vinculado por Baileys.",
    },
  ]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [recording, setRecording] = useState(false);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const recorderRef = useRef<MediaRecorder | null>(null);
  const chunksRef = useRef<Blob[]>([]);

  async function sendText(text: string) {
    const trimmed = text.trim();
    if (!trimmed || busy) return;
    setBusy(true);
    setMessages((prev) => [...prev, { role: "user", text: trimmed }]);
    setInput("");

    try {
      const res = await fetch(`${apiBase}/webhook/whatsapp`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ from: "web:operador", message: trimmed }),
      });
      const data: WhatsAppResponse = await res.json();
      setMessages((prev) => [
        ...prev,
        {
          role: "bot",
          text: data.reply,
          meta: `intent=${data.intent}${data.oc_id ? ` · ${data.oc_id}` : ""}`,
        },
      ]);
      if (data.updated || data.oc_id) onGraphChanged(data.oc_id);
    } catch {
      setMessages((prev) => [
        ...prev,
        { role: "bot", text: `Sin conexión con el backend en ${apiBase}` },
      ]);
    } finally {
      setBusy(false);
    }
  }

  async function uploadFile(file: File | Blob, filename: string, label: string) {
    setBusy(true);
    setMessages((prev) => [...prev, { role: "user", text: label }]);

    const form = new FormData();
    form.append("file", file, filename);
    if (input.trim()) form.append("caption", input.trim());

    try {
      const res = await fetch(`${apiBase}/api/ingest/file`, {
        method: "POST",
        body: form,
      });
      if (!res.ok) {
        const errText = await res.text();
        setMessages((prev) => [
          ...prev,
          { role: "bot", text: `Error procesando ${filename}: ${errText}` },
        ]);
        return;
      }
      const data: FileIngestResponse = await res.json();
      const firstReply = data.results[0]?.friendly_reply ?? data.summary;
      setMessages((prev) => [
        ...prev,
        {
          role: "bot",
          text: `${data.summary}\n${firstReply}`,
          meta: `${data.provider_used} · ${data.documents_ingested} doc(s)`,
        },
      ]);
      onGraphChanged(data.results[0]?.oc_id);
    } catch {
      setMessages((prev) => [
        ...prev,
        { role: "bot", text: `Error de red subiendo ${filename}` },
      ]);
    } finally {
      setBusy(false);
    }
  }

  async function toggleRecording() {
    if (recording) {
      recorderRef.current?.stop();
      setRecording(false);
      return;
    }

    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const mime = MediaRecorder.isTypeSupported("audio/webm")
        ? "audio/webm"
        : "audio/mp4";
      const rec = new MediaRecorder(stream, { mimeType: mime });
      chunksRef.current = [];

      rec.ondataavailable = (ev) => {
        if (ev.data.size > 0) chunksRef.current.push(ev.data);
      };
      rec.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop());
        const blob = new Blob(chunksRef.current, { type: mime });
        const ext = mime.includes("webm") ? "webm" : "m4a";
        await uploadFile(
          blob,
          `nota_campo.${ext}`,
          `Audio de voz grabado (${(blob.size / 1024).toFixed(1)} KB)`
        );
      };
      recorderRef.current = rec;
      rec.start();
      setRecording(true);
    } catch {
      setMessages((prev) => [
        ...prev,
        {
          role: "bot",
          text: "No se pudo acceder al micrófono del navegador (revisá permisos).",
        },
      ]);
    }
  }

  function downloadSampleCsv() {
    const blob = new Blob([SAMPLE_CSV], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "lote_semana_ejemplo.csv";
    a.click();
    URL.revokeObjectURL(url);
  }

  return (
    <div className="flex flex-col h-full rounded-xl border border-emerald-500/30 bg-slate-950/90 overflow-hidden">
      <div className="px-3.5 py-2.5 bg-emerald-950/70 border-b border-emerald-500/20 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <MessageSquare className="h-4 w-4 text-emerald-400" />
          <div>
            <div className="text-xs font-bold text-emerald-200">
              Ingesta Real: Foto, Audio, PDF, CSV & WhatsApp
            </div>
            <div className="text-[10px] text-emerald-300/80 flex flex-wrap gap-2 mt-0.5">
              <span>
                Gemini Multimodal:{" "}
                <strong
                  className={
                    capabilities?.gemini_configured
                      ? "text-emerald-300"
                      : "text-amber-300"
                  }
                >
                  {capabilities?.gemini_configured ? "ON" : "Sin API key"}
                </strong>
              </span>
              <span>
                WhatsApp (Baileys):{" "}
                <strong
                  className={
                    capabilities?.baileys_connected
                      ? "text-emerald-300"
                      : "text-amber-300"
                  }
                >
                  {capabilities?.baileys_connected ? "Conectado" : "Desconectado"}
                </strong>
              </span>
            </div>
          </div>
        </div>
      </div>

      {/* Real Multimodal Actions */}
      <div className="p-2.5 border-b border-slate-800 bg-slate-900/60 flex flex-wrap items-center gap-1.5">
        <input
          ref={fileInputRef}
          type="file"
          accept="image/*,audio/*,.pdf,.csv"
          className="hidden"
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) {
              uploadFile(f, f.name, `Archivo subido: ${f.name}`);
            }
            e.target.value = "";
          }}
        />

        <button
          type="button"
          disabled={busy}
          onClick={() => fileInputRef.current?.click()}
          className="inline-flex items-center gap-1.5 text-[11px] font-medium px-2.5 py-1.5 rounded-lg bg-sky-600/25 hover:bg-sky-600/40 border border-sky-500/40 text-sky-200 transition"
        >
          <Upload className="h-3.5 w-3.5" />
          Subir Foto / PDF / CSV
        </button>

        <button
          type="button"
          disabled={busy}
          onClick={toggleRecording}
          className={`inline-flex items-center gap-1.5 text-[11px] font-medium px-2.5 py-1.5 rounded-lg border transition ${
            recording
              ? "bg-rose-600 border-rose-400 text-white animate-pulse"
              : "bg-emerald-600/25 hover:bg-emerald-600/40 border-emerald-500/40 text-emerald-200"
          }`}
        >
          {recording ? (
            <>
              <Square className="h-3.5 w-3.5" />
              Detener y enviar
            </>
          ) : (
            <>
              <Mic className="h-3.5 w-3.5" />
              Grabar audio
            </>
          )}
        </button>

        <button
          type="button"
          onClick={downloadSampleCsv}
          className="inline-flex items-center gap-1 text-[11px] px-2 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-slate-300 transition"
          title="Descargar CSV de prueba para subir"
        >
          <FileSpreadsheet className="h-3.5 w-3.5 text-emerald-400" />
          CSV ejemplo
        </button>

        <button
          type="button"
          disabled={busy}
          onClick={() =>
            sendText("¿Cómo venimos con la factura 0004-00018291 de Transportes del Sur?")
          }
          className="inline-flex items-center gap-1 text-[11px] px-2 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-slate-300 transition"
        >
          <ImageIcon className="h-3 w-3 text-amber-400" />
          Consultar 18291
        </button>
      </div>

      {/* Conversation & Processing Log */}
      <div className="flex-1 overflow-y-auto p-3 space-y-2.5 min-h-[210px]">
        {messages.map((m, idx) => (
          <div
            key={idx}
            className={`flex ${m.role === "user" ? "justify-end" : "justify-start"}`}
          >
            <div
              className={`max-w-[92%] rounded-xl px-3 py-2 text-xs leading-relaxed whitespace-pre-wrap ${
                m.role === "user"
                  ? "bg-emerald-700/80 text-white rounded-br-sm"
                  : "bg-slate-800/95 text-slate-100 border border-slate-700 rounded-bl-sm"
              }`}
            >
              <div>{m.text}</div>
              {m.meta && (
                <div className="mt-1 text-[10px] font-mono text-emerald-300/80">
                  {m.meta}
                </div>
              )}
            </div>
          </div>
        ))}
      </div>

      {/* Text / Caption Input */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          sendText(input);
        }}
        className="p-2.5 border-t border-slate-800 bg-slate-900/70 flex gap-2"
      >
        <input
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder="Mensaje de campo o consulta de factura/OC..."
          className="flex-1 rounded-lg bg-slate-950 border border-slate-700 px-3 py-1.5 text-xs text-white placeholder:text-slate-500 focus:outline-none focus:border-emerald-500"
        />
        <button
          type="submit"
          disabled={busy || !input.trim()}
          className="px-3 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 disabled:opacity-40 text-white text-xs font-semibold flex items-center gap-1"
        >
          <Send className="h-3.5 w-3.5" />
        </button>
      </form>
    </div>
  );
}

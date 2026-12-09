
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse,
    },
    routing::{get, post},
    Json, Router,
};
mod datos;
mod reglas;

use datos::{norm, Datos};
use futures::Stream;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    convert::Infallible,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, RwLock,
    },
    time::{Duration, Instant},
};
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, StreamExt};

const WHISPER_PORT: u16 = 8178;
const VOCAB: &str = "Radio de campo petrolero. Base, acá Martín. Base, habla Juan. Centinela. Listo, cambio. Gracias, cambio. ¿Qué hago mientras espero? Base, línea de gas con presión, pozo, válvula, tanque, pileta, brida, \
separador, bypass, despresurizar, purga, derrame, permiso, supervisor, cambio.";

struct App {
    datos: RwLock<Arc<Datos>>,
    archivo: std::path::PathBuf,
    pin: String,
    fallos: Mutex<(u32, Option<Instant>)>,
    tx: broadcast::Sender<String>,
    audios: Mutex<HashMap<u64, Vec<u8>>>,
    seq: AtomicU64,
    reg: Mutex<Registro>,
    repaso: Mutex<Option<String>>,
    activo: AtomicBool,
    espera: Mutex<HashMap<String, (String, bool)>>,
    confirmar: Mutex<HashMap<String, (&'static str, String, String, String)>>, // handy → (tipo, maniobra, texto, original) entendido por la IA, a confirmar
    llamada: Mutex<Vec<Value>>,
    radio: Mutex<Radio>,
    http: reqwest::Client,
}

#[derive(Default)]
struct Radio {
    ptt: bool,
    actividad: bool,
    quien: String,
    avisado: bool,
}

#[derive(Default)]
struct Registro {
    observaciones: Vec<Value>,
    alertas: Vec<Value>,
    partes: Vec<Value>,
    consultas: u32,
    frenadas: u32,
    autorizadas: u32,
    repetir: u32,
    tiempos: Vec<f64>,
}

impl App {
    fn emit(&self, v: Value) {
        if matches!(v["tipo"].as_str(), Some("regla" | "maniobra" | "intent")) { self.llamada.lock().unwrap().push(v.clone()) }
        let _ = self.tx.send(v.to_string());
    }
    fn asentar(&self, mut v: Value) {
        use std::io::Write;
        v["hora"] = json!(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.archivo.with_file_name("registro.jsonl")) {
            let _ = writeln!(f, "{v}");
        }
    }
    fn pines(&self) {
        let r = self.radio.lock().unwrap();
        self.emit(json!({"tipo":"pines","ptt":r.ptt,"actividad":r.actividad,"quien":r.quien}));
    }
    fn d(&self) -> Arc<Datos> {
        self.datos.read().unwrap().clone()
    }
    fn nombre(&self, k: &str) -> String {
        self.d().nombre(k)
    }
    fn metricas(&self) {
        let r = self.reg.lock().unwrap();
        let prom = if r.tiempos.is_empty() { 0.0 } else { r.tiempos.iter().sum::<f64>() / r.tiempos.len() as f64 };
        self.emit(json!({"tipo":"metricas","consultas":r.consultas,"frenadas":r.frenadas,"autorizadas":r.autorizadas,
            "repetir":r.repetir,"observaciones":r.observaciones.len(),"alertas":r.alertas.len(),"partes":r.partes.len(),
            "tiempo_prom":(prom*10.0).round()/10.0}));
    }
}

type S = Arc<App>;

#[tokio::main]
async fn main() {
    let raiz = std::env::current_dir().unwrap();
    let datos = Datos::cargar(&raiz.join("datos.json")).unwrap_or_else(|errores| {
        eprintln!("\n  datos.json no cumple el formato:");
        for e in errores { eprintln!("   · {e}") }
        std::process::exit(1)
    });
    let modelo = std::env::var("MODELO").unwrap_or_else(|_| "../demo-radio/models/ggml-large-v3-turbo-q5_0.bin".into());

    let _whisper = tokio::process::Command::new("whisper-server")
        .args(["-m", &modelo, "-l", "es", "--port", &WHISPER_PORT.to_string(), "--prompt", VOCAB, "-bs", "3", "-sns"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("no encuentro whisper-server (brew install whisper-cpp)");

    for _ in 0..120 {
        if tokio::net::TcpStream::connect(("127.0.0.1", WHISPER_PORT)).await.is_ok() { break; }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    let (tx, _) = broadcast::channel(256);
    let app = Arc::new(App {
        datos: RwLock::new(Arc::new(datos)),
        archivo: raiz.join("datos.json"),
        pin: std::env::var("ADMIN_PIN").unwrap_or_else(|_| format!("{:06}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos() % 1_000_000)),
        fallos: Mutex::new((0, None)),
        tx,
        audios: Mutex::new(HashMap::new()),
        seq: AtomicU64::new(1),
        reg: Mutex::new(Registro::default()),
        repaso: Mutex::new(None),
        activo: AtomicBool::new(true),
        espera: Mutex::new(HashMap::new()),
        confirmar: Mutex::new(HashMap::new()),
        llamada: Mutex::new(vec![]),
        radio: Mutex::new(Radio::default()),
        http: reqwest::Client::builder().timeout(Duration::from_secs(40)).build().unwrap(),
    });

    {
        let a = app.clone();
        tokio::spawn(async move {
            let _ = ollama(&a, "Respondé solo: ok", false).await;
        });
    }

    let router = Router::new()
        .route("/", get(|| async { Html(include_str!("../static/panel.html")) }))
        .route("/handy", get(|| async { Html(include_str!("../static/handy.html")) }))
        .route("/api/events", get(events))
        .route("/api/ptt", post(ptt))
        .route("/api/aviso", post(aviso))
        .route("/api/repaso", post(repaso))
        .route("/api/audio/{id}", get(audio))
        .route("/api/estado", get(estado))
        .route("/api/reset", post(reset))
        .route("/api/cos", post(cos))
        .route("/api/supervisor", post(supervisor))
        .route("/api/activo", post(activo))
        .route("/kit.css", get(|| async { ([("content-type", "text/css; charset=utf-8")], include_str!("../static/kit.css")) }))
        .route("/kit", get(|| async { Html(include_str!("../static/kit.html")) }))
        .route("/admin", get(|| async { Html(include_str!("../static/admin.html")) }))
        .route("/api/datos", get(datos_get).put(datos_put))
        .route("/api/registro", get(registro_get))
        .route("/api/preguntar", post(preguntar))
        .with_state(app.clone());

    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let ip = local_ip();
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into(), ip.clone()]).unwrap();
    let tls = axum_server::tls_rustls::RustlsConfig::from_pem(
        cert.cert.pem().into_bytes(),
        cert.key_pair.serialize_pem().into_bytes(),
    )
    .await
    .unwrap();

    println!("\n  CENTINELA · base lista");
    println!("  Panel de la base:  http://localhost:8090");
    println!("  Handy (celular):   https://{ip}:8443/handy   (aceptar el aviso de certificado)");
    println!("  Handy (laptop):    http://localhost:8090/handy\n");

    let admin = Router::new()
        .route("/kit.css", get(|| async { ([("content-type", "text/css; charset=utf-8")], include_str!("../static/kit.css")) }))
        .route("/", get(|| async { Html(include_str!("../static/admin.html")) }))
        .route("/api/datos", get(datos_get).put(datos_put))
        .route("/api/registro", get(registro_get))
        .route("/api/preguntar", post(preguntar))
        .with_state(app.clone());
    let la = tokio::net::TcpListener::bind("127.0.0.1:8091").await.unwrap();
    tokio::spawn(async move { axum::serve(la, admin).await.unwrap() });
    println!("  Datos (remoto):    puerto 8091 · PIN {}\n", app.pin);

    let r2 = router.clone();
    tokio::spawn(async move {
        axum_server::bind_rustls("0.0.0.0:8443".parse().unwrap(), tls)
            .serve(r2.into_make_service())
            .await
            .unwrap();
    });
    let l = tokio::net::TcpListener::bind("0.0.0.0:8090").await.unwrap();
    axum::serve(l, router).await.unwrap();
}

fn local_ip() -> String {
    for iface in ["en0", "en1", "bridge100"] {
        if let Ok(o) = std::process::Command::new("ipconfig").args(["getifaddr", iface]).output() {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    "127.0.0.1".into()
}

async fn events(State(a): State<S>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = a.tx.subscribe();
    let s = BroadcastStream::new(rx).filter_map(|m| m.ok().map(|d| Ok(Event::default().data(d))));
    Sse::new(s).keep_alive(KeepAlive::default())
}

async fn audio(State(a): State<S>, Path(id): Path<u64>) -> impl IntoResponse {
    match a.audios.lock().unwrap().get(&id) {
        Some(b) => ([(header::CONTENT_TYPE, "audio/wav")], b.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn estado(State(a): State<S>) -> Json<Value> {
    let r = a.reg.lock().unwrap();
    let d = a.d();
    let ps: serde_json::Map<String, Value> = d.personas.iter().map(|(k, p)| {
        let permiso = d.permiso_activo_de(k).map(|x| x.numero.as_str()).unwrap_or("sin permiso");
        let t = d.turno.personas.get(k);
        (k.clone(), json!({"id":p.id,"nombre":p.nombre,"puesto":p.puesto,"permiso":{"id":permiso},
            "dia_diagrama":t.map(|t| t.dia_diagrama),"solo":t.map(|t| t.solo)}))
    }).collect();
    Json(json!({"activo":a.activo.load(Ordering::Relaxed),"personas":ps,"observaciones":r.observaciones,"alertas":r.alertas,"partes":r.partes}))
}

async fn reset(State(a): State<S>) -> Json<Value> {
    *a.reg.lock().unwrap() = Registro::default();
    a.espera.lock().unwrap().clear();
    a.confirmar.lock().unwrap().clear();
    *a.repaso.lock().unwrap() = None;
    a.emit(json!({"tipo":"reset"}));
    a.metricas();
    Json(json!({"ok":true}))
}


async fn transcribir(a: &App, wav: Vec<u8>) -> String {
    let form = reqwest::multipart::Form::new()
        .part("file", reqwest::multipart::Part::bytes(wav).file_name("a.wav").mime_str("audio/wav").unwrap())
        .text("response_format", "text")
        .text("language", "es");
    match a.http.post(format!("http://127.0.0.1:{WHISPER_PORT}/inference")).multipart(form).send().await {
        Ok(r) => r.text().await.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "),
        Err(_) => String::new(),
    }
}

async fn voz_elevenlabs(a: &App, texto: &str) -> Option<Vec<u8>> {
    let clave = std::env::var("ELEVENLABS_API_KEY").ok()
        .or_else(|| std::fs::read_to_string(a.archivo.with_file_name("elevenlabs.key")).ok())
        .map(|k| k.trim().to_string()).filter(|k| !k.is_empty())?;
    let r = a.http.post("https://api.elevenlabs.io/v1/text-to-speech/LZj1dIzYRl9rc9TIXnMt?output_format=pcm_22050")
        .header("xi-api-key", clave)
        .json(&json!({"text": texto, "model_id": "eleven_flash_v2_5", "language_code": "es"}))
        .timeout(Duration::from_secs(4))
        .send().await.ok()?;
    if !r.status().is_success() {
        eprintln!("  voz: ElevenLabs respondió {}, uso la voz local", r.status());
        return None;
    }
    let pcm = r.bytes().await.ok()?;
    // mismo formato que la voz local: WAV mono 16 bits a 22050 Hz, cabecera de 44 bytes
    let n = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + n).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&22050u32.to_le_bytes());
    wav.extend_from_slice(&44100u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&n.to_le_bytes());
    wav.extend_from_slice(&pcm);
    Some(wav)
}

async fn hablar(a: &App, texto: &str) -> u64 {
    let id = a.seq.fetch_add(1, Ordering::SeqCst);
    // Con internet y base/elevenlabs.key: voz de ElevenLabs (Agustina). Si falla, voz local.
    // Cada frase se guarda en base/voces/: la segunda vez sale al instante y sin internet.
    let guardada = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        texto.hash(&mut h);
        a.archivo.with_file_name("voces").join(format!("{:016x}.wav", h.finish()))
    };
    if let Ok(wav) = tokio::fs::read(&guardada).await {
        a.audios.lock().unwrap().insert(id, wav);
        return id;
    }
    if let Some(wav) = voz_elevenlabs(a, texto).await {
        let _ = tokio::fs::create_dir_all(guardada.parent().unwrap()).await;
        let _ = tokio::fs::write(&guardada, &wav).await;
        a.audios.lock().unwrap().insert(id, wav);
        return id;
    }
    let path = std::env::temp_dir().join(format!("copiloto_{id}.wav"));
    // macOS: voz del sistema. Linux (servidor): espeak-ng, mismo formato (WAV 22050 Hz, 16 bits, mono)
    let mut voz = if cfg!(target_os = "macos") {
        let mut c = tokio::process::Command::new("say");
        c.args(["-v", "Paulina", "-o"]).arg(&path).args(["--file-format=WAVE", "--data-format=LEI16@22050", texto]);
        c
    } else {
        let mut c = tokio::process::Command::new("espeak-ng");
        c.args(["-v", "es-419", "-s", "155", "-w"]).arg(&path).arg(texto);
        c
    };
    let _ = voz.status().await;
    let bytes = tokio::fs::read(&path).await.unwrap_or_default();
    let _ = tokio::fs::remove_file(&path).await;
    a.audios.lock().unwrap().insert(id, bytes);
    id
}

async fn ollama(a: &App, prompt: &str, json_fmt: bool) -> Option<String> {
    let mut body = json!({"model":"qwen2.5:3b","prompt":prompt,"stream":false,"keep_alive":"2h"});
    if json_fmt {
        body["format"] = json!("json");
    }
    let r = a.http.post("http://127.0.0.1:11434/api/generate").json(&body).send().await.ok()?;
    let v: Value = r.json().await.ok()?;
    Some(v["response"].as_str()?.trim().to_string())
}

async fn whatsapp(a: &App, mensaje: String) {
    let to = std::env::var("SUPERVISOR_WA").unwrap_or_else(|_| a.d().supervisor_whatsapp.clone());
    let estado = if to.is_empty() {
        "en cola: sin número de supervisor configurado"
    } else {
        match a.http.post("http://127.0.0.1:8081/send").json(&json!({"to":to,"message":mensaje})).send().await {
            Ok(r) if r.status().is_success() => "enviado",
            _ => "en cola: se envía cuando vuelve la señal",
        }
    };
    a.emit(json!({"tipo":"wa","texto":mensaje,"estado":estado}));
}


fn limpiar(t: &str) -> String {
    let re = Regex::new(r"[,.\s]*cambio[.!]?\s*$").unwrap();
    re.replace(&norm(t.trim()), "").to_string()
}

fn lugar(t: &str) -> Option<String> {
    let re = Regex::new(r"(?i)\b(linea|pozo|pileta|tanque|bateria|brida|separador|locacion)\s+(?:de\s+|del\s+|n[uú]mero\s+)?(\d+|uno|una|dos|tres|cuatro|cinco|seis|siete|ocho|nueve|diez)\b").unwrap();
    let num = |w: &str| match w { "uno" | "una" => "1", "dos" => "2", "tres" => "3", "cuatro" => "4", "cinco" => "5", "seis" => "6", "siete" => "7", "ocho" => "8", "nueve" => "9", "diez" => "10", x => x }.to_string();
    re.captures(t).map(|c| format!("{} {}", &c[1], num(&c[2].to_lowercase())))
}

fn intencion(t: &str) -> &'static str {
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    let cambio = Regex::new(r"\bcambio (la|el|de|en)\b").unwrap().is_match(t);
    if has(&["derram", "incendio", "fuego", "herido", "accidente", "venteo", "explosi", "se volco"]) {
        "incidente"
    } else if has(&["regist", "rejist", "observacion", "anota", "fuga", "perdida", "goteo", "gotea"]) {
        "observacion"
    } else if cambio || has(&["subiendo", "sube ", "rapido", "bajo la", "aumento", "aumenta", "se disparo", "empezo a", "se puso"]) {
        "cambio"
    } else if has(&["puedo", "abro", "abrir", "liberar", "despresuriz", "entrar", "bypass", "hago", "izar", "purgar"]) {
        "consulta"
    } else {
        "repetir"
    }
}


#[derive(Deserialize)]
struct Q {
    quien: String,
}

async fn ptt(State(a): State<S>, Query(q): Query<Q>, body: Bytes) -> Json<Value> {
    let t0 = Instant::now();
    let nombre = a.nombre(&q.quien);
    let sin_cos = !std::mem::take(&mut a.radio.lock().unwrap().avisado);
    if sin_cos {
        a.emit(json!({"tipo":"rx","quien":nombre,"handy":q.quien}));
    }
    {
        let mut r = a.radio.lock().unwrap();
        r.actividad = false;
        r.quien.clear();
    }
    a.pines();

    if !a.activo.load(Ordering::Relaxed) {
        a.asentar(json!({"tipo":"llamada","quien":nombre,"decision":"SIN RESPUESTA","respuesta":""}));
        a.emit(json!({"tipo":"silencio","para":q.quien,"decision":"SIN RESPUESTA","texto":format!("{nombre} llamó. Nadie contestó.")}));
        return Json(json!({"texto":"","respuesta":"","audio":0,"decision":"SIN RESPUESTA","seg":0}));
    }

    a.llamada.lock().unwrap().clear();
    let texto = transcribir(&a, body.to_vec()).await;
    a.emit(json!({"tipo":"stt","texto":texto,"seg":round1(t0.elapsed().as_secs_f64())}));
    let t = limpiar(&texto);
    let t = if repetido(&t) { String::new() } else { t };

    let pendiente = a.repaso.lock().unwrap().clone();
    let (respuesta, decision) = if pendiente.as_deref() == Some(q.quien.as_str()) && !t.is_empty() {
        *a.repaso.lock().unwrap() = None;
        evaluar_repaso(&a, &nombre, &texto).await
    } else {
        let frenada = a.espera.lock().unwrap().get(&q.quien).map(|(c, _)| c.clone());
        // lo que la IA entendió en la llamada anterior solo vale si el operario lo confirma ahora
        let pend = a.confirmar.lock().unwrap().remove(&q.quien).filter(|_| afirma(&t));
        let tipo = if pend.is_some() { "confirma" } else if t.is_empty() { "repetir" }
            else if frenada.is_some() && (t.contains("mientras espero") || t.contains("que hago")) { "espera" }
            else if frenada.is_some() && t.contains("listo") && t.split_whitespace().count() <= 4 { "listo" }
            else { match intencion(&t) { "repetir" if t.contains("gracias") => "gracias",
                // nombró una maniobra del catálogo sin decir "puedo" o "abro": es una consulta y la decide la regla
                "repetir" if a.d().maniobra_dicha(&t).is_some() => "consulta", x => x } };
        match tipo {
            "espera" => {
                a.emit(json!({"tipo":"intent","valor":"qué hacer mientras espera","desafios":"H07 · H04"}));
                let d = a.d();
                let rec = frenada.as_deref().and_then(|c| d.maniobra(c)).map(|m| m.recaudos.as_str())
                    .filter(|s| !s.trim().is_empty()).unwrap_or("Alejate del lugar, despejá el área y que nadie se acerque.").to_string();
                (format!("{rec} Confirmá con listo. Cambio."), "RECAUDOS")
            }
            "listo" => {
                a.emit(json!({"tipo":"intent","valor":"recaudos confirmados","desafios":"H07"}));
                let (a2, q2) = (a.clone(), q.quien.clone());
                let hay_wa = !std::env::var("SUPERVISOR_WA").unwrap_or_else(|_| a.d().supervisor_whatsapp.clone()).is_empty();
                if !hay_wa { tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    let dec = a2.espera.lock().unwrap().get(&q2).map(|(_, puede)| if *puede { "autoriza" } else { "" });
                    if let Some(dec) = dec { let _ = responder_supervisor(&a2, &q2, dec).await; }
                }); }
                (String::new(), "CONFIRMADO")
            }
            "gracias" => {
                a.emit(json!({"tipo":"intent","valor":"cierre","desafios":""}));
                ("Acá Centinela. Siempre del otro lado. Cambio y fuera.".to_string(), "FUERA")
            }
            "confirma" => {
                let (tipo, cod, t0, orig) = pend.unwrap();
                a.emit(json!({"tipo":"intent","valor":"confirmado por el operario","desafios":"H07"}));
                match tipo {
                    "observacion" => observacion(&a, &nombre, &t0, &orig).await,
                    "cambio" => cambio(&a, &nombre, &t0, &orig).await,
                    "incidente" => incidente(&a, &nombre, &t0, &orig).await,
                    _ => consulta(&a, &q.quien, &nombre, &t0, &orig, Some(&cod)).await,
                }
            }
            "consulta" if a.d().maniobra_dicha(&t).is_some() => consulta(&a, &q.quien, &nombre, &t, &texto, None).await,
            "observacion" => observacion(&a, &nombre, &t, &texto).await,
            "cambio" => cambio(&a, &nombre, &t, &texto).await,
            "incidente" => incidente(&a, &nombre, &t, &texto).await,
            // las palabras clave no alcanzaron: la IA local propone qué se pidió y la base lo confirma antes de decidir
            _ => entender_ia(&a, &q.quien, &nombre, &t, &texto).await,
        }
    };

    let seg0 = round1(t0.elapsed().as_secs_f64());
    let hechos = std::mem::take(&mut *a.llamada.lock().unwrap());
    a.asentar(json!({"tipo":"llamada","handy":a.d().personas.get(&q.quien).map(|p| p.id.clone()),"quien":nombre,"dijo":texto,"decision":decision,
        "respuesta":respuesta,"segundos":seg0,"detalle":hechos}));
    if respuesta.is_empty() {
        a.emit(json!({"tipo":"silencio","para":q.quien,"decision":decision,"texto":format!("{nombre} confirmó los recaudos.")}));
        return Json(json!({"texto":texto,"respuesta":"(registrado)","audio":0,"decision":decision,"seg":seg0}));
    }
    let id = hablar(&a, &respuesta).await;
    let seg = round1(t0.elapsed().as_secs_f64());
    a.reg.lock().unwrap().tiempos.push(seg);
    a.metricas();
    let a2 = a.clone();
    let ev = json!({"tipo":"tx","texto":respuesta,"audio":id,"para":q.quien,"seg":seg,"decision":decision});
    tokio::spawn(async move { transmitir(&a2, ev, id).await });
    Json(json!({"texto":texto,"respuesta":respuesta,"audio":id,"decision":decision,"seg":seg}))
}

#[derive(Deserialize)]
struct Cos {
    quien: String,
    on: bool,
}

async fn cos(State(a): State<S>, Json(c): Json<Cos>) -> Json<Value> {
    {
        let mut r = a.radio.lock().unwrap();
        r.actividad = c.on;
        r.quien = if c.on { c.quien.clone() } else { String::new() };
        if c.on { r.avisado = true; }
    }
    if c.on {
        let nombre = a.nombre(&c.quien);
        a.emit(json!({"tipo":"rx","quien":nombre,"handy":c.quien}));
    }
    a.pines();
    Json(json!({"ok":true}))
}

async fn transmitir(a: &App, ev: Value, id: u64) {
    for _ in 0..200 {
        if !a.radio.lock().unwrap().actividad { break; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let dur = a.audios.lock().unwrap().get(&id).map(|b| b.len().saturating_sub(44) as f64 / 44100.0).unwrap_or(3.0);
    a.radio.lock().unwrap().ptt = true;
    a.pines();
    a.emit(ev);
    tokio::time::sleep(Duration::from_secs_f64(dur.min(15.0) + 0.6)).await;
    a.radio.lock().unwrap().ptt = false;
    a.pines();
}

fn repetido(t: &str) -> bool {
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
    w.windows(3).any(|v| v[0] == v[1] && v[1] == v[2])
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn afirma(t: &str) -> bool {
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).collect();
    !w.iter().any(|x| matches!(*x, "no" | "negativo")) && w.iter().any(|x| matches!(*x, "si" | "afirmativo" | "confirmo" | "confirmado" | "correcto" | "exacto" | "dale"))
}

/// Segunda pasada cuando las palabras clave no alcanzan: la IA local elige entre las opciones del catálogo.
/// Nunca decide: la base repite lo que entendió y recién con el "afirmativo" del operario pasan las reglas.
async fn entender_ia(a: &S, k: &str, nombre: &str, t: &str, original: &str) -> (String, &'static str) {
    let no_entendi = |a: &S| {
        a.emit(json!({"tipo":"intent","valor":"no entendido","desafios":""}));
        a.reg.lock().unwrap().repetir += 1;
        ("No te entendí. Repetí nombre y maniobra, cambio.".to_string(), "REPETIR")
    };
    if t.is_empty() { return no_entendi(a) }
    let d = a.d();
    let cat = d.catalogos.maniobras.iter().map(|m| format!("{} = {}", m.codigo, m.al_aire())).collect::<Vec<_>>().join("\n");
    let prompt = format!("Un operario petrolero habló por radio. Elegí la opción que describe el mensaje y respondé solo JSON: {{\"opcion\":\"CODIGO\"}}\n\
        Opciones:\n{cat}\n\
        OBSERVACION = reporta algo que vio para que quede anotado\n\
        CAMBIO = avisa que cambió una condición durante la tarea\n\
        INCIDENTE = avisa una emergencia\n\
        NINGUNA = saludo, charla, pregunta general o no se entiende\n\
        Si dudás, NINGUNA.\n\nMensaje: \"{original}\"");
    // tope de 3 s: si la IA no llega a tiempo, la radio no espera y se pide repetir
    let v: Value = tokio::time::timeout(Duration::from_secs(3), ollama(a, &prompt, true)).await.ok().flatten()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let op = v["opcion"].as_str().unwrap_or("");
    let (tipo, cod, dicho): (&'static str, String, String) = match op {
        "OBSERVACION" => ("observacion", String::new(), "registrás una observación".into()),
        "CAMBIO" => ("cambio", String::new(), "avisás un cambio en la tarea".into()),
        "INCIDENTE" => ("incidente", String::new(), "avisás un incidente".into()),
        // solo vale una maniobra del catálogo: cualquier otra cosa que diga la IA se descarta
        _ => match d.maniobra(op) {
            Some(m) => ("consulta", m.codigo.clone(), m.al_aire().to_string()),
            None => return no_entendi(a),
        },
    };
    a.emit(json!({"tipo":"intent","valor":"entendido por la IA · pide confirmación","desafios":"H07"}));
    a.confirmar.lock().unwrap().insert(k.to_string(), (tipo, cod, t.to_string(), original.to_string()));
    (format!("{nombre}, entendí: {dicho}. Confirmá con afirmativo. Cambio."), "CONFIRMAR")
}

async fn consulta(a: &S, k: &str, nombre: &str, t: &str, original: &str, confirmada: Option<&str>) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"consulta de maniobra","desafios":"H07 · H05 · H09 · H10"}));
    a.reg.lock().unwrap().consultas += 1;
    let d = a.d();
    let Some(man) = confirmada.and_then(|c| d.maniobra(c)).or_else(|| d.maniobra_dicha(t)) else {
        a.reg.lock().unwrap().repetir += 1;
        return ("No identifiqué la maniobra. Repetí qué querés hacer, cambio.".into(), "REPETIR");
    };
    let (mn, fr) = (man.nombre.as_str(), man.al_aire());
    let donde = lugar(t).unwrap_or_default();
    a.emit(json!({"tipo":"maniobra","valor":mn,"lugar":donde}));

    let reglas::Veredicto { chequeos, fallas, sin_habilitacion, supervisor_puede } = reglas::evaluar(&d, k, man, &donde, chrono::Local::now().naive_local());
    for c in chequeos {
        a.emit(json!({"tipo":"regla","desafio":c.desafio,"pregunta":c.pregunta,"ok":c.ok.json(),"resultado":c.resultado}));
    }

    if fallas.is_empty() {
        a.reg.lock().unwrap().autorizadas += 1;
        a.emit(json!({"tipo":"decision","valor":"AUTORIZAR"}));
        (format!("{nombre}, autorizado {fr}. Seguí el procedimiento y avisá al terminar. Cambio."), "AUTORIZAR")
    } else {
        a.reg.lock().unwrap().frenadas += 1;
        a.emit(json!({"tipo":"decision","valor":"FRENAR","supervisor":supervisor_puede}));
        let motivo = fallas[0].clone();
        let no_hacer = Some(man.no_hacer.trim()).filter(|s| !s.is_empty()).map(|s| format!(" {s}")).unwrap_or_default();
        let resp = if sin_habilitacion {
            format!("{nombre}, frená. No podés hacer esa tarea sin autorización de tu supervisor.{no_hacer} Ya le aviso. Cambio.")
        } else {
            format!("{nombre}, frená. {}.{no_hacer} Ya le aviso al supervisor. Cambio.", capital(&motivo))
        };
        a.espera.lock().unwrap().insert(k.to_string(), (man.codigo.clone(), supervisor_puede));
        let a2 = a.clone();
        let (n, o, m, mo, d) = (nombre.to_string(), original.to_string(), mn.to_string(), motivo.clone(), donde.clone());
        tokio::spawn(async move {
            let prompt = format!("Escribí un aviso de WhatsApp para el supervisor, máximo 30 palabras, español rioplatense, sin emojis. \
                Operario: {n}. Pidió por radio: '{o}'. Lugar: {d}. Decisión de las reglas: FRENAR {m}, porque {mo}. Decí quién, qué pidió, qué se decidió y por qué.");
            let msg = ollama(&a2, &prompt, false).await.unwrap_or_else(|| format!("{n} pidió {m} en {d}. Frenado: {mo}."));
            let pie = if supervisor_puede { "\n\nRespondé OK para autorizar o NO para negar." } else { "" };
            whatsapp(&a2, format!("Centinela · maniobra frenada\n{msg}{pie}")).await;
        });
        (resp, "FRENAR")
    }
}

async fn observacion(a: &S, nombre: &str, t: &str, original: &str) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"observación de campo","desafios":"H02"}));
    let donde = lugar(t).unwrap_or_else(|| "sin lugar: pedir dato".into());
    let n = {
        let mut r = a.reg.lock().unwrap();
        let n = r.observaciones.len() + 1;
        let o = json!({"n":n,"quien":nombre,"texto":original,"lugar":donde,"hora":chrono::Local::now().format("%H:%M").to_string()});
        r.observaciones.push(o.clone());
        a.emit(json!({"tipo":"obs","obs":o}));
        n
    };
    (format!("Registrado, observación {n} en {donde}. Gracias {nombre}, cambio."), "REGISTRAR")
}

async fn cambio(a: &S, nombre: &str, t: &str, original: &str) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"cambio durante la tarea","desafios":"H26"}));
    let donde = lugar(t).unwrap_or_default();
    let al = json!({"quien":nombre,"texto":original,"lugar":donde,"hora":chrono::Local::now().format("%H:%M").to_string()});
    a.reg.lock().unwrap().alertas.push(al.clone());
    a.emit(json!({"tipo":"alerta","alerta":al}));
    let a2 = a.clone();
    let msg = format!("Centinela · reevaluar tarea\n{nombre} reporta un cambio{}: \"{original}\". Tarea detenida hasta que la reevalúes.",
        if donde.is_empty() { String::new() } else { format!(" en {donde}") });
    tokio::spawn(async move { whatsapp(&a2, msg).await });
    (format!("Recibido {nombre}. Detené la tarea y esperá al supervisor para reevaluar, cambio."), "DETENER")
}

async fn incidente(a: &S, nombre: &str, t: &str, original: &str) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"incidente","desafios":"H27"}));
    let tipo = [("derram", "derrame"), ("incendio", "incendio"), ("fuego", "incendio"), ("venteo", "venteo"), ("herido", "persona herida"), ("accidente", "accidente")]
        .iter().find(|w| t.contains(w.0)).map(|w| w.1).unwrap_or("incidente");
    let donde = lugar(t);
    let magnitud = Regex::new(r"\d+\s*(litros|metros|m3|barriles|bbl)").unwrap().find(t).map(|m| m.as_str().to_string());
    let heridos = Regex::new(r"herid|lesion|sin heridos|nadie herido").unwrap().find(t).map(|m| m.as_str().to_string());
    let mut falta = vec![];
    if donde.is_none() { falta.push("lugar exacto"); }
    if magnitud.is_none() { falta.push("magnitud o volumen"); }
    if heridos.is_none() { falta.push("si hay personas afectadas"); }
    falta.push("causa (no especular)");
    let parte = json!({"hora":chrono::Local::now().format("%H:%M").to_string(),"reporta":nombre,"que":tipo,
        "donde":donde.clone().unwrap_or("-".into()),"magnitud":magnitud.unwrap_or("-".into()),"falta":falta,"texto":original});
    a.reg.lock().unwrap().partes.push(parte.clone());
    a.emit(json!({"tipo":"parte","parte":parte}));
    let a2 = a.clone();
    let msg = format!("Centinela · primer parte (borrador, revisar)\nHechos reportados por {nombre}: {tipo}{}.\nFalta confirmar: {}.",
        donde.as_ref().map(|d| format!(" en {d}")).unwrap_or_default(), falta.join(", "));
    tokio::spawn(async move { whatsapp(&a2, msg).await });
    let pide = falta.first().map(|f| format!(" Confirmá {f}.")).unwrap_or_default();
    (format!("Recibido {nombre}. Alejate y aislá la zona. Ya avisé al supervisor.{pide} Cambio."), "EMERGENCIA")
}

async fn evaluar_repaso(a: &S, nombre: &str, resp: &str) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"respuesta al repaso","desafios":"H04 · H12"}));
    let t = norm(resp);
    let (mut cub, mut fal) = (vec![], vec![]);
    for p in &a.d().repaso.puntos {
        let ok = p.claves.iter().any(|c| t.contains(&norm(c)));
        if ok { cub.push(p.texto.clone()) } else { fal.push(p.texto.clone()) }
    }
    a.emit(json!({"tipo":"repaso","quien":nombre,"respuesta":resp,"cubiertos":cub,"faltan":fal}));
    if fal.is_empty() {
        (format!("Bien {nombre}, repaso completo. Podés empezar, cambio."), "REPASO OK")
    } else {
        (format!("{nombre}, te faltó: {}. Repasalo con el supervisor antes de empezar, cambio.", fal.join(" y ")), "REFORZAR")
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[derive(Deserialize)]
struct Aviso {
    texto: String,
}

async fn aviso(State(a): State<S>, Json(b): Json<Aviso>) -> Json<Value> {
    let texto = format!("Atención cuadrillas. {}. Cambio.", b.texto.trim().trim_end_matches('.'));
    let id = hablar(&a, &texto).await;
    a.emit(json!({"tipo":"intent","valor":"aviso de la base","desafios":"H14"}));
    let a2 = a.clone();
    let ev = json!({"tipo":"tx","texto":texto,"audio":id,"para":"todos","decision":"AVISO"});
    tokio::spawn(async move { transmitir(&a2, ev, id).await });
    Json(json!({"ok":true}))
}

#[derive(Deserialize)]
struct Rep {
    quien: String,
}

async fn repaso(State(a): State<S>, Json(b): Json<Rep>) -> Json<Value> {
    let nombre = a.nombre(&b.quien);
    let pregunta = format!("{nombre}, {} Cambio.", a.d().repaso.pregunta);
    *a.repaso.lock().unwrap() = Some(b.quien.clone());
    let id = hablar(&a, &pregunta).await;
    a.emit(json!({"tipo":"intent","valor":"repaso antes de la tarea","desafios":"H04"}));
    let a2 = a.clone();
    let ev = json!({"tipo":"tx","texto":pregunta,"audio":id,"para":b.quien,"decision":"REPASO"});
    tokio::spawn(async move { transmitir(&a2, ev, id).await });
    Json(json!({"ok":true}))
}


fn autorizado(a: &App, h: &HeaderMap) -> Result<(), (StatusCode, Json<Value>)> {
    let mut f = a.fallos.lock().unwrap();
    if let Some(t) = f.1 {
        if t.elapsed() < Duration::from_secs(300) {
            return Err((StatusCode::TOO_MANY_REQUESTS, Json(json!({"ok":false,"errores":["Demasiados intentos. Esperá 5 minutos."]}))));
        }
        *f = (0, None);
    }
    if h.get("x-pin").and_then(|v| v.to_str().ok()) == Some(a.pin.as_str()) {
        f.0 = 0;
        return Ok(());
    }
    f.0 += 1;
    if f.0 >= 8 { f.1 = Some(Instant::now()) }
    Err((StatusCode::UNAUTHORIZED, Json(json!({"ok":false,"errores":["PIN incorrecto."]}))))
}

async fn registro_get(State(a): State<S>, h: HeaderMap) -> impl IntoResponse {
    if let Err(e) = autorizado(&a, &h) { return e }
    let txt = std::fs::read_to_string(a.archivo.with_file_name("registro.jsonl")).unwrap_or_default();
    let v: Vec<Value> = txt.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    (StatusCode::OK, Json(json!(v)))
}

#[derive(Deserialize)]
struct Archivo { nombre: String, texto: String }
#[derive(Deserialize)]
struct Pregunta { pregunta: String, #[serde(default)] archivo: Option<Archivo> }

fn juntar(v: &Value, out: &mut Vec<Value>) {
    const T: [&str; 5] = ["crear_persona", "crear_maniobra", "crear_permiso", "crear_capacitacion", "agregar_lugar"];
    let con_tipo = |o: &serde_json::Map<String, Value>, k: &str| { let mut o = o.clone(); o.insert("tipo".into(), json!(k)); Value::Object(o) };
    match v {
        Value::Object(m) => {
            if m.get("tipo").and_then(|t| t.as_str()).map(|t| T.contains(&t)).unwrap_or(false) { out.push(v.clone()); return }
            for (k, x) in m {
                if T.contains(&k.as_str()) {
                    match x {
                        Value::Object(o) => out.push(con_tipo(o, k)),
                        Value::Array(a) => for y in a { if let Value::Object(o) = y { out.push(con_tipo(o, k)) } },
                        _ => {}
                    }
                } else { juntar(x, out) }
            }
        }
        Value::Array(a) => for x in a { juntar(x, out) },
        _ => {}
    }
}

fn leer_ia(t: &str) -> (String, Value) {
    if let (Some(i), Some(f)) = (t.find('{'), t.rfind('}')) {
        if f > i {
            if let Ok(v) = serde_json::from_str::<Value>(&t[i..=f]) {
                let mut ac = Vec::new();
                juntar(&v, &mut ac);
                if !ac.is_empty() {
                    let n = ac.len();
                    return (format!("Te propongo {} {}. Revisá {} y confirmá: no se guarda nada hasta que apliques y toques Guardar.", n, if n == 1 { "alta" } else { "altas" }, if n == 1 { "los datos" } else { "cada una" }), json!(ac));
                }
                if let Some(r) = v["respuesta"].as_str() { return (r.trim().to_string(), json!([])) }
            }
        }
    }
    (t.trim().to_string(), json!([]))
}

async fn preguntar(State(a): State<S>, h: HeaderMap, Json(b): Json<Pregunta>) -> impl IntoResponse {
    if let Err(e) = autorizado(&a, &h) { return e }
    let txt = std::fs::read_to_string(a.archivo.with_file_name("registro.jsonl")).unwrap_or_default();
    let clave = |env: &str, arch: &str| std::env::var(env).ok().or_else(|| std::fs::read_to_string(a.archivo.with_file_name(arch)).ok()).map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    let (ant, oai) = (clave("ANTHROPIC_API_KEY", "anthropic.key"), clave("OPENAI_API_KEY", "openai.key"));
    if ant.is_none() && oai.is_none() {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"ok":false,"errores":["Centinela AI necesita una clave: base/anthropic.key o base/openai.key."]})));
    }
    let lineas: Vec<&str> = txt.lines().collect();
    let desde = lineas.len().saturating_sub(400);
    let conv: Vec<String> = lineas[desde..].iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()).map(|v| {
        let man = v["detalle"].as_array().and_then(|d| d.iter().find(|x| x["tipo"] == "maniobra")).and_then(|x| x["valor"].as_str()).unwrap_or("-").to_string();
        format!("{} | {} (handy {}) dijo: \"{}\" | decisión: {} | maniobra: {} | la base contestó: \"{}\" | {} s",
            v["hora"].as_str().unwrap_or(""), v["quien"].as_str().unwrap_or("sin identificar"), v["handy"].as_str().unwrap_or("-"), v["dijo"].as_str().unwrap_or(""),
            v["decision"].as_str().unwrap_or("-"), man, v["respuesta"].as_str().unwrap_or(""), v["segundos"])
    }).collect();
    let d = a.d().a_json();
    let nombres = |v: &Value| v.as_array().map(|x| x.iter().filter_map(|m| m["nombre"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    let sistema = r#"Sos el asistente del administrador de Centinela, un sistema de seguridad para locaciones petroleras.
Respondé SIEMPRE con un único objeto JSON y nada más: {"respuesta":"texto en español rioplatense: una frase de entrada y, si hay varios datos, una lista con líneas que empiezan con '- '; resaltá nombres y cifras clave con **negrita**; separá párrafos con \n\n; sin títulos ni tablas","acciones":[]}
Usá solo los datos que siguen; si algo no está en los datos, decilo. Nunca autorices ni ordenes una maniobra de campo: eso lo decide la regla y el supervisor.
Si el administrador pide cargar o crear algo, o adjunta un archivo para cargar, proponé las altas en "acciones". El administrador confirma cada una; vos no guardás nada.
Acciones disponibles (usá exactamente estos campos):
{"tipo":"crear_persona","nombre":"","id":"","dni":"","puesto":"","empresa":""}
{"tipo":"crear_maniobra","nombre":"","claves":["palabras con que se pide por radio"],"critica":true,"requiere_permiso":true,"requiere_vigia":false}
{"tipo":"crear_permiso","numero":"","tipo_permiso":"","lugar":"","tarea":"","maniobras":["nombre de una maniobra existente"],"ejecutantes":["nombre de una persona existente"]}
{"tipo":"crear_capacitacion","nombre":"","codigo":"","vigencia_meses":12,"habilita":["nombre de una maniobra existente"]}
{"tipo":"agregar_lugar","nombre":""}
No inventes datos que el administrador no dio: dejá vacío lo que falte. Si solo pregunta algo, dejá "acciones" vacío.
Ejemplo. Pedido: "cargá a Ana López, operadora de Servicios del Sur, y a Juan Ruiz". Respuesta: {"respuesta":"Te propongo dos altas.","acciones":[{"tipo":"crear_persona","nombre":"Ana López","puesto":"operador","empresa":"Servicios del Sur"},{"tipo":"crear_persona","nombre":"Juan Ruiz"}]}"#;
    let contexto = format!("CONVERSACIONES POR RADIO ({} en total, una por línea):\n{}\n\nPERSONAS: {}\n\nPERMISOS: {}\n\nTURNO: {}\n\nMANIOBRAS DEL CATÁLOGO: {}\n\nCAPACITACIONES: {}\n\nPUESTOS: {}\n\nLUGARES: {}",
        lineas.len(), conv.join("\n"), d["personas"], d["permisos"], d["turno"], nombres(&d["catalogos"]["maniobras"]), nombres(&d["catalogos"]["capacitaciones"]), d["catalogos"]["puestos"], d["catalogos"]["lugares"]);
    let mut pedido = b.pregunta.clone();
    if let Some(f) = &b.archivo {
        pedido.push_str(&format!("\n\nARCHIVO ADJUNTO ({}):\n{}", f.nombre, f.texto.chars().take(12000).collect::<String>()));
    }
    let cuerpo = format!("{sistema}\n\n{contexto}");
    if let Some(k) = &ant {
        let modelo = std::env::var("ANTHROPIC_MODEL").unwrap_or_else(|_| "claude-fable-5-2".into());
        let body = json!({"model": modelo, "max_tokens": 2500, "system": cuerpo, "messages": [{"role":"user","content": pedido}]});
        if let Ok(r) = a.http.post("https://api.anthropic.com/v1/messages").header("x-api-key", k).header("anthropic-version", "2023-06-01").json(&body).send().await {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(t) = v["content"][0]["text"].as_str() {
                    let (r, ac) = leer_ia(t);
                    return (StatusCode::OK, Json(json!({"respuesta": r, "acciones": ac, "motor": "Claude"})));
                }
                eprintln!("  asistente: Claude no respondió: {}", v["error"]["message"]);
            }
        }
    }
    if let Some(k) = &oai {
        let modelo = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4.1".into());
        let body = json!({"model": modelo, "max_tokens": 2500, "response_format": {"type":"json_object"}, "messages": [{"role":"system","content": cuerpo}, {"role":"user","content": pedido}]});
        if let Ok(r) = a.http.post("https://api.openai.com/v1/chat/completions").bearer_auth(k).json(&body).send().await {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(t) = v["choices"][0]["message"]["content"].as_str() {
                    let (r, ac) = leer_ia(t);
                    return (StatusCode::OK, Json(json!({"respuesta": r, "acciones": ac, "motor": "OpenAI"})));
                }
                eprintln!("  asistente: OpenAI no respondió: {}", v["error"]["message"]);
            }
        }
    }
    (StatusCode::BAD_GATEWAY, Json(json!({"ok":false,"errores":["Centinela AI no pudo conectarse con el modelo. Revisá la conexión y la clave."]})))
}

async fn datos_get(State(a): State<S>, h: HeaderMap) -> impl IntoResponse {
    if let Err(e) = autorizado(&a, &h) { return e }
    (StatusCode::OK, Json(a.d().a_json()))
}

async fn datos_put(State(a): State<S>, h: HeaderMap, Json(nuevo): Json<Value>) -> impl IntoResponse {
    if let Err(e) = autorizado(&a, &h) { return e }
    let nuevo = match Datos::desde_json(nuevo) {
        Ok(d) => d,
        Err(errores) => return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"ok":false,"errores":errores}))),
    };
    let txt = serde_json::to_string_pretty(&nuevo.a_json()).unwrap();
    if let Err(e) = std::fs::write(&a.archivo, txt) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"ok":false,"errores":[format!("no pude guardar datos.json: {e}")]})));
    }
    *a.datos.write().unwrap() = Arc::new(nuevo);
    a.emit(json!({"tipo":"datos"}));
    (StatusCode::OK, Json(json!({"ok":true})))
}

#[derive(Deserialize)]
struct Sup {
    quien: String,
    #[serde(default)]
    decision: String,
}

async fn supervisor(State(a): State<S>, Json(b): Json<Sup>) -> Json<Value> {
    match responder_supervisor(&a, &b.quien, &b.decision).await {
        Ok(()) => Json(json!({"ok":true})),
        Err(e) => Json(json!({"ok":false,"error":e})),
    }
}

async fn responder_supervisor(a: &S, quien: &str, decision: &str) -> Result<(), &'static str> {
    let unico = a.espera.lock().unwrap().keys().next().cloned().unwrap_or_default();
    let quien = if quien.is_empty() { unico.as_str() } else { quien };
    let Some((cod, puede)) = a.espera.lock().unwrap().get(quien).cloned() else {
        return Err("esa persona no tiene una maniobra frenada");
    };
    let nombre = a.nombre(quien);
    let (texto, hecho, decision) = match decision {
        "autoriza" => {
            if !puede {
                return Err("capacitación vencida, apto médico o descanso: el supervisor no puede autorizarla a distancia");
            }
            let d = a.d();
            let fr = d.maniobra(&cod).map(|m| m.al_aire()).unwrap_or("la tarea");
            (format!("{nombre}, tu supervisor te autoriza a {fr}. Seguí el procedimiento y avisá al terminar. Cambio."),
                "el supervisor autorizó la maniobra", "SUPERVISOR AUTORIZA")
        }
        "niega" => (format!("{nombre}, tu supervisor no autoriza la tarea. No la hagas y quedate afuera del área. Cambio."),
            "el supervisor no autorizó la maniobra", "SUPERVISOR NIEGA"),
        _ => (format!("{nombre}, el supervisor va en camino y se encarga él. Vos quedate afuera del área. Cambio."),
            "el supervisor se hizo cargo", "SUPERVISOR"),
    };
    a.espera.lock().unwrap().remove(quien);
    a.asentar(json!({"tipo":"supervisor","quien":nombre,"hecho":hecho,"decision":decision,"respuesta":texto}));
    let id = hablar(&a, &texto).await;
    let ev = json!({"tipo":"tx","texto":texto,"audio":id,"para":quien,"decision":decision});
    let a2 = a.clone();
    tokio::spawn(async move { transmitir(&a2, ev, id).await });
    Ok(())
}

#[derive(Deserialize)]
struct Activo { on: bool }

async fn activo(State(a): State<S>, Json(b): Json<Activo>) -> Json<Value> {
    a.activo.store(b.on, Ordering::Relaxed);
    a.asentar(json!({"tipo":"centinela","hecho": if b.on {"encendido"} else {"apagado"}}));
    a.emit(json!({"tipo":"activo","on":b.on}));
    Json(json!({"ok":true}))
}

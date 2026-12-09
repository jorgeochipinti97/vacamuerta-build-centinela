//! Centinela · servidor de la base.
//!
//! Recibe la voz del handy (en la demo, un celular por wifi local), la pasa a texto
//! con whisper.cpp local, entiende qué tipo de mensaje es, decide con reglas fijas
//! y contesta por voz. La IA local (Ollama) solo redacta: resúmenes, partes y
//! evaluación del repaso. Nunca da la orden al aire.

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
    datos: RwLock<Value>,
    archivo: std::path::PathBuf,
    pin: String,
    fallos: Mutex<(u32, Option<Instant>)>,
    tx: broadcast::Sender<String>,
    audios: Mutex<HashMap<u64, Vec<u8>>>,
    seq: AtomicU64,
    reg: Mutex<Registro>,
    repaso: Mutex<Option<String>>,
    activo: AtomicBool,                       // false = la base no atiende (así es hoy: nadie contesta)
    espera: Mutex<HashMap<String, String>>,   // handy → maniobra frenada, esperando al supervisor
    llamada: Mutex<Vec<Value>>,               // reglas chequeadas en la llamada en curso, para el registro
    radio: Mutex<Radio>,
    http: reqwest::Client,
}

/// Radio de base simulada: Motorola MOTOTRBO DM4600e, conector trasero de 26 pines.
/// Pines según la guía de instalación oficial (6878362A01-DB, tabla 4):
///  11 Tx Audio (entrada de micrófono trasero, 80 mVrms) · 12 Audio GND
///  14 Rx Audio (audio recibido, nivel fijo) · 17 GP5-1 PTT (a masa = transmite)
///  21 GP5-3 Channel Activity (salida 5 V: canal ocupado)
#[derive(Default)]
struct Radio {
    ptt: bool,         // pin 17 a masa: la base transmite
    actividad: bool,   // pin 21 en 5 V: alguien transmite en el canal
    quien: String,     // handy que está transmitiendo
    avisado: bool,     // ya se mostró el inicio de esta transmisión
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
    /// Registro auditable (Res. SRT 48/25): una línea por hecho, en registro.jsonl. No se borra con "nuevo turno".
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
    fn d(&self) -> Value {
        self.datos.read().unwrap().clone()
    }
    fn persona(&self, k: &str) -> Option<Value> {
        self.d()["personas"].get(k).cloned()
    }
    fn nombre(&self, k: &str) -> String {
        self.persona(k).and_then(|p| p["nombre"].as_str().map(String::from)).unwrap_or_else(|| "Operario".into())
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
    let datos: Value = serde_json::from_str(&std::fs::read_to_string(raiz.join("datos.json")).expect("falta datos.json"))
        .expect("datos.json inválido");
    let modelo = std::env::var("MODELO").unwrap_or_else(|_| "../demo-radio/models/ggml-large-v3-turbo-q5_0.bin".into());

    // whisper.cpp queda cargado en memoria: no se recarga en cada consulta
    let _whisper = tokio::process::Command::new("whisper-server")
        .args(["-m", &modelo, "-l", "es", "--port", &WHISPER_PORT.to_string(), "--prompt", VOCAB, "-bs", "3", "-sns"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("no encuentro whisper-server (brew install whisper-cpp)");

    // espera a que whisper termine de cargar el modelo
    for _ in 0..120 {
        if tokio::net::TcpStream::connect(("127.0.0.1", WHISPER_PORT)).await.is_ok() { break; }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    let (tx, _) = broadcast::channel(256);
    let app = Arc::new(App {
        datos: RwLock::new(datos),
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
        llamada: Mutex::new(vec![]),
        radio: Mutex::new(Radio::default()),
        http: reqwest::Client::builder().timeout(Duration::from_secs(40)).build().unwrap(),
    });

    // precarga la IA local para que la primera respuesta no tarde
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
        .route("/admin", get(|| async { Html(include_str!("../static/admin.html")) }))
        .route("/api/datos", get(datos_get).put(datos_put))
        .with_state(app.clone());

    // https para que el celular pueda usar el micrófono (certificado local autofirmado)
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

    // panel de datos para usar desde el celular a distancia: puerto aparte, solo datos, con PIN
    let admin = Router::new()
        .route("/", get(|| async { Html(include_str!("../static/admin.html")) }))
        .route("/api/datos", get(datos_get).put(datos_put))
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
    // vista simple para la consola y el handy: persona + su permiso activo + su turno
    let mut ps = serde_json::Map::new();
    for (k, p) in d["personas"].as_object().cloned().unwrap_or_default() {
        let pm = d["permisos"].as_array().and_then(|v| v.iter().find(|x| x["estado"] == "activo" && x["ejecutantes"].as_array().map(|e| e.iter().any(|y| y == k.as_str())).unwrap_or(false))).cloned();
        let t = &d["turno"]["personas"][&k];
        ps.insert(k.clone(), json!({"id":p["id"],"nombre":p["nombre"],"rol":p["rol"],"permiso":{"id": pm.as_ref().map(|x| x["numero"].clone()).unwrap_or(Value::from("sin permiso"))},
            "dia_diagrama":t["dia_diagrama"],"solo":t["solo"]}));
    }
    Json(json!({"activo":a.activo.load(Ordering::Relaxed),"personas":ps,"observaciones":r.observaciones,"alertas":r.alertas,"partes":r.partes}))
}

async fn reset(State(a): State<S>) -> Json<Value> {
    *a.reg.lock().unwrap() = Registro::default();
    a.espera.lock().unwrap().clear();
    *a.repaso.lock().unwrap() = None;
    a.emit(json!({"tipo":"reset"}));
    a.metricas();
    Json(json!({"ok":true}))
}

// ---------- voz ----------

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

async fn hablar(a: &App, texto: &str) -> u64 {
    let id = a.seq.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("copiloto_{id}.wav"));
    let _ = tokio::process::Command::new("say")
        .args(["-v", "Paulina", "-o"])
        .arg(&path)
        .args(["--file-format=WAVE", "--data-format=LEI16@22050", texto])
        .status()
        .await;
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
    let to = std::env::var("SUPERVISOR_WA")
        .ok()
        .or_else(|| a.d()["supervisor_whatsapp"].as_str().map(String::from))
        .unwrap_or_default();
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

// ---------- entender el mensaje ----------

/// minúsculas y sin acentos: whisper a veces los pone y a veces no
fn norm(t: &str) -> String {
    t.to_lowercase().chars().map(|c| match c { 'á'|'à' => 'a', 'é'|'è' => 'e', 'í'|'ì' => 'i', 'ó'|'ò' => 'o', 'ú'|'ü' => 'u', _ => c }).collect()
}

fn limpiar(t: &str) -> String {
    let re = Regex::new(r"[,.\s]*cambio[.!]?\s*$").unwrap();
    re.replace(&norm(t.trim()), "").to_string()
}

fn lugar(t: &str) -> Option<String> {
    // solo acepta número o número dicho en palabras: si no se entendió el número, no hay lugar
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

// ---------- handlers ----------

#[derive(Deserialize)]
struct Q {
    quien: String,
}

async fn ptt(State(a): State<S>, Query(q): Query<Q>, body: Bytes) -> Json<Value> {
    let t0 = Instant::now();
    let nombre = a.nombre(&q.quien);
    // si el handy no avisó el inicio (pruebas sin handy), se marca el canal igual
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

    // Centinela apagado: la llamada queda sin respuesta, como pasa hoy
    if !a.activo.load(Ordering::Relaxed) {
        a.asentar(json!({"tipo":"llamada","quien":nombre,"decision":"SIN RESPUESTA","respuesta":""}));
        a.emit(json!({"tipo":"silencio","para":q.quien,"decision":"SIN RESPUESTA","texto":format!("{nombre} llamó. Nadie contestó.")}));
        return Json(json!({"texto":"","respuesta":"","audio":0,"decision":"SIN RESPUESTA","seg":0}));
    }

    a.llamada.lock().unwrap().clear();
    let texto = transcribir(&a, body.to_vec()).await;
    a.emit(json!({"tipo":"stt","texto":texto,"seg":round1(t0.elapsed().as_secs_f64())}));
    let t = limpiar(&texto);
    // si whisper repite palabras ("la, la, la, la") el audio no se entendió: nunca se decide sobre eso
    let t = if repetido(&t) { String::new() } else { t };

    // repaso pendiente para este handy (H04)
    let pendiente = a.repaso.lock().unwrap().clone();
    let (respuesta, decision) = if pendiente.as_deref() == Some(q.quien.as_str()) && !t.is_empty() {
        *a.repaso.lock().unwrap() = None;
        evaluar_repaso(&a, &nombre, &texto).await
    } else {
        let frenada = a.espera.lock().unwrap().get(&q.quien).cloned();
        let tipo = if t.is_empty() { "repetir" }
            else if frenada.is_some() && (t.contains("mientras espero") || t.contains("que hago")) { "espera" }
            else if frenada.is_some() && t.contains("listo") && t.split_whitespace().count() <= 4 { "listo" }
            else { match intencion(&t) { "repetir" if t.contains("gracias") => "gracias", x => x } };
        match tipo {
            "espera" => {
                a.emit(json!({"tipo":"intent","valor":"qué hacer mientras espera","desafios":"H07 · H04"}));
                let d = a.d();
                let rec = d["catalogos"]["maniobras"].as_array().and_then(|ms| ms.iter().find(|m| m["codigo"].as_str() == frenada.as_deref()))
                    .and_then(|m| m["recaudos"].as_str()).filter(|s| !s.trim().is_empty()).unwrap_or("Alejate del lugar, despejá el área y que nadie se acerque.").to_string();
                (format!("{rec} Confirmá con listo. Cambio."), "RECAUDOS")
            }
            "listo" => {
                a.emit(json!({"tipo":"intent","valor":"recaudos confirmados","desafios":"H07"}));
                (String::new(), "CONFIRMADO")
            }
            "gracias" => {
                a.emit(json!({"tipo":"intent","valor":"cierre","desafios":""}));
                ("Acá Centinela. Siempre del otro lado. Cambio y fuera.".to_string(), "FUERA")
            }
            "consulta" => consulta(&a, &q.quien, &nombre, &t, &texto).await,
            "observacion" => observacion(&a, &nombre, &t, &texto).await,
            "cambio" => cambio(&a, &nombre, &t, &texto).await,
            "incidente" => incidente(&a, &nombre, &t, &texto).await,
            _ => {
                a.emit(json!({"tipo":"intent","valor":"no entendido","desafios":""}));
                a.reg.lock().unwrap().repetir += 1;
                ("No te entendí. Repetí nombre y maniobra, cambio.".to_string(), "REPETIR")
            }
        }
    };

    let seg0 = round1(t0.elapsed().as_secs_f64());
    let hechos = std::mem::take(&mut *a.llamada.lock().unwrap());
    a.asentar(json!({"tipo":"llamada","handy":a.persona(&q.quien).map(|p| p["id"].clone()),"quien":nombre,"dijo":texto,"decision":decision,
        "respuesta":respuesta,"segundos":seg0,"detalle":hechos}));
    if respuesta.is_empty() {
        // confirmación del operario: se registra y no se contesta al aire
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

/// Pin 21 del handy simulado: se activa al apretar y se apaga al soltar.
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

/// Transmite como lo haría una persona: espera canal libre (pin 21 en 0 V),
/// pone el pin 17 a masa (PTT), manda el audio por el pin 11 y suelta.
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

/// H07 · H05 · H09 · H10: ¿puede hacer esta maniobra?
async fn consulta(a: &S, k: &str, nombre: &str, t: &str, original: &str) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"consulta de maniobra","desafios":"H07 · H05 · H09 · H10"}));
    a.reg.lock().unwrap().consultas += 1;
    let p = a.persona(k).unwrap_or(Value::Null);
    let d = a.d();
    let man = d["catalogos"]["maniobras"].as_array().unwrap().iter().find(|m| {
        m["claves"].as_array().unwrap().iter().any(|c| t.contains(&norm(c.as_str().unwrap())))
    });
    let Some(man) = man else {
        a.reg.lock().unwrap().repetir += 1;
        return ("No identifiqué la maniobra. Repetí qué querés hacer, cambio.".into(), "REPETIR");
    };
    let cod = man["codigo"].as_str().unwrap_or("");
    let mn = man["nombre"].as_str().unwrap_or(cod);
    // cómo se dice al aire (frase fija del catálogo)
    let fr = man["frase"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(mn);
    let critica = man["critica"].as_bool().unwrap_or(true);
    let donde = lugar(t).unwrap_or_default();
    a.emit(json!({"tipo":"maniobra","valor":mn,"lugar":donde}));

    let ahora = chrono::Local::now().naive_local();
    let hoy = ahora.date();
    let fh = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok();
    let fd = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    let regla = |cod: &str, pregunta: String, ok: Value, res: String| {
        a.emit(json!({"tipo":"regla","desafio":cod,"pregunta":pregunta,"ok":ok,"resultado":res}));
    };
    // cada falla guarda el motivo que se dice por radio; manda la primera
    let mut fallas: Vec<String> = vec![];

    // 1 · Permiso de trabajo (Reglas de Oro SRT · HSG250): activo, con la persona como ejecutante y la maniobra incluida
    let permisos: Vec<&Value> = d["permisos"].as_array().map(|v| v.iter().collect()).unwrap_or_default();
    let mio = |pm: &&Value| pm["ejecutantes"].as_array().map(|e| e.iter().any(|x| x == k)).unwrap_or(false);
    let incluye = |pm: &&Value| pm["maniobras"].as_array().map(|e| e.iter().any(|x| x == cod)).unwrap_or(false);
    let pm = permisos.iter().find(|pm| mio(pm) && incluye(pm) && pm["estado"] == "activo")
        .or_else(|| permisos.iter().find(|pm| mio(pm) && incluye(pm)))
        .copied();
    if man["requiere_permiso"].as_bool().unwrap_or(true) {
        match pm {
            None => {
                let otros: Vec<String> = permisos.iter().filter(|x| mio(x)).filter_map(|x| x["numero"].as_str().map(String::from)).collect();
                regla("H05", format!("¿Tiene permiso activo para {mn}?"), false.into(),
                    if otros.is_empty() { "No · sin permiso".into() } else { format!("No · {} no la incluye", otros.join(", ")) });
                fallas.push(format!("no tenés permiso de trabajo para {fr}"));
            }
            Some(pm) => {
                let num = pm["numero"].as_str().unwrap_or("-");
                let estado = pm["estado"].as_str().unwrap_or("");
                let empezo = fh(pm["desde"].as_str().unwrap_or("")).map(|x| x <= ahora).unwrap_or(false);
                let sigue = fh(pm["hasta"].as_str().unwrap_or("")).map(|x| x > ahora).unwrap_or(false);
                let ok = estado == "activo" && empezo && sigue;
                regla("H05", format!("¿Permiso {num} activo y vigente?"), ok.into(),
                    if estado != "activo" { format!("No · {estado}") } else if !empezo { "No · todavía no rige".into() } else if !sigue { "No · vencido".into() } else { "Sí".into() });
                if estado != "activo" { fallas.push(format!("tu permiso {num} está {estado}")) }
                else if !empezo { fallas.push(format!("tu permiso {num} todavía no rige")) }
                else if !sigue { fallas.push(format!("tu permiso {num} está vencido")) }

                // el permiso es para un lugar: si dijo otro, no lo cubre
                let plugar = pm["lugar"].as_str().unwrap_or("").trim().to_string();
                let en_lugar = donde.is_empty() || norm(&plugar) == norm(&donde);
                regla("H05", format!("¿El permiso es para {}?", if donde.is_empty() { "ese lugar".to_string() } else { donde.clone() }),
                    if donde.is_empty() { "warn".into() } else { en_lugar.into() },
                    if donde.is_empty() { format!("No dijo dónde · permiso: {plugar}") } else if en_lugar { "Sí".into() } else { format!("No · es para {plugar}") });
                if !en_lugar { fallas.push(format!("tu permiso es para {plugar}, no para {donde}")) }

                // espacio confinado y trabajo en caliente: vigía asignado, que no sea el mismo ejecutante (Ficha SRT · OSHA)
                if man["requiere_vigia"].as_bool().unwrap_or(false) {
                    let vk = pm["vigia"].as_str().unwrap_or("");
                    let vn = a.nombre(vk);
                    let ok = !vk.is_empty() && vk != k;
                    regla("H05", "¿Hay vigía asignado?".into(), ok.into(), if ok { format!("Sí · {vn}") } else { "No".into() });
                    if !ok { fallas.push(format!("{fr} necesita vigía y tu permiso no tiene")) }
                }
            }
        }
    }

    // 2 · Capacitación vigente para la maniobra (Ley 19.587 art. 9k · Dto. 351 art. 208 · CCT 644 art. 13)
    let caps = d["catalogos"]["capacitaciones"].as_array().cloned().unwrap_or_default();
    let mut cap_ok = false;
    let mut cap_vencida = String::new();
    for c in p["capacitaciones"].as_array().cloned().unwrap_or_default() {
        let Some(def) = caps.iter().find(|x| x["codigo"] == c["codigo"]) else { continue };
        if !def["habilita"].as_array().map(|h| h.iter().any(|x| x == cod)).unwrap_or(false) { continue }
        let meses = def["vigencia_meses"].as_u64().unwrap_or(12) as u32;
        let vence = fd(c["fecha"].as_str().unwrap_or("")).and_then(|f| f.checked_add_months(chrono::Months::new(meses)));
        if vence.map(|v| v >= hoy).unwrap_or(false) { cap_ok = true } else { cap_vencida = def["nombre"].as_str().unwrap_or("").to_string() }
    }
    regla("H09", format!("¿{nombre} tiene capacitación vigente para {mn}?"), cap_ok.into(),
        if cap_ok { "Sí".into() } else if !cap_vencida.is_empty() { format!("Vencida · {cap_vencida}") } else { "No".into() });
    // sin habilitación es lo primero que se dice: es de la persona, no del papel del día
    if !cap_ok {
        if cap_vencida.is_empty() { fallas.insert(0, format!("tu habilitación no cubre {fr}")) } else { fallas.push(format!("tu habilitación para {fr} está vencida")) }
    }

    // 3 · Apto médico vigente (Ley 19.587 art. 9a · CCT 644 art. 15)
    let apto = fd(p["apto_medico_vence"].as_str().unwrap_or("")).map(|v| v >= hoy).unwrap_or(false);
    regla("H09", "¿Apto médico vigente?".into(), apto.into(), if apto { "Sí".into() } else { "No · vencido".into() });
    if !apto { fallas.push("tu apto médico está vencido".into()) }

    // 4 · Descanso y jornada (LCT art. 197: 12 h entre jornadas · jornada de 12 h, adenda Vaca Muerta)
    let tp = &d["turno"]["personas"][k];
    let inicio = fh(tp["inicio"].as_str().unwrap_or(""));
    let fin_ant = fh(tp["fin_turno_anterior"].as_str().unwrap_or(""));
    if let (Some(i), Some(f)) = (inicio, fin_ant) {
        let desc = (i - f).num_minutes() as f64 / 60.0;
        let ok = desc >= 12.0;
        regla("H10", "¿Descansó 12 h entre jornadas? · LCT 197".into(), ok.into(), format!("{} · {:.0} h", if ok { "Sí" } else { "No" }, desc));
        if !ok { fallas.push(format!("descansaste {:.0} horas, la ley pide 12", desc)) }
    }
    if let Some(i) = inicio {
        let hs = ((ahora - i).num_minutes().max(0) as f64) / 60.0;
        regla("H10", "¿Menos de 12 h en el turno?".into(), if hs > 12.0 { "warn".into() } else { true.into() }, format!("{:.1} h", hs));
    }
    let dia = tp["dia_diagrama"].as_u64().unwrap_or(0);
    let solo = tp["solo"].as_bool().unwrap_or(false);
    regla("H10", "¿Diagrama y compañía?".into(), if dia >= 12 || solo { "warn".into() } else { true.into() },
        format!("Día {dia}{}", if solo { " · solo" } else { " · acompañado" }));
    // criterio del producto (no hay norma general de trabajo solitario): maniobra crítica, nunca solo
    if solo && critica { fallas.push("es una maniobra crítica y estás solo".into()) }

    if fallas.is_empty() {
        a.reg.lock().unwrap().autorizadas += 1;
        a.emit(json!({"tipo":"decision","valor":"AUTORIZAR"}));
        (format!("{nombre}, autorizado {fr}. Seguí el procedimiento y avisá al terminar. Cambio."), "AUTORIZAR")
    } else {
        a.reg.lock().unwrap().frenadas += 1;
        a.emit(json!({"tipo":"decision","valor":"FRENAR"}));
        let motivo = fallas[0].clone();
        let no_hacer = man["no_hacer"].as_str().map(|s| s.trim()).filter(|s| !s.is_empty()).map(|s| format!(" {s}")).unwrap_or_default();
        let resp = format!("{nombre}, frená. {}.{no_hacer} Ya le aviso al supervisor. Cambio.", capital(&motivo));
        a.espera.lock().unwrap().insert(k.to_string(), cod.to_string());
        let a2 = a.clone();
        let (n, o, m, mo, d) = (nombre.to_string(), original.to_string(), mn.to_string(), motivo.clone(), donde.clone());
        tokio::spawn(async move {
            let prompt = format!("Escribí un aviso de WhatsApp para el supervisor, máximo 30 palabras, español rioplatense, sin emojis. \
                Operario: {n}. Pidió por radio: '{o}'. Lugar: {d}. Decisión de las reglas: FRENAR {m}, porque {mo}. Decí quién, qué pidió, qué se decidió y por qué.");
            let msg = ollama(&a2, &prompt, false).await.unwrap_or_else(|| format!("{n} pidió {m} en {d}. Frenado: {mo}."));
            whatsapp(&a2, format!("Centinela · maniobra frenada\n{msg}")).await;
        });
        (resp, "FRENAR")
    }
}

/// H02: observación de campo dictada por radio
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

/// H26: cambio durante la tarea → el supervisor reevalúa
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

/// H27: primer parte ante un incidente, con lo verificado y lo que falta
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

/// H04: repaso antes de la tarea
async fn evaluar_repaso(a: &S, nombre: &str, resp: &str) -> (String, &'static str) {
    a.emit(json!({"tipo":"intent","valor":"respuesta al repaso","desafios":"H04 · H12"}));
    let t = norm(resp);
    let (mut cub, mut fal) = (vec![], vec![]);
    for p in a.d()["repaso"]["puntos"].as_array().unwrap() {
        let txt = p["texto"].as_str().unwrap_or("").to_string();
        let ok = p["claves"].as_array().unwrap().iter().any(|c| t.contains(&norm(c.as_str().unwrap())));
        if ok { cub.push(txt) } else { fal.push(txt) }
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

/// H14: la base transmite un aviso puntual por radio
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

/// H04: la base le hace una pregunta de repaso al handy
async fn repaso(State(a): State<S>, Json(b): Json<Rep>) -> Json<Value> {
    let nombre = a.nombre(&b.quien);
    let pregunta = format!("{nombre}, {} Cambio.", a.d()["repaso"]["pregunta"].as_str().unwrap_or(""));
    *a.repaso.lock().unwrap() = Some(b.quien.clone());
    let id = hablar(&a, &pregunta).await;
    a.emit(json!({"tipo":"intent","valor":"repaso antes de la tarea","desafios":"H04"}));
    let a2 = a.clone();
    let ev = json!({"tipo":"tx","texto":pregunta,"audio":id,"para":b.quien,"decision":"REPASO"});
    tokio::spawn(async move { transmitir(&a2, ev, id).await });
    Json(json!({"ok":true}))
}

// ── Datos de la cuadrilla: formato estándar, validación y edición desde /admin ──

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

async fn datos_get(State(a): State<S>, h: HeaderMap) -> impl IntoResponse {
    if let Err(e) = autorizado(&a, &h) { return e }
    (StatusCode::OK, Json(a.d()))
}

async fn datos_put(State(a): State<S>, h: HeaderMap, Json(nuevo): Json<Value>) -> impl IntoResponse {
    if let Err(e) = autorizado(&a, &h) { return e }
    let errores = validar(&nuevo);
    if !errores.is_empty() {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"ok":false,"errores":errores})));
    }
    let txt = serde_json::to_string_pretty(&nuevo).unwrap();
    if let Err(e) = std::fs::write(&a.archivo, txt) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"ok":false,"errores":[format!("no pude guardar datos.json: {e}")]})));
    }
    *a.datos.write().unwrap() = nuevo;
    a.emit(json!({"tipo":"datos"}));
    (StatusCode::OK, Json(json!({"ok":true})))
}

/// Reglas del formato. Si algo no cumple, no se guarda: la base nunca decide con datos rotos.
fn validar(d: &Value) -> Vec<String> {
    let mut e = vec![];
    let strs = |v: &Value| -> Option<Vec<String>> { v.as_array()?.iter().map(|x| x.as_str().map(String::from)).collect() };
    let fh = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok();
    let fd = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    let txt = |v: &Value| v.as_str().unwrap_or("").trim().to_string();
    let cat = &d["catalogos"];

    // catálogos
    let roles = strs(&cat["roles"]).unwrap_or_default();
    if roles.is_empty() { e.push("Catálogo: falta la lista de roles.".into()) }
    let mut mans = vec![];
    for (i, m) in cat["maniobras"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let c = txt(&m["codigo"]);
        let q = if c.is_empty() { format!("Maniobra {}", i + 1) } else { format!("Maniobra {c}") };
        if c.is_empty() || !c.chars().all(|x| x.is_ascii_uppercase() || x == '_') { e.push(format!("{q}: el código va en MAYÚSCULAS y _ (ej. TRABAJO_CALIENTE).")) }
        if mans.contains(&c) { e.push(format!("{q}: código repetido.")) }
        if txt(&m["nombre"]).is_empty() { e.push(format!("{q}: falta el nombre.")) }
        for b in ["critica", "requiere_permiso", "requiere_vigia"] {
            if !m[b].is_boolean() { e.push(format!("{q}: falta indicar {}.", b.replace('_', " "))) }
        }
        if strs(&m["claves"]).map(|c| c.iter().all(|x| x.trim().is_empty())).unwrap_or(true) { e.push(format!("{q}: necesita al menos una palabra clave.")) }
        mans.push(c);
    }
    if mans.is_empty() { e.push("Catálogo: falta la lista de maniobras.".into()) }
    let mut caps = vec![];
    for (i, c) in cat["capacitaciones"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let k = txt(&c["codigo"]);
        let q = if k.is_empty() { format!("Capacitación {}", i + 1) } else { format!("Capacitación {k}") };
        if k.is_empty() { e.push(format!("{q}: falta el código.")) }
        if caps.contains(&k) { e.push(format!("{q}: código repetido.")) }
        if txt(&c["nombre"]).is_empty() { e.push(format!("{q}: falta el nombre.")) }
        for h in strs(&c["habilita"]).unwrap_or_default() {
            if !mans.contains(&h) { e.push(format!("{q}: habilita \"{h}\", que no es una maniobra cargada.")) }
        }
        if !matches!(c["vigencia_meses"].as_u64(), Some(1..=60)) { e.push(format!("{q}: la vigencia va de 1 a 60 meses.")) }
        caps.push(k);
    }

    // personas
    let mut ids = vec![];
    let ps = d["personas"].as_object().cloned().unwrap_or_default();
    if ps.is_empty() { e.push("Falta la lista de personas.".into()) }
    for (k, p) in &ps {
        let n = txt(&p["nombre"]);
        let q = if n.is_empty() { k.clone() } else { n.clone() };
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') { e.push(format!("{q}: la clave \"{k}\" solo admite minúsculas, números y _.")) }
        if n.is_empty() { e.push(format!("{k}: falta el nombre.")) }
        let id = txt(&p["id"]);
        if id.is_empty() || id.len() > 6 || !id.chars().all(|c| c.is_ascii_digit()) { e.push(format!("{q}: el ID de radio tiene que ser numérico, de 1 a 6 dígitos.")) }
        else if ids.contains(&id) { e.push(format!("{q}: el ID de radio {id} ya lo usa otro handy.")) }
        else { ids.push(id) }
        let rol = txt(&p["rol"]);
        if !roles.contains(&rol) { e.push(format!("{q}: el rol \"{rol}\" no está en el catálogo.")) }
        let dni = txt(&p["dni"]);
        if !dni.is_empty() && !(dni.chars().all(|c| c.is_ascii_digit()) && (7..=8).contains(&dni.len())) { e.push(format!("{q}: el DNI son 7 u 8 números, sin puntos.")) }
        if fd(&txt(&p["apto_medico_vence"])).is_none() { e.push(format!("{q}: falta la fecha de vencimiento del apto médico.")) }
        for c in p["capacitaciones"].as_array().cloned().unwrap_or_default() {
            let cc = txt(&c["codigo"]);
            if !caps.contains(&cc) { e.push(format!("{q}: la capacitación \"{cc}\" no está en el catálogo.")) }
            if fd(&txt(&c["fecha"])).is_none() { e.push(format!("{q}: la capacitación {cc} no tiene una fecha válida.")) }
        }
    }

    // turno
    for (k, t) in d["turno"]["personas"].as_object().cloned().unwrap_or_default() {
        let q = ps.get(&k).map(|p| txt(&p["nombre"])).unwrap_or(k.clone());
        if !ps.contains_key(&k) { e.push(format!("Turno: \"{k}\" no está en personas.")); continue }
        let i = fh(&txt(&t["inicio"]));
        if i.is_none() { e.push(format!("Turno · {q}: falta la hora de inicio.")) }
        let f = txt(&t["fin_turno_anterior"]);
        if !f.is_empty() {
            match (fh(&f), i) {
                (None, _) => e.push(format!("Turno · {q}: el fin del turno anterior no es una fecha y hora válida.")),
                (Some(f), Some(i)) if f > i => e.push(format!("Turno · {q}: el turno anterior no puede terminar después de que empieza este.")),
                _ => {}
            }
        }
        if !matches!(t["dia_diagrama"].as_u64(), Some(1..=28)) { e.push(format!("Turno · {q}: el día de diagrama va de 1 a 28.")) }
        if !t["solo"].is_boolean() { e.push(format!("Turno · {q}: falta indicar si trabaja solo.")) }
    }

    // permisos
    let mut nums = vec![];
    for (i, pm) in d["permisos"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let num = txt(&pm["numero"]);
        let q = if num.is_empty() { format!("Permiso {}", i + 1) } else { format!("Permiso {num}") };
        if num.is_empty() { e.push(format!("{q}: falta el número.")) }
        if nums.contains(&num) { e.push(format!("{q}: número repetido.")) }
        nums.push(num);
        let pms = strs(&pm["maniobras"]).unwrap_or_default();
        if pms.is_empty() { e.push(format!("{q}: tiene que incluir al menos una maniobra.")) }
        for m in &pms { if !mans.contains(m) { e.push(format!("{q}: \"{m}\" no es una maniobra cargada.")) } }
        if txt(&pm["lugar"]).is_empty() { e.push(format!("{q}: falta el lugar.")) }
        else if let Some(ls) = strs(&cat["lugares"]).filter(|l| !l.is_empty()) {
            if !ls.iter().any(|l| norm(l) == norm(&txt(&pm["lugar"]))) { e.push(format!("{q}: el lugar \"{}\" no está en el catálogo de lugares.", txt(&pm["lugar"]))) }
        }
        if txt(&pm["tarea"]).is_empty() { e.push(format!("{q}: falta la descripción de la tarea.")) }
        if txt(&pm["emisor"]).is_empty() { e.push(format!("{q}: falta quién lo emitió y firmó.")) }
        let ej = strs(&pm["ejecutantes"]).unwrap_or_default();
        if ej.is_empty() { e.push(format!("{q}: falta al menos un ejecutante.")) }
        for x in &ej { if !ps.contains_key(x) { e.push(format!("{q}: el ejecutante \"{x}\" no está en personas.")) } }
        let vigia = txt(&pm["vigia"]);
        let pide_vigia = cat["maniobras"].as_array().map(|ms| ms.iter().any(|m| pms.contains(&txt(&m["codigo"])) && m["requiere_vigia"] == true)).unwrap_or(false);
        if pide_vigia && vigia.is_empty() { e.push(format!("{q}: incluye una maniobra que exige vigía y no tiene vigía.")) }
        if !vigia.is_empty() && !ps.contains_key(&vigia) { e.push(format!("{q}: el vigía \"{vigia}\" no está en personas.")) }
        if !vigia.is_empty() && ej.contains(&vigia) { e.push(format!("{q}: el vigía no puede ser también ejecutante.")) }
        match (fh(&txt(&pm["desde"])), fh(&txt(&pm["hasta"]))) {
            (Some(a), Some(b)) if a < b => {}
            (Some(_), Some(_)) => e.push(format!("{q}: \"hasta\" tiene que ser después de \"desde\".")),
            _ => e.push(format!("{q}: \"desde\" y \"hasta\" tienen que ser fechas y horas válidas.")),
        }
        if !["borrador", "activo", "suspendido", "cerrado"].contains(&txt(&pm["estado"]).as_str()) { e.push(format!("{q}: el estado es borrador, activo, suspendido o cerrado.")) }
    }

    let wa = txt(&d["supervisor_whatsapp"]);
    if !wa.is_empty() && !(wa.chars().all(|c| c.is_ascii_digit()) && (10..=15).contains(&wa.len())) {
        e.push("WhatsApp del supervisor: solo números con código de país, sin + ni espacios (ej. 5492991234567).".into())
    }
    if txt(&d["repaso"]["pregunta"]).is_empty() { e.push("Falta la pregunta de repaso.".into()) }
    e
}

/// El supervisor se hace cargo de una maniobra frenada (botón de la consola o su respuesta).
async fn supervisor(State(a): State<S>, Json(b): Json<Rep>) -> Json<Value> {
    if a.espera.lock().unwrap().remove(&b.quien).is_none() {
        return Json(json!({"ok":false,"error":"esa persona no tiene una maniobra frenada"}));
    }
    let nombre = a.nombre(&b.quien);
    let texto = format!("{nombre}, el supervisor va en camino y se encarga él. Vos quedate afuera del área. Cambio.");
    a.asentar(json!({"tipo":"supervisor","quien":nombre,"hecho":"el supervisor se hizo cargo","respuesta":texto}));
    let id = hablar(&a, &texto).await;
    let ev = json!({"tipo":"tx","texto":texto,"audio":id,"para":b.quien,"decision":"SUPERVISOR"});
    let a2 = a.clone();
    tokio::spawn(async move { transmitir(&a2, ev, id).await });
    Json(json!({"ok":true}))
}

#[derive(Deserialize)]
struct Activo { on: bool }

/// Prende o apaga la atención de Centinela (apagado = la radio como es hoy).
async fn activo(State(a): State<S>, Json(b): Json<Activo>) -> Json<Value> {
    a.activo.store(b.on, Ordering::Relaxed);
    a.asentar(json!({"tipo":"centinela","hecho": if b.on {"encendido"} else {"apagado"}}));
    a.emit(json!({"tipo":"activo","on":b.on}));
    Json(json!({"ok":true}))
}

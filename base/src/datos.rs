
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub type PersonaId = String;
pub type Codigo = String;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Datos {
    #[serde(rename = "_nota", default, skip_serializing_if = "String::is_empty")]
    pub nota: String,
    pub catalogos: Catalogos,
    #[serde(default)]
    pub permisos: Vec<Permiso>,
    pub personas: BTreeMap<PersonaId, Persona>,
    pub repaso: Repaso,
    #[serde(default)]
    pub supervisor_whatsapp: String,
    #[serde(default)]
    pub turno: Turno,
}


#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Catalogos {
    #[serde(default)]
    pub capacitaciones: Vec<Capacitacion>,
    #[serde(default)]
    pub lugares: Vec<String>,
    pub maniobras: Vec<Maniobra>,
    #[serde(default)]
    pub pozos: Vec<Pozo>,
    pub puestos: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Maniobra {
    pub codigo: Codigo,
    pub nombre: String,
    #[serde(default)]
    pub regla_iogp: String,
    pub critica: bool,
    pub requiere_permiso: bool,
    pub requiere_vigia: bool,
    pub claves: Vec<String>,
    #[serde(default)]
    pub norma: String,
    #[serde(default)]
    pub frase: String,
    #[serde(default)]
    pub no_hacer: String,
    #[serde(default)]
    pub recaudos: String,
}

impl Maniobra {
    pub fn al_aire(&self) -> &str {
        if self.frase.trim().is_empty() { &self.nombre } else { &self.frase }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capacitacion {
    pub codigo: Codigo,
    pub nombre: String,
    #[serde(default)]
    pub habilita: Vec<Codigo>,
    pub vigencia_meses: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pozo {
    pub alias: String,
    pub area: String,
    pub extraccion: String,
    pub idpozo: String,
    pub lat: f64,
    pub lon: f64,
    pub operadora: String,
    pub sigla: String,
    pub yacimiento: String,
}


#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Persona {
    pub id: String,
    pub nombre: String,
    #[serde(default)]
    pub dni: String,
    pub puesto: String,
    #[serde(default)]
    pub empresa: String,
    #[serde(with = "fecha")]
    pub apto_medico_vence: NaiveDate,
    #[serde(default)]
    pub capacitaciones: Vec<Cursada>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cursada {
    pub codigo: Codigo,
    #[serde(with = "fecha")]
    pub fecha: NaiveDate,
}


#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Turno {
    #[serde(default)]
    pub fecha: String,
    #[serde(default)]
    pub personas: BTreeMap<PersonaId, TurnoPersona>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnoPersona {
    #[serde(with = "fecha_hora")]
    pub inicio: NaiveDateTime,
    #[serde(with = "fecha_hora_opcional", default)]
    pub fin_turno_anterior: Option<NaiveDateTime>,
    pub dia_diagrama: u8,
    pub solo: bool,
}


#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Permiso {
    pub numero: String,
    #[serde(default)]
    pub tipo: String,
    pub maniobras: Vec<Codigo>,
    pub lugar: String,
    pub tarea: String,
    pub emisor: PersonaId,
    pub ejecutantes: Vec<PersonaId>,
    #[serde(with = "texto_opcional", default)]
    pub vigia: Option<PersonaId>,
    #[serde(with = "fecha_hora")]
    pub desde: NaiveDateTime,
    #[serde(with = "fecha_hora")]
    pub hasta: NaiveDateTime,
    pub estado: EstadoPermiso,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EstadoPermiso {
    Borrador,
    Activo,
    Suspendido,
    Cerrado,
}

impl EstadoPermiso {
    pub fn texto(self) -> &'static str {
        match self {
            Self::Borrador => "borrador",
            Self::Activo => "activo",
            Self::Suspendido => "suspendido",
            Self::Cerrado => "cerrado",
        }
    }
}


#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Repaso {
    pub pregunta: String,
    #[serde(default)]
    pub puntos: Vec<PuntoRepaso>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PuntoRepaso {
    pub texto: String,
    pub claves: Vec<String>,
}


impl Datos {
    pub fn desde_json(v: Value) -> Result<Self, Vec<String>> {
        let errores = validar(&v);
        if !errores.is_empty() {
            return Err(errores);
        }
        serde_json::from_value(v).map_err(|e| vec![format!("Formato de datos: {e}")])
    }

    pub fn cargar(archivo: &std::path::Path) -> Result<Self, Vec<String>> {
        let txt = std::fs::read_to_string(archivo).map_err(|e| vec![format!("no pude leer {}: {e}", archivo.display())])?;
        let v = serde_json::from_str(&txt).map_err(|e| vec![format!("{} no es JSON válido: {e}", archivo.display())])?;
        Self::desde_json(v)
    }

    pub fn a_json(&self) -> Value {
        serde_json::to_value(self).expect("Datos siempre se puede pasar a JSON")
    }

    pub fn nombre(&self, k: &str) -> String {
        self.personas.get(k).map(|p| p.nombre.clone()).unwrap_or_else(|| "Operario".into())
    }

    pub fn maniobra_dicha(&self, t: &str) -> Option<&Maniobra> {
        self.catalogos.maniobras.iter().find(|m| m.claves.iter().any(|c| t.contains(&norm(c))))
    }

    pub fn maniobra(&self, codigo: &str) -> Option<&Maniobra> {
        self.catalogos.maniobras.iter().find(|m| m.codigo == codigo)
    }

    pub fn permiso_activo_de(&self, k: &str) -> Option<&Permiso> {
        self.permisos.iter().find(|p| p.estado == EstadoPermiso::Activo && p.ejecutantes.iter().any(|e| e == k))
    }
}

pub fn norm(t: &str) -> String {
    t.to_lowercase().chars().map(|c| match c { 'á'|'à' => 'a', 'é'|'è' => 'e', 'í'|'ì' => 'i', 'ó'|'ò' => 'o', 'ú'|'ü' => 'u', _ => c }).collect()
}

fn validar(d: &Value) -> Vec<String> {
    let mut e = vec![];
    let strs = |v: &Value| -> Option<Vec<String>> { v.as_array()?.iter().map(|x| x.as_str().map(String::from)).collect() };
    let fh = |s: &str| chrono::NaiveDateTime::parse_from_str(s, FECHA_HORA).ok();
    let fd = |s: &str| chrono::NaiveDate::parse_from_str(s, FECHA).ok();
    let txt = |v: &Value| v.as_str().unwrap_or("").trim().to_string();
    let cat = &d["catalogos"];

    let puestos = strs(&cat["puestos"]).unwrap_or_default();
    if puestos.is_empty() { e.push("Catálogo: falta la lista de puestos.".into()) }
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
        let puesto = txt(&p["puesto"]);
        if !puestos.contains(&puesto) { e.push(format!("{q}: el puesto \"{puesto}\" no está en el catálogo.")) }
        let dni = txt(&p["dni"]);
        if !dni.is_empty() && !(dni.chars().all(|c| c.is_ascii_digit()) && (7..=8).contains(&dni.len())) { e.push(format!("{q}: el DNI son 7 u 8 números, sin puntos.")) }
        if fd(&txt(&p["apto_medico_vence"])).is_none() { e.push(format!("{q}: falta la fecha de vencimiento del apto médico.")) }
        for c in p["capacitaciones"].as_array().cloned().unwrap_or_default() {
            let cc = txt(&c["codigo"]);
            if !caps.contains(&cc) { e.push(format!("{q}: la capacitación \"{cc}\" no está en el catálogo.")) }
            if fd(&txt(&c["fecha"])).is_none() { e.push(format!("{q}: la capacitación {cc} no tiene una fecha válida.")) }
        }
    }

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
        let ej = strs(&pm["ejecutantes"]).unwrap_or_default();
        let emisor = txt(&pm["emisor"]);
        if emisor.is_empty() { e.push(format!("{q}: falta quién lo emitió y firmó.")) }
        else if !ps.contains_key(&emisor) { e.push(format!("{q}: quien lo emitió (\"{emisor}\") no está en personas.")) }
        else if ej.contains(&emisor) { e.push(format!("{q}: quien emite el permiso no puede ser ejecutante: nadie se emite un permiso a sí mismo (HSG250 §26).")) }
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


const FECHA: &str = "%Y-%m-%d";
const FECHA_HORA: &str = "%Y-%m-%dT%H:%M";

mod fecha {
    use super::FECHA;
    use chrono::NaiveDate;
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &NaiveDate, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&v.format(FECHA))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveDate, D::Error> {
        let t = String::deserialize(d)?;
        NaiveDate::parse_from_str(t.trim(), FECHA).map_err(|_| D::Error::custom(format!("\"{t}\" no es una fecha (AAAA-MM-DD)")))
    }
}

mod fecha_hora {
    use super::FECHA_HORA;
    use chrono::NaiveDateTime;
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &NaiveDateTime, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&v.format(FECHA_HORA))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveDateTime, D::Error> {
        let t = String::deserialize(d)?;
        NaiveDateTime::parse_from_str(t.trim(), FECHA_HORA).map_err(|_| D::Error::custom(format!("\"{t}\" no es fecha y hora (AAAA-MM-DDTHH:MM)")))
    }
}

mod fecha_hora_opcional {
    use super::FECHA_HORA;
    use chrono::NaiveDateTime;
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<NaiveDateTime>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.collect_str(&v.format(FECHA_HORA)),
            None => s.serialize_str(""),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDateTime>, D::Error> {
        let t = Option::<String>::deserialize(d)?.unwrap_or_default();
        if t.trim().is_empty() {
            return Ok(None);
        }
        NaiveDateTime::parse_from_str(t.trim(), FECHA_HORA).map(Some).map_err(|_| D::Error::custom(format!("\"{t}\" no es fecha y hora (AAAA-MM-DDTHH:MM)")))
    }
}

mod texto_opcional {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v.as_deref().unwrap_or(""))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
        let t = Option::<String>::deserialize(d)?.unwrap_or_default();
        let t = t.trim();
        Ok((!t.is_empty()).then(|| t.to_string()))
    }
}

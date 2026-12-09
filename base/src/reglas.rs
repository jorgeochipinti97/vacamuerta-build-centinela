
use crate::datos::{norm, Datos, EstadoPermiso, Maniobra, Permiso};
use chrono::NaiveDateTime;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Luz {
    Si,
    No,
    Aviso,
}

impl Luz {
    pub fn json(self) -> Value {
        match self {
            Luz::Si => true.into(),
            Luz::No => false.into(),
            Luz::Aviso => "warn".into(),
        }
    }
}

impl From<bool> for Luz {
    fn from(ok: bool) -> Self {
        if ok { Luz::Si } else { Luz::No }
    }
}

#[derive(Clone, Debug)]
pub struct Chequeo {
    pub desafio: &'static str,
    pub pregunta: String,
    pub ok: Luz,
    pub resultado: String,
}

#[derive(Clone, Debug, Default)]
pub struct Veredicto {
    pub chequeos: Vec<Chequeo>,
    pub fallas: Vec<String>,
    pub sin_habilitacion: bool,
    pub supervisor_puede: bool,
}

pub fn evaluar(d: &Datos, k: &str, man: &Maniobra, donde: &str, ahora: NaiveDateTime) -> Veredicto {
    let hoy = ahora.date();
    let p = d.personas.get(k);
    let nombre = d.nombre(k);
    let (cod, mn, fr) = (man.codigo.as_str(), man.nombre.as_str(), man.al_aire());
    let mut v = Veredicto::default();
    let mut regla = |desafio: &'static str, pregunta: String, ok: Luz, resultado: String| {
        v.chequeos.push(Chequeo { desafio, pregunta, ok, resultado });
    };
    let mut fallas: Vec<String> = vec![];

    let mio = |pm: &&Permiso| pm.ejecutantes.iter().any(|x| x == k);
    let incluye = |pm: &&Permiso| pm.maniobras.iter().any(|x| x == cod);
    let pm = d.permisos.iter().find(|pm| mio(pm) && incluye(pm) && pm.estado == EstadoPermiso::Activo)
        .or_else(|| d.permisos.iter().find(|pm| mio(pm) && incluye(pm)));
    if man.requiere_permiso {
        match pm {
            None => {
                let otros: Vec<&str> = d.permisos.iter().filter(mio).map(|x| x.numero.as_str()).collect();
                regla("H05", format!("¿Tiene permiso activo para {mn}?"), Luz::No,
                    if otros.is_empty() { "No · sin permiso".into() } else { format!("No · {} no la incluye", otros.join(", ")) });
                fallas.push(format!("no tenés permiso de trabajo para {fr}"));
            }
            Some(pm) => {
                let num = pm.numero.as_str();
                let estado = pm.estado.texto();
                let activo = pm.estado == EstadoPermiso::Activo;
                let empezo = pm.desde <= ahora;
                let sigue = pm.hasta > ahora;
                regla("H05", format!("¿Permiso {num} activo y vigente?"), (activo && empezo && sigue).into(),
                    if !activo { format!("No · {estado}") } else if !empezo { "No · todavía no rige".into() } else if !sigue { "No · vencido".into() } else { "Sí".into() });
                if !activo { fallas.push(format!("tu permiso {num} está {estado}")) }
                else if !empezo { fallas.push(format!("tu permiso {num} todavía no rige")) }
                else if !sigue { fallas.push(format!("tu permiso {num} está vencido")) }

                let plugar = pm.lugar.trim();
                let en_lugar = donde.is_empty() || norm(plugar) == norm(donde);
                regla("H05", format!("¿El permiso es para {}?", if donde.is_empty() { "ese lugar" } else { donde }),
                    if donde.is_empty() { Luz::Aviso } else { en_lugar.into() },
                    if donde.is_empty() { format!("No dijo dónde · permiso: {plugar}") } else if en_lugar { "Sí".into() } else { format!("No · es para {plugar}") });
                if !en_lugar { fallas.push(format!("tu permiso es para {plugar}, no para {donde}")) }

                if man.requiere_vigia {
                    let vk = pm.vigia.as_deref().unwrap_or("");
                    let ok = !vk.is_empty() && vk != k;
                    regla("H05", "¿Hay vigía asignado?".into(), ok.into(), if ok { format!("Sí · {}", d.nombre(vk)) } else { "No".into() });
                    if !ok { fallas.push(format!("{fr} necesita vigía y tu permiso no tiene")) }
                }
            }
        }
    }

    let mut cap_ok = false;
    let mut cap_vencida = String::new();
    for c in p.map(|p| p.capacitaciones.as_slice()).unwrap_or_default() {
        let Some(def) = d.catalogos.capacitaciones.iter().find(|x| x.codigo == c.codigo) else { continue };
        if !def.habilita.iter().any(|x| x == cod) { continue }
        let vence = c.fecha.checked_add_months(chrono::Months::new(def.vigencia_meses));
        if vence.map(|v| v >= hoy).unwrap_or(false) { cap_ok = true } else { cap_vencida = def.nombre.clone() }
    }
    regla("H09", format!("¿{nombre} tiene capacitación vigente para {mn}?"), cap_ok.into(),
        if cap_ok { "Sí".into() } else if !cap_vencida.is_empty() { format!("Vencida · {cap_vencida}") } else { "No".into() });
    if !cap_ok {
        if cap_vencida.is_empty() { fallas.insert(0, format!("tu habilitación no cubre {fr}")) } else { fallas.push(format!("tu habilitación para {fr} está vencida")) }
    }

    let apto = p.map(|p| p.apto_medico_vence >= hoy).unwrap_or(false);
    regla("H09", "¿Apto médico vigente?".into(), apto.into(), if apto { "Sí".into() } else { "No · vencido".into() });
    if !apto { fallas.push("tu apto médico está vencido".into()) }

    let tp = d.turno.personas.get(k);
    let inicio = tp.map(|t| t.inicio);
    let mut descanso_ok = true;
    if let (Some(i), Some(f)) = (inicio, tp.and_then(|t| t.fin_turno_anterior)) {
        let desc = (i - f).num_minutes() as f64 / 60.0;
        let ok = desc >= 12.0;
        descanso_ok = ok;
        regla("H10", "¿Descansó 12 h entre jornadas? · LCT 197".into(), ok.into(), format!("{} · {:.0} h", if ok { "Sí" } else { "No" }, desc));
        if !ok { fallas.push(format!("descansaste {:.0} horas, la ley pide 12", desc)) }
    }
    if let Some(i) = inicio {
        let hs = ((ahora - i).num_minutes().max(0) as f64) / 60.0;
        regla("H10", "¿Menos de 12 h en el turno?".into(), if hs > 12.0 { Luz::Aviso } else { Luz::Si }, format!("{:.1} h", hs));
    }
    let dia = tp.map(|t| t.dia_diagrama).unwrap_or(0);
    let solo = tp.map(|t| t.solo).unwrap_or(false);
    regla("H10", "¿Diagrama y compañía?".into(), if dia >= 12 || solo { Luz::Aviso } else { Luz::Si },
        format!("Día {dia}{}", if solo { " · solo" } else { " · acompañado" }));
    if solo && man.critica { fallas.push("es una maniobra crítica y estás solo".into()) }

    v.fallas = fallas;
    v.sin_habilitacion = !cap_ok && cap_vencida.is_empty();
    v.supervisor_puede = (cap_ok || v.sin_habilitacion) && apto && descanso_ok;
    v
}

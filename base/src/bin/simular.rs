
use serde_json::{json, Value};
use std::collections::BTreeMap;

const CSV: &str = "datos-publicos/capitulo_iv_pozos.csv";

struct Pozo { sigla: String, idpozo: String, area: String, empresa: String, yacimiento: String, extraccion: String, lat: f64, lon: f64, inicio: String }

fn leer() -> Vec<Pozo> {
    let mut r = csv::Reader::from_path(CSV).expect("falta datos-publicos/capitulo_iv_pozos.csv");
    let h = r.headers().unwrap().clone();
    let col = |n: &str| h.iter().position(|x| x.trim_start_matches('\u{feff}') == n).unwrap_or_else(|| panic!("columna {n}"));
    let (cs, ci, ca, ce, cy, cf, cp, ct, cx, cg, cd) = (col("sigla"), col("idpozo"), col("area"), col("empresa"), col("yacimiento"),
        col("formacion"), col("provincia"), col("tipoestado"), col("tipoextraccion"), col("geojson"), col("adjiv_fecha_fin_term"));
    r.records().filter_map(|x| x.ok()).filter(|x| {
        x[cp].eq_ignore_ascii_case("Neuquén") && x[cf].to_lowercase().contains("vaca muerta") && x[ct] == *"Extracción Efectiva"
    }).filter_map(|x| {
        let g: Value = serde_json::from_str(&x[cg]).ok()?;
        Some(Pozo { sigla: x[cs].into(), idpozo: x[ci].into(), area: x[ca].into(), empresa: x[ce].into(), yacimiento: x[cy].into(),
            extraccion: x[cx].into(), lon: g["coordinates"][0].as_f64()?, lat: g["coordinates"][1].as_f64()?, inicio: x[cd].into() })
    }).collect()
}

fn alias(sigla: &str) -> Option<String> {
    let tramo = sigla.rsplit(['-', '.']).next()?;
    let n: String = tramo.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!n.is_empty()).then(|| format!("pozo {}", n.trim_start_matches('0')))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pozos = leer();
    if args.first().map(|s| s == "areas").unwrap_or(true) {
        let mut c: BTreeMap<(String, String), usize> = BTreeMap::new();
        for p in &pozos { *c.entry((p.area.clone(), p.empresa.clone())).or_default() += 1 }
        let mut v: Vec<_> = c.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        println!("Pozos de Vaca Muerta en extracción efectiva, Neuquén: {}\n", pozos.len());
        for ((a, e), n) in v.iter().take(20) { println!("{n:>5}  {a}  ·  {e}") }
        return;
    }
    let area = &args[0];
    let mut del_area: Vec<&Pozo> = pozos.iter().filter(|p| p.area.eq_ignore_ascii_case(area)).collect();
    if del_area.is_empty() { eprintln!("No hay pozos de Vaca Muerta en extracción en \"{area}\". Probá: simular areas"); std::process::exit(1) }
    del_area.sort_by(|a, b| b.inicio.cmp(&a.inicio));
    let mut elegidos: Vec<(&Pozo, String)> = vec![];
    for p in del_area {
        if let Some(a) = alias(&p.sigla) { if !elegidos.iter().any(|(_, x)| *x == a) { elegidos.push((p, a)) } }
        if elegidos.len() == 6 { break }
    }

    let mut d: Value = serde_json::from_str(&std::fs::read_to_string("datos.json").unwrap()).unwrap();
    let ahora = chrono::Local::now().naive_local();
    let fecha = ahora.date();
    let inicio = ahora - chrono::Duration::hours(1);
    let hh = |x: chrono::NaiveDateTime| x.format("%Y-%m-%dT%H:%M").to_string();
    let f = |dias: i64| (fecha + chrono::Duration::days(dias)).format("%Y-%m-%d").to_string();

    d["catalogos"]["pozos"] = elegidos.iter().map(|(p, a)| json!({"alias":a,"sigla":p.sigla,"idpozo":p.idpozo,"area":p.area,"yacimiento":p.yacimiento,
        "operadora":p.empresa,"extraccion":p.extraccion,"lat":p.lat,"lon":p.lon})).collect();
    let mut lugares: Vec<String> = elegidos.iter().map(|(_, a)| a.clone()).collect();
    lugares.extend(["bateria 1", "tanque 1", "tanque 2"].map(String::from));
    d["catalogos"]["lugares"] = json!(lugares);
    let w = |i: usize| elegidos[i % elegidos.len()].1.clone();

    let cap = |c: &str, dias: i64| json!({"codigo":c,"fecha":f(dias)});
    d["personas"] = json!({
        "martin": {"id":"1042","nombre":"Martín","dni":"","puesto":"ayudante","empresa":"Contratista de ejemplo","apto_medico_vence":f(80),
            "capacitaciones":[cap("INDUCCION",-300)]},
        "juan":   {"id":"1017","nombre":"Juan","dni":"","puesto":"operador","empresa":"Contratista de ejemplo","apto_medico_vence":f(140),
            "capacitaciones":[cap("INDUCCION",-300),cap("LOTO",-230),cap("CONFINADO",-230)]},
        "carlos": {"id":"1033","nombre":"Carlos","dni":"","puesto":"ayudante","empresa":"Contratista de ejemplo","apto_medico_vence":f(40),
            "capacitaciones":[cap("INDUCCION",-300),cap("CONFINADO",-200)]},
        "lucia":  {"id":"1051","nombre":"Lucía","dni":"","puesto":"recorredor","empresa":"Contratista de ejemplo","apto_medico_vence":f(200),
            "capacitaciones":[cap("INDUCCION",-100),cap("LOTO",-380)]},
        "diego":  {"id":"1064","nombre":"Diego","dni":"","puesto":"operador","empresa":"Contratista de ejemplo","apto_medico_vence":f(-5),
            "capacitaciones":[cap("INDUCCION",-100),cap("CALIENTE",-60),cap("LOTO",-60)]},
        "ramiro": {"id":"1078","nombre":"Ramiro","dni":"","puesto":"operador","empresa":"Contratista de ejemplo","apto_medico_vence":f(300),
            "capacitaciones":[cap("INDUCCION",-50),cap("LOTO",-50),cap("CALIENTE",-50)]},
        "pablo":  {"id":"1001","nombre":"Pablo","dni":"","puesto":"company man","empresa":"Operadora de ejemplo","apto_medico_vence":f(250),
            "capacitaciones":[cap("INDUCCION",-90)]}
    });
    let tp = |dia: u64, solo: bool, desc_h: i64| json!({"inicio":hh(inicio),"fin_turno_anterior":hh(inicio - chrono::Duration::hours(desc_h)),"dia_diagrama":dia,"solo":solo});
    d["turno"] = json!({"fecha":f(0),"personas":{
        "martin":tp(13,true,12), "juan":tp(4,false,12), "carlos":tp(4,false,12),
        "lucia":tp(6,true,14), "diego":tp(2,false,13), "ramiro":tp(9,false,13), "pablo":tp(3,false,12)}});
    let pm = |n: &str, tipo: &str, man: &str, lugar: String, tarea: &str, ej: &[&str], vig: &str| json!({"numero":n,"tipo":tipo,"maniobras":[man],
        "lugar":lugar,"tarea":tarea,"emisor":"pablo","ejecutantes":ej,"vigia":vig,"desde":hh(inicio - chrono::Duration::minutes(30)),"hasta":hh(inicio + chrono::Duration::hours(12)),"estado":"activo"});
    d["permisos"] = json!([
        pm("PT-3101","frío","INSPECCION",w(0),"Recorrida de boca de pozo y manifold",&["martin"],""),
        pm("PT-3102","espacio confinado","ESPACIO_CONFINADO","tanque 1".into(),"Limpieza interior de tanque",&["juan"],"carlos"),
        pm("PT-3103","rotura de contención","AISLAMIENTO",w(1),"Despresurizar y cambiar válvula de línea de conducción",&["lucia"],""),
        pm("PT-3104","caliente","TRABAJO_CALIENTE",w(2),"Soldadura en soporte de línea",&["diego"],"ramiro"),
        pm("PT-3105","rotura de contención","AISLAMIENTO",w(3),"Purga de línea para mantenimiento de instrumentos",&["ramiro"],"")
    ]);
    d["_nota"] = json!(format!("Simulación de un turno real. Lugares: pozos reales de {} ({}), Capítulo IV, Secretaría de Energía. \
        Personas, turno y permisos: de ejemplo, generados el {}.", elegidos[0].0.area, elegidos[0].0.empresa, f(0)));
    std::fs::write("datos.json", serde_json::to_string_pretty(&d).unwrap()).unwrap();

    println!("Turno simulado en {} · {}", elegidos[0].0.area, elegidos[0].0.empresa);
    for (p, a) in &elegidos { println!("  {a:<10} {}  ({}, {:.4}, {:.4})", p.sigla, p.extraccion, p.lat, p.lon) }
    println!("\nCasos para probar por radio:");
    println!("  Martín  pide despresurizar {} → FRENAR: no tiene permiso ni capacitación, descansó 9 h y está solo", w(0));
    println!("  Juan    pide entrar al tanque 1  → AUTORIZAR: permiso PT-3102 con vigía Carlos");
    println!("  Lucía   pide despresurizar {} → FRENAR: su capacitación de bloqueo venció", w(1));
    println!("  Diego   pide soldar en {}     → FRENAR: apto médico vencido", w(2));
    println!("  Ramiro  pide purgar {}         → AUTORIZAR", w(3));
    println!("  Ramiro  pide purgar {}         → FRENAR: su permiso es para {}", w(1), w(3));
}

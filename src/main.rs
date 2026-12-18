mod adb;
mod calibracao;
mod fsm;
mod gui;
mod logger;
mod ocr;
mod rotinas;
mod vision;

use adb::Adb;
use calibracao::OpcoesCalibracao;
use fsm::{FLUXO_PRINCIPAL, Motor, Percepcao, carregar_templates_de_rois_com_templates};
use rotinas::mecha::comum::MechaConfig;
use rotinas::{
    ArenaRotina, CampanhaRotina, EsgotoFaccaoRotina, EsgotoRotina, LojasRotina, MechaAgRotina,
    ModoHardRotina, ResultadoRotina, Rotina,
};
use serde_json::json;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const TEMPLATE_SMOKE_PADRAO: &str = "btn_expansao";
const MARGEM_CALIBRACAO_PADRAO: u32 = 20;

/// Pasta base do app: pasta do executavel quando ha recursos ao lado dele
/// (build standalone), ou diretorio atual durante desenvolvimento (`cargo run`).
fn diretorio_base() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("config").is_dir() || dir.join("templates").is_dir() {
                return dir.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

pub(crate) fn rois_padrao() -> PathBuf {
    diretorio_base().join("config/rois.json")
}

pub(crate) fn templates_padrao() -> PathBuf {
    diretorio_base().join("templates")
}

pub(crate) fn gui_config_path() -> PathBuf {
    diretorio_base().join("config/gui.json")
}

pub(crate) fn mecha_config_path() -> PathBuf {
    diretorio_base().join("config/mecha.json")
}

pub(crate) fn escala_config_path() -> PathBuf {
    diretorio_base().join("config/escala.json")
}

fn garantir_config_mecha() -> Result<(), String> {
    let caminho = mecha_config_path();
    if caminho.exists() {
        return Ok(());
    }
    if let Some(parent) = caminho.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("falha criando {}: {e}", parent.display()))?;
    }
    let padrao = json!({
        "minha_conta": "",
        "ataque_medio_1x": rotinas::mecha::comum::ATAQUE_MEDIO_1X_PADRAO,
        "pausa_sem_recurso_s": rotinas::mecha::comum::PAUSA_SEM_RECURSO_S,
    });
    let texto = serde_json::to_string_pretty(&padrao)
        .map_err(|e| format!("falha serializando config/mecha.json: {e}"))?;
    fs::write(&caminho, format!("{texto}\n"))
        .map_err(|e| format!("falha gravando {}: {e}", caminho.display()))
}

fn main() {
    match executar() {
        Ok(0) => {}
        Ok(codigo) => std::process::exit(codigo),
        Err(erro) => {
            crate::logerrln!("erro: {erro}");
            std::process::exit(1);
        }
    }
}

fn executar() -> Result<i32, String> {
    garantir_config_mecha()?;
    vision::iniciar_auto_escala(&escala_config_path());
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            gui::executar_gui()?;
            Ok(0)
        }
        Some("smoke") => smoke(&args[1..]),
        Some("lojas") => executar_lojas(&args[1..]),
        Some("run") => executar_run(&args[1..]),
        Some("calibrar-rois") => executar_calibrar_rois(&args[1..]),
        Some(outro) => Err(format!(
            "subcomando desconhecido: {outro}; uso: TapForceBotRust [smoke|run|lojas|calibrar-rois] ..."
        )),
    }
}

struct Opcoes {
    device: Option<String>,
    rois: PathBuf,
    templates: PathBuf,
    template: Option<String>,
    rotina: Option<String>,
    dry_run: bool,
    max_ciclos: usize,
    margem: u32,
    recortar_png: bool,
    aplicar: bool,
}

fn parse_opcoes(args: &[String]) -> Result<Opcoes, String> {
    let mut opcoes = Opcoes {
        device: env::var("TAPFORCE_DEVICE").ok(),
        rois: rois_padrao(),
        templates: templates_padrao(),
        template: None,
        rotina: None,
        dry_run: false,
        max_ciclos: 0,
        margem: MARGEM_CALIBRACAO_PADRAO,
        recortar_png: false,
        aplicar: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => {
                opcoes.dry_run = true;
                i += 1;
                continue;
            }
            "--recortar-png" => {
                opcoes.recortar_png = true;
                i += 1;
                continue;
            }
            "--aplicar" => {
                opcoes.aplicar = true;
                i += 1;
                continue;
            }
            _ => {}
        }
        let valor = args
            .get(i + 1)
            .ok_or_else(|| format!("falta valor para {}", args[i]))?;
        match args[i].as_str() {
            "--device" => opcoes.device = Some(valor.clone()),
            "--rois" => opcoes.rois = PathBuf::from(valor),
            "--templates" => opcoes.templates = PathBuf::from(valor),
            "--template" => opcoes.template = Some(valor.clone()),
            "--rotina" => opcoes.rotina = Some(valor.clone()),
            "--max-ciclos" => {
                opcoes.max_ciclos = valor
                    .parse::<usize>()
                    .map_err(|_| format!("max-ciclos invalido: {valor}"))?
            }
            "--margem" => {
                opcoes.margem = valor
                    .parse::<u32>()
                    .map_err(|_| format!("margem invalida: {valor}"))?
            }
            outro => return Err(format!("opcao desconhecida: {outro}")),
        }
        i += 2;
    }
    Ok(opcoes)
}

pub(crate) fn carregar_templates(
    rois: &Path,
    templates_root: &Path,
) -> Result<HashMap<String, vision::Template>, String> {
    carregar_templates_de_rois_com_templates(rois, Some(templates_root))
}

fn smoke(args: &[String]) -> Result<i32, String> {
    let opcoes = parse_opcoes(args)?;
    let nome_template = opcoes
        .template
        .unwrap_or_else(|| TEMPLATE_SMOKE_PADRAO.to_string());
    let templates = carregar_templates(&opcoes.rois, &opcoes.templates)?;
    if templates.is_empty() {
        return Err(format!(
            "nenhum template carregado de {}",
            opcoes.rois.display()
        ));
    }
    crate::logln!(
        "config: {} ({} templates)",
        opcoes.rois.display(),
        templates.len()
    );

    let adb = Adb::connect(opcoes.device.as_deref())?;
    crate::logln!("ADB: {}", adb.device());
    let mut percepcao = Percepcao::new(adb, templates);

    let inicio_captura = Instant::now();
    percepcao.capturar()?;
    let ms_captura = inicio_captura.elapsed().as_secs_f64() * 1000.0;
    let png_offset = percepcao.adb.ultimo_png_offset();
    let (fw, fh) = percepcao
        .ultimo_frame()
        .ok_or("sem frame apos captura")?
        .dimensions();
    crate::logln!(
        "frame: {}x{} ({} ms, exec-out, PNG offset {})",
        fw,
        fh,
        format_ms(ms_captura),
        png_offset
    );

    let threshold = percepcao
        .templates
        .get(&nome_template)
        .ok_or_else(|| format!("template nao encontrado em config: {nome_template}"))?
        .threshold;

    let inicio_match = Instant::now();
    let achado = percepcao.detectar(&nome_template, None)?;
    let ms_match = inicio_match.elapsed().as_secs_f64() * 1000.0;
    let m = achado.ok_or_else(|| {
        format!(
            "template '{}' nao encontrado (threshold {}) em {} ms",
            nome_template,
            threshold,
            format_ms(ms_match)
        )
    })?;
    crate::logln!(
        "match: {} em ({}, {}) {}x{} score={:.4} threshold={:.2} ({}) ms",
        nome_template,
        m.x,
        m.y,
        m.w,
        m.h,
        m.score,
        threshold,
        format_ms(ms_match)
    );

    let cx = m.x as i64 + m.w as i64 / 2;
    let cy = m.y as i64 + m.h as i64 / 2;
    if !percepcao.tocar(&nome_template, None)? {
        return Err(format!(
            "tap: template nao encontrado para toque: {nome_template}"
        ));
    }
    crate::logln!("tap: ok em ({cx}, {cy})");
    percepcao.swipe(200, 180, 300, 180, 100)?;
    crate::logln!("swipe: ok (200,180) -> (300,180) 100ms");
    Ok(0)
}

fn executar_lojas(args: &[String]) -> Result<i32, String> {
    let opcoes = parse_opcoes(args)?;
    let templates = carregar_templates(&opcoes.rois, &opcoes.templates)?;
    let adb = Adb::connect(opcoes.device.as_deref())?;
    crate::logln!("ADB: {}", adb.device());
    let mut percepcao = Percepcao::new(adb, templates);
    percepcao.dry_run = opcoes.dry_run;
    let mut rotina = LojasRotina::new("lojas");
    match rotina.executar(&mut percepcao, opcoes.max_ciclos)? {
        ResultadoRotina::Concluida => crate::logln!("resultado: CONCLUIDA"),
        ResultadoRotina::Pulada => crate::logln!("resultado: PULADA"),
        ResultadoRotina::Falha => crate::logln!("resultado: FALHA"),
    }
    Ok(0)
}

pub(crate) fn montar_rotinas() -> HashMap<String, Rotina> {
    montar_rotinas_com(MechaConfig::carregar(&mecha_config_path()))
}

pub(crate) fn montar_rotinas_com(config_mecha: MechaConfig) -> HashMap<String, Rotina> {
    let mut rotinas = HashMap::new();
    rotinas.insert(
        "lojas".to_string(),
        Rotina::Lojas(LojasRotina::new("lojas")),
    );
    rotinas.insert(
        "arena".to_string(),
        Rotina::Arena(ArenaRotina::new("arena")),
    );
    rotinas.insert(
        "campanha".to_string(),
        Rotina::Campanha(CampanhaRotina::new("campanha")),
    );
    rotinas.insert(
        "esgoto".to_string(),
        Rotina::Esgoto(EsgotoRotina::new("esgoto")),
    );
    rotinas.insert(
        "esgoto_faccao".to_string(),
        Rotina::EsgotoFaccao(EsgotoFaccaoRotina::new("esgoto_faccao")),
    );
    rotinas.insert(
        "mecha_ag".to_string(),
        Rotina::MechaAg(MechaAgRotina::new("mecha_ag", config_mecha)),
    );
    rotinas.insert(
        "modo_hard".to_string(),
        Rotina::ModoHard(ModoHardRotina::new("modo_hard")),
    );
    rotinas
}

fn executar_run(args: &[String]) -> Result<i32, String> {
    let opcoes = parse_opcoes(args)?;
    let rotinas = montar_rotinas();
    let ordem: Vec<String> = match opcoes.rotina.as_deref() {
        Some(nome) => {
            if !rotinas.contains_key(nome) {
                let validas: Vec<&str> = rotinas.keys().map(String::as_str).collect();
                return Err(format!("rotina desconhecida: {nome}; validas: {validas:?}"));
            }
            vec![nome.to_string()]
        }
        None => FLUXO_PRINCIPAL.iter().map(|s| (*s).to_string()).collect(),
    };

    let templates = carregar_templates(&opcoes.rois, &opcoes.templates)?;
    let adb = Adb::connect(opcoes.device.as_deref())?;
    crate::logln!("ADB: {}", adb.device());
    let mut percepcao = Percepcao::new(adb, templates);
    percepcao.dry_run = opcoes.dry_run;
    let mut motor = Motor::new(rotinas, ordem, opcoes.max_ciclos);
    let inicio = Instant::now();
    let codigo = motor.executar(&mut percepcao)?;
    crate::logln!(
        "run: exit={} em {} ms (dry_run={})",
        codigo,
        format_ms(inicio.elapsed().as_secs_f64() * 1000.0),
        opcoes.dry_run
    );
    Ok(codigo as i32)
}

fn executar_calibrar_rois(args: &[String]) -> Result<i32, String> {
    let opcoes = parse_opcoes(args)?;
    let templates = carregar_templates(&opcoes.rois, &opcoes.templates)?;
    if templates.is_empty() {
        return Err(format!(
            "nenhum template carregado de {}",
            opcoes.rois.display()
        ));
    }
    let adb = Adb::connect(opcoes.device.as_deref())?;
    crate::logln!("ADB: {}", adb.device());
    let mut percepcao = Percepcao::new(adb, templates);
    percepcao.capturar()?;
    let frame = percepcao.ultimo_frame().ok_or("sem frame apos captura")?;
    let prepared = percepcao.preparado.as_ref().ok_or("sem frame preparado")?;
    let calib = OpcoesCalibracao {
        margem: opcoes.margem,
        recortar_png: opcoes.recortar_png,
        aplicar: opcoes.aplicar,
    };
    calibracao::calibrar(
        frame,
        prepared,
        &opcoes.rois,
        &opcoes.templates,
        &percepcao.templates,
        &calib,
    )?;
    Ok(0)
}

fn format_ms(ms: f64) -> String {
    format!("{ms:.2}")
}

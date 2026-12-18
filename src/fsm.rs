use crate::adb::Adb;
use crate::rotinas::{ResultadoRotina, Rotina};
use crate::vision::{
    Match, PreparedFrame, Roi, Template, detectar_imagem_com_segundo, detectar_preparado,
};
use image::RgbImage;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const FLUXO_PRINCIPAL: [&str; 7] = [
    "lojas",
    "arena",
    "campanha",
    "esgoto",
    "esgoto_faccao",
    "mecha_ag",
    "modo_hard",
];

// Ajuste fino das animacoes do Waydroid/Jogo fica centralizado aqui.
// Tempos iguais aos do fluxo Python (base.py/arena.py/lojas.py).
pub const POLL_ESTABILIZACAO_S: f64 = 0.30;
pub const FOLGA_TOQUE_S: f64 = 0.60;
pub const FOLGA_ESPERA_PADRAO_S: f64 = 0.80;
pub const POLL_BATALHA_S: f64 = 0.50;
pub const SWIPE_DURACAO_MS: i64 = 500;

/// Ordem fixa dos botoes de LUTAR, igual a RotinaBase.FAMILIA_LUTAR no Python.
pub const FAMILIA_LUTAR: [&str; 6] = [
    "btn_lutar_campanha",
    "btn_lutar_hard",
    "btn_lutar_iniciar",
    "btn_lutar_time",
    "btn_lutar",
    "btn_iniciar",
];
pub const TETO_ESTABILIZACAO_CURTO_S: f64 = 1.2;
pub const TETO_ESTABILIZACAO_S: f64 = 1.5;
pub const TETO_ESTABILIZACAO_LONGO_S: f64 = 2.0;

#[allow(dead_code)]
pub const ROIS_PATH_PADRAO: &str = "./config/rois.json";

pub const DESCONHECIDA: &str = "DESCONHECIDA";
pub const HOME: &str = "HOME";
pub const RESULTADO_VITORIA: &str = "RESULTADO_VITORIA";
pub const RESULTADO_DERROTA: &str = "RESULTADO_DERROTA";
pub const MODO_CAMPANHA: &str = "MODO_CAMPANHA";
pub const MODO_ESGOTO: &str = "MODO_ESGOTO";
pub const MODO_ARENA: &str = "MODO_ARENA";
pub const TELA_CAMPANHA: &str = "TELA_CAMPANHA";
pub const TELA_HARD: &str = "TELA_HARD";
pub const TELA_ARENA: &str = "TELA_ARENA";
pub const TELA_ESGOTO: &str = "TELA_ESGOTO";
pub const TELA_EVENTOS_CLUBE: &str = "TELA_EVENTOS_CLUBE";
pub const TELA_MECHA_LOCAIS: &str = "TELA_MECHA_LOCAIS";
pub const TELA_MECHA_CHEFES: &str = "TELA_MECHA_CHEFES";
pub const TELA_MECHA_CHEFE: &str = "TELA_MECHA_CHEFE";
pub const TELA_MECHA_RESUMO: &str = "TELA_MECHA_RESUMO";
pub const TELA_POPUP_MECHA_CHEFE: &str = "TELA_POPUP_MECHA_CHEFE";

pub const PRIORIDADE_TELAS: [&str; 33] = [
    "ancora_vitoria",
    "ancora_vitoria_1",
    "ancora_vitoria_2",
    "ancora_vitoria_3",
    "ancora_derrota",
    "ancora_derrota_1",
    "ancora_derrota_2",
    "ancora_derrota_3",
    "modo_campanha",
    "modo_esgoto",
    "modo_arena",
    "ancora_dificuldade_hard",
    "ancora_campanha",
    "ancora_arena",
    "ancora_esgoto",
    "ancora_selecao_chefoes",
    "ancora_eventos_clube",
    "ancora_mecha_locais",
    "ancora_mecha_chefes",
    "ancora_chefe_detalhe",
    "ancora_resumo_chefe",
    "aba_mecha_locais",
    "aba_mecha_chefes",
    "btn_atualizar_chefes",
    "chefe_ranking_vazio",
    "btn_ataque_gratis",
    "btn_coletar_resumo",
    "popup_chefe_encontrado",
    "popup_chefe_derrotado",
    "home_barra",
    "nav_hub",
    "btn_metas",
    "btn_coleta_afk",
];

fn tela_por_nome(nome: &str) -> Option<&'static str> {
    if nome == "ancora_vitoria" || nome.starts_with(PREFIXO_ANCORA_VITORIA) {
        return Some(RESULTADO_VITORIA);
    }
    if nome == "ancora_derrota" || nome.starts_with(PREFIXO_ANCORA_DERROTA) {
        return Some(RESULTADO_DERROTA);
    }
    Some(match nome {
        "modo_campanha" => MODO_CAMPANHA,
        "modo_esgoto" => MODO_ESGOTO,
        "modo_arena" => MODO_ARENA,
        "ancora_campanha" => TELA_CAMPANHA,
        "ancora_dificuldade_hard" => TELA_HARD,
        "ancora_arena" => TELA_ARENA,
        "ancora_esgoto" => TELA_ESGOTO,
        "ancora_selecao_chefoes" => TELA_HARD,
        "ancora_hard_concluido" => TELA_HARD,
        "ancora_hard_ativo" => TELA_HARD,
        "ancora_eventos_clube" => TELA_EVENTOS_CLUBE,
        "ancora_mecha_locais" => TELA_MECHA_LOCAIS,
        "ancora_mecha_chefes" => TELA_MECHA_CHEFES,
        "ancora_chefe_detalhe" => TELA_MECHA_CHEFE,
        "ancora_resumo_chefe" => TELA_MECHA_RESUMO,
        "aba_mecha_locais" => TELA_MECHA_LOCAIS,
        "aba_mecha_chefes" => TELA_MECHA_CHEFES,
        "btn_atualizar_chefes" => TELA_MECHA_CHEFES,
        "chefe_ranking_vazio" => TELA_MECHA_CHEFE,
        "btn_ataque_gratis" => TELA_MECHA_CHEFE,
        "btn_coletar_resumo" => TELA_MECHA_RESUMO,
        "popup_chefe_encontrado" | "popup_chefe_derrotado" => TELA_POPUP_MECHA_CHEFE,
        "home_barra" => HOME,
        "nav_hub" => HOME,
        "btn_metas" => HOME,
        "btn_coleta_afk" => HOME,
        _ => return None,
    })
}

pub fn resolver_caminho_template(
    caminho: &str,
    raiz_projeto: &Path,
    templates_root: &Path,
) -> PathBuf {
    let normalizado = caminho.replace('\\', "/");
    let sufixo = normalizado
        .split_once("/templates/")
        .map(|(_, s)| s.to_string())
        .or_else(|| normalizado.strip_prefix("templates/").map(str::to_string));
    // Default local ./templates tem prioridade sobre caminhos absolutos antigos.
    if let Some(sufixo) = &sufixo {
        let mut candidato = templates_root.to_path_buf();
        for parte in sufixo.split('/') {
            candidato.push(parte);
        }
        if candidato.exists() {
            return candidato;
        }
    }
    let absoluto = normalizado.starts_with('/')
        || (normalizado.len() > 1 && normalizado.as_bytes()[1] == b':');
    if absoluto {
        let original = PathBuf::from(caminho);
        if original.exists() {
            return original;
        }
        if let Some((_, sufixo)) = normalizado.split_once("/templates/") {
            let mut candidato = raiz_projeto.join("templates");
            for parte in sufixo.split('/') {
                candidato.push(parte);
            }
            if candidato.exists() {
                return candidato;
            }
        }
        return original;
    }
    let candidato = raiz_projeto.join(caminho);
    if candidato.exists() {
        candidato
    } else {
        PathBuf::from(caminho)
    }
}

#[allow(dead_code)]
pub fn carregar_templates_de_rois(rois_path: &Path) -> Result<HashMap<String, Template>, String> {
    carregar_templates_de_rois_com_templates(rois_path, None)
}

pub fn carregar_templates_de_rois_com_templates(
    rois_path: &Path,
    templates_root: Option<&Path>,
) -> Result<HashMap<String, Template>, String> {
    let texto = fs::read_to_string(rois_path)
        .map_err(|e| format!("nao foi possivel ler {}: {e}", rois_path.display()))?;
    let raiz = serde_json::from_str::<Value>(&texto)
        .map_err(|e| format!("JSON invalido em {}: {e}", rois_path.display()))?;
    let raiz_projeto = rois_path
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    let templates_root_default = raiz_projeto.join("templates");
    let templates_root = templates_root.unwrap_or(&templates_root_default);

    let mut templates = HashMap::new();
    let Some(rois) = raiz.get("rois").and_then(Value::as_object) else {
        return Ok(templates);
    };
    for (nome, entrada) in rois {
        let caminho = entrada
            .get("template")
            .and_then(Value::as_str)
            .or_else(|| entrada.get("imagem").and_then(Value::as_str));
        let Some(caminho) = caminho else {
            crate::logerrln!("[fsm] aviso: roi {nome} sem caminho de template");
            continue;
        };
        let caminho = resolver_caminho_template(caminho, raiz_projeto, templates_root);
        let Some(x1) = entrada.get("x1").and_then(Value::as_u64) else {
            crate::logerrln!("[fsm] aviso: roi {nome} com coordenadas invalidas");
            continue;
        };
        let Some(y1) = entrada.get("y1").and_then(Value::as_u64) else {
            continue;
        };
        let Some(x2) = entrada.get("x2").and_then(Value::as_u64) else {
            continue;
        };
        let Some(y2) = entrada.get("y2").and_then(Value::as_u64) else {
            continue;
        };
        let threshold = entrada
            .get("threshold")
            .and_then(Value::as_f64)
            .unwrap_or(0.87) as f32;
        let margem = entrada.get("margem").and_then(Value::as_u64).unwrap_or(0) as u32;
        match Template::carregar(
            nome.clone(),
            &caminho,
            Some(Roi {
                x1: x1 as u32,
                y1: y1 as u32,
                x2: x2 as u32,
                y2: y2 as u32,
            }),
            threshold,
        ) {
            Ok(mut template) => {
                template.margem = margem;
                templates.insert(nome.clone(), template);
            }
            Err(_) => crate::logerrln!(
                "[fsm] aviso: template ausente, ignorado: {nome} ({})",
                caminho.display()
            ),
        }
    }
    Ok(templates)
}

/// Variantes de botao de LUTAR desabilitadas que nunca devem ser tocadas.
const LUTAR_EXCLUIDOS: [&str; 5] = [
    "btn_lutar_desabilitado",
    "btn_luta_desabilitado",
    "btn_lutar_desabilitada",
    "btn_luta_desabilitada",
    "btn_lutar_bloqueado",
];

/// Descobre automaticamente os botoes de LUTAR nos templates: chaves com
/// prefixo `btn_lutar` ou `btn_luta`, exceto variantes desabilitadas.
/// Ordem deterministica: mais especifico (nome mais longo) primeiro, empate
/// por ordem alfabetica.
pub struct BotaoLutar {
    pub candidatos: Vec<String>,
}

impl BotaoLutar {
    pub fn eh_excluido(&self, nome: &str) -> bool {
        eh_lutar_excluido(nome)
    }

    pub fn novo(templates: &HashMap<String, Template>) -> Self {
        let mut candidatos: Vec<String> = templates
            .keys()
            .filter(|nome| {
                (nome.starts_with("btn_lutar") || nome.starts_with("btn_luta"))
                    && !eh_lutar_excluido(nome)
            })
            .cloned()
            .collect();
        candidatos.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        Self { candidatos }
    }
}

pub const PREFIXO_ANCORA_VITORIA: &str = "ancora_vitoria_";
pub const PREFIXO_ANCORA_DERROTA: &str = "ancora_derrota_";

fn ordenar_candidatos(nomes: &mut Vec<String>) {
    nomes.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
}

/// Descobre automaticamente nos templates as ancoras de resultado:
/// `ancora_vitoria_*` (ex.: ancora_vitoria_1..3) e `ancora_derrota_*`.
/// Mantem tambem as chaves legadas exatas `ancora_vitoria`/`ancora_derrota`.
pub struct AncorasResultado {
    pub vitoria: Vec<String>,
    pub derrota: Vec<String>,
}

impl AncorasResultado {
    pub fn novo(templates: &HashMap<String, Template>) -> Self {
        let mut vitoria: Vec<String> = templates
            .keys()
            .filter(|nome| nome.starts_with(PREFIXO_ANCORA_VITORIA) || *nome == "ancora_vitoria")
            .cloned()
            .collect();
        let mut derrota: Vec<String> = templates
            .keys()
            .filter(|nome| nome.starts_with(PREFIXO_ANCORA_DERROTA) || *nome == "ancora_derrota")
            .cloned()
            .collect();
        ordenar_candidatos(&mut vitoria);
        ordenar_candidatos(&mut derrota);
        Self { vitoria, derrota }
    }

    /// Todos os candidatos em ordem deterministica: (nome_template, resultado).
    pub fn candidatos(&self) -> Vec<(String, &'static str)> {
        let mut todos: Vec<(String, &'static str)> = self
            .vitoria
            .iter()
            .map(|nome| (nome.clone(), RESULTADO_VITORIA))
            .chain(
                self.derrota
                    .iter()
                    .map(|nome| (nome.clone(), RESULTADO_DERROTA)),
            )
            .collect();
        todos.sort_by(|(a, _), (b, _)| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        todos
    }
}

/// Escolhe o candidato de maior score; em empate mantem o primeiro da ordem
/// deterministica recebida.
fn escolher_resultado(pontuados: &[(String, &'static str, f32)]) -> Option<(String, String, f32)> {
    let mut melhor: Option<(String, String, f32)> = None;
    for (nome, resultado, score) in pontuados {
        if melhor.as_ref().map_or(true, |(_, _, m)| score > m) {
            melhor = Some(((*resultado).to_string(), nome.clone(), *score));
        }
    }
    melhor
}

/// Avalia as ancoras de resultado num frame preparado, tentando a escala
/// nativa e depois as escalas de fallback (0.94/1.06).
fn detectar_resultado_em_preparado(
    templates: &HashMap<String, Template>,
    ancoras: &AncorasResultado,
    preparado: &PreparedFrame,
) -> Option<(String, String, f32)> {
    let candidatos = ancoras.candidatos();
    let mut pontuados: Vec<(String, &'static str, f32)> = Vec::new();
    for (nome, resultado) in &candidatos {
        let Some(template) = templates.get(nome) else {
            continue;
        };
        if let Some(m) = detectar_preparado(preparado, template) {
            pontuados.push((nome.clone(), resultado, m.score));
        }
    }
    let escolhido = escolher_resultado(&pontuados);
    if let Some((resultado, nome, score)) = &escolhido {
        crate::logln!("[fsm] resultado -> {resultado} via {nome} (score={score:.3})");
    }
    escolhido
}

fn eh_lutar_excluido(nome: &str) -> bool {
    LUTAR_EXCLUIDOS.contains(&nome)
        || nome.contains("desabilitad")
        || nome.contains("bloquead")
        || nome.ends_with("_off")
}

pub struct Percepcao {
    pub adb: Adb,
    pub templates: HashMap<String, Template>,
    pub ultimo_frame: Option<RgbImage>,
    pub preparado: Option<PreparedFrame>,
    pub timeout_poll: f64,
    pub dry_run: bool,
    pub cancelar: Option<Arc<AtomicBool>>,
    pub botao_lutar: BotaoLutar,
    pub ancoras_resultado: AncorasResultado,
}

impl Percepcao {
    pub fn new(adb: Adb, templates: HashMap<String, Template>) -> Self {
        let botao_lutar = BotaoLutar::novo(&templates);
        let ancoras_resultado = AncorasResultado::novo(&templates);
        Self {
            adb,
            templates,
            ultimo_frame: None,
            preparado: None,
            timeout_poll: 0.3,
            dry_run: false,
            cancelar: None,
            botao_lutar,
            ancoras_resultado,
        }
    }

    /// Toca no primeiro botao de LUTAR visivel: `preferidos`, depois
    /// `FAMILIA_LUTAR` (ordem do Python) e por fim candidatos descobertos.
    pub fn lutar(&mut self, preferidos: &[&str]) -> Result<Option<String>, String> {
        self.checar_cancelamento()?;
        let mut ordem: Vec<String> = Vec::new();
        for nome in preferidos {
            if self.templates.contains_key(*nome)
                && !eh_lutar_excluido(nome)
                && !ordem.iter().any(|n| n == nome)
            {
                ordem.push((*nome).to_string());
            }
        }
        for nome in FAMILIA_LUTAR {
            if self.templates.contains_key(nome)
                && !eh_lutar_excluido(nome)
                && !ordem.iter().any(|n| n == nome)
            {
                ordem.push(nome.to_string());
            }
        }
        for nome in &self.botao_lutar.candidatos {
            if !ordem.iter().any(|n| n == nome) {
                ordem.push(nome.clone());
            }
        }
        for nome in ordem {
            self.checar_cancelamento()?;
            let Some(m) = self.detectar(&nome, None)? else {
                continue;
            };
            let cx = m.x as i64 + m.w as i64 / 2;
            let cy = m.y as i64 + m.h as i64 / 2;
            if self.dry_run {
                crate::logln!("[DRY-RUN] TAP SIMULADO {nome} em ({cx}, {cy})");
            } else {
                self.adb.tap(cx, cy)?;
                crate::logln!("TAP {nome} em ({cx}, {cy})");
            }
            crate::logln!("[fsm] lutar -> {nome}");
            return Ok(Some(nome));
        }
        Ok(None)
    }

    /// Avalia todas as ancoras de resultado no frame atual e devolve o
    /// candidato de maior score: (resultado_logico, nome_template, score).
    pub fn detectar_resultado(&mut self) -> Result<Option<(String, String, f32)>, String> {
        self.checar_cancelamento()?;
        // Reaproveita o frame ja capturado pela rotina (como no Python).
        if self.preparado.is_none() {
            self.capturar()?;
        }
        let preparado = self
            .preparado
            .as_ref()
            .ok_or_else(|| "sem frame preparado".to_string())?;
        Ok(detectar_resultado_em_preparado(
            &self.templates,
            &self.ancoras_resultado,
            preparado,
        ))
    }

    fn checar_cancelamento(&self) -> Result<(), String> {
        if self
            .cancelar
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err("cancelado".to_string());
        }
        Ok(())
    }

    pub fn capturar(&mut self) -> Result<(), String> {
        self.checar_cancelamento()?;
        let frame = self.adb.screencap()?;
        self.preparado = Some(PreparedFrame::new(&frame));
        self.ultimo_frame = Some(frame);
        Ok(())
    }

    pub fn ultimo_frame(&self) -> Option<&RgbImage> {
        self.ultimo_frame.as_ref()
    }

    pub fn detectar(
        &mut self,
        nome: &str,
        frame: Option<&RgbImage>,
    ) -> Result<Option<Match>, String> {
        self.checar_cancelamento()?;
        if frame.is_none() && self.ultimo_frame.is_none() {
            self.capturar()?;
        }
        let Some(template) = self.templates.get(nome) else {
            crate::logerrln!("[fsm] template nao carregado: {nome}");
            return Ok(None);
        };
        let usa_ultimo = frame.is_none()
            || self
                .ultimo_frame
                .as_ref()
                .is_some_and(|ultimo| std::ptr::eq(ultimo, frame.unwrap()));
        if usa_ultimo {
            let preparado = self
                .preparado
                .as_ref()
                .ok_or_else(|| "sem frame preparado".to_string())?;
            Ok(detectar_preparado(preparado, template))
        } else {
            let preparado = PreparedFrame::new(frame.unwrap());
            Ok(detectar_preparado(&preparado, template))
        }
    }

    pub fn existe(&mut self, nome: &str, frame: Option<&RgbImage>) -> Result<bool, String> {
        Ok(self.detectar(nome, frame)?.is_some())
    }

    #[allow(dead_code)]
    pub fn score_template(&mut self, nome: &str) -> Result<Option<f32>, String> {
        self.checar_cancelamento()?;
        if self.ultimo_frame.is_none() {
            self.capturar()?;
        }
        let Some(template) = self.templates.get(nome) else {
            return Ok(None);
        };
        let Some(preparado) = self.preparado.as_ref() else {
            return Ok(None);
        };
        let (achado, _) = detectar_imagem_com_segundo(preparado, &template.imagem, template.roi);
        Ok(achado.map(|m| m.score))
    }

    fn tela_atual_com_preparado(&self, preparado: &PreparedFrame) -> String {
        // Igual ao Python: avalia todos os candidatos e vence o MAIOR score
        // acima do threshold (nao o primeiro da lista).
        let mut melhor_tela: Option<String> = None;
        let mut melhor_score = f32::NEG_INFINITY;
        let mut considerar = |nome: &str, tela: &str| {
            let Some(template) = self.templates.get(nome) else {
                return;
            };
            if let Some(m) = detectar_preparado(preparado, template) {
                if m.score > melhor_score {
                    melhor_score = m.score;
                    melhor_tela = Some(tela.to_string());
                }
            }
        };
        for (nome, resultado) in self.ancoras_resultado.candidatos() {
            considerar(&nome, resultado);
        }
        for nome in PRIORIDADE_TELAS {
            if let Some(tela) = tela_por_nome(nome) {
                considerar(nome, tela);
            }
        }
        melhor_tela.unwrap_or_else(|| DESCONHECIDA.to_string())
    }

    pub fn tela_atual(&mut self, frame: Option<&RgbImage>) -> Result<String, String> {
        self.checar_cancelamento()?;
        if frame.is_none() && self.ultimo_frame.is_none() {
            self.capturar()?;
        }
        let usa_ultimo = frame.is_none()
            || self
                .ultimo_frame
                .as_ref()
                .is_some_and(|ultimo| std::ptr::eq(ultimo, frame.unwrap()));
        if usa_ultimo {
            let preparado = self
                .preparado
                .as_ref()
                .ok_or_else(|| "sem frame preparado".to_string())?;
            Ok(self.tela_atual_com_preparado(preparado))
        } else {
            let preparado = PreparedFrame::new(frame.unwrap());
            Ok(self.tela_atual_com_preparado(&preparado))
        }
    }

    pub fn aguardar(&mut self, nomes: &[&str], timeout: f64) -> Result<Option<Match>, String> {
        for nome in nomes {
            if !self.templates.contains_key(*nome) {
                continue;
            }
            let inicio = Instant::now();
            loop {
                self.checar_cancelamento()?;
                self.capturar()?;
                let preparado = self
                    .preparado
                    .as_ref()
                    .ok_or_else(|| "sem frame preparado".to_string())?;
                if let Some(template) = self.templates.get(*nome) {
                    if let Some(m) = detectar_preparado(preparado, template) {
                        return Ok(Some(m));
                    }
                }
                if inicio.elapsed().as_secs_f64() >= timeout {
                    break;
                }
                self.adb.esperar(self.timeout_poll);
            }
        }
        Ok(None)
    }

    pub fn tocar(&mut self, nome: &str, frame: Option<&RgbImage>) -> Result<bool, String> {
        self.checar_cancelamento()?;
        let Some(m) = self.detectar(nome, frame)? else {
            crate::logerrln!("[fsm] nao encontrado para toque: {nome}");
            return Ok(false);
        };
        let cx = m.x as i64 + m.w as i64 / 2;
        let cy = m.y as i64 + m.h as i64 / 2;
        if self.dry_run {
            crate::logln!("[DRY-RUN] TAP SIMULADO {nome} em ({cx}, {cy})");
            return Ok(true);
        }
        self.adb.tap(cx, cy)?;
        crate::logln!("TAP {nome} em ({cx}, {cy})");
        Ok(true)
    }

    pub fn tocar_ponto(&mut self, x: i64, y: i64, rotulo: &str) -> Result<(), String> {
        self.checar_cancelamento()?;
        if self.dry_run {
            crate::logln!("[DRY-RUN] TAP SIMULADO {rotulo} em ({x}, {y})");
            return Ok(());
        }
        self.adb.tap(x, y)?;
        crate::logln!("TAP {rotulo} em ({x}, {y})");
        Ok(())
    }

    pub fn tocar_quando_visivel(&mut self, nome: &str, timeout: f64) -> Result<bool, String> {
        if !self.templates.contains_key(nome) {
            return Ok(false);
        }
        if self.dry_run {
            return self.tocar(nome, None);
        }
        if self.aguardar(&[nome], timeout)?.is_none() {
            crate::logerrln!("[fsm] template nao apareceu em {timeout:.1}s: {nome}");
            return Ok(false);
        }
        self.tocar(nome, None)
    }

    /// Com `esperados`: polling barato apenas nesses templates (sem varrer a
    /// tela inteira). Sem `esperados`: espera fixa como no Python, sem
    /// `tela_atual` em loop (era a causa dos picos de CPU).
    pub fn aguardar_estabilizacao(
        &mut self,
        tela_antes: Option<&str>,
        esperados: &[&str],
        timeout: f64,
    ) -> Result<bool, String> {
        let _ = tela_antes;
        let tem_esperados = esperados
            .iter()
            .any(|nome| self.templates.contains_key(*nome));
        if !tem_esperados {
            self.checar_cancelamento()?;
            self.adb.esperar(timeout.min(FOLGA_ESPERA_PADRAO_S));
            return Ok(true);
        }
        let inicio = Instant::now();
        loop {
            self.checar_cancelamento()?;
            self.adb.esperar(POLL_ESTABILIZACAO_S);
            self.checar_cancelamento()?;
            self.capturar()?;
            for nome in esperados {
                if self.templates.contains_key(*nome) && self.existe(nome, None)? {
                    return Ok(true);
                }
            }
            if inicio.elapsed().as_secs_f64() >= timeout {
                return Ok(false);
            }
        }
    }

    /// Captura a tela atual, toca no template e aguarda o proximo estado.
    #[allow(dead_code)]
    pub fn tocar_e_aguardar(
        &mut self,
        nome: &str,
        esperados: &[&str],
        timeout: f64,
    ) -> Result<bool, String> {
        let tela_antes = self.tela_atual(None)?;
        if !self.tocar(nome, None)? {
            return Ok(false);
        }
        self.aguardar_estabilizacao(Some(&tela_antes), esperados, timeout)?;
        Ok(true)
    }

    pub fn back(&mut self) -> Result<(), String> {
        self.checar_cancelamento()?;
        if self.dry_run {
            crate::logln!("[DRY-RUN] BACK");
            return Ok(());
        }
        self.adb.back()
    }

    pub fn swipe(&mut self, x1: i64, y1: i64, x2: i64, y2: i64, ms: i64) -> Result<(), String> {
        self.checar_cancelamento()?;
        if self.dry_run {
            crate::logln!("[DRY-RUN] SWIPE ({x1},{y1}) -> ({x2},{y2})");
            return Ok(());
        }
        self.adb.swipe(x1, y1, x2, y2, ms)?;
        crate::logln!("SWIPE ({x1},{y1}) -> ({x2},{y2})");
        Ok(())
    }

    fn centro_roi(&self, nome: &str) -> Option<(i64, i64)> {
        let roi = self.templates.get(nome)?.roi?;
        Some((
            (roi.x1 as i64 + roi.x2 as i64) / 2,
            (roi.y1 as i64 + roi.y2 as i64) / 2,
        ))
    }

    fn fechar_popup_sair(&mut self) -> Result<bool, String> {
        if !self.templates.contains_key("btn_cancelar_sair") {
            return Ok(false);
        }
        if self.detectar("btn_cancelar_sair", None)?.is_none() {
            return Ok(false);
        }
        let tela_antes = self.tela_atual(None)?;
        self.tocar("btn_cancelar_sair", None)?;
        self.aguardar_estabilizacao(Some(&tela_antes), &[], TETO_ESTABILIZACAO_CURTO_S)?;
        Ok(true)
    }

    pub fn voltar_home(&mut self, max_passos: usize) -> Result<bool, String> {
        for _ in 0..max_passos {
            self.capturar()?;
            if self.fechar_popup_sair()? {
                continue;
            }

            let tela = self.tela_atual(None)?;
            if tela == HOME {
                return Ok(true);
            }

            if tela == RESULTADO_VITORIA || tela == RESULTADO_DERROTA {
                if self.tocar_quando_visivel("btn_inicio", 2.0)? {
                    continue;
                }
                if self.tocar_quando_visivel("btn_continuar_mecha", 1.5)? {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_LONGO_S)?;
                    continue;
                }
                self.tocar_quando_visivel("btn_continuar", 2.0)?;
                self.tocar_quando_visivel("btn_home_vitoria", 2.0)?;
                continue;
            }

            if tela == TELA_POPUP_MECHA_CHEFE {
                if self.tocar_quando_visivel("btn_continuar_spawn", 2.0)? {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_LONGO_S)?;
                    continue;
                }
            }
            if tela == TELA_MECHA_RESUMO {
                if self.tocar_quando_visivel("btn_coletar_resumo", 2.0)? {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_LONGO_S)?;
                    continue;
                }
            }
            if matches!(
                tela.as_str(),
                TELA_EVENTOS_CLUBE | TELA_MECHA_LOCAIS | TELA_MECHA_CHEFES | TELA_MECHA_CHEFE
            ) {
                if self.tocar_quando_visivel("btn_voltar_geral", 2.0)? {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
                    continue;
                }
                if let Some((cx, cy)) = self.centro_roi("btn_voltar_geral") {
                    self.tocar_ponto(cx, cy, "seta voltar do evento")?;
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
                    continue;
                }
            }

            if matches!(
                tela.as_str(),
                TELA_ARENA | TELA_CAMPANHA | TELA_ESGOTO | TELA_HARD
            ) {
                if self.tocar_quando_visivel("btn_voltar_geral", 2.0)? {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
                    continue;
                }
            }

            if matches!(tela.as_str(), MODO_ARENA | MODO_ESGOTO | MODO_CAMPANHA) {
                if self.tocar_quando_visivel("nav_hub", 1.5)? {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
                    continue;
                }
                if let Some((cx, cy)) = self.centro_roi("nav_hub") {
                    self.tocar_ponto(cx, cy, "aba CENTRAL")?;
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
                    continue;
                }
            }

            if tela == DESCONHECIDA {
                let mut saiu = false;
                for botao in ["btn_inicio", "btn_continuar", "btn_voltar_geral"] {
                    if self.templates.contains_key(botao)
                        && self.tocar_quando_visivel(botao, 1.5)?
                    {
                        saiu = true;
                        break;
                    }
                }
                if saiu {
                    self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
                    continue;
                }
            }

            self.back()?;
            self.aguardar_estabilizacao(Some(&tela), &[], TETO_ESTABILIZACAO_S)?;
        }
        self.adb.esperar(0.4);
        self.capturar()?;
        Ok(self.tela_atual(None)? == HOME)
    }
}

pub struct Motor {
    pub rotinas: HashMap<String, Rotina>,
    pub ordem: Vec<String>,
    pub max_ciclos: usize,
    pub falhas: usize,
    pub desconhecida: bool,
    pub cancelar: Option<Arc<AtomicBool>>,
}

impl Motor {
    pub fn new(rotinas: HashMap<String, Rotina>, ordem: Vec<String>, max_ciclos: usize) -> Self {
        Self {
            rotinas,
            ordem,
            max_ciclos,
            falhas: 0,
            desconhecida: false,
            cancelar: None,
        }
    }

    pub fn definir_cancelamento(&mut self, cancelar: Arc<AtomicBool>) {
        self.cancelar = Some(cancelar);
    }

    fn cancelado(&self) -> bool {
        self.cancelar
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    fn recuperar_desconhecida(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        percepcao.capturar()?;
        if percepcao.fechar_popup_sair()? {
            return Ok(true);
        }
        if percepcao.tela_atual(None)? != DESCONHECIDA {
            return Ok(true);
        }
        if percepcao.voltar_home(6)? {
            return Ok(true);
        }
        Ok(false)
    }

    pub fn executar(&mut self, percepcao: &mut Percepcao) -> Result<usize, String> {
        let ordem: Vec<String> = self
            .ordem
            .iter()
            .filter(|nome| self.rotinas.contains_key(*nome))
            .cloned()
            .collect();

        for nome_rotina in ordem {
            if self.cancelado() {
                crate::logln!("[motor] cancelado antes de {nome_rotina}");
                return Ok(0);
            }
            crate::logln!("[motor] iniciando rotina {nome_rotina}");
            let Some(rotina) = self.rotinas.get(&nome_rotina) else {
                continue;
            };
            match rotina.base().tratar_popup_recompensa(percepcao) {
                Ok(true) => {
                    crate::logln!("[motor] popup de recompensa tratado antes de {nome_rotina}")
                }
                Ok(false) => {}
                Err(exc) => {
                    crate::logerrln!("[motor] falha tratando popup de recompensa: {exc}")
                }
            }

            let inicio_tela = Instant::now();
            let tela = percepcao.tela_atual(None)?;
            crate::logln!(
                "[motor] tela_atual={tela} em {:.2} ms",
                inicio_tela.elapsed().as_secs_f64() * 1000.0
            );
            if tela == DESCONHECIDA && !self.recuperar_desconhecida(percepcao)? {
                if percepcao.dry_run {
                    crate::logln!(
                        "[aviso] dry-run: tela desconhecida antes de {nome_rotina}; seguindo"
                    );
                } else {
                    crate::logerrln!("[motor] tela desconhecida persistente em {nome_rotina}");
                    self.desconhecida = true;
                    return Ok(2);
                }
            }

            let inicio_home = Instant::now();
            let em_home = percepcao.voltar_home(6)?;
            crate::logln!(
                "[motor] voltar_home={em_home} em {:.2} ms",
                inicio_home.elapsed().as_secs_f64() * 1000.0
            );
            if !em_home {
                if percepcao.dry_run {
                    crate::logln!(
                        "[aviso] dry-run: HOME nao confirmada antes de {nome_rotina}; seguindo"
                    );
                } else {
                    crate::logerrln!(
                        "[motor] nao foi possivel voltar para HOME antes de {nome_rotina}"
                    );
                    self.desconhecida = true;
                    return Ok(2);
                }
            }

            let resultado = match self.rotinas.get_mut(&nome_rotina) {
                Some(rotina) => rotina.executar(percepcao, self.max_ciclos),
                None => continue,
            };
            match resultado {
                Ok(resultado) => {
                    crate::logln!("[motor] rotina {nome_rotina} -> {resultado:?}");
                    if resultado == ResultadoRotina::Falha {
                        self.falhas += 1;
                    }
                }
                Err(exc) => {
                    if self.cancelado() || exc == "cancelado" {
                        crate::logln!("[motor] execucao cancelada em {nome_rotina}");
                        return Ok(0);
                    }
                    crate::logerrln!("[motor] excecao na rotina {nome_rotina}: {exc}");
                    self.falhas += 1;
                }
            }
            if self.cancelado() {
                crate::logln!("[motor] cancelado apos {nome_rotina}");
                return Ok(0);
            }
        }

        crate::logln!("=== Resumo da execucao ===");
        crate::logln!("Falhas: {}", self.falhas);
        crate::logln!("Tela desconhecida: {}", self.desconhecida);
        if self.desconhecida || self.falhas > 0 {
            Ok(2)
        } else {
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::{ESCALA_PADRAO, detectar_preparado_com_escalas};

    fn template_fake(nome: &str) -> Template {
        Template {
            nome: nome.to_string(),
            imagem: image::GrayImage::from_pixel(4, 4, image::Luma([100])),
            roi: None,
            margem: 0,
            threshold: 0.9,
        }
    }

    #[test]
    fn botao_lutar_descobre_por_prefixo_exclui_desabilitado_e_ordena() {
        let mut templates = HashMap::new();
        for nome in [
            "btn_lutar",
            "btn_lutar_arena",
            "btn_lutar_oponente_pvp",
            "btn_luta",
            "btn_luta_extra",
            "btn_lutar_desabilitado",
            "btn_lutar_bloqueado",
            "btn_iniciar",
            "nav_lutar",
        ] {
            templates.insert(nome.to_string(), template_fake(nome));
        }
        let botao = BotaoLutar::novo(&templates);
        assert_eq!(
            botao.candidatos,
            vec![
                "btn_lutar_oponente_pvp",
                "btn_lutar_arena",
                "btn_luta_extra",
                "btn_lutar",
                "btn_luta",
            ]
        );
        assert!(!botao.eh_excluido("btn_lutar"));
        assert!(botao.eh_excluido("btn_lutar_desabilitado"));
    }

    #[test]
    fn botao_lutar_preferidos_tem_prioridade() {
        let mut templates = HashMap::new();
        for nome in [
            "btn_lutar",
            "btn_lutar_campanha",
            "btn_lutar_iniciar",
            "btn_lutar_desabilitado",
        ] {
            templates.insert(nome.to_string(), template_fake(nome));
        }
        let botao = BotaoLutar::novo(&templates);
        let mut ordem = Vec::new();
        for nome in ["btn_lutar_campanha", "btn_lutar_iniciar"] {
            if templates.contains_key(nome) && !botao.eh_excluido(nome) {
                ordem.push(nome);
            }
        }
        for nome in &botao.candidatos {
            if !ordem.contains(&nome.as_str()) {
                ordem.push(nome.as_str());
            }
        }
        assert_eq!(ordem[0], "btn_lutar_campanha");
        assert_eq!(ordem[1], "btn_lutar_iniciar");
        assert!(ordem.contains(&"btn_lutar"));
        assert!(!ordem.contains(&"btn_lutar_desabilitado"));
    }

    #[test]
    fn ancoras_resultado_descobre_vitoria_e_derrota_ordenadas() {
        let mut templates = HashMap::new();
        for nome in [
            "ancora_vitoria_1",
            "ancora_vitoria_2",
            "ancora_vitoria_3",
            "ancora_derrota_1",
            "ancora_derrota_2",
            "ancora_derrota_3",
            "ancora_arena",
            "btn_lutar",
        ] {
            templates.insert(nome.to_string(), template_fake(nome));
        }
        let ancoras = AncorasResultado::novo(&templates);
        assert_eq!(
            ancoras.vitoria,
            vec!["ancora_vitoria_1", "ancora_vitoria_2", "ancora_vitoria_3"]
        );
        assert_eq!(
            ancoras.derrota,
            vec!["ancora_derrota_1", "ancora_derrota_2", "ancora_derrota_3"]
        );
        let todos = ancoras.candidatos();
        assert_eq!(todos[0].0, "ancora_derrota_1");
        assert_eq!(todos[0].1, RESULTADO_DERROTA);
        assert!(todos.contains(&("ancora_vitoria_2".to_string(), RESULTADO_VITORIA)));
    }

    #[test]
    fn escolher_resultado_retorna_constantes_e_desempata_por_score() {
        let pontuados = vec![
            ("ancora_vitoria_1".to_string(), RESULTADO_VITORIA, 0.80f32),
            ("ancora_derrota_1".to_string(), RESULTADO_DERROTA, 0.95f32),
        ];
        let (resultado, nome, score) =
            escolher_resultado(&pontuados).expect("deve escolher resultado");
        assert_eq!(resultado, RESULTADO_DERROTA);
        assert_eq!(nome, "ancora_derrota_1");
        assert!((score - 0.95).abs() < 1e-6);

        // Empate mantem a ordem deterministica recebida (primeiro vence).
        let empate = vec![
            ("ancora_vitoria_1".to_string(), RESULTADO_VITORIA, 0.90f32),
            ("ancora_derrota_1".to_string(), RESULTADO_DERROTA, 0.90f32),
        ];
        let (resultado, nome, _) = escolher_resultado(&empate).expect("deve escolher resultado");
        assert_eq!(resultado, RESULTADO_VITORIA);
        assert_eq!(nome, "ancora_vitoria_1");
    }

    #[test]
    fn tela_por_nome_reconhece_ancoras_de_resultado_numeradas() {
        for sufixo in 1..=3 {
            let vitoria = format!("ancora_vitoria_{sufixo}");
            let derrota = format!("ancora_derrota_{sufixo}");
            assert_eq!(tela_por_nome(&vitoria), Some(RESULTADO_VITORIA));
            assert_eq!(tela_por_nome(&derrota), Some(RESULTADO_DERROTA));
        }
        assert_eq!(tela_por_nome("ancora_vitoria"), Some(RESULTADO_VITORIA));
        assert_eq!(tela_por_nome("ancora_derrota"), Some(RESULTADO_DERROTA));
    }

    #[test]
    fn detectar_resultado_encontra_vitoria_1_via_escalas_fallback() {
        use image::imageops::{self, FilterType};
        use image::{GrayImage, Luma};

        let base = GrayImage::from_fn(80, 60, |x, y| {
            Luma([((17 + (x * 13 + y * 29) % 220) as u8)])
        });
        // Frame contem o padrao ampliado em 1.06 (85x64): escala 1.0 falha.
        let escalado = imageops::resize(&base, 85, 64, FilterType::Triangle);
        let mut frame = GrayImage::from_pixel(180, 150, Luma([0]));
        imageops::replace(&mut frame, &escalado, 30, 30);
        let preparado = PreparedFrame::from_gray(frame);

        let mut templates = HashMap::new();
        templates.insert(
            "ancora_vitoria_1".to_string(),
            Template {
                nome: "ancora_vitoria_1".to_string(),
                imagem: base,
                roi: Some(Roi {
                    x1: 0,
                    y1: 0,
                    x2: 180,
                    y2: 150,
                }),
                margem: 0,
                threshold: 0.9,
            },
        );
        let ancoras = AncorasResultado::novo(&templates);
        assert!(
            detectar_preparado_com_escalas(
                &preparado,
                &templates["ancora_vitoria_1"],
                &[ESCALA_PADRAO]
            )
            .is_none()
        );
        let (resultado, nome, score) =
            detectar_resultado_em_preparado(&templates, &ancoras, &preparado)
                .expect("deve encontrar ancora_vitoria_1 via fallback");
        assert_eq!(resultado, RESULTADO_VITORIA);
        assert_eq!(nome, "ancora_vitoria_1");
        assert!(score >= 0.9, "score={score}");
    }

    #[test]
    fn carrega_rois_com_threshold_customizado_e_default() {
        let dir = std::env::temp_dir().join(format!("tapforce_rois_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("templates/botoes")).unwrap();
        let img = image::RgbImage::from_pixel(10, 10, image::Rgb([10, 20, 30]));
        img.save(dir.join("templates/botoes/t.png")).unwrap();
        let rois = format!(
            r#"{{"rois":{{"custom":{{"x1":0,"y1":0,"x2":10,"y2":10,"threshold":0.82,"template":"templates/botoes/t.png"}},"padrao":{{"x1":0,"y1":0,"x2":10,"y2":10,"template":"/templates/botoes/t.png"}}}}}}"#
        );
        let rois_path = dir.join("config").join("rois.json");
        fs::create_dir_all(rois_path.parent().unwrap()).unwrap();
        fs::write(&rois_path, rois).unwrap();

        let templates = carregar_templates_de_rois(&rois_path).unwrap();
        assert_eq!(templates["custom"].threshold, 0.82);
        assert_eq!(templates["padrao"].threshold, 0.87);
        let _ = fs::remove_dir_all(&dir);
    }
}

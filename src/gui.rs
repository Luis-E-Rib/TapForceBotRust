use crate::adb::Adb;
use crate::fsm::{FLUXO_PRINCIPAL, Motor, Percepcao, resolver_caminho_template};
use crate::logger;
use crate::rotinas::mecha::comum::MechaConfig;
use eframe::egui;
use image::RgbImage;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const LOG_MAX: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Desconectado,
    Rodando,
    Parado,
}

impl Status {
    fn texto(self) -> &'static str {
        match self {
            Status::Desconectado => "Desconectado",
            Status::Rodando => "Rodando",
            Status::Parado => "Parado",
        }
    }

    fn cor(self) -> egui::Color32 {
        match self {
            Status::Desconectado => egui::Color32::from_rgb(160, 166, 176),
            Status::Rodando => egui::Color32::from_rgb(88, 196, 128),
            Status::Parado => egui::Color32::from_rgb(230, 190, 80),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Preferencias {
    device: String,
    lojas: bool,
    arena: bool,
    campanha: bool,
    esgoto: bool,
    esgoto_faccao: bool,
    mecha_ag: bool,
    modo_hard: bool,
    minha_conta: String,
    ataque_medio_1x: u64,
    max_ciclos: usize,
    dry_run: bool,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            device: "192.168.240.112:5555".to_string(),
            lojas: true,
            arena: true,
            campanha: true,
            esgoto: true,
            esgoto_faccao: true,
            mecha_ag: false,
            modo_hard: true,
            minha_conta: String::new(),
            ataque_medio_1x: crate::rotinas::mecha::comum::ATAQUE_MEDIO_1X_PADRAO,
            max_ciclos: 0,
            dry_run: false,
        }
    }
}

impl Preferencias {
    fn carregar(caminho: &Path) -> Self {
        let mut prefs = Self::default();
        let Ok(texto) = fs::read_to_string(caminho) else {
            return prefs;
        };
        let Ok(valor) = serde_json::from_str::<Value>(&texto) else {
            return prefs;
        };
        if let Some(device) = valor.get("device").and_then(Value::as_str) {
            prefs.device = device.to_string();
        }
        prefs.lojas = bool_json(&valor, "lojas", prefs.lojas);
        prefs.arena = bool_json(&valor, "arena", prefs.arena);
        prefs.campanha = bool_json(&valor, "campanha", prefs.campanha);
        prefs.esgoto = bool_json(&valor, "esgoto", prefs.esgoto);
        prefs.esgoto_faccao = bool_json(&valor, "esgoto_faccao", prefs.esgoto_faccao);
        prefs.mecha_ag = bool_json(&valor, "mecha_ag", prefs.mecha_ag);
        prefs.modo_hard = bool_json(&valor, "modo_hard", prefs.modo_hard);
        if let Some(conta) = valor.get("minha_conta").and_then(Value::as_str) {
            prefs.minha_conta = conta.to_string();
        }
        if let Some(ataque) = valor.get("ataque_medio_1x").and_then(Value::as_u64) {
            prefs.ataque_medio_1x = ataque;
        }
        prefs.max_ciclos = valor
            .get("max_ciclos")
            .and_then(Value::as_u64)
            .map(|v| v as usize)
            .unwrap_or(prefs.max_ciclos);
        prefs.dry_run = bool_json(&valor, "dry_run", prefs.dry_run);
        prefs
    }

    fn salvar(&self, caminho: &Path) -> Result<(), String> {
        if let Some(parent) = caminho.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("falha criando {}: {e}", parent.display()))?;
        }
        let valor = json!({
            "device": self.device,
            "lojas": self.lojas,
            "arena": self.arena,
            "campanha": self.campanha,
            "esgoto": self.esgoto,
            "esgoto_faccao": self.esgoto_faccao,
            "mecha_ag": self.mecha_ag,
            "modo_hard": self.modo_hard,
            "minha_conta": self.minha_conta,
            "ataque_medio_1x": self.ataque_medio_1x,
            "max_ciclos": self.max_ciclos,
            "dry_run": self.dry_run,
        });
        let texto = serde_json::to_string_pretty(&valor)
            .map_err(|e| format!("falha serializando gui.json: {e}"))?;
        fs::write(caminho, format!("{texto}\n"))
            .map_err(|e| format!("falha gravando {}: {e}", caminho.display()))
    }

    fn rotina_marcada(&self, nome: &str) -> bool {
        match nome {
            "lojas" => self.lojas,
            "arena" => self.arena,
            "campanha" => self.campanha,
            "esgoto" => self.esgoto,
            "esgoto_faccao" => self.esgoto_faccao,
            "mecha_ag" => self.mecha_ag,
            "modo_hard" => self.modo_hard,
            _ => false,
        }
    }

    fn alternar_rotina(&mut self, nome: &str) {
        match nome {
            "lojas" => self.lojas = !self.lojas,
            "arena" => self.arena = !self.arena,
            "campanha" => self.campanha = !self.campanha,
            "esgoto" => self.esgoto = !self.esgoto,
            "esgoto_faccao" => self.esgoto_faccao = !self.esgoto_faccao,
            "mecha_ag" => self.mecha_ag = !self.mecha_ag,
            "modo_hard" => self.modo_hard = !self.modo_hard,
            _ => {}
        }
    }

    fn selecionadas(&self) -> Vec<String> {
        FLUXO_PRINCIPAL
            .iter()
            .filter(|nome| self.rotina_marcada(nome))
            .map(|nome| (*nome).to_string())
            .collect()
    }
}

fn bool_json(valor: &Value, campo: &str, padrao: bool) -> bool {
    valor.get(campo).and_then(Value::as_bool).unwrap_or(padrao)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aba {
    Execucao,
    Mecha,
    Recortar,
}

#[derive(Clone, Copy)]
struct Selecao {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
}

impl Selecao {
    fn normalizada(self) -> (f32, f32, f32, f32) {
        (
            self.x1.min(self.x2),
            self.y1.min(self.y2),
            self.x1.max(self.x2),
            self.y1.max(self.y2),
        )
    }
}

fn carregar_chaves_rois(caminho: &Path) -> Vec<String> {
    let Ok(texto) = fs::read_to_string(caminho) else {
        return Vec::new();
    };
    let Ok(valor) = serde_json::from_str::<Value>(&texto) else {
        return Vec::new();
    };
    let mut chaves: Vec<String> = valor
        .get("rois")
        .and_then(Value::as_object)
        .map(|rois| rois.keys().cloned().collect())
        .unwrap_or_default();
    chaves.sort();
    chaves
}

fn nome_template_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome.len() <= 80
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

struct AppGui {
    prefs: Preferencias,
    prefs_path: PathBuf,
    mecha_config_path: PathBuf,
    logs: Vec<String>,
    log_rx: Option<Receiver<String>>,
    status: Arc<Mutex<Status>>,
    cancelar: Arc<AtomicBool>,
    bot_handle: Option<JoinHandle<()>>,
    rotina_atual: String,
    tela_atual: String,
    aba: Aba,
    rois_path: PathBuf,
    templates_root: PathBuf,
    rois_chaves: Vec<String>,
    roi_selecionada: Option<String>,
    preview_frame: Option<RgbImage>,
    preview_texture: Option<egui::TextureHandle>,
    selecao_inicio: Option<(f32, f32)>,
    selecao: Option<Selecao>,
    novo_nome: String,
}

impl AppGui {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_global_style(estilo_escuro());
        let prefs_path = crate::gui_config_path();
        let mut prefs = Preferencias::carregar(&prefs_path);
        let mecha_config_path = crate::mecha_config_path();
        let mecha_config = MechaConfig::carregar(&mecha_config_path);
        prefs.minha_conta = mecha_config.minha_conta.clone();
        prefs.ataque_medio_1x = mecha_config.ataque_medio_1x;
        let _ = prefs.salvar(&prefs_path);
        let _ = mecha_config.salvar(&mecha_config_path);
        let rois_path = crate::rois_padrao();
        let templates_root = crate::templates_padrao();
        let rois_chaves = carregar_chaves_rois(&rois_path);
        let roi_selecionada = rois_chaves.first().cloned();
        Self {
            prefs,
            prefs_path,
            mecha_config_path,
            logs: Vec::new(),
            log_rx: None,
            status: Arc::new(Mutex::new(Status::Desconectado)),
            cancelar: Arc::new(AtomicBool::new(false)),
            bot_handle: None,
            rotina_atual: "-".to_string(),
            tela_atual: "-".to_string(),
            aba: Aba::Execucao,
            rois_path,
            templates_root,
            rois_chaves,
            roi_selecionada,
            preview_frame: None,
            preview_texture: None,
            selecao_inicio: None,
            selecao: None,
            novo_nome: String::new(),
        }
    }

    fn rodando(&self) -> bool {
        self.bot_handle
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    fn salvar_configs(&mut self) {
        if let Err(erro) = self.prefs.salvar(&self.prefs_path) {
            self.push_log(format!("[erro] {erro}"));
        }
        let mecha = MechaConfig {
            minha_conta: self.prefs.minha_conta.trim().to_string(),
            ataque_medio_1x: self.prefs.ataque_medio_1x,
            ..Default::default()
        };
        if let Err(erro) = mecha.salvar(&self.mecha_config_path) {
            self.push_log(format!("[erro] {erro}"));
        }
    }

    fn push_log(&mut self, linha: String) {
        self.logs.push(linha);
        if self.logs.len() > LOG_MAX {
            let excesso = self.logs.len() - LOG_MAX;
            self.logs.drain(0..excesso);
        }
    }

    fn absorver_linha(&mut self, linha: &str) {
        if let Some(resto) = linha.strip_prefix("[motor] iniciando rotina ") {
            self.rotina_atual = resto.trim().to_string();
        } else if let Some(resto) = linha.strip_prefix("[motor] tela_atual=") {
            if let Some(tela) = resto.split_whitespace().next() {
                self.tela_atual = tela.to_string();
            }
        } else if let Some(resto) = linha.strip_prefix("[motor] rotina ") {
            if let Some((nome, _)) = resto.split_once(" ->") {
                self.rotina_atual = nome.trim().to_string();
            }
        }
    }

    fn drenar_logs(&mut self) {
        let Some(rx) = self.log_rx.as_ref() else {
            return;
        };
        let mut recebidas = Vec::new();
        let mut desconectado = false;
        loop {
            match rx.try_recv() {
                Ok(linha) => recebidas.push(linha),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    desconectado = true;
                    break;
                }
            }
        }
        for linha in recebidas {
            self.absorver_linha(&linha);
            self.push_log(linha);
        }
        if desconectado {
            self.log_rx = None;
        }
    }

    fn verificar_thread(&mut self) {
        if self
            .bot_handle
            .as_ref()
            .is_some_and(|handle| handle.is_finished())
        {
            if let Some(handle) = self.bot_handle.take() {
                let _ = handle.join();
            }
            logger::set_sink(None);
            self.log_rx = None;
            self.rotina_atual = "-".to_string();
            if let Ok(mut status) = self.status.lock() {
                if *status == Status::Rodando {
                    *status = Status::Parado;
                }
            }
        }
    }

    fn testar_conexao(&mut self) {
        let device = self.prefs.device.trim().to_string();
        self.push_log(format!("[gui] testando conexao ADB: {device}"));
        let opcao = if device.is_empty() {
            None
        } else {
            Some(device.as_str())
        };
        match Adb::connect(opcao) {
            Ok(adb) => {
                self.push_log(format!("[gui] conexao OK: {}", adb.device()));
                if !self.rodando() {
                    if let Ok(mut status) = self.status.lock() {
                        *status = Status::Parado;
                    }
                }
            }
            Err(erro) => {
                self.push_log(format!("[erro] falha na conexao ADB: {erro}"));
                if !self.rodando() {
                    if let Ok(mut status) = self.status.lock() {
                        *status = Status::Desconectado;
                    }
                }
            }
        }
    }

    fn iniciar(&mut self) {
        if self.rodando() {
            return;
        }
        let ordem = self.prefs.selecionadas();
        if ordem.is_empty() {
            self.push_log("[gui] nenhuma rotina selecionada".to_string());
            return;
        }
        let device = self.prefs.device.trim().to_string();
        let max_ciclos = self.prefs.max_ciclos;
        let dry_run = self.prefs.dry_run;
        let mecha_config = crate::rotinas::mecha::comum::MechaConfig {
            minha_conta: self.prefs.minha_conta.clone(),
            ataque_medio_1x: self.prefs.ataque_medio_1x,
            ..Default::default()
        };
        let rois = crate::rois_padrao();
        let templates_root = crate::templates_padrao();
        let cancelar = Arc::new(AtomicBool::new(false));
        self.cancelar = cancelar.clone();
        let status = self.status.clone();
        if let Ok(mut guard) = status.lock() {
            *guard = Status::Rodando;
        }
        let (tx, rx) = mpsc::channel();
        logger::set_sink(Some(tx));
        self.log_rx = Some(rx);
        self.rotina_atual = "-".to_string();
        self.tela_atual = "-".to_string();
        self.bot_handle = Some(thread::spawn(move || {
            crate::logln!("[gui] iniciando execucao (dry_run={dry_run}, max_ciclos={max_ciclos})");
            let templates = match crate::carregar_templates(&rois, &templates_root) {
                Ok(t) => t,
                Err(erro) => {
                    crate::logerrln!("[erro] {erro}");
                    if let Ok(mut guard) = status.lock() {
                        *guard = Status::Parado;
                    }
                    return;
                }
            };
            let opcao_device = if device.is_empty() {
                None
            } else {
                Some(device.as_str())
            };
            let adb = match Adb::connect(opcao_device) {
                Ok(adb) => adb,
                Err(erro) => {
                    crate::logerrln!("[erro] falha ADB: {erro}");
                    if let Ok(mut guard) = status.lock() {
                        *guard = Status::Desconectado;
                    }
                    return;
                }
            };
            crate::logln!("ADB: {}", adb.device());
            let mut percepcao = Percepcao::new(adb, templates);
            percepcao.dry_run = dry_run;
            percepcao.cancelar = Some(cancelar.clone());
            let rotinas = crate::montar_rotinas_com(mecha_config);
            let mut motor = Motor::new(rotinas, ordem, max_ciclos);
            motor.definir_cancelamento(cancelar.clone());
            match motor.executar(&mut percepcao) {
                Ok(codigo) => crate::logln!("[gui] execucao concluida (exit={codigo})"),
                Err(erro) if erro == "cancelado" || cancelar.load(Ordering::Relaxed) => {
                    crate::logln!("[gui] execucao cancelada");
                }
                Err(erro) => crate::logerrln!("[erro] {erro}"),
            }
            if let Ok(mut guard) = status.lock() {
                *guard = Status::Parado;
            }
        }));
    }

    fn parar(&mut self) {
        if self.rodando() {
            self.cancelar.store(true, Ordering::Relaxed);
            self.push_log("[gui] parada solicitada; aguardando passo atual...".to_string());
        }
    }

    fn capturar_tela_recorte(&mut self, ctx: &egui::Context) {
        let device = self.prefs.device.trim().to_string();
        let opcao = if device.is_empty() {
            None
        } else {
            Some(device.as_str())
        };
        let mut adb = match Adb::connect(opcao) {
            Ok(adb) => adb,
            Err(erro) => {
                self.push_log(format!("[erro] falha ADB: {erro}"));
                return;
            }
        };
        match adb.screencap() {
            Ok(frame) => {
                let (w, h) = frame.dimensions();
                let color =
                    egui::ColorImage::from_rgb([w as usize, h as usize], frame.as_raw().as_slice());
                let textura =
                    ctx.load_texture("recorte_preview", color, egui::TextureOptions::LINEAR);
                self.preview_frame = Some(frame);
                self.preview_texture = Some(textura);
                self.selecao_inicio = None;
                self.selecao = None;
                self.push_log(format!("[gui] tela capturada para recorte: {w}x{h}"));
            }
            Err(erro) => self.push_log(format!("[erro] falha capturando tela: {erro}")),
        }
    }

    fn selecao_em_pixels(
        &self,
        selecao: Selecao,
        fw: u32,
        fh: u32,
    ) -> Option<(u32, u32, u32, u32)> {
        let (x1, y1, x2, y2) = selecao.normalizada();
        let px1 = x1.floor().clamp(0.0, fw as f32) as u32;
        let py1 = y1.floor().clamp(0.0, fh as f32) as u32;
        let px2 = x2.ceil().clamp(0.0, fw as f32) as u32;
        let py2 = y2.ceil().clamp(0.0, fh as f32) as u32;
        (px2 > px1 && py2 > py1).then_some((px1, py1, px2, py2))
    }

    fn salvar_recorte(&mut self) {
        let Some(chave) = self.roi_selecionada.clone() else {
            self.push_log("[erro] nenhuma chave selecionada".to_string());
            return;
        };
        let Some(frame) = self.preview_frame.clone() else {
            self.push_log("[erro] capture a tela antes de salvar o recorte".to_string());
            return;
        };
        let Some(selecao) = self.selecao else {
            self.push_log("[erro] selecione uma area na imagem antes de salvar".to_string());
            return;
        };
        let (fw, fh) = frame.dimensions();
        let Some((x1, y1, x2, y2)) = self.selecao_em_pixels(selecao, fw, fh) else {
            self.push_log("[erro] selecao vazia".to_string());
            return;
        };

        let Ok(texto) = fs::read_to_string(&self.rois_path) else {
            self.push_log(format!(
                "[erro] nao foi possivel ler {}",
                self.rois_path.display()
            ));
            return;
        };
        let Ok(mut raiz) = serde_json::from_str::<Value>(&texto) else {
            self.push_log("[erro] config/rois.json invalido".to_string());
            return;
        };
        let Some(caminho_str) = raiz
            .get("rois")
            .and_then(|r| r.get(&chave))
            .and_then(|e| {
                e.get("template")
                    .and_then(Value::as_str)
                    .or_else(|| e.get("imagem").and_then(Value::as_str))
            })
            .map(str::to_string)
        else {
            self.push_log(format!("[erro] chave sem PNG em rois.json: {chave}"));
            return;
        };
        let raiz_projeto = self
            .rois_path
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."));
        let caminho = resolver_caminho_template(&caminho_str, raiz_projeto, &self.templates_root);
        let root_canon =
            fs::canonicalize(&self.templates_root).unwrap_or_else(|_| self.templates_root.clone());
        let caminho_canon = fs::canonicalize(&caminho).unwrap_or_else(|_| caminho.clone());
        if !caminho_canon.starts_with(&root_canon) {
            self.push_log(format!(
                "[erro] recorte bloqueado: caminho fora de templates/: {}",
                caminho.display()
            ));
            return;
        }

        let recorte = image::imageops::crop_imm(&frame, x1, y1, x2 - x1, y2 - y1).to_image();
        if let Err(erro) = recorte.save(&caminho) {
            self.push_log(format!(
                "[erro] falha gravando PNG {}: {erro}",
                caminho.display()
            ));
            return;
        }

        let margem = 20u32;
        let rx1 = x1.saturating_sub(margem);
        let ry1 = y1.saturating_sub(margem);
        let rx2 = (x2 + margem).min(fw);
        let ry2 = (y2 + margem).min(fh);
        if let Some(entrada) = raiz
            .get_mut("rois")
            .and_then(Value::as_object_mut)
            .and_then(|rois| rois.get_mut(&chave))
            .and_then(Value::as_object_mut)
        {
            entrada.insert("x1".to_string(), Value::from(rx1));
            entrada.insert("y1".to_string(), Value::from(ry1));
            entrada.insert("x2".to_string(), Value::from(rx2));
            entrada.insert("y2".to_string(), Value::from(ry2));
        }
        let Ok(json) = serde_json::to_string_pretty(&raiz) else {
            self.push_log("[erro] falha serializando rois.json".to_string());
            return;
        };
        if let Err(erro) = fs::write(&self.rois_path, format!("{json}\n")) {
            self.push_log(format!(
                "[erro] falha gravando {}: {erro}",
                self.rois_path.display()
            ));
            return;
        }
        self.rois_chaves = carregar_chaves_rois(&self.rois_path);
        self.push_log(format!(
            "[gui] recorte salvo: {chave} PNG {}x{} em {} | ROI ({},{})-({},{})",
            x2 - x1,
            y2 - y1,
            caminho.display(),
            rx1,
            ry1,
            rx2,
            ry2
        ));
    }

    fn criar_recorte(&mut self, nome: &str) {
        let nome = nome.trim();
        if !nome_template_valido(nome) {
            self.push_log("[erro] nome invalido: use letras, numeros, _ e -".to_string());
            return;
        }
        let Some(frame) = self.preview_frame.clone() else {
            self.push_log("[erro] capture a tela antes de criar o recorte".to_string());
            return;
        };
        let Some(selecao) = self.selecao else {
            self.push_log("[erro] selecione uma area na imagem antes de criar".to_string());
            return;
        };
        let (fw, fh) = frame.dimensions();
        let Some((x1, y1, x2, y2)) = self.selecao_em_pixels(selecao, fw, fh) else {
            self.push_log("[erro] selecao vazia".to_string());
            return;
        };
        let Ok(texto) = fs::read_to_string(&self.rois_path) else {
            self.push_log(format!(
                "[erro] nao foi possivel ler {}",
                self.rois_path.display()
            ));
            return;
        };
        let Ok(mut raiz) = serde_json::from_str::<Value>(&texto) else {
            self.push_log("[erro] config/rois.json invalido".to_string());
            return;
        };
        let Some(rois) = raiz.get_mut("rois").and_then(Value::as_object_mut) else {
            self.push_log("[erro] config/rois.json sem objeto 'rois'".to_string());
            return;
        };
        if rois.contains_key(nome) {
            self.push_log(format!("[erro] chave ja existe em rois.json: {nome}"));
            return;
        }

        let dir_telas = self.templates_root.join("telas");
        if let Err(erro) = fs::create_dir_all(&dir_telas) {
            self.push_log(format!(
                "[erro] falha criando {}: {erro}",
                dir_telas.display()
            ));
            return;
        }
        let caminho = dir_telas.join(format!("{nome}.png"));
        let root_canon =
            fs::canonicalize(&self.templates_root).unwrap_or_else(|_| self.templates_root.clone());
        let dir_canon = fs::canonicalize(&dir_telas).unwrap_or_else(|_| dir_telas.clone());
        if !dir_canon.starts_with(&root_canon) {
            self.push_log(format!(
                "[erro] criacao bloqueada: caminho fora de templates/: {}",
                caminho.display()
            ));
            return;
        }

        let recorte = image::imageops::crop_imm(&frame, x1, y1, x2 - x1, y2 - y1).to_image();
        if let Err(erro) = recorte.save(&caminho) {
            self.push_log(format!(
                "[erro] falha gravando PNG {}: {erro}",
                caminho.display()
            ));
            return;
        }

        let margem = 20u32;
        let rx1 = x1.saturating_sub(margem);
        let ry1 = y1.saturating_sub(margem);
        let rx2 = (x2 + margem).min(fw);
        let ry2 = (y2 + margem).min(fh);
        let relativo = format!("templates/telas/{nome}.png");
        rois.insert(
            nome.to_string(),
            json!({
                "imagem": relativo,
                "template": relativo,
                "x1": rx1,
                "y1": ry1,
                "x2": rx2,
                "y2": ry2,
            }),
        );
        let Ok(json) = serde_json::to_string_pretty(&raiz) else {
            self.push_log("[erro] falha serializando rois.json".to_string());
            return;
        };
        if let Err(erro) = fs::write(&self.rois_path, format!("{json}\n")) {
            self.push_log(format!(
                "[erro] falha gravando {}: {erro}",
                self.rois_path.display()
            ));
            return;
        }
        self.rois_chaves = carregar_chaves_rois(&self.rois_path);
        self.roi_selecionada = Some(nome.to_string());
        self.novo_nome.clear();
        self.push_log(format!(
            "[gui] nova chave criada: {nome} PNG {}x{} em {} | ROI ({},{})-({},{})",
            x2 - x1,
            y2 - y1,
            caminho.display(),
            rx1,
            ry1,
            rx2,
            ry2
        ));
    }

    fn ui_aba_execucao(&mut self, ui: &mut egui::Ui) {
        let rodando = self.rodando();
        let mut prefs = self.prefs.clone();
        let logs = &self.logs;
        let rotina_atual = self.rotina_atual.clone();
        let tela_atual = self.tela_atual.clone();
        let mut iniciar = false;
        let mut parar = false;
        let mut limpar_log = false;

        ui.label(egui::RichText::new("Rotinas").strong());
        ui.add_space(4.0);
        egui::Grid::new("rotinas_grid")
            .num_columns(3)
            .spacing([28.0, 8.0])
            .show(ui, |ui| {
                for (indice, nome) in FLUXO_PRINCIPAL.iter().enumerate() {
                    let mut marcado = prefs.rotina_marcada(nome);
                    if ui.checkbox(&mut marcado, *nome).changed() {
                        prefs.alternar_rotina(nome);
                    }
                    if indice % 3 == 2 {
                        ui.end_row();
                    }
                }
                if FLUXO_PRINCIPAL.len() % 3 != 0 {
                    ui.end_row();
                }
            });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Max ciclos (0 = sem limite):");
            ui.add(
                egui::DragValue::new(&mut prefs.max_ciclos)
                    .range(0..=9999)
                    .speed(1.0),
            );
            ui.add_space(14.0);
            ui.checkbox(&mut prefs.dry_run, "Dry-run");
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!rodando, egui::Button::new("Iniciar"))
                .clicked()
            {
                iniciar = true;
            }
            if ui
                .add_enabled(rodando, egui::Button::new("Parar"))
                .clicked()
            {
                parar = true;
            }
            if rodando {
                ui.spinner();
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(format!("Rotina atual: {rotina_atual}"));
            ui.separator();
            ui.label(format!("Tela atual: {tela_atual}"));
        });

        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Log").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Limpar").clicked() {
                    limpar_log = true;
                }
            });
        });

        let altura = (ui.available_height() - 8.0).max(140.0);
        egui::ScrollArea::vertical()
            .id_salt("log_scroll")
            .stick_to_bottom(true)
            .max_height(altura)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if logs.is_empty() {
                    ui.label(
                        egui::RichText::new("Sem logs.")
                            .italics()
                            .color(egui::Color32::from_gray(130)),
                    );
                } else {
                    for linha in logs {
                        ui.monospace(linha);
                    }
                }
            });

        if prefs != self.prefs {
            self.prefs = prefs;
            self.salvar_configs();
        }
        if iniciar {
            self.iniciar();
        }
        if parar {
            self.parar();
        }
        if limpar_log {
            self.logs.clear();
        }
    }

    fn ui_aba_mecha(&mut self, ui: &mut egui::Ui) {
        let mut prefs = self.prefs.clone();
        ui.label(egui::RichText::new("Mecha Ataque Grátis (mecha_ag)").strong());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Meu nick:");
            ui.add_sized(
                [240.0, 26.0],
                egui::TextEdit::singleline(&mut prefs.minha_conta).hint_text("ex.: GDZINN"),
            );
        });
        ui.label(
            egui::RichText::new(
                "Conta usada para identificar chefes próprios em \"Achado por: <nick>\".",
            )
            .color(egui::Color32::from_gray(150)),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Ataque médio 1x:");
            ui.add(
                egui::DragValue::new(&mut prefs.ataque_medio_1x)
                    .range(0..=u64::MAX)
                    .speed(1_000_000.0),
            );
        });
        ui.label(
            egui::RichText::new("Salvo para ser usado depois na rotina mecha_progressao.")
                .color(egui::Color32::from_gray(150)),
        );
        if prefs != self.prefs {
            self.prefs = prefs;
            self.salvar_configs();
        }
    }

    fn ui_aba_recortar(&mut self, ui: &mut egui::Ui) {
        let chaves = self.rois_chaves.clone();
        let mut selecionada = self.roi_selecionada.clone();
        let mut capturar = false;
        let mut salvar = false;
        let mut criar = false;
        let mut novo_nome = self.novo_nome.clone();

        ui.horizontal(|ui| {
            ui.label("Chave:");
            let texto = selecionada
                .clone()
                .unwrap_or_else(|| "(nenhuma chave)".to_string());
            egui::ComboBox::from_id_salt("rois_combo")
                .selected_text(texto)
                .show_ui(ui, |ui| {
                    for chave in &chaves {
                        ui.selectable_value(&mut selecionada, Some(chave.clone()), chave);
                    }
                });
        });
        if selecionada != self.roi_selecionada {
            self.roi_selecionada = selecionada;
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Novo nome:");
            ui.add_sized(
                [180.0, 26.0],
                egui::TextEdit::singleline(&mut novo_nome).hint_text("ex.: ancora_vitoria_2"),
            );
            let pode_criar = self.preview_frame.is_some()
                && self.selecao.is_some()
                && nome_template_valido(novo_nome.trim());
            if ui
                .add_enabled(pode_criar, egui::Button::new("Criar"))
                .clicked()
            {
                criar = true;
            }
        });
        self.novo_nome = novo_nome.clone();

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Capturar tela").clicked() {
                capturar = true;
            }
            let pode_salvar = self.preview_frame.is_some()
                && self.selecao.is_some()
                && self.roi_selecionada.is_some();
            if ui
                .add_enabled(pode_salvar, egui::Button::new("Salvar recorte"))
                .clicked()
            {
                salvar = true;
            }
        });

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Arraste sobre a imagem para selecionar o recorte.")
                .color(egui::Color32::from_gray(150)),
        );
        ui.add_space(4.0);

        let (fw, fh) = self
            .preview_frame
            .as_ref()
            .map(|f| f.dimensions())
            .unwrap_or((720, 1280));
        let largura_preview = 300.0f32.min(ui.available_width().max(100.0));
        let altura_preview = largura_preview * (fh as f32 / fw as f32);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(largura_preview, altura_preview),
            egui::Sense::click_and_drag(),
        );

        let mapear = |pos: egui::Pos2| -> (f32, f32) {
            let rx = ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
            let ry = ((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
            (rx * fw as f32, ry * fh as f32)
        };

        if self.preview_frame.is_some() {
            if response.drag_started() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let (fx, fy) = mapear(pos);
                    self.selecao_inicio = Some((fx, fy));
                    self.selecao = Some(Selecao {
                        x1: fx,
                        y1: fy,
                        x2: fx,
                        y2: fy,
                    });
                }
            }
            if response.dragged() {
                if let (Some((sx, sy)), Some(pos)) =
                    (self.selecao_inicio, response.interact_pointer_pos())
                {
                    let (fx, fy) = mapear(pos);
                    self.selecao = Some(Selecao {
                        x1: sx,
                        y1: sy,
                        x2: fx,
                        y2: fy,
                    });
                }
            }
            if response.drag_stopped() {
                self.selecao_inicio = None;
                if let Some(sel) = self.selecao {
                    let (x1, y1, x2, y2) = sel.normalizada();
                    if x2 - x1 < 2.0 || y2 - y1 < 2.0 {
                        self.selecao = None;
                    }
                }
            }
        }

        let painter = ui.painter_at(rect);
        if let Some(tex) = &self.preview_texture {
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(12, 14, 18));
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Sem preview - clique em Capturar tela",
                egui::FontId::proportional(14.0),
                egui::Color32::from_gray(140),
            );
        }
        if let Some(sel) = self.selecao {
            let (x1, y1, x2, y2) = sel.normalizada();
            let r = egui::Rect::from_min_max(
                egui::pos2(
                    rect.min.x + x1 / fw as f32 * rect.width(),
                    rect.min.y + y1 / fh as f32 * rect.height(),
                ),
                egui::pos2(
                    rect.min.x + x2 / fw as f32 * rect.width(),
                    rect.min.y + y2 / fh as f32 * rect.height(),
                ),
            );
            painter.rect_stroke(
                r,
                0.0,
                egui::Stroke::new(2.0, egui::Color32::from_rgb(90, 200, 255)),
                egui::StrokeKind::Inside,
            );
        }

        if capturar {
            let ctx = ui.ctx().clone();
            self.capturar_tela_recorte(&ctx);
        }
        if salvar {
            self.salvar_recorte();
        }
        if criar {
            self.criar_recorte(&novo_nome);
        }
    }
}

impl Drop for AppGui {
    fn drop(&mut self) {
        self.cancelar.store(true, Ordering::Relaxed);
        logger::set_sink(None);
    }
}

impl eframe::App for AppGui {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drenar_logs();
        self.verificar_thread();
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let rodando = self.rodando();
        let status = self
            .status
            .lock()
            .map(|guard| *guard)
            .unwrap_or(Status::Desconectado);
        let mut prefs = self.prefs.clone();
        let mut testar = false;

        egui::Panel::top("cabecalho")
            .frame(egui::Frame::new().inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(egui::RichText::new("Tap Force Bot").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.colored_label(status.cor(), status.texto());
                        ui.label("Status:");
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label("Endereco ADB:");
                    ui.add_sized(
                        [240.0, 28.0],
                        egui::TextEdit::singleline(&mut prefs.device)
                            .hint_text("192.168.240.112:5555"),
                    );
                    if ui
                        .add_enabled(!rodando, egui::Button::new("Testar conexao"))
                        .clicked()
                    {
                        testar = true;
                    }
                });
            });

        if prefs != self.prefs {
            self.prefs = prefs;
            self.salvar_configs();
        }
        if testar {
            self.testar_conexao();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.aba, Aba::Execucao, "Execucao");
                    ui.selectable_value(&mut self.aba, Aba::Mecha, "Mecha");
                    ui.selectable_value(&mut self.aba, Aba::Recortar, "Recortar");
                });
                ui.separator();
                match self.aba {
                    Aba::Execucao => self.ui_aba_execucao(ui),
                    Aba::Mecha => self.ui_aba_mecha(ui),
                    Aba::Recortar => self.ui_aba_recortar(ui),
                }
            });
    }
}

fn estilo_escuro() -> egui::Style {
    let mut style = egui::Style::default();
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(22, 24, 29);
    visuals.window_fill = egui::Color32::from_rgb(28, 31, 38);
    visuals.extreme_bg_color = egui::Color32::from_rgb(14, 16, 20);
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style
}

pub fn executar_gui() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tap Force Bot")
            .with_inner_size([860.0, 700.0])
            .with_min_inner_size([680.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "TapForceBotRust",
        options,
        Box::new(|cc| Ok(Box::new(AppGui::new(cc)))),
    )
    .map_err(|e| format!("falha ao iniciar a GUI: {e}"))
}

#[cfg(test)]
mod tests {
    use super::{Preferencias, nome_template_valido};

    #[test]
    fn nome_template_aceita_apenas_chars_seguros() {
        assert!(nome_template_valido("ancora_vitoria_2"));
        assert!(nome_template_valido("btn-lutar"));
        assert!(!nome_template_valido(""));
        assert!(!nome_template_valido("../fora"));
        assert!(!nome_template_valido("a/b"));
        assert!(!nome_template_valido("com espaco"));
    }

    #[test]
    fn prefs_mecha_salvam_e_carregam_do_json() {
        let dir =
            std::env::temp_dir().join(format!("tapforce_gui_prefs_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let caminho = dir.join("gui.json");
        let mut prefs = Preferencias::default();
        prefs.minha_conta = "GDZINN".to_string();
        prefs.ataque_medio_1x = 800_000_000;
        prefs.mecha_ag = true;
        prefs.salvar(&caminho).unwrap();

        let carregado = Preferencias::carregar(&caminho);
        assert_eq!(carregado.minha_conta, "GDZINN");
        assert_eq!(carregado.ataque_medio_1x, 800_000_000);
        assert!(carregado.mecha_ag);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

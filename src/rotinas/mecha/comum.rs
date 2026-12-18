use crate::fsm::{HOME, POLL_BATALHA_S, POLL_ESTABILIZACAO_S, Percepcao, RESULTADO_DERROTA};
use crate::ocr::{ocr_texto_bruto, ocr_texto_com_whitelist};
use crate::rotinas::base::RotinaBase;
use crate::vision::{Match, Roi, detectar_imagem_com_segundo};
use image::RgbImage;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Instant;

pub const NAV_CLUB: &str = "nav_club";
pub const ABA_EVENTOS_CLUBES: &str = "aba_eventos_clubes";
pub const BTN_ENTRAR_EVENTO: &str = "btn_ir_ao_evento";
pub const ABA_MECHA_LOCAIS: &str = "aba_mecha_locais";
pub const ABA_MECHA_CHEFES: &str = "aba_mecha_chefes";
pub const ANCORA_MECHA_LOCAIS: &str = "ancora_mecha_locais";
pub const ANCORA_MECHA_CHEFES: &str = "ancora_mecha_chefes";
pub const ANCORA_CHEFE_DETALHE: &str = "ancora_chefe_detalhe";
pub const FAMILIA_BATER_CHEFE: [&str; 2] = ["btn_bater_chefe", "btn_bater_chefe_rd"];
pub const FAMILIA_ACHADO_POR: [&str; 2] = ["chefe_achado_por_topo", "chefe_achado_por_rd"];
pub const BTN_ATAQUE_GRATIS: &str = "btn_ataque_gratis";
pub const BTN_COLETAR_CHEFE: &str = "btn_coletar_recompensas_chefe";
pub const BTN_COLETAR_RESUMO: &str = "btn_coletar_resumo";
pub const BTN_ATUALIZAR_CHEFES: &str = "btn_atualizar_chefes";
pub const POPUP_CHEFES_MAX: &str = "popup_chefes_max";
pub const BTN_CHEFES_MAX_CONTINUAR: &str = "btn_chefes_max_continuar";
pub const POPUP_CHEFE_ENCONTRADO: &str = "popup_chefe_encontrado";
pub const POPUP_CHEFE_DERROTADO: &str = "popup_chefe_derrotado";
pub const BTN_CONTINUAR_SPAWN: &str = "btn_continuar_spawn";
pub const RANKING_VAZIO: &str = "chefe_ranking_vazio";
pub const BTN_LUTAR_TIME: &str = "btn_lutar_time";
pub const BTN_CONTINUAR_MECHA: &str = "btn_continuar_mecha";
pub const BTN_PULAR_LUTA: &str = "btn_pular_luta";
pub const BTN_VOLTAR_GERAL: &str = "btn_voltar_geral";

pub const TELA_LOCAIS: [&str; 2] = [ANCORA_MECHA_LOCAIS, ABA_MECHA_LOCAIS];
// `aba_mecha_chefes` tambem aparece desenhada na tela de locais (inativa),
// entao nao serve para confirmar que a aba de chefes esta ativa.
pub const TELA_CHEFES: [&str; 2] = [ANCORA_MECHA_CHEFES, BTN_ATUALIZAR_CHEFES];
pub const TELA_CHEFE: [&str; 4] = [
    ANCORA_CHEFE_DETALHE,
    RANKING_VAZIO,
    BTN_ATAQUE_GRATIS,
    BTN_COLETAR_CHEFE,
];

const SWIPE_CLUBE: (i64, i64, i64, i64, i64) = (600, 500, 120, 500, 500);
const ABA_CHEFES_PONTO: (i64, i64) = (530, 1215);
const SWIPE_CARD_CHEFE: (i64, i64, i64, i64, i64) = (360, 900, 360, 660, 400);
const SWIPE_CARD_CHEFE_VOLTA: (i64, i64, i64, i64, i64) = (360, 660, 360, 900, 400);
const FRACAO_VERDE_BOTAO_MIN: f64 = 0.05;
const FRACAO_CARD_COLETAR_MIN: f64 = 0.35;
const SWIPE_CARD_DIF_LIMITE: f64 = 2.0;
const OCR_NICK_COMBOS: [(u8, u32); 3] = [(160, 6), (180, 8), (140, 8)];
const OCR_NICK_WHITELIST: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789:";
const PSM_TEXTO_PADRAO: u32 = 7;

pub const PAUSA_SEM_RECURSO_S: f64 = 5.0;
pub const ATAQUE_MEDIO_1X_PADRAO: u64 = 10_000_000;
pub const MAX_CARDS_VARREDURA: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultadoChefe {
    Coletado,
    AtacadoVivo,
    AguardandoDono,
    SemGratis,
    DerrotadoAntes,
    #[allow(dead_code)]
    SemChefe,
    Timeout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipeStatus {
    Pronta,
    DerrotadoAntes,
    Timeout,
}

pub struct CardChefe {
    #[allow(dead_code)]
    pub nome_achado: String,
    pub achado: Match,
    pub botao: Option<(String, Match)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RankingChefe {
    pub dono_encontrado: bool,
    pub entradas: usize,
}

#[derive(Debug, Clone)]
pub struct MechaConfig {
    pub minha_conta: String,
    pub ataque_medio_1x: u64,
    pub pausa_sem_recurso_s: f64,
}

impl Default for MechaConfig {
    fn default() -> Self {
        Self {
            minha_conta: String::new(),
            ataque_medio_1x: ATAQUE_MEDIO_1X_PADRAO,
            pausa_sem_recurso_s: PAUSA_SEM_RECURSO_S,
        }
    }
}

impl MechaConfig {
    pub fn carregar(caminho: &Path) -> Self {
        let mut config = Self::default();
        let Ok(texto) = fs::read_to_string(caminho) else {
            return config;
        };
        let Ok(valor) = serde_json::from_str::<Value>(&texto) else {
            return config;
        };
        if let Some(conta) = valor.get("minha_conta").and_then(Value::as_str) {
            config.minha_conta = conta.to_string();
        }
        if let Some(ataque) = valor.get("ataque_medio_1x").and_then(Value::as_u64) {
            config.ataque_medio_1x = ataque;
        }
        if let Some(pausa) = valor.get("pausa_sem_recurso_s").and_then(Value::as_f64) {
            if pausa >= 0.0 {
                config.pausa_sem_recurso_s = pausa;
            }
        }
        config
    }

    pub fn salvar(&self, caminho: &Path) -> Result<(), String> {
        if let Some(parent) = caminho.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("falha criando {}: {e}", parent.display()))?;
        }
        let valor = serde_json::json!({
            "minha_conta": self.minha_conta,
            "ataque_medio_1x": self.ataque_medio_1x,
            "pausa_sem_recurso_s": self.pausa_sem_recurso_s,
        });
        let texto = serde_json::to_string_pretty(&valor)
            .map_err(|e| format!("falha serializando {}: {e}", caminho.display()))?;
        fs::write(caminho, format!("{texto}\n"))
            .map_err(|e| format!("falha gravando {}: {e}", caminho.display()))
    }
}

fn dobrar_confusoes_ocr(texto: &str) -> String {
    texto
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            'i' | 'l' => '1',
            'o' | 'q' => '0',
            's' => '5',
            'b' => '8',
            'z' => '2',
            'g' => '9',
            outro => outro,
        })
        .collect()
}

/// Detecta as linhas da tabela de ranking visualmente pela coluna de avatares
/// (cada entrada tem um avatar escuro a esquerda; os espacos entre linhas sao
/// claros). Mais confiavel que contar linhas do OCR, que as vezes pula linhas.
fn detectar_bandas_ranking(frame: &RgbImage, anchor: &Match) -> Vec<(u32, u32)> {
    let (fw, fh) = frame.dimensions();
    let x1 = anchor.x.saturating_sub(190).min(fw);
    let x2 = anchor.x.saturating_sub(140).min(fw);
    let y1 = (anchor.y + anchor.h + 8).min(fh);
    let y2 = (anchor.y + 380).min(fh);
    if x2 <= x1 || y2 <= y1 {
        return Vec::new();
    }
    let largura = (x2 - x1) as usize;
    let mut bandas = Vec::new();
    let mut em_banda = false;
    let mut gap = 0u32;
    let mut banda_len = 0u32;
    let mut inicio = 0u32;
    for y in y1..y2 {
        let mut escuros = 0usize;
        for x in x1..x2 {
            let p = frame.get_pixel(x, y);
            let luma = (299 * p[0] as u32 + 587 * p[1] as u32 + 114 * p[2] as u32) / 1000;
            if luma < 150 {
                escuros += 1;
            }
        }
        let tem_conteudo = escuros * 4 >= largura; // >= 25%
        if tem_conteudo {
            if !em_banda {
                em_banda = true;
                banda_len = 0;
                inicio = y;
            }
            gap = 0;
            banda_len += 1;
        } else if em_banda {
            gap += 1;
            if gap > 15 {
                if banda_len >= 8 {
                    bandas.push((inicio, y - gap));
                }
                em_banda = false;
                gap = 0;
                banda_len = 0;
            } else {
                banda_len += 1;
            }
        }
    }
    if em_banda && banda_len >= 8 {
        bandas.push((inicio, y2 - 1));
    }
    bandas
}

fn ranking_texto_confere(texto: &str, alvo_norm: &str) -> bool {
    if alvo_norm.is_empty() {
        return false;
    }
    let normalizado = normalizar_nick(texto);
    if normalizado.contains(alvo_norm) {
        return true;
    }
    let alvo_fold = dobrar_confusoes_ocr(alvo_norm);
    let fold = dobrar_confusoes_ocr(&normalizado);
    if fold.contains(&alvo_fold) {
        return true;
    }
    let alvo_len = alvo_fold.chars().count();
    for token in texto.split_whitespace() {
        let t = normalizar_nick(token);
        if t.chars().count() < 3 {
            continue;
        }
        if t.contains(alvo_norm) {
            return true;
        }
        let tf = dobrar_confusoes_ocr(&t);
        if tf.contains(&alvo_fold) {
            return true;
        }
        let min_len = tf.chars().count().min(alvo_len);
        let distancia = levenshtein(&tf, &alvo_fold);
        if (min_len >= 4 && distancia <= 1) || (min_len >= 6 && distancia <= 2) {
            return true;
        }
    }
    false
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut anterior: Vec<usize> = (0..=b.len()).collect();
    let mut atual = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        atual[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let custo = usize::from(ca != cb);
            atual[j + 1] = (anterior[j + 1] + 1)
                .min(atual[j] + 1)
                .min(anterior[j] + custo);
        }
        std::mem::swap(&mut anterior, &mut atual);
    }
    anterior[b.len()]
}

pub fn normalizar_nick(texto: &str) -> String {
    texto
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Compara um nick lido com `minha_conta` por prefixo/contem nos dois sentidos.
/// `None` quando nao ha como identificar (conta vazia ou nick ilegivel).
pub fn nick_confere(nick: &str, minha_conta: &str) -> Option<bool> {
    let minha = normalizar_nick(minha_conta);
    let lido = normalizar_nick(nick);
    if minha.is_empty() || lido.is_empty() {
        return None;
    }
    Some(
        lido.starts_with(&minha)
            || minha.starts_with(&lido)
            || lido.contains(&minha)
            || minha.contains(&lido),
    )
}

pub struct MechaBase {
    pub base: RotinaBase,
    pub config: MechaConfig,
}

impl MechaBase {
    pub fn new(nome: impl Into<String>, config: MechaConfig) -> Self {
        Self {
            base: RotinaBase::new(nome),
            config,
        }
    }

    pub fn detectar_primeiro(
        &self,
        percepcao: &mut Percepcao,
        nomes: &[&str],
    ) -> Result<Option<(String, Match)>, String> {
        if percepcao.ultimo_frame().is_none() {
            percepcao.capturar()?;
        }
        for nome in nomes {
            if !percepcao.templates.contains_key(*nome) {
                continue;
            }
            if let Some(m) = percepcao.detectar(nome, None)? {
                return Ok(Some(((*nome).to_string(), m)));
            }
        }
        Ok(None)
    }

    pub fn aguardar_algum(
        &self,
        percepcao: &mut Percepcao,
        nomes: &[&str],
        timeout: f64,
    ) -> Result<Option<String>, String> {
        let inicio = Instant::now();
        loop {
            percepcao.capturar()?;
            for nome in nomes {
                if percepcao.templates.contains_key(*nome) && percepcao.existe(nome, None)? {
                    return Ok(Some((*nome).to_string()));
                }
            }
            if inicio.elapsed().as_secs_f64() >= timeout {
                return Ok(None);
            }
            percepcao.adb.esperar(POLL_ESTABILIZACAO_S);
        }
    }

    pub fn aguardar_algum_limpo(
        &self,
        percepcao: &mut Percepcao,
        nomes: &[&str],
        timeout: f64,
    ) -> Result<Option<String>, String> {
        let inicio = Instant::now();
        loop {
            let tratou_popup = self.limpar_popups(percepcao)?;
            if !tratou_popup {
                for nome in nomes {
                    if percepcao.templates.contains_key(*nome) && percepcao.existe(nome, None)? {
                        return Ok(Some((*nome).to_string()));
                    }
                }
            }
            if inicio.elapsed().as_secs_f64() >= timeout {
                return Ok(None);
            }
            if tratou_popup {
                percepcao.adb.esperar(0.5);
            } else {
                percepcao.adb.esperar(POLL_ESTABILIZACAO_S);
            }
        }
    }

    pub fn limpar_popups(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        let mut tratou = false;
        for _ in 0..4 {
            percepcao.capturar()?;
            if self.tratar_popup_chefes_max(percepcao)? {
                tratou = true;
                percepcao.adb.esperar(1.0);
                continue;
            }
            if self.tratar_popup_chefe_encontrado(percepcao)? {
                tratou = true;
                percepcao.adb.esperar(0.8);
                continue;
            }
            if self.tratar_popup_chefe_derrotado(percepcao)? {
                tratou = true;
                continue;
            }
            if self.base.tratar_popup_recompensa(percepcao)? {
                tratou = true;
                percepcao.adb.esperar(0.8);
                continue;
            }
            break;
        }
        Ok(tratou)
    }

    fn tratar_popup_chefes_max(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !percepcao.templates.contains_key(POPUP_CHEFES_MAX)
            || !percepcao.existe(POPUP_CHEFES_MAX, None)?
        {
            return Ok(false);
        }
        crate::logln!(
            "[info] {}: clube com o maximo de chefes vivos; seguindo a luta.",
            self.base.nome
        );
        percepcao.tocar_quando_visivel(BTN_CHEFES_MAX_CONTINUAR, 3.0)
    }

    fn tratar_popup_chefe_encontrado(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !percepcao.templates.contains_key(POPUP_CHEFE_ENCONTRADO)
            || !percepcao.existe(POPUP_CHEFE_ENCONTRADO, None)?
        {
            return Ok(false);
        }
        crate::logln!(
            "[info] {}: aviso de MECHA CHEFE ENCONTRADO; fechando.",
            self.base.nome
        );
        percepcao.tocar_quando_visivel(BTN_CONTINUAR_SPAWN, 3.0)
    }

    fn tratar_popup_chefe_derrotado(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !percepcao.templates.contains_key(POPUP_CHEFE_DERROTADO)
            || !percepcao.existe(POPUP_CHEFE_DERROTADO, None)?
        {
            return Ok(false);
        }
        crate::logln!(
            "[info] {}: chefe ja derrotado pelo clube; fechando aviso e voltando ao loop.",
            self.base.nome
        );
        percepcao.tocar_quando_visivel(BTN_CONTINUAR_SPAWN, 3.0)?;
        percepcao.adb.esperar(1.0);
        Ok(true)
    }

    pub fn entrar_evento(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if self.aguardar_algum(percepcao, &TELA_LOCAIS, 0.2)?.is_some()
            || self.aguardar_algum(percepcao, &TELA_CHEFES, 0.2)?.is_some()
        {
            return Ok(true);
        }
        if percepcao.tela_atual(None)? != HOME {
            self.base.ir_para_home(percepcao)?;
        }
        self.limpar_popups(percepcao)?;
        percepcao.capturar()?;
        if percepcao.existe(BTN_ENTRAR_EVENTO, None)? {
            return self.tocar_ir_ao_evento(percepcao);
        }
        if !percepcao.tocar_quando_visivel(NAV_CLUB, 5.0)? {
            crate::logln!(
                "[aviso] {}: aba do clube (nav_club) nao apareceu.",
                self.base.nome
            );
            return Ok(false);
        }
        for _ in 0..3 {
            percepcao.adb.esperar(1.2);
            percepcao.capturar()?;
            if percepcao.existe(BTN_ENTRAR_EVENTO, None)? {
                return self.tocar_ir_ao_evento(percepcao);
            }
            if percepcao.templates.contains_key(ABA_EVENTOS_CLUBES)
                && percepcao.tocar_quando_visivel(ABA_EVENTOS_CLUBES, 2.0)?
            {
                continue;
            }
            percepcao.swipe(
                SWIPE_CLUBE.0,
                SWIPE_CLUBE.1,
                SWIPE_CLUBE.2,
                SWIPE_CLUBE.3,
                SWIPE_CLUBE.4,
            )?;
        }
        percepcao.adb.esperar(1.2);
        percepcao.capturar()?;
        if percepcao.existe(BTN_ENTRAR_EVENTO, None)? {
            return self.tocar_ir_ao_evento(percepcao);
        }
        crate::logln!(
            "[aviso] {}: nao cheguei na aba EVENTOS DE CLUBES (aba e swipe nao trouxeram o card do evento).",
            self.base.nome
        );
        Ok(false)
    }

    fn tocar_ir_ao_evento(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !percepcao.tocar_quando_visivel(BTN_ENTRAR_EVENTO, 5.0)? {
            crate::logln!(
                "[aviso] {}: botao '{}' nao apareceu (evento fechado?).",
                self.base.nome,
                BTN_ENTRAR_EVENTO
            );
            return Ok(false);
        }
        percepcao.adb.esperar(1.5);
        if self.aguardar_algum(percepcao, &TELA_LOCAIS, 6.0)?.is_none() {
            crate::logln!(
                "[aviso] {}: nao entrou na tela de MECHAS LOCAIS.",
                self.base.nome
            );
            return Ok(false);
        }
        Ok(true)
    }

    pub fn garantir_aba_chefes(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        let alvos: Vec<&str> = TELA_CHEFES
            .iter()
            .copied()
            .filter(|nome| percepcao.templates.contains_key(*nome))
            .collect();
        if alvos.is_empty() {
            return Ok(false);
        }
        for _ in 0..3 {
            if self.aguardar_algum(percepcao, &alvos, 0.9)?.is_some() {
                return Ok(true);
            }
            percepcao.tocar_ponto(ABA_CHEFES_PONTO.0, ABA_CHEFES_PONTO.1, "aba mecha chefes")?;
            percepcao.adb.esperar(1.5);
        }
        Ok(self.aguardar_algum(percepcao, &alvos, 1.5)?.is_some())
    }

    fn detectar_template_em_roi(
        &self,
        percepcao: &Percepcao,
        nome: &str,
        roi: Roi,
    ) -> Option<Match> {
        let template = percepcao.templates.get(nome)?;
        let preparado = percepcao.preparado.as_ref()?;
        let (achado, _) = detectar_imagem_com_segundo(preparado, &template.imagem, Some(roi));
        achado.filter(|m| m.score >= template.threshold)
    }

    /// Encontra o card mais ao topo com botao verde de ataque visivel,
    /// junto com o rotulo "Achado por:" da mesma linha.
    pub fn detectar_card_topo(
        &self,
        percepcao: &mut Percepcao,
    ) -> Result<Option<CardChefe>, String> {
        self.detectar_card_topo_desde(percepcao, 580)
    }

    pub fn detectar_card_topo_desde(
        &self,
        percepcao: &mut Percepcao,
        y_inicio: u32,
    ) -> Result<Option<CardChefe>, String> {
        percepcao.capturar()?;
        self.detectar_card_topo_desde_frame(percepcao, y_inicio)
    }

    pub fn detectar_card_topo_desde_frame(
        &self,
        percepcao: &Percepcao,
        y_inicio: u32,
    ) -> Result<Option<CardChefe>, String> {
        let frame = percepcao
            .ultimo_frame()
            .ok_or_else(|| "sem frame para detectar card".to_string())?;
        let (fw, fh) = frame.dimensions();
        let x1 = 380u32.min(fw);
        let x2 = 630u32.min(fw);
        let y_start = y_inicio.max(580).min(fh);
        let y_end = fh.saturating_sub(140);
        for (indice, nome) in FAMILIA_ACHADO_POR.into_iter().enumerate() {
            if !percepcao.templates.contains_key(nome) {
                continue;
            }
            let mut y = y_start;
            let mut encontrou_label = false;
            while y < y_end {
                let y2 = (y + 120).min(fh);
                let roi = Roi { x1, y1: y, x2, y2 };
                if let Some(label) = self.detectar_template_em_roi(percepcao, nome, roi) {
                    encontrou_label = true;
                    if label.y >= 720 {
                        let ataque_disponivel =
                            fracao_verde_botao(frame, &label) >= FRACAO_VERDE_BOTAO_MIN;
                        let coletar_disponivel =
                            fracao_card_coletar(frame, &label) >= FRACAO_CARD_COLETAR_MIN;
                        if ataque_disponivel || coletar_disponivel {
                            let (nome_botao, topo_x, topo_y) = if ataque_disponivel {
                                (
                                    "btn_bater_chefe",
                                    label.x as i64 + 168,
                                    label.y as i64 - 127,
                                )
                            } else {
                                ("coletar_card", label.x as i64 + 78, label.y as i64 - 110)
                            };
                            let botao_match = Match {
                                x: topo_x.max(0) as u32,
                                y: topo_y.max(0) as u32,
                                w: 44,
                                h: 44,
                                score: 1.0,
                            };
                            return Ok(Some(CardChefe {
                                nome_achado: nome.to_string(),
                                achado: label,
                                botao: Some((nome_botao.to_string(), botao_match)),
                            }));
                        }
                    }
                    y = label.y + 40;
                    continue;
                }
                y += 90;
            }
            // Se o template principal casou algum rotulo, nao precisa repetir
            // a varredura inteira com o template alternativo.
            if encontrou_label && indice == 0 {
                break;
            }
        }
        Ok(None)
    }

    pub fn aguardar_lista_estavel(
        &self,
        percepcao: &mut Percepcao,
        timeout: f64,
    ) -> Result<(), String> {
        let inicio = Instant::now();
        if percepcao.ultimo_frame().is_none() {
            percepcao.capturar()?;
        }
        loop {
            let antes = recorte_lista_chefes(percepcao)?;
            percepcao.adb.esperar(0.2);
            percepcao.capturar()?;
            let depois = recorte_lista_chefes(percepcao)?;
            if diferenca_media(&antes, &depois) < 0.6 || inicio.elapsed().as_secs_f64() >= timeout {
                return Ok(());
            }
        }
    }

    #[allow(dead_code)]
    pub fn aguardar_card_topo(
        &self,
        percepcao: &mut Percepcao,
        timeout: f64,
    ) -> Result<Option<CardChefe>, String> {
        let inicio = Instant::now();
        loop {
            if let Some(card) = self.detectar_card_topo(percepcao)? {
                return Ok(Some(card));
            }
            if inicio.elapsed().as_secs_f64() >= timeout {
                return Ok(None);
            }
            percepcao.adb.esperar(POLL_ESTABILIZACAO_S);
        }
    }

    #[allow(dead_code)]
    pub fn nick_do_chefe(&self, percepcao: &mut Percepcao) -> Result<Option<String>, String> {
        let Some((_, m)) = self.detectar_primeiro(percepcao, &FAMILIA_ACHADO_POR)? else {
            return Ok(None);
        };
        self.ler_nick_no_match(percepcao, &m)
    }

    pub fn ler_nick_no_match(
        &self,
        percepcao: &Percepcao,
        m: &Match,
    ) -> Result<Option<String>, String> {
        let frame = percepcao
            .ultimo_frame()
            .ok_or_else(|| "sem frame para OCR do nick".to_string())?;
        let (fw, fh) = frame.dimensions();
        let x1 = (m.x as i64 - 12).clamp(0, fw as i64) as u32;
        let y1 = (m.y as i64 - 14).clamp(0, fh as i64) as u32;
        let x2 = (m.x as i64 + 200).min(660).clamp(0, fw as i64) as u32;
        let y2 = (m.y as i64 + 40).clamp(0, fh as i64) as u32;
        if x2 <= x1 || y2 <= y1 {
            return Ok(None);
        }
        let regiao = Roi { x1, y1, x2, y2 };
        let mut leituras: Vec<(String, String, usize)> = Vec::new();
        let mut validas = 0usize;
        for (indice, (limiar, upscale)) in OCR_NICK_COMBOS.into_iter().enumerate() {
            if indice == 2 && validas >= 2 && leituras.len() == 1 {
                break;
            }
            let mut bruto = ocr_texto_com_whitelist(
                regiao,
                frame,
                upscale,
                limiar,
                PSM_TEXTO_PADRAO,
                Some(OCR_NICK_WHITELIST),
            );
            let baixo = bruto.to_lowercase();
            if let Some(indice) = baixo.find("por") {
                if bruto.len() >= indice + 3 {
                    bruto = bruto[indice + 3..].to_string();
                }
            }
            let limpo = bruto
                .trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '.' | '-' | '|'))
                .to_string();
            let mut partes: Vec<&str> = limpo.split_whitespace().collect();
            while partes.len() > 1 && partes.last().is_some_and(|p| p.chars().count() <= 1) {
                partes.pop();
            }
            while partes.len() > 1 && partes.first().is_some_and(|p| p.chars().count() <= 1) {
                partes.remove(0);
            }
            let limpo = partes.join(" ");
            if limpo.chars().count() < 2 || limpo.chars().count() > 24 {
                continue;
            }
            let chave = normalizar_nick(&limpo);
            if chave.is_empty() {
                continue;
            }
            validas += 1;
            if let Some((_, _, contagem)) = leituras.iter_mut().find(|(k, _, _)| *k == chave) {
                *contagem += 1;
            } else {
                leituras.push((chave, limpo, 1));
            }
        }
        let mut melhor: Option<(String, usize)> = None;
        for (_, original, contagem) in leituras {
            if melhor.as_ref().map_or(true, |(_, atual)| contagem > *atual) {
                melhor = Some((original, contagem));
            }
        }
        Ok(melhor.map(|(original, _)| original))
    }

    pub fn nick_confere(&self, nick: Option<&str>) -> Option<bool> {
        nick.and_then(|n| nick_confere(n, &self.config.minha_conta))
    }

    /// Le a tabela "RANKING DE DANOS" do detalhe: se o dono aparece e quantas
    /// entradas/linhas existem (para liberar ataque com 3+ jogadores).
    pub fn analisar_ranking(
        &self,
        percepcao: &mut Percepcao,
        nick: &str,
    ) -> Result<RankingChefe, String> {
        let alvo = normalizar_nick(nick);
        percepcao.capturar()?;
        let Some((_, m)) = self.detectar_primeiro(percepcao, &[ANCORA_CHEFE_DETALHE])? else {
            return Ok(RankingChefe::default());
        };
        let frame = percepcao
            .ultimo_frame()
            .ok_or_else(|| "sem frame para OCR do ranking".to_string())?;
        let (fw, fh) = frame.dimensions();
        let x1 = m.x.saturating_sub(210).min(fw);
        let x2 = (m.x + m.w + 210).min(fw);
        let y1 = (m.y + m.h + 8).min(fh);
        let y2 = (m.y + 380).min(fh);
        if x2 <= x1 || y2 <= y1 {
            return Ok(RankingChefe::default());
        }
        let bands = detectar_bandas_ranking(frame, &m);
        let entradas = bands.len();
        let mut resultado = RankingChefe {
            dono_encontrado: false,
            entradas,
        };
        if entradas >= 3 || alvo.is_empty() {
            return Ok(resultado);
        }
        let nome_x1 = m.x.saturating_sub(120).min(fw);
        let nome_x2 = x2;
        for (band_y1, band_y2) in bands {
            let nome_y1 = band_y1.saturating_sub(2).min(fh);
            let nome_y2 = (band_y2 + 3).min(fh);
            if nome_x2 <= nome_x1 || nome_y2 <= nome_y1 {
                continue;
            }
            let regiao = Roi {
                x1: nome_x1,
                y1: nome_y1,
                x2: nome_x2,
                y2: nome_y2,
            };
            // OCR linha a linha: o Tesseract em psm 6 tende a pular linhas
            // do meio da tabela; por linha (psm 7) le cada entrada inteira.
            for (limiar, upscale) in [(180u8, 4u32), (160, 6), (180, 6)] {
                let bruto = ocr_texto_bruto(regiao, frame, upscale, limiar, 7, None);
                if ranking_texto_confere(&bruto, &alvo) {
                    resultado.dono_encontrado = true;
                    break;
                }
            }
            if resultado.dono_encontrado {
                break;
            }
        }
        Ok(resultado)
    }

    pub fn voltar_lista(&self, percepcao: &mut Percepcao) -> Result<(), String> {
        if percepcao.templates.contains_key(BTN_VOLTAR_GERAL)
            && percepcao.tocar_quando_visivel(BTN_VOLTAR_GERAL, 2.5)?
        {
            percepcao.adb.esperar(1.2);
            return Ok(());
        }
        percepcao.back()?;
        percepcao.adb.esperar(1.0);
        Ok(())
    }

    pub fn detalhe_visivel(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        percepcao.capturar()?;
        for nome in TELA_CHEFE {
            if percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn coletar_resumo(&self, percepcao: &mut Percepcao) -> Result<ResultadoChefe, String> {
        if !percepcao.tocar(BTN_COLETAR_CHEFE, None)? {
            return Ok(ResultadoChefe::Timeout);
        }
        if self
            .aguardar_algum_limpo(percepcao, &[BTN_COLETAR_RESUMO], 8.0)?
            .is_none()
        {
            crate::logln!("[aviso] {}: resumo do chefe nao apareceu.", self.base.nome);
            return Ok(ResultadoChefe::Timeout);
        }
        if !percepcao.tocar(BTN_COLETAR_RESUMO, None)? {
            return Ok(ResultadoChefe::Timeout);
        }
        percepcao.adb.esperar(1.6);
        Ok(ResultadoChefe::Coletado)
    }

    pub fn aguardar_equipe(
        &self,
        percepcao: &mut Percepcao,
        timeout: f64,
    ) -> Result<EquipeStatus, String> {
        let inicio = Instant::now();
        while inicio.elapsed().as_secs_f64() < timeout {
            percepcao.capturar()?;
            if self.tratar_popup_chefes_max(percepcao)? {
                percepcao.adb.esperar(1.0);
                continue;
            }
            if self.tratar_popup_chefe_encontrado(percepcao)? {
                percepcao.adb.esperar(0.8);
                continue;
            }
            if self.tratar_popup_chefe_derrotado(percepcao)? {
                return Ok(EquipeStatus::DerrotadoAntes);
            }
            if self.base.tratar_popup_recompensa(percepcao)? {
                percepcao.adb.esperar(0.8);
                continue;
            }
            if percepcao.existe(BTN_LUTAR_TIME, None)? {
                return Ok(EquipeStatus::Pronta);
            }
            percepcao.adb.esperar(0.4);
        }
        percepcao.capturar()?;
        if percepcao.existe(BTN_LUTAR_TIME, None)? {
            Ok(EquipeStatus::Pronta)
        } else {
            Ok(EquipeStatus::Timeout)
        }
    }

    pub fn aguardar_resultado_luta(
        &self,
        percepcao: &mut Percepcao,
        timeout: f64,
    ) -> Result<Option<String>, String> {
        let inicio = Instant::now();
        let mut pulos = 0usize;
        while inicio.elapsed().as_secs_f64() < timeout {
            percepcao.capturar()?;
            if self.tratar_popup_chefe_derrotado(percepcao)? {
                return Ok(Some("derrotado_antes".to_string()));
            }
            if percepcao.existe(BTN_CONTINUAR_MECHA, None)? {
                return Ok(Some("vitoria".to_string()));
            }
            if let Some((resultado, _, _)) = percepcao.detectar_resultado()? {
                if resultado == RESULTADO_DERROTA {
                    return Ok(Some("derrota".to_string()));
                }
            }
            if pulos < 2
                && percepcao.templates.contains_key(BTN_PULAR_LUTA)
                && percepcao.existe(BTN_PULAR_LUTA, None)?
            {
                percepcao.tocar(BTN_PULAR_LUTA, None)?;
                pulos += 1;
                percepcao.adb.esperar(0.5);
                continue;
            }
            percepcao.adb.esperar(POLL_BATALHA_S);
        }
        Ok(None)
    }

    pub fn atacar_chefe_gratis(&self, percepcao: &mut Percepcao) -> Result<ResultadoChefe, String> {
        if !percepcao.tocar(BTN_ATAQUE_GRATIS, None)? {
            return Ok(ResultadoChefe::SemGratis);
        }
        match self.aguardar_equipe(percepcao, 8.0)? {
            EquipeStatus::Pronta => {}
            EquipeStatus::DerrotadoAntes => {
                if self.detalhe_visivel(percepcao)? {
                    self.voltar_lista(percepcao)?;
                }
                return Ok(ResultadoChefe::DerrotadoAntes);
            }
            EquipeStatus::Timeout => {
                crate::logln!(
                    "[aviso] {}: tela de equipe do chefe nao apareceu.",
                    self.base.nome
                );
                return Ok(ResultadoChefe::Timeout);
            }
        }
        if !percepcao.tocar(BTN_LUTAR_TIME, None)? {
            return Ok(ResultadoChefe::Timeout);
        }
        let Some(resultado) = self.aguardar_resultado_luta(percepcao, self.base.timeout_batalha)?
        else {
            crate::logln!(
                "[aviso] {}: timeout no resultado da luta do chefe.",
                self.base.nome
            );
            return Ok(ResultadoChefe::Timeout);
        };
        if resultado == "derrotado_antes" {
            if self.detalhe_visivel(percepcao)? {
                self.voltar_lista(percepcao)?;
            }
            return Ok(ResultadoChefe::DerrotadoAntes);
        }
        crate::logln!("[info] {}: luta do chefe -> {}", self.base.nome, resultado);
        percepcao.tocar_quando_visivel(BTN_CONTINUAR_MECHA, 4.0)?;
        percepcao.adb.esperar(1.6);
        if self
            .aguardar_algum_limpo(percepcao, &[BTN_COLETAR_CHEFE], 8.0)?
            .is_some()
        {
            return self.coletar_resumo(percepcao);
        }
        crate::logln!(
            "[info] {}: chefe nao foi aniquilado nesta luta (HP restante).",
            self.base.nome
        );
        if self.detalhe_visivel(percepcao)? {
            self.voltar_lista(percepcao)?;
        }
        Ok(ResultadoChefe::AtacadoVivo)
    }

    fn botao_atualizar_disponivel(&self, percepcao: &Percepcao, frame: &RgbImage) -> bool {
        let Some(roi) = percepcao
            .templates
            .get(BTN_ATUALIZAR_CHEFES)
            .and_then(|t| t.roi)
        else {
            return false;
        };
        fracao_ciano_refresh(frame, roi) >= 0.20
    }

    /// Atualiza o lobby de chefes. O botao fica apagado durante o cooldown
    /// (~5s) e o toque so registra quando ele esta aceso; espera/retenta para
    /// garantir que o placar de dano seja atualizado de fato.
    pub fn atualizar_chefes(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !percepcao.templates.contains_key(BTN_ATUALIZAR_CHEFES) {
            return Ok(false);
        }
        let inicio = Instant::now();
        let mut pronto = false;
        loop {
            percepcao.capturar()?;
            let frame = percepcao
                .ultimo_frame()
                .ok_or_else(|| "sem frame para atualizar chefes".to_string())?;
            if self.botao_atualizar_disponivel(percepcao, frame) {
                pronto = true;
                break;
            }
            if inicio.elapsed().as_secs_f64() >= 6.0 {
                break;
            }
            percepcao.adb.esperar(0.4);
        }
        if !pronto {
            crate::logln!(
                "[aviso] {}: botao de atualizar chefes indisponivel (cooldown); seguindo sem atualizar.",
                self.base.nome
            );
            return Ok(false);
        }
        let Some(roi) = percepcao
            .templates
            .get(BTN_ATUALIZAR_CHEFES)
            .and_then(|t| t.roi)
        else {
            return Ok(false);
        };
        let cx = (roi.x1 as i64 + roi.x2 as i64) / 2;
        let cy = (roi.y1 as i64 + roi.y2 as i64) / 2;
        for _ in 0..3 {
            percepcao.tocar_ponto(cx, cy, BTN_ATUALIZAR_CHEFES)?;
            percepcao.adb.esperar(0.8);
            percepcao.capturar()?;
            let frame = percepcao
                .ultimo_frame()
                .ok_or_else(|| "sem frame apos atualizar chefes".to_string())?;
            let ainda_disponivel = self.botao_atualizar_disponivel(percepcao, frame);
            if !ainda_disponivel {
                percepcao.adb.esperar(1.0);
                return Ok(true);
            }
        }
        crate::logln!(
            "[aviso] {}: toque em atualizar chefes nao registrou.",
            self.base.nome
        );
        Ok(false)
    }

    pub fn rolar_lista_topo(&self, percepcao: &mut Percepcao) -> Result<(), String> {
        for _ in 0..5 {
            percepcao.capturar()?;
            let antes = recorte_lista_chefes(percepcao)?;
            percepcao.swipe(
                SWIPE_CARD_CHEFE_VOLTA.0,
                SWIPE_CARD_CHEFE_VOLTA.1,
                SWIPE_CARD_CHEFE_VOLTA.2,
                SWIPE_CARD_CHEFE_VOLTA.3,
                SWIPE_CARD_CHEFE_VOLTA.4,
            )?;
            percepcao.adb.esperar(0.6);
            percepcao.capturar()?;
            let depois = recorte_lista_chefes(percepcao)?;
            if diferenca_media(&antes, &depois) < SWIPE_CARD_DIF_LIMITE {
                break;
            }
        }
        percepcao.adb.esperar(0.8);
        Ok(())
    }

    pub fn avancar_card(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        percepcao.capturar()?;
        let antes = recorte_lista_chefes(percepcao)?;
        percepcao.swipe(
            SWIPE_CARD_CHEFE.0,
            SWIPE_CARD_CHEFE.1,
            SWIPE_CARD_CHEFE.2,
            SWIPE_CARD_CHEFE.3,
            SWIPE_CARD_CHEFE.4,
        )?;
        percepcao.adb.esperar(1.0);
        percepcao.capturar()?;
        let depois = recorte_lista_chefes(percepcao)?;
        let diff = diferenca_media(&antes, &depois);
        let mudou = diff >= SWIPE_CARD_DIF_LIMITE;
        crate::logln!("[mecha] swipe card diff={diff:.2} mudou={mudou}");
        Ok(mudou)
    }

    pub fn pausar_cancelavel(&self, percepcao: &Percepcao, segundos: f64) -> Result<(), String> {
        let inicio = Instant::now();
        while inicio.elapsed().as_secs_f64() < segundos {
            if percepcao
                .cancelar
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
            {
                return Err("cancelado".to_string());
            }
            let restante = segundos - inicio.elapsed().as_secs_f64();
            percepcao.adb.esperar(restante.min(0.5));
        }
        Ok(())
    }
}

fn fracao_ciano_refresh(frame: &RgbImage, roi: Roi) -> f64 {
    let (fw, fh) = frame.dimensions();
    let x1 = roi.x1.min(fw);
    let y1 = roi.y1.min(fh);
    let x2 = roi.x2.min(fw);
    let y2 = roi.y2.min(fh);
    if x2 <= x1 || y2 <= y1 {
        return 0.0;
    }
    let mut total = 0u32;
    let mut ciano = 0u32;
    for yy in y1..y2 {
        for xx in x1..x2 {
            let p = frame.get_pixel(xx, yy);
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            total += 1;
            if g > r + 40 && b > r + 40 && g > 140 {
                ciano += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        ciano as f64 / total as f64
    }
}

fn fracao_card_coletar(frame: &RgbImage, label: &Match) -> f64 {
    let (fw, fh) = frame.dimensions();
    let x1 = 80u32.min(fw);
    let x2 = 560u32.min(fw);
    let y1 = label.y.saturating_sub(160).min(fh);
    let y2 = label.y.saturating_sub(40).min(fh);
    if x2 <= x1 || y2 <= y1 {
        return 0.0;
    }
    let mut total = 0u32;
    let mut quentes = 0u32;
    for yy in y1..y2 {
        for xx in x1..x2 {
            let p = frame.get_pixel(xx, yy);
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            let _ = g;
            total += 1;
            if r > b + 25 && r > 150 {
                quentes += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        quentes as f64 / total as f64
    }
}

fn fracao_verde_botao(frame: &RgbImage, label: &Match) -> f64 {
    let (fw, fh) = frame.dimensions();
    let x1 = 600u32.min(fw);
    let x2 = fw.saturating_sub(20);
    let y1 = label.y.saturating_sub(140).min(fh);
    let y2 = label.y.saturating_sub(70).min(fh);
    if x2 <= x1 || y2 <= y1 {
        return 0.0;
    }
    let mut total = 0u32;
    let mut verdes = 0u32;
    for yy in y1..y2 {
        for xx in x1..x2 {
            let p = frame.get_pixel(xx, yy);
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            total += 1;
            if g > r + 25 && g > b + 25 && g > 120 {
                verdes += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        verdes as f64 / total as f64
    }
}

fn recorte_lista_chefes(percepcao: &Percepcao) -> Result<Vec<u8>, String> {
    let frame = percepcao
        .ultimo_frame()
        .ok_or_else(|| "sem frame para recorte da lista de chefes".to_string())?;
    Ok(recortar_regiao(frame, 60, 560, 660, 1060))
}

fn recortar_regiao(frame: &RgbImage, x1: u32, y1: u32, x2: u32, y2: u32) -> Vec<u8> {
    let (w, h) = frame.dimensions();
    let x1 = x1.min(w);
    let y1 = y1.min(h);
    let x2 = x2.min(w);
    let y2 = y2.min(h);
    if x2 <= x1 || y2 <= y1 {
        return Vec::new();
    }
    image::imageops::crop_imm(frame, x1, y1, x2 - x1, y2 - y1)
        .to_image()
        .into_raw()
}

fn diferenca_media(antes: &[u8], depois: &[u8]) -> f64 {
    if antes.is_empty() || antes.len() != depois.len() {
        return 0.0;
    }
    let soma: u64 = antes
        .iter()
        .zip(depois)
        .map(|(&a, &b)| (a as i32 - b as i32).unsigned_abs() as u64)
        .sum();
    soma as f64 / antes.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza_nick_para_minusculo_alfanumerico() {
        assert_eq!(normalizar_nick(" NoxiusNSv2 "), "noxiusnsv2");
        assert_eq!(normalizar_nick("GDZINN_01!"), "gdzinn01");
        assert_eq!(normalizar_nick("Ação"), "ação");
    }

    #[test]
    fn nick_confere_por_prefixo_e_contem_nos_dois_sentidos() {
        assert_eq!(nick_confere("NoxiusNSv2", "NoxiusNS"), Some(true));
        assert_eq!(nick_confere("NoxiusNS", "NoxiusNSv2"), Some(true));
        assert_eq!(nick_confere("GDZINN", "gdzinn"), Some(true));
        assert_eq!(nick_confere("outro", "GDZINN"), Some(false));
        assert_eq!(nick_confere("", "GDZINN"), None);
        assert_eq!(nick_confere("GDZINN", ""), None);
    }

    #[test]
    fn diferenca_media_detecta_mudanca_e_igualdade() {
        assert_eq!(diferenca_media(&[0, 10, 255], &[0, 10, 255]), 0.0);
        assert!((diferenca_media(&[0, 10], &[4, 14]) - 4.0).abs() < 1e-9);
    }

    #[test]
    fn ranking_confere_ignora_ruido_de_ocr() {
        assert!(ranking_texto_confere(
            "1 Eloiza 2,758,893,093 | 2 LHR12 1,520,586,920",
            "lhr12"
        ));
        assert!(ranking_texto_confere("2 LHRI2 1,520,586,920", "lhr12"));
        assert!(ranking_texto_confere("1 Eloizof 2,000,000", "eloiza"));
        assert!(!ranking_texto_confere("1 OutroJogador 2,000", "eloiza"));
    }

    #[test]
    fn conta_entradas_do_ranking_visualmente() {
        let mut img = RgbImage::from_pixel(720, 900, image::Rgb([200, 220, 230]));
        let anchor = Match {
            x: 250,
            y: 40,
            w: 220,
            h: 32,
            score: 1.0,
        };
        for linhas in [1usize, 2, 3, 4, 5] {
            let mut frame = img.clone();
            for linha in 0..linhas {
                let topo = 100 + (linha as u32) * 70;
                for y in topo..topo + 40 {
                    for x in 60..110 {
                        frame.put_pixel(x, y, image::Rgb([40, 40, 40]));
                    }
                }
            }
            assert_eq!(
                detectar_bandas_ranking(&frame, &anchor).len(),
                linhas,
                "linhas={linhas}"
            );
            let _ = &mut img;
        }
    }

    #[test]
    fn carrega_config_mecha_do_json() {
        let dir =
            std::env::temp_dir().join(format!("tapforce_mecha_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let caminho = dir.join("gui.json");
        fs::write(
            &caminho,
            r#"{"minha_conta":"GDZINN","ataque_medio_1x":800000000,"pausa_sem_recurso_s":30}"#,
        )
        .unwrap();
        let config = MechaConfig::carregar(&caminho);
        assert_eq!(config.minha_conta, "GDZINN");
        assert_eq!(config.ataque_medio_1x, 800_000_000);
        assert_eq!(config.pausa_sem_recurso_s, 30.0);
        let _ = fs::remove_dir_all(&dir);
    }
}

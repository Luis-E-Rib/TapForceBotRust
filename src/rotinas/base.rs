use crate::fsm::{
    FAMILIA_LUTAR, FOLGA_ESPERA_PADRAO_S, FOLGA_TOQUE_S, HOME, POLL_BATALHA_S,
    POLL_ESTABILIZACAO_S, Percepcao, RESULTADO_DERROTA, RESULTADO_VITORIA, SWIPE_DURACAO_MS,
};
use std::collections::HashMap;
use std::time::Instant;

pub const PAGINA_ESGOTO_NORMAL: &str = "aba_esgoto_normal";
pub const PAGINAS_ESGOTO: [&str; 6] = [
    PAGINA_ESGOTO_NORMAL,
    "aba_esgoto_kodiak",
    "aba_esgoto_louva_deus",
    "aba_esgoto_esgotosissimos",
    "aba_esgoto_grou",
    "aba_esgoto_serpente_grifo",
];
pub const PAGINAS_ESGOTO_FACCAO: [&str; 5] = [
    "aba_esgoto_kodiak",
    "aba_esgoto_louva_deus",
    "aba_esgoto_esgotosissimos",
    "aba_esgoto_grou",
    "aba_esgoto_serpente_grifo",
];

pub const POPUPS_RECOMPENSA: [&str; 2] = ["popup_level_up", "popup_recompensa"];
pub const BOTOES_POPUP_RECOMPENSA: [&str; 3] = [
    "btn_coletar_recompensa",
    "btn_fechar_popup",
    "btn_continuar",
];
pub const MAX_TRATAMENTO_POPUP: usize = 3;

pub const TEMPLATES_SEGURANCA: [&str; 4] = [
    "ancora_sem_energia",
    "popup_comprar_gems",
    "btn_comprar_gems",
    "popup_compra_bilhetes",
];
pub const BOTOES_FECHAR_POPUP: [&str; 3] =
    ["btn_cancelar_compra", "btn_fechar_popup", "btn_voltar"];

pub const PREFERIDOS_CAMPANHA: [&str; 2] = ["btn_lutar_campanha", "btn_lutar"];
pub const TEMPLATE_EQUIPE_VAZIA: &str = "btn_lutar_desabilitado";

const SWIPE_PAGINA_PROXIMA: (i64, i64, i64, i64, i64) = (600, 700, 120, 700, SWIPE_DURACAO_MS);
const SWIPE_PAGINA_ANTERIOR: (i64, i64, i64, i64, i64) = (120, 700, 600, 700, SWIPE_DURACAO_MS);

/// Monta a lista de candidatos LUTAR: preferidos configurados (presentes em
/// templates e nao excluidos) + descoberta automatica `BotaoLutar`.
pub fn perception_lutar_candidatos(percepcao: &Percepcao, preferidos: &[&str]) -> Vec<String> {
    let mut nomes: Vec<String> = Vec::new();
    for nome in preferidos {
        if percepcao.templates.contains_key(*nome)
            && !percepcao.botao_lutar.eh_excluido(nome)
            && !nomes.iter().any(|n| n == nome)
        {
            nomes.push((*nome).to_string());
        }
    }
    for nome in FAMILIA_LUTAR {
        if percepcao.templates.contains_key(nome)
            && !percepcao.botao_lutar.eh_excluido(nome)
            && !nomes.iter().any(|n| n == nome)
        {
            nomes.push(nome.to_string());
        }
    }
    for nome in &percepcao.botao_lutar.candidatos {
        if !nomes.iter().any(|n| n == nome) {
            nomes.push(nome.clone());
        }
    }
    nomes
}

#[derive(Clone, Debug, Default)]
pub struct ResultadoLuta {
    pub vitorias: usize,
    pub derrotas: usize,
    pub derrotas_consecutivas: usize,
    pub lutas: usize,
    pub motivo: String,
}

pub struct RotinaBase {
    pub nome: String,
    pub timeout_batalha: f64,
    pub templates_seguranca: Vec<&'static str>,
    pub templates_lutar: Vec<&'static str>,
    pub botoes_resultado: HashMap<String, Vec<String>>,
}

impl RotinaBase {
    pub fn new(nome: impl Into<String>) -> Self {
        let mut botoes_resultado = HashMap::new();
        botoes_resultado.insert(
            RESULTADO_VITORIA.to_string(),
            vec!["btn_continuar".to_string()],
        );
        botoes_resultado.insert(
            RESULTADO_DERROTA.to_string(),
            vec!["btn_continuar".to_string()],
        );
        Self {
            nome: nome.into(),
            timeout_batalha: 180.0,
            templates_seguranca: TEMPLATES_SEGURANCA.to_vec(),
            templates_lutar: Vec::new(),
            botoes_resultado,
        }
    }

    pub fn usar_botoes_esgoto(&mut self) {
        self.botoes_resultado.insert(
            RESULTADO_VITORIA.to_string(),
            vec![
                "btn_continuar".to_string(),
                "btn_de_novo".to_string(),
                "btn_inicio".to_string(),
            ],
        );
        self.botoes_resultado.insert(
            RESULTADO_DERROTA.to_string(),
            vec![
                "btn_de_novo".to_string(),
                "btn_continuar".to_string(),
                "btn_inicio".to_string(),
            ],
        );
    }

    pub fn ir_para_home(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if percepcao.tela_atual(None)? != HOME {
            return percepcao.voltar_home(6);
        }
        Ok(true)
    }

    pub fn garantir_template(&self, percepcao: &mut Percepcao, nome: &str) -> Result<bool, String> {
        if percepcao.templates.contains_key(nome) {
            return Ok(true);
        }
        crate::logln!(
            "[aviso] {}: template '{}' nao registrado; pulando.",
            self.nome,
            nome
        );
        Ok(false)
    }

    pub fn tem_template_e_visivel(
        &self,
        percepcao: &mut Percepcao,
        nome: &str,
    ) -> Result<bool, String> {
        Ok(percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)?)
    }

    #[allow(dead_code)]
    pub fn garantir_algum_template(
        &self,
        percepcao: &mut Percepcao,
        nomes: &[&str],
    ) -> Result<bool, String> {
        if nomes
            .iter()
            .any(|nome| percepcao.templates.contains_key(*nome))
        {
            return Ok(true);
        }
        crate::logln!(
            "[aviso] {}: nenhum template de {:?} cadastrado.",
            self.nome,
            nomes
        );
        Ok(false)
    }

    pub fn tocar_se_existir(&self, percepcao: &mut Percepcao, nome: &str) -> Result<bool, String> {
        if !percepcao.templates.contains_key(nome) {
            crate::logln!("[aviso] template ausente, pulando toque: {nome}");
            return Ok(false);
        }
        percepcao.tocar(nome, None)
    }

    pub fn tratar_resultado(
        &self,
        percepcao: &mut Percepcao,
        resultado: Option<&str>,
        ir_home: bool,
    ) -> Result<(), String> {
        let Some(resultado) = resultado else {
            return Ok(());
        };
        self.tratar_popup_recompensa(percepcao)?;
        let botoes = self
            .botoes_resultado
            .get(resultado)
            .cloned()
            .unwrap_or_else(|| vec!["btn_continuar".to_string()]);
        let mut tocado = false;
        for candidato in &botoes {
            if percepcao.tocar_quando_visivel(candidato, 4.0)? {
                tocado = true;
                break;
            }
        }
        if !tocado {
            crate::logln!(
                "[aviso] {}: nenhum botao de resultado apareceu (tentei {:?}).",
                self.nome,
                botoes
            );
        }
        percepcao.adb.esperar(FOLGA_ESPERA_PADRAO_S);
        if ir_home {
            percepcao.tocar_quando_visivel("btn_home_vitoria", 2.0)?;
            percepcao.adb.esperar(FOLGA_ESPERA_PADRAO_S);
        }
        Ok(())
    }

    /// Abre `nav_lutar`, espera a tela de modos e toca no primeiro card
    /// visivel dentre `opcoes`. Devolve o nome do template tocado.
    pub fn entrar_modo_entre(
        &self,
        percepcao: &mut Percepcao,
        opcoes: &[&str],
    ) -> Result<Option<String>, String> {
        if !self.garantir_template(percepcao, "nav_lutar")? {
            crate::logln!(
                "[aviso] {}: 'nav_lutar' nao registrado; nao e possivel entrar no modo.",
                self.nome
            );
            return Ok(None);
        }
        self.ir_para_home(percepcao)?;
        self.tratar_popup_recompensa(percepcao)?;
        if !percepcao.tocar_quando_visivel("nav_lutar", 4.0)? {
            return Ok(None);
        }

        let cards: Vec<&str> = ["modo_arena", "modo_esgoto", "modo_campanha", "modo_hard"]
            .into_iter()
            .filter(|nome| percepcao.templates.contains_key(*nome))
            .collect();
        if !cards.is_empty() && !percepcao.aguardar_estabilizacao(None, &cards, 4.0)? {
            crate::logln!(
                "[aviso] {}: tela de modos nao apareceu apos nav_lutar.",
                self.nome
            );
            return Ok(None);
        }

        let disponiveis: Vec<String> = opcoes
            .iter()
            .filter(|nome| percepcao.templates.contains_key(**nome))
            .map(|nome| (*nome).to_string())
            .collect();
        if disponiveis.is_empty() {
            crate::logln!(
                "[aviso] {}: modos {:?} nao registrados; nao e possivel entrar.",
                self.nome,
                opcoes
            );
            return Ok(None);
        }
        let refs: Vec<&str> = disponiveis.iter().map(String::as_str).collect();
        percepcao.aguardar_estabilizacao(None, &refs, 4.0)?;
        for opcao in disponiveis {
            if percepcao.existe(&opcao, None)? {
                percepcao.tocar(&opcao, None)?;
                percepcao.adb.esperar(1.0);
                return Ok(Some(opcao));
            }
        }
        Ok(None)
    }

    pub fn entrar_modo(
        &self,
        percepcao: &mut Percepcao,
        modo_template: &str,
    ) -> Result<bool, String> {
        let opcoes: Vec<&str> = if modo_template == "modo_campanha" {
            vec!["modo_campanha", "modo_campanha_hard"]
        } else {
            vec![modo_template]
        };
        Ok(self.entrar_modo_entre(percepcao, &opcoes)?.is_some())
    }

    pub fn pagina_esgoto(&self, percepcao: &mut Percepcao) -> Result<Option<String>, String> {
        for nome in PAGINAS_ESGOTO {
            if percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)? {
                return Ok(Some(nome.to_string()));
            }
        }
        Ok(None)
    }

    pub fn aguardar_pagina_esgoto(
        &self,
        percepcao: &mut Percepcao,
        timeout: f64,
    ) -> Result<Option<String>, String> {
        let inicio = Instant::now();
        loop {
            percepcao.capturar()?;
            let pagina = self.pagina_esgoto(percepcao)?;
            if pagina.is_some() || inicio.elapsed().as_secs_f64() >= timeout {
                return Ok(pagina);
            }
            percepcao.adb.esperar(POLL_ESTABILIZACAO_S);
        }
    }

    pub fn mover_pagina_esgoto(
        &self,
        percepcao: &mut Percepcao,
        direcao: i32,
    ) -> Result<(Option<String>, bool), String> {
        let antes = self.aguardar_pagina_esgoto(percepcao, 1.5)?;
        let swipe = if direcao > 0 {
            SWIPE_PAGINA_PROXIMA
        } else {
            SWIPE_PAGINA_ANTERIOR
        };
        percepcao.swipe(swipe.0, swipe.1, swipe.2, swipe.3, swipe.4)?;
        let depois = self.aguardar_pagina_esgoto(percepcao, 2.5)?;
        let mudou = antes.is_some() && depois.is_some() && depois != antes;
        Ok((depois, mudou))
    }

    pub fn garantir_pagina_esgoto(
        &self,
        percepcao: &mut Percepcao,
        alvo: &str,
    ) -> Result<bool, String> {
        let atual = self.aguardar_pagina_esgoto(percepcao, 4.0)?;
        if atual.as_deref() == Some(alvo) {
            return Ok(true);
        }
        let Some(atual_nome) = atual else {
            crate::logln!("[aviso] {}: pagina do esgoto desconhecida.", self.nome);
            return Ok(false);
        };
        let Some(alvo_idx) = PAGINAS_ESGOTO.iter().position(|p| *p == alvo) else {
            return Ok(false);
        };
        let Some(atual_idx) = PAGINAS_ESGOTO.iter().position(|p| *p == atual_nome) else {
            return Ok(false);
        };
        let direcao = if alvo_idx > atual_idx { 1 } else { -1 };
        for _ in 0..PAGINAS_ESGOTO.len() {
            let (nova, mudou) = self.mover_pagina_esgoto(percepcao, direcao)?;
            if nova.as_deref() == Some(alvo) {
                return Ok(true);
            }
            if !mudou {
                break;
            }
        }
        crate::logln!(
            "[aviso] {}: pagina '{}' do esgoto nao apareceu (parou em {:?}).",
            self.nome,
            alvo,
            self.pagina_esgoto(percepcao)?
        );
        Ok(false)
    }

    fn popup_recompensa_visivel(
        &self,
        percepcao: &mut Percepcao,
    ) -> Result<Option<String>, String> {
        for nome in POPUPS_RECOMPENSA {
            if percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)? {
                return Ok(Some(nome.to_string()));
            }
        }
        Ok(None)
    }

    pub fn tratar_popup_recompensa(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        let mut tratou = false;
        for _ in 0..MAX_TRATAMENTO_POPUP {
            let Some(popup) = self.popup_recompensa_visivel(percepcao)? else {
                return Ok(tratou);
            };
            crate::logln!(
                "[info] {}: tela de recompensa ({}); fechando.",
                self.nome,
                popup
            );
            let mut tocado = false;
            for botao in BOTOES_POPUP_RECOMPENSA {
                if percepcao.templates.contains_key(botao) && percepcao.existe(botao, None)? {
                    percepcao.tocar(botao, None)?;
                    tocado = true;
                    break;
                }
            }
            if !tocado {
                percepcao.back()?;
            }
            tratou = true;
            percepcao.adb.esperar(1.0);
            percepcao.capturar()?;
        }
        Ok(tratou)
    }

    pub fn template_seguranca_visivel(
        &self,
        percepcao: &mut Percepcao,
    ) -> Result<Option<String>, String> {
        for nome in &self.templates_seguranca {
            if percepcao.templates.contains_key(*nome) && percepcao.existe(nome, None)? {
                return Ok(Some((*nome).to_string()));
            }
        }
        Ok(None)
    }

    pub fn fechar_popup_seguranca(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        for btn in BOTOES_FECHAR_POPUP {
            if percepcao.templates.contains_key(btn) && percepcao.existe(btn, None)? {
                self.tocar_se_existir(percepcao, btn)?;
                percepcao.adb.esperar(FOLGA_ESPERA_PADRAO_S);
                return Ok(true);
            }
        }
        percepcao.back()?;
        percepcao.adb.esperar(0.5);
        Ok(false)
    }

    pub fn checar_seguranca(&self, percepcao: &mut Percepcao) -> Result<Option<String>, String> {
        if self.template_seguranca_visivel(percepcao)?.is_none() {
            return Ok(None);
        }
        self.fechar_popup_seguranca(percepcao)?;
        percepcao.voltar_home(6)?;
        Ok(Some("sem_energia".to_string()))
    }

    pub fn aguardar_resultado_com_seguranca(
        &self,
        percepcao: &mut Percepcao,
        timeout: f64,
    ) -> Result<Option<String>, String> {
        let inicio = Instant::now();
        while inicio.elapsed().as_secs_f64() < timeout {
            percepcao.capturar()?;
            if self.tratar_popup_recompensa(percepcao)? {
                percepcao.capturar()?;
            }
            if percepcao.templates.contains_key("popup_compra_bilhetes")
                && percepcao.existe("popup_compra_bilhetes", None)?
            {
                self.fechar_popup_seguranca(percepcao)?;
                return Ok(Some("sem_bilhetes".to_string()));
            }
            if self.checar_seguranca(percepcao)?.as_deref() == Some("sem_energia") {
                return Ok(Some("sem_energia".to_string()));
            }
            if let Some((resultado, _, _)) = percepcao.detectar_resultado()? {
                return Ok(Some(resultado));
            }
            percepcao.adb.esperar(POLL_BATALHA_S);
        }
        Ok(None)
    }

    pub fn equipe_vazia_visivel(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        Ok(percepcao.templates.contains_key(TEMPLATE_EQUIPE_VAZIA)
            && percepcao.existe(TEMPLATE_EQUIPE_VAZIA, None)?)
    }

    pub fn tocar_lutar_3x(&self, percepcao: &mut Percepcao) -> Result<usize, String> {
        let mut toques = 0usize;
        for indice in 0..3 {
            percepcao.capturar()?;
            while self.tratar_popup_recompensa(percepcao)? {
                percepcao.adb.esperar(FOLGA_TOQUE_S);
            }
            if indice > 0 {
                let mut nomes: Vec<String> = Vec::new();
                for nome in perception_lutar_candidatos(percepcao, &self.templates_lutar) {
                    if !nomes.iter().any(|n| n == &nome) {
                        nomes.push(nome);
                    }
                }
                if nomes.is_empty() {
                    break;
                }
                let refs: Vec<&str> = nomes.iter().map(String::as_str).collect();
                if percepcao.aguardar(&refs, 2.5)?.is_none() {
                    break;
                }
            }
            percepcao.capturar()?;
            if percepcao.lutar(&self.templates_lutar)?.is_none() {
                break;
            }
            toques += 1;
            percepcao.adb.esperar(FOLGA_TOQUE_S);
        }
        Ok(toques)
    }

    pub fn max_lutas(&self, max_ciclos: usize) -> Option<usize> {
        if max_ciclos > 0 {
            Some(max_ciclos.max(1))
        } else {
            None
        }
    }

    pub fn abaixo_do_teto(lutas: usize, max_lutas: Option<usize>) -> bool {
        max_lutas.map_or(true, |limite| lutas < limite)
    }

    pub fn lutar_em_loop<F>(
        &self,
        percepcao: &mut Percepcao,
        mut entrar_modo_fn: F,
        alvo_vitorias: usize,
        max_derrotas: usize,
        max_lutas: Option<usize>,
        timeout: Option<f64>,
    ) -> Result<ResultadoLuta, String>
    where
        F: FnMut(&mut Percepcao) -> Result<bool, String>,
    {
        let timeout = timeout.unwrap_or(self.timeout_batalha);
        let mut resumo = ResultadoLuta::default();
        let mut lutas_realizadas = 0usize;

        loop {
            if !Self::abaixo_do_teto(lutas_realizadas, max_lutas) {
                resumo.motivo = "max_lutas".to_string();
                break;
            }

            let mut toques = self.tocar_lutar_3x(percepcao)?;
            if toques > 0 && self.equipe_vazia_visivel(percepcao)? {
                resumo.motivo = "equipe_vazia".to_string();
                crate::logln!(
                    "[aviso] {}: LUTAR desabilitado (equipe vazia); o bot nao escolhe time, entao a fase e pulada.",
                    self.nome
                );
                return Ok(resumo);
            }

            if toques == 0 {
                let mut reentradas = 0;
                while reentradas < 2 && toques == 0 {
                    if entrar_modo_fn(percepcao)? {
                        toques = self.tocar_lutar_3x(percepcao)?;
                    }
                    reentradas += 1;
                }
                if toques == 0 {
                    resumo.motivo = "sem_botao_lutar".to_string();
                    crate::logln!("[aviso] {}: nenhum botao de LUTAR visivel.", self.nome);
                    return Ok(resumo);
                }
            }

            let resultado = self.aguardar_resultado_com_seguranca(percepcao, timeout)?;
            let Some(resultado_nome) = resultado else {
                resumo.motivo = "timeout_resultado".to_string();
                crate::logln!(
                    "[aviso] {}: timeout esperando resultado da luta.",
                    self.nome
                );
                return Ok(resumo);
            };
            if resultado_nome == "sem_energia" {
                resumo.motivo = "sem_energia".to_string();
                crate::logln!("[aviso] {}: aborto por falta de energia.", self.nome);
                return Ok(resumo);
            }

            lutas_realizadas += 1;
            resumo.lutas = lutas_realizadas;
            if resultado_nome == RESULTADO_VITORIA {
                resumo.vitorias += 1;
                resumo.derrotas_consecutivas = 0;
            } else if resultado_nome == RESULTADO_DERROTA {
                resumo.derrotas += 1;
                resumo.derrotas_consecutivas += 1;
                crate::logln!(
                    "[info] {}: derrota {}/{} consecutiva; tentando de novo.",
                    self.nome,
                    resumo.derrotas_consecutivas,
                    max_derrotas
                );
            }

            self.tratar_resultado(percepcao, Some(&resultado_nome), false)?;

            if alvo_vitorias > 0 && resumo.vitorias >= alvo_vitorias {
                resumo.motivo = "alvo_vitorias".to_string();
                break;
            }
            if resumo.derrotas_consecutivas >= max_derrotas {
                resumo.motivo = "max_derrotas".to_string();
                break;
            }
            if !Self::abaixo_do_teto(resumo.lutas, max_lutas) {
                resumo.motivo = "max_lutas".to_string();
                break;
            }
        }

        crate::logln!(
            "[resumo] {}: lutas={} vitorias={} derrotas={} consecutivas={} motivo={}",
            self.nome,
            resumo.lutas,
            resumo.vitorias,
            resumo.derrotas,
            resumo.derrotas_consecutivas,
            resumo.motivo
        );
        Ok(resumo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teto_max_ciclos_e_abaixo_do_teto() {
        let base = RotinaBase::new("x");
        assert_eq!(base.max_lutas(0), None);
        assert_eq!(base.max_lutas(3), Some(3));
        assert!(RotinaBase::abaixo_do_teto(0, None));
        assert!(RotinaBase::abaixo_do_teto(2, Some(3)));
        assert!(!RotinaBase::abaixo_do_teto(3, Some(3)));
    }

    #[test]
    fn botoes_resultado_esgoto_priorizam_replay_na_derrota() {
        let mut base = RotinaBase::new("x");
        base.usar_botoes_esgoto();
        assert_eq!(base.botoes_resultado[RESULTADO_VITORIA][0], "btn_continuar");
        assert_eq!(base.botoes_resultado[RESULTADO_DERROTA][0], "btn_de_novo");
        assert!(base.botoes_resultado[RESULTADO_VITORIA].contains(&"btn_inicio".to_string()));
        assert!(base.botoes_resultado[RESULTADO_DERROTA].contains(&"btn_inicio".to_string()));
    }
}

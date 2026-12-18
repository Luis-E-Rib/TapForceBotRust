use crate::fsm::{FAMILIA_LUTAR, Percepcao};
use crate::rotinas::ResultadoRotina;
use crate::rotinas::base::{PAGINA_ESGOTO_NORMAL, PAGINAS_ESGOTO_FACCAO, RotinaBase};

pub struct EsgotoFaccaoRotina {
    pub base: RotinaBase,
}

impl EsgotoFaccaoRotina {
    pub const FACCOES: usize = PAGINAS_ESGOTO_FACCAO.len();
    pub const VITORIAS_POR_FACCAO: usize = 5;
    pub const MAX_DERROTAS_CONSECUTIVAS: usize = 20;

    pub fn new(nome: impl Into<String>) -> Self {
        let mut base = RotinaBase::new(nome);
        base.usar_botoes_esgoto();
        Self { base }
    }

    fn tem_lutar_visivel(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        for candidato in FAMILIA_LUTAR {
            if percepcao.templates.contains_key(candidato) && percepcao.existe(candidato, None)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn entrar_esgoto(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        self.base.entrar_modo(percepcao, "modo_esgoto")
    }

    fn garantir_tela_esgoto(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if self.base.aguardar_pagina_esgoto(percepcao, 1.0)?.is_some() {
            return Ok(true);
        }
        percepcao.voltar_home(6)?;
        self.entrar_esgoto(percepcao)
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        if !self.entrar_esgoto(percepcao)? {
            crate::logln!(
                "[aviso] {}: nao foi possivel entrar no esgoto; pulando.",
                self.base.nome
            );
            return Ok(ResultadoRotina::Pulada);
        }
        if !self
            .base
            .garantir_pagina_esgoto(percepcao, PAGINA_ESGOTO_NORMAL)?
        {
            crate::logln!(
                "[aviso] {}: nao achei o esgoto normal no carrossel; pulando.",
                self.base.nome
            );
            return Ok(ResultadoRotina::Pulada);
        }

        let mut faccoes_com_luta = 0usize;
        let mut visitadas: Vec<&str> = Vec::new();
        let limite_lutas = self.base.max_lutas(max_ciclos);

        for pagina in PAGINAS_ESGOTO_FACCAO {
            let nome_faccao = pagina.strip_prefix("aba_esgoto_").unwrap_or(pagina);
            if !self.garantir_tela_esgoto(percepcao)? {
                crate::logln!(
                    "[aviso] {}: nao consegui voltar ao esgoto; encerrando.",
                    self.base.nome
                );
                break;
            }
            if !self.base.garantir_pagina_esgoto(percepcao, pagina)? {
                crate::logln!(
                    "[aviso] {}: faccao {} nao localizada.",
                    self.base.nome,
                    nome_faccao
                );
                continue;
            }
            visitadas.push(pagina);
            if !self.tem_lutar_visivel(percepcao)? {
                crate::logln!(
                    "[aviso] {}: faccao {} ({}/{}) sem LUTAR (cota do dia cumprida, equipe vazia ou bloqueada); seguindo para a proxima.",
                    self.base.nome,
                    nome_faccao,
                    visitadas.len(),
                    Self::FACCOES
                );
                continue;
            }
            crate::logln!(
                "[info] {}: faccao {} ({}/{})",
                self.base.nome,
                nome_faccao,
                visitadas.len(),
                Self::FACCOES
            );
            let resumo = self.base.lutar_em_loop(
                percepcao,
                |p| {
                    if !self.entrar_esgoto(p)? {
                        return Ok(false);
                    }
                    self.base.garantir_pagina_esgoto(p, pagina)
                },
                Self::VITORIAS_POR_FACCAO,
                Self::MAX_DERROTAS_CONSECUTIVAS,
                limite_lutas,
                None,
            )?;
            if resumo.lutas > 0 {
                faccoes_com_luta += 1;
            } else if resumo.motivo == "equipe_vazia" {
                crate::logln!(
                    "[aviso] {}: faccao {} sem lutadores escalados (equipe vazia); seguindo para a proxima.",
                    self.base.nome,
                    nome_faccao
                );
            }
            crate::logln!(
                "[resumo] {}: faccao {} -> lutas={} vitorias={} motivo={}",
                self.base.nome,
                nome_faccao,
                resumo.lutas,
                resumo.vitorias,
                resumo.motivo
            );
        }

        if faccoes_com_luta == 0 {
            crate::logln!(
                "[aviso] {}: nenhuma faccao com luta; pulando.",
                self.base.nome
            );
            return Ok(ResultadoRotina::Pulada);
        }
        crate::logln!(
            "[resumo] {}: faccoes_percorridas={} faccoes_com_luta={}",
            self.base.nome,
            visitadas.len(),
            faccoes_com_luta
        );
        Ok(ResultadoRotina::Concluida)
    }
}

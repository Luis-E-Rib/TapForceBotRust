use crate::fsm::Percepcao;
use crate::rotinas::ResultadoRotina;
use crate::rotinas::base::{PAGINA_ESGOTO_NORMAL, RotinaBase};

pub struct EsgotoRotina {
    pub base: RotinaBase,
}

impl EsgotoRotina {
    pub const MAX_DERROTAS_CONSECUTIVAS: usize = 20;

    pub fn new(nome: impl Into<String>) -> Self {
        let mut base = RotinaBase::new(nome);
        base.usar_botoes_esgoto();
        Self { base }
    }

    fn entrar_esgoto_normal(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !self.base.entrar_modo(percepcao, "modo_esgoto")? {
            return Ok(false);
        }
        if !self
            .base
            .garantir_pagina_esgoto(percepcao, PAGINA_ESGOTO_NORMAL)?
        {
            crate::logln!(
                "[aviso] {}: pagina normal do esgoto nao reconhecida; pulando.",
                self.base.nome
            );
            return Ok(false);
        }
        Ok(true)
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        if !self.entrar_esgoto_normal(percepcao)? {
            crate::logln!(
                "[aviso] {}: nao foi possivel entrar no esgoto; pulando.",
                self.base.nome
            );
            return Ok(ResultadoRotina::Pulada);
        }

        let resumo = self.base.lutar_em_loop(
            percepcao,
            |p| self.entrar_esgoto_normal(p),
            0,
            Self::MAX_DERROTAS_CONSECUTIVAS,
            self.base.max_lutas(max_ciclos),
            None,
        )?;
        if resumo.lutas == 0 {
            crate::logln!(
                "[aviso] {}: nenhuma luta realizada (motivo={}); pulando.",
                self.base.nome,
                resumo.motivo
            );
            return Ok(ResultadoRotina::Pulada);
        }
        Ok(ResultadoRotina::Concluida)
    }
}

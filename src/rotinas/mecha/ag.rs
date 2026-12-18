use crate::fsm::Percepcao;
use crate::rotinas::ResultadoRotina;
use crate::rotinas::mecha::comum::{
    ABA_MECHA_CHEFES, ANCORA_MECHA_CHEFES, BTN_ATAQUE_GRATIS, BTN_ATUALIZAR_CHEFES,
    BTN_COLETAR_CHEFE, BTN_CONTINUAR_MECHA, BTN_ENTRAR_EVENTO, BTN_LUTAR_TIME, BTN_VOLTAR_GERAL,
    CardChefe, FAMILIA_BATER_CHEFE, MAX_CARDS_VARREDURA, MechaBase, MechaConfig, NAV_CLUB,
    RANKING_VAZIO, ResultadoChefe, TELA_CHEFE,
};
use std::sync::atomic::Ordering;

pub struct MechaAgRotina {
    pub mecha: MechaBase,
}

impl MechaAgRotina {
    pub fn new(nome: impl Into<String>, config: MechaConfig) -> Self {
        Self {
            mecha: MechaBase::new(nome, config),
        }
    }

    fn cancelado(percepcao: &Percepcao) -> bool {
        percepcao
            .cancelar
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    fn templates_obrigatorios_ok(&self, percepcao: &Percepcao) -> bool {
        let obrigatorios = [
            NAV_CLUB,
            BTN_ENTRAR_EVENTO,
            ABA_MECHA_CHEFES,
            ANCORA_MECHA_CHEFES,
            BTN_LUTAR_TIME,
            BTN_CONTINUAR_MECHA,
            BTN_VOLTAR_GERAL,
            BTN_ATUALIZAR_CHEFES,
            BTN_ATAQUE_GRATIS,
            BTN_COLETAR_CHEFE,
            "btn_coletar_resumo",
        ];
        let faltando: Vec<&str> = obrigatorios
            .iter()
            .copied()
            .filter(|nome| !percepcao.templates.contains_key(*nome))
            .collect();
        let tem_bater = FAMILIA_BATER_CHEFE
            .iter()
            .any(|nome| percepcao.templates.contains_key(*nome));
        if !faltando.is_empty() || !tem_bater {
            crate::logln!(
                "[aviso] {}: templates obrigatorios ausentes: {:?} (tem_bater_chefe={})",
                self.mecha.base.nome,
                faltando,
                tem_bater
            );
            return false;
        }
        true
    }

    /// Processa o card de chefe atualmente visivel. `None` = nick ilegivel,
    /// o card deve ser pulado sem abrir o detalhe.
    fn processar_card(
        &self,
        percepcao: &mut Percepcao,
        card: CardChefe,
    ) -> Result<Option<ResultadoChefe>, String> {
        let nick = self.mecha.ler_nick_no_match(percepcao, &card.achado)?;
        let Some((botao, botao_match)) = card.botao else {
            crate::logln!(
                "[info] {}: card de '{}' sem botao de ataque gratis (ja atacado/indisponivel); pulando.",
                self.mecha.base.nome,
                nick.as_deref().unwrap_or("ilegivel")
            );
            return Ok(Some(ResultadoChefe::SemGratis));
        };
        let meu = if botao == "coletar_card" {
            crate::logln!(
                "[info] {}: card de '{}' com recompensa pendente; abrindo para coletar.",
                self.mecha.base.nome,
                nick.as_deref().unwrap_or("ilegivel")
            );
            false
        } else {
            let Some(meu) = self.mecha.nick_confere(nick.as_deref()) else {
                let motivo = if self.mecha.config.minha_conta.trim().is_empty() {
                    "minha_conta nao configurada"
                } else {
                    "nick do chefe ilegivel"
                };
                crate::logln!(
                    "[aviso] {}: {} ('{}'); pulando card.",
                    self.mecha.base.nome,
                    motivo,
                    nick.as_deref().unwrap_or("ilegivel")
                );
                return Ok(None);
            };
            crate::logln!(
                "[info] {}: chefe de '{}' (meu={}); abrindo detalhe.",
                self.mecha.base.nome,
                nick.as_deref().unwrap_or("ilegivel"),
                meu
            );
            meu
        };
        let cx = botao_match.x as i64 + botao_match.w as i64 / 2;
        let cy = botao_match.y as i64 + botao_match.h as i64 / 2;
        percepcao.tocar_ponto(cx, cy, &botao)?;
        if self
            .mecha
            .aguardar_algum_limpo(percepcao, &TELA_CHEFE, 8.0)?
            .is_none()
        {
            crate::logln!(
                "[aviso] {}: detalhe do chefe nao abriu.",
                self.mecha.base.nome
            );
            return Ok(Some(ResultadoChefe::Timeout));
        }

        // 1) Chefe ja aniquilado: coletar independentemente do dono.
        if self
            .mecha
            .aguardar_algum_limpo(percepcao, &[BTN_COLETAR_CHEFE], 0.8)?
            .is_some()
        {
            crate::logln!(
                "[info] {}: chefe ja aniquilado; coletando recompensas.",
                self.mecha.base.nome
            );
            return Ok(Some(self.mecha.coletar_resumo(percepcao)?));
        }

        // 2) Chefe de outro jogador: o dono precisa aparecer no ranking de danos.
        percepcao.capturar()?;
        if !meu && percepcao.existe(RANKING_VAZIO, None)? {
            crate::logln!(
                "[aviso] {}: chefe de outro jogador e o ranking esta vazio (dono ainda nao bateu); deixando para ele.",
                self.mecha.base.nome
            );
            self.mecha.voltar_lista(percepcao)?;
            return Ok(Some(ResultadoChefe::AguardandoDono));
        }
        if !meu {
            let ranking = self
                .mecha
                .analisar_ranking(percepcao, nick.as_deref().unwrap_or(""))?;
            if !ranking.dono_encontrado && ranking.entradas < 3 {
                crate::logln!(
                    "[aviso] {}: dono '{}' nao aparece no ranking e ha so {} entrada(s) (<3); deixando para ele.",
                    self.mecha.base.nome,
                    nick.as_deref().unwrap_or("ilegivel"),
                    ranking.entradas
                );
                self.mecha.voltar_lista(percepcao)?;
                return Ok(Some(ResultadoChefe::AguardandoDono));
            }
            if ranking.dono_encontrado {
                crate::logln!(
                    "[info] {}: dono '{}' encontrado no ranking de danos; dono ja bateu.",
                    self.mecha.base.nome,
                    nick.as_deref().unwrap_or("ilegivel")
                );
            } else {
                crate::logln!(
                    "[info] {}: ranking com {} entradas (3+); liberando ataque mesmo sem o dono no ranking.",
                    self.mecha.base.nome,
                    ranking.entradas
                );
            }
        }

        // 3) Ataque gratis disponivel: atacar (dono ja bateu ou chefe proprio).
        if self
            .mecha
            .aguardar_algum(percepcao, &[BTN_ATAQUE_GRATIS], 1.0)?
            .is_some()
        {
            crate::logln!(
                "[info] {}: ataque gratis disponivel; atacando chefe.",
                self.mecha.base.nome
            );
            return Ok(Some(self.mecha.atacar_chefe_gratis(percepcao)?));
        }

        // 4) Sem ataque gratis: nao gastar radio dourado.
        crate::logln!(
            "[aviso] {}: sem ataque gratis (dono ja bateu ou ataque ja usado); voltando sem gastar radio dourado.",
            self.mecha.base.nome
        );
        self.mecha.voltar_lista(percepcao)?;
        Ok(Some(ResultadoChefe::SemGratis))
    }

    fn varrer_chefes(&self, percepcao: &mut Percepcao) -> Result<(usize, usize), String> {
        let mut coletados = 0usize;
        let mut atacados = 0usize;
        let mut cards_tratados = 0usize;
        let mut tentativas = 0usize;
        let mut y_min = 580u32;

        self.mecha.limpar_popups(percepcao)?;
        percepcao.capturar()?;
        let _ = self.mecha.atualizar_chefes(percepcao)?;
        percepcao.adb.esperar(0.8);
        let mut topo_pendente = true;

        while cards_tratados < MAX_CARDS_VARREDURA && tentativas < MAX_CARDS_VARREDURA * 2 {
            tentativas += 1;
            self.mecha.limpar_popups(percepcao)?;
            self.mecha.aguardar_lista_estavel(percepcao, 1.5)?;
            let Some(card) = self
                .mecha
                .detectar_card_topo_desde_frame(percepcao, y_min)?
            else {
                if topo_pendente {
                    topo_pendente = false;
                    self.mecha.rolar_lista_topo(percepcao)?;
                    y_min = 580;
                    continue;
                }
                if !self.mecha.avancar_card(percepcao)? {
                    crate::logln!("[mecha] fim da lista de chefes; encerrando varredura.");
                    break;
                }
                y_min = 580;
                continue;
            };
            topo_pendente = false;

            cards_tratados += 1;
            let label_y = card.achado.y;
            let resultado = self.processar_card(percepcao, card)?;
            match resultado {
                None => {
                    if !self.mecha.garantir_aba_chefes(percepcao)? {
                        break;
                    }
                    if self.mecha.avancar_card(percepcao)? {
                        y_min = 580;
                    } else {
                        y_min = label_y + 40;
                    }
                }
                Some(ResultadoChefe::Coletado) => {
                    coletados += 1;
                    if self.mecha.detalhe_visivel(percepcao)? {
                        self.mecha.voltar_lista(percepcao)?;
                    }
                    if !self.mecha.garantir_aba_chefes(percepcao)? {
                        break;
                    }
                    percepcao.adb.esperar(0.8);
                    y_min = 580;
                }
                Some(ResultadoChefe::AtacadoVivo) => {
                    atacados += 1;
                    if !self.mecha.garantir_aba_chefes(percepcao)? {
                        break;
                    }
                    y_min = 580;
                }
                Some(ResultadoChefe::DerrotadoAntes) => {
                    if self.mecha.detalhe_visivel(percepcao)? {
                        self.mecha.voltar_lista(percepcao)?;
                    }
                    if !self.mecha.garantir_aba_chefes(percepcao)? {
                        break;
                    }
                    y_min = 580;
                }
                Some(ResultadoChefe::AguardandoDono) | Some(ResultadoChefe::SemGratis) => {
                    if !self.mecha.garantir_aba_chefes(percepcao)? {
                        break;
                    }
                    if self.mecha.avancar_card(percepcao)? {
                        y_min = 580;
                    } else {
                        y_min = label_y + 40;
                    }
                }
                Some(ResultadoChefe::SemChefe) | Some(ResultadoChefe::Timeout) => break,
            }
        }
        Ok((coletados, atacados))
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        if !self.templates_obrigatorios_ok(percepcao) {
            return Ok(ResultadoRotina::Pulada);
        }
        if self.mecha.config.minha_conta.trim().is_empty() {
            crate::logln!(
                "[aviso] {}: minha_conta (Meu nick) nao configurada; chefes serao apenas ignorados.",
                self.mecha.base.nome
            );
        }
        let limite = (max_ciclos > 0).then_some(max_ciclos);
        let mut ciclo = 0usize;
        let mut total_coletados = 0usize;
        let mut total_atacados = 0usize;

        loop {
            if let Some(limite_ciclos) = limite {
                if ciclo >= limite_ciclos {
                    break;
                }
            }
            if Self::cancelado(percepcao) {
                return Err("cancelado".to_string());
            }
            ciclo += 1;

            self.mecha.limpar_popups(percepcao)?;
            if !self.mecha.entrar_evento(percepcao)? {
                self.mecha.limpar_popups(percepcao)?;
                if !self.mecha.entrar_evento(percepcao)? {
                    crate::logln!(
                        "[aviso] {}: nao foi possivel entrar no evento; pulando.",
                        self.mecha.base.nome
                    );
                    return Ok(ResultadoRotina::Pulada);
                }
            }
            if !self.mecha.garantir_aba_chefes(percepcao)? {
                crate::logln!(
                    "[aviso] {}: aba MECHAS CHEFES indisponivel; pausando.",
                    self.mecha.base.nome
                );
                let atingiu_limite = limite.is_some_and(|l| ciclo >= l);
                if atingiu_limite {
                    break;
                }
                self.mecha
                    .pausar_cancelavel(percepcao, self.mecha.config.pausa_sem_recurso_s)?;
                continue;
            }

            let (coletados, atacados) = self.varrer_chefes(percepcao)?;
            total_coletados += coletados;
            total_atacados += atacados;
            crate::logln!(
                "[resumo] {}: ciclo={} coletados={} atacados_vivos={} totais=({}, {}) meu_nick='{}' ataque_medio_1x={}",
                self.mecha.base.nome,
                ciclo,
                coletados,
                atacados,
                total_coletados,
                total_atacados,
                self.mecha.config.minha_conta,
                self.mecha.config.ataque_medio_1x
            );

            let atingiu_limite = limite.is_some_and(|l| ciclo >= l);
            if atingiu_limite {
                break;
            }
            crate::logln!(
                "[info] {}: pausa de {:.0}s antes do proximo ciclo.",
                self.mecha.base.nome,
                self.mecha.config.pausa_sem_recurso_s
            );
            self.mecha
                .pausar_cancelavel(percepcao, self.mecha.config.pausa_sem_recurso_s)?;
        }

        crate::logln!(
            "[resumo] {}: ciclos={} coletados={} atacados_vivos={}",
            self.mecha.base.nome,
            ciclo,
            total_coletados,
            total_atacados
        );
        if total_coletados + total_atacados == 0 {
            Ok(ResultadoRotina::Pulada)
        } else {
            Ok(ResultadoRotina::Concluida)
        }
    }
}

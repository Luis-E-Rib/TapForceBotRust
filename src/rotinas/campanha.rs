use crate::fsm::{Percepcao, RESULTADO_DERROTA, TETO_ESTABILIZACAO_LONGO_S};
use crate::rotinas::ResultadoRotina;
use crate::rotinas::base::{PREFERIDOS_CAMPANHA, RotinaBase};

const TIMEOUT_ENTRADA_CAMPANHA_S: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TelaAposNavLutar {
    Modos,
    CampanhaDireta,
    Desconhecida,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PlanoEntradaCampanha {
    tela: TelaAposNavLutar,
    swipe: bool,
}

fn planejar_entrada_campanha(
    tem_modo: bool,
    tem_btn_lutar_campanha: bool,
    tem_ancora_campanha: bool,
) -> PlanoEntradaCampanha {
    let tela = if tem_modo {
        TelaAposNavLutar::Modos
    } else if tem_btn_lutar_campanha || tem_ancora_campanha {
        TelaAposNavLutar::CampanhaDireta
    } else {
        TelaAposNavLutar::Desconhecida
    };
    PlanoEntradaCampanha { tela, swipe: false }
}

pub struct CampanhaRotina {
    pub base: RotinaBase,
}

impl CampanhaRotina {
    pub fn new(nome: impl Into<String>) -> Self {
        let mut base = RotinaBase::new(nome);
        base.templates_lutar = PREFERIDOS_CAMPANHA.to_vec();
        base.botoes_resultado.insert(
            RESULTADO_DERROTA.to_string(),
            vec!["btn_de_novo".to_string()],
        );
        Self { base }
    }

    fn entrar_modo_campanha(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !self.base.garantir_template(percepcao, "nav_lutar")? {
            crate::logln!(
                "[aviso] {}: 'nav_lutar' nao registrado; nao e possivel entrar no modo.",
                self.base.nome
            );
            return Ok(false);
        }
        self.base.ir_para_home(percepcao)?;
        self.base.tratar_popup_recompensa(percepcao)?;
        if !percepcao.tocar_quando_visivel("nav_lutar", 4.0)? {
            return Ok(false);
        }

        let esperados = [
            "modo_campanha",
            "modo_hard",
            "modo_campanha_hard",
            "btn_lutar_campanha",
            "ancora_campanha",
        ];
        if !percepcao.aguardar_estabilizacao(None, &esperados, TIMEOUT_ENTRADA_CAMPANHA_S)? {
            crate::logln!(
                "[aviso] {}: tela de modos/campanha nao apareceu apos nav_lutar.",
                self.base.nome
            );
            return Ok(false);
        }

        // Card MODO DIFICIL: entra direto na ilha do hard; de la a campanha
        // fica no btn_modo_campanha.
        let card_hard = if self.base.tem_template_e_visivel(percepcao, "modo_hard")? {
            Some("modo_hard")
        } else if self
            .base
            .tem_template_e_visivel(percepcao, "modo_campanha_hard")?
        {
            Some("modo_campanha_hard")
        } else {
            None
        };
        if let Some(card) = card_hard {
            percepcao.tocar(card, None)?;
            percepcao.adb.esperar(1.0);
            if !percepcao.tocar_quando_visivel("btn_modo_campanha", 4.0)? {
                crate::logln!(
                    "[aviso] {}: btn_modo_campanha nao apareceu apos entrar no hard; pulando.",
                    self.base.nome
                );
                return Ok(false);
            }
            percepcao.adb.esperar(1.0);
            return Ok(true);
        }

        let tem_modo = self
            .base
            .tem_template_e_visivel(percepcao, "modo_campanha")?;
        let tem_btn = self
            .base
            .tem_template_e_visivel(percepcao, "btn_lutar_campanha")?;
        let tem_ancora = self
            .base
            .tem_template_e_visivel(percepcao, "ancora_campanha")?;
        let plano = planejar_entrada_campanha(tem_modo, tem_btn, tem_ancora);

        match plano.tela {
            TelaAposNavLutar::CampanhaDireta => {
                if tem_ancora {
                    crate::logln!(
                        "[info] {}: ancora_campanha visivel (log informativo); ja na campanha, sem swipe.",
                        self.base.nome
                    );
                } else {
                    crate::logln!(
                        "[info] {}: ja caiu direto na campanha; ancora_campanha ausente (log informativo), sem swipe.",
                        self.base.nome
                    );
                }
                Ok(true)
            }
            TelaAposNavLutar::Modos => {
                let tela_antes = percepcao.tela_atual(None)?;
                for opcao in ["modo_campanha", "modo_campanha_hard"] {
                    if !self.base.tem_template_e_visivel(percepcao, opcao)? {
                        continue;
                    }
                    percepcao.tocar(opcao, None)?;
                    percepcao.aguardar_estabilizacao(
                        Some(&tela_antes),
                        &[],
                        TETO_ESTABILIZACAO_LONGO_S,
                    )?;
                    let ancora_visivel = self
                        .base
                        .tem_template_e_visivel(percepcao, "ancora_campanha")?;
                    if ancora_visivel {
                        crate::logln!(
                            "[info] {}: ancora_campanha visivel (log informativo).",
                            self.base.nome
                        );
                    } else {
                        crate::logln!(
                            "[info] {}: ancora_campanha opcional ausente; seguindo na campanha.",
                            self.base.nome
                        );
                    }
                    return Ok(true);
                }
                crate::logln!(
                    "[aviso] {}: nenhum card de campanha tocavel; pulando.",
                    self.base.nome
                );
                Ok(false)
            }
            TelaAposNavLutar::Desconhecida => {
                crate::logln!(
                    "[aviso] {}: tela de campanha nao reconhecida apos nav_lutar; pulando.",
                    self.base.nome
                );
                Ok(false)
            }
        }
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        let entrar_modo_fn =
            |p: &mut Percepcao| -> Result<bool, String> { self.entrar_modo_campanha(p) };

        if !entrar_modo_fn(percepcao)? {
            crate::logln!(
                "[aviso] {}: nao foi possivel entrar no modo campanha; pulando.",
                self.base.nome
            );
            return Ok(ResultadoRotina::Pulada);
        }

        let resultado = self.base.lutar_em_loop(
            percepcao,
            entrar_modo_fn,
            0,
            20,
            self.base.max_lutas(max_ciclos),
            None,
        )?;
        if resultado.lutas == 0
            && matches!(
                resultado.motivo.as_str(),
                "sem_botao_lutar" | "sem_botao_iniciar" | "time_ausente"
            )
        {
            crate::logln!(
                "[aviso] {}: nenhuma luta realizada (motivo={}); pulando.",
                self.base.nome,
                resultado.motivo
            );
            return Ok(ResultadoRotina::Pulada);
        }
        Ok(ResultadoRotina::Concluida)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campanha_prefere_btn_lutar_campanha_com_fallback_btn_lutar() {
        let rotina = CampanhaRotina::new("campanha");
        assert_eq!(rotina.base.templates_lutar[0], "btn_lutar_campanha");
        assert!(rotina.base.templates_lutar.contains(&"btn_lutar"));
    }

    #[test]
    fn entrada_direta_na_campanha_nao_emite_swipe() {
        for (tem_btn, tem_ancora) in [(true, true), (true, false), (false, true)] {
            let plano = planejar_entrada_campanha(false, tem_btn, tem_ancora);
            assert_eq!(plano.tela, TelaAposNavLutar::CampanhaDireta);
            assert!(!plano.swipe);
        }
        let por_modos = planejar_entrada_campanha(true, false, false);
        assert_eq!(por_modos.tela, TelaAposNavLutar::Modos);
        assert!(!por_modos.swipe);
    }
}

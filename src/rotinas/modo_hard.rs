use crate::fsm::{
    FOLGA_TOQUE_S, Percepcao, RESULTADO_VITORIA, TETO_ESTABILIZACAO_LONGO_S, TETO_ESTABILIZACAO_S,
};
use crate::rotinas::ResultadoRotina;
use crate::rotinas::base::RotinaBase;

const TEMPLATE_TOGGLE_HARD: &str = "btn_modo_hard";
const ANCORA_HARD: &str = "ancora_dificuldade_hard";
const ANCORA_HARD_CONCLUIDO: &str = "ancora_hard_concluido";
const ANCORA_HARD_ATIVO: &str = "ancora_hard_ativo";
const ANCORA_SELECAO: &str = "ancora_selecao_chefoes";
const ANCORA_BOSS_BLOQUEADO: &str = "ancora_boss_bloqueado";
const BOTAO_LUTAR_ILHA: &str = "btn_lutar_hard";
const BOTAO_RECOMPENSA: &str = "btn_coletar_recompensa_hard";
const BOTAO_LUTAR_CHEFAO: &str = "btn_lutar_chefao";
const BOTAO_LUTAR_EQUIPE: &str = "btn_lutar_hard_equipe";
const ANCORA_MENU_HARD: &str = "btn_voltar_geral";

const MAX_DERROTAS_POR_CHEFAO: usize = 20;
const SLOTS_SUB_BOSS: [(i64, i64); 8] = [
    (110, 630),
    (610, 630),
    (110, 790),
    (610, 790),
    (110, 910),
    (255, 910),
    (450, 910),
    (610, 910),
];
const CENTRO_BOSS: (i64, i64) = (360, 700);

pub struct ModoHardRotina {
    pub base: RotinaBase,
}

impl ModoHardRotina {
    pub fn new(nome: impl Into<String>) -> Self {
        let mut base = RotinaBase::new(nome);
        base.usar_botoes_esgoto();
        Self { base }
    }

    fn hard_concluido(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        percepcao.capturar()?;
        Ok(percepcao.templates.contains_key(ANCORA_HARD_CONCLUIDO)
            && percepcao.existe(ANCORA_HARD_CONCLUIDO, None)?)
    }

    fn confirmar_ilha_hard(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        // O btn_lutar_hard tambem casa com o LUTAR roxo da campanha, entao a
        // confirmacao usa as ancoras de "MODO DIFICIL".
        percepcao.aguardar_estabilizacao(
            None,
            &[ANCORA_HARD_ATIVO, ANCORA_HARD, ANCORA_HARD_CONCLUIDO],
            TETO_ESTABILIZACAO_LONGO_S,
        )
    }

    fn entrar_no_hard(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        let escolha = self.base.entrar_modo_entre(
            percepcao,
            &["modo_campanha", "modo_hard", "modo_campanha_hard"],
        )?;
        let Some(card) = escolha else {
            crate::logln!(
                "[aviso] {}: nao foi possivel abrir o menu de modos; pulando.",
                self.base.nome
            );
            return Ok(false);
        };
        if card == "modo_campanha" {
            // Card CAMPANHA -> pagina da campanha; o lobo mecanico
            // (btn_modo_hard) fica flutuando, procura em loop curto.
            let mut achou_lobo = false;
            for tentativa in 0..5 {
                if !percepcao.templates.contains_key(TEMPLATE_TOGGLE_HARD) {
                    break;
                }
                percepcao.capturar()?;
                if percepcao.existe(TEMPLATE_TOGGLE_HARD, None)? {
                    achou_lobo = true;
                    break;
                }
                if tentativa < 4 {
                    percepcao.adb.esperar(0.1);
                }
            }
            if !achou_lobo {
                crate::logln!(
                    "[aviso] {}: btn_modo_hard nao apareceu apos 5 tentativas; pulando.",
                    self.base.nome
                );
                return Ok(false);
            }
            percepcao.tocar(TEMPLATE_TOGGLE_HARD, None)?;
        }
        // Card MODO DIFICIL (modo_hard/modo_campanha_hard) ja abre a ilha do
        // hard diretamente. Confirma em ambos os casos.
        if self.confirmar_ilha_hard(percepcao)? {
            return Ok(true);
        }
        crate::logln!(
            "[aviso] {}: tela do modo hard nao confirmada (card {}); pulando.",
            self.base.nome,
            card
        );
        Ok(false)
    }

    fn tocar_coords(&self, percepcao: &mut Percepcao, x: i64, y: i64) -> Result<(), String> {
        if percepcao.dry_run {
            crate::logln!("[DRY-RUN] TAP SIMULADO ({x}, {y})");
            return Ok(());
        }
        percepcao.adb.tap(x, y)
    }

    fn voltar_para_selecao(&self, percepcao: &mut Percepcao) -> Result<(), String> {
        let tela_antes = percepcao.tela_atual(None)?;
        if self.base.tocar_se_existir(percepcao, ANCORA_MENU_HARD)? {
            percepcao.aguardar_estabilizacao(
                Some(&tela_antes),
                &[ANCORA_SELECAO],
                TETO_ESTABILIZACAO_S,
            )?;
        } else {
            percepcao.capturar()?;
        }
        Ok(())
    }

    fn coletar_recompensas(&self, percepcao: &mut Percepcao) -> Result<usize, String> {
        let mut coletadas = 0usize;
        for _ in 0..3 {
            percepcao.capturar()?;
            if !percepcao.templates.contains_key(BOTAO_RECOMPENSA)
                || !percepcao.existe(BOTAO_RECOMPENSA, None)?
            {
                break;
            }
            let tela_antes = percepcao.tela_atual(None)?;
            if !percepcao.tocar(BOTAO_RECOMPENSA, None)? {
                break;
            }
            coletadas += 1;
            crate::logln!(
                "[info] {}: recompensa coletada ({}).",
                self.base.nome,
                coletadas
            );
            percepcao.aguardar_estabilizacao(Some(&tela_antes), &[], TETO_ESTABILIZACAO_S)?;
        }
        Ok(coletadas)
    }

    fn ir_para_selecao(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if percepcao.aguardar(&[ANCORA_SELECAO], 1.0)?.is_some() {
            self.coletar_recompensas(percepcao)?;
            return Ok(true);
        }
        if !self.entrar_no_hard(percepcao)? {
            return Ok(false);
        }
        if self.hard_concluido(percepcao)? {
            crate::logln!(
                "[aviso] {}: modo hard CONCLUIDO no jogo (sem LUTAR nesta tela); nada a fazer agora.",
                self.base.nome
            );
            return Ok(false);
        }
        if !percepcao.tocar_quando_visivel(BOTAO_LUTAR_ILHA, 4.0)? {
            crate::logln!(
                "[aviso] {}: LUTAR do modo hard nao apareceu.",
                self.base.nome
            );
            return Ok(false);
        }
        if percepcao.aguardar(&[ANCORA_SELECAO], 4.0)?.is_none() {
            crate::logln!(
                "[aviso] {}: tela de selecao de chefoes nao abriu.",
                self.base.nome
            );
            return Ok(false);
        }
        self.coletar_recompensas(percepcao)?;
        Ok(true)
    }

    fn tem_lutar_chefeo(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        percepcao.capturar()?;
        for nome in [BOTAO_LUTAR_CHEFAO, BOTAO_LUTAR_EQUIPE] {
            if percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn abrir_slot_sub_boss(
        &self,
        percepcao: &mut Percepcao,
        indice: usize,
    ) -> Result<bool, String> {
        if self.tem_lutar_chefeo(percepcao)? {
            return Ok(true);
        }
        let (x, y) = SLOTS_SUB_BOSS[indice - 1];
        let tela_antes = percepcao.tela_atual(None)?;
        self.tocar_coords(percepcao, x, y)?;
        percepcao.aguardar_estabilizacao(
            Some(&tela_antes),
            &[
                BOTAO_LUTAR_CHEFAO,
                BOTAO_LUTAR_EQUIPE,
                ANCORA_BOSS_BLOQUEADO,
            ],
            TETO_ESTABILIZACAO_LONGO_S,
        )?;
        if percepcao.existe(BOTAO_LUTAR_CHEFAO, None)? {
            return Ok(true);
        }
        if percepcao.existe(ANCORA_BOSS_BLOQUEADO, None)? {
            self.voltar_para_selecao(percepcao)?;
        }
        Ok(false)
    }

    fn abrir_boss(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if self.tem_lutar_chefeo(percepcao)? {
            return Ok(true);
        }
        let tela_antes = percepcao.tela_atual(None)?;
        self.tocar_coords(percepcao, CENTRO_BOSS.0, CENTRO_BOSS.1)?;
        percepcao.aguardar_estabilizacao(
            Some(&tela_antes),
            &[
                BOTAO_LUTAR_CHEFAO,
                BOTAO_LUTAR_EQUIPE,
                ANCORA_BOSS_BLOQUEADO,
            ],
            TETO_ESTABILIZACAO_LONGO_S,
        )?;
        if percepcao.existe(ANCORA_BOSS_BLOQUEADO, None)? {
            crate::logln!(
                "[aviso] {}: boss principal ainda bloqueado (faltam sub-bosses).",
                self.base.nome
            );
            self.voltar_para_selecao(percepcao)?;
            return Ok(false);
        }
        if percepcao.existe(BOTAO_LUTAR_CHEFAO, None)? {
            return Ok(true);
        }
        crate::logln!(
            "[info] {}: boss principal nao esta lutavel (provavelmente ja derrotado neste ciclo).",
            self.base.nome
        );
        self.voltar_para_selecao(percepcao)?;
        Ok(false)
    }

    fn lutar_chefao(&self, percepcao: &mut Percepcao) -> Result<Option<String>, String> {
        let mut toques = 0usize;
        let preferidos = [BOTAO_LUTAR_CHEFAO, BOTAO_LUTAR_EQUIPE];
        for _ in 0..3 {
            percepcao.capturar()?;
            let Some(_escolhido) = percepcao.lutar(&preferidos)? else {
                break;
            };
            toques += 1;
            percepcao.adb.esperar(FOLGA_TOQUE_S);
        }
        if toques == 0 {
            crate::logln!(
                "[aviso] {}: nenhum LUTAR do chefeo apareceu.",
                self.base.nome
            );
            return Ok(None);
        }
        let resultado = self
            .base
            .aguardar_resultado_com_seguranca(percepcao, self.base.timeout_batalha)?;
        if resultado.is_none() || resultado.as_deref() == Some("sem_energia") {
            crate::logln!(
                "[aviso] {}: resultado nao obtido ({:?}).",
                self.base.nome,
                resultado
            );
        }
        Ok(resultado)
    }

    fn lutar_ate_resolver(
        &self,
        percepcao: &mut Percepcao,
        abrir_fn: &mut dyn FnMut(&mut Percepcao) -> Result<bool, String>,
        lutas: &mut usize,
        max_lutas: Option<usize>,
    ) -> Result<(Option<String>, usize, bool), String> {
        let mut derrotas = 0usize;
        let mut ultimo: Option<String> = None;
        while derrotas < MAX_DERROTAS_POR_CHEFAO && RotinaBase::abaixo_do_teto(*lutas, max_lutas) {
            if !self.tem_lutar_chefeo(percepcao)? {
                if !self.ir_para_selecao(percepcao)? || !abrir_fn(percepcao)? {
                    return Ok((ultimo, derrotas, true));
                }
            }
            let Some(resultado) = self.lutar_chefao(percepcao)? else {
                return Ok((ultimo, derrotas, true));
            };
            *lutas += 1;
            ultimo = Some(resultado.clone());
            self.base
                .tratar_resultado(percepcao, Some(&resultado), false)?;
            if resultado == RESULTADO_VITORIA {
                return Ok((Some(resultado), derrotas, false));
            }
            derrotas += 1;
            crate::logln!(
                "[info] {}: derrota {}/{} no chefeo; tentando de novo.",
                self.base.nome,
                derrotas,
                MAX_DERROTAS_POR_CHEFAO
            );
        }
        Ok((ultimo, derrotas, false))
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        if !self.ir_para_selecao(percepcao)? {
            return Ok(ResultadoRotina::Pulada);
        }

        let max_lutas = self.base.max_lutas(max_ciclos);
        let mut lutas = 0usize;
        let mut vitorias = 0usize;
        let mut ciclos = 0usize;
        let mut chefes_passados = 0usize;

        while RotinaBase::abaixo_do_teto(lutas, max_lutas) {
            for indice in 1..=SLOTS_SUB_BOSS.len() {
                if !RotinaBase::abaixo_do_teto(lutas, max_lutas) {
                    break;
                }
                if !self.ir_para_selecao(percepcao)? {
                    break;
                }
                if !self.abrir_slot_sub_boss(percepcao, indice)? {
                    continue;
                }
                let (resultado, derrotas, abortou) = self.lutar_ate_resolver(
                    percepcao,
                    &mut |p| self.abrir_slot_sub_boss(p, indice),
                    &mut lutas,
                    max_lutas,
                )?;
                chefes_passados += 1;
                if abortou {
                    crate::logln!(
                        "[aviso] {}: nao consegui lutar com o sub-boss {} agora; seguindo.",
                        self.base.nome,
                        indice
                    );
                } else if resultado.as_deref() == Some(RESULTADO_VITORIA) {
                    vitorias += 1;
                    crate::logln!("[info] {}: sub-boss {} derrotado.", self.base.nome, indice);
                } else if derrotas >= MAX_DERROTAS_POR_CHEFAO {
                    crate::logln!(
                        "[aviso] {}: {} derrotas seguidas no sub-boss {}; passando para o proximo.",
                        self.base.nome,
                        MAX_DERROTAS_POR_CHEFAO,
                        indice
                    );
                }
            }

            if !RotinaBase::abaixo_do_teto(lutas, max_lutas) {
                break;
            }
            if !self.ir_para_selecao(percepcao)? {
                break;
            }
            if !self.abrir_boss(percepcao)? {
                crate::logln!(
                    "[info] {}: boss principal indisponivel; encerrando.",
                    self.base.nome
                );
                break;
            }
            let (resultado_boss, derrotas_boss, abortou_boss) = self.lutar_ate_resolver(
                percepcao,
                &mut |p| self.abrir_boss(p),
                &mut lutas,
                max_lutas,
            )?;
            if abortou_boss || resultado_boss.as_deref() != Some(RESULTADO_VITORIA) {
                if derrotas_boss >= MAX_DERROTAS_POR_CHEFAO {
                    crate::logln!(
                        "[aviso] {}: {} derrotas seguidas no boss principal; encerrando.",
                        self.base.nome,
                        MAX_DERROTAS_POR_CHEFAO
                    );
                } else {
                    crate::logln!(
                        "[aviso] {}: nao foi possivel resolver o boss principal; encerrando.",
                        self.base.nome
                    );
                }
                break;
            }
            vitorias += 1;
            ciclos += 1;
            crate::logln!(
                "[info] {}: BOSS PRINCIPAL derrotado -> proxima fase (ciclo {}); os sub-bosses voltam.",
                self.base.nome,
                ciclos + 1
            );
            self.ir_para_selecao(percepcao)?;
            self.coletar_recompensas(percepcao)?;
        }

        if percepcao.aguardar(&[ANCORA_SELECAO], 1.5)?.is_some() {
            self.coletar_recompensas(percepcao)?;
        }

        if lutas == 0 {
            crate::logln!("[aviso] {}: nenhuma luta realizada.", self.base.nome);
            return Ok(ResultadoRotina::Pulada);
        }
        crate::logln!(
            "[resumo] {}: lutas={} vitorias={} chefes_passados={} fases_avancadas={}",
            self.base.nome,
            lutas,
            vitorias,
            chefes_passados,
            ciclos
        );
        Ok(ResultadoRotina::Concluida)
    }
}

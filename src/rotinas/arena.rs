use crate::fsm::{POLL_ESTABILIZACAO_S, Percepcao, TETO_ESTABILIZACAO_S};
use crate::ocr::ler_contador_bilhetes_detalhado;
use crate::rotinas::ResultadoRotina;
use crate::rotinas::base::RotinaBase;
use std::time::Instant;

pub const TEMPO_ESPERA_POS_LUTA: f64 = 4.0;

pub const BTN_LUTAR_ARENA: &str = "btn_lutar_arena";
pub const BTN_LUTAR_OPONENTE: &str = "btn_lutar";
pub const BTN_LUTAR_INICIAR: &str = "btn_lutar_iniciar";
pub const BTN_LUTAR_TIME: &str = "btn_lutar_time";
pub const BTN_LUTAR_PVP: &str = "btn_lutar_oponente_pvp";
pub const BTN_PULAR_LUTA: &str = "btn_pular_luta";
pub const ANCORA_ARENA: &str = "ancora_arena";
pub const BTN_CANCELAR_COMPRA_BILHETES: &str = "btn_cancelar_compra_bilhetes";
pub const BTN_CANCELAR_COMPRA: &str = "btn_cancelar_compra";
pub const ANCORA_COMPRA_BILHETES: &str = "popup_compra_bilhetes";
pub const RESULTADO_SEM_BILHETES: &str = "sem_bilhetes";
pub const TEMPLATES_TELA_COMPRA: [&str; 3] = [
    ANCORA_COMPRA_BILHETES,
    BTN_CANCELAR_COMPRA_BILHETES,
    BTN_CANCELAR_COMPRA,
];

pub const PREFERIDOS_LUTAR_ARENA: [&str; 4] = [
    BTN_LUTAR_TIME,
    BTN_LUTAR_INICIAR,
    BTN_LUTAR_PVP,
    BTN_LUTAR_OPONENTE,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecisaoArena {
    CancelarCompra,
    SemLeitura,
    Esgotados,
    Continuar(i32),
}

fn decidir_arena(compra_visivel: bool, bilhetes: Option<i32>) -> DecisaoArena {
    if compra_visivel {
        return DecisaoArena::CancelarCompra;
    }
    match bilhetes {
        None => DecisaoArena::SemLeitura,
        Some(0) => DecisaoArena::Esgotados,
        Some(n) => DecisaoArena::Continuar(n),
    }
}

pub struct ArenaRotina {
    pub base: RotinaBase,
}

impl ArenaRotina {
    pub fn new(nome: impl Into<String>) -> Self {
        Self {
            base: RotinaBase::new(nome),
        }
    }

    fn garantir_entrada_arena(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        if !self.base.ir_para_home(percepcao)? {
            crate::logln!(
                "[aviso] {}: nao foi possivel voltar para HOME; pulando.",
                self.base.nome
            );
            return Ok(false);
        }
        if !self.base.garantir_template(percepcao, "nav_lutar")? {
            crate::logln!(
                "[aviso] {}: 'nav_lutar' nao registrado; pulando.",
                self.base.nome
            );
            return Ok(false);
        }
        if !percepcao.tocar_quando_visivel("nav_lutar", 4.0)? {
            crate::logln!(
                "[aviso] {}: 'nav_lutar' nao apareceu; pulando.",
                self.base.nome
            );
            return Ok(false);
        }
        if !self.base.garantir_template(percepcao, "modo_arena")? {
            crate::logln!(
                "[aviso] {}: 'modo_arena' nao registrado; pulando.",
                self.base.nome
            );
            return Ok(false);
        }
        if !percepcao.tocar_quando_visivel("modo_arena", 4.0)? {
            crate::logln!(
                "[aviso] {}: card do modo arena nao apareceu; pulando.",
                self.base.nome
            );
            return Ok(false);
        }
        percepcao.aguardar_estabilizacao(
            None,
            &[ANCORA_ARENA, BTN_LUTAR_INICIAR],
            TETO_ESTABILIZACAO_S,
        )?;
        Ok(true)
    }

    fn tela_de_compra_visivel(&self, percepcao: &mut Percepcao) -> Result<bool, String> {
        for nome in TEMPLATES_TELA_COMPRA {
            if percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn cancelar_tela_de_compra(&self, percepcao: &mut Percepcao) -> Result<(), String> {
        let tela_antes = percepcao.tela_atual(None)?;
        let mut tocou_cancelar = false;
        for botao in [BTN_CANCELAR_COMPRA_BILHETES, BTN_CANCELAR_COMPRA] {
            if percepcao.templates.contains_key(botao) && percepcao.existe(botao, None)? {
                percepcao.tocar(botao, None)?;
                tocou_cancelar = true;
                break;
            }
        }
        if !tocou_cancelar {
            percepcao.back()?;
        }
        percepcao.aguardar_estabilizacao(Some(&tela_antes), &[], TETO_ESTABILIZACAO_S)?;
        Ok(())
    }

    fn ler_bilhetes(&self, percepcao: &mut Percepcao) -> Result<Option<i32>, String> {
        percepcao.capturar()?;
        let leitura = {
            let frame = percepcao.ultimo_frame().ok_or("sem frame")?;
            ler_contador_bilhetes_detalhado(frame, &percepcao.templates)
        };
        let parsed = leitura
            .valor
            .map(|v| v.to_string())
            .unwrap_or_else(|| "none".to_string());
        crate::logln!(
            "[arena] bilhetes bruto='{}' leituras={:?} -> parsed={}",
            leitura.bruto,
            leitura.leituras,
            parsed
        );
        Ok(leitura.valor)
    }

    fn executar_uma_luta(&self, percepcao: &mut Percepcao) -> Result<Option<String>, String> {
        percepcao.tocar(BTN_LUTAR_ARENA, None)?;
        percepcao.adb.esperar(1.0);
        percepcao.capturar()?;
        if self.tela_de_compra_visivel(percepcao)? {
            self.cancelar_tela_de_compra(percepcao)?;
            crate::logln!(
                "[aviso] {}: tela de compra detectada apos clicar em LUTAR (sem bilhetes); compra cancelada e rotina encerrada.",
                self.base.nome
            );
            return Ok(Some(RESULTADO_SEM_BILHETES.to_string()));
        }

        let mut estagios = 0usize;
        let mut max_tentativas = 25usize;
        while estagios < 4 && max_tentativas > 0 {
            max_tentativas -= 1;
            if self.tela_de_compra_visivel(percepcao)? {
                self.cancelar_tela_de_compra(percepcao)?;
                crate::logln!(
                    "[aviso] {}: tela de compra apareceu antes do LUTAR; compra cancelada e rotina encerrada.",
                    self.base.nome
                );
                return Ok(Some(RESULTADO_SEM_BILHETES.to_string()));
            }
            let escolhido = percepcao.lutar(&PREFERIDOS_LUTAR_ARENA)?;
            let Some(template) = escolhido else {
                break;
            };
            estagios += 1;
            crate::logln!("[arena] etapa {}/4 -> {}", estagios, template);
            percepcao.adb.esperar(0.8);
            percepcao.capturar()?;
            if self.tela_de_compra_visivel(percepcao)? {
                self.cancelar_tela_de_compra(percepcao)?;
                crate::logln!(
                    "[aviso] {}: tela de compra apareceu apos etapa {}/3; compra cancelada e rotina encerrada.",
                    self.base.nome,
                    estagios
                );
                return Ok(Some(RESULTADO_SEM_BILHETES.to_string()));
            }
        }
        crate::logln!("[arena] toques de LUTAR realizados: {estagios} (+1 btn_lutar_arena)");

        let inicio = Instant::now();
        let mut luta_comecou = false;
        while inicio.elapsed().as_secs_f64() < 10.0 {
            percepcao.capturar()?;
            if self.tela_de_compra_visivel(percepcao)? {
                self.cancelar_tela_de_compra(percepcao)?;
                crate::logln!(
                    "[aviso] {}: tela de compra apareceu no lugar da batalha (bilhetes zerados); compra cancelada e arena encerrada.",
                    self.base.nome
                );
                return Ok(Some(RESULTADO_SEM_BILHETES.to_string()));
            }
            if percepcao.existe(BTN_PULAR_LUTA, None)? {
                luta_comecou = true;
                break;
            }
            if percepcao.detectar_resultado()?.is_some() {
                luta_comecou = true;
                break;
            }
            percepcao.adb.esperar(POLL_ESTABILIZACAO_S);
        }

        if luta_comecou {
            let inicio_pular = Instant::now();
            while inicio_pular.elapsed().as_secs_f64() < TEMPO_ESPERA_POS_LUTA {
                percepcao.capturar()?;
                if percepcao.existe(BTN_PULAR_LUTA, None)? {
                    percepcao.tocar(BTN_PULAR_LUTA, None)?;
                    percepcao.adb.esperar(0.5);
                    break;
                }
                percepcao.adb.esperar(0.5);
            }
        }

        let resultado = self
            .base
            .aguardar_resultado_com_seguranca(percepcao, self.base.timeout_batalha)?;

        if resultado.as_deref() == Some(RESULTADO_SEM_BILHETES) {
            return Ok(resultado);
        }
        if resultado.is_some() {
            if percepcao.existe("btn_continuar", None)? {
                percepcao.tocar("btn_continuar", None)?;
                percepcao.adb.esperar(0.8);
            }
            if percepcao.existe("btn_home_vitoria", None)? {
                percepcao.tocar("btn_home_vitoria", None)?;
                percepcao.adb.esperar(0.8);
            }
            percepcao.capturar()?;
        }
        Ok(resultado)
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        if !self.garantir_entrada_arena(percepcao)? {
            return Ok(ResultadoRotina::Pulada);
        }

        let mut lutas_realizadas = 0usize;
        let limite_lutas = self.base.max_lutas(max_ciclos);
        while RotinaBase::abaixo_do_teto(lutas_realizadas, limite_lutas) {
            if self.base.checar_seguranca(percepcao)?.as_deref() == Some("sem_energia") {
                crate::logln!(
                    "[aviso] {}: aborto por falta de energia apos {} luta(s).",
                    self.base.nome,
                    lutas_realizadas
                );
                return Ok(if lutas_realizadas == 0 {
                    ResultadoRotina::Pulada
                } else {
                    ResultadoRotina::Concluida
                });
            }

            let compra_visivel = self.tela_de_compra_visivel(percepcao)?;
            if matches!(
                decidir_arena(compra_visivel, None),
                DecisaoArena::CancelarCompra
            ) {
                self.cancelar_tela_de_compra(percepcao)?;
                crate::logln!(
                    "[resumo] {}: tela de compra de bilhetes visivel; cancelando e finalizando arena apos {} luta(s).",
                    self.base.nome,
                    lutas_realizadas
                );
                return Ok(ResultadoRotina::Concluida);
            }

            let mut bilhetes = self.ler_bilhetes(percepcao)?;
            if bilhetes.is_none() {
                bilhetes = self.ler_bilhetes(percepcao)?;
            }
            let Some(bilhetes) = bilhetes else {
                if matches!(decidir_arena(false, None), DecisaoArena::SemLeitura) {
                    crate::logln!(
                        "[aviso] {}: OCR nao conseguiu ler o contador de bilhetes apos duas tentativas; sem bilhetes confirmados, encerrando rotina sem clicar em LUTAR.",
                        self.base.nome
                    );
                }
                return Ok(ResultadoRotina::Pulada);
            };
            crate::logln!("[info] {}: bilhetes={}", self.base.nome, bilhetes);
            if matches!(
                decidir_arena(false, Some(bilhetes)),
                DecisaoArena::Esgotados
            ) {
                crate::logln!(
                    "[resumo] {}: bilhetes esgotados (0/3) apos {} luta(s).",
                    self.base.nome,
                    lutas_realizadas
                );
                break;
            }
            // Confirma que ainda estamos na arena: aceita qualquer botao
            // de LUTAR da tela de selecao de oponente (btn_lutar*).
            let candidatos = percepcao.botao_lutar.candidatos.clone();
            let mut algum_lutar = percepcao.existe(BTN_LUTAR_ARENA, None)?
                || percepcao.existe(BTN_LUTAR_PVP, None)?;
            if !algum_lutar {
                for nome in &candidatos {
                    if percepcao.templates.contains_key(nome) && percepcao.existe(nome, None)? {
                        algum_lutar = true;
                        break;
                    }
                }
            }
            if !algum_lutar {
                crate::logln!(
                    "[resumo] {}: nenhum btn_lutar* visivel; saindo da tela da arena apos {} luta(s).",
                    self.base.nome,
                    lutas_realizadas
                );
                break;
            }

            let resultado = self.executar_uma_luta(percepcao)?;
            if resultado.as_deref() == Some(RESULTADO_SEM_BILHETES) {
                return Ok(ResultadoRotina::Concluida);
            }

            if RotinaBase::abaixo_do_teto(lutas_realizadas + 1, limite_lutas)
                && !self.garantir_entrada_arena(percepcao)?
            {
                crate::logln!(
                    "[aviso] {}: nao foi possivel re-entrar na Arena apos luta {}; encerrando.",
                    self.base.nome,
                    lutas_realizadas + 1
                );
                break;
            }

            lutas_realizadas += 1;
            crate::logln!(
                "[resumo] {}: luta {} concluida.",
                self.base.nome,
                lutas_realizadas
            );
        }

        if lutas_realizadas == 0 {
            crate::logln!(
                "[aviso] {}: nenhuma luta realizada; pulando.",
                self.base.nome
            );
            return Ok(ResultadoRotina::Pulada);
        }
        crate::logln!("[resumo] {}: lutas={}", self.base.nome, lutas_realizadas);
        Ok(ResultadoRotina::Concluida)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parada_limpa_por_bilhetes_zerados_ou_popup_compra() {
        assert_eq!(decidir_arena(false, Some(0)), DecisaoArena::Esgotados);
        assert_eq!(decidir_arena(false, Some(2)), DecisaoArena::Continuar(2));
        assert_eq!(decidir_arena(true, Some(2)), DecisaoArena::CancelarCompra);
        assert_eq!(decidir_arena(true, Some(0)), DecisaoArena::CancelarCompra);
        assert_eq!(decidir_arena(false, None), DecisaoArena::SemLeitura);
        assert!(TEMPLATES_TELA_COMPRA.contains(&ANCORA_COMPRA_BILHETES));
        assert!(TEMPLATES_TELA_COMPRA.contains(&BTN_CANCELAR_COMPRA_BILHETES));
        assert!(TEMPLATES_TELA_COMPRA.contains(&BTN_CANCELAR_COMPRA));
    }
}

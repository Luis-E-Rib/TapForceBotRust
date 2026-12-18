use crate::fsm::{FOLGA_ESPERA_PADRAO_S, HOME, Percepcao};
use crate::ocr::ocr_numeros;
use crate::rotinas::ResultadoRotina;
use crate::rotinas::base::RotinaBase;
use crate::vision::Roi;
use image::RgbImage;

pub const TEMPLATES_COLETA_REAIS: [&str; 3] =
    ["btn_coleta_label", "btn_coleta_loja", "btn_coletar_loja"];
pub const TEMPLATES_PRODUCAO_REAIS: [&str; 2] = ["btn_produzir_label", "btn_coleta_rapida"];
pub const TEMPLATES_COLETA_LEGADOS: [&str; 2] = ["btn_coletar_tudo", "btn_coletar_lojas"];
pub const TEMPLATES_PRODUCAO_LEGADOS: [&str; 3] =
    ["btn_produzir", "btn_produzir_tudo", "btn_reproduzir"];

pub const TEMPLATES_COLETA: [&str; 5] = [
    TEMPLATES_COLETA_REAIS[0],
    TEMPLATES_COLETA_REAIS[1],
    TEMPLATES_COLETA_REAIS[2],
    TEMPLATES_COLETA_LEGADOS[0],
    TEMPLATES_COLETA_LEGADOS[1],
];
pub const TEMPLATES_PRODUCAO: [&str; 5] = [
    TEMPLATES_PRODUCAO_REAIS[0],
    TEMPLATES_PRODUCAO_REAIS[1],
    TEMPLATES_PRODUCAO_LEGADOS[0],
    TEMPLATES_PRODUCAO_LEGADOS[1],
    TEMPLATES_PRODUCAO_LEGADOS[2],
];

pub const TEMPLATES_SEGURANCA_COMPRA: [&str; 5] = [
    "popup_comprar_gems",
    "btn_comprar_gems",
    "ancora_sem_energia",
    "popup_comprar_pizza",
    "btn_comprar_pizza",
];

pub const MAX_PASSOS: usize = 60;
pub const SWIPE_DIF_LIMITE: f64 = 2.0;
const SWIPE_LOJA_MS: i64 = 400;

const REGIAO_CONTADOR_PIZZA: Roi = Roi {
    x1: 280,
    y1: 800,
    x2: 490,
    y2: 910,
};
const REGIAO_CUSTO_PRODUZIR: Roi = Roi {
    x1: 500,
    y1: 700,
    x2: 720,
    y2: 830,
};
const MAX_TENTATIVAS_OCR: usize = 3;

fn extrair_pizza_disponivel(frame: &RgbImage) -> Option<i32> {
    for _ in 0..MAX_TENTATIVAS_OCR {
        let nums = ocr_numeros(REGIAO_CONTADOR_PIZZA, frame);
        if nums.len() >= 2 {
            return Some(nums[0]);
        }
    }
    None
}

fn extrair_pizza_necessaria(frame: &RgbImage) -> Option<i32> {
    for _ in 0..MAX_TENTATIVAS_OCR {
        let nums = ocr_numeros(REGIAO_CUSTO_PRODUZIR, frame);
        if let Some(&primeiro) = nums.first() {
            return Some(primeiro);
        }
    }
    None
}

pub fn tem_pizza_suficiente(frame: &RgbImage) -> bool {
    let disponivel = extrair_pizza_disponivel(frame);
    let necessaria = extrair_pizza_necessaria(frame);
    match (disponivel, necessaria) {
        (Some(d), Some(n)) => d >= n,
        _ => true,
    }
}

pub struct LojasRotina {
    pub base: RotinaBase,
}

struct ControleVarredura {
    direcao: &'static str,
    passos: usize,
    max_passos: usize,
    parado_compra: bool,
}

impl ControleVarredura {
    fn new(max_passos: usize) -> Self {
        Self {
            direcao: "direita",
            passos: 0,
            max_passos,
            parado_compra: false,
        }
    }

    fn vivo(&self) -> bool {
        !self.parado_compra && self.passos < self.max_passos
    }

    /// Retorna true para continuar varrendo; false quando tambem bateu
    /// no limite da direcao oposta.
    fn registrar_avanco(&mut self, mudou: bool) -> bool {
        if mudou {
            self.passos += 1;
            return true;
        }
        if self.direcao == "direita" {
            self.direcao = "esquerda";
            return true;
        }
        false
    }

    fn parar_compra(&mut self) {
        self.parado_compra = true;
    }
}

impl LojasRotina {
    pub fn new(nome: impl Into<String>) -> Self {
        let mut base = RotinaBase::new(nome);
        base.templates_seguranca = TEMPLATES_SEGURANCA_COMPRA.to_vec();
        Self { base }
    }

    fn garantir_e_existe_algum(
        &self,
        percepcao: &mut Percepcao,
        nomes: &[&str],
    ) -> Result<Option<String>, String> {
        for nome in nomes {
            let eh_legado = TEMPLATES_COLETA_LEGADOS.contains(nome)
                || TEMPLATES_PRODUCAO_LEGADOS.contains(nome);
            if eh_legado {
                if percepcao.templates.contains_key(*nome) && percepcao.existe(nome, None)? {
                    return Ok(Some((*nome).to_string()));
                }
                continue;
            }
            if !self.base.garantir_template(percepcao, nome)? {
                continue;
            }
            if percepcao.existe(nome, None)? {
                return Ok(Some((*nome).to_string()));
            }
        }
        Ok(None)
    }

    fn processar_loja(
        &self,
        percepcao: &mut Percepcao,
    ) -> Result<(bool, bool, Option<String>), String> {
        percepcao.capturar()?;

        let proibida = self.base.template_seguranca_visivel(percepcao)?;
        if let Some(proibida) = proibida {
            self.base.fechar_popup_seguranca(percepcao)?;
            percepcao.voltar_home(6)?;
            return Ok((false, true, Some(format!("compra_proibida_{proibida}"))));
        }

        let mut agiu = false;
        let mut nome_coleta_tocado: Option<String> = None;
        let mut nome_producao_tocado: Option<String> = None;

        let nome_coleta = self.garantir_e_existe_algum(percepcao, &TEMPLATES_COLETA)?;
        if let Some(nome_coleta) = nome_coleta {
            self.base.tocar_se_existir(percepcao, &nome_coleta)?;
            percepcao.adb.esperar(FOLGA_ESPERA_PADRAO_S);
            percepcao.capturar()?;
            agiu = true;
            nome_coleta_tocado = Some(nome_coleta);
        }

        let tem_pizza = percepcao
            .ultimo_frame()
            .map(tem_pizza_suficiente)
            .unwrap_or(true);
        if tem_pizza {
            let mut nome_producao = None;
            for _ in 0..3 {
                nome_producao = self.garantir_e_existe_algum(percepcao, &TEMPLATES_PRODUCAO)?;
                if nome_producao.is_some() {
                    break;
                }
                percepcao.adb.esperar(0.4);
                percepcao.capturar()?;
            }
            if let Some(nome_producao) = nome_producao {
                self.base.tocar_se_existir(percepcao, &nome_producao)?;
                percepcao.adb.esperar(FOLGA_ESPERA_PADRAO_S);
                percepcao.capturar()?;
                agiu = true;
                nome_producao_tocado = Some(nome_producao);
            }
        }

        let proibida = self.base.template_seguranca_visivel(percepcao)?;
        if let Some(proibida) = proibida {
            self.base.fechar_popup_seguranca(percepcao)?;
            percepcao.voltar_home(6)?;
            return Ok((false, true, Some(format!("compra_proibida_{proibida}"))));
        }

        crate::logln!(
            "[loja] coleta={} producao={}",
            nome_coleta_tocado.as_deref().unwrap_or("none"),
            nome_producao_tocado.as_deref().unwrap_or("none")
        );
        Ok((agiu, false, None))
    }

    fn avancar(&self, percepcao: &mut Percepcao, direcao: &str) -> Result<bool, String> {
        let swipe = match direcao {
            "direita" => (600, 960, 120, 960, SWIPE_LOJA_MS),
            "esquerda" => (120, 960, 600, 960, SWIPE_LOJA_MS),
            outra => return Err(format!("direcao invalida: {outra}")),
        };
        percepcao.capturar()?;
        let antes = recorte_card(percepcao)?;
        percepcao.swipe(swipe.0, swipe.1, swipe.2, swipe.3, swipe.4)?;
        percepcao.adb.esperar(FOLGA_ESPERA_PADRAO_S);
        percepcao.capturar()?;
        let depois = recorte_card(percepcao)?;
        let diff = diferenca_media(&antes, &depois);
        let mudou = diff >= SWIPE_DIF_LIMITE;
        crate::logln!("[lojas] swipe {direcao} diff={diff:.2} mudou={mudou}");
        Ok(mudou)
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        _max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        if percepcao.tela_atual(None)? != HOME {
            if !self.base.ir_para_home(percepcao)? {
                return Ok(ResultadoRotina::Pulada);
            }
        }

        let mut passos = 0usize;
        let mut motivo = "varredura_completa".to_string();
        let mut parado_compra = false;
        let mut motivo_compra: Option<String> = None;

        let (agiu_loja, parar, motivo_loja) = self.processar_loja(percepcao)?;
        let mut agiu = agiu_loja;
        if parar {
            parado_compra = true;
            motivo_compra = motivo_loja;
        }

        if !parado_compra {
            let mut controle = ControleVarredura::new(MAX_PASSOS);
            while controle.vivo() {
                let direcao = controle.direcao;
                let mudou = self.avancar(percepcao, direcao)?;
                if !mudou {
                    let continuar = controle.registrar_avanco(false);
                    if continuar {
                        crate::logln!(
                            "[loja] fim do carrossel em {direcao}; invertendo para {}.",
                            controle.direcao
                        );
                        continue;
                    }
                    crate::logln!(
                        "[loja] fim do carrossel tambem em {direcao}; encerrando varredura."
                    );
                    break;
                }
                controle.registrar_avanco(true);
                let (agiu_loja, parar, motivo_loja) = self.processar_loja(percepcao)?;
                agiu = agiu || agiu_loja;
                if parar {
                    parado_compra = true;
                    motivo_compra = motivo_loja;
                    controle.parar_compra();
                    break;
                }
            }
            passos = controle.passos;
        }

        if parado_compra {
            motivo = motivo_compra.unwrap_or_else(|| "compra_proibida".to_string());
        } else if passos >= MAX_PASSOS {
            motivo = "max_passos".to_string();
        }

        crate::logln!(
            "[resumo] {}: passos={} acao={} motivo={}",
            self.base.nome,
            passos,
            agiu,
            motivo
        );
        if agiu {
            Ok(ResultadoRotina::Concluida)
        } else {
            Ok(ResultadoRotina::Pulada)
        }
    }
}

fn recorte_card(percepcao: &Percepcao) -> Result<Vec<u8>, String> {
    Ok(recortar_regiao(
        percepcao
            .ultimo_frame()
            .ok_or("sem frame para recorte do card")?,
        150,
        930,
        510,
        1010,
    ))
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
    fn diferenca_media_detecta_mudanca_e_igualdade() {
        assert_eq!(diferenca_media(&[0, 10, 255], &[0, 10, 255]), 0.0);
        assert!((diferenca_media(&[0, 10], &[4, 14]) - 4.0).abs() < 1e-9);
    }

    #[test]
    fn listas_priorizam_labels_reais() {
        assert_eq!(TEMPLATES_COLETA[0], "btn_coleta_label");
        assert_eq!(TEMPLATES_PRODUCAO[0], "btn_produzir_label");
    }

    #[test]
    fn inversao_direita_para_esquerda_e_parada_no_limite_oposto() {
        let mut controle = ControleVarredura::new(MAX_PASSOS);
        assert_eq!(controle.direcao, "direita");

        assert!(controle.registrar_avanco(true));
        assert_eq!(controle.passos, 1);
        assert_eq!(controle.direcao, "direita");

        // Sem avanco na direita -> inverte para esquerda e continua.
        assert!(controle.registrar_avanco(false));
        assert_eq!(controle.direcao, "esquerda");
        assert_eq!(controle.passos, 1);

        assert!(controle.registrar_avanco(true));
        assert_eq!(controle.passos, 2);
        assert_eq!(controle.direcao, "esquerda");

        // Sem avanco tambem na esquerda -> parada limpa, sem reinverter.
        assert!(!controle.registrar_avanco(false));
        assert_eq!(controle.direcao, "esquerda");
        assert_eq!(controle.passos, 2);
    }
}

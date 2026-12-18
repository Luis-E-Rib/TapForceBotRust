use crate::fsm::{PRIORIDADE_TELAS, resolver_caminho_template};
use crate::vision::{
    ESCALAS_FALLBACK, Match, PreparedFrame, Roi, Template, detectar_imagem_com_segundo,
    detectar_preparado,
};
use image::imageops::{self, FilterType};
use image::{GrayImage, RgbImage, RgbaImage};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const TOP_LENTOS: usize = 12;
const TOLERANCIA_BORDA_UNIFORME: u8 = 2;

pub struct OpcoesCalibracao {
    pub margem: u32,
    pub recortar_png: bool,
    pub aplicar: bool,
}

struct Medicao {
    nome: String,
    tempo_ms: f64,
    roi: Roi,
    png: (u32, u32),
    destaque: bool,
    achado: Option<Match>,
}

struct Alteracao {
    nome: String,
    roi_antiga: Roi,
    roi_nova: Roi,
    png_antigo: (u32, u32),
    png_novo: (u32, u32),
    tempo_antigo: f64,
    tempo_novo: f64,
    caminho_png: PathBuf,
    recorte_color: Option<RgbaImage>,
}

pub fn calibrar(
    frame: &RgbImage,
    prepared: &PreparedFrame,
    rois_path: &Path,
    templates_root: &Path,
    templates: &HashMap<String, Template>,
    opcoes: &OpcoesCalibracao,
) -> Result<(), String> {
    let texto = fs::read_to_string(rois_path)
        .map_err(|e| format!("nao foi possivel ler {}: {e}", rois_path.display()))?;
    let raiz: Value = serde_json::from_str(&texto)
        .map_err(|e| format!("JSON invalido em {}: {e}", rois_path.display()))?;
    let raiz_projeto = rois_path
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    let (fw, fh) = frame.dimensions();

    crate::logln!(
        "=== calibrar-rois ({}) ===",
        if opcoes.aplicar {
            "APLICAR"
        } else {
            "inspecao"
        }
    );
    crate::logln!(
        "config: {} | templates: {} | frame: {}x{} | margem: {} | recortar-png: {}",
        rois_path.display(),
        templates_root.display(),
        fw,
        fh,
        opcoes.margem,
        opcoes.recortar_png
    );

    let mut medicoes: Vec<Medicao> = Vec::with_capacity(templates.len());
    let mut caminhos: HashMap<String, PathBuf> = HashMap::new();
    for (nome, template) in templates {
        let roi = template.roi.unwrap_or(Roi {
            x1: 0,
            y1: 0,
            x2: fw,
            y2: fh,
        });
        let png = template.imagem.dimensions();
        let inicio = Instant::now();
        let achado = detectar_preparado(prepared, template);
        let tempo = inicio.elapsed().as_secs_f64() * 1000.0;
        let destaque = PRIORIDADE_TELAS.contains(&nome.as_str());
        if let Some(caminho_json) = caminho_no_json(&raiz, nome) {
            caminhos.insert(
                nome.clone(),
                resolver_caminho_template(&caminho_json, raiz_projeto, templates_root),
            );
        }
        medicoes.push(Medicao {
            nome: nome.clone(),
            tempo_ms: tempo,
            roi,
            png,
            destaque,
            achado,
        });
    }

    medicoes.sort_by(|a, b| {
        b.tempo_ms
            .partial_cmp(&a.tempo_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.nome.cmp(&b.nome))
    });

    crate::logln!("\n=== Ranking dos {TOP_LENTOS} templates mais lentos ===");
    crate::logln!("#\tnome\ttempo_ms\tROI\tarea_ROI\tPNG\tancora_tela");
    for (i, m) in medicoes.iter().take(TOP_LENTOS).enumerate() {
        let area = area_roi(m.roi);
        crate::logln!(
            "{}\t{}{}\t{:.2}\t({},{})-({},{})\t{}\t{}x{}\t{}",
            i + 1,
            if m.destaque { "*" } else { " " },
            m.nome,
            m.tempo_ms,
            m.roi.x1,
            m.roi.y1,
            m.roi.x2,
            m.roi.y2,
            area,
            m.png.0,
            m.png.1,
            if m.destaque { "sim" } else { "nao" }
        );
    }
    crate::logln!("(* = anchor usado em tela_atual/voltar_home)");

    let mut pesados: HashSet<String> = medicoes
        .iter()
        .take(TOP_LENTOS)
        .map(|m| m.nome.clone())
        .collect();
    // Tambem considera pesados os PNGs grandes (ex.: home_barra 720x110).
    for m in &medicoes {
        if m.png.0 as u64 * m.png.1 as u64 >= 4096 {
            pesados.insert(m.nome.clone());
        }
    }

    let mut alteracoes: Vec<Alteracao> = Vec::new();
    let mut sem_match = 0usize;
    let mut com_match = 0usize;

    for m in &medicoes {
        let Some(achado) = m.achado else {
            sem_match += 1;
            crate::logln!(
                "[{}] sem match no frame atual; ROI e PNG mantidos (tempo={:.2} ms)",
                m.nome,
                m.tempo_ms
            );
            continue;
        };
        com_match += 1;
        let Some(template) = templates.get(&m.nome) else {
            continue;
        };
        let roi_candidata = apertar_roi(achado, opcoes.margem, fw, fh);
        let roi_nova = if area_roi(roi_candidata) < area_roi(m.roi) {
            roi_candidata
        } else {
            m.roi
        };

        let mut png_novo = m.png;
        let mut imagem_nova = template.imagem.clone();
        let mut recorte_color = None;
        let mut motivo_recorte: Option<String> = None;
        let caminho_atual = caminhos.get(&m.nome);

        if opcoes.recortar_png && pesados.contains(&m.nome) {
            match tentar_recorte(template, prepared, roi_nova, caminho_atual) {
                Ok(Some(recorte)) => {
                    imagem_nova = recorte.gray;
                    png_novo = imagem_nova.dimensions();
                    recorte_color = Some(recorte.color);
                }
                Ok(None) => {
                    motivo_recorte =
                        Some("sem borda uniforme suficiente para recortar".to_string());
                }
                Err(motivo) => motivo_recorte = Some(motivo),
            }
        }

        let mudou = roi_nova != m.roi || recorte_color.is_some();
        let template_novo = Template {
            nome: m.nome.clone(),
            imagem: imagem_nova,
            roi: Some(roi_nova),
            margem: template.margem,
            threshold: template.threshold,
        };
        let (tempo_novo, achado_novo) = if mudou {
            let inicio = Instant::now();
            let achado_novo = detectar_preparado(prepared, &template_novo);
            (inicio.elapsed().as_secs_f64() * 1000.0, achado_novo)
        } else {
            (m.tempo_ms, Some(achado))
        };
        let score_novo = achado_novo.map(|x| x.score);

        let caminho_png = caminhos.get(&m.nome).cloned().unwrap_or_default();
        crate::logln!(
            "[{}] ROI ({},{})-({},{}) -> ({},{})-({},{}) area {} -> {} | PNG {}x{} -> {}x{} | score {:.4} -> {} | tempo {:.2} -> {:.2} ms{}",
            m.nome,
            m.roi.x1,
            m.roi.y1,
            m.roi.x2,
            m.roi.y2,
            roi_nova.x1,
            roi_nova.y1,
            roi_nova.x2,
            roi_nova.y2,
            area_roi(m.roi),
            area_roi(roi_nova),
            m.png.0,
            m.png.1,
            png_novo.0,
            png_novo.1,
            achado.score,
            score_novo
                .map(|s| format!("{s:.4}"))
                .unwrap_or_else(|| "sem match".to_string()),
            m.tempo_ms,
            tempo_novo,
            motivo_recorte
                .as_ref()
                .map(|motivo| format!(" | recorte rejeitado: {motivo}"))
                .unwrap_or_default()
        );

        if !mudou {
            continue;
        }
        alteracoes.push(Alteracao {
            nome: m.nome.clone(),
            roi_antiga: m.roi,
            roi_nova,
            png_antigo: m.png,
            png_novo,
            tempo_antigo: m.tempo_ms,
            tempo_novo,
            caminho_png,
            recorte_color,
        });
    }

    let total_antigo: f64 = medicoes.iter().map(|m| m.tempo_ms).sum();
    let total_novo: f64 = total_antigo
        + alteracoes
            .iter()
            .map(|a| a.tempo_novo - a.tempo_antigo)
            .sum::<f64>();
    let ganho = total_antigo - total_novo;
    let area_antiga: u64 = alteracoes.iter().map(|a| area_roi(a.roi_antiga)).sum();
    let area_nova: u64 = alteracoes.iter().map(|a| area_roi(a.roi_nova)).sum();
    let png_areas_antigas: u64 = alteracoes
        .iter()
        .map(|a| a.png_antigo.0 as u64 * a.png_antigo.1 as u64)
        .sum();
    let png_areas_novas: u64 = alteracoes
        .iter()
        .map(|a| a.png_novo.0 as u64 * a.png_novo.1 as u64)
        .sum();

    crate::logln!("\n=== Resumo ===");
    crate::logln!("templates medidos: {}", medicoes.len());
    crate::logln!(
        "com match no frame: {com_match} (ajustados: {})",
        alteracoes.len()
    );
    crate::logln!("sem match (mantidos) ou sem ganho: {sem_match}");
    crate::logln!(
        "tempo total medido: {:.2} ms -> estimado {:.2} ms (ganho {:.2} ms, {:.1}%)",
        total_antigo,
        total_novo,
        ganho,
        if total_antigo > 0.0 {
            ganho * 100.0 / total_antigo
        } else {
            0.0
        }
    );
    crate::logln!(
        "area de ROI dos ajustados: {} -> {} ({:.1}%)",
        area_antiga,
        area_nova,
        if area_antiga > 0 {
            (area_nova as f64 - area_antiga as f64) * 100.0 / area_antiga as f64
        } else {
            0.0
        }
    );
    crate::logln!(
        "area de PNG dos ajustados: {} -> {} ({:.1}%)",
        png_areas_antigas,
        png_areas_novas,
        if png_areas_antigas > 0 {
            (png_areas_novas as f64 - png_areas_antigas as f64) * 100.0 / png_areas_antigas as f64
        } else {
            0.0
        }
    );

    if !opcoes.aplicar {
        crate::logln!("\nmodo inspecao: nada foi gravado (use --aplicar para gravar ROIs e PNGs)");
        return Ok(());
    }

    let mut raiz_editavel = raiz;
    let aplicadas_roi = aplicar_rois(&mut raiz_editavel, &alteracoes);
    let pngs_gravados = aplicar_pngs(&alteracoes, templates_root)?;
    normalizar_caminhos_templates(&mut raiz_editavel);
    let json = serde_json::to_string_pretty(&raiz_editavel)
        .map_err(|e| format!("falha serializando rois.json: {e}"))?;
    fs::write(rois_path, format!("{json}\n"))
        .map_err(|e| format!("falha gravando {}: {e}", rois_path.display()))?;
    crate::logln!(
        "\naplicado: {} ROI(s) em {} | {} PNG(s) recortado(s) em {}",
        aplicadas_roi,
        rois_path.display(),
        pngs_gravados,
        templates_root.display()
    );
    Ok(())
}

fn area_roi(roi: Roi) -> u64 {
    let w = roi.x2.saturating_sub(roi.x1) as u64;
    let h = roi.y2.saturating_sub(roi.y1) as u64;
    w * h
}

pub fn apertar_roi(achado: Match, margem: u32, fw: u32, fh: u32) -> Roi {
    // Folga minima cobre a razao 1.06/0.94 (~6.4% por lado) entre as escalas.
    let folga_escala = ((achado.w.max(achado.h) as f32 * 0.065).ceil() as u32).saturating_add(2);
    let margem_eff = margem.max(folga_escala);
    Roi {
        x1: achado.x.saturating_sub(margem_eff).min(fw),
        y1: achado.y.saturating_sub(margem_eff).min(fh),
        x2: (achado.x + achado.w + margem_eff).min(fw),
        y2: (achado.y + achado.h + margem_eff).min(fh),
    }
}

fn caminho_no_json(raiz: &Value, nome: &str) -> Option<String> {
    let entrada = raiz.get("rois")?.get(nome)?;
    entrada
        .get("template")
        .and_then(Value::as_str)
        .or_else(|| entrada.get("imagem").and_then(Value::as_str))
        .map(str::to_string)
}

struct Recorte {
    gray: GrayImage,
    color: RgbaImage,
}

fn tentar_recorte(
    template: &Template,
    prepared: &PreparedFrame,
    roi_nova: Roi,
    caminho: Option<&PathBuf>,
) -> Result<Option<Recorte>, String> {
    let Some(caminho) = caminho else {
        return Ok(None);
    };
    let (x0, y0, w, h) = match aparar_bordas_uniformes(&template.imagem) {
        Some(bbox) => bbox,
        None => return Ok(None),
    };
    let gray = imageops::crop_imm(&template.imagem, x0, y0, w, h).to_image();
    let std_antigo = desvio_padrao(&template.imagem);
    let std_novo = desvio_padrao(&gray);
    if std_novo + 1e-6 < std_antigo {
        return Err(format!(
            "desvio-padrao caiu ({std_antigo:.3} -> {std_novo:.3})"
        ));
    }

    let (melhor, segundo) = avaliar_escalas(prepared, &gray, roi_nova);
    let Some(achado) = melhor else {
        return Err("sem match apos recorte".to_string());
    };
    let minimo = template.threshold + 0.05;
    if achado.score < minimo {
        return Err(format!(
            "score {:.4} abaixo de threshold+0.05 ({:.4})",
            achado.score, minimo
        ));
    }
    if let Some(segundo) = segundo {
        if segundo >= minimo {
            return Err(format!(
                "segundo pico alto fora do match ({:.4} >= {:.4})",
                segundo, minimo
            ));
        }
    }

    let color = image::open(caminho)
        .map_err(|e| format!("falha lendo PNG {}: {e}", caminho.display()))?
        .to_rgba8();
    if color.dimensions() != template.imagem.dimensions() {
        return Err("dimensoes do PNG divergem do template em memoria".to_string());
    }
    let color = imageops::crop_imm(&color, x0, y0, w, h).to_image();
    Ok(Some(Recorte { gray, color }))
}

fn avaliar_escalas(
    prepared: &PreparedFrame,
    imagem: &GrayImage,
    roi: Roi,
) -> (Option<Match>, Option<f32>) {
    let mut melhor: Option<Match> = None;
    let mut segundo_melhor: Option<f32> = None;
    for &escala in &ESCALAS_FALLBACK {
        let escalada = if escala == 1.0 {
            imagem.clone()
        } else {
            let nw = ((imagem.width() as f32 * escala).round() as u32).max(1);
            let nh = ((imagem.height() as f32 * escala).round() as u32).max(1);
            imageops::resize(imagem, nw, nh, FilterType::Triangle)
        };
        let (achado, segundo) = detectar_imagem_com_segundo(prepared, &escalada, Some(roi));
        if let Some(m) = achado {
            if melhor.map_or(true, |atual| m.score > atual.score) {
                melhor = Some(m);
                segundo_melhor = segundo;
            }
        }
    }
    (melhor, segundo_melhor)
}

/// Retorna `(x0, y0, w, h)` do recorte sem as bordas uniformes.
pub fn aparar_bordas_uniformes(img: &GrayImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    if w < 3 || h < 3 {
        return None;
    }
    let mut x0 = 0u32;
    let mut y0 = 0u32;
    let mut x1 = w;
    let mut y1 = h;
    while y0 < y1 && linha_uniforme(img, x0, x1, y0, true) {
        y0 += 1;
    }
    while y1 > y0 && linha_uniforme(img, x0, x1, y1 - 1, true) {
        y1 -= 1;
    }
    while x0 < x1 && linha_uniforme(img, y0, y1, x0, false) {
        x0 += 1;
    }
    while x1 > x0 && linha_uniforme(img, y0, y1, x1 - 1, false) {
        x1 -= 1;
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (nw, nh) = (x1 - x0, y1 - y0);
    if nw == w && nh == h {
        return None;
    }
    if nw < 3 || nh < 3 {
        return None;
    }
    Some((x0, y0, nw, nh))
}

fn linha_uniforme(img: &GrayImage, a: u32, b: u32, idx: u32, horizontal: bool) -> bool {
    let mut min = 255u8;
    let mut max = 0u8;
    let (start, end) = if horizontal {
        (a.max(0), b.min(img.width()))
    } else {
        (a.max(0), b.min(img.height()))
    };
    if end <= start {
        return false;
    }
    for i in start..end {
        let (x, y) = if horizontal { (i, idx) } else { (idx, i) };
        let v = img.get_pixel(x, y)[0];
        if v < min {
            min = v;
        }
        if v > max {
            max = v;
        }
        if max - min > TOLERANCIA_BORDA_UNIFORME {
            return false;
        }
    }
    true
}

fn desvio_padrao(img: &GrayImage) -> f64 {
    let n = (img.width() as f64) * (img.height() as f64);
    if n <= 0.0 {
        return 0.0;
    }
    let mut soma = 0.0;
    let mut soma2 = 0.0;
    for p in img.pixels() {
        let v = p[0] as f64;
        soma += v;
        soma2 += v * v;
    }
    ((soma2 / n) - (soma / n).powi(2)).max(0.0).sqrt()
}

fn aplicar_rois(raiz: &mut Value, alteracoes: &[Alteracao]) -> usize {
    let Some(rois) = raiz.get_mut("rois").and_then(Value::as_object_mut) else {
        return 0;
    };
    let mut total = 0;
    for alt in alteracoes {
        let Some(entrada) = rois.get_mut(&alt.nome).and_then(Value::as_object_mut) else {
            continue;
        };
        entrada.insert("x1".to_string(), Value::from(alt.roi_nova.x1));
        entrada.insert("y1".to_string(), Value::from(alt.roi_nova.y1));
        entrada.insert("x2".to_string(), Value::from(alt.roi_nova.x2));
        entrada.insert("y2".to_string(), Value::from(alt.roi_nova.y2));
        total += 1;
    }
    total
}

fn aplicar_pngs(alteracoes: &[Alteracao], templates_root: &Path) -> Result<usize, String> {
    let mut total = 0;
    for alt in alteracoes {
        let Some(color) = &alt.recorte_color else {
            continue;
        };
        if alt.caminho_png.as_os_str().is_empty() {
            continue;
        }
        if !alt.caminho_png.starts_with(templates_root) {
            crate::logerrln!(
                "[aviso] recorte ignorado para {}: caminho fora de {} ({})",
                alt.nome,
                templates_root.display(),
                alt.caminho_png.display()
            );
            continue;
        }
        if let Some(parent) = alt.caminho_png.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("falha criando {}: {e}", parent.display()))?;
        }
        color
            .save(&alt.caminho_png)
            .map_err(|e| format!("falha gravando {}: {e}", alt.caminho_png.display()))?;
        total += 1;
    }
    Ok(total)
}

fn normalizar_caminhos_templates(raiz: &mut Value) {
    let Some(rois) = raiz.get_mut("rois").and_then(Value::as_object_mut) else {
        return;
    };
    for entrada in rois.values_mut() {
        let Some(obj) = entrada.as_object_mut() else {
            continue;
        };
        for campo in ["template", "imagem"] {
            let Some(valor) = obj.get(campo).and_then(Value::as_str) else {
                continue;
            };
            let normalizado = valor.replace('\\', "/");
            let sufixo = normalizado
                .split_once("/templates/")
                .map(|(_, s)| s.to_string());
            if let Some(sufixo) = sufixo {
                obj.insert(
                    campo.to_string(),
                    Value::from(format!("templates/{sufixo}")),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn aparar_remove_bordas_uniformes() {
        let mut img = GrayImage::from_pixel(20, 20, Luma([128]));
        for y in 5..15 {
            for x in 5..15 {
                let v = if (x + y) % 2 == 0 { 0 } else { 255 };
                img.put_pixel(x, y, Luma([v]));
            }
        }
        let bbox = aparar_bordas_uniformes(&img).expect("deve recortar");
        assert_eq!(bbox, (5, 5, 10, 10));
    }

    #[test]
    fn apertar_roi_respeita_clamp_e_folga_das_escalas() {
        let achado = Match {
            x: 650,
            y: 1200,
            w: 100,
            h: 100,
            score: 0.99,
        };
        let roi = apertar_roi(achado, 5, 720, 1280);
        assert_eq!(roi.x2, 720);
        assert_eq!(roi.y2, 1280);
        assert!(achado.x - roi.x1 >= 5);
        assert!(roi.x1 <= achado.x && roi.y1 <= achado.y);
    }

    #[test]
    fn apertar_roi_margem_padrao_cobre_cento_e_seis_por_cento() {
        let achado = Match {
            x: 100,
            y: 100,
            w: 200,
            h: 100,
            score: 0.99,
        };
        let roi = apertar_roi(achado, 20, 720, 1280);
        assert_eq!((roi.x1, roi.y1, roi.x2, roi.y2), (80, 80, 320, 220));
    }
}

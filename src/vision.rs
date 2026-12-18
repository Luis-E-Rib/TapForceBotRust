use image::imageops::{self, FilterType};
use image::{GrayImage, RgbImage};
use rayon::prelude::*;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

pub const ESCALA_PADRAO: f32 = 1.0;
pub const ESCALAS_FALLBACK: [f32; 2] = [0.94, 1.06];
#[allow(dead_code)]
pub const ESCALAS_MATCH: [f32; 3] = [1.0, 0.94, 1.06];
const ESCALA_AUTO_MIN: f32 = 0.85;
const ESCALA_AUTO_MAX: f32 = 1.15;
const ESCALA_AUTO_PASSO: f32 = 0.02;
const ESCALA_AUTO_SCORE_MIN: f32 = 0.88;

static ESCALA_USUARIO: AtomicU32 = AtomicU32::new(0);
static ESCALA_CONFIG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

fn escala_usuario() -> Option<f32> {
    let bits = ESCALA_USUARIO.load(Ordering::Relaxed);
    if bits == 0 {
        None
    } else {
        Some(f32::from_bits(bits))
    }
}

fn guardar_escala_usuario(escala: f32) {
    if cfg!(test) || !(ESCALA_AUTO_MIN..=ESCALA_AUTO_MAX).contains(&escala) {
        return;
    }
    ESCALA_USUARIO.store(escala.to_bits(), Ordering::Relaxed);
    let Ok(mut guard) = ESCALA_CONFIG_PATH.lock() else {
        return;
    };
    if guard.is_none() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("config").is_dir() || dir.join("templates").is_dir() {
                    *guard = Some(dir.join("config/escala.json"));
                }
            }
        }
    }
    if guard.is_none() {
        *guard = Some(PathBuf::from("config/escala.json"));
    }
    let Some(caminho) = guard.as_ref() else {
        return;
    };
    if let Some(parent) = caminho.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let valor = serde_json::json!({ "escala": escala });
    if let Ok(texto) = serde_json::to_string_pretty(&valor) {
        let _ = fs::write(caminho, format!("{texto}\n"));
    }
}

/// Carrega a escala automatica salva pelo usuario (se existir) e define o
/// arquivo onde novas escalas descobertas serao gravadas.
pub fn iniciar_auto_escala(caminho: &Path) -> Option<f32> {
    if let Ok(mut guard) = ESCALA_CONFIG_PATH.lock() {
        *guard = Some(caminho.to_path_buf());
    }
    let texto = fs::read_to_string(caminho).ok()?;
    let valor: Value = serde_json::from_str(&texto).ok()?;
    let escala = valor.get("escala").and_then(Value::as_f64)? as f32;
    if !(ESCALA_AUTO_MIN..=ESCALA_AUTO_MAX).contains(&escala) {
        return None;
    }
    ESCALA_USUARIO.store(escala.to_bits(), Ordering::Relaxed);
    Some(escala)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roi {
    pub x1: u32,
    pub y1: u32,
    pub x2: u32,
    pub y2: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub score: f32,
}

#[derive(Clone, Debug)]
pub struct Template {
    #[allow(dead_code)]
    pub nome: String,
    pub imagem: GrayImage,
    pub roi: Option<Roi>,
    pub margem: u32,
    pub threshold: f32,
}

impl Template {
    pub fn carregar(
        nome: impl Into<String>,
        caminho: impl AsRef<std::path::Path>,
        roi: Option<Roi>,
        threshold: f32,
    ) -> Result<Self, String> {
        let img = image::open(caminho.as_ref())
            .map_err(|e| format!("template invalido {}: {e}", caminho.as_ref().display()))?
            .to_luma8();
        if img.width() == 0 || img.height() == 0 {
            return Err("template vazio".to_string());
        }
        Ok(Self {
            nome: nome.into(),
            imagem: img,
            roi,
            margem: 0,
            threshold,
        })
    }
}

/// Grayscale and integral images computed once per captured frame.
pub struct PreparedFrame {
    gray: GrayImage,
    integral_soma: Vec<f64>,
    integral_soma2: Vec<f64>,
    width: u32,
    height: u32,
}

impl PreparedFrame {
    pub fn new(frame: &RgbImage) -> Self {
        Self::from_gray(imageops::grayscale(frame))
    }

    pub fn from_gray(gray: GrayImage) -> Self {
        let (width, height) = gray.dimensions();
        let (integral_soma, integral_soma2) = integral_imagem(&gray);
        Self {
            gray,
            integral_soma,
            integral_soma2,
            width,
            height,
        }
    }

    pub fn gray(&self) -> &GrayImage {
        &self.gray
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

#[allow(dead_code)]
pub fn detectar(frame: &RgbImage, template: &Template) -> Option<Match> {
    let prepared = PreparedFrame::new(frame);
    detectar_preparado(&prepared, template)
}

pub fn detectar_preparado(prepared: &PreparedFrame, template: &Template) -> Option<Match> {
    let usuario = escala_usuario();
    if let Some(escala) = usuario {
        if let Some(m) = tentar_escala(prepared, template, escala) {
            return Some(m);
        }
    }
    if usuario.is_none() || (usuario.unwrap_or(1.0) - ESCALA_PADRAO).abs() > 1e-4 {
        if let Some(m) = tentar_escala(prepared, template, ESCALA_PADRAO) {
            return Some(m);
        }
    }
    for &escala in &ESCALAS_FALLBACK {
        if let Some(u) = usuario {
            if (u - escala).abs() < 0.005 {
                continue;
            }
        }
        if let Some(m) = tentar_escala(prepared, template, escala) {
            if template.nome.starts_with("ancora_")
                && usuario.is_none()
                && m.score >= ESCALA_AUTO_SCORE_MIN
            {
                guardar_escala_usuario(escala);
            }
            return Some(m);
        }
    }
    if !template.nome.starts_with("ancora_") || usuario.is_some() {
        return None;
    }
    let mut melhor: Option<(Match, f32)> = None;
    let mut indice = 0u32;
    loop {
        let escala = ESCALA_AUTO_MIN + ESCALA_AUTO_PASSO * indice as f32;
        if escala > ESCALA_AUTO_MAX + 0.0001 {
            break;
        }
        indice += 1;
        let ja_tentada = (escala - ESCALA_PADRAO).abs() < 0.005
            || ESCALAS_FALLBACK
                .iter()
                .any(|fallback| (escala - *fallback).abs() < 0.005);
        if ja_tentada {
            continue;
        }
        if let Some(m) = tentar_escala(prepared, template, escala) {
            if m.score >= ESCALA_AUTO_SCORE_MIN
                && melhor
                    .as_ref()
                    .map_or(true, |(atual, _)| m.score > atual.score)
            {
                melhor = Some((m, escala));
            }
        }
    }
    if let Some((m, escala)) = melhor {
        guardar_escala_usuario(escala);
        Some(m)
    } else {
        None
    }
}

fn tentar_escala(prepared: &PreparedFrame, template: &Template, escala: f32) -> Option<Match> {
    let (imagem, expandir) = template_escalado(template, escala);
    buscar(
        prepared,
        &imagem,
        template.roi,
        template.threshold,
        expandir.saturating_add(template.margem),
    )
}

fn template_escalado(template: &Template, escala: f32) -> (GrayImage, u32) {
    if escala == ESCALA_PADRAO {
        (template.imagem.clone(), 0)
    } else {
        let nw = ((template.imagem.width() as f32 * escala).round() as u32).max(1);
        let nh = ((template.imagem.height() as f32 * escala).round() as u32).max(1);
        let redimensionada = imageops::resize(&template.imagem, nw, nh, FilterType::Triangle);
        let maior = nw.max(nh) as f32;
        let expandir = ((maior * (escala - 1.0).abs()).round() as u32)
            .max(2)
            .saturating_add(2);
        (redimensionada, expandir)
    }
}

#[allow(dead_code)]
pub fn detectar_preparado_com_escalas(
    prepared: &PreparedFrame,
    template: &Template,
    escalas: &[f32],
) -> Option<Match> {
    let mut melhor: Option<Match> = None;

    for &escala in escalas {
        let (imagem, expandir) = template_escalado(template, escala);

        if let Some(m) = buscar(
            prepared,
            &imagem,
            template.roi,
            template.threshold,
            expandir.saturating_add(template.margem),
        ) {
            if melhor.map_or(true, |atual| m.score > atual.score) {
                melhor = Some(m);
            }
            if escala == ESCALA_PADRAO {
                break;
            }
        }
    }

    melhor
}

#[allow(dead_code)]
pub fn detectar_gray(frame: &GrayImage, template: &Template) -> Option<Match> {
    let prepared = PreparedFrame::from_gray(frame.clone());
    detectar_preparado(&prepared, template)
}

fn buscar(
    prepared: &PreparedFrame,
    imagem: &GrayImage,
    roi: Option<Roi>,
    threshold: f32,
    expandir: u32,
) -> Option<Match> {
    buscar_detalhado(prepared, imagem, roi, threshold, expandir).0
}

/// Match a template image inside a ROI using only the given image and returns
/// `(best_match, second_peak_outside_match)`. Used by ROI calibration.
pub fn detectar_imagem_com_segundo(
    prepared: &PreparedFrame,
    imagem: &GrayImage,
    roi: Option<Roi>,
) -> (Option<Match>, Option<f32>) {
    buscar_com_segundo(prepared, imagem, roi, 0.0, 0, true)
}

fn buscar_detalhado(
    prepared: &PreparedFrame,
    imagem: &GrayImage,
    roi: Option<Roi>,
    threshold: f32,
    expandir: u32,
) -> (Option<Match>, Option<f32>) {
    buscar_com_segundo(prepared, imagem, roi, threshold, expandir, false)
}

fn buscar_com_segundo(
    prepared: &PreparedFrame,
    imagem: &GrayImage,
    roi: Option<Roi>,
    threshold: f32,
    expandir: u32,
    com_segundo: bool,
) -> (Option<Match>, Option<f32>) {
    let (fw, fh) = prepared.dimensions();
    let (tw, th) = imagem.dimensions();
    if tw == 0 || th == 0 || fw == 0 || fh == 0 {
        return (None, None);
    }

    let (x1, y1, x2, y2) = match roi {
        Some(r) => (
            r.x1.saturating_sub(expandir).min(fw),
            r.y1.saturating_sub(expandir).min(fh),
            r.x2.saturating_add(expandir).min(fw),
            r.y2.saturating_add(expandir).min(fh),
        ),
        None => (0, 0, fw, fh),
    };
    if x2 <= x1 || y2 <= y1 {
        return (None, None);
    }
    let (rw, rh) = (x2 - x1, y2 - y1);
    if tw > rw || th > rh {
        return (None, None);
    }

    let (soma_t, soma_t2) = estatisticas(imagem);
    let n = (tw as f64) * (th as f64);
    let var_t = soma_t2 - soma_t * soma_t / n;
    if var_t <= 1e-9 {
        return (None, None);
    }

    let Some((score, melhor_x, melhor_y)) =
        melhor_posicao(prepared, imagem, x1, y1, rw, rh, soma_t, var_t, n, None)
    else {
        return (None, None);
    };
    if score < threshold {
        return (None, None);
    }

    let segundo = if com_segundo {
        melhor_posicao(
            prepared,
            imagem,
            x1,
            y1,
            rw,
            rh,
            soma_t,
            var_t,
            n,
            Some((melhor_x, melhor_y, tw, th)),
        )
        .map(|(score, _, _)| score)
    } else {
        None
    };

    (
        Some(Match {
            x: x1 + melhor_x,
            y: y1 + melhor_y,
            w: tw,
            h: th,
            score,
        }),
        segundo,
    )
}

/// Maior coeficiente de correlacao normalizada do template dentro da regiao.
/// `excluir` = (x, y, w, h) em coordenadas locais da ROI a ignorar (2o pico).
#[allow(clippy::too_many_arguments)]
fn melhor_posicao(
    prepared: &PreparedFrame,
    imagem: &GrayImage,
    x1: u32,
    y1: u32,
    rw: u32,
    rh: u32,
    soma_t: f64,
    var_t: f64,
    n: f64,
    excluir: Option<(u32, u32, u32, u32)>,
) -> Option<(f32, u32, u32)> {
    let (fw, _) = prepared.dimensions();
    let (tw, th) = imagem.dimensions();
    let tw_usize = tw as usize;
    let th_usize = th as usize;
    let t_data = imagem.as_raw();
    let g_data = prepared.gray().as_raw();
    let fw_usize = fw as usize;
    let max_x = (rw - tw) as usize;
    let max_y = (rh - th) as usize;

    (0..=max_y)
        .into_par_iter()
        .filter_map(|y_out| {
            let gy = y1 as usize + y_out;
            let mut melhor_linha: Option<(f32, u32, u32)> = None;
            for x_out in 0..=max_x {
                if let Some((bx, by, bw, bh)) = excluir {
                    let x = x_out as u32;
                    let y = y_out as u32;
                    if x < bx + bw && x + tw > bx && y < by + bh && y + th > by {
                        continue;
                    }
                }
                let gx = x1 as usize + x_out;
                let mut soma_ti: i64 = 0;
                for ty in 0..th_usize {
                    let trecho_t = &t_data[ty * tw_usize..(ty + 1) * tw_usize];
                    let base = (gy + ty) * fw_usize + gx;
                    let trecho_i = &g_data[base..base + tw_usize];
                    let mut parcial: i32 = 0;
                    for (&t, &i) in trecho_t.iter().zip(trecho_i.iter()) {
                        parcial += (t as i32) * (i as i32);
                    }
                    soma_ti += parcial as i64;
                }
                let soma_i =
                    soma_retangulo(&prepared.integral_soma, fw, gx as u32, gy as u32, tw, th);
                let soma_i2 =
                    soma_retangulo(&prepared.integral_soma2, fw, gx as u32, gy as u32, tw, th);
                let var_i = soma_i2 - soma_i * soma_i / n;
                if var_i <= 1e-9 {
                    continue;
                }
                let numerador = soma_ti as f64 - soma_t * soma_i / n;
                let score = (numerador / (var_t * var_i).sqrt()) as f32;
                if !score.is_finite() {
                    continue;
                }
                let score = score.clamp(-1.0, 1.0);
                if melhor_linha.map_or(true, |(m, _, _)| score > m) {
                    melhor_linha = Some((score, x_out as u32, y_out as u32));
                }
            }
            melhor_linha
        })
        .max_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| b.1.cmp(&a.1))
        })
}

fn estatisticas(img: &GrayImage) -> (f64, f64) {
    let mut soma = 0.0;
    let mut soma2 = 0.0;
    for pixel in img.pixels() {
        let v = pixel[0] as f64;
        soma += v;
        soma2 += v * v;
    }
    (soma, soma2)
}

fn integral_imagem(img: &GrayImage) -> (Vec<f64>, Vec<f64>) {
    let (w, h) = img.dimensions();
    let stride = w as usize + 1;
    let mut soma = vec![0.0; stride * (h as usize + 1)];
    let mut soma2 = vec![0.0; stride * (h as usize + 1)];
    for y in 0..h as usize {
        let mut linha = 0.0;
        let mut linha2 = 0.0;
        for x in 0..w as usize {
            let v = img.get_pixel(x as u32, y as u32)[0] as f64;
            linha += v;
            linha2 += v * v;
            let idx = (y + 1) * stride + (x + 1);
            soma[idx] = soma[y * stride + (x + 1)] + linha;
            soma2[idx] = soma2[y * stride + (x + 1)] + linha2;
        }
    }
    (soma, soma2)
}

fn soma_retangulo(integral: &[f64], largura_imagem: u32, x: u32, y: u32, w: u32, h: u32) -> f64 {
    let stride = largura_imagem as usize + 1;
    let x1 = x as usize;
    let y1 = y as usize;
    let x2 = x1 + w as usize;
    let y2 = y1 + h as usize;
    integral[y2 * stride + x2] + integral[y1 * stride + x1]
        - integral[y1 * stride + x2]
        - integral[y2 * stride + x1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn gray_com_retangulo(w: u32, h: u32, x0: u32, y0: u32, tw: u32, th: u32) -> GrayImage {
        let mut img = GrayImage::from_pixel(w, h, Luma([0]));
        for y in y0..y0 + th {
            for x in x0..x0 + tw {
                let v = (17 + ((x - x0) * 13 + (y - y0) * 29) % 220) as u8;
                img.put_pixel(x, y, Luma([v]));
            }
        }
        img
    }

    fn template_de(tw: u32, th: u32) -> GrayImage {
        let mut img = GrayImage::new(tw, th);
        for y in 0..th {
            for x in 0..tw {
                let v = (17 + (x * 13 + y * 29) % 220) as u8;
                img.put_pixel(x, y, Luma([v]));
            }
        }
        img
    }

    #[test]
    fn encontra_template_dentro_da_roi_com_offset() {
        let frame = gray_com_retangulo(200, 150, 40, 30, 32, 24);
        let template = Template {
            nome: "t".into(),
            imagem: template_de(32, 24),
            roi: Some(Roi {
                x1: 20,
                y1: 10,
                x2: 120,
                y2: 90,
            }),
            margem: 0,
            threshold: 0.8,
        };
        let m = detectar_gray(&frame, &template).expect("match");
        assert_eq!((m.x, m.y), (40, 30));
        assert!(m.score > 0.99, "score={}", m.score);
    }

    #[test]
    fn roi_sem_o_template_nao_casa() {
        let frame = gray_com_retangulo(200, 150, 40, 30, 32, 24);
        let template = Template {
            nome: "t".into(),
            imagem: template_de(32, 24),
            roi: Some(Roi {
                x1: 120,
                y1: 90,
                x2: 200,
                y2: 150,
            }),
            margem: 0,
            threshold: 0.8,
        };
        assert!(detectar_gray(&frame, &template).is_none());
    }

    #[test]
    fn threshold_acima_do_score_rejeita() {
        let frame = gray_com_retangulo(200, 150, 40, 30, 32, 24);
        let template = Template {
            nome: "t".into(),
            imagem: template_de(32, 24),
            roi: None,
            margem: 0,
            threshold: 1.01,
        };
        assert!(detectar_gray(&frame, &template).is_none());
    }

    #[test]
    fn template_maior_que_roi_retorna_none_sem_panico() {
        let frame = gray_com_retangulo(100, 100, 10, 10, 50, 50);
        let template = Template {
            nome: "t".into(),
            imagem: template_de(60, 60),
            roi: Some(Roi {
                x1: 0,
                y1: 0,
                x2: 40,
                y2: 40,
            }),
            margem: 0,
            threshold: 0.5,
        };
        assert!(detectar_gray(&frame, &template).is_none());
    }

    #[test]
    fn fundo_liso_nao_gera_falso_positivo() {
        let frame = GrayImage::from_pixel(120, 120, Luma([180]));
        let template = Template {
            nome: "t".into(),
            imagem: template_de(30, 30),
            roi: None,
            margem: 0,
            threshold: 0.5,
        };
        assert!(detectar_gray(&frame, &template).is_none());
    }

    #[test]
    fn caminho_padrao_tenta_escalas_fallback() {
        let base = template_de(80, 60);
        let escalado = imageops::resize(&base, 85, 64, FilterType::Triangle);
        let mut frame = GrayImage::from_pixel(180, 150, Luma([0]));
        imageops::replace(&mut frame, &escalado, 30, 30);
        let template = Template {
            nome: "t".into(),
            imagem: base.clone(),
            roi: None,
            margem: 0,
            threshold: 0.9,
        };
        let preparado = PreparedFrame::from_gray(frame);
        let m = detectar_preparado(&preparado, &template)
            .expect("match por fallback embutido em detectar_preparado");
        assert!(m.score >= 0.9);
        assert_eq!((m.x, m.y), (30, 30));
    }

    #[test]
    fn auto_escala_encontra_ancora_fora_das_escalas_fallback() {
        let base = GrayImage::from_fn(40, 30, |x, y| Luma([(((x * 4 + y * 3) % 240) + 10) as u8]));
        let ampliado = imageops::resize(&base, 44, 33, FilterType::Triangle);
        let mut frame = GrayImage::from_pixel(140, 100, Luma([0]));
        imageops::replace(&mut frame, &ampliado, 30, 20);
        let prepared = PreparedFrame::from_gray(frame);
        let template = Template {
            nome: "ancora_teste".into(),
            imagem: base,
            roi: Some(Roi {
                x1: 0,
                y1: 0,
                x2: 140,
                y2: 100,
            }),
            margem: 0,
            threshold: 0.9,
        };
        let achado = detectar_preparado(&prepared, &template)
            .expect("deve achar ancora com busca automatica de escala");
        assert!(achado.score >= 0.88, "score={}", achado.score);
    }

    #[test]
    fn prepared_frame_reutiliza_integrais_entre_escalas() {
        let base = template_de(80, 60);
        let escalado = imageops::resize(&base, 85, 64, FilterType::Triangle);
        let mut frame = GrayImage::from_pixel(180, 150, Luma([0]));
        imageops::replace(&mut frame, &escalado, 30, 30);
        let prepared = PreparedFrame::from_gray(frame);
        let template = Template {
            nome: "t".into(),
            imagem: base,
            roi: None,
            margem: 0,
            threshold: 0.9,
        };
        assert!(detectar_preparado_com_escalas(&prepared, &template, &[1.0]).is_none());
        let m = detectar_preparado(&prepared, &template).expect("match no fallback");
        assert!(m.score >= 0.9);
        assert_eq!((m.x, m.y), (30, 30));
    }
}

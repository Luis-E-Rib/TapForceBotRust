use crate::vision::{Roi, Template};
use image::imageops::{self, FilterType};
use image::{GrayImage, RgbImage};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static OCR_TMP_ID: AtomicU64 = AtomicU64::new(0);

const PSM_PADRAO: u32 = 7;
const UPSCALE_PADRAO: u32 = 4;
const CONF_MIN_PADRAO: f64 = 25.0;

pub fn ocr_numeros(regiao: Roi, frame: &RgbImage) -> Vec<i32> {
    ocr_numeros_com(regiao, frame, PSM_PADRAO, UPSCALE_PADRAO, CONF_MIN_PADRAO)
}

/// Texto comum (nao numerico) de uma regiao: ex. o nick de "Achado por: X".
/// Upscale + threshold simples (texto escuro vira preto) e Tesseract.
#[allow(dead_code)]
pub fn ocr_texto(regiao: Roi, frame: &RgbImage, upscale: u32, limiar: u8, psm: u32) -> String {
    ocr_texto_com_whitelist(regiao, frame, upscale, limiar, psm, None)
}

pub fn ocr_texto_com_whitelist(
    regiao: Roi,
    frame: &RgbImage,
    upscale: u32,
    limiar: u8,
    psm: u32,
    whitelist: Option<&str>,
) -> String {
    ocr_texto_bruto(regiao, frame, upscale, limiar, psm, whitelist)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn ocr_texto_bruto(
    regiao: Roi,
    frame: &RgbImage,
    upscale: u32,
    limiar: u8,
    psm: u32,
    whitelist: Option<&str>,
) -> String {
    let (fw, fh) = frame.dimensions();
    let x1 = regiao.x1.min(fw);
    let y1 = regiao.y1.min(fh);
    let x2 = regiao.x2.min(fw);
    let y2 = regiao.y2.min(fh);
    if x2 <= x1 || y2 <= y1 {
        return String::new();
    }
    let recorte = imageops::crop_imm(frame, x1, y1, x2 - x1, y2 - y1).to_image();
    let up = imageops::resize(
        &recorte,
        (recorte.width() * upscale).max(1),
        (recorte.height() * upscale).max(1),
        FilterType::CatmullRom,
    );
    let mut gray = imageops::grayscale(&up);
    for p in gray.pixels_mut() {
        p[0] = if p[0] > limiar { 255 } else { 0 };
    }
    tesseract_texto(&gray, psm, whitelist).unwrap_or_default()
}

fn ocr_numeros_com(
    regiao: Roi,
    frame: &RgbImage,
    psm: u32,
    upscale: u32,
    conf_min: f64,
) -> Vec<i32> {
    let (fw, fh) = frame.dimensions();
    let x1 = regiao.x1.min(fw);
    let y1 = regiao.y1.min(fh);
    let x2 = regiao.x2.min(fw);
    let y2 = regiao.y2.min(fh);
    if x2 <= x1 || y2 <= y1 {
        return Vec::new();
    }

    let recorte = imageops::crop_imm(frame, x1, y1, x2 - x1, y2 - y1).to_image();
    let up = imageops::resize(
        &recorte,
        (recorte.width() * upscale).max(1),
        (recorte.height() * upscale).max(1),
        FilterType::CatmullRom,
    );
    let mut gray = imageops::grayscale(&up);
    let mut hist = [0u32; 256];
    for p in gray.pixels() {
        hist[p[0] as usize] += 1;
    }
    let limiar = otsu_threshold(&hist);
    for p in gray.pixels_mut() {
        p[0] = if p[0] > limiar { 255 } else { 0 };
    }

    let id = OCR_TMP_ID.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from("/tmp/opencode");
    let _ = std::fs::create_dir_all(&dir);
    let caminho = dir.join(format!("ocr_{}_{}.png", std::process::id(), id));
    if gray.save(&caminho).is_err() {
        return Vec::new();
    }

    let saida = Command::new("tesseract")
        .arg(&caminho)
        .arg("stdout")
        .arg("--psm")
        .arg(psm.to_string())
        .arg("tsv")
        .output();
    let _ = std::fs::remove_file(&caminho);

    let Ok(saida) = saida else {
        return Vec::new();
    };
    if !saida.status.success() {
        return Vec::new();
    }

    let tsv = String::from_utf8_lossy(&saida.stdout);
    let mut numeros = Vec::new();
    for linha in tsv.lines().skip(1) {
        let colunas: Vec<&str> = linha.split('\t').collect();
        if colunas.len() < 12 {
            continue;
        }
        let conf = colunas[10].trim().parse::<f64>().unwrap_or(-1.0);
        let texto = colunas[11].trim();
        if conf <= conf_min || texto.is_empty() {
            continue;
        }
        numeros.extend(extrair_inteiros(texto));
    }
    numeros
}

pub struct LeituraBilhetes {
    pub bruto: String,
    #[allow(dead_code)]
    pub leituras: Vec<i32>,
    pub valor: Option<i32>,
}

#[allow(dead_code)]
pub fn ler_contador_bilhetes(
    frame: &RgbImage,
    templates: &HashMap<String, Template>,
) -> Option<i32> {
    ler_contador_bilhetes_detalhado(frame, templates).valor
}

pub fn ler_contador_bilhetes_detalhado(
    frame: &RgbImage,
    templates: &HashMap<String, Template>,
) -> LeituraBilhetes {
    let vazio = LeituraBilhetes {
        bruto: String::new(),
        leituras: Vec::new(),
        valor: None,
    };
    let roi = templates
        .get("contador_bilhetes_arena")
        .and_then(|t| t.roi)
        .unwrap_or(Roi {
            x1: 0,
            y1: 0,
            x2: 720,
            y2: 1280,
        });
    let (fw, fh) = frame.dimensions();
    let x1 = roi.x1.min(fw);
    let y1 = roi.y1.min(fh);
    let x2 = roi.x2.min(fw);
    let y2 = roi.y2.min(fh);
    if x2 <= x1 || y2 <= y1 {
        return vazio;
    }
    let recorte = imageops::crop_imm(frame, x1, y1, x2 - x1, y2 - y1).to_image();
    let cinza = imageops::grayscale(&recorte);
    let (cw, ch) = cinza.dimensions();
    // O contador e "X/Y": o numerador fica na faixa esquerda da ROI. Recortar
    // so essa faixa evita que o Tesseract leia o denominador/borda direita.
    let faixa_esq = (cw / 2).max(1);
    let cinza = imageops::crop_imm(&cinza, 0, 0, faixa_esq, ch).to_image();
    let (cw, ch) = cinza.dimensions();

    let cinza4 = imageops::resize(
        &cinza,
        (cw * 4).max(1),
        (ch * 4).max(1),
        FilterType::CatmullRom,
    );
    // Binariza ja em 4x: upscale de imagem binaria degrada a borda dos digitos.
    let otsu4 = otsu_binarizar(&cinza4, false);
    let otsu_inv4 = otsu_binarizar(&cinza4, true);

    let mut brutos = Vec::new();
    let mut leituras = Vec::new();
    let mut glifos = Vec::new();
    for imagem in [&cinza4, &otsu4, &otsu_inv4] {
        for psm in [13u32, 7, 6, 10] {
            let Some(texto) = tesseract_texto(imagem, psm, Some("0123456789/")) else {
                continue;
            };
            let limpo = texto.split_whitespace().collect::<Vec<_>>().join(" ");
            if !limpo.is_empty() {
                brutos.push(limpo);
            }
            if let Some(valor) = primeiro_digito_bilhete(&texto) {
                leituras.push(valor);
            }
        }
    }

    // Segunda opiniao: classifica o primeiro glifo do contador por template
    // matching, independente do Tesseract (que confunde 3 com 8/9).
    if let Some((x1g, y1g, x2g, y2g)) = primeiro_glifo_binario(&cinza) {
        let glifo = recortar_glifo(&cinza, x1g, y1g, x2g, y2g);
        if let Some((digito, score)) = classificar_glifo(&glifo) {
            if score >= 0.55 {
                glifos.push(digito);
                leituras.push(digito);
                brutos.push(format!("glifo={digito}(score={score:.3})"));
            }
        }
    }

    let bruto = brutos.join(" | ");
    if leituras.is_empty() {
        return LeituraBilhetes {
            bruto,
            leituras,
            valor: None,
        };
    }
    let mut contagens = [0usize; 10];
    for &n in &leituras {
        contagens[n as usize] += 1;
    }
    // O classificador de glifo tem prioridade quando empata/decide:
    // a borda do "3" costuma ser lida como 8/9 pelo Tesseract.
    let valor = if !glifos.is_empty() {
        let digito = glifos[0];
        let bonus = if contagens[digito as usize] >= 2 {
            2
        } else {
            0
        };
        let mut melhor = digito;
        let mut melhor_peso = contagens[digito as usize] + bonus;
        for n in 0..10usize {
            if contagens[n] > melhor_peso {
                melhor_peso = contagens[n];
                melhor = n as i32;
            }
        }
        Some(melhor)
    } else {
        let max = contagens.iter().copied().max().unwrap_or(0);
        leituras
            .iter()
            .copied()
            .find(|&n| contagens[n as usize] == max)
    };
    LeituraBilhetes {
        bruto,
        leituras,
        valor,
    }
}

/// Extrai a caixa dos digitos (ignorando icones/imagens a esquerda).
/// Usa o perfil de tinta: o icone costuma ser um bloco mais baixo/estreito
/// ou separado; os digitos vem em sequencia, alinhados na mesma altura.
/// Se so houver um bloco, devolve-o inteiro.
fn caixa_digitos(gray: &GrayImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = gray.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut hist = [0u32; 256];
    for p in gray.pixels() {
        hist[p[0] as usize] += 1;
    }
    let limiar = otsu_threshold(&hist);
    let tinta = |x: u32, y: u32| gray.get_pixel(x, y)[0] <= limiar;
    // Faixas horizontais com tinta, mantendo tambem a altura de cada faixa.
    let mut faixas: Vec<(u32, u32, u32, u32)> = Vec::new(); // (x1,x2,y1,y2)
    let mut em_faixa = false;
    let mut inicio = 0u32;
    for x in 0..w {
        let tem_tinta = (0..h).any(|y| tinta(x, y));
        if tem_tinta && !em_faixa {
            inicio = x;
            em_faixa = true;
        } else if !tem_tinta && em_faixa {
            if let Some((y1, y2)) = vertical_range(gray, &tinta, inicio, x, h) {
                faixas.push((inicio, x, y1, y2));
            }
            em_faixa = false;
        }
    }
    if em_faixa {
        if let Some((y1, y2)) = vertical_range(gray, &tinta, inicio, w, h) {
            faixas.push((inicio, w, y1, y2));
        }
    }
    if faixas.is_empty() {
        return None;
    }
    // Descarta faixas que nao se parecem com digitos: a altura dos digitos e a
    // maior do conjunto; faixas menores que 60% dela sao icones/ruido.
    let altura_max = faixas
        .iter()
        .map(|(_, _, y1, y2)| y2.saturating_sub(*y1))
        .max()
        .unwrap_or(0);
    let digitos: Vec<(u32, u32, u32, u32)> = faixas
        .into_iter()
        .filter(|(_, _, y1, y2)| {
            let alt = y2.saturating_sub(*y1);
            alt >= altura_max.saturating_sub(2) && alt * 10 >= altura_max * 6
        })
        .collect();
    if digitos.is_empty() {
        return None;
    }
    // Os digitos estao adjacentes; a caixa util e a primeira faixa do grupo
    // principal (primeiro digito do contador "X/Y") ou, se colados, o conjunto.
    let primeiro = digitos[0];
    Some((primeiro.0, primeiro.2, primeiro.1, primeiro.3))
}

fn vertical_range(
    gray: &GrayImage,
    tinta: &impl Fn(u32, u32) -> bool,
    x1: u32,
    x2: u32,
    h: u32,
) -> Option<(u32, u32)> {
    let mut y1 = h;
    let mut y2 = 0u32;
    for x in x1..x2 {
        for y in 0..h {
            if tinta(x, y) {
                y1 = y1.min(y);
                y2 = y2.max(y + 1);
            }
        }
    }
    let _ = gray;
    (y2 > y1 && x2 > x1).then_some((y1, y2))
}

/// Localiza o primeiro glifo (digito) do contador: ignora icones a esquerda
/// cuja altura seja menor que a dos digitos.
fn primeiro_glifo_binario(gray: &GrayImage) -> Option<(u32, u32, u32, u32)> {
    caixa_digitos(gray)
}

fn recortar_glifo(gray: &GrayImage, x1: u32, y1: u32, x2: u32, y2: u32) -> GrayImage {
    imageops::crop_imm(gray, x1, y1, x2 - x1, y2 - y1).to_image()
}

/// Classifica um glifo binario 0..9 por correlacao com modelos 5x7.
pub(crate) fn classificar_glifo(glifo: &GrayImage) -> Option<(i32, f32)> {
    let (w, h) = glifo.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut hist = [0u32; 256];
    for p in glifo.pixels() {
        hist[p[0] as usize] += 1;
    }
    let limiar = otsu_threshold(&hist);
    let mut bin = imageops::resize(glifo, 5, 7, FilterType::Triangle);
    for p in bin.pixels_mut() {
        // Normaliza para tinta=255 (glifo escuro em fundo claro na ROI).
        p[0] = if p[0] <= limiar { 255 } else { 0 };
    }
    let mut scores = [(0i32, f32::NEG_INFINITY); 10];
    for digito in 0..=9i32 {
        let modelo = modelo_digito(digito as u8);
        scores[digito as usize] = (digito, correlacao(&bin, &modelo));
    }
    // Desempate contextual do contador "X/3": 3 e 8/9 tem correlacao proxima;
    // o 3 tem traco inferior aberto a esquerda, o 8 fecha os dois lados e o 9
    // tem o miolo superior fechado. Usa a fracao de tinta nas bordas.
    let mut melhor = scores[0];
    for &(digito, score) in &scores {
        if score > melhor.1 {
            melhor = (digito, score);
        }
    }
    if melhor.0 == 8 || melhor.0 == 9 {
        let score3 = scores[3].1;
        if score3 >= melhor.1 - 0.08 {
            let tinta_esq_inf = tinta_borda(&bin, 0, 4, 5, 7);
            let tinta_esq_sup = tinta_borda(&bin, 0, 3, 5, 7);
            if melhor.0 == 8 && tinta_esq_inf < 0.35 && tinta_esq_sup >= 0.35 {
                melhor = (3, score3);
            } else if melhor.0 == 9 && tinta_esq_inf < 0.35 {
                melhor = (3, score3);
            }
        }
    }
    if melhor.1.is_finite() {
        Some(melhor)
    } else {
        None
    }
}

fn tinta_borda(img: &GrayImage, x1: u32, y1: u32, x2: u32, y2: u32) -> f32 {
    let mut total = 0u32;
    let mut tinta = 0u32;
    for y in y1.min(img.height())..y2.min(img.height()) {
        for x in x1.min(img.width())..x2.min(img.width()) {
            total += 1;
            if img.get_pixel(x, y)[0] > 128 {
                tinta += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        tinta as f32 / total as f32
    }
}

fn correlacao(a: &GrayImage, b: &GrayImage) -> f32 {
    let n = (a.width() as f64) * (a.height() as f64);
    let mut sa = 0.0;
    let mut sb = 0.0;
    let mut sa2 = 0.0;
    let mut sb2 = 0.0;
    let mut sab = 0.0;
    for (pa, pb) in a.pixels().zip(b.pixels()) {
        let va = pa[0] as f64;
        let vb = pb[0] as f64;
        sa += va;
        sb += vb;
        sa2 += va * va;
        sb2 += vb * vb;
        sab += va * vb;
    }
    let va = sa2 - sa * sa / n;
    let vb = sb2 - sb * sb / n;
    if va <= 1e-9 || vb <= 1e-9 {
        return 0.0;
    }
    ((sab - sa * sb / n) / (va * vb).sqrt()) as f32
}

/// Modelos 5x7 dos digitos (mesmo desenho do tapforce-ocr/Python).
fn modelo_digito(d: u8) -> GrayImage {
    let linhas: [&str; 7] = match d {
        0 => [
            "01110", "10001", "10001", "10001", "10001", "10001", "01110",
        ],
        1 => [
            "00001", "00001", "00001", "00001", "00001", "00001", "00001",
        ],
        2 => [
            "01110", "00001", "00001", "01110", "10000", "10000", "01110",
        ],
        3 => [
            "01110", "00001", "00001", "01110", "00001", "00001", "01110",
        ],
        4 => [
            "10001", "10001", "10001", "11111", "00001", "00001", "00001",
        ],
        5 => [
            "11111", "10000", "10000", "01110", "00001", "00001", "01110",
        ],
        6 => [
            "01110", "10000", "10000", "01110", "10001", "10001", "01110",
        ],
        7 => [
            "11111", "00001", "00001", "00001", "00001", "00001", "00001",
        ],
        8 => [
            "01110", "10001", "10001", "01110", "10001", "10001", "01110",
        ],
        9 => [
            "01110", "10001", "10001", "01110", "00001", "00001", "01110",
        ],
        _ => [
            "00000", "00000", "00000", "00000", "00000", "00000", "00000",
        ],
    };
    let mut img = GrayImage::from_pixel(5, 7, image::Luma([0]));
    for (y, linha) in linhas.iter().enumerate() {
        for (x, c) in linha.bytes().enumerate() {
            if c == b'1' {
                img.put_pixel(x as u32, y as u32, image::Luma([255]));
            }
        }
    }
    img
}

/// Conjunto de modelos digitais carregado uma vez (uso em testes e leitura).
#[allow(dead_code)]
pub(crate) fn modelos_digitos() -> [GrayImage; 10] {
    std::array::from_fn(|d| modelo_digito(d as u8))
}

pub(crate) fn primeiro_digito_bilhete(texto: &str) -> Option<i32> {
    // Mantem apenas digitos e '/': ruido como '|', 'l', espacos e quebras e
    // descartado antes do parse. Para "X/Y" vale o numero antes da barra.
    let limpo: String = texto
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '/')
        .collect();
    let parte_atual = match limpo.find('/') {
        Some(barra) => &limpo[..barra],
        None => limpo.as_str(),
    };
    let mut digitos: Vec<char> = parte_atual.chars().filter(|c| c.is_ascii_digit()).collect();
    // O Tesseract costuma ler a borda direita (denominador) como 8 final.
    while digitos.len() > 1 && digitos.last() == Some(&'8') {
        digitos.pop();
    }
    digitos
        .first()
        .and_then(|c| c.to_digit(10))
        .filter(|&v| v <= 9)
        .map(|v| v as i32)
}

fn otsu_binarizar(gray: &GrayImage, inverter: bool) -> GrayImage {
    let mut hist = [0u32; 256];
    for p in gray.pixels() {
        hist[p[0] as usize] += 1;
    }
    let limiar = otsu_threshold(&hist);
    let mut saida = gray.clone();
    for p in saida.pixels_mut() {
        let claro = p[0] > limiar;
        p[0] = if claro != inverter { 255 } else { 0 };
    }
    saida
}

fn tesseract_texto(gray: &GrayImage, psm: u32, whitelist: Option<&str>) -> Option<String> {
    let id = OCR_TMP_ID.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from("/tmp/opencode");
    let _ = std::fs::create_dir_all(&dir);
    let caminho = dir.join(format!("ocr_{}_{}.png", std::process::id(), id));
    if gray.save(&caminho).is_err() {
        return None;
    }
    let mut cmd = Command::new("tesseract");
    cmd.arg(&caminho)
        .arg("stdout")
        .arg("--psm")
        .arg(psm.to_string());
    if let Some(white) = whitelist {
        cmd.arg("-c")
            .arg(format!("tessedit_char_whitelist={white}"));
    }
    let saida = cmd.output();
    let _ = std::fs::remove_file(&caminho);
    let saida = saida.ok()?;
    if !saida.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&saida.stdout).to_string())
}

fn extrair_inteiros(texto: &str) -> Vec<i32> {
    let mut saida = Vec::new();
    let mut atual = String::new();
    for c in texto.chars() {
        if c.is_ascii_digit() {
            atual.push(c);
        } else if !atual.is_empty() {
            if let Ok(n) = atual.parse::<i32>() {
                saida.push(n);
            }
            atual.clear();
        }
    }
    if !atual.is_empty() {
        if let Ok(n) = atual.parse::<i32>() {
            saida.push(n);
        }
    }
    saida
}

fn otsu_threshold(hist: &[u32; 256]) -> u8 {
    let total: f64 = hist.iter().map(|&h| h as f64).sum();
    if total <= 0.0 {
        return 0;
    }
    let soma_total: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &h)| i as f64 * h as f64)
        .sum();
    let mut peso_fundo = 0.0;
    let mut soma_fundo = 0.0;
    let mut melhor_variancia = -1.0;
    let mut melhor = 0usize;
    for (i, &h) in hist.iter().enumerate() {
        peso_fundo += h as f64;
        if peso_fundo <= 0.0 {
            continue;
        }
        let peso_frente = total - peso_fundo;
        if peso_frente <= 0.0 {
            break;
        }
        soma_fundo += i as f64 * h as f64;
        let media_fundo = soma_fundo / peso_fundo;
        let media_frente = (soma_total - soma_fundo) / peso_frente;
        let diff = media_fundo - media_frente;
        let variancia = peso_fundo * peso_frente * diff * diff;
        if variancia > melhor_variancia {
            melhor_variancia = variancia;
            melhor = i;
        }
    }
    melhor as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otsu_separa_bimodal() {
        let mut hist = [0u32; 256];
        hist[10] = 100;
        hist[200] = 100;
        let t = otsu_threshold(&hist);
        assert!(t >= 10 && t < 200, "threshold={t}");
    }

    #[test]
    fn extrai_inteiros_de_texto() {
        assert_eq!(extrair_inteiros("152/300"), vec![152, 300]);
        assert_eq!(extrair_inteiros("PARA ABRIR: 25"), vec![25]);
        assert_eq!(extrair_inteiros("sem numero"), Vec::<i32>::new());
    }

    #[test]
    fn parse_bilhetes_x_y_primeiro_digito_e_ruido_de_borda() {
        assert_eq!(primeiro_digito_bilhete("3/3"), Some(3));
        assert_eq!(primeiro_digito_bilhete("0/3"), Some(0));
        assert_eq!(primeiro_digito_bilhete("3 / 3"), Some(3));
        assert_eq!(primeiro_digito_bilhete("2/3"), Some(2));
        assert_eq!(primeiro_digito_bilhete("1"), Some(1));
        assert_eq!(primeiro_digito_bilhete(" | 3/3 | "), Some(3));
        assert_eq!(primeiro_digito_bilhete("\n  |2/3|\n"), Some(2));
        assert_eq!(primeiro_digito_bilhete("| 3/3"), Some(3));
        assert_eq!(primeiro_digito_bilhete("l2/3"), Some(2));
        assert_eq!(primeiro_digito_bilhete("sem numero"), None);
        assert_eq!(primeiro_digito_bilhete("/"), None);
    }

    #[test]
    fn parse_bilhetes_usa_numerador_e_nunca_o_8_final() {
        assert_eq!(primeiro_digito_bilhete("1238"), Some(1));
        assert_eq!(primeiro_digito_bilhete("238"), Some(2));
        assert_eq!(primeiro_digito_bilhete("3738"), Some(3));
        assert_eq!(primeiro_digito_bilhete("3/3"), Some(3));
        assert_eq!(primeiro_digito_bilhete("2/3"), Some(2));
    }

    fn glifo_sintetico(d: u8, escala: u32) -> GrayImage {
        // Glifo escuro (0) em fundo claro (255), como na ROI real.
        let modelo = modelo_digito(d);
        let claro = image::GrayImage::from_fn(modelo.width(), modelo.height(), |x, y| {
            image::Luma([255 - modelo.get_pixel(x, y)[0]])
        });
        imageops::resize(&claro, 5 * escala, 7 * escala, FilterType::Triangle)
    }

    #[test]
    fn classifica_glifo_0_a_9_sem_confundir_3_com_8_ou_9() {
        for digito in 0..=9u8 {
            let glifo = glifo_sintetico(digito, 4);
            let (previsto, score) =
                classificar_glifo(&glifo).expect("classificacao deve retornar digito");
            assert_eq!(
                previsto, digito as i32,
                "glifo {digito} previsto {previsto} (score={score})"
            );
        }
        // "3" com uma pequena erosao nas bordas nao pode virar 8/9.
        let mut glifo3 = glifo_sintetico(3, 4);
        for y in 0..glifo3.height() {
            for x in 0..glifo3.width() {
                if glifo3.get_pixel(x, y)[0] < 128 && (x == 0 || y == glifo3.height() - 1) {
                    glifo3.put_pixel(x, y, image::Luma([255]));
                }
            }
        }
        let (previsto, score) = classificar_glifo(&glifo3).expect("glifo 3");
        assert_eq!(previsto, 3, "3 erodido previsto {previsto} (score={score})");
    }

    #[test]
    fn primeiro_glifo_encontra_3_em_contador_3_3() {
        // Monta uma ROI 74x36 similar a contador_bilhetes_arena com "3" e "3".
        let mut roi = GrayImage::from_pixel(74, 36, image::Luma([255]));
        let g3 = glifo_sintetico(3, 3);
        imageops::replace(&mut roi, &g3, 8, 6);
        imageops::replace(&mut roi, &g3, 45, 6);
        let (x1, y1, x2, y2) = primeiro_glifo_binario(&roi).expect("glifo deve ser encontrado");
        assert!(x1 >= 8 && x2 <= 30, "bbox x=({x1},{x2})");
        let glifo = recortar_glifo(&roi, x1, y1, x2, y2);
        let (previsto, score) = classificar_glifo(&glifo).expect("classifica 3");
        assert_eq!(previsto, 3, "previsto {previsto} score={score}");
    }
}

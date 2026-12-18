use image::imageops::{self, FilterType};
use image::{GrayImage, RgbImage};
use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const LARGURA_CANONICA: u32 = 720;
pub const ALTURA_CANONICA: u32 = 1280;

const ADB_TIMEOUT: Duration = Duration::from_secs(30);
const SCREENCAP_RETRIES: usize = 3;
const SCREENCAP_BACKOFF: Duration = Duration::from_millis(500);
const COLUNA_ATIVA_PERCENTIL: f64 = 99.5;
const COLUNA_ATIVA_LIMIAR: u8 = 40;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug)]
pub struct Adb {
    device: String,
    offset_x: u32,
    largura_util: u32,
    altura_util: u32,
    calibrado: bool,
    ultimo_png_offset: usize,
}

impl Adb {
    /// Resolve and validate the active ADB device. If `device` is absent, uses the
    /// first online device from `adb devices`.
    pub fn connect(device: Option<&str>) -> Result<Self, String> {
        let ativos = listar_dispositivos_ativos()?;

        let escolhido = match device.map(str::trim).filter(|d| !d.is_empty()) {
            Some(serial) => {
                if !ativos.iter().any(|a| a == serial) {
                    let mut cmd = Command::new("adb");
                    cmd.args(["connect", serial]);
                    let _ = run_command(cmd, Duration::from_secs(10));
                }
                serial.to_string()
            }
            None => ativos
                .into_iter()
                .next()
                .ok_or_else(|| "nenhum device ADB ativo em `adb devices`".to_string())?,
        };

        let mut cmd = Command::new("adb");
        cmd.args(["-s", &escolhido, "get-state"]);
        let estado = run_command(cmd, Duration::from_secs(10))?;
        if !estado.status.success() || String::from_utf8_lossy(&estado.stdout).trim() != "device" {
            return Err(format!(
                "device ADB '{escolhido}' nao esta ativo: {}",
                String::from_utf8_lossy(&estado.stderr).trim()
            ));
        }

        Ok(Self {
            device: escolhido,
            offset_x: 0,
            largura_util: LARGURA_CANONICA,
            altura_util: ALTURA_CANONICA,
            calibrado: false,
            ultimo_png_offset: 0,
        })
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn ultimo_png_offset(&self) -> usize {
        self.ultimo_png_offset
    }

    pub fn esperar(&self, segundos: f64) {
        if segundos > 0.0 {
            thread::sleep(Duration::from_secs_f64(segundos));
        }
    }

    pub fn back(&self) -> Result<(), String> {
        let saida = self.run(&["shell", "input", "keyevent", "KEYCODE_BACK"])?;
        if !saida.status.success() {
            return Err(format!(
                "KEYCODE_BACK falhou (codigo {:?}): {}",
                saida.status.code(),
                String::from_utf8_lossy(&saida.stderr).trim()
            ));
        }
        Ok(())
    }

    fn run(&self, args: &[&str]) -> Result<Output, String> {
        let mut cmd = Command::new("adb");
        cmd.arg("-s").arg(&self.device).args(args);
        run_command(cmd, ADB_TIMEOUT)
    }

    /// Captures one frame, strips any prefix before the PNG signature, decodes
    /// without OpenCV, and normalizes to 720x1280.
    pub fn screencap(&mut self) -> Result<RgbImage, String> {
        let mut ultimo_erro = String::new();
        for tentativa in 1..=SCREENCAP_RETRIES {
            let saida = self
                .run(&["exec-out", "screencap", "-p"])
                .map_err(|e| format!("screencap: {e}"))?;
            if saida.status.success() && !saida.stdout.is_empty() {
                match alinhar_png(&saida.stdout) {
                    Ok((png, offset)) => match image::load_from_memory(png) {
                        Ok(img) => {
                            self.ultimo_png_offset = offset;
                            let frame = self.normalizar_frame(img.to_rgb8());
                            return Ok(frame);
                        }
                        Err(exc) => ultimo_erro = format!("falha ao decodificar PNG: {exc}"),
                    },
                    Err(exc) => ultimo_erro = exc,
                }
            } else {
                ultimo_erro = format!(
                    "screencap retornou codigo {:?}: {}",
                    saida.status.code(),
                    String::from_utf8_lossy(&saida.stderr).trim()
                );
            }
            if tentativa < SCREENCAP_RETRIES {
                thread::sleep(SCREENCAP_BACKOFF * tentativa as u32);
            }
        }
        Err(ultimo_erro)
    }

    fn normalizar_frame(&mut self, frame: RgbImage) -> RgbImage {
        let (w, h) = frame.dimensions();
        if w == LARGURA_CANONICA && h == ALTURA_CANONICA {
            self.offset_x = 0;
            self.largura_util = LARGURA_CANONICA;
            self.altura_util = ALTURA_CANONICA;
            self.calibrado = true;
            return frame;
        }

        let gray: GrayImage = imageops::grayscale(&frame);
        let mut ativas = Vec::new();
        let mut coluna = Vec::with_capacity(h as usize);
        for x in 0..w {
            coluna.clear();
            for y in 0..h {
                coluna.push(gray.get_pixel(x, y)[0]);
            }
            coluna.sort_unstable();
            let idx = (((h.saturating_sub(1)) as f64 * COLUNA_ATIVA_PERCENTIL / 100.0).round()
                as usize)
                .min(coluna.len().saturating_sub(1));
            if coluna[idx] > COLUNA_ATIVA_LIMIAR {
                ativas.push(x);
            }
        }

        let (mut offset_x, mut largura_util) = match (ativas.first(), ativas.last()) {
            (Some(&x1), Some(&x2)) => (x1, x2 - x1 + 1),
            _ => (0, w),
        };

        let largura_alvo = ((h as f64) * 9.0 / 16.0).round() as u32;
        if largura_alvo > 0
            && (largura_util as f64 - largura_alvo as f64).abs() / largura_alvo as f64 > 0.05
        {
            let centro = offset_x + largura_util / 2;
            let metade = largura_alvo / 2;
            offset_x = centro
                .saturating_sub(metade)
                .min(w.saturating_sub(largura_alvo));
            largura_util = largura_alvo.min(w.saturating_sub(offset_x));
        }

        let recorte = imageops::crop_imm(
            &frame,
            offset_x.min(w.saturating_sub(1)),
            0,
            largura_util.min(w - offset_x.min(w.saturating_sub(1))),
            h,
        )
        .to_image();
        let canonico = imageops::resize(
            &recorte,
            LARGURA_CANONICA,
            ALTURA_CANONICA,
            FilterType::Triangle,
        );

        self.offset_x = offset_x;
        self.largura_util = largura_util;
        self.altura_util = h;
        self.calibrado = true;
        canonico
    }

    fn converter_coords(&mut self, x: i64, y: i64) -> Result<(i64, i64), String> {
        if !self.calibrado {
            self.screencap()?;
        }
        let real_x = self.offset_x as f64 + x as f64 * self.largura_util as f64 / 720.0;
        let real_y = y as f64 * self.altura_util as f64 / 1280.0;
        Ok((real_x.round() as i64, real_y.round() as i64))
    }

    pub fn tap(&mut self, x: i64, y: i64) -> Result<(), String> {
        let (rx, ry) = self.converter_coords(x, y)?;
        let saida = self.run(&["shell", "input", "tap", &rx.to_string(), &ry.to_string()])?;
        if !saida.status.success() {
            return Err(format!(
                "input tap falhou (codigo {:?}): {}",
                saida.status.code(),
                String::from_utf8_lossy(&saida.stderr).trim()
            ));
        }
        Ok(())
    }

    pub fn swipe(&mut self, x1: i64, y1: i64, x2: i64, y2: i64, ms: i64) -> Result<(), String> {
        let (rx1, ry1) = self.converter_coords(x1, y1)?;
        let (rx2, ry2) = self.converter_coords(x2, y2)?;
        let saida = self.run(&[
            "shell",
            "input",
            "swipe",
            &rx1.to_string(),
            &ry1.to_string(),
            &rx2.to_string(),
            &ry2.to_string(),
            &ms.to_string(),
        ])?;
        if !saida.status.success() {
            return Err(format!(
                "input swipe falhou (codigo {:?}): {}",
                saida.status.code(),
                String::from_utf8_lossy(&saida.stderr).trim()
            ));
        }
        Ok(())
    }
}

fn alinhar_png(buffer: &[u8]) -> Result<(&[u8], usize), String> {
    let Some(offset) = buffer
        .windows(PNG_SIGNATURE.len())
        .position(|janela| janela == PNG_SIGNATURE)
    else {
        let inicio = &buffer[..buffer.len().min(64)];
        let hex = inicio
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        return Err(format!(
            "assinatura PNG ausente no buffer ({} bytes); inicio: [{hex}] texto={:?}",
            buffer.len(),
            String::from_utf8_lossy(inicio)
        ));
    };
    Ok((&buffer[offset..], offset))
}

fn listar_dispositivos_ativos() -> Result<Vec<String>, String> {
    let mut cmd = Command::new("adb");
    cmd.arg("devices");
    let saida = run_command(cmd, Duration::from_secs(10))?;
    if !saida.status.success() {
        return Err(format!(
            "adb devices falhou: {}",
            String::from_utf8_lossy(&saida.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&saida.stdout)
        .lines()
        .skip(1)
        .filter_map(|linha| {
            let mut partes = linha.split_whitespace();
            let serial = partes.next()?;
            let estado = partes.next()?;
            (estado == "device").then(|| serial.to_string())
        })
        .collect())
}

fn run_command(mut cmd: Command, timeout: Duration) -> Result<Output, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("falha ao executar comando: {e}"))?;

    let mut stdout_pipe = child.stdout.take().ok_or("stdout indisponivel")?;
    let mut stderr_pipe = child.stderr.take().ok_or("stderr indisponivel")?;
    let stdout_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    let inicio = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if inicio.elapsed() < timeout => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "timeout ({:.0}s) executando adb",
                    timeout.as_secs_f64()
                ));
            }
            Err(e) => return Err(format!("erro aguardando adb: {e}")),
        }
    };

    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn normaliza_frame_largo_e_converte_coordenadas() {
        let mut frame = RgbImage::from_pixel(1920, 1080, Rgb([0, 0, 0]));
        for y in 0..1080 {
            for x in 656..1264 {
                frame.put_pixel(x, y, Rgb([100, 100, 100]));
            }
        }
        let mut adb = Adb {
            device: "test".into(),
            offset_x: 0,
            largura_util: LARGURA_CANONICA,
            altura_util: ALTURA_CANONICA,
            calibrado: false,
            ultimo_png_offset: 0,
        };
        let canonico = adb.normalizar_frame(frame);
        assert_eq!(canonico.dimensions(), (720, 1280));
        assert_eq!(adb.offset_x, 656);
        assert_eq!(adb.largura_util, 608);
        assert_eq!(adb.altura_util, 1080);
        assert!(adb.calibrado);
        assert_eq!(adb.converter_coords(360, 640).unwrap(), (960, 540));
    }

    #[test]
    fn alinhar_png_no_byte_zero() {
        let png = [PNG_SIGNATURE.as_slice(), b"dados"].concat();
        let (achado, offset) = alinhar_png(&png).unwrap();
        assert_eq!(offset, 0);
        assert_eq!(achado, png.as_slice());
    }

    #[test]
    fn alinhar_png_ignora_prefixo_longo_com_falsos_parciais() {
        let mut prefixo =
            b"driver warning: /vendor/etc/hwdata/amdgpu.ids: No such file or directory\n".to_vec();
        prefixo.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A]);
        prefixo.extend_from_slice(b" lixo ");
        prefixo.extend_from_slice(&[b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert!(prefixo.len() > 57);
        let png = [PNG_SIGNATURE.as_slice(), b"conteudo-png"].concat();
        let buffer = [prefixo.as_slice(), png.as_slice()].concat();

        let (achado, offset) = alinhar_png(&buffer).unwrap();
        assert_eq!(offset, prefixo.len());
        assert_eq!(achado, png.as_slice());
    }

    #[test]
    fn alinhar_png_sem_assinatura_retorna_erro_com_inicio() {
        let buffer = b"isto nao e um png e tem apenas texto";
        let erro = alinhar_png(buffer).unwrap_err();
        assert!(erro.contains("assinatura PNG ausente"));
        assert!(erro.contains("69 73 74 6F"));
    }
}

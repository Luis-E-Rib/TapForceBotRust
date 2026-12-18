# TapForceBotRust

Bot automatizado para **Tap Force** com interface gráfica em Rust. Controla o jogo via **ADB** e usa **Tesseract OCR** para leitura de textos/números na tela.

Repositório: https://github.com/Luis-E-Rib/TapForceBotRust

---

## Dependências obrigatórias

O bot não embute o ADB nem o Tesseract; ambos precisam estar instalados e disponíveis no `PATH` do sistema.

- **ADB (Android Platform Tools)**
  - Necessário para conectar ao emulador ou aparelho Android.
- **Tesseract OCR**
  - Necessário para leitura de nicks, ranking de dano e contadores.
- **Tap Force** rodando em um emulador Android ou dispositivo com depuração ADB habilitada.

---

## Windows

### 1. Instalar dependências

1. Baixe o **Android Platform Tools**:
   - https://developer.android.com/tools/releases/platform-tools
   - Extraia (ex.: `C:\platform-tools`) e adicione essa pasta ao `PATH`.
2. Baixe e instale o **Tesseract OCR**:
   - https://github.com/UB-Mannheim/tesseract/wiki
   - Durante a instalação, marque para adicionar o Tesseract ao `PATH` (ou adicione manualmente a pasta de instalação, normalmente `C:\Program Files\Tesseract-OCR`).
3. Abra um novo `Prompt de Comando`/PowerShell e teste:

```powershell
adb version
tesseract --version
```

### 2. Baixar o bot

1. Abra a página de releases:
   - https://github.com/Luis-E-Rib/TapForceBotRust/releases
2. Baixe o arquivo **`TapForceBotRust-windows.zip`**.
3. Extraia o zip em uma pasta, por exemplo `C:\TapForceBotRust`.
   - Mantenha a estrutura:

```text
TapForceBotRust/
├── TapForceBotRust.exe
├── templates/
└── config/
    ├── rois.json
    └── mecha.json
```

4. Execute **`TapForceBotRust.exe`**.

> Não mova apenas o `.exe`: ele resolve `templates/` e `config/` ao lado do executável.

### 3. Conectar o ADB

Se o emulador/aparelho estiver em rede:

```powershell
adb connect 192.168.0.100:5555
adb devices
```

Ajuste o IP/porta conforme o seu emulador. O dispositivo deve aparecer como `device`.

### 4. Configurar e iniciar

Na janela do bot:

1. **Endereco ADB**: informe o mesmo endereço usado no `adb connect` (ex.: `192.168.0.100:5555`) e clique em **Testar conexao**.
2. Aba **Execucao**: marque as rotinas desejadas (ex.: `lojas`, `arena`, `mecha_ag`, `modo_hard`). Defina `Max ciclos` (`0` = sem limite) e `Dry-run` se quiser apenas simular toques.
3. Aba **Mecha**:
   - **Meu nick**: nick da sua conta no jogo (ex.: `GDZINN`). Usado para identificar chefes próprios e comparar com o ranking de dano.
   - **Ataque médio 1x**: valor de ataque salvo para a rotina de progressão de mechas.
4. Clique em **Iniciar**.

As configurações do usuário são salvas automaticamente em `config/gui.json` e `config/mecha.json`.

### 5. Ajuste manual (plano B)

Se o layout do jogo/emulador mudar:

- Aba **Recortar**: permite capturar a tela, selecionar uma área, criar/atualizar um recorte em `config/rois.json` e o PNG em `templates/`.
- Essa alteração só ocorre quando você clica para salvar/criar manualmente; o bot não sobrescreve templates automaticamente.
- A auto-calibração de escala detecta ajustes pequenos de escala e salva o valor em `config/escala.json` caso a âncora case com confiança.

---

## Linux

### 1. Instalar dependências (Debian/Ubuntu)

```bash
sudo apt update
sudo apt install -y adb tesseract-ocr
```

Teste:

```bash
adb version
tesseract --version
```

### 2. Clonar e compilar

```bash
git clone https://github.com/Luis-E-Rib/TapForceBotRust.git
cd TapForceBotRust
cargo build --release
```

### 3. Rodar a partir do projeto

```bash
./target/release/TapForceBotRust
```

Durante desenvolvimento/execução local, o bot usa `config/` e `templates/` do diretório atual quando não estão ao lado do executável. Também é possível usar:

```bash
cargo run --release
```

### 4. Rodar como standalone (opcional)

Crie uma pasta com:

```text
TapForceBotRust/
├── TapForceBotRust
├── templates/
└── config/
    ├── rois.json
    └── mecha.json
```

Copie:

```bash
mkdir -p ~/TapForceBotRust/config
cp target/release/TapForceBotRust ~/TapForceBotRust/
cp -r templates ~/TapForceBotRust/
cp config/rois.json ~/TapForceBotRust/config/
cp config/mecha.example.json ~/TapForceBotRust/config/mecha.json
cd ~/TapForceBotRust
./TapForceBotRust
```

### 5. Conectar ADB

```bash
adb connect 192.168.0.100:5555
adb devices
```

Informe o endereço na GUI, teste a conexão, escolha as rotinas e clique em **Iniciar**.

---

## Arquivos de configuração

| Arquivo | Descrição |
| :--- | :--- |
| `config/rois.json` | Regiões de interesse e referências de templates usados na detecção. |
| `config/mecha.json` | Configuração do usuário para mechas (`minha_conta`, `ataque_medio_1x`, `pausa_sem_recurso_s`). Criado automaticamente com `minha_conta` vazio se não existir. |
| `config/mecha.example.json` | Exemplo genérico usado para distribuição. |
| `config/gui.json` | Preferências da GUI (dispositivo, rotinas selecionadas etc.). |
| `config/escala.json` | Escala auto-calibrada do emulador, quando necessária. |

`config/mecha.json`, `config/gui.json` e `config/escala.json` são configurações locais do usuário e não são versionados.

---

## Rotina de release (GitHub Actions)

O workflow `.github/workflows/release-windows.yml`:

- Compila em `windows-latest` com `cargo build --release`.
- Pode ser disparado manualmente (`workflow_dispatch`) ou por tag `v*`.
- Gera `TapForceBotRust-windows.zip` com o executável, `templates/`, `config/rois.json` e `config/mecha.example.json` renomeado para `config/mecha.json`.
- Publica o zip automaticamente no GitHub Releases quando uma tag `v*` é enviada.

Exemplo de release:

```bash
git tag v0.1.0
git push origin v0.1.0
```

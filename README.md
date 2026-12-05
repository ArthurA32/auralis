<p align="center">
  <img src="crates/jbl-desktop/icons/icon.png" alt="Auralis Logo" width="112" />
</p>

<h1 align="center">Auralis — Controle Acústico Bluetooth Nativo para Windows</h1>

<p align="center">
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.1.3-D4AF7A?style=for-the-badge&logo=github&logoColor=111214" alt="Release v1.1.3" />
  </a>
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Windows-x64_Nativo-0078D4?style=for-the-badge&logo=windows" alt="Windows x64" />
  </a>
  <img src="https://img.shields.io/badge/Rust_+_Tauri_v2-~6_MB_RAM_(Bandeja)-1F2228?style=for-the-badge&logo=rust&logoColor=D4AF7A" alt="Rust + Tauri v2" />
  <a href="https://github.com/ArthurA32">
    <img src="https://img.shields.io/badge/Criador-ArthurA32-1F2937?style=for-the-badge&logo=github" alt="Criador ArthurA32" />
  </a>
  <img src="https://img.shields.io/badge/Distribui%C3%A7%C3%A3o-Gratuita-5EC28A?style=for-the-badge" alt="Distribuição Gratuita" />
</p>

<p align="center">
  <strong>Auralis</strong> é um aplicativo nativo ultraleve para <strong>Windows</strong>, escrito do zero em <strong>Rust + WinRT Bluetooth LE</strong>, criado para controlar caixas de som portáteis compatíveis com protocolo Harman/JBL (<strong>PartyBoost, Auracast, Equalizador real, Bateria exata e Sons de aviso</strong>) direto do computador — sem depender do celular.
</p>

<p align="center">
  <img src="docs/screenshots/01_minhas_caixas.png" alt="Auralis - Tela Principal Minhas Caixas" width="100%" />
</p>

---

## 🎯 Por que o Auralis foi criado?

O **Auralis** nasceu de uma frustração real que todo usuário de caixas de som JBL no PC conhece:

> *"Mesmo sendo uma das maiores empresas de áudio do mundo, a JBL nunca disponibilizou o **JBL Portable** nem o **JBL One** para Windows. Quando uso minhas caixas ligadas no computador, eu era obrigado a pegar o celular toda hora — só para ligar o PartyBoost ou Auracast entre a Boombox 3, a Xtreme 4 e a Flip 7, conferir a bateria exata ou ajustar o equalizador. Como a fabricante nunca fez um aplicativo decente para PC, decidi desenvolver o **Auralis** do zero para resolver isso de vez."*

O objetivo do **Auralis** é direto: **abrir instantaneamente, falar o protocolo Bluetooth real direto com o silício das caixas, ter um visual sofisticado de equipamento Hi-Fi e funcionar 100% independente de smartphone, emulador ou servidor intermediário.**

- **Zero simulação / Zero fachada:** cada botão envia pacotes Bluetooth LE GATT reais (`0x0057` + protocolo binário `0xAA`) direto pelo adaptador Bluetooth do Windows.
- **Zero Electron pesado:** binário portátil único de apenas **~9,6 MB** em Rust nativo + WebView2 do próprio sistema.
- **Zero dependência do celular:** não usa ADB, espelhamento de tela, scrcpy nem ponte via smartphone.

---

## 📸 Demonstração Visual

| **Minhas Caixas & Descoberta BLE em Tempo Real** | **Multi-Caixas — Radar PartyBoost Ativo** |
| :---: | :---: |
| ![Minhas Caixas](docs/screenshots/01_minhas_caixas.png) | ![Multi-Caixas PartyBoost](docs/screenshots/02_multicaixas_partyboost.png) |

| **Multi-Caixas — Radar Auracast (Isolamento de Modelo)** | **Controle & Equalizador com Curva SVG em Tempo Real** |
| :---: | :---: |
| ![Multi-Caixas Auracast](docs/screenshots/03_multicaixas_auracast.png) | ![Controle e Equalizador](docs/screenshots/04_controle_equalizador.png) |

| **Auto-Updater Nativo via GitHub Releases (com SHA-256)** |
| :---: |
| ![Auto-Updater GitHub](docs/screenshots/05_auto_updater.png) |

---

## 📥 Download & Instalação

Baixe a versão oficial mais recente diretamente pelas Releases do GitHub:

👉 **[Baixar Auralis v1.1.3 Oficial (Instalador + Portátil)](https://github.com/ArthurA32/auralis/releases/latest)**

- **Instalador Windows (`Auralis_Setup_x64.exe` — ~5,7 MB — Recomendado):**
  - Instala em `%LOCALAPPDATA%\Auralis` (sem pedir permissão de Administrador / UAC);
  - Opção pronta para **iniciar automaticamente com o Windows minimizado na bandeja**;
  - Cria atalhos no Menu Iniciar e Área de Trabalho com desinstalador limpo.
- **Executável Portátil (`Auralis.exe`):** versão standalone sem instalação, também utilizada pelo Auto-Updater em 1 clique.
- **Consumo mínimo de RAM em segundo plano:** ao fechar a janela, o Auralis encerra o processo gráfico WebView2 por completo e mantém apenas o monitor nativo em Rust na bandeja (~6–10 MB de RAM).
- **Requisitos:** Windows 10/11 (x64) com adaptador Bluetooth 4.0+ / 5.x (testado em Intel AX210).

---

## ⚡ Primeiro Uso: Guia Rápido

1. **Abra o `Auralis.exe`:** o scanner Bluetooth LE (`0x0057`) inicia automaticamente em segundo plano.
2. **Ligue suas caixas por perto:** elas aparecem automaticamente em **Minhas Caixas** — inclusive caixas que **nem estão pareadas no áudio do Windows** (como a Flip 7).
3. **Clique em *Conectar Controle*:** uma sessão BLE GATT persistente é aberta sem derrubar o áudio A2DP que estiver tocando no PC, carregando bateria exata, firmware, sons de aviso e o equalizador nativo do modelo.
4. **Use a aba *Multi-Caixas*:** alterne entre **PartyBoost** e **Auracast** no topo para ligar/desligar grupos diretamente do computador.

---

## 🔊 Compatibilidade Validada em Hardware Real

Todo o protocolo wire-level do **Auralis** foi validado empiricamente em bancada com caixas físicas reais no Windows:

| Modelo | PID | Protocolos Suportados | Motor de Equalizador Nativo | Correções & Comportamento Validado |
| :--- | :---: | :---: | :---: | :--- |
| **JBL Boombox 3** | `0x206D` | **Somente PartyBoost** | 3 bandas (`-2` a `+2 dB`, `0x6C`/`0x6E`) | **Bug oficial corrigido:** o JSON original da Harman marcava erroneamente Auracast neste modelo; o Auralis bloqueia Auracast no núcleo e na UI. Sessão BLE persistente permite ligar e desligar PartyBoost sem derrubar A2DP. |
| **JBL Xtreme 4** | `0x20DC` | **PartyBoost + Auracast** | 5 bandas (`-6` a `+6 dB`, `0x97`/`0x99`) + Presets Q29 Biquad | Suporte completo aos dois protocolos com exclusão mútua respeitada pelo firmware. Exibe aviso transparente (*Bloqueada em Grupo*) quando o firmware trava o canal BLE em grupo ativo. |
| **JBL Flip 7** | `0x2107` | **Somente Auracast** | 7 bandas paramétrico float32 BE (`-6` a `+6 dB`, `0x97`/`0x99`) | **Deduplicação de MAC BLE rotativo:** a Flip 7 gira seu MAC BLE aleatório ao reiniciar ou entrar em modo pareamento; o Auralis identifica a caixa por `(PID, CRC-16/IBM)` e evita cards duplicados. |

> Outras caixas compatíveis com protocolo Harman `0x0057` / `0xAA` (Charge 5/6, Flip 6, Pulse 5, Go 4, Clip 5) também são detectadas pelo scanner BLE e têm leitura de telemetria básica suportada.

---

## 🌟 Funcionalidades & Engenharia de Destaque

### 1. 🔄 Auto-Updater Nativo via GitHub Releases (Padrão Arduino Turbo IDE)
- **Controle de versão unificado (`version.json`):** regra do odômetro decimal de 3 casas + número de Build sequencial sincronizado com `Cargo.toml` e `tauri.conf.json`.
- **Verificação silenciosa e imune a HTTP 403:** consulta `api.github.com/repos/ArthurA32/auralis/releases/latest` com fallback automático via redirect direto (`github.com/.../releases/latest` → `302`) para nunca sofrer rate-limit em redes CGNAT.
- **Download do instalador comprimido (`Auralis_Setup_x64.exe`, ~5,7 MB):** streaming em `%TEMP%` com barra de progresso em tempo real (MB + %) e **validação criptográfica SHA-256**.
- **Upgrade silencioso em 1 clique (`/UPDATE /AUTO_RESTART`):** ao clicar em *Instalar e Reiniciar Agora*, fecha o Bluetooth com segurança, pula todas as telas do wizard NSIS, atualiza os arquivos + versão no Painel de Controle do Windows **sem nenhuma janela preta de CMD** e reabre o Auralis atualizado automaticamente.

### 2. 🎛️ Equalizador Multi-Motor com Curva de Resposta SVG
- **Mesa vertical estilo estúdio** com curva Bezier SVG desenhada em tempo real conforme você ajusta cada faixa.
- Envia comandos nativos exatos para cada geração de DSP:
  - **Simple 3-Band** (`AA 6E`) para Boombox 3;
  - **Advanced 5-Band + Coeficientes IIR Biquad Q29** (`AA 97`) para Xtreme 4;
  - **Advanced 7-Band Parametric Float32 Big-Endian** (`AA 97` / `AA 99`) para Flip 7.
- Preserva o comportamento original do hardware (sem hacks que conflitam com o DSP da caixa).

### 3. 📡 Sessão BLE Persistente + Mini-Barra Inferior
- Ao manter o canal BLE GATT aberto na caixa principal, você consegue ativar **e desativar** PartyBoost/Auracast pelo PC sem perder o controle quando a caixa altera seu anúncio BLE para `ADV_NONCONN_IND`.
- Para caixas secundárias adicionadas em **Multi-Caixas**, o app replica a sequência exata: abre BLE temporário → envia `AA 6A 01 <modo>` → `AA 17 00` → fecha BLE imediatamente para liberar o rádio para sincronizar o áudio.
- **Mini-barra fixa no rodapé** mantém a caixa ativa sempre acessível com bateria, status e atalhos de 1 clique.

### 4. 🧹 Gestão Inteligente de Dispositivos
- Botão de **excluir** em todos os cards (online e offline) com ocultação de sessão + botão **Restaurar ocultas** para evitar que caixas próximas fiquem reaparecendo contra a sua vontade.
- Deduplicação automática via `CRC-16/IBM` do endereço Classic, impedindo duplicatas quando modelos mais novos rotacionam MAC BLE aleatório (RPA).

### 5. 🔔 Monitor de Bateria em Segundo Plano (Bandeja + Popup Flutuante Próprio)
- **Economia extrema de RAM (~6–10 MB):** ao fechar a janela ou iniciar com o Windows (`--minimized`), o processo WebView2 é totalmente encerrado, mantendo apenas o núcleo leve em Rust na bandeja do sistema (perto do relógio).
- **Monitoramento universal:** acompanha não apenas as suas caixas JBL via BLE `0x0057`, mas também **fones de ouvido e outros periféricos Bluetooth** conectados ao Windows (via `DEVPKEY_Bluetooth_Battery` nativo Win32 CfgMgr32 — zero PowerShell, < 2 ms).
- **Notificação popup própria no canto inferior direito:** quando qualquer caixa ou fone atingir o limite configurado (padrão **20%**, ajustável entre 10% e 30%), o próprio Auralis abre uma notificação flutuante discreta com som no canto inferior direito (estilo notificação do Windows, sem depender da Central de Ações nem do Assistente de Foco), avisando o **nome exato do dispositivo** e a **porcentagem** recomendando carregar — pausando ao passar o mouse e liberando 100% da RAM ao fechar.

---

## 🛠️ Arquitetura Técnica

```text
auralis/
├── crates/
│   ├── jbl-core/      # Engine pura em Rust: WinRT BLE/GATT, parser 0x0057, framing 0xAA, CRC-16 e 3 motores de EQ
│   ├── jbl-cli/       # CLI de diagnóstico e validação empírica em hardware real
│   └── jbl-desktop/   # Aplicativo Auralis (Tauri v2, Auto-Updater GitHub SHA-256 e interface Hi-Fi)
├── docs/
│   ├── screenshots/   # Capturas HD oficiais da interface
│   └── github-workflows/ # Templates CI/CD GitHub Actions (Windows x64)
└── scripts/
    └── release_tag.ps1   # Automação de bump de versão, testes, build, SHA-256 e Release
```

- **Backend & Bluetooth:** Rust (`windows` crate 0.58 WinRT BLE/GATT direto, `tokio`, `reqwest` + `rustls`, `sha2`)
- **Shell Nativo:** Tauri v2 + WebView2 do Windows (memória típica ~35–45 MB, executável único ~9,6 MB)
- **Interface:** HTML5 / CSS3 / Vanilla JS sem frameworks pesados, paleta autoral **Grafite Fosco & Champanhe Metálico** e fotos 3D reais das caixas por cor/modelo

---

## 🧪 Compilar & Publicar Localmente

Requisitos: Windows 10/11 (x64), Rust stable (`x86_64-pc-windows-msvc`) e MSVC Build Tools.

```powershell
# Rodar toda a suíte de testes unitários (CRC-16, parser BLE, 0xAA, EQ 7-bandas, deduplicação e SemVer/SHA-256)
cargo test --workspace

# Compilar o executável portátil otimizado
cargo build --release -p jbl-desktop
# Binário gerado em: target\release\auralis.exe
```

Para lançar uma nova versão com atualização automática (odômetro de versão + build + SHA-256 + GitHub Release):

```powershell
.\scripts\release_tag.ps1
```

---

## 🤝 Feedback e Suporte

Encontrou algum problema ou quer sugerir suporte a outro modelo de caixa?
- Abra uma [Issue no GitHub](https://github.com/ArthurA32/auralis/issues).

---

## 👨‍💻 Sobre o Criador & Filosofia do Projeto

- **Criador & Idealizador:** **Arthur ([@ArthurA32](https://github.com/ArthurA32))**
- **Engenharia & Automação:** **Antigravity**
- **Versão Vigente:** **v1.1.3 Oficial (Build #5)** (Instalador Windows x64 + Portátil)
- **Distribuição:** **100% Gratuito** para a comunidade.

> **Aviso Legal:** *Auralis* é um projeto independente de código aberto, sem afiliação, patrocínio ou endosso da Harman International ou JBL.

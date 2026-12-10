<p align="center">
  <img src="crates/jbl-desktop/icons/icon.png" alt="Auralis Logo" width="112" />
</p>

<h1 align="center">Auralis — Controle Acústico Bluetooth Nativo para Windows</h1>

<p align="center">
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.4.0-DFC08E?style=for-the-badge&logo=github&logoColor=08090B" alt="Release v1.4.0" />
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

- **Zero simulação / Zero fachada:** cada botão envia pacotes Bluetooth LE GATT reais (`0x0057` / `0xAA` e Protocolo 4 `0xFDDF` / `00 DD`) direto pelo adaptador Bluetooth do Windows.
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

👉 **[Baixar Auralis v1.4.0 Oficial (`Auralis_Setup_x64.exe`)](https://github.com/ArthurA32/auralis/releases/latest)**

- **Instalador Oficial Windows (`Auralis_Setup_x64.exe` — ~4,2 MB):**
  - Instala em `%LOCALAPPDATA%\Auralis` (sem pedir permissão de Administrador / UAC);
  - Opção pronta para **iniciar automaticamente com o Windows minimizado na bandeja**;
  - Cria atalhos no Menu Iniciar e Área de Trabalho com desinstalador limpo;
  - Também é o único pacote baixado e aplicado automaticamente pelo **Auto-Updater** (`/UPDATE /AUTO_RESTART`).
- **Consumo mínimo de RAM em segundo plano:** ao fechar a janela, o Auralis encerra o processo gráfico WebView2 por completo e mantém apenas o monitor nativo em Rust na bandeja (~6–10 MB de RAM).
- **Requisitos:** Windows 10/11 (x64) com adaptador Bluetooth 4.0+ / 5.x (testado em Intel AX210).

---

## ⚡ Primeiro Uso: Guia Rápido (Novo Painel Compacto Dock)

1. **Abra o `Auralis`:** ele abre em uma janela compacta estilo **Dock (`472 × 740`)** com acabamento **Obsidiana OLED** — pensada para ficar no canto do monitor sem ocupar a tela inteira à toa.
2. **Deck rápido no topo:** suas caixas aparecem automaticamente via scanner BLE (`0x0057`), mesmo que nem estejam pareadas no áudio do Windows (como a Flip 7). Clique em qualquer uma para abrir controle, bateria exata, sons de aviso e equalizador na mesma tela.
3. **Bloco *Multi-Caixas* integrado:** alterne entre **PartyBoost** e **Auracast** e conecte/desligue o grupo inteiro com **1 clique** sem precisar trocar de aba.
4. **Feche para a bandeja:** ao fechar a janela, o Auralis libera o WebView2 e fica monitorando a bateria de caixas e fones Bluetooth em segundo plano usando ~6 MB de RAM.

---

## 🔊 Compatibilidade — Todas as 25 Caixas JBL PartyBoost & Auracast

O catálogo do **Auralis v1.3.0** inclui todas as **25 caixas portáteis JBL com PartyBoost e/ou Auracast** do ecossistema oficial Harman (com **142 fotos 3D reais em WebP** cobrindo todas as cores de fábrica):

### 1. Validado em Bancada Real (Silício Físico)

| Modelo | PID | Protocolos Suportados | Motor de Equalizador Nativo | Correções & Comportamento Validado |
| :--- | :---: | :---: | :---: | :--- |
| **JBL Boombox 3** | `0x206D` | **Somente PartyBoost** (`0xAA`) | 3 bandas (`-2` a `+2 dB`, `0x6C`/`0x6E`) | **Bug oficial corrigido:** o JSON original da Harman marcava erroneamente Auracast neste modelo; o Auralis bloqueia Auracast no núcleo e na UI. Liga PartyBoost pelo PC em 1 clique; ver aviso abaixo sobre o travamento de BLE do firmware PartyBoost durante áudio em par. |
| **JBL Xtreme 4** | `0x20DC` | **PartyBoost + Auracast** (`0xAA`) | 5 bandas (`-6` a `+6 dB`, `0x97`/`0x99`) + Presets Q29 Biquad | Suporte completo aos dois protocolos com exclusão mútua respeitada pelo firmware. No **Auracast**, mantém BLE vivo 100% durante áudio; no **PartyBoost**, exibe o último EQ real salvo caso o firmware JBL feche o BLE durante áudio em par. |
| **JBL Flip 7** | `0x2107` | **Somente Auracast** (`0xAA`) | 7 bandas paramétrico float32 BE (`-6` a `+6 dB`, `0x97`/`0x99`) | **Deduplicação de MAC BLE rotativo + Auracast 100% ao vivo:** identificada por `(PID, CRC-16/IBM)` sem duplicar cards. Mesmo tocando áudio em grupo Auracast com a Xtreme 4, mantém túnel BLE vivo para bateria real, EQ e desligamento pelo PC. |

### 2. Família Clássica Protocolo `0x0057` / `0xAA` (14 Modelos Adicionais — Spec Oficial)

| Categoria | Modelos e PIDs Oficiais | Equalizador |
| :--- | :--- | :--- |
| **PartyBoost (sem EQ)** | **JBL Flip 5** (`0x1F31`), **JBL Pulse 4** (`0x1F56`) | — (Bateria, PartyBoost, Sons de aviso) |
| **PartyBoost + EQ 3 bandas** | **JBL Boombox 2** (`0x1F53`), **JBL Xtreme 3** (`0x202F`), **JBL Charge 5** (`0x2040`), **JBL Flip 6** (`0x204F`), **JBL Pulse 5** (`0x2050`) | 3 bandas (`-2` a `+2 dB`) |
| **Auracast + EQ 5 bandas** | **JBL Go 4** (`0x20E4` / `0x210A`), **JBL Go 4 DUO L/R** (`0x215C` / `0x2181`), **JBL Clip 5** (`0x20F5`) | 5 bandas + Presets Q29 Biquad |
| **Auracast + EQ 7 bandas** | **JBL Charge 6** (`0x20E3`), **JBL Tuner 3** (`0x214C`) | 7 bandas paramétrico + Presets oficiais |

### 3. Geração 2025/2026+ — Protocolo 4 (`00 DD` + Service Data `0xFDDF` Format 6) *(Experimental)*

> **Transparência técnica:** o motor do **Protocolo 4 (`00 DD` / `0xFDDF`)** foi implementado de forma 100% isolada do motor `0xAA` seguindo byte a byte a especificação oficial do SDK Harman (coberto por golden vectors e testes automatizados de remontagem multi-pacote, Auracast `0x2004`, bateria, sons de aviso `0x0C40` e ambos os formatos de EQ 7 bandas). Como ainda não passou por teste em hardware físico da linha 2025/2026+, está marcado como **experimental** — relatos de usuários com essas caixas são bem-vindos!

| Linha Protocolo 4 (Auracast-only) | Modelos e PIDs Oficiais | Motor de EQ 7 Bandas P4 |
| :--- | :--- | :--- |
| **Linha Flagship / Padrão** | **JBL Boombox 4** (`0x214E`), **JBL Xtreme 5** (`0x2169`), **JBL Pulse 6** (`0x218B`), **JBL Clip 6** (`0x21A2`) | `EQInfo (0x0E02)` float32 BE |
| **Linha Compacta / Essential** | **JBL Grip** (`0x2132`), **JBL Go 5** (`0x2168`), **JBL Charge Essential 3 SE** (`0x218A`), **JBL Flip Essential 3 SE** (`0x2185`) | `SetEQ (0x0E7F)` / `CustomEQData (0x0E7E)` |

---

## ⚠️ Limitação Conhecida do Firmware JBL: PartyBoost vs. Auracast no Windows

> **Importante:** Quando duas caixas estão pareadas em **PartyBoost** com áudio tocando e não respondem ao comando de desligar pelo PC, **o problema NÃO é do Auralis — é um comportamento/limitação do próprio firmware PartyBoost da JBL**, somado à arquitetura Bluetooth do Windows.

Realizamos uma bateria completa de testes wire-level em bancada com **Boombox 3, Xtreme 4 e Flip 7** reais ([veja o relatório técnico completo](docs/MAPEAMENTO_BANCADA_BLE.md)) e comprovamos exatamente o que o firmware das caixas faz:

1. **Ligar o PartyBoost pelo PC funciona normalmente:** o Auralis abre túneis BLE simultâneos nas caixas e ativa o grupo com 1 clique. Se a caixa estiver sozinha ou sem streaming de áudio em par, o Auralis consegue **ligar e desligar** normalmente via software.
2. **O que o firmware da JBL faz quando o áudio começa no PartyBoost:** assim que o áudio começa a tocar entre duas caixas em **PartyBoost** (ex.: Boombox 3 + Xtreme 4), o **firmware interno da própria JBL encerra forçadamente as sessões BLE GATT já abertas** (o Windows recebe `HRESULT 0x80000013 — RO_E_CLOSED`) e muda o anúncio do rádio para **`ADV_NONCONN_IND`** (recusando qualquer nova conexão BLE, inclusive após pausar o áudio).
3. **Por que o celular consegue e o Windows não:** no Android, o aplicativo oficial da JBL usa um túnel proprietário **GATT-over-BR/EDR** (sobre Bluetooth Classic). Porém, a pilha Bluetooth do **Windows não expõe GATT-over-BR/EDR** para aplicativos (validado empiricamente via WinRT e Winsock RFCOMM). Por isso, **nenhum aplicativo de Windows** consegue comandar caixas em PartyBoost depois que o firmware da JBL fecha o BLE durante áudio ativo — basta pressionar uma vez o botão físico **PartyBoost** na caixa para encerrar o grupo.
4. **No Auracast (ex.: Xtreme 4 + Flip 7), essa limitação NÃO existe!** O firmware mais moderno do **Auracast** mantém **ambos os túneis BLE 100% vivos mesmo com áudio tocando**, permitindo leitura em tempo real de bateria, EQ e ligar/desligar completo direto pelo Auralis.

| Capacidade com Áudio Tocando (2 Caixas) | PartyBoost (`Boombox 3 + Xtreme 4`) | Auracast (`Xtreme 4 + Flip 7`) |
| :--- | :---: | :---: |
| Abrir 2 sessões BLE simultâneas | ✅ Sim | ✅ Sim |
| Ligar o grupo em 1 clique pelo PC | ✅ Sim | ✅ Sim |
| Túneis BLE sobrevivem durante o áudio | ❌ **Firmware JBL fecha (`0x80000013` / `ADV_NONCONN`)** | ✅ **Sim — 100% vivos!** |
| Bateria real + EQ ao vivo nas 2 caixas | ⚠️ Exibe EQ real memorizado + beacon BLE | ✅ **Tempo real nas 2 caixas!** |
| Desligar grupo pelo PC sem tocar nos botões | ❌ Exige botão físico (limite do firmware JBL no Windows) | ✅ **100% via software nas 2 caixas!** |

---

## 🌟 Funcionalidades & Engenharia de Destaque

### 1. 🔄 Auto-Updater Nativo via GitHub Releases (Padrão Arduino Turbo IDE)
- **Controle de versão unificado (`version.json`):** regra do odômetro decimal de 3 casas + número de Build sequencial sincronizado com `Cargo.toml` e `tauri.conf.json`.
- **Verificação silenciosa e imune a HTTP 403:** consulta `api.github.com/repos/ArthurA32/auralis/releases/latest` com fallback automático via redirect direto (`github.com/.../releases/latest` → `302`) para nunca sofrer rate-limit em redes CGNAT.
- **Download do instalador comprimido (`Auralis_Setup_x64.exe`, ~4,2 MB):** streaming em `%TEMP%` com barra de progresso em tempo real (MB + %) e **validação criptográfica SHA-256**.
- **Upgrade silencioso em 1 clique (`/UPDATE /AUTO_RESTART`):** ao clicar em *Instalar e Reiniciar Agora*, fecha o Bluetooth com segurança, pula todas as telas do wizard NSIS, atualiza os arquivos + versão no Painel de Controle do Windows **sem nenhuma janela preta de CMD** e reabre o Auralis atualizado automaticamente.

### 2. 🎛️ Equalizador Multi-Motor com Curva de Resposta SVG
- **Mesa vertical estilo estúdio** com curva Bezier SVG desenhada em tempo real conforme você ajusta cada faixa.
- Envia comandos nativos exatos para cada geração de DSP:
  - **Simple 3-Band** (`AA 6E`) para Boombox 3;
  - **Advanced 5-Band + Coeficientes IIR Biquad Q29** (`AA 97`) para Xtreme 4;
  - **Advanced 7-Band Parametric Float32 Big-Endian** (`AA 97` / `AA 99`) para Flip 7.
- Preserva o comportamento original do hardware (sem hacks que conflitam com o DSP da caixa).

### 3. 📡 Motor BLE Multi-Sessão Simultânea + Grupos em 1 Clique
- O Auralis mantém múltiplas sessões BLE GATT abertas simultaneamente (`HashMap` por identidade canônica) sem precisar encerrar uma caixa para controlar ou consultar outra.
- Em **Multi-Caixas**, o botão **Conectar Grupo Completo** abre os túneis simultaneamente e envia `AA 6A 01 <modo>` com espaçamento calibrado de `600 ms`, evitando conflitos `Master + Master` e cliques repetidos.
- No **Auracast**, o botão **Desligar Grupo Completo** encerra todas as caixas na ordem `Slave → Master` diretamente pelo PC, mesmo com música tocando. No **PartyBoost**, o detector nativo de `RO_E_CLOSED (0x80000013)` limpa handles encerrados pelo firmware JBL preservando as caixas estáveis na tela e exibindo o último EQ real memorizado.
- **Mini-barra fixa no rodapé** mantém a caixa ativa sempre acessível com bateria, status e atalhos de 1 clique.

### 4. 🧹 Gestão Inteligente de Dispositivos
- Botão de **excluir** em todos os cards (online e offline) com ocultação de sessão + botão **Restaurar ocultas** para evitar que caixas próximas fiquem reaparecendo contra a sua vontade.
- Deduplicação automática via `CRC-16/IBM` do endereço Classic, impedindo duplicatas quando modelos mais novos rotacionam MAC BLE aleatório (RPA).

### 5. 🔔 Monitor de Bateria em Segundo Plano (Bandeja + Popup Flutuante Próprio)
- **Economia extrema de RAM (~6–10 MB):** ao fechar a janela ou iniciar com o Windows (`--minimized`), o processo WebView2 é totalmente encerrado, mantendo apenas o núcleo leve em Rust na bandeja do sistema (perto do relógio).
- **Monitoramento universal:** acompanha não apenas as suas caixas JBL via BLE `0x0057`, mas também **fones de ouvido e outros periféricos Bluetooth** conectados ao Windows (via `DEVPKEY_Bluetooth_Battery` nativo Win32 CfgMgr32 — zero PowerShell, < 2 ms).
- **Notificação popup própria no canto inferior direito:** quando qualquer caixa ou fone atingir o limite configurado (padrão **20%**, ajustável entre 10% e 30%), o próprio Auralis abre uma notificação flutuante discreta com som no canto inferior direito (estilo notificação do Windows, sem depender da Central de Ações nem do Assistente de Foco), avisando o **nome exato do dispositivo** e a **porcentagem** recomendando carregar — pausando ao passar o mouse e liberando 100% da RAM ao fechar.

### 6. 🎚️ Audio Sync Integrado (Multi-Saída WASAPI + Delay 1 ms + Volume Dual AVRCP)
- **Toca caixas de protocolos diferentes ao mesmo tempo:** ligue, por exemplo, a **Xtreme 4 + Flip 7 em Auracast** e a **Boombox 3 solo** no Bluetooth do Windows e sincronize o áudio nas **3 caixas simultaneamente** sem atraso nem eco!
- **Motor DSP Lock-Free em Rust puro (`crates/jbl-audio-sync`):**
  - Captura **WASAPI Loopback** com *Silence Render Client* (relógio travado a 100 pkt/s mesmo em pausas);
  - **Equalizador de Delay independente (1 ms, faixa `±500` ou `±1000 ms`)** com *Crossfade Cosseno Dual-Tap de 15 ms* (zero estalos ao arrastar ou ajustar pelas setas `← / →`), interpolação **Hermite 4-pontos** (`48 kHz ↔ 44.1 kHz`) e **Controlador PI Anti-Drift (ASRC)**;
  - **Pulso de Sincronia (Metrônomo)** integrado para calibrar o atraso de ouvido em segundos;
  - **Volume Dual estilo Samsung One UI:** volume físico **AVRCP** individual bidirecional por caixa (sincronizado com os botões `+ / -` das JBLs), **Volume Mestre Proporcional**, **Trim Digital (`-18` a `+6 dB`)** com *soft-limiter*, **Mudo (HW)**, **Solo** e **Fase 180°**;
  - **Ponte Virtual FxSound em 1 clique** via `IPolicyConfig::SetEndpointVisibility` + **Presets salvos** — e continua tocando normalmente mesmo quando o Auralis é minimizado para a bandeja!

---

## 🛠️ Arquitetura Técnica

```text
auralis/
├── crates/
│   ├── jbl-core/       # Engine pura em Rust: WinRT BLE/GATT, parser 0x0057 + 0xFDDF, framing 0xAA + P4 00 DD, CRC-16 e motores de EQ
│   ├── jbl-audio-sync/ # Motor WASAPI multi-saída: Loopback, DelayRingBuffer Lock-Free, Hermite, Anti-Drift PI e AVRCP Dual Volume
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
- **Interface:** Painel Compacto Dock (`472 × 740`) em HTML5 / CSS3 / Vanilla JS sem frameworks pesados, acabamento **Obsidiana OLED & Champanhe Dourado** e fotos 3D reais das caixas por cor/modelo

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
- **Versão Vigente:** **v1.2.0 Oficial (Build #10)** (`Auralis_Setup_x64.exe`)
- **Distribuição:** **100% Gratuito** para a comunidade.

> **Aviso Legal:** *Auralis* é um projeto independente de código aberto, sem afiliação, patrocínio ou endosso da Harman International ou JBL.

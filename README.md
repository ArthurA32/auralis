<p align="center">
  <img src="crates/jbl-desktop/icons/icon.png" alt="Auralis Logo" width="112" />
</p>

<h1 align="center">Auralis — Controle Acústico Bluetooth &amp; Audio Sync para Windows</h1>

<p align="center">
  <strong>🇧🇷 Português (Brasil)</strong> &nbsp;•&nbsp; <a href="README.en.md">🇺🇸 English</a>
</p>

<p align="center">
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.4.1-DFC08E?style=for-the-badge&logo=github&logoColor=08090B" alt="Release v1.4.1" />
  </a>
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Windows-x64_%26_ARM64_Nativo-0078D4?style=for-the-badge&logo=windows" alt="Windows x64 e ARM64 Nativo" />
  </a>
  <img src="https://img.shields.io/badge/Rust_+_Tauri_v2-~6_MB_RAM_(Bandeja)-1F2228?style=for-the-badge&logo=rust&logoColor=D4AF7A" alt="Rust + Tauri v2" />
  <a href="https://github.com/ArthurA32">
    <img src="https://img.shields.io/badge/Criador-ArthurA32-1F2937?style=for-the-badge&logo=github" alt="Criador ArthurA32" />
  </a>
  <img src="https://img.shields.io/badge/Distribui%C3%A7%C3%A3o-Gratuita-5EC28A?style=for-the-badge" alt="Distribuição Gratuita" />
</p>

<p align="center">
  <strong>Auralis</strong> é um aplicativo nativo ultraleve para <strong>Windows 10/11 (x64 &amp; ARM64)</strong>, escrito do zero em <strong>Rust + WinRT BLE + WASAPI DSP</strong>, criado para controlar <strong>25 caixas de som JBL</strong> (PartyBoost, Auracast, Protocolo 4, Equalizador real, Bateria exata e Sons de aviso) e <strong>sincronizar áudio multi-saída entre caixas de protocolos diferentes</strong> — direto do computador, sem depender do celular.
</p>

<p align="center">
  <img src="docs/screenshots/00_auralis_v140_showcase.png" alt="Auralis v1.4.0 — Painel Compacto Dock OLED, Multi-Caixas Auracast, Equalizador 7 Bandas e Audio Sync WASAPI" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/⬇️_BAIXAR_AURALIS_v1.4.1_(UNIVERSAL_x64_+_ARM64_•_8,18_MB)-DFC08E?style=for-the-badge&logo=windows&logoColor=08090B" alt="Baixar Auralis v1.4.1 Universal" />
  </a>
</p>

---

## ⚡ Resumo Rápido — O que a JBL não fez (e o Auralis resolve)

Todo dono de caixas JBL de modelos novos e antigos passa pelo mesmo perrengue: uma das maiores empresas de áudio do mundo **não entrega um aplicativo decente para PC** e ainda **quebrou a compatibilidade entre gerações** (PartyBoost vs. Auracast), deixando você dependente dela para tudo. Foi exatamente por isso que o **Auralis** foi criado:

| ❌ O que a JBL não fez | ✅ O que o Auralis entrega no Windows |
| :--- | :--- |
| **Nenhum app oficial para Windows** (nem *JBL Portable*, nem *JBL One* — você fica preso ao celular para tudo). | **Controle Bluetooth LE real direto no PC (x64 & ARM64):** equalizador nativo, bateria exata, PartyBoost, Auracast, sons de aviso e alerta de bateria na bandeja (`~6 MB` RAM). |
| **PartyBoost e Auracast NÃO conectam entre si** (quem tem uma caixa mais antiga e uma nova não consegue tocar as duas juntas). | **`Audio Sync` integrado:** sincroniza **caixas de gerações e protocolos diferentes tocando juntas ao mesmo tempo** (ex.: **Boombox 3** + par **Auracast Xtreme 4 & Flip 7** = **3 caixas juntas!**). |
| **Sem ajuste de atraso entre caixas Bluetooth** (mesmo tentando improvisar no Windows, fica fora de sincronia e com eco). | **Ajuste fino de atraso ou avanço (`1 ms`):** se uma caixa ficar atrasada ou adiantada, você alinha o tempo em tempo real sem estalos — até ficar 100% em fase. |
| **Apps pesados ou bagunçados** que misturam caixas de vizinhos e exigem escolher instaladores separados. | **Painel compacto OLED leve**, **filtro anti-vizinhos** (só adiciona caixas conectadas no Bluetooth do seu PC) e **1 único Instalador Universal (`8,18 MB`)** que detecta sozinho **x64** ou **ARM64**. |

---

## 🎚️ Mini Tutorial — Como sincronizar caixas diferentes no `Audio Sync` (PartyBoost + Auracast juntas!)

Quer tocar uma caixa antiga (**PartyBoost**, ex.: Boombox 3 / Charge 5 / Flip 6) junto com uma caixa nova (**Auracast**, ex.: Flip 7 / Charge 6 / Xtreme 4)? É só fazer em 4 passos:

1. **Conecte no Bluetooth do Windows:** conecte as duas caixas no Bluetooth do computador *(dica: se tiver 3 caixas, ex. Boombox 3 + Xtreme 4 + Flip 7, conecte a Boombox 3 e a Xtreme 4 no PC e ligue o **Auracast** entre a Xtreme 4 e a Flip 7 na aba `Caixas & BLE`)*.
2. **Abra a aba `Audio Sync` no topo do Auralis:** escolha a **Entrada de Áudio** do PC *(ou clique em **Ativar Ponte Virtual** se usar FxSound)* e selecione suas duas saídas em **Saída A** e **Saída B**.
3. **Clique em `▶ Iniciar Roteamento`:** o som do computador já começa a sair nas duas saídas (ou nas 3 caixas!) simultaneamente, com controle de volume individual sincronizado com os botões `+ / -` físicos de cada caixa.
4. **Regule atraso ou avanço se der eco:** uma caixa ficou um pouco **atrasada** ou **adiantada**? Arraste o slider do **Equalizador de Delay** *(ou use os botões `-10 / -1 / +1 / +10 ms` e as setas `← / →`)* — você pode ligar o **Pulso de Sincronia (Metrônomo)** para alinhar de ouvido em segundos. Achou o ponto perfeito? Salve como **Preset** e pronto!

> 👇 *Quer conhecer todos os detalhes técnicos, a lista das 25 caixas suportadas, fotos das telas e a engenharia por trás do projeto? Continue lendo o relatório completo abaixo.*

---

## 🆕 Novidades das Versões v1.4.0 & v1.4.1 (Build #13)

- 🛡️ **Hotfix Crítico v1.4.1 (Fim do Travamento BLE / `Ctrl+R`):** corrigido um deadlock onde uma caixa com BLE silencioso travava o driver WinRT indefinidamente segurando o lock de sessões BLE (congelando botões e `Ctrl+R` enquanto o Audio Sync seguia ativo). Agora todas as chamadas WinRT GATT possuem timeout rígido + `op.Cancel()`, a abertura BLE roda 100% fora do lock global, `build_snapshot()` é não-bloqueante (`< 5 ms`) e a interface conta com watchdog anti-congelamento.
- 🎚️ **Audio Sync Integrado (`crates/jbl-audio-sync`):** toque juntas **caixas de gerações e protocolos incompatíveis** ao mesmo tempo no PC (ex.: **JBL Boombox 3** via Bluetooth Classic + par **Auracast Xtreme 4 & Flip 7** = **3 caixas sincronizadas em fase**!), com atraso ajustável de **1 ms** sem estalos, reamostrador **Hermite 4-pontos**, **Anti-Drift PI (ASRC)**, **Ponte Virtual FxSound em 1 clique** e **Volume Dual AVRCP** sincronizado com os botões `+ / -` das caixas!
- 💻 **Suporte Nativo Windows ARM64 + Instalador Universal Único (`Auralis_Setup_Universal.exe` — 8,18 MB):** um único instalador que **autodetecta automaticamente a CPU** via Win32 (`IsWow64Process2`), instalando o binário **100% nativo** para **Windows x64 (Intel/AMD)** ou **Windows ARM64 (Snapdragon / Galaxy Book Go / Copilot+ PCs)** — sem emulação e sem precisar escolher arquivo!
- 🛡️ **Filtro Anti-Vizinhos (Prédios, Ruas e Lojas) + Menu `+ Próximas`:** agora `"Minhas Caixas"`, o arquivo salvo e os alertas de bateria **só adicionam automaticamente caixas conectadas no Bluetooth do Windows** (mantendo suas caixas já salvas para o Multi-Caixa *Slave*). Caixas de vizinhos ficam **100% ignoradas** — e se você quiser adicionar manualmente uma 2ª caixa *Slave* sem conectar A2DP, basta abrir o menu discreto **`+ Próximas`**.
- 🧹 **Fim do Card Fantasma `JBL Unknown (0x0000)`:** beacons auxiliares `ADV_NONCONN` com `PID 0x0000` emitidos por caixas Auracast agora são filtrados no parser BLE e purgados automaticamente do cache salvo.
- 🔊 **Catálogo Completo de 25 Caixas JBL + 142 Fotos 3D Reais WebP + Protocolo 4 (`00 DD` / `0xFDDF`):** cobertura completa do ecossistema PartyBoost, Auracast e geração 2025/2026+.

---

## 🎯 Por que o Auralis foi criado?

O **Auralis** nasceu de uma frustração real que todo usuário de caixas de som JBL no PC conhece:

> *"Mesmo sendo uma das maiores empresas de áudio do mundo, a JBL nunca disponibilizou o **JBL Portable** nem o **JBL One** para Windows. Quando uso minhas caixas ligadas no computador, eu era obrigado a pegar o celular toda hora — só para ligar o PartyBoost ou Auracast entre a Boombox 3, a Xtreme 4 e a Flip 7, conferir a bateria exata ou ajustar o equalizador. E pior: como a Boombox 3 usa PartyBoost e a Flip 7 usa Auracast, a JBL não deixa tocar as três juntas. Como a fabricante nunca fez um aplicativo decente para PC, decidi desenvolver o **Auralis** do zero para resolver tudo isso de vez."*

O objetivo do **Auralis** é direto: **abrir instantaneamente num painel compacto OLED, falar o protocolo Bluetooth real direto com o silício das caixas, sincronizar múltiplas saídas WASAPI com precisão de milissegundo e funcionar 100% independente de smartphone, emulador ou servidor intermediário.**

- **Zero simulação / Zero fachada:** cada botão envia pacotes Bluetooth LE GATT reais (`0x0057` / `0xAA` e Protocolo 4 `0xFDDF` / `00 DD`) direto pelo adaptador Bluetooth do Windows.
- **Zero Electron pesado:** binário único nativo em Rust (`~12,4 MB` x64 / `~11,0 MB` ARM64, empacotados juntos em um instalador universal de apenas **`8,18 MB`**) usando o WebView2 já embutido no Windows.
- **Zero dependência do celular:** não usa ADB, espelhamento de tela, scrcpy nem ponte via smartphone.

---

## 📥 Download & Instalação (Universal x64 + ARM64)

Baixe o **Instalador Universal Oficial** diretamente pela página de Releases do GitHub:

👉 **[Baixar Auralis v1.4.1 Oficial (`Auralis_Setup_Universal.exe` — 8,18 MB)](https://github.com/ArthurA32/auralis/releases/latest)**

- **Instalador Universal Inteligente (`Auralis_Setup_Universal.exe` — `8,18 MB`):**
  - **Autodetecção nativa de arquitetura (`x64` vs `ARM64`):** usa a API Win32 `kernel32::IsWow64Process2` (com fallback `PROCESSOR_ARCHITEW6432`) para instalar automaticamente o binário **x64 nativo (`PE 0x8664`)** em PCs Intel/AMD ou **ARM64 nativo (`PE 0xAA64`)** em notebooks Snapdragon (testado em silício real no **Samsung Galaxy Book Go Snapdragon 7c Gen 2**);
  - **Zero DLL externa:** `WebView2Loader` e CRT são linkados estaticamente dentro do executável único;
  - Instala em `%LOCALAPPDATA%\Auralis` (sem pedir permissão de Administrador / UAC);
  - Opção pronta para **iniciar automaticamente com o Windows minimizado na bandeja**;
  - Também é o único pacote baixado e aplicado automaticamente pelo **Auto-Updater** (`/UPDATE /AUTO_RESTART`) nas duas arquiteturas.
- **Consumo mínimo de RAM em segundo plano:** ao fechar a janela, o Auralis encerra o processo gráfico WebView2 por completo e mantém apenas o núcleo leve em Rust na bandeja (~6–10 MB de RAM) — mantendo ativos tanto o monitor de bateria quanto o motor **Audio Sync**.
- **Requisitos:** Windows 10/11 (**x64** ou **ARM64**) com adaptador Bluetooth 4.0+ / 5.x (validado em Intel AX210 x64 e Qualcomm Snapdragon 7c Gen 2 ARM64).

> 🛡️ **Aviso sobre o Windows SmartScreen:** por ser um projeto gratuito e independente sem certificado comercial pago, o Windows pode exibir a tela azul *"O Windows protegeu o computador"* no primeiro uso (*Mais informações → Executar assim mesmo*). **100% do código-fonte está aberto neste repositório** para auditoria ou compilação própria, e você pode conferir o hash oficial do instalador:
> - **`Auralis_Setup_Universal.exe` (v1.4.1) SHA-256:** `424A5FCE8E8F8448452511114628351C5405F632FD61F15A00ED3FB6A0AF362A`

---

## 📸 Demonstração Visual (Interface v1.4.0 — Painel Compacto Dock OLED)

| **Painel Dock OLED — Minhas Caixas & Controle Rápido** | **Multi-Caixas Auracast ao Vivo & Equalizador 7 Bandas** |
| :---: | :---: |
| ![Minhas Caixas Dock OLED](docs/screenshots/01_minhas_caixas.png) | ![Multi-Caixas e Equalizador](docs/screenshots/02_multicaixas_eq.png) |

| **Audio Sync Integrado (WASAPI Loopback + Delay 1 ms + AVRCP)** | **Filtro Anti-Vizinhos & Gaveta Manual `+ Próximas`** |
| :---: | :---: |
| ![Audio Sync WASAPI](docs/screenshots/03_audio_sync.png) | ![Filtro Anti-Vizinhos e Proximas](docs/screenshots/04_filtro_antivizinhos.png) |

| **Auto-Updater Nativo Universal (GitHub Releases + SHA-256)** |
| :---: |
| ![Auto-Updater Universal](docs/screenshots/05_auto_updater.png) |

---

## ⚡ Primeiro Uso: Guia Rápido

1. **Abra o `Auralis`:** ele abre em uma janela compacta estilo **Dock (`472 × 740`)** com acabamento **Obsidiana OLED & Champanhe Dourado** e duas abas no topo: **`Caixas & BLE`** e **`Audio Sync`**.
2. **Conecte sua caixa no Bluetooth do Windows:** graças ao **filtro anti-vizinhos**, o Auralis só adiciona automaticamente às **`Minhas Caixas`** dispositivos que estejam **efetivamente conectados no Bluetooth do seu computador** (zero invasão de caixas de apartamentos vizinhos!).
3. **2ª caixa *Slave* (Multi-Caixa):** assim que uma caixa sua já foi conectada uma vez neste PC, ela fica memorizada para o **PartyBoost / Auracast** — ou você pode adicioná-la manualmente sob demanda pelo botão **`+ Próximas`**.
4. **Misture gerações no `Audio Sync`:** quer tocar a **Boombox 3** junto com um par **Auracast (Xtreme 4 + Flip 7)**? Conecte a Boombox 3 e a Xtreme 4 no Bluetooth do PC, ative o Auracast para a Flip 7, mude para a aba **`Audio Sync`** e alinhe o delay em passos de **1 ms** com o metrônomo integrado!
5. **Feche para a bandeja:** ao fechar a janela, o WebView2 é encerrado (~6 MB de RAM), mantendo o **Audio Sync** tocando e o **monitor universal de bateria** vigiando suas caixas e fones Bluetooth.

---

## 🔊 Compatibilidade — Todas as 25 Caixas JBL PartyBoost & Auracast

O catálogo oficial do **Auralis v1.4.0** inclui todas as **25 caixas portáteis JBL com PartyBoost e/ou Auracast** do ecossistema Harman (com **142 fotos 3D reais em WebP** cobrindo todas as cores de fábrica):

### 1. Validado em Bancada Real (Silício Físico — PC x64 & Galaxy Book Go ARM64)

| Modelo | PID | Protocolos Suportados | Motor de Equalizador Nativo | Correções & Comportamento Validado |
| :--- | :---: | :---: | :---: | :--- |
| **JBL Boombox 3** | `0x206D` | **Somente PartyBoost** (`0xAA`) | 3 bandas (`-2` a `+2 dB`, `0x6C`/`0x6E`) | **Bug oficial corrigido:** o JSON original da Harman marcava erroneamente Auracast neste modelo; o Auralis bloqueia Auracast no núcleo e na UI. Liga PartyBoost pelo PC em 1 clique; ver aviso abaixo sobre o travamento de BLE do firmware PartyBoost durante áudio em par. |
| **JBL Xtreme 4** | `0x20DC` | **PartyBoost + Auracast** (`0xAA`) | 5 bandas (`-6` a `+6 dB`, `0x97`/`0x99`) + Presets Q29 Biquad | Suporte completo aos dois protocolos com exclusão mútua respeitada pelo firmware e filtro anti-beacon fantasma `0x0000`. No **Auracast**, mantém BLE vivo 100% durante áudio; no **PartyBoost**, exibe o último EQ real salvo caso o firmware JBL feche o BLE durante áudio em par. |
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

### 1. 🎚️ Audio Sync Integrado (Multi-Saída WASAPI + Delay 1 ms + Volume Dual AVRCP)
- **Toca caixas de protocolos diferentes ao mesmo tempo:** ligue a **Xtreme 4 + Flip 7 em Auracast** e a **Boombox 3 solo** no Bluetooth do Windows e sincronize o áudio nas **3 caixas simultaneamente** sem atraso nem eco!
- **Motor DSP Lock-Free em Rust puro (`crates/jbl-audio-sync`):**
  - Captura **WASAPI Loopback** com *Silence Render Client* + prioridade real-time **`MMCSS "Pro Audio"`** + `timeBeginPeriod(1)`;
  - **Equalizador de Delay independente (`1 ms`, faixa `±500` ou `±1000 ms`)** com *Crossfade Cosseno Dual-Tap de 15 ms* (zero estalos ao arrastar ou ajustar pelas setas `← / →`), interpolação **Hermite 4-pontos** (`48 kHz ↔ 44.1 kHz`) e **Controlador PI Anti-Drift (ASRC)**;
  - **Pulso de Sincronia (Metrônomo)** integrado para calibrar o atraso de ouvido em segundos;
  - **Volume Dual estilo Samsung One UI:** volume físico **AVRCP** individual bidirecional por caixa (sincronizado com os botões `+ / -` das JBLs), **Volume Mestre Proporcional (Grupo)**, **Igualar Volumes**, **Trim Digital (`-18` a `+6 dB`)** com *soft-limiter `tanh`*, **Mudo (HW)**, **Solo** e **Fase 180°**;
  - **Ponte Virtual FxSound em 1 clique** via `IPolicyConfig::SetEndpointVisibility` + **Presets salvos** — e continua tocando normalmente mesmo quando o Auralis é minimizado para a bandeja!

### 2. 🔄 Auto-Updater Universal via GitHub Releases (x64 & ARM64)
- **Controle de versão unificado (`version.json`):** entradas sincronizadas para `x64` e `arm64`, identificando automaticamente a arquitetura nativa em uso (`Windows x64 Nativo` ou `Windows ARM64 Nativo`).
- **Verificação silenciosa e imune a HTTP 403:** consulta `api.github.com/repos/ArthurA32/auralis/releases/latest` com fallback automático via redirect direto (`github.com/.../releases/latest` → `302`) para nunca sofrer rate-limit em redes CGNAT.
- **Download do Instalador Universal (`Auralis_Setup_Universal.exe`, `8,18 MB`):** streaming em `%TEMP%` com barra de progresso em tempo real (MB + %) e **validação criptográfica SHA-256**.
- **Upgrade silencioso em 1 clique (`/UPDATE /AUTO_RESTART`):** fecha o Bluetooth com segurança, pula todas as telas do wizard NSIS, detecta a arquitetura nativa (`x64` ou `ARM64`), atualiza os arquivos **sem nenhuma janela preta de CMD** e reabre o Auralis atualizado automaticamente.

### 3. 🛡️ Filtro Anti-Vizinhos & Gestão Inteligente de Dispositivos
- **Blindado contra poluição em prédios, ruas e lojas:** uma caixa JBL vista via BLE só entra automaticamente em **`Minhas Caixas`** (e no monitor de alertas de bateria) quando está **conectada no Bluetooth do Windows** (ou já pertencente ao dono em `saved_devices.json`).
- **Adição sob demanda (`+ Próximas`):** caixas BLE não conectadas ficam ocultas por padrão e só aparecem se você clicar no botão discreto **`+ Próximas (N)`** para adicionar manualmente.
- **Deduplicação inteligente:** agrupa por `(PID, CRC-16/IBM)` do MAC Classic (evitando duplicatas em caixas com MAC BLE rotativo como a Flip 7) e descarta beacons fantasmas `PID 0x0000`.

### 4. 🎛️ Equalizador Multi-Motor com Curva de Resposta SVG
- **Mesa vertical estilo estúdio** com curva Bezier SVG desenhada em tempo real conforme você ajusta cada faixa.
- Envia comandos nativos exatos para cada geração de DSP:
  - **Simple 3-Band** (`AA 6E`) — Boombox 2/3, Xtreme 3, Charge 5, Flip 6, Pulse 5;
  - **Advanced 5-Band + Coeficientes IIR Biquad Q29** (`AA 97`) — Xtreme 4, Go 4, Clip 5;
  - **Advanced 7-Band Parametric Float32 Big-Endian** (`AA 97` / `AA 99` e Protocolo 4 `EQInfo` / `SetEQ`) — Flip 7, Charge 6, Tuner 3 e geração 2025/2026+.

### 5. 📡 Motor BLE Multi-Sessão Simultânea + Grupos em 1 Clique
- Mantém múltiplas sessões BLE GATT abertas simultaneamente (`HashMap` por identidade canônica) sem precisar fechar uma caixa para controlar outra.
- Em **Multi-Caixas**, ativa o grupo completo com espaçamento calibrado (`600 ms`), evitando conflitos `Master + Master`. No **Auracast**, encerra o grupo inteiro na ordem `Slave → Master` pelo PC mesmo com música tocando.

### 6. 🔔 Monitor Universal de Bateria na Bandeja (Popup Flutuante Próprio)
- **Economia extrema de RAM (~6–10 MB):** ao fechar a janela ou iniciar com o Windows (`--minimized`), o WebView2 é totalmente encerrado, mantendo apenas o núcleo leve em Rust na bandeja.
- **Monitoramento universal:** acompanha tanto suas caixas JBL quanto **fones de ouvido e outros periféricos Bluetooth realmente conectados** ao Windows (via `DEVPKEY_Bluetooth_Battery` nativo Win32 `CfgMgr32` — zero PowerShell, `< 2 ms`).
- **Notificação popup própria no canto inferior direito:** janela flutuante discreta com aviso sonoro ao atingir o limite configurado (padrão **20%**, ajustável entre 10% e 30%), sem depender da Central de Ações do Windows e liberando 100% da RAM ao fechar.

---

## 🛠️ Arquitetura Técnica

```text
auralis/
├── crates/
│   ├── jbl-core/       # Engine pura em Rust: WinRT BLE/GATT, parser 0x0057 + 0xFDDF, framing 0xAA + P4 00 DD, CRC-16 e motores de EQ
│   ├── jbl-audio-sync/ # Motor WASAPI multi-saída: Loopback, DelayRingBuffer Lock-Free, Hermite, Anti-Drift PI e AVRCP Dual Volume
│   ├── jbl-cli/        # CLI de diagnóstico e validação empírica em hardware real (x64 & ARM64)
│   └── jbl-desktop/    # Aplicativo Auralis (Tauri v2, Auto-Updater Universal SHA-256, filtro anti-vizinhos e UI Dock OLED)
├── installer/
│   └── auralis.nsi     # Instalador Universal NSIS (/SOLID lzma) com autodetecção Win32 x64 + ARM64
├── docs/
│   ├── screenshots/    # Capturas HD Retina oficiais da interface v1.4.0
│   └── MAPEAMENTO_BANCADA_BLE.md # Relatório wire-level completo (Boombox 3, Xtreme 4, Flip 7)
└── version.json        # Metadados unificados x64 + ARM64 (versão, build e changelog)
```

- **Backend & Bluetooth:** Rust (`windows` crate 0.58 WinRT BLE/GATT + WASAPI/COM direto, `tokio`, `reqwest` + `rustls`, `sha2`)
- **Shell Nativo:** Tauri v2 + WebView2 do Windows (memória típica ~35–45 MB aberto / ~6–10 MB na bandeja)
- **Interface:** Painel Compacto Dock (`472 × 740`) em HTML5 / CSS3 / Vanilla JS sem frameworks pesados, acabamento **Obsidiana OLED & Champanhe Dourado** e **142 fotos 3D reais em WebP**

---

## 🧪 Compilar & Empacotar Localmente (x64 + ARM64)

Requisitos: Windows 10/11, Rust stable (`x86_64-pc-windows-msvc` + `aarch64-pc-windows-msvc`), MSVC Build Tools (incluindo `VC.Tools.ARM64`), LLVM `clang` (para `ring` ARM64) e NSIS 3.x.

```powershell
# 1. Rodar toda a suíte de testes unitários (39 testes: WASAPI DSP, BLE, Protocolo 4, filtro anti-vizinhos, Updater)
cargo test --workspace

# 2. Compilar binário nativo Windows x64 (PE 0x8664)
cargo build --release -p jbl-desktop
Copy-Item target\release\auralis.exe dist\Auralis_x64.exe -Force

# 3. Cross-compilar binário nativo Windows ARM64 (PE 0xAA64)
$env:PATH = "C:\Program Files\LLVM\bin;$env:PATH"
cargo build --release --target aarch64-pc-windows-msvc -p jbl-desktop
Copy-Item target\aarch64-pc-windows-msvc\release\auralis.exe dist\Auralis_ARM64.exe -Force

# 4. Empacotar o Instalador Universal Único (x64 + ARM64)
& "C:\Program Files (x86)\NSIS\makensis.exe" /DAPP_VERSION=1.4.0 installer\auralis.nsi
# Gerado em: dist\Auralis_Setup_Universal.exe
```

---

## 🤝 Feedback e Suporte

Encontrou algum problema ou testou uma caixa da geração 2025/2026+ (**Boombox 4**, **Xtreme 5**, **Pulse 6**, **Clip 6**, **Grip**, **Go 5**)?
- Abra uma [Issue no GitHub](https://github.com/ArthurA32/auralis/issues).

---

## 👨‍💻 Sobre o Criador & Filosofia do Projeto

- **Criador & Idealizador:** **Arthur ([@ArthurA32](https://github.com/ArthurA32))**
- **Engenharia & Automação:** **Antigravity**
- **Versão Vigente:** **v1.4.1 Oficial (Build #13)** (`Auralis_Setup_Universal.exe` — Windows x64 & ARM64 Nativo)
- **Distribuição:** **100% Gratuito** para a comunidade.

> **Aviso Legal:** *Auralis* é um projeto independente de código aberto, sem afiliação, patrocínio ou endosso da Harman International ou JBL.

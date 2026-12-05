# Auralis — Controle Acústico Bluetooth Nativo para Windows

**Auralis** é um aplicativo desktop nativo para Windows desenvolvido em **Rust + Tauri v2 + WinRT Bluetooth LE**, criado para controlar caixas de som portáteis compatíveis com protocolo Harman/Vimicro (`0x0057` / `0xAA`) direto do PC — sem depender de celular, emulador ou navegador pesado.

---

## Principais Recursos

- **100% Bluetooth Real (Zero mocks / Zero celular):** comunica diretamente via WinRT `BluetoothLEAdvertisementWatcher` + GATT nativo do Windows.
- **Multi-Caixas Real (PartyBoost & Auracast):** ativa e desativa enlaces de grupo diretamente do computador com isolamento rigoroso por modelo:
  - **Boombox 3 (`0x206D`):** somente PartyBoost (corrige o bug oficial que listava Auracast incorretamente).
  - **Xtreme 4 (`0x20DC`):** Dual Protocol (PartyBoost e Auracast).
  - **Flip 7 (`0x2107`):** somente Auracast, com **deduplicação automática de MAC BLE rotativo** via `(PID, CRC-16/IBM)`.
- **Equalizador Nativo Multi-Motor com Curva SVG em Tempo Real:**
  - **3 bandas** (`-2` a `+2 dB`) para Boombox 3 (`0x6C` / `0x6E`).
  - **5 bandas + Presets Q29 Biquad** (`-6` a `+6 dB`) para Xtreme 4 (`0x97` / `0x98` / `0x99`).
  - **7 bandas paramétrico float32 BE** (`-6` a `+6 dB`) para Flip 7 (`0x97` / `0x98` / `0x99`).
- **Telemetria Real & Controles:** bateria exata, status de carregamento, versão de firmware, controle de sons de aviso e status A2DP do Windows.
- **Auto-Updater Nativo via GitHub Releases:** verifica novas versões automaticamente em `ArthurA32/auralis`, baixa `Auralis.exe` com barra de progresso e validação **SHA-256**, e substitui o binário atomicamente sem janelas de prompt CMD.
- **Ultraleve:** executável portátil único (~10 MB) construído em Rust puro + WebView2 nativo do Windows.

---

## Como Publicar uma Nova Versão (Auto-Update na Nuvem)

Sempre que você modificar o código e quiser enviar uma atualização automática para o **Auralis**:

```powershell
# Faz commit das suas alterações primeiro:
git add .
git commit -m "feat: minha melhoria"

# Sobe a versão (odômetro automático), testa, compila e publica a Release + SHA-256 no GitHub:
.\scripts\release_tag.ps1
```

Também há workflows prontos em [`docs/github-workflows/`](docs/github-workflows/) (`release.yml` e `ci.yml`) caso queira ativar o build automático na nuvem (GitHub Actions) movendo-os para `.github/workflows/`. Na próxima abertura (ou ao clicar no botão de versão no topo), o **Auralis** detecta a nova Release e atualiza com 1 clique.

---

## Estrutura do Workspace

```text
crates/
├── jbl-core/      # Engine Bluetooth WinRT BLE/GATT, parser 0x0057, protocolo 0xAA, CRC-16 e 3 motores de EQ
├── jbl-cli/       # Ferramenta de linha de comando para diagnóstico e validação em hardware real
└── jbl-desktop/   # Aplicativo gráfico Auralis (Tauri v2 + Auto-Updater GitHub + UI Hi-Fi)
```

## Compilar Localmente

Requisitos: Windows 10/11 (x64), Rust stable (`x86_64-pc-windows-msvc`) e MSVC Build Tools.

```powershell
cargo test --workspace
cargo build --release -p jbl-desktop
# Executável gerado em: target\release\auralis.exe
```

---

> **Aviso:** *Auralis* é um projeto independente de código aberto criado por Arthur (`ArthurA32`) e não possui afiliação, patrocínio ou endosso da Harman International ou JBL. Todas as ilustrações e ícones deste repositório são originais.

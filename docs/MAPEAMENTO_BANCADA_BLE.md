# Mapeamento Definitivo de Bancada — Silício Real JBL (Auralis)

> **Data:** 2026-12-10  
> **Ambiente:** Windows 11 x64 + WinRT BLE GATT (`jbl-core` / `jbl-cli` / Auralis `v1.1.5`)  
> **Objetivo:** Mapear com 100% de evidência empírica (zero suposições) o comportamento real do firmware das caixas JBL em **PartyBoost** e **Auracast** no Windows para embasar a arquitetura definitiva da `v1.1.6`.

---

## 1. Inventário de Hardware Testado na Bancada

| Modelo | Nome Windows | PID | BLE MAC | Classic MAC | CRC16 | Protocolo Multi-Caixa | Equalizador |
|---|---|---|---|---|---|---|---|
| **JBL Boombox 3** | `JBL Boombox 3 de Arthur.` | `0x206D` | `55:26:CF:D5:38:74` | `E8:26:CF:D5:38:74` | `0xE423` | Somente **PartyBoost** | 3 bandas simples (`Bass +2 / Mid +1 / Treble 0`) |
| **JBL Xtreme 4** | `JBL Xtreme 4A` | `0x20DC` | `55:18:5B:7B:C9:F9` | `20:18:5B:7B:C9:F9` | `0x4DD2` | Dual (**PartyBoost** + **Auracast**) | 5 bandas avançado (`Custom [+6,+5,+4,+2,0]`) |
| **JBL Flip 7** | `JBL Flip 7 de Arthur.` | `0x2107` | Rotativo (ex.: `6E:7C:99:EC:7E:F0`) | `50:1B:6A:FC:55:8D` | `0x8F4A` | Somente **Auracast** | 7 bandas paramétrico float32 (`CustomC2 [+6,+5,+4,0,0,0,0]`) |

> **Observação:** A Flip 7 rotaciona o endereço BLE (`6F:4D:D1:10:93:A0` → `6E:7C:99:EC:7E:F0`), mas é correlacionada de forma determinística pelo MAC Classic (`50:1B:6A:FC:55:8D`) e CRC16 (`0x8F4A`).

---

## 2. Matriz Completa dos Testes de Bancada (Todos Validados Fisicamente)

| # | Teste Executado | Frames / Resposta no Fio | Resultado Físico Confirmado | Conclusão Técnica |
|---|---|---|---|---|
| **0** | Filtro de periféricos Windows BT (`DEVPKEY_Device_IsConnected`) | `Buds Core de Arthur Hands-Free AG`: `IsConnected=False`, `Battery=20` | ✅ Filtrado 100% | Dispositivos desconectados com bateria antiga em cache no Windows são ignorados com precisão. |
| **1** | `Boombox 3` → PartyBoost **ON** | `aa 6b 01 01` → `aa 16 01 02` | ✅ PartyBoost ligou | Comando `AA 6A 01 01` (WriteWithoutResponse prioritário) funciona 100%. |
| **2** | `Boombox 3` → PartyBoost **OFF** abrindo *nova* sessão BLE | Scanner mostra `ADV_NONCONN_IND`, `role=Slave` | ❌ Bloqueado pelo firmware | Uma vez `Slave` em PartyBoost, a Boombox 3 recusa **novas** conexões BLE. |
| **2-BR** | Sonda Bluetooth Classic BR/EDR na Boombox 3 (`E8:26:CF:D5:38:74`) | RFCOMM `...2e04ff6d2001` / `00001101` (`WSA=10049`/`10064`), WinRT `GattDeviceService` (`count=0`), RFCOMM apenas GFPS3 (`df21fe2c-...`) | ❌ Indisponível no Windows | **Definitivo:** Windows NÃO expõe GATT-over-BR/EDR como o Android. BLE GATT é o único canal de controle no Windows. |
| **2B** | `Boombox 3` → PartyBoost **ON → manter 5s → OFF** no **mesmo túnel BLE** | `aa 6b 01 01` → `aa 6b 01 00` / `aa 16 01 00` | ✅ Ligou e desligou! | Mantendo o túnel BLE aberto (caixa sozinha), ON e OFF funcionam 100%. |
| **3** | `Xtreme 4` → PartyBoost **ON → manter 5s → OFF** no **mesmo túnel BLE** | `aa 6b 01 01` → `aa 6b 01 00` | ✅ Ligou e desligou! | Xtreme 4 responde em 1 tentativa com o mesmo protocolo. |
| **4** | `Xtreme 4` → Auracast **ON → manter 5s → OFF** no **mesmo túnel BLE** | `aa 6b 01 02` → `aa 6b 01 00` | ✅ Ligou e desligou! | Auracast solo na Xtreme 4 responde 100% no mesmo túnel. |
| **5** | `Boombox 3 + Xtreme 4` em **PartyBoost** com **2 túneis BLE simultâneos** (12s, **SEM áudio**) | Ambas conectaram, leram bateria (`100%`/`53%`) e EQ real, e desligaram via software | ✅ Ambas parearam e desligaram! | 2 sessões BLE simultâneas no Windows funcionam perfeitamente e eliminam o bug de pareamento travado. |
| **6** | `Boombox 3 + Xtreme 4` em **PartyBoost** com **2 túneis BLE simultâneos** (15s, **COM áudio tocando**) | Ambas parearam e tocaram áudio juntas; após início do streaming, ambas fecharam o túnel (`HRESULT 0x80000013 — RO_E_CLOSED`) e travaram em `ADV_NONCONN_IND` (inclusive após pausar o vídeo; tentativa direta no MAC retornou `GattCommunicationStatus::Unreachable` 3/3 vezes) | ✅ Som tocou nas duas; ❌ Firmware travou BLE ao iniciar áudio | **Limite de silício do PartyBoost:** durante áudio ativo em par PartyBoost, o firmware derruba o BLE de ambas as caixas e só libera ao desligar o PartyBoost no botão físico. |
| **7A** | `Flip 7` → Auracast **ON → manter 5s → OFF** no **mesmo túnel BLE** | `aa 6b 01 02` + `aa a2 ... "My Stereo Group"` → `aa 6b 01 00` / `aa 16 01 00` | ✅ Ligou e desligou! | Flip 7 aceita Auracast ON/OFF limpo pelo protocolo Harman AA. |
| **7B** | `Xtreme 4 + Flip 7` em **Auracast** com **2 túneis BLE simultâneos** (15s, **COM áudio tocando**) | Xtreme 4 (`Master`, `52%`, EQ 5-band `Custom [+6,+5,+4,+2,0]`) + Flip 7 (`Slave`, `100%`, EQ 7-band `CustomC2 [+6,+5,+4,0,0,0,0]`) **100% VIVOS** durante 15s de áudio; **OFF OK nas duas** (`aa 6b 01 00` / `aa 16 01 00`) | ✅ **SUCESSO TOTAL** | **Descoberta chave:** No **Auracast**, o firmware **MANTÉM ambos os túneis BLE vivos** durante o streaming de áudio! Controle total (bateria, EQ, status e OFF) 100% via software no PC! |

---

## 3. Comparativo Definitivo: PartyBoost vs. Auracast no Windows

| Capacidade com Áudio Ativo (2 Caixas) | PartyBoost (`Boombox 3 + Xtreme 4`) | Auracast (`Xtreme 4 + Flip 7`) |
|---|---|---|
| Abrir 2 sessões BLE simultâneas | ✅ Sim | ✅ Sim |
| Formar o grupo com 1 clique pelo PC | ✅ Sim (espaçamento ~600ms evita `Master+Master`) | ✅ Sim |
| Túneis BLE sobrevivem durante áudio | ❌ Não (`0x80000013 RO_E_CLOSED` + `ADV_NONCONN_IND`) | ✅ **Sim (100% vivos)** |
| Leitura ao vivo de bateria + EQ das 2 caixas | ❌ Usa cache salvo em `saved_devices.json` + beacon 3-bit | ✅ **Tempo real nas 2 caixas** |
| Desligar grupo pelo PC sem tocar nos botões | ❌ Exige botão físico após streaming iniciar | ✅ **100% via software nas 2 caixas** |

---

## 4. Arquitetura Implementada no Auralis `v1.1.6` (Build #8)

1. **Gerenciador Multi-Sessão BLE (`sessions: HashMap<String, ActiveSession>`):**
   - Substitui o antigo `Option<ActiveSession>` único em `crates/jbl-desktop/src/lib.rs`.
   - Permite manter abertos túneis simultâneos para `Boombox 3`, `Xtreme 4` e `Flip 7` sem precisar fechar uma caixa para controlar ou ler bateria/EQ de outra.
   - No **Auracast**, garante controle 100% ao vivo de todas as caixas do grupo (ligar, ler bateria real, inspecionar EQ e desligar tudo pelo PC).
2. **Ativação de Grupo em 1 Clique (Confiabilidade):**
   - Abre as sessões BLE disponíveis antes de disparar os comandos e envia `AA 6A 01 <modo>` em sequência com espaçamento (~600 ms) — comprovado nos Testes #5, #6 e #7B — eliminando cliques repetidos na Xtreme 4 e conflito `Master+Master` com a Boombox 3.
3. **Detecção Limpa de `HRESULT 0x80000013` (`RO_E_CLOSED`) e `ADV_NONCONN_IND`:**
   - Se uma caixa em **PartyBoost** fechar o túnel BLE ao iniciar o áudio, remover apenas o handle morto da `HashMap` sem derrubar a caixa da aba **Multi-Caixas** (`group_members`).
   - Permitir abrir o card da caixa em *Minhas Caixas* mostrando o **EQ real salvo** e exibir orientação clara e amigável (em vez de erro bruto WinRT) informando que o firmware do PartyBoost trava o BLE durante áudio ativo.
4. **Monitoramento Seguro de Bateria (Zero Colisão BLE):**
   - Periféricos Bluetooth do Windows (`Buds Core`, etc.): manter filtro `DEVPKEY_Device_IsConnected` em `bt_battery.rs`.
   - Caixas JBL: leitura real (`AA 13 02 00 44`) nas sessões abertas ociosas + fallback de beacon 3-bit quando em `ADV_NONCONN`.

---

## 5. Pontos de Segurança do Repositório

- **Release atual (`main`):** `v1.1.6` (Build #8) com motor BLE multi-sessão simultânea (`HashMap`), `start_multi_group`, `stop_multi_group` e detector `RO_E_CLOSED (0x80000013)`.
- **Rollback garantido:** branch `backup/v1.1.3-stable` e tag `checkpoint-v1.1.3` (`53bedf3`).
- **Ferramenta de bancada (`jbl-cli`):** inclui subcomando `pair-test [--auracast] [--hold-secs N]` e `--hold-and-off` para validação empírica reproduzível no hardware real.
- **Política de Releases GitHub:** publicar **somente `Auralis_Setup_x64.exe`** (sem `Auralis.exe` avulso e sem `.sha256`).

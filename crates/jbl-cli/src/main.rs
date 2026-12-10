use clap::{Parser, Subcommand, ValueEnum};
use jbl_core::{
    find_jbl_speaker, format_mac, list_paired_classic_devices, parse_mac_str, scan_jbl_speakers,
    AaFrame, JblSpeakerSession, LinkMode,
};
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "jbl-cli",
    version,
    about = "CLI nativa em Rust (WinRT BLE/GATT real) para caixas JBL Portable no Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum ToggleState {
    On,
    Off,
}

#[derive(Subcommand)]
enum Commands {
    /// Faz scan BLE ativo (0x0057) e correlaciona com caixas pareadas no Windows Classic
    Scan {
        /// Duracao do scan em segundos
        #[arg(short, long, default_value_t = 8)]
        seconds: u64,
    },
    /// Le informacoes completas ao vivo via BLE GATT (nome, PID, bateria %, firmware, sons, role)
    Info {
        /// MAC BLE (ex: 55:26:CF:D5:38:74) ou parte do nome (ex: boombox, xtreme, flip)
        target: String,
    },
    /// Le a bateria exata (%) e status de carregamento
    Battery {
        target: String,
    },
    /// Liga ou desliga sons de aviso (feedback tones)
    Tone {
        target: String,
        #[arg(value_enum)]
        state: ToggleState,
    },
    /// Liga ou desliga PartyBoost real (bloqueado automaticamente em caixas Auracast-only como Flip 7)
    Partyboost {
        target: String,
        #[arg(value_enum)]
        state: ToggleState,
        /// Se informado, mantem a conexao BLE aberta por N segundos e depois desliga automaticamente (teste de sobrevivencia BLE)
        #[arg(long)]
        hold_and_off: Option<u64>,
    },
    /// Liga ou desliga Auracast real (bloqueado automaticamente na Boombox 3)
    Auracast {
        target: String,
        #[arg(value_enum)]
        state: ToggleState,
        /// Se informado, mantem a conexao BLE aberta por N segundos e depois desliga automaticamente
        #[arg(long)]
        hold_and_off: Option<u64>,
    },
    /// Le ou ajusta Equalizador original
    Eq {
        target: String,
        #[command(subcommand)]
        action: EqAction,
    },
    /// Envia bytes hex crus no canal GATT TX (diagnostico avancado)
    Raw {
        target: String,
        /// Hex sem espacos ou com espacos, ex: "AA1100"
        hex: String,
    },
    /// Bateria completa de diagnostico ao vivo (bt_battery, ConnectionStatus, TX props, WriteWith vs WriteWithout)
    Diag {
        /// MAC BLE direto (ex: 55:26:CF:D5:38:74) ou nome (boombox, xtreme)
        target: String,
    },
    /// Teste cientifico simultaneo: abre BLE em 2 caixas, liga PartyBoost ou Auracast em ambas, segura Ns, testa bateria/EQ/role e desliga ambas!
    PairTest {
        #[arg(long, default_value_t = 12)]
        hold_secs: u64,
        /// Se informado, testa Auracast em Xtreme 4 + Flip 7 (padrao: PartyBoost em Boombox 3 + Xtreme 4)
        #[arg(long, default_value_t = false)]
        auracast: bool,
    },
}

#[derive(Subcommand)]
enum EqAction {
    /// Le o estado atual do EQ (Simple 3-band ou Advanced 5/7-band)
    Get,
    /// Define EQ 3 bandas na Boombox 3 (valores de -2 a +2)
    SetSimple {
        #[arg(allow_hyphen_values = true)]
        bass: i8,
        #[arg(allow_hyphen_values = true)]
        mid: i8,
        #[arg(allow_hyphen_values = true)]
        treble: i8,
    },
    /// Define EQ custom de 5 bandas na Xtreme 4 (valores de -6 a +6)
    #[command(name = "set-5band")]
    Set5Band {
        #[arg(allow_hyphen_values = true)]
        b1: i8,
        #[arg(allow_hyphen_values = true)]
        b2: i8,
        #[arg(allow_hyphen_values = true)]
        b3: i8,
        #[arg(allow_hyphen_values = true)]
        b4: i8,
        #[arg(allow_hyphen_values = true)]
        b5: i8,
    },
    /// Aplica preset oficial (SIGNATURE, CHILL, ENERGETIC, VOCAL, FLAT)
    SetPreset {
        name: String,
    },
}

fn hex_slice(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<Vec<_>>()
        .join(" ")
}

fn print_frames(frames: &[AaFrame]) {
    if frames.is_empty() {
        println!("  (nenhuma resposta recebida)");
        return;
    }
    for (i, f) in frames.iter().enumerate() {
        println!(
            "  <- RX #{} cmd=0x{:02X} complete={} ({}B): {}",
            i + 1,
            f.cmd,
            f.complete,
            f.raw.len(),
            hex_slice(&f.raw)
        );
    }
}

async fn resolve_target(target: &str) -> Result<(u64, bool, Option<u16>, String), String> {
    // Se o usuario passou MAC direto (XX:XX:XX:XX:XX:XX), conecta direto sem exigir scan ADV_IND!
    if let Some(mac) = parse_mac_str(target) {
        return Ok((mac, true, None, format_mac(mac)));
    }

    println!("Localizando '{}' via BLE (early-exit ate 12s)...", target);
    let matched = find_jbl_speaker(target.to_string(), Duration::from_secs(12))
        .await
        .map_err(|e| format!("Falha no scan BLE: {e}"))?;

    if let Some(sp) = matched {
        if !sp.is_ble_connectable {
            return Err(format!(
                "{} ({}) encontrada, mas esta em modo BLE NAO-CONECTAVEL (ADV_NONCONN_IND, role={:?}).",
                sp.model_name, sp.ble_mac, sp.adv.role
            ));
        }
        return Ok((
            sp.ble_address,
            sp.ble_address_is_random,
            Some(sp.adv.pid),
            format!("{} ({})", sp.model_name, sp.ble_mac),
        ));
    }

    Err(format!(
        "Nenhuma caixa JBL correspondente a '{}' foi encontrada no scan BLE (12s).",
        target
    ))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Scan { seconds } => {
            println!("=== Escaneando caixas JBL via BLE (0x0057) por {}s ===", seconds);
            match scan_jbl_speakers(Duration::from_secs(seconds)).await {
                Ok(speakers) => {
                    if speakers.is_empty() {
                        println!("Nenhuma caixa JBL anunciando BLE encontrada nesse intervalo.");
                    }
                    for s in &speakers {
                        let proto = match (s.supports_partyboost, s.supports_auracast) {
                            (true, true) => "PartyBoost + Auracast (Dual)",
                            (true, false) => "Somente PartyBoost",
                            (false, true) => "Somente Auracast",
                            (false, false) => "Nenhum",
                        };
                        let classic = match &s.paired_classic {
                            Some(p) => format!(
                                "{} [{} | {}]",
                                p.classic_mac,
                                p.name,
                                if p.is_connected { "A2DP CONECTADA" } else { "Pareada" }
                            ),
                            None => "Nao pareada no Windows".to_string(),
                        };
                        println!(
                            "\n- {} ({}) | PID=0x{:04X} | RSSI={} dBm",
                            s.model_name, s.color, s.adv.pid, s.rssi_dbm
                        );
                        println!(
                            "  BLE MAC: {} | Connectable BLE: {} | Role: {:?} | Bat(3b): {}/7",
                            s.ble_mac,
                            if s.is_ble_connectable { "SIM" } else { "NAO (ADV_NONCONN)" },
                            s.adv.role,
                            s.adv.battery_coarse_3bit
                        );
                        println!("  Protocolos permitidos: {}", proto);
                        println!("  Windows Classic: {}", classic);
                    }
                }
                Err(e) => eprintln!("ERRO no scan BLE: {e}"),
            }

            if let Ok(paired) = list_paired_classic_devices() {
                let jbl_paired: Vec<_> = paired
                    .into_iter()
                    .filter(|p| p.name.to_lowercase().contains("jbl"))
                    .collect();
                if !jbl_paired.is_empty() {
                    println!("\n=== Caixas JBL pareadas no Windows Classic ===");
                    for p in jbl_paired {
                        println!(
                            "  - {} | {} | CRC=0x{:04X} | {}",
                            p.name,
                            p.classic_mac,
                            p.classic_mac_crc,
                            if p.is_connected { "CONECTADA" } else { "Desconectada" }
                        );
                    }
                }
            }
        }

        Commands::Info { target } => {
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            println!("Conectando via BLE GATT em {}...", label);
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO ao conectar GATT: {e}");
                    std::process::exit(1);
                }
            };

            match session.read_full_info().await {
                Ok(info) => {
                    println!("\n=== Informacoes Reais da Caixa ===");
                    println!("  Nome:          {}", info.name.as_deref().unwrap_or("-"));
                    if let Some(p) = info.pid {
                        println!("  PID:           0x{:04X}", p);
                    }
                    if let Some(b) = info.battery {
                        println!(
                            "  Bateria:       {}% ({})",
                            b.percent,
                            if b.charging { "Carregando / Tomada" } else { "Na bateria" }
                        );
                    }
                    println!("  Firmware:      {}", info.firmware_version.as_deref().unwrap_or("-"));
                    println!(
                        "  Sons de aviso: {}",
                        match info.feedback_tone {
                            Some(true) => "Ligado",
                            Some(false) => "Desligado",
                            None => "-",
                        }
                    );
                    println!("  Role:          {:?}", info.role);
                    println!("  Classic MAC:   {}", info.classic_mac.as_deref().unwrap_or("-"));
                }
                Err(e) => eprintln!("ERRO lendo info: {e}"),
            }
            session.close();
        }

        Commands::Battery { target } => {
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO GATT: {e}");
                    std::process::exit(1);
                }
            };
            match session.read_battery().await {
                Ok(b) => println!(
                    "{}: {}% ({})",
                    label,
                    b.percent,
                    if b.charging { "Carregando" } else { "Bateria" }
                ),
                Err(e) => eprintln!("ERRO bateria: {e}"),
            }
            session.close();
        }

        Commands::Tone { target, state } => {
            let enabled = matches!(state, ToggleState::On);
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO GATT: {e}");
                    std::process::exit(1);
                }
            };
            println!(
                "Definindo sons de aviso em {} para {}...",
                label,
                if enabled { "LIGADO" } else { "DESLIGADO" }
            );
            match session.set_feedback_tone(enabled).await {
                Ok(frames) => {
                    print_frames(&frames);
                    if let Ok(cur) = session.read_feedback_tone().await {
                        println!("  Confirmado na caixa: {}", if cur { "LIGADO" } else { "DESLIGADO" });
                    }
                }
                Err(e) => eprintln!("ERRO: {e}"),
            }
            session.close();
        }

        Commands::Partyboost {
            target,
            state,
            hold_and_off,
        } => {
            let mode = match state {
                ToggleState::On => LinkMode::PartyBoost,
                ToggleState::Off => LinkMode::Off,
            };
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO GATT: {e}");
                    std::process::exit(1);
                }
            };
            println!("Enviando PartyBoost {:?} para {}...", mode, label);
            match session.set_link_mode(mode).await {
                Ok(frames) => {
                    print_frames(&frames);
                    if let Some(secs) = hold_and_off {
                        println!(
                            "Mantendo sessao BLE aberta por {}s para validar se permanece viva em PartyBoost...",
                            secs
                        );
                        tokio::time::sleep(Duration::from_secs(secs)).await;
                        println!("Enviando PartyBoost OFF pela MESMA sessao BLE...");
                        match session.set_link_mode(LinkMode::Off).await {
                            Ok(off_frames) => {
                                println!("SUCESSO! Conexao BLE sobreviveu ao PartyBoost!");
                                print_frames(&off_frames);
                            }
                            Err(e) => eprintln!("FALHA ao enviar OFF na mesma sessao: {e}"),
                        }
                    }
                }
                Err(e) => eprintln!("ERRO: {e}"),
            }
            session.close();
        }

        Commands::Auracast {
            target,
            state,
            hold_and_off,
        } => {
            let mode = match state {
                ToggleState::On => LinkMode::Auracast,
                ToggleState::Off => LinkMode::Off,
            };
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO GATT: {e}");
                    std::process::exit(1);
                }
            };
            println!("Enviando Auracast {:?} para {}...", mode, label);
            match session.set_link_mode(mode).await {
                Ok(frames) => {
                    print_frames(&frames);
                    if let Some(secs) = hold_and_off {
                        println!(
                            "Mantendo sessao BLE aberta por {}s para validar se permanece viva em Auracast...",
                            secs
                        );
                        tokio::time::sleep(Duration::from_secs(secs)).await;
                        println!("Enviando Auracast OFF pela MESMA sessao BLE...");
                        match session.set_link_mode(LinkMode::Off).await {
                            Ok(off_frames) => {
                                println!("SUCESSO! Conexao BLE sobreviveu ao Auracast!");
                                print_frames(&off_frames);
                            }
                            Err(e) => eprintln!("FALHA ao enviar OFF na mesma sessao: {e}"),
                        }
                    }
                }
                Err(e) => eprintln!("ERRO: {e}"),
            }
            session.close();
        }

        Commands::Eq { target, action } => {
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO GATT: {e}");
                    std::process::exit(1);
                }
            };
            match action {
                EqAction::Get => {
                    println!("Lendo EQ de {}...", label);
                    if pid == Some(0x206D) {
                        match session.read_simple_eq().await {
                            Ok((st, frames)) => {
                                println!("  SimpleEQ: {:?}", st);
                                print_frames(&frames);
                            }
                            Err(e) => eprintln!("ERRO: {e}"),
                        }
                    } else {
                        match session.read_advanced_eq().await {
                            Ok((st, frames)) => {
                                println!("  AdvancedEQ: {:?}", st);
                                print_frames(&frames);
                            }
                            Err(e) => eprintln!("ERRO: {e}"),
                        }
                    }
                }
                EqAction::SetSimple { bass, mid, treble } => {
                    println!(
                        "Aplicando SimpleEQ em {}: Bass={} Mid={} Treble={}...",
                        label, bass, mid, treble
                    );
                    match session.set_simple_eq(bass, mid, treble).await {
                        Ok(frames) => print_frames(&frames),
                        Err(e) => eprintln!("ERRO: {e}"),
                    }
                }
                EqAction::Set5Band { b1, b2, b3, b4, b5 } => {
                    println!(
                        "Aplicando 5-Band Custom EQ em {}: [{}, {}, {}, {}, {}]...",
                        label, b1, b2, b3, b4, b5
                    );
                    match session.set_xtreme4_custom_eq([b1, b2, b3, b4, b5]).await {
                        Ok(frames) => print_frames(&frames),
                        Err(e) => eprintln!("ERRO: {e}"),
                    }
                }
                EqAction::SetPreset { name } => {
                    println!("Aplicando preset '{}' em {}...", name, label);
                    match session.set_preset_eq(&name).await {
                        Ok(frames) => print_frames(&frames),
                        Err(e) => eprintln!("ERRO: {e}"),
                    }
                }
            }
            session.close();
        }

        Commands::Raw { target, hex } => {
            let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
            if clean.len() % 2 != 0 {
                eprintln!("ERRO: string hex deve ter quantidade par de caracteres");
                std::process::exit(1);
            }
            let bytes: Result<Vec<u8>, _> = (0..clean.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&clean[i..i + 2], 16))
                .collect();
            let bytes = match bytes {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("ERRO hex invalido: {e}");
                    std::process::exit(1);
                }
            };
            let (addr, is_rand, pid, label) = match resolve_target(&target).await {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("ERRO: {e}");
                    std::process::exit(1);
                }
            };
            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO GATT: {e}");
                    std::process::exit(1);
                }
            };
            println!("-> TX raw para {}: {}", label, hex_slice(&bytes));
            match session.send_raw(&bytes).await {
                Ok(frames) => print_frames(&frames),
                Err(e) => eprintln!("ERRO: {e}"),
            }
            session.close();
        }

        Commands::Diag { target } => {
            println!("=== [1] Perifericos Bluetooth Conectados (list_windows_bt_batteries) ===");
            let others = jbl_core::list_windows_bt_batteries();
            if others.is_empty() {
                println!("  (nenhum periferico auxiliar conectado reportando bateria — Buds Core desconectado filtrado OK!)");
            } else {
                for p in &others {
                    println!("  - {} ({:?}) = {}% [{}]", p.name, p.mac, p.percent, p.transport);
                }
            }

            println!("\n=== [2] Conectando GATT direto em '{}' ===", target);
            let (addr, is_rand, pid, label) = if let Some(mac) = parse_mac_str(&target) {
                (mac, true, None, format_mac(mac))
            } else {
                match resolve_target(&target).await {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("ERRO resolve_target: {e}");
                        std::process::exit(1);
                    }
                }
            };

            let mut session = match JblSpeakerSession::connect(addr, is_rand, pid).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("ERRO connect GATT: {e}");
                    std::process::exit(1);
                }
            };

            println!("  GATT status imediato: {}", session.debug_status());
            println!("  is_connected() = {}", session.is_connected());

            println!("\n=== [3] Teste WriteWithoutResponse (AA 17 00 RoleCheck) ===");
            match session.test_write_mode(&AaFrame::req_role_check(), false).await {
                Ok(f) => {
                    println!("  OK! ({} frames)", f.len());
                    print_frames(&f);
                }
                Err(e) => println!("  ERRO WriteWithoutResponse: {e}"),
            }
            println!("  Apos WriteWithout: is_connected() = {} | {}", session.is_connected(), session.debug_status());

            println!("\n=== [4] Teste WriteWithResponse (AA 17 00 RoleCheck) ===");
            match session.test_write_mode(&AaFrame::req_role_check(), true).await {
                Ok(f) => {
                    println!("  OK! ({} frames)", f.len());
                    print_frames(&f);
                }
                Err(e) => println!("  ERRO WriteWithResponse: {e}"),
            }
            println!("  Apos WriteWith: is_connected() = {} | {}", session.is_connected(), session.debug_status());

            println!("\n=== [5] Teste Bateria Real (AA 13 02 00 44) ===");
            match session.read_battery().await {
                Ok(b) => println!("  Bateria real: {}% (charging={})", b.percent, b.charging),
                Err(e) => println!("  ERRO read_battery: {e}"),
            }

            session.close();
            println!("\n=== Diagnostico finalizado em {} ===", label);
        }

        Commands::PairTest {
            hold_secs,
            auracast,
        } => {
            let (q1, q2, mode, label_mode) = if auracast {
                ("xtreme", "flip", LinkMode::Auracast, "AURACAST (XTREME 4 + FLIP 7)")
            } else {
                ("boombox", "xtreme", LinkMode::PartyBoost, "PARTYBOOST (BOOMBOX 3 + XTREME 4)")
            };
            println!("=== TESTE SIMULTANEO: SESSOES BLE EM {} ===", label_mode);
            let (addr_1, rand_1, pid_1, lbl_1) = match resolve_target(q1).await {
                Ok(v) => v,
                Err(e) => { eprintln!("ERRO {q1}: {e}"); std::process::exit(1); }
            };
            let (addr_2, rand_2, pid_2, lbl_2) = match resolve_target(q2).await {
                Ok(v) => v,
                Err(e) => { eprintln!("ERRO {q2}: {e}"); std::process::exit(1); }
            };

            println!("\n[1] Abrindo 2 sessoes BLE simultaneas...");
            let mut s1 = match JblSpeakerSession::connect(addr_1, rand_1, pid_1).await {
                Ok(s) => { println!("  OK #1: {lbl_1}"); s }
                Err(e) => { eprintln!("  ERRO #1 GATT: {e}"); std::process::exit(1); }
            };
            let mut s2 = match JblSpeakerSession::connect(addr_2, rand_2, pid_2).await {
                Ok(s) => { println!("  OK #2: {lbl_2}"); s }
                Err(e) => { eprintln!("  ERRO #2 GATT: {e}"); s1.close(); std::process::exit(1); }
            };

            println!("\n[2] Ligando {:?} nas DUAS mantendo ambos os tuneis BLE abertos...", mode);
            match s1.set_link_mode(mode).await {
                Ok(f) => { println!("  {lbl_1} {:?} ON:", mode); print_frames(&f); }
                Err(e) => println!("  ERRO {lbl_1} ON: {e}"),
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
            match s2.set_link_mode(mode).await {
                Ok(f) => { println!("  {lbl_2} {:?} ON:", mode); print_frames(&f); }
                Err(e) => println!("  ERRO {lbl_2} ON: {e}"),
            }

            println!("\n[3] Aguardando {}s com audio tocando no grupo {:?}...", hold_secs, mode);
            tokio::time::sleep(Duration::from_secs(hold_secs)).await;

            println!("\n[4] TESTE DE SOBREVIVENCIA COM AS DUAS EM GRUPO:");
            println!("  -- {lbl_1} --");
            println!("     role:    {:?}", s1.read_role().await);
            println!("     battery: {:?}", s1.read_battery().await);
            if auracast {
                println!("     eq:      {:?}", s1.read_advanced_eq().await.map(|(eq, _)| eq));
            } else {
                println!("     eq:      {:?}", s1.read_simple_eq().await.map(|(eq, _)| eq));
            }
            println!("  -- {lbl_2} --");
            println!("     role:    {:?}", s2.read_role().await);
            println!("     battery: {:?}", s2.read_battery().await);
            if auracast {
                println!("     eq:      {:?}", s2.read_flip7_eq().await.map(|(eq, _)| eq));
            } else {
                println!("     eq:      {:?}", s2.read_advanced_eq().await.map(|(eq, _)| eq));
            }

            println!("\n[5] Desligando {:?} nas DUAS pelos MESMOS tuneis BLE...", mode);
            match s2.set_link_mode(LinkMode::Off).await {
                Ok(f) => { println!("  {lbl_2} OFF OK:"); print_frames(&f); }
                Err(e) => println!("  ERRO {lbl_2} OFF: {e}"),
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
            match s1.set_link_mode(LinkMode::Off).await {
                Ok(f) => { println!("  {lbl_1} OFF OK:"); print_frames(&f); }
                Err(e) => println!("  ERRO {lbl_1} OFF: {e}"),
            }

            s2.close();
            s1.close();
            println!("\n=== TESTE SIMULTANEO FINALIZADO ===");
        }
    }
}

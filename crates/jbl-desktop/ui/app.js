// Auralis Audio Control — Frontend nativo 100% conectado ao backend Rust via Tauri v2 (ZERO mocks).

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const SVG = {
  trash: `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/></svg>`,
  bolt: `<svg viewBox="0 0 24 24" width="13" height="13" fill="currentColor"><path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z"/></svg>`,
  bluetooth: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6.5 6.5 17.5 17.5 12 23 12 1 17.5 6.5 6.5 17.5"/></svg>`,
  sliders: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/></svg>`,
  lock: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>`,
  battery: `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="7" width="17" height="10" rx="2.5"/><line x1="22" y1="10.5" x2="22" y2="13.5"/></svg>`,
  partyboost: `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z"/></svg>`,
  auracast: `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9"/><path d="M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"/><circle cx="12" cy="12" r="2" fill="currentColor"/><path d="M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"/><path d="M19.1 4.9C23 8.8 23 15.1 19.1 19"/></svg>`,
  headphones: `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z"/></svg>`,
};

const state = {
  tab: "products",
  partyProto: "partyboost", // "partyboost" | "auracast"
  speakers: [],
  otherPeripherals: [],
  activeBleMac: null,
  openSessionMacs: [],
  dismissedCount: 0,
  detail: null,
  logs: [],
  busy: false,
  eqDraftSimple: [0, 0, 0],
  eqDraft5: [0, 0, 0, 0, 0],
  eqDraft7: [0, 0, 0, 0, 0, 0, 0],
  eqActiveCategory: null,
  appVersion: "1.1.7",
  appBuild: 9,
  updateInfo: null,
  updateDownloading: false,
  updateReady: false,
  settings: {
    minimize_to_tray: true,
    start_with_windows: false,
    battery_alert_enabled: true,
    battery_alert_threshold: 20,
    monitor_other_bt_peripherals: true,
  },
};

let toastTimer = null;
function showToast(msg, isError = false) {
  const el = document.getElementById("toast");
  el.textContent = msg;
  el.classList.toggle("error", isError);
  el.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add("hidden"), 3800);
}

function setTab(tabName) {
  state.tab = tabName;
  document.querySelectorAll(".nav-pill").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.tab === tabName);
  });
  document.querySelectorAll(".tab-panel").forEach((panel) => {
    panel.classList.toggle("active", panel.id === `tab-${tabName}`);
  });
}

function coarseBatToPercent(b3) {
  if (b3 === null || b3 === undefined) return null;
  const map = [5, 15, 30, 45, 60, 75, 90, 100];
  return map[Math.min(7, Math.max(0, b3))];
}

function getBatteryInfo(sp) {
  if (sp.battery_percent !== null && sp.battery_percent !== undefined) {
    return {
      pct: sp.battery_percent,
      exact: true,
      charging: Boolean(sp.battery_charging),
      label: `${sp.battery_percent}%`,
    };
  }
  const approx = coarseBatToPercent(sp.battery_coarse_3bit);
  if (approx !== null) {
    return { pct: approx, exact: false, charging: false, label: `~${approx}%` };
  }
  return { pct: null, exact: false, charging: false, label: "--%" };
}

function batteryColorClass(pct, charging) {
  if (charging) return "good";
  if (pct === null) return "";
  if (pct <= 20) return "low";
  if (pct <= 45) return "mid";
  return "good";
}

function protoLabel(sp) {
  if (sp.supports_partyboost && sp.supports_auracast) return "PartyBoost + Auracast";
  if (sp.supports_partyboost) return "PartyBoost";
  if (sp.supports_auracast) return "Auracast";
  return "-";
}

function roleLabel(role) {
  switch (role) {
    case "Master": return "Master (Transmitindo)";
    case "Slave": return "Escrava (Recebendo)";
    case "Normal": return "Normal";
    default: return "Desconhecido";
  }
}

async function fetchSnapshot() {
  try {
    const snap = await invoke("get_speakers_snapshot");
    state.speakers = snap.speakers || [];
    state.otherPeripherals = snap.other_peripherals || [];
    state.activeBleMac = snap.active_ble_mac || null;
    state.openSessionMacs = snap.open_session_macs || [];
    state.dismissedCount = snap.dismissed_count || 0;
    state.logs = snap.logs || [];

    document.getElementById("navProductsCount").textContent = String(state.speakers.length);
    const liveDot = document.getElementById("navActiveSessionDot");
    const openCount = state.openSessionMacs.length;
    liveDot.classList.toggle("hidden", openCount === 0);
    liveDot.title =
      openCount > 1
        ? `${openCount} sessões BLE simultâneas abertas`
        : "Sessão BLE aberta";

    const restoreBtn = document.getElementById("restoreDismissedBtn");
    const restoreLbl = document.getElementById("restoreDismissedLabel");
    if (state.dismissedCount > 0) {
      restoreBtn.classList.remove("hidden");
      restoreLbl.textContent = `Restaurar ocultas (${state.dismissedCount})`;
    } else {
      restoreBtn.classList.add("hidden");
    }

    renderProducts();
    renderOtherPeripherals();
    renderPartyTogether();
    renderActiveDock();
    renderLogs();
  } catch (e) {
    console.error("get_speakers_snapshot falhou:", e);
  }
}

function renderOtherPeripherals() {
  const sec = document.getElementById("otherPeripheralsSection");
  const grid = document.getElementById("otherPeripheralsGrid");
  const hint = document.getElementById("peripheralsHint");
  const list = state.otherPeripherals || [];

  if (!list.length) {
    sec.classList.add("hidden");
    return;
  }

  sec.classList.remove("hidden");
  const lim = state.settings.battery_alert_threshold ?? 20;
  hint.textContent = state.settings.battery_alert_enabled
    ? `Somente dispositivos conectados agora • alerta em ≤ ${lim}%`
    : "Somente dispositivos conectados agora • alertas pausados";

  grid.innerHTML = list.map((p) => {
    const cls = batteryColorClass(p.percent, false);
    const isLow = p.percent <= lim;
    return `
      <div class="peripheral-card ${isLow ? "low-batt" : ""}">
        <div class="peripheral-top">
          <div class="peripheral-icon">${SVG.headphones}</div>
          <div class="peripheral-meta">
            <div class="peripheral-name" title="${escapeHtml(p.name)}">${escapeHtml(p.name)}</div>
            <div class="peripheral-sub">${escapeHtml(p.transport)}${p.mac ? ` • ${p.mac}` : ""}${isLow ? " • Recomendo carregar" : ""}</div>
          </div>
          <div class="peripheral-pct ${cls}">${p.percent}%</div>
        </div>
        <div class="mini-bar">
          <div class="mini-bar-fill ${cls}" style="width: ${p.percent}%"></div>
        </div>
      </div>
    `;
  }).join("");
}

function renderActiveDock() {
  const dockInfo = document.getElementById("dockInfo");
  const dockActions = document.getElementById("dockActions");

  const focusSpeaker =
    state.speakers.find((s) => s.is_gatt_session_open) ||
    state.speakers.find((s) => s.is_a2dp_connected) ||
    state.speakers.find((s) => s.online) ||
    null;

  if (!focusSpeaker) {
    dockInfo.innerHTML = `
      <div class="dock-placeholder-dot"></div>
      <div class="dock-meta">
        <div class="dock-title">Nenhuma caixa ativa no momento</div>
        <div class="dock-sub">Scanner Bluetooth LE aguardando dispositivos próximos</div>
      </div>
    `;
    dockActions.innerHTML = "";
    return;
  }

  const bat = getBatteryInfo(focusSpeaker);
  const inGroup = focusSpeaker.role === "Master" || focusSpeaker.role === "Slave" || focusSpeaker.auracast_active;
  const statusPieces = [];
  if (state.openSessionMacs.length > 1) {
    statusPieces.push(`${state.openSessionMacs.length} sessões BLE ativas`);
  } else if (focusSpeaker.is_gatt_session_open) {
    statusPieces.push("Sessão BLE ativa");
  } else if (focusSpeaker.is_a2dp_connected) {
    statusPieces.push("Áudio PC (A2DP)");
  } else if (focusSpeaker.is_ble_connectable) {
    statusPieces.push("BLE pronto");
  } else if (inGroup) {
    statusPieces.push("Em grupo");
  }
  statusPieces.push(`${bat.label}${bat.charging ? " ⚡" : ""}`);
  if (focusSpeaker.firmware) statusPieces.push(`FW ${focusSpeaker.firmware}`);

  dockInfo.innerHTML = `
    <div class="dock-thumb">
      <img src="${focusSpeaker.image_path}" alt="${escapeHtml(focusSpeaker.model_name)}" />
    </div>
    <div class="dock-meta">
      <div class="dock-title">
        <span>${escapeHtml(focusSpeaker.display_name)}</span>
        <span class="badge ${focusSpeaker.is_gatt_session_open ? "gold" : (focusSpeaker.is_a2dp_connected ? "green" : "")}">
          ${focusSpeaker.is_gatt_session_open ? "Conectada" : (focusSpeaker.is_a2dp_connected ? "A2DP" : "Online")}
        </span>
      </div>
      <div class="dock-sub">${statusPieces.join(" • ")}</div>
    </div>
  `;

  const canConnect = focusSpeaker.online && (focusSpeaker.is_ble_connectable || focusSpeaker.is_gatt_session_open);
  const preferredProto = focusSpeaker.supports_partyboost ? "partyboost" : "auracast";

  dockActions.innerHTML = `
    <button class="btn-secondary btn-sm" id="dockPartyBtn">
      ${preferredProto === "partyboost" ? SVG.partyboost : SVG.auracast}
      <span>Multi-Caixas</span>
    </button>
    <button class="btn-primary btn-sm" id="dockControlBtn">
      ${SVG.sliders}
      <span>${focusSpeaker.is_gatt_session_open ? "Abrir EQ" : (canConnect ? "Conectar Controle" : "Ver EQ & Grupo")}</span>
    </button>
    ${focusSpeaker.is_gatt_session_open ? `<button class="btn-ghost btn-sm" id="dockDisconnectBtn">Encerrar BLE</button>` : ""}
  `;

  document.getElementById("dockPartyBtn")?.addEventListener("click", () => {
    state.partyProto = preferredProto;
    renderPartyTogether();
    setTab("party");
  });

  document.getElementById("dockControlBtn")?.addEventListener("click", () => {
    if (focusSpeaker.is_gatt_session_open && state.detail && state.detail.ble_mac.toLowerCase() === focusSpeaker.ble_mac.toLowerCase()) {
      setTab("detail");
    } else {
      openSpeakerControl(focusSpeaker.ble_mac);
    }
  });

  document.getElementById("dockDisconnectBtn")?.addEventListener("click", async () => {
    await invoke("disconnect_active_speaker", { bleMac: focusSpeaker.ble_mac });
    if (state.detail && state.detail.ble_mac.toLowerCase() === focusSpeaker.ble_mac.toLowerCase()) {
      state.detail = null;
      renderDetail();
    }
    showToast(`Sessão BLE de ${focusSpeaker.display_name} encerrada`);
    await fetchSnapshot();
  });
}

function renderProducts() {
  const grid = document.getElementById("productsGrid");
  if (!state.speakers.length) {
    grid.innerHTML = `
      <div class="empty-state">
        <div class="spinner"></div>
        <p>Nenhuma caixa de som visível no momento.</p>
        <small>Ligue uma caixa compatível por perto. O scanner BLE roda continuamente em segundo plano.</small>
      </div>
    `;
    return;
  }

  grid.innerHTML = state.speakers.map((sp, idx) => {
    const inGroup = sp.role === "Master" || sp.role === "Slave" || sp.auracast_active;
    const badges = [];
    if (sp.is_a2dp_connected) {
      badges.push(`<span class="badge green">Áudio PC (A2DP)</span>`);
    }
    if (sp.is_gatt_session_open) {
      badges.push(`<span class="badge gold">Sessão Ativa</span>`);
    } else if (sp.online && sp.is_ble_connectable) {
      badges.push(`<span class="badge blue">BLE Pronto</span>`);
    } else if (sp.online && inGroup) {
      badges.push(`<span class="badge amber">Em Grupo</span>`);
    } else if (sp.online) {
      badges.push(`<span class="badge amber">BLE Ocupado</span>`);
    } else {
      badges.push(`<span class="badge">Offline</span>`);
    }

    if (sp.role === "Master" || sp.role === "Slave") {
      badges.push(`<span class="badge gold">${sp.auracast_active ? "Auracast" : "PartyBoost"} ${sp.role}</span>`);
    }

    const canConnect = sp.online && (sp.is_ble_connectable || sp.is_gatt_session_open);
    let btnContent = "";
    let btnTooltip = "";
    if (sp.is_gatt_session_open) {
      btnContent = `${SVG.sliders}<span>Abrir Controle</span>`;
    } else if (canConnect) {
      btnContent = `${SVG.bluetooth}<span>Conectar Controle</span>`;
    } else if (sp.online && inGroup) {
      btnContent = `${SVG.sliders}<span>Abrir • Ver EQ &amp; Grupo</span>`;
      btnTooltip = "Abre o painel para visualizar a equalização atual e controlar PartyBoost / Auracast.";
    } else if (sp.online) {
      btnContent = `${SVG.sliders}<span>Abrir • Ver EQ</span>`;
      btnTooltip = "Tenta abrir controle BLE ou exibe a última equalização memorizada.";
    } else {
      btnContent = `${SVG.sliders}<span>Ver EQ salvo (Offline)</span>`;
      btnTooltip = "Abre o último status e equalização memorizados desta caixa.";
    }

    const bat = getBatteryInfo(sp);
    const barClass = batteryColorClass(bat.pct, bat.charging);

    return `
      <div class="speaker-card ${sp.online ? "" : "offline"} ${sp.is_gatt_session_open ? "gatt-open" : ""}">
        <div class="card-top">
          <div class="badge-row">${badges.join("")}</div>
          <button
            class="btn-icon-trash"
            data-remove-idx="${idx}"
            title="Excluir caixa da lista"
            aria-label="Excluir ${escapeHtml(sp.display_name)}"
          >${SVG.trash}</button>
        </div>

        <div class="speaker-visual">
          <img src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
        </div>

        <div class="speaker-info-block">
          <div class="speaker-title" title="${escapeHtml(sp.display_name)}">${escapeHtml(sp.display_name)}</div>
          <div class="speaker-meta-chips">
            <span>${escapeHtml(sp.model_name)}</span>
            <span>•</span>
            <span>${escapeHtml(sp.color)}</span>
            <span>•</span>
            <span>${protoLabel(sp)}</span>
          </div>
          <div class="speaker-mac">
            BLE ${sp.ble_mac}${sp.online ? ` • ${sp.rssi_dbm} dBm` : ""}${sp.firmware ? ` • FW ${escapeHtml(sp.firmware)}` : ""}
          </div>
        </div>

        <div class="battery-strip">
          <div class="battery-strip-head">
            <span class="battery-label">${SVG.battery}<span>${bat.exact ? "Bateria real" : "Bateria (BLE)"}</span></span>
            <span class="battery-pct ${bat.charging ? "charging" : ""}">
              ${bat.charging ? SVG.bolt : ""}<span>${bat.label}</span>
            </span>
          </div>
          <div class="mini-bar">
            <div class="mini-bar-fill ${barClass}" style="width: ${bat.pct ?? 0}%"></div>
          </div>
        </div>

        <div class="card-actions">
          <button
            class="${canConnect ? "btn-primary" : "btn-secondary"}"
            data-connect="${sp.ble_mac}"
            title="${escapeHtml(btnTooltip)}"
          >${btnContent}</button>
        </div>
      </div>
    `;
  }).join("");

  grid.querySelectorAll("[data-connect]").forEach((btn) => {
    btn.addEventListener("click", () => openSpeakerControl(btn.dataset.connect));
  });

  grid.querySelectorAll("[data-remove-idx]").forEach((btn) => {
    btn.addEventListener("click", async (ev) => {
      ev.stopPropagation();
      const idx = Number(btn.dataset.removeIdx);
      const sp = state.speakers[idx];
      if (!sp) return;
      try {
        await invoke("remove_saved_speaker", {
          bleMac: sp.ble_mac,
          classicMac: sp.classic_mac || null,
          pid: sp.pid,
          classicMacCrc: sp.classic_mac_crc ?? null,
        });
        if (state.detail && state.detail.ble_mac.toLowerCase() === sp.ble_mac.toLowerCase()) {
          state.detail = null;
          renderDetail();
        }
        showToast(`${sp.display_name} removida da lista`);
        await fetchSnapshot();
      } catch (e) {
        showToast(`Erro ao remover: ${e}`, true);
      }
    });
  });
}

function renderPartyTogether() {
  const isPB = state.partyProto === "partyboost";
  const protoTitle = isPB ? "PartyBoost" : "Auracast";

  document.getElementById("protoPartyBoostBtn").classList.toggle("active", isPB);
  document.getElementById("protoAuracastBtn").classList.toggle("active", !isPB);
  document.getElementById("radarCard").dataset.proto = state.partyProto;

  document.getElementById("nearbyHint").textContent = isPB
    ? "Somente modelos compatíveis com PartyBoost (Boombox 3, Xtreme 4 — Flip 7 oculta)"
    : "Somente modelos compatíveis com Auracast (Xtreme 4, Flip 7 — Boombox 3 oculta)";

  // ISOLAMENTO RIGOROSO DE PROTOCOLO (Boombox 3 = só PartyBoost; Flip 7 = só Auracast)
  const compatible = state.speakers.filter((s) =>
    s.online && (isPB ? s.supports_partyboost : s.supports_auracast)
  );

  const inGroup = compatible.filter((s) => {
    if (s.role === "Master" || s.role === "Slave") {
      return isPB ? !s.auracast_active : s.auracast_active || !s.supports_partyboost;
    }
    return !isPB && s.auracast_active;
  });

  // Escolha determinística da caixa principal (não oscila com variação de RSSI)
  const mainSpeaker =
    inGroup.find((s) => s.role === "Master" && s.is_a2dp_connected) ||
    inGroup.find((s) => s.role === "Master") ||
    compatible.find((s) => s.is_gatt_session_open) ||
    compatible.find((s) => s.is_a2dp_connected) ||
    compatible[0] ||
    null;

  const radarStage = document.getElementById("radarStage");
  const radarContent = document.getElementById("radarContent");
  const radarActions = document.getElementById("radarActions");
  const nearbyList = document.getElementById("nearbyList");

  radarStage.classList.toggle("active-group", inGroup.length > 0);

  if (!mainSpeaker) {
    radarContent.innerHTML = `
      <p class="muted">Nenhuma caixa compatível com <strong>${protoTitle}</strong> está online no BLE agora.</p>
    `;
    radarActions.innerHTML = "";
    nearbyList.innerHTML = `<div class="muted">Aguardando caixas compatíveis com ${protoTitle}...</div>`;
    return;
  }

  // Mostra a principal + TODAS as caixas vinculadas no grupo (sem sumir nenhuma do radar!)
  const radarSpeakers = [mainSpeaker, ...inGroup.filter((s) => s.ble_mac !== mainSpeaker.ble_mac)];
  const mastersInPb = isPB ? inGroup.filter((s) => s.role === "Master") : [];
  const hasMasterConflict = isPB && mastersInPb.length >= 2;

  radarContent.innerHTML = radarSpeakers.map((sp) => {
    const activeInThis = inGroup.some((g) => g.ble_mac === sp.ble_mac);
    const bat = getBatteryInfo(sp);
    return `
      <div class="radar-node ${activeInThis ? "in-group" : ""}" data-open-radar="${sp.ble_mac}" title="Clique para abrir EQ e controles desta caixa">
        <img src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
        <div class="radar-node-name">${escapeHtml(sp.display_name)}</div>
        <div class="badge-row">
          <span class="badge ${activeInThis ? (isPB ? "gold" : "blue") : ""}">
            ${activeInThis ? `${protoTitle} ${sp.role}` : (sp.is_a2dp_connected ? "Principal (A2DP)" : "Pronta")}
          </span>
          <span class="badge">${bat.label}</span>
        </div>
      </div>
    `;
  }).join("");

  radarContent.querySelectorAll("[data-open-radar]").forEach((node) => {
    node.addEventListener("click", () => openSpeakerControl(node.dataset.openRadar));
  });

  const mainInGroup = inGroup.some((g) => g.ble_mac === mainSpeaker.ble_mac);
  const canControlMain = mainSpeaker.is_ble_connectable || mainSpeaker.is_gatt_session_open;
  const anyControllableInGroup = inGroup.some((s) => s.is_gatt_session_open || s.is_ble_connectable);
  const pbAllLockedByFirmware = isPB && inGroup.length > 0 && !anyControllableInGroup;
  const auracastLiveMulti = !isPB && inGroup.length >= 2 && anyControllableInGroup;

  // Ordem para pareamento em 1 clique: caixa principal/A2DP primeiro, parceiras depois
  const groupStartMacs = [
    mainSpeaker.ble_mac,
    ...compatible.filter((s) => s.ble_mac !== mainSpeaker.ble_mac).map((s) => s.ble_mac),
  ];
  const groupStopMacs = inGroup.map((s) => s.ble_mac);
  const allCompatibleInGroup = compatible.length >= 2 && inGroup.length >= compatible.length;

  const resyncTarget =
    (isPB ? compatible.find((s) => s.slug === "boombox3" && (s.is_gatt_session_open || s.is_ble_connectable)) : null) ||
    (canControlMain ? mainSpeaker : compatible.find((s) => s.is_gatt_session_open || s.is_ble_connectable)) ||
    mainSpeaker;

  const actionBtns = [];
  if (compatible.length >= 2 && !allCompatibleInGroup) {
    actionBtns.push(`
      <button class="btn-primary" id="partyStartAllBtn" title="Abre sessões BLE simultâneas e conecta todas as caixas compatíveis com 1 clique">
        ${isPB ? SVG.partyboost : SVG.auracast}
        <span>Conectar Grupo ${protoTitle} (${compatible.length} caixas)</span>
      </button>
    `);
  }
  if (!mainInGroup) {
    actionBtns.push(`
      <button class="${compatible.length >= 2 ? "btn-secondary" : "btn-primary"}" id="partyStartMainBtn">
        ${isPB ? SVG.partyboost : SVG.auracast}
        <span>Ativar ${protoTitle} só em ${escapeHtml(mainSpeaker.display_name)}</span>
      </button>
    `);
  } else {
    if (inGroup.length >= 2 && anyControllableInGroup) {
      actionBtns.push(`
        <button class="btn-danger" id="partyStopAllBtn" title="Desliga ${protoTitle} em todas as caixas conectadas do grupo">
          <span>Desligar Grupo ${protoTitle} (${inGroup.length} caixas)</span>
        </button>
      `);
    } else if (canControlMain) {
      actionBtns.push(`
        <button class="btn-danger" id="partyStopMainBtn" title="Envia comando AA 6A 01 00 para desligar ${protoTitle}">
          <span>Desligar ${protoTitle} em ${escapeHtml(mainSpeaker.display_name)}</span>
        </button>
      `);
    }
    if (isPB && (resyncTarget.is_gatt_session_open || resyncTarget.is_ble_connectable)) {
      actionBtns.push(`
        <button class="btn-secondary" id="partyResyncBtn" title="Desliga e religa automaticamente o ${protoTitle} (OFF → 900ms → ON) para forçar sincronia entre as caixas">
          <span>Reiniciar ${protoTitle} (${escapeHtml(resyncTarget.display_name)})</span>
        </button>
      `);
    }
  }

  let hintHtml = "";
  if (hasMasterConflict) {
    hintHtml = `<div class="conflict-hint">⚠️ Ambas as caixas estão em modo Master sem sincronizar. Clique em <strong>Reiniciar ${protoTitle}</strong> acima para conectá-las.</div>`;
  } else if (pbAllLockedByFirmware) {
    hintHtml = `<div class="conflict-hint">ℹ️ <strong>Limitação do firmware PartyBoost da JBL:</strong> ao iniciar áudio em grupo, as caixas encerram o Bluetooth LE (ADV_NONCONN) no Windows — não é falha do Auralis. Para encerrar este par com áudio ativo, aperte o botão físico <strong>PartyBoost</strong> na caixa. (No <strong>Auracast</strong>, o controle segue 100% pelo PC.)</div>`;
  } else if (auracastLiveMulti) {
    hintHtml = `<div class="conflict-hint info-good">✓ <strong>Auracast ao vivo com sessões BLE simultâneas:</strong> bateria real, EQ e desligamento de todas as caixas continuam 100% controláveis pelo PC mesmo com áudio tocando.</div>`;
  }

  radarActions.innerHTML = `${actionBtns.join("")}${hintHtml}`;

  document.getElementById("partyStartAllBtn")?.addEventListener("click", () =>
    triggerStartMultiGroup(state.partyProto, groupStartMacs)
  );
  document.getElementById("partyStopAllBtn")?.addEventListener("click", () =>
    triggerStopMultiGroup(state.partyProto, groupStopMacs)
  );
  document.getElementById("partyStartMainBtn")?.addEventListener("click", () =>
    triggerLinkMode(mainSpeaker.ble_mac, state.partyProto, false, `${protoTitle} ativado em ${mainSpeaker.display_name}`)
  );
  document.getElementById("partyStopMainBtn")?.addEventListener("click", () =>
    triggerLinkMode(mainSpeaker.ble_mac, "off", false, `${protoTitle} desligado em ${mainSpeaker.display_name}`)
  );
  document.getElementById("partyResyncBtn")?.addEventListener("click", () =>
    triggerResyncLink(resyncTarget.ble_mac, state.partyProto, resyncTarget.display_name)
  );

  const nearby = compatible.filter((s) => s.ble_mac !== mainSpeaker.ble_mac);
  if (!nearby.length) {
    nearbyList.innerHTML = `
      <div class="nearby-item">
        <div class="nearby-info">
          <div class="nearby-name muted">Nenhuma outra caixa compatível com ${protoTitle} próxima</div>
          <div class="nearby-sub">Ligue outra caixa compatível perto do PC (não precisa parear no áudio do Windows).</div>
        </div>
      </div>
    `;
  } else {
    nearbyList.innerHTML = nearby.map((sp) => {
      const alreadyLinked = inGroup.some((g) => g.ble_mac === sp.ble_mac);
      const canControlNear = sp.is_ble_connectable || sp.is_gatt_session_open;
      const bat = getBatteryInfo(sp);
      return `
        <div class="nearby-item">
          <img src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
          <div class="nearby-info">
            <div class="nearby-name" title="${escapeHtml(sp.display_name)}">${escapeHtml(sp.display_name)}</div>
            <div class="nearby-sub">${escapeHtml(sp.model_name)} • ${bat.label}${sp.rssi_dbm > -99 ? ` • ${sp.rssi_dbm} dBm` : ""}</div>
          </div>
          <div class="nearby-actions">
            ${
              alreadyLinked
                ? `<span class="badge ${isPB ? "gold" : "blue"}">Conectada (${sp.role})</span>
                   ${
                     canControlNear
                       ? `<button class="btn-ghost btn-sm" data-resync-nearby="${sp.ble_mac}" data-resync-name="${escapeHtml(sp.display_name)}" title="Desliga e religa ${protoTitle} nesta caixa">Reiniciar</button>
                          <button class="btn-ghost btn-sm" data-stop-nearby="${sp.ble_mac}" title="Desligar ${protoTitle} nesta caixa">Desligar</button>`
                       : `<button class="btn-ghost btn-sm" data-open-nearby="${sp.ble_mac}" title="Ver EQ e controles">Ver EQ</button>`
                   }`
                : `<button class="btn-primary btn-sm" data-add-nearby="${sp.ble_mac}">
                     + Conectar
                   </button>`
            }
          </div>
        </div>
      `;
    }).join("");

    nearbyList.querySelectorAll("[data-add-nearby]").forEach((btn) => {
      btn.addEventListener("click", () =>
        triggerLinkMode(btn.dataset.addNearby, state.partyProto, true, `Comando ${protoTitle} enviado e confirmado!`)
      );
    });
    nearbyList.querySelectorAll("[data-resync-nearby]").forEach((btn) => {
      btn.addEventListener("click", () =>
        triggerResyncLink(btn.dataset.resyncNearby, state.partyProto, btn.dataset.resyncName)
      );
    });
    nearbyList.querySelectorAll("[data-stop-nearby]").forEach((btn) => {
      btn.addEventListener("click", () =>
        triggerLinkMode(btn.dataset.stopNearby, "off", true, `${protoTitle} desligado na caixa próxima`)
      );
    });
    nearbyList.querySelectorAll("[data-open-nearby]").forEach((btn) => {
      btn.addEventListener("click", () => openSpeakerControl(btn.dataset.openNearby));
    });
  }
}

async function openSpeakerControl(bleMac) {
  if (state.busy) return;
  state.busy = true;
  showToast(`Abrindo painel da caixa...`);
  try {
    const detail = await invoke("open_speaker_panel", { bleMac });
    state.detail = detail;
    syncDetailDrafts(detail);
    renderDetail();
    setTab("detail");
    if (detail.gatt_session_open) {
      showToast(`Conectado: ${detail.info.name || detail.model_name}`);
    } else if (detail.group_locked) {
      showToast(`${detail.info.name || detail.model_name} aberta em modo visualização (em grupo)`);
    } else {
      showToast(`${detail.info.name || detail.model_name} aberta com dados salvos`);
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao abrir caixa: ${e}`, true);
  } finally {
    state.busy = false;
  }
}

function syncDetailDrafts(detail) {
  if (detail.simple_eq) {
    state.eqDraftSimple = [detail.simple_eq.bass, detail.simple_eq.mid, detail.simple_eq.treble];
    state.eqActiveCategory = detail.simple_eq.active_category;
  } else {
    state.eqDraftSimple = [0, 0, 0];
  }

  if (detail.advanced_eq && detail.advanced_eq.custom_bands && detail.advanced_eq.custom_bands.length === 5) {
    state.eqDraft5 = [...detail.advanced_eq.custom_bands];
    state.eqActiveCategory = detail.advanced_eq.active_name;
  } else {
    state.eqDraft5 = [0, 0, 0, 0, 0];
  }

  if (detail.advanced_7band_eq && detail.advanced_7band_eq.custom_gains && detail.advanced_7band_eq.custom_gains.length >= 7) {
    state.eqDraft7 = detail.advanced_7band_eq.custom_gains.slice(0, 7);
    state.eqActiveCategory = detail.advanced_7band_eq.active_name;
  } else {
    state.eqDraft7 = [0, 0, 0, 0, 0, 0, 0];
  }
}

function renderDetail() {
  const empty = document.getElementById("detailEmpty");
  const content = document.getElementById("detailContent");
  const d = state.detail;
  if (!d) {
    empty.classList.remove("hidden");
    content.classList.add("hidden");
    return;
  }

  empty.classList.add("hidden");
  content.classList.remove("hidden");

  document.getElementById("detailImg").src = d.image_path;
  document.getElementById("detailName").textContent = d.info.name || d.model_name;
  document.getElementById("detailSub").textContent =
    `${d.model_name} (${d.color}) • PID 0x${d.pid.toString(16).toUpperCase()} • BLE ${d.ble_mac}` +
    (d.info.classic_mac ? ` • Classic ${d.info.classic_mac}` : "");

  const isReadOnly = !d.gatt_session_open;
  const inGroup = d.info.role === "Master" || d.info.role === "Slave" || d.auracast_active;
  const badges = [];
  if (d.gatt_session_open) {
    badges.push(`<span class="badge gold">Sessão BLE Persistente</span>`);
  } else if (d.group_locked) {
    badges.push(`<span class="badge amber">Modo Visualização • Em Grupo</span>`);
  } else {
    badges.push(`<span class="badge">Modo Visualização</span>`);
  }
  if (d.is_a2dp_connected) badges.push(`<span class="badge green">Áudio PC (A2DP)</span>`);
  if (d.supports_partyboost) badges.push(`<span class="badge">PartyBoost</span>`);
  if (d.supports_auracast) badges.push(`<span class="badge blue">Auracast</span>`);
  document.getElementById("detailBadges").innerHTML = badges.join("");

  const bat = d.info.battery;
  const batEl = document.getElementById("detailBattery");
  const batFill = document.getElementById("detailBatteryFill");
  if (bat) {
    batEl.innerHTML = `${bat.percent}% ${bat.charging ? `<span style="color:var(--sage);font-size:12px;">⚡ Carregando</span>` : ""}`;
    batFill.style.width = `${bat.percent}%`;
    batFill.className = `mini-bar-fill ${batteryColorClass(bat.percent, bat.charging)}`;
  } else {
    batEl.textContent = "--%";
    batFill.style.width = "0%";
    batFill.className = "mini-bar-fill";
  }

  document.getElementById("detailFirmware").textContent = d.info.firmware_version || "--";
  document.getElementById("detailRole").textContent = d.auracast_active
    ? `Auracast (${roleLabel(d.info.role || "Normal")})`
    : roleLabel(d.info.role || "Normal");

  const toneInput = document.getElementById("toneToggle");
  toneInput.checked = Boolean(d.info.feedback_tone);
  toneInput.disabled = isReadOnly;

  const refreshBtn = document.getElementById("detailRefreshBtn");
  const refreshSpan = refreshBtn.querySelector("span");
  if (refreshSpan) {
    refreshSpan.textContent = d.gatt_session_open ? "Sincronizar agora" : "Tentar conectar BLE";
  }
  document.getElementById("detailDisconnectBtn").classList.toggle("hidden", !d.gatt_session_open);

  const protoDesc = document.getElementById("detailProtoDesc");
  if (d.partyboost_firmware_locked) {
    protoDesc.textContent =
      "Limitação do firmware PartyBoost da JBL: ao tocar áudio em grupo, a caixa encerra o BLE no Windows (não é erro do Auralis). Você pode ver o EQ salvo ao lado; para sair do PartyBoost com áudio tocando, use o botão físico na caixa.";
  } else if (d.group_locked) {
    protoDesc.textContent =
      "O firmware trava edições de EQ enquanto está em grupo. Você pode visualizar o EQ atual ao lado e gerenciar o grupo abaixo.";
  } else if (d.auracast_active && d.gatt_session_open) {
    protoDesc.textContent =
      "Auracast ativo com túnel BLE aberto — bateria, EQ e desligamento 100% controláveis pelo PC.";
  } else {
    protoDesc.textContent = "Protocolos compatíveis com este hardware (comandos diretos na caixa)";
  }

  const linkRow = document.getElementById("detailLinkButtons");
  const btns = [];
  if (d.supports_partyboost) {
    if (inGroup && !d.auracast_active) {
      btns.push(`<button class="btn-danger btn-sm" id="btnDetailPbOff"><span>Desligar PartyBoost</span></button>`);
      btns.push(`<button class="btn-secondary btn-sm" id="btnDetailPbResync" title="Desliga e religa o PartyBoost (OFF → 900ms → ON) para sincronizar">${SVG.partyboost}<span>Reiniciar PartyBoost</span></button>`);
    } else {
      btns.push(`<button class="btn-primary btn-sm" id="btnDetailPbOn">${SVG.partyboost}<span>Ligar PartyBoost</span></button>`);
    }
  }
  if (d.supports_auracast) {
    if (d.auracast_active) {
      btns.push(`<button class="btn-danger btn-sm" id="btnDetailAcOff"><span>Desligar Auracast</span></button>`);
    } else {
      btns.push(`<button class="btn-primary btn-sm" id="btnDetailAcOn">${SVG.auracast}<span>Ligar Auracast</span></button>`);
    }
  }
  if (!inGroup) {
    btns.push(`<button class="btn-secondary btn-sm" id="btnDetailLinkOff">Desligar Grupo</button>`);
  }

  // Se esta caixa travou o BLE em grupo (ex.: Xtreme 4), oferece atalho pela caixa parceira acessivel (ex.: Boombox 3)!
  let partnerSpeaker = null;
  if (d.group_locked) {
    partnerSpeaker = state.speakers.find(
      (s) =>
        s.ble_mac.toLowerCase() !== d.ble_mac.toLowerCase() &&
        s.online &&
        (s.role === "Master" || s.role === "Slave") &&
        (s.is_gatt_session_open || s.is_ble_connectable)
    );
    if (partnerSpeaker) {
      btns.push(
        `<button class="btn-secondary btn-sm" id="btnDetailPartnerOff" title="Envia Desligar Grupo pela caixa parceira que está com BLE aberto"><span>Desligar grupo via ${escapeHtml(partnerSpeaker.display_name)}</span></button>`
      );
    }
  }

  linkRow.innerHTML = btns.join("");

  document.getElementById("btnDetailPbOn")?.addEventListener("click", () =>
    triggerLinkMode(d.ble_mac, "partyboost", false, "PartyBoost ativado!")
  );
  document.getElementById("btnDetailPbOff")?.addEventListener("click", () =>
    triggerLinkMode(d.ble_mac, "off", false, "PartyBoost desligado!")
  );
  document.getElementById("btnDetailPbResync")?.addEventListener("click", () =>
    triggerResyncLink(d.ble_mac, "partyboost", d.info.name || d.model_name)
  );
  document.getElementById("btnDetailAcOn")?.addEventListener("click", () =>
    triggerLinkMode(d.ble_mac, "auracast", false, "Auracast ativado!")
  );
  document.getElementById("btnDetailAcOff")?.addEventListener("click", () =>
    triggerLinkMode(d.ble_mac, "off", false, "Auracast desligado!")
  );
  document.getElementById("btnDetailLinkOff")?.addEventListener("click", () =>
    triggerLinkMode(d.ble_mac, "off", false, "Modo de grupo desligado!")
  );
  if (partnerSpeaker) {
    const pMac = partnerSpeaker.ble_mac;
    const pName = partnerSpeaker.display_name;
    document.getElementById("btnDetailPartnerOff")?.addEventListener("click", () =>
      triggerLinkMode(pMac, "off", false, `Grupo desligado via ${pName}!`)
    );
  }

  renderEqSection(d);
}

function drawEqCurve(values, maxAbs) {
  const svg = document.getElementById("eqCurveSvg");
  const wrap = document.getElementById("eqCurveWrap");
  if (!values || !values.length) {
    wrap.classList.add("hidden");
    return;
  }
  wrap.classList.remove("hidden");

  const W = 460;
  const H = 116;
  const padX = 28;
  const padY = 16;
  const usableW = W - padX * 2;
  const usableH = H - padY * 2;
  const midY = H / 2;

  const pts = values.map((v, i) => {
    const x = values.length === 1 ? W / 2 : padX + (usableW * i) / (values.length - 1);
    const norm = Math.max(-1, Math.min(1, v / maxAbs));
    const y = midY - norm * (usableH / 2);
    return { x, y };
  });

  let pathD = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[Math.max(0, i - 1)];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[Math.min(pts.length - 1, i + 2)];
    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = Math.max(padY - 4, Math.min(H - padY + 4, p1.y + (p2.y - p0.y) / 6));
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = Math.max(padY - 4, Math.min(H - padY + 4, p2.y - (p3.y - p1.y) / 6));
    pathD += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }

  const areaD = `${pathD} L ${pts[pts.length - 1].x.toFixed(1)} ${H - 6} L ${pts[0].x.toFixed(1)} ${H - 6} Z`;

  svg.innerHTML = `
    <defs>
      <linearGradient id="eqGrad" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#D4AF7A" stop-opacity="0.28" />
        <stop offset="100%" stop-color="#D4AF7A" stop-opacity="0.01" />
      </linearGradient>
      <linearGradient id="eqStroke" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0%" stop-color="#B98E55" />
        <stop offset="50%" stop-color="#F1DCBA" />
        <stop offset="100%" stop-color="#B98E55" />
      </linearGradient>
    </defs>

    <line x1="8" y1="${padY}" x2="${W - 8}" y2="${padY}" stroke="rgba(255,255,255,0.055)" stroke-dasharray="3 4" />
    <line x1="8" y1="${midY}" x2="${W - 8}" y2="${midY}" stroke="rgba(255,255,255,0.13)" stroke-dasharray="4 4" />
    <line x1="8" y1="${H - padY}" x2="${W - 8}" y2="${H - padY}" stroke="rgba(255,255,255,0.055)" stroke-dasharray="3 4" />

    <text x="10" y="${padY - 4}" fill="rgba(146,144,138,0.68)" font-size="9" font-family="Segoe UI">+${maxAbs} dB</text>
    <text x="10" y="${midY - 4}" fill="rgba(146,144,138,0.68)" font-size="9" font-family="Segoe UI">0 dB</text>
    <text x="10" y="${H - padY + 11}" fill="rgba(146,144,138,0.68)" font-size="9" font-family="Segoe UI">-${maxAbs} dB</text>

    ${pts.map((p) => `<line x1="${p.x.toFixed(1)}" y1="${padY}" x2="${p.x.toFixed(1)}" y2="${H - padY}" stroke="rgba(255,255,255,0.04)" />`).join("")}
    <path d="${areaD}" fill="url(#eqGrad)" />
    <path d="${pathD}" fill="none" stroke="url(#eqStroke)" stroke-width="2.4" stroke-linecap="round" />

    ${pts.map((p) => `
      <circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="6" fill="rgba(212,175,122,0.20)" />
      <circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="3.3" fill="#EBD1A7" stroke="#16171A" stroke-width="1.4" />
    `).join("")}
  `;
}

function matchPresetActive(activeName, preset) {
  if (!activeName) return false;
  const a = String(activeName).toUpperCase();
  if (preset === "JBL SIGNATURE") return a === "SIGNATURE";
  return a === preset;
}

function renderEqSection(d) {
  const presetsRow = document.getElementById("eqPresetsRow");
  const slidersBox = document.getElementById("eqSlidersContainer");
  const subtitle = document.getElementById("eqSubtitle");
  const stateHint = document.getElementById("eqStateHint");
  const applyBtn = document.getElementById("eqApplyBtn");
  const resetBtn = document.getElementById("eqResetBtn");
  const isReadOnly = !d.gatt_session_open;
  const hasSavedEq = Boolean(d.simple_eq || d.advanced_eq || d.advanced_7band_eq);

  applyBtn.disabled = isReadOnly;
  resetBtn.disabled = isReadOnly;
  applyBtn.textContent = isReadOnly
    ? (d.group_locked ? "Bloqueado em grupo" : "Somente leitura")
    : "Aplicar na caixa";
  slidersBox.closest(".eq-card")?.classList.toggle("readonly-eq", isReadOnly);

  if (d.eq_engine === "Simple3Band") {
    subtitle.textContent = "Equalizador nativo 3 bandas (-2 a +2 dB) • Boombox 3";
    stateHint.textContent = isReadOnly
      ? (hasSavedEq ? "Visualizando último EQ lido da caixa (somente leitura em grupo)" : "Conecte fora de grupo uma vez para memorizar o EQ atual")
      : "Personalizado 3 bandas (AA 6E)";
    presetsRow.classList.add("hidden");
    const labels = ["Graves", "Médios", "Agudos"];
    slidersBox.innerHTML = labels.map((lbl, idx) => {
      const val = state.eqDraftSimple[idx];
      return `
        <div class="eq-band-col">
          <span class="eq-val ${val === 0 ? "zero" : ""}" id="eq3Val${idx}">${fmtSigned(val)} dB</span>
          <div class="eq-vslider-wrap">
            <input class="eq-vslider" type="range" min="-2" max="2" step="1" value="${val}" data-eq3="${idx}" ${isReadOnly ? "disabled" : ""} />
          </div>
          <span class="eq-label">${lbl}</span>
        </div>
      `;
    }).join("");

    drawEqCurve(state.eqDraftSimple, 2);

    slidersBox.querySelectorAll("[data-eq3]").forEach((inp) => {
      inp.addEventListener("input", () => {
        if (isReadOnly) return;
        const i = Number(inp.dataset.eq3);
        const v = Number(inp.value);
        state.eqDraftSimple[i] = v;
        const valEl = document.getElementById(`eq3Val${i}`);
        valEl.textContent = `${fmtSigned(v)} dB`;
        valEl.classList.toggle("zero", v === 0);
        drawEqCurve(state.eqDraftSimple, 2);
      });
    });
  } else if (d.eq_engine === "Advanced5BandBiquad") {
    subtitle.textContent = "Equalizador nativo 5 bandas (-6 a +6 dB) + Presets • Xtreme 4";
    const profileTxt = state.eqActiveCategory ? `Perfil ativo na caixa: ${state.eqActiveCategory}` : "5 bandas (AA 97)";
    stateHint.textContent = isReadOnly
      ? (hasSavedEq ? `${profileTxt} • Visualização (firmware trava edição em grupo)` : "Conecte fora de grupo uma vez para ler o EQ atual")
      : profileTxt;
    presetsRow.classList.remove("hidden");
    const presets = ["JBL SIGNATURE", "CHILL", "ENERGETIC", "VOCAL"];
    presetsRow.innerHTML = presets.map((p) => `
      <button class="preset-pill ${matchPresetActive(state.eqActiveCategory, p) ? "active" : ""}" data-preset="${p}" ${isReadOnly ? "disabled" : ""}>${p}</button>
    `).join("");
    presetsRow.querySelectorAll("[data-preset]").forEach((b) => {
      b.addEventListener("click", () => { if (!isReadOnly) applyPreset(d.ble_mac, b.dataset.preset); });
    });

    const labels = ["125 Hz", "250 Hz", "1 kHz", "2 kHz", "4 kHz"];
    slidersBox.innerHTML = labels.map((lbl, idx) => {
      const val = state.eqDraft5[idx];
      return `
        <div class="eq-band-col">
          <span class="eq-val ${val === 0 ? "zero" : ""}" id="eq5Val${idx}">${fmtSigned(val)}</span>
          <div class="eq-vslider-wrap">
            <input class="eq-vslider" type="range" min="-6" max="6" step="1" value="${val}" data-eq5="${idx}" ${isReadOnly ? "disabled" : ""} />
          </div>
          <span class="eq-label">${lbl}</span>
        </div>
      `;
    }).join("");

    drawEqCurve(state.eqDraft5, 6);

    slidersBox.querySelectorAll("[data-eq5]").forEach((inp) => {
      inp.addEventListener("input", () => {
        if (isReadOnly) return;
        const i = Number(inp.dataset.eq5);
        const v = Number(inp.value);
        state.eqDraft5[i] = v;
        const valEl = document.getElementById(`eq5Val${i}`);
        valEl.textContent = fmtSigned(v);
        valEl.classList.toggle("zero", v === 0);
        drawEqCurve(state.eqDraft5, 6);
      });
    });
  } else if (d.eq_engine === "Advanced7BandFloat") {
    subtitle.textContent = "Equalizador nativo 7 bandas paramétrico (-6 a +6 dB) • Flip 7";
    const profileTxt = state.eqActiveCategory ? `Perfil ativo na caixa: ${state.eqActiveCategory}` : "7 bandas paramétricas (AA 97)";
    stateHint.textContent = isReadOnly
      ? (hasSavedEq ? `${profileTxt} • Visualização (somente leitura)` : "Conecte fora de grupo uma vez para ler o EQ atual")
      : profileTxt;
    presetsRow.classList.remove("hidden");
    const presets = ["JBL SIGNATURE", "CHILL", "ENERGETIC", "VOCAL"];
    presetsRow.innerHTML = presets.map((p) => `
      <button class="preset-pill ${matchPresetActive(state.eqActiveCategory, p) ? "active" : ""}" data-preset="${p}" ${isReadOnly ? "disabled" : ""}>${p}</button>
    `).join("");
    presetsRow.querySelectorAll("[data-preset]").forEach((b) => {
      b.addEventListener("click", () => { if (!isReadOnly) applyPreset(d.ble_mac, b.dataset.preset); });
    });

    const labels = ["125", "250", "500", "1k", "2k", "4k", "8k"];
    slidersBox.innerHTML = labels.map((lbl, idx) => {
      const val = state.eqDraft7[idx];
      return `
        <div class="eq-band-col">
          <span class="eq-val ${val === 0 ? "zero" : ""}" id="eq7Val${idx}">${fmtSigned(val)}</span>
          <div class="eq-vslider-wrap">
            <input class="eq-vslider" type="range" min="-6" max="6" step="0.5" value="${val}" data-eq7="${idx}" ${isReadOnly ? "disabled" : ""} />
          </div>
          <span class="eq-label">${lbl} Hz</span>
        </div>
      `;
    }).join("");

    drawEqCurve(state.eqDraft7, 6);

    slidersBox.querySelectorAll("[data-eq7]").forEach((inp) => {
      inp.addEventListener("input", () => {
        if (isReadOnly) return;
        const i = Number(inp.dataset.eq7);
        const v = Number(inp.value);
        state.eqDraft7[i] = v;
        const valEl = document.getElementById(`eq7Val${i}`);
        valEl.textContent = fmtSigned(v);
        valEl.classList.toggle("zero", v === 0);
        drawEqCurve(state.eqDraft7, 6);
      });
    });
  } else {
    subtitle.textContent = "Modelo sem perfil de EQ mapeado";
    presetsRow.classList.add("hidden");
    document.getElementById("eqCurveWrap").classList.add("hidden");
    slidersBox.innerHTML = `<p class="muted" style="padding:18px;text-align:center;">Sem suporte de EQ configurado para este PID.</p>`;
  }
}

async function applyPreset(bleMac, preset) {
  if (state.busy) return;
  state.busy = true;
  try {
    const detail = await invoke("set_preset_eq", { bleMac, preset });
    state.detail = detail;
    syncDetailDrafts(detail);
    renderDetail();
    showToast(`Preset ${preset} aplicado na caixa!`);
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao aplicar preset: ${e}`, true);
  } finally {
    state.busy = false;
  }
}

async function triggerLinkMode(bleMac, mode, isSecondary, okMessage) {
  if (state.busy) return;
  state.busy = true;
  showToast(`Enviando comando Bluetooth (${mode}) com confirmação...`);
  try {
    await invoke("set_link_mode", { bleMac, mode, isSecondary });
    showToast(okMessage);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
        renderDetail();
      }
    }
    await fetchSnapshot();
  } catch (e) {
    const errTxt = String(e);
    if (errTxt.includes("inacessivel") || errTxt.includes("Unreachable")) {
      showToast("A caixa travou o BLE enquanto está em grupo — desligue pela caixa parceira ou pelo botão físico.", true);
    } else {
      showToast(`Falha: ${errTxt}`, true);
    }
  } finally {
    state.busy = false;
  }
}

async function triggerStartMultiGroup(protocol, bleMacs) {
  if (state.busy) return;
  state.busy = true;
  const label = protocol === "auracast" ? "Auracast" : "PartyBoost";
  showToast(`Abrindo túneis BLE simultâneos e conectando ${bleMacs.length} caixas em ${label}...`);
  try {
    const res = await invoke("start_multi_group", { protocol, bleMacs });
    showToast(res.message || `Grupo ${label} conectado!`);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
        renderDetail();
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`${e}`, true);
    await fetchSnapshot();
  } finally {
    state.busy = false;
  }
}

async function triggerStopMultiGroup(protocol, bleMacs) {
  if (state.busy) return;
  state.busy = true;
  const label = protocol === "auracast" ? "Auracast" : "PartyBoost";
  showToast(`Desligando ${label} nas caixas do grupo...`);
  try {
    const res = await invoke("stop_multi_group", { protocol, bleMacs });
    showToast(res.message || `Grupo ${label} desligado!`);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
        renderDetail();
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`${e}`, true);
    await fetchSnapshot();
  } finally {
    state.busy = false;
  }
}

async function triggerResyncLink(bleMac, mode, speakerName) {
  if (state.busy) return;
  state.busy = true;
  const label = mode === "auracast" ? "Auracast" : "PartyBoost";
  showToast(`Reiniciando ${label} em ${speakerName} (desligando e religando)...`);
  try {
    await invoke("resync_partyboost_speaker", { bleMac, mode });
    showToast(`${label} reiniciado em ${speakerName} — sincronizando grupo!`);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
        renderDetail();
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao reiniciar ${label}: ${e}`, true);
  } finally {
    state.busy = false;
  }
}

function renderLogs() {
  document.getElementById("toggleLogLabel").textContent = `Log (${state.logs.length})`;
  const body = document.getElementById("logBody");
  body.innerHTML = state.logs
    .slice()
    .reverse()
    .map((l) => {
      const t = new Date(l.ts_ms).toLocaleTimeString("pt-BR");
      return `
        <div class="log-line">
          <span class="muted">[${t}]</span>
          <span class="log-dir ${l.direction}">${l.direction}</span>
          <span class="muted">${escapeHtml(l.target)}</span>
          <span>${escapeHtml(l.message)}</span>
        </div>
      `;
    })
    .join("");
}

function fmtSigned(v) {
  const num = Number(v);
  if (Number.isNaN(num)) return "0";
  const str = Number.isInteger(num) ? String(num) : num.toFixed(1);
  return num > 0 ? `+${str}` : str;
}

function escapeHtml(s) {
  return String(s || "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

// Wire up UI events
document.getElementById("brandHomeBtn").addEventListener("click", () => setTab("products"));

document.querySelectorAll(".nav-pill").forEach((btn) => {
  btn.addEventListener("click", () => setTab(btn.dataset.tab));
});

document.getElementById("refreshAllBtn").addEventListener("click", async () => {
  await fetchSnapshot();
  showToast("Lista de caixas atualizada");
});

document.getElementById("restoreDismissedBtn").addEventListener("click", async () => {
  await invoke("restore_dismissed_speakers");
  showToast("Caixas ocultadas restauradas no scanner BLE");
  await fetchSnapshot();
});

document.getElementById("protoPartyBoostBtn").addEventListener("click", () => {
  state.partyProto = "partyboost";
  renderPartyTogether();
});

document.getElementById("protoAuracastBtn").addEventListener("click", () => {
  state.partyProto = "auracast";
  renderPartyTogether();
});

document.getElementById("detailRefreshBtn").addEventListener("click", async () => {
  if (state.busy || !state.detail) return;
  state.busy = true;
  try {
    const d = state.detail.gatt_session_open
      ? await invoke("refresh_active_speaker", { bleMac: state.detail.ble_mac })
      : await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac });
    if (d) {
      state.detail = d;
      syncDetailDrafts(d);
      renderDetail();
      showToast(d.gatt_session_open ? "Status sincronizado direto da caixa" : "Dados atualizados (firmware PartyBoost trava BLE durante áudio)");
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao sincronizar: ${e}`, true);
    await fetchSnapshot();
  } finally {
    state.busy = false;
  }
});

document.getElementById("detailDisconnectBtn").addEventListener("click", async () => {
  const mac = state.detail ? state.detail.ble_mac : null;
  await invoke("disconnect_active_speaker", { bleMac: mac });
  state.detail = null;
  renderDetail();
  setTab("products");
  showToast("Sessão BLE encerrada com segurança");
  await fetchSnapshot();
});

document.getElementById("toneToggle").addEventListener("change", async (ev) => {
  if (!state.detail) return;
  const enabled = ev.target.checked;
  try {
    const d = await invoke("set_feedback_tone", { bleMac: state.detail.ble_mac, enabled });
    state.detail = d;
    renderDetail();
    showToast(`Sons de aviso ${enabled ? "ligados" : "desligados"}`);
    await fetchSnapshot();
  } catch (e) {
    ev.target.checked = !enabled;
    showToast(`Erro ao alterar sons: ${e}`, true);
  }
});

document.getElementById("eqResetBtn").addEventListener("click", () => {
  if (!state.detail) return;
  state.eqDraftSimple = [0, 0, 0];
  state.eqDraft5 = [0, 0, 0, 0, 0];
  state.eqDraft7 = [0, 0, 0, 0, 0, 0, 0];
  renderEqSection(state.detail);
});

document.getElementById("eqApplyBtn").addEventListener("click", async () => {
  if (!state.detail || state.busy) return;
  state.busy = true;
  const d = state.detail;
  try {
    let updated = null;
    if (d.eq_engine === "Simple3Band") {
      const [bass, mid, treble] = state.eqDraftSimple;
      updated = await invoke("set_simple_eq", { bleMac: d.ble_mac, bass, mid, treble });
    } else if (d.eq_engine === "Advanced5BandBiquad") {
      updated = await invoke("set_5band_eq", { bleMac: d.ble_mac, bands: state.eqDraft5 });
    } else if (d.eq_engine === "Advanced7BandFloat") {
      updated = await invoke("set_7band_eq", { bleMac: d.ble_mac, gains: state.eqDraft7 });
    }
    if (updated) {
      state.detail = updated;
      syncDetailDrafts(updated);
      renderDetail();
      showToast("Equalizador aplicado na caixa!");
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao aplicar EQ: ${e}`, true);
  } finally {
    state.busy = false;
  }
});

const logDrawer = document.getElementById("logDrawer");
document.getElementById("toggleLogBtn").addEventListener("click", () => {
  logDrawer.classList.toggle("hidden");
});
document.getElementById("closeLogBtn").addEventListener("click", () => {
  logDrawer.classList.add("hidden");
});

listen("speakers-updated", () => {
  fetchSnapshot();
});

// ==================== GITHUB AUTO-UPDATER ====================
function fmtMb(bytes) {
  if (!bytes || bytes <= 0) return "0.0 MB";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function updateTopbarBadge() {
  const btn = document.getElementById("updateCheckBtn");
  const lbl = document.getElementById("updateCheckLabel");
  if (state.updateInfo && state.updateInfo.update_available) {
    btn.classList.add("has-update");
    lbl.textContent = `Nova v${state.updateInfo.latest_version}`;
    btn.title = `Atualização v${state.updateInfo.latest_version} disponível no GitHub`;
  } else {
    btn.classList.remove("has-update");
    lbl.textContent = `v${state.appVersion}`;
    btn.title = `Auralis v${state.appVersion} — Clique para verificar atualizações no GitHub`;
  }
}

function openUpdateModal(info) {
  state.updateInfo = info;
  updateTopbarBadge();

  const available = Boolean(info.update_available);
  const badge = document.getElementById("updateVersionBadge");
  const title = document.getElementById("updateModalTitle");
  const sub = document.getElementById("updateModalSub");
  const notes = document.getElementById("updateNotesBox");
  const dlBtn = document.getElementById("updateDownloadBtn");
  const rsBtn = document.getElementById("updateRestartBtn");
  const recheckBtn = document.getElementById("updateRecheckBtn");
  const laterBtn = document.getElementById("updateLaterBtn");
  const progWrap = document.getElementById("updateProgressWrap");

  if (available) {
    badge.textContent = `v${info.current_version} (Build #${info.current_build || state.appBuild}) → v${info.latest_version}`;
    title.textContent = `Auralis v${info.latest_version} disponível`;
    const sizeStr = info.size_bytes ? ` • ${fmtMb(info.size_bytes)}` : "";
    sub.textContent = `Instalador oficial (${info.installer_name || "Auralis_Setup_x64.exe"})${sizeStr}`;
    notes.textContent =
      (info.release_notes && info.release_notes.trim()) ||
      "Nova versão disponível no GitHub Releases. A atualização é aplicada automaticamente via /UPDATE /AUTO_RESTART.";
    recheckBtn.classList.add("hidden");
    laterBtn.textContent = state.updateReady ? "Instalar Depois" : "Lembrar Mais Tarde";
    if (state.updateReady) {
      dlBtn.classList.add("hidden");
      rsBtn.classList.remove("hidden");
      progWrap.classList.remove("hidden");
    } else {
      dlBtn.classList.remove("hidden");
      dlBtn.disabled = state.updateDownloading;
      dlBtn.textContent = state.updateDownloading ? "Baixando..." : "Baixar Atualização";
      rsBtn.classList.add("hidden");
      if (!state.updateDownloading) progWrap.classList.add("hidden");
    }
  } else {
    badge.textContent = `v${info.current_version} • Build #${info.current_build || state.appBuild}`;
    title.textContent = "Auralis está atualizado";
    sub.textContent = "GitHub Releases • ArthurA32/auralis";
    notes.textContent = `Você já está utilizando a versão mais recente (v${info.current_version}).\n\nQuando uma nova versão for publicada no GitHub, o Auralis baixará o instalador oficial (Auralis_Setup_x64.exe) e aplicará o upgrade silenciosamente com reinício automático (/UPDATE /AUTO_RESTART).`;
    dlBtn.classList.add("hidden");
    rsBtn.classList.add("hidden");
    progWrap.classList.add("hidden");
    recheckBtn.classList.remove("hidden");
    laterBtn.textContent = "Entendido";
  }

  document.getElementById("updateModal").classList.remove("hidden");
}

function closeUpdateModal() {
  if (state.updateDownloading) return;
  document.getElementById("updateModal").classList.add("hidden");
}

async function runUpdateCheck(openWhenCurrent = true) {
  showToast("Verificando atualizações no GitHub...");
  try {
    const res = await invoke("check_for_updates");
    state.appVersion = res.current_version || state.appVersion;
    state.appBuild = res.current_build || state.appBuild;
    state.updateInfo = res;
    updateTopbarBadge();
    if (res.update_available || openWhenCurrent) {
      openUpdateModal(res);
    } else {
      showToast(`Auralis v${res.current_version} já está na versão mais recente`);
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao verificar atualizações: ${e}`, true);
  }
}

document.getElementById("updateCheckBtn").addEventListener("click", async () => {
  if (state.updateInfo && state.updateInfo.update_available) {
    openUpdateModal(state.updateInfo);
    return;
  }
  await runUpdateCheck(true);
});

document.getElementById("updateRecheckBtn").addEventListener("click", () => runUpdateCheck(true));
document.getElementById("closeUpdateModalBtn").addEventListener("click", closeUpdateModal);
document.getElementById("updateLaterBtn").addEventListener("click", closeUpdateModal);

document.getElementById("updateDownloadBtn").addEventListener("click", async () => {
  if (!state.updateInfo || !state.updateInfo.download_url || state.updateDownloading) return;
  state.updateDownloading = true;
  state.updateReady = false;

  const dlBtn = document.getElementById("updateDownloadBtn");
  const rsBtn = document.getElementById("updateRestartBtn");
  const progWrap = document.getElementById("updateProgressWrap");
  dlBtn.disabled = true;
  dlBtn.textContent = "Baixando instalador...";
  progWrap.classList.remove("hidden");
  document.getElementById("updateProgressStage").textContent = "Baixando Auralis_Setup_x64.exe...";
  document.getElementById("updateProgressPct").textContent = "0%";
  document.getElementById("updateProgressFill").style.width = "0%";
  document.getElementById("updateProgressFill").className = "mini-bar-fill";
  document.getElementById("updateProgressBytes").textContent = "Conectando ao GitHub...";

  try {
    const sha = await invoke("download_update", {
      version: state.updateInfo.latest_version,
      downloadUrl: state.updateInfo.download_url,
      sha256Url: state.updateInfo.sha256_url || null,
    });
    state.updateReady = true;
    document.getElementById("updateProgressStage").textContent = `Instalador pronto e verificado via SHA-256 (${sha.slice(0, 12)}...)`;
    document.getElementById("updateProgressPct").textContent = "100%";
    document.getElementById("updateProgressFill").style.width = "100%";
    document.getElementById("updateProgressFill").className = "mini-bar-fill good";
    document.getElementById("updateLaterBtn").textContent = "Instalar Depois";
    dlBtn.classList.add("hidden");
    rsBtn.classList.remove("hidden");
    showToast("Instalador pronto! Clique em Instalar e Reiniciar Agora.");
  } catch (e) {
    dlBtn.disabled = false;
    dlBtn.textContent = "Tentar novamente";
    document.getElementById("updateProgressStage").textContent = "Falha no download";
    showToast(`Erro no download: ${e}`, true);
  } finally {
    state.updateDownloading = false;
  }
});

document.getElementById("updateRestartBtn").addEventListener("click", async () => {
  const rsBtn = document.getElementById("updateRestartBtn");
  rsBtn.disabled = true;
  rsBtn.textContent = "Iniciando instalador (/UPDATE)...";
  try {
    await invoke("apply_update_and_restart");
  } catch (e) {
    rsBtn.disabled = false;
    rsBtn.textContent = "Instalar e Reiniciar Agora";
    showToast(`Erro ao disparar instalador: ${e}`, true);
  }
});

listen("update-available", (ev) => {
  if (ev.payload && ev.payload.update_available) {
    state.updateInfo = ev.payload;
    updateTopbarBadge();
    showToast(`Nova versão v${ev.payload.latest_version} disponível — clique no topo para atualizar`);
  }
});

listen("update-progress", (ev) => {
  const p = ev.payload;
  if (!p) return;
  const pct = p.percent ?? 0;
  document.getElementById("updateProgressPct").textContent = `${pct}%`;
  document.getElementById("updateProgressFill").style.width = `${pct}%`;
  if (p.stage === "verifying") {
    document.getElementById("updateProgressStage").textContent = "Validando assinatura SHA-256 do instalador...";
  } else if (p.stage === "ready") {
    document.getElementById("updateProgressStage").textContent = "Instalador pronto! Deseja atualizar agora?";
  } else {
    document.getElementById("updateProgressStage").textContent = "Baixando Auralis_Setup_x64.exe...";
  }
  const totalTxt = p.total_bytes ? ` / ${fmtMb(p.total_bytes)}` : "";
  document.getElementById("updateProgressBytes").textContent = `${fmtMb(p.downloaded_bytes)}${totalTxt}`;
});

invoke("get_app_version")
  .then((info) => {
    if (info && info.version) {
      state.appVersion = info.version;
      state.appBuild = info.build || state.appBuild;
    } else if (typeof info === "string") {
      state.appVersion = info;
    }
    updateTopbarBadge();
  })
  .catch(() => {});

// ==================== SETTINGS & BATTERY MONITOR ====================
let draftThreshold = 20;

function syncSettingsModalUi(cfg) {
  document.getElementById("cfgMinimizeTray").checked = Boolean(cfg.minimize_to_tray);
  document.getElementById("cfgStartWindows").checked = Boolean(cfg.start_with_windows);
  document.getElementById("cfgBatteryAlert").checked = Boolean(cfg.battery_alert_enabled);
  document.getElementById("cfgMonitorOthers").checked = Boolean(cfg.monitor_other_bt_peripherals);
  draftThreshold = Number(cfg.battery_alert_threshold || 20);
  document.querySelectorAll("#thresholdPills [data-threshold]").forEach((btn) => {
    btn.classList.toggle("active", Number(btn.dataset.threshold) === draftThreshold);
  });
}

document.querySelectorAll("#thresholdPills [data-threshold]").forEach((btn) => {
  btn.addEventListener("click", () => {
    draftThreshold = Number(btn.dataset.threshold);
    document.querySelectorAll("#thresholdPills [data-threshold]").forEach((b) => {
      b.classList.toggle("active", Number(b.dataset.threshold) === draftThreshold);
    });
  });
});

document.getElementById("settingsBtn").addEventListener("click", async () => {
  try {
    const cfg = await invoke("get_app_settings");
    if (cfg) state.settings = cfg;
  } catch (_) {}
  syncSettingsModalUi(state.settings);
  document.getElementById("settingsModal").classList.remove("hidden");
});

document.getElementById("closeSettingsModalBtn").addEventListener("click", () => {
  document.getElementById("settingsModal").classList.add("hidden");
});

document.getElementById("btnSaveSettings").addEventListener("click", async () => {
  const payload = {
    minimize_to_tray: document.getElementById("cfgMinimizeTray").checked,
    start_with_windows: document.getElementById("cfgStartWindows").checked,
    battery_alert_enabled: document.getElementById("cfgBatteryAlert").checked,
    battery_alert_threshold: draftThreshold,
    monitor_other_bt_peripherals: document.getElementById("cfgMonitorOthers").checked,
  };
  try {
    const saved = await invoke("update_app_settings", { settings: payload });
    state.settings = saved;
    document.getElementById("settingsModal").classList.add("hidden");
    showToast("Configurações salvas!");
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao salvar configurações: ${e}`, true);
  }
});

document.getElementById("btnTestBatteryToast").addEventListener("click", async () => {
  try {
    await invoke("test_battery_notification");
    showToast("Popup do Auralis exibido no canto inferior direito!");
  } catch (e) {
    showToast(`Erro ao enviar notificação: ${e}`, true);
  }
});

document.getElementById("btnHideToTrayNow").addEventListener("click", async () => {
  document.getElementById("settingsModal").classList.add("hidden");
  await invoke("hide_to_tray");
});

invoke("get_app_settings")
  .then((cfg) => {
    if (cfg) {
      state.settings = cfg;
      renderOtherPeripherals();
    }
  })
  .catch(() => {});

fetchSnapshot();

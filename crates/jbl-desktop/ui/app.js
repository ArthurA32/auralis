// Auralis Audio Control — Painel Compacto Dock (Obsidiana OLED) 100% conectado ao backend Rust via Tauri v2.

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const SVG = {
  bolt: `<svg viewBox="0 0 24 24" width="12" height="12" fill="currentColor"><path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z"/></svg>`,
  bluetooth: `<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6.5 6.5 17.5 17.5 12 23 12 1 17.5 6.5 6.5 17.5"/></svg>`,
  sliders: `<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/></svg>`,
  partyboost: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18.178 8c5.096 0 5.096 8 0 8-5.095 0-7.133-8-12.739-8-4.585 0-4.585 8 0 8 5.606 0 7.644-8 12.74-8z"/></svg>`,
  auracast: `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9"/><path d="M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"/><circle cx="12" cy="12" r="2" fill="currentColor"/><path d="M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"/><path d="M19.1 4.9C23 8.8 23 15.1 19.1 19"/></svg>`,
  headphones: `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z"/></svg>`,
};

const state = {
  partyProto: "partyboost", // "partyboost" | "auracast"
  speakers: [],
  nearbySpeakers: [],
  nearbyDrawerOpen: false,
  otherPeripherals: [],
  activeBleMac: null,
  openSessionMacs: [],
  selectedBleMac: null,
  dismissedCount: 0,
  detail: null,
  logs: [],
  busy: false,
  busySince: 0,
  eqCollapsed: false,
  eqDraftSimple: [0, 0, 0],
  eqDraft5: [0, 0, 0, 0, 0],
  eqDraft7: [0, 0, 0, 0, 0, 0, 0],
  eqActiveCategory: null,
  appVersion: "1.4.1",
  appBuild: 13,
  appTarget: "Windows Nativo",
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
  toastTimer = setTimeout(() => el.classList.add("hidden"), 4000);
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

function shortSpeakerName(sp) {
  const model = (sp.model_name || "").replace(/^JBL\s+/i, "").trim();
  if (model) return model;
  return (sp.display_name || "Caixa").replace(/^JBL\s+/i, "").trim();
}

function protoLabel(sp) {
  if (sp.supports_partyboost && sp.supports_auracast) return "PartyBoost + Auracast";
  if (sp.supports_partyboost) return "PartyBoost";
  if (sp.supports_auracast) return "Auracast";
  return "-";
}

function roleLabel(role) {
  switch (role) {
    case "Master": return "Master";
    case "Slave": return "Slave";
    case "Normal": return "Normal";
    default: return "Normal";
  }
}

function getSelectedSpeakerCard() {
  if (state.selectedBleMac) {
    const exact = state.speakers.find(
      (s) => s.ble_mac.toLowerCase() === state.selectedBleMac.toLowerCase()
    );
    if (exact) return exact;
  }
  return (
    state.speakers.find((s) => s.is_gatt_session_open) ||
    state.speakers.find((s) => s.is_a2dp_connected) ||
    state.speakers.find((s) => s.online) ||
    state.speakers[0] ||
    null
  );
}

async function fetchSnapshot() {
  try {
    const snap = await invoke("get_speakers_snapshot");
    state.speakers = snap.speakers || [];
    state.nearbySpeakers = snap.nearby_speakers || [];
    state.otherPeripherals = snap.other_peripherals || [];
    state.activeBleMac = snap.active_ble_mac || null;
    state.openSessionMacs = snap.open_session_macs || [];
    state.dismissedCount = snap.dismissed_count || 0;
    state.logs = snap.logs || [];

    const sel = getSelectedSpeakerCard();
    if (sel) {
      state.selectedBleMac = sel.ble_mac;
    } else {
      state.selectedBleMac = null;
    }

    const openCount = state.openSessionMacs.length;
    document.getElementById("bleStatusText").textContent =
      openCount > 1
        ? `${openCount} sessões BLE`
        : openCount === 1
          ? "1 sessão BLE"
          : "BLE Ativo";

    document.getElementById("speakersCount").textContent = String(state.speakers.length);

    const nearbyBtn = document.getElementById("nearbyToggleBtn");
    const nearbyLbl = document.getElementById("nearbyToggleLabel");
    if (state.nearbySpeakers.length > 0) {
      nearbyBtn.classList.remove("hidden");
      nearbyLbl.textContent = state.nearbyDrawerOpen
        ? `Ocultar próximas (${state.nearbySpeakers.length})`
        : `+ Próximas (${state.nearbySpeakers.length})`;
    } else {
      state.nearbyDrawerOpen = false;
      nearbyBtn.classList.add("hidden");
    }

    const restoreBtn = document.getElementById("restoreDismissedBtn");
    const restoreLbl = document.getElementById("restoreDismissedLabel");
    if (state.dismissedCount > 0) {
      restoreBtn.classList.remove("hidden");
      restoreLbl.textContent = `Restaurar (${state.dismissedCount})`;
    } else {
      restoreBtn.classList.add("hidden");
    }

    renderSpeakerStrip();
    renderNearbyDrawer();
    renderSelectedHero();
    renderMultiGroup();
    renderEqCard();
    renderOtherPeripherals();
    renderLogs();
  } catch (e) {
    console.error("get_speakers_snapshot falhou:", e);
  }
}

function renderSpeakerStrip() {
  const strip = document.getElementById("speakerStrip");
  if (!state.speakers.length) {
    strip.innerHTML = `
      <div class="empty-compact">
        <span>Nenhuma caixa JBL conectada no Bluetooth deste PC. Conecte sua caixa no Bluetooth do Windows para adicioná-la automaticamente.</span>
      </div>
    `;
    return;
  }

  const selectedMac = (state.selectedBleMac || "").toLowerCase();

  strip.innerHTML = state.speakers.map((sp, idx) => {
    const isSel = sp.ble_mac.toLowerCase() === selectedMac;
    const inGroup = sp.role === "Master" || sp.role === "Slave" || sp.auracast_active;
    const dotCls = sp.is_gatt_session_open
      ? "ble"
      : sp.is_a2dp_connected
        ? "a2dp"
        : inGroup
          ? "group"
          : "";
    const bat = getBatteryInfo(sp);
    const batCls = batteryColorClass(bat.pct, bat.charging);

    return `
      <div class="speaker-pill ${isSel ? "selected" : ""} ${sp.online ? "" : "offline"}" data-pick-mac="${sp.ble_mac}" title="${escapeHtml(sp.display_name)} (${protoLabel(sp)})">
        <span class="pill-status-dot ${dotCls}"></span>
        <button class="pill-remove" data-remove-idx="${idx}" title="Remover da lista" aria-label="Remover ${escapeHtml(sp.display_name)}">✕</button>
        <div class="pill-img-wrap">
          <img src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
        </div>
        <div class="pill-name">${escapeHtml(shortSpeakerName(sp))}</div>
        <div class="pill-bat ${batCls}">
          ${bat.charging ? SVG.bolt : ""}<span>${bat.label}</span>
        </div>
      </div>
    `;
  }).join("");

  strip.querySelectorAll("[data-pick-mac]").forEach((card) => {
    card.addEventListener("click", () => {
      const mac = card.dataset.pickMac;
      state.selectedBleMac = mac;
      renderSpeakerStrip();
      renderSelectedHero();
      openSpeakerControl(mac);
    });
  });

  strip.querySelectorAll("[data-remove-idx]").forEach((btn) => {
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
        }
        if (state.selectedBleMac && state.selectedBleMac.toLowerCase() === sp.ble_mac.toLowerCase()) {
          state.selectedBleMac = null;
        }
        showToast(`${sp.display_name} removida da lista`);
        await fetchSnapshot();
      } catch (e) {
        showToast(`Erro ao remover: ${e}`, true);
      }
    });
  });
}

function renderNearbyDrawer() {
  const drawer = document.getElementById("nearbyDrawer");
  if (!drawer) return;
  if (!state.nearbyDrawerOpen || !state.nearbySpeakers.length) {
    drawer.classList.add("hidden");
    drawer.innerHTML = "";
    return;
  }

  drawer.classList.remove("hidden");
  drawer.innerHTML = `
    <div class="nearby-drawer-head">
      <span>Caixas JBL no alcance (não conectadas ao Bluetooth — ignoradas automaticamente)</span>
    </div>
    ${state.nearbySpeakers
      .map((sp) => {
        const statusTxt = sp.is_paired_in_windows ? "Pareada (desconectada)" : "Não pareada neste PC";
        return `
          <div class="nearby-row">
            <img class="nearby-thumb" src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
            <div class="nearby-info">
              <div class="nearby-title">${escapeHtml(sp.display_name)}</div>
              <div class="nearby-sub">${escapeHtml(sp.model_name)} • ${statusTxt} • ${sp.rssi_dbm} dBm</div>
            </div>
            <button class="btn-secondary btn-xs" data-add-nearby="${sp.ble_mac}">+ Adicionar</button>
          </div>
        `;
      })
      .join("")}
  `;

  drawer.querySelectorAll("[data-add-nearby]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const mac = btn.dataset.addNearby;
      btn.disabled = true;
      try {
        const label = await invoke("add_nearby_speaker", { bleMac: mac });
        state.selectedBleMac = mac;
        showToast(`${label} adicionada às Minhas Caixas`);
        await fetchSnapshot();
      } catch (e) {
        btn.disabled = false;
        showToast(`Erro ao adicionar caixa: ${e}`, true);
      }
    });
  });
}

document.getElementById("nearbyToggleBtn")?.addEventListener("click", () => {
  state.nearbyDrawerOpen = !state.nearbyDrawerOpen;
  const lbl = document.getElementById("nearbyToggleLabel");
  if (lbl && state.nearbySpeakers.length > 0) {
    lbl.textContent = state.nearbyDrawerOpen
      ? `Ocultar próximas (${state.nearbySpeakers.length})`
      : `+ Próximas (${state.nearbySpeakers.length})`;
  }
  renderNearbyDrawer();
});

function renderSelectedHero() {
  const cardEl = document.getElementById("selectedSpeakerCard");
  const sp = getSelectedSpeakerCard();
  if (!sp) {
    cardEl.classList.add("hidden");
    return;
  }
  cardEl.classList.remove("hidden");

  const detailMatch =
    state.detail && state.detail.ble_mac.toLowerCase() === sp.ble_mac.toLowerCase()
      ? state.detail
      : null;

  document.getElementById("heroImg").src = sp.image_path;
  document.getElementById("heroName").textContent = sp.display_name;
  document.getElementById("heroSub").textContent =
    `${sp.model_name} • ${sp.color}${sp.firmware ? ` • FW ${sp.firmware}` : ""}${sp.online && sp.rssi_dbm > -99 ? ` • ${sp.rssi_dbm} dBm` : ""}`;

  const inGroup = sp.role === "Master" || sp.role === "Slave" || sp.auracast_active;
  const badges = [];
  if (sp.is_gatt_session_open) {
    badges.push(`<span class="badge gold">Sessão BLE</span>`);
  } else if (sp.online && sp.is_ble_connectable) {
    badges.push(`<span class="badge blue">BLE Pronto</span>`);
  } else if (sp.online && inGroup) {
    badges.push(`<span class="badge amber">Em Grupo</span>`);
  } else if (!sp.online) {
    badges.push(`<span class="badge">Offline</span>`);
  }
  if (sp.is_a2dp_connected) {
    badges.push(`<span class="badge green">Áudio PC</span>`);
  }
  if (sp.role === "Master" || sp.role === "Slave") {
    badges.push(`<span class="badge ${sp.auracast_active ? "blue" : "gold"}">${sp.auracast_active ? "Auracast" : "PartyBoost"} ${sp.role}</span>`);
  }
  document.getElementById("heroBadges").innerHTML = badges.join("");

  const bat = getBatteryInfo(sp);
  const barCls = batteryColorClass(bat.pct, bat.charging);
  document.getElementById("heroBattLabel").textContent = bat.exact ? "Bateria real" : "Bateria (BLE)";
  document.getElementById("heroBattVal").innerHTML = `${bat.label}${bat.charging ? " ⚡" : ""}`;
  const fill = document.getElementById("heroBattFill");
  fill.style.width = `${bat.pct ?? 0}%`;
  fill.className = `mini-bar-fill ${barCls}`;

  const toneInput = document.getElementById("toneToggle");
  toneInput.checked = Boolean(detailMatch?.info?.feedback_tone);
  toneInput.disabled = !sp.is_gatt_session_open;

  const canConnect = sp.online && (sp.is_ble_connectable || sp.is_gatt_session_open);
  const connectLbl = document.getElementById("heroConnectLabel");
  if (sp.is_gatt_session_open) {
    connectLbl.textContent = "Sincronizar agora";
  } else if (canConnect) {
    connectLbl.textContent = "Conectar Controle & EQ";
  } else {
    connectLbl.textContent = "Ver EQ salvo";
  }

  document.getElementById("heroDisconnectBtn").classList.toggle("hidden", !sp.is_gatt_session_open);

  // Controles diretos de enlace na caixa selecionada
  const linkStrip = document.getElementById("heroLinkStrip");
  const protoDesc = document.getElementById("heroProtoDesc");
  const linkBtns = document.getElementById("heroLinkButtons");

  if (detailMatch) {
    linkStrip.classList.remove("hidden");
    if (detailMatch.partyboost_firmware_locked) {
      protoDesc.textContent =
        "Firmware PartyBoost da JBL travou o BLE durante áudio (não é falha do Auralis). Veja o EQ salvo abaixo; para sair com áudio tocando, use o botão físico.";
    } else if (detailMatch.auracast_active && detailMatch.gatt_session_open) {
      protoDesc.textContent = "Auracast ativo com túnel BLE aberto — controle 100% ao vivo pelo PC.";
    } else {
      protoDesc.textContent = `Protocolos: ${protoLabel(sp)}`;
    }

    const btns = [];
    if (detailMatch.supports_partyboost) {
      if (inGroup && !detailMatch.auracast_active) {
        btns.push(`<button class="btn-danger btn-xs" id="btnHeroPbOff">Desligar PartyBoost</button>`);
        btns.push(`<button class="btn-secondary btn-xs" id="btnHeroPbResync">Reiniciar PartyBoost</button>`);
      } else {
        btns.push(`<button class="btn-secondary btn-xs" id="btnHeroPbOn">${SVG.partyboost}<span>PartyBoost</span></button>`);
      }
    }
    if (detailMatch.supports_auracast) {
      if (detailMatch.auracast_active) {
        btns.push(`<button class="btn-danger btn-xs" id="btnHeroAcOff">Desligar Auracast</button>`);
      } else {
        btns.push(`<button class="btn-secondary btn-xs" id="btnHeroAcOn">${SVG.auracast}<span>Auracast</span></button>`);
      }
    }
    linkBtns.innerHTML = btns.join("");

    document.getElementById("btnHeroPbOn")?.addEventListener("click", () =>
      triggerLinkMode(sp.ble_mac, "partyboost", false, "PartyBoost ativado!")
    );
    document.getElementById("btnHeroPbOff")?.addEventListener("click", () =>
      triggerLinkMode(sp.ble_mac, "off", false, "PartyBoost desligado!")
    );
    document.getElementById("btnHeroPbResync")?.addEventListener("click", () =>
      triggerResyncLink(sp.ble_mac, "partyboost", sp.display_name)
    );
    document.getElementById("btnHeroAcOn")?.addEventListener("click", () =>
      triggerLinkMode(sp.ble_mac, "auracast", false, "Auracast ativado!")
    );
    document.getElementById("btnHeroAcOff")?.addEventListener("click", () =>
      triggerLinkMode(sp.ble_mac, "off", false, "Auracast desligado!")
    );
  } else {
    linkStrip.classList.add("hidden");
  }
}

function renderMultiGroup() {
  const isPB = state.partyProto === "partyboost";
  const protoTitle = isPB ? "PartyBoost" : "Auracast";

  document.getElementById("protoPartyBoostBtn").classList.toggle("active", isPB);
  document.getElementById("protoAuracastBtn").classList.toggle("active", !isPB);
  document.getElementById("multiGroupCard").dataset.proto = state.partyProto;
  const compatible = state.speakers.filter((s) =>
    s.online && (isPB ? s.supports_partyboost : s.supports_auracast)
  );
  const compatLabel = compatible.length === 1
    ? "1 caixa compatível"
    : `${compatible.length} caixas compatíveis`;
  document.getElementById("groupSubtitle").textContent = isPB
    ? `PartyBoost • ${compatLabel}`
    : `Auracast • ${compatLabel} (controle ao vivo)`;
  const inGroup = compatible.filter((s) => {
    if (s.role === "Master" || s.role === "Slave") {
      return isPB ? !s.auracast_active : s.auracast_active || !s.supports_partyboost;
    }
    return !isPB && s.auracast_active;
  });

  const mainSpeaker =
    inGroup.find((s) => s.role === "Master" && s.is_a2dp_connected) ||
    inGroup.find((s) => s.role === "Master") ||
    compatible.find((s) => s.is_gatt_session_open) ||
    compatible.find((s) => s.is_a2dp_connected) ||
    compatible[0] ||
    null;

  const nodesEl = document.getElementById("groupNodes");
  const actionsEl = document.getElementById("groupActions");
  const nearbyEl = document.getElementById("groupNearbyList");

  if (!mainSpeaker) {
    nodesEl.innerHTML = `<div class="empty-compact">Nenhuma caixa compatível com <strong>${protoTitle}</strong> online agora.</div>`;
    actionsEl.innerHTML = "";
    nearbyEl.innerHTML = "";
    return;
  }

  const mastersInPb = isPB ? inGroup.filter((s) => s.role === "Master") : [];
  const hasMasterConflict = isPB && mastersInPb.length >= 2;
  const mainInGroup = inGroup.some((g) => g.ble_mac === mainSpeaker.ble_mac);
  const canControlMain = mainSpeaker.is_ble_connectable || mainSpeaker.is_gatt_session_open;
  const anyControllableInGroup = inGroup.some((s) => s.is_gatt_session_open || s.is_ble_connectable);
  const pbAllLockedByFirmware = isPB && inGroup.length > 0 && !anyControllableInGroup;
  const auracastLiveMulti = !isPB && inGroup.length >= 2 && anyControllableInGroup;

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

  // Nós visuais compactos das caixas compatíveis
  nodesEl.innerHTML = compatible.map((sp) => {
    const active = inGroup.some((g) => g.ble_mac === sp.ble_mac);
    const bat = getBatteryInfo(sp);
    const roleTxt = active
      ? `${protoTitle} ${roleLabel(sp.role)}`
      : sp.is_a2dp_connected
        ? "Principal (A2DP)"
        : "Pronta";
    return `
      <div class="group-node ${active ? "in-group" : ""}" data-open-node="${sp.ble_mac}" title="Clique para abrir controle & EQ de ${escapeHtml(sp.display_name)}">
        <img src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
        <div class="group-node-info">
          <div class="group-node-name">${escapeHtml(shortSpeakerName(sp))}</div>
          <div class="group-node-sub">${roleTxt} • ${bat.label}</div>
        </div>
      </div>
    `;
  }).join("");

  nodesEl.querySelectorAll("[data-open-node]").forEach((n) => {
    n.addEventListener("click", () => {
      state.selectedBleMac = n.dataset.openNode;
      renderSpeakerStrip();
      renderSelectedHero();
      openSpeakerControl(n.dataset.openNode);
    });
  });

  // Botões principais de grupo
  const btns = [];
  if (compatible.length >= 2 && !allCompatibleInGroup) {
    btns.push(`
      <button class="btn-primary btn-sm" id="partyStartAllBtn">
        ${isPB ? SVG.partyboost : SVG.auracast}
        <span>Conectar Grupo ${protoTitle} (${compatible.length})</span>
      </button>
    `);
  }
  if (!mainInGroup) {
    btns.push(`
      <button class="${compatible.length >= 2 ? "btn-secondary" : "btn-primary"} btn-sm" id="partyStartMainBtn">
        <span>Só ${escapeHtml(shortSpeakerName(mainSpeaker))}</span>
      </button>
    `);
  } else {
    if (inGroup.length >= 2 && anyControllableInGroup) {
      btns.push(`
        <button class="btn-danger btn-sm" id="partyStopAllBtn">
          <span>Desligar Grupo (${inGroup.length})</span>
        </button>
      `);
    } else if (canControlMain) {
      btns.push(`
        <button class="btn-danger btn-sm" id="partyStopMainBtn">
          <span>Desligar ${escapeHtml(shortSpeakerName(mainSpeaker))}</span>
        </button>
      `);
    }
    if (isPB && (resyncTarget.is_gatt_session_open || resyncTarget.is_ble_connectable)) {
      btns.push(`
        <button class="btn-secondary btn-sm" id="partyResyncBtn" title="OFF → 900ms → ON em ${escapeHtml(resyncTarget.display_name)}">
          <span>Reiniciar</span>
        </button>
      `);
    }
  }

  let hintHtml = "";
  if (hasMasterConflict) {
    hintHtml = `<div class="conflict-hint">⚠️ Ambas estão como Master sem sincronizar. Clique em <strong>Reiniciar</strong> acima.</div>`;
  } else if (pbAllLockedByFirmware) {
    hintHtml = `<div class="conflict-hint">ℹ️ <strong>Limite do firmware PartyBoost da JBL:</strong> com áudio tocando em grupo, as caixas fecham o BLE no Windows (não é erro do Auralis). Use o botão físico <strong>PartyBoost</strong> na caixa para encerrar.</div>`;
  } else if (auracastLiveMulti) {
    hintHtml = `<div class="conflict-hint info-good">✓ <strong>Auracast ao vivo:</strong> bateria, EQ e desligamento 100% controláveis pelo PC mesmo com áudio tocando.</div>`;
  }

  actionsEl.innerHTML = `${btns.join("")}${hintHtml}`;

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

  // Linhas individuais das caixas parceiras quando houver ações extras
  const nearby = compatible.filter((s) => s.ble_mac !== mainSpeaker.ble_mac);
  if (!nearby.length) {
    nearbyEl.innerHTML = "";
  } else {
    nearbyEl.innerHTML = nearby.map((sp) => {
      const linked = inGroup.some((g) => g.ble_mac === sp.ble_mac);
      const canCtrl = sp.is_ble_connectable || sp.is_gatt_session_open;
      const bat = getBatteryInfo(sp);
      return `
        <div class="nearby-row">
          <div class="nearby-row-left">
            <img src="${sp.image_path}" alt="${escapeHtml(sp.model_name)}" />
            <div class="nearby-row-meta">
              <div class="nearby-row-name" title="${escapeHtml(sp.display_name)}">${escapeHtml(sp.display_name)}</div>
              <div class="nearby-row-sub">${bat.label}${sp.rssi_dbm > -99 ? ` • ${sp.rssi_dbm} dBm` : ""}</div>
            </div>
          </div>
          <div class="nearby-row-actions">
            ${
              linked
                ? (canCtrl
                    ? `<button class="btn-ghost btn-xs" data-resync-near="${sp.ble_mac}" data-resync-name="${escapeHtml(sp.display_name)}">Reiniciar</button>
                       <button class="btn-ghost btn-xs" data-stop-near="${sp.ble_mac}">Desligar</button>`
                    : `<span class="badge ${isPB ? "gold" : "blue"}">${roleLabel(sp.role)}</span>`)
                : `<button class="btn-secondary btn-xs" data-add-near="${sp.ble_mac}">+ Conectar</button>`
            }
          </div>
        </div>
      `;
    }).join("");

    nearbyEl.querySelectorAll("[data-add-near]").forEach((b) => {
      b.addEventListener("click", () =>
        triggerLinkMode(b.dataset.addNear, state.partyProto, true, `${protoTitle} enviado!`)
      );
    });
    nearbyEl.querySelectorAll("[data-resync-near]").forEach((b) => {
      b.addEventListener("click", () =>
        triggerResyncLink(b.dataset.resyncNear, state.partyProto, b.dataset.resyncName)
      );
    });
    nearbyEl.querySelectorAll("[data-stop-near]").forEach((b) => {
      b.addEventListener("click", () =>
        triggerLinkMode(b.dataset.stopNear, "off", true, `${protoTitle} desligado na parceira`)
      );
    });
  }
}

function acquireBusy(feedbackMsg) {
  const now = Date.now();
  // Watchdog de 18s: mesmo se alguma chamada IPC demorar, os botoes nunca congelam definitivamente
  if (state.busy && now - state.busySince < 18000) {
    showToast("Aguarde a operação Bluetooth anterior finalizar...", false);
    return false;
  }
  state.busy = true;
  state.busySince = now;
  if (feedbackMsg) showToast(feedbackMsg);
  return true;
}

function releaseBusy() {
  state.busy = false;
  state.busySince = 0;
}

async function openSpeakerControl(bleMac) {
  if (!acquireBusy("Conectando à caixa via Bluetooth LE...")) return;
  try {
    const detail = await invoke("open_speaker_panel", { bleMac });
    state.detail = detail;
    state.selectedBleMac = detail.ble_mac;
    syncDetailDrafts(detail);
    renderSelectedHero();
    renderEqCard();
    if (detail.gatt_session_open) {
      showToast(`Conectado: ${detail.info.name || detail.model_name}`);
    } else if (detail.partyboost_firmware_locked) {
      showToast(`${detail.info.name || detail.model_name}: modo visualização (EQ salvo)`);
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao abrir caixa: ${e}`, true);
  } finally {
    releaseBusy();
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

function drawEqCurve(values, maxAbs) {
  const svg = document.getElementById("eqCurveSvg");
  const wrap = document.getElementById("eqCurveWrap");
  if (!values || !values.length) {
    wrap.classList.add("hidden");
    return;
  }
  wrap.classList.remove("hidden");

  const W = 380;
  const H = 92;
  const padX = 24;
  const padY = 14;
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
    const cp1y = Math.max(padY - 3, Math.min(H - padY + 3, p1.y + (p2.y - p0.y) / 6));
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = Math.max(padY - 3, Math.min(H - padY + 3, p2.y - (p3.y - p1.y) / 6));
    pathD += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }

  const areaD = `${pathD} L ${pts[pts.length - 1].x.toFixed(1)} ${H - 4} L ${pts[0].x.toFixed(1)} ${H - 4} Z`;

  svg.innerHTML = `
    <defs>
      <linearGradient id="eqGrad" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#DFC08E" stop-opacity="0.30" />
        <stop offset="100%" stop-color="#DFC08E" stop-opacity="0.01" />
      </linearGradient>
      <linearGradient id="eqStroke" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0%" stop-color="#DFC08E" />
        <stop offset="50%" stop-color="#FAF2E3" />
        <stop offset="100%" stop-color="#DFC08E" />
      </linearGradient>
    </defs>
    <line x1="8" y1="${padY}" x2="${W - 8}" y2="${padY}" stroke="rgba(255,255,255,0.05)" stroke-dasharray="3 4" />
    <line x1="8" y1="${midY}" x2="${W - 8}" y2="${midY}" stroke="rgba(255,255,255,0.13)" stroke-dasharray="4 4" />
    <line x1="8" y1="${H - padY}" x2="${W - 8}" y2="${H - padY}" stroke="rgba(255,255,255,0.05)" stroke-dasharray="3 4" />
    ${pts.map((p) => `<line x1="${p.x.toFixed(1)}" y1="${padY}" x2="${p.x.toFixed(1)}" y2="${H - padY}" stroke="rgba(255,255,255,0.035)" />`).join("")}
    <path d="${areaD}" fill="url(#eqGrad)" />
    <path d="${pathD}" fill="none" stroke="url(#eqStroke)" stroke-width="2.2" stroke-linecap="round" />
    ${pts.map((p) => `
      <circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="5.5" fill="rgba(250,242,227,0.18)" />
      <circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="3.1" fill="#FAF2E3" stroke="#08090B" stroke-width="1.3" />
    `).join("")}
  `;
}

function matchPresetActive(activeName, preset) {
  if (!activeName) return false;
  const a = String(activeName).toUpperCase();
  if (preset === "JBL SIGNATURE") return a === "SIGNATURE";
  return a === preset;
}

function renderEqCard() {
  const eqCard = document.getElementById("eqCard");
  const d = state.detail;
  const sel = getSelectedSpeakerCard();
  if (!d || !sel || d.ble_mac.toLowerCase() !== sel.ble_mac.toLowerCase()) {
    eqCard.classList.add("hidden");
    return;
  }

  eqCard.classList.remove("hidden");
  eqCard.classList.toggle("collapsed", state.eqCollapsed);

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
    ? (d.group_locked ? "Em grupo" : "Leitura")
    : "Aplicar";
  eqCard.classList.toggle("readonly-eq", isReadOnly);

  if (d.eq_engine === "Simple3Band") {
    subtitle.textContent = `3 bandas (-2 a +2 dB) • ${d.model_name}`;
    stateHint.textContent = isReadOnly
      ? (hasSavedEq ? "Último EQ lido (somente leitura)" : "Conecte fora de grupo para ler o EQ")
      : "Personalizado 3 bandas";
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
    subtitle.textContent = `5 bandas (-6 a +6 dB) • ${d.model_name}`;
    const profileTxt = state.eqActiveCategory ? `Perfil: ${state.eqActiveCategory}` : "5 bandas";
    stateHint.textContent = isReadOnly
      ? (hasSavedEq ? `${profileTxt} • somente leitura` : "Conecte fora de grupo para ler o EQ")
      : profileTxt;
    presetsRow.classList.remove("hidden");
    const presets = ["JBL SIGNATURE", "CHILL", "ENERGETIC", "VOCAL"];
    presetsRow.innerHTML = presets.map((p) => `
      <button class="preset-pill ${matchPresetActive(state.eqActiveCategory, p) ? "active" : ""}" data-preset="${p}" ${isReadOnly ? "disabled" : ""}>${p}</button>
    `).join("");
    presetsRow.querySelectorAll("[data-preset]").forEach((b) => {
      b.addEventListener("click", () => { if (!isReadOnly) applyPreset(d.ble_mac, b.dataset.preset); });
    });

    const labels = ["125", "250", "1k", "2k", "4k"];
    slidersBox.innerHTML = labels.map((lbl, idx) => {
      const val = state.eqDraft5[idx];
      return `
        <div class="eq-band-col">
          <span class="eq-val ${val === 0 ? "zero" : ""}" id="eq5Val${idx}">${fmtSigned(val)}</span>
          <div class="eq-vslider-wrap">
            <input class="eq-vslider" type="range" min="-6" max="6" step="1" value="${val}" data-eq5="${idx}" ${isReadOnly ? "disabled" : ""} />
          </div>
          <span class="eq-label">${lbl} Hz</span>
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
    subtitle.textContent = `7 bandas paramétricas (-6 a +6 dB) • ${d.model_name}`;
    const profileTxt = state.eqActiveCategory ? `Perfil: ${state.eqActiveCategory}` : "7 bandas";
    stateHint.textContent = isReadOnly
      ? (hasSavedEq ? `${profileTxt} • somente leitura` : "Conecte fora de grupo para ler o EQ")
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
          <span class="eq-label">${lbl}</span>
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
    slidersBox.innerHTML = `<p class="muted" style="padding:12px;text-align:center;">Sem suporte de EQ configurado.</p>`;
  }
}

function renderOtherPeripherals() {
  const sec = document.getElementById("otherPeripheralsSection");
  const listEl = document.getElementById("otherPeripheralsGrid");
  const hint = document.getElementById("peripheralsHint");
  const list = state.otherPeripherals || [];

  if (!list.length) {
    sec.classList.add("hidden");
    return;
  }

  sec.classList.remove("hidden");
  const lim = state.settings.battery_alert_threshold ?? 20;
  hint.textContent = state.settings.battery_alert_enabled
    ? `Alerta em ≤ ${lim}%`
    : "Alertas pausados";

  listEl.innerHTML = list.map((p) => {
    const cls = batteryColorClass(p.percent, false);
    const isLow = p.percent <= lim;
    return `
      <div class="peripheral-card ${isLow ? "low-batt" : ""}">
        <div class="peripheral-top">
          <div class="peripheral-icon">${SVG.headphones}</div>
          <div class="peripheral-meta">
            <div class="peripheral-name" title="${escapeHtml(p.name)}">${escapeHtml(p.name)}</div>
            <div class="peripheral-sub">${escapeHtml(p.transport)}${isLow ? " • Recomendo carregar" : ""}</div>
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

async function applyPreset(bleMac, preset) {
  if (!acquireBusy(`Aplicando preset ${preset}...`)) return;
  try {
    const detail = await invoke("set_preset_eq", { bleMac, preset });
    state.detail = detail;
    syncDetailDrafts(detail);
    renderSelectedHero();
    renderEqCard();
    showToast(`Preset ${preset} aplicado!`);
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao aplicar preset: ${e}`, true);
  } finally {
    releaseBusy();
  }
}

async function triggerLinkMode(bleMac, mode, isSecondary, okMessage) {
  if (!acquireBusy(`Enviando comando Bluetooth (${mode})...`)) return;
  try {
    await invoke("set_link_mode", { bleMac, mode, isSecondary });
    showToast(okMessage);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`${e}`, true);
    await fetchSnapshot();
  } finally {
    releaseBusy();
  }
}

async function triggerStartMultiGroup(protocol, bleMacs) {
  const label = protocol === "auracast" ? "Auracast" : "PartyBoost";
  if (!acquireBusy(`Conectando ${bleMacs.length} caixa(s) em ${label}...`)) return;
  try {
    const res = await invoke("start_multi_group", { protocol, bleMacs });
    showToast(res.message || `Grupo ${label} conectado!`);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`${e}`, true);
    await fetchSnapshot();
  } finally {
    releaseBusy();
  }
}

async function triggerStopMultiGroup(protocol, bleMacs) {
  const label = protocol === "auracast" ? "Auracast" : "PartyBoost";
  if (!acquireBusy(`Desligando ${label} nas caixas do grupo...`)) return;
  try {
    const res = await invoke("stop_multi_group", { protocol, bleMacs });
    showToast(res.message || `Grupo ${label} desligado!`);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`${e}`, true);
    await fetchSnapshot();
  } finally {
    releaseBusy();
  }
}

async function triggerResyncLink(bleMac, mode, speakerName) {
  const label = mode === "auracast" ? "Auracast" : "PartyBoost";
  if (!acquireBusy(`Reiniciando ${label} em ${speakerName}...`)) return;
  try {
    await invoke("resync_partyboost_speaker", { bleMac, mode });
    showToast(`${label} reiniciado em ${speakerName}!`);
    if (state.detail) {
      const updated = await invoke("open_speaker_panel", { bleMac: state.detail.ble_mac }).catch(() => null);
      if (updated) {
        state.detail = updated;
        syncDetailDrafts(updated);
      }
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao reiniciar ${label}: ${e}`, true);
    await fetchSnapshot();
  } finally {
    releaseBusy();
  }
}

function renderLogs() {
  const count = state.logs.length;
  const badge = document.getElementById("toggleLogCount");
  badge.textContent = count > 99 ? "99+" : String(count);
  badge.classList.toggle("hidden", count === 0);
  document.getElementById("logDrawerCount").textContent = String(count);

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

// ==================== EVENTOS DA INTERFACE ====================
document.getElementById("refreshAllBtn").addEventListener("click", async () => {
  await fetchSnapshot();
  showToast("Lista de caixas atualizada");
});

document.getElementById("restoreDismissedBtn").addEventListener("click", async () => {
  await invoke("restore_dismissed_speakers");
  showToast("Caixas ocultadas restauradas");
  await fetchSnapshot();
});

document.getElementById("protoPartyBoostBtn").addEventListener("click", () => {
  state.partyProto = "partyboost";
  renderMultiGroup();
});

document.getElementById("protoAuracastBtn").addEventListener("click", () => {
  state.partyProto = "auracast";
  renderMultiGroup();
});

document.getElementById("heroConnectBtn").addEventListener("click", async () => {
  const sp = getSelectedSpeakerCard();
  if (!sp) return;
  if (sp.is_gatt_session_open) {
    if (!acquireBusy("Sincronizando dados da caixa...")) return;
    try {
      const d = await invoke("refresh_active_speaker", { bleMac: sp.ble_mac });
      if (d) {
        state.detail = d;
        syncDetailDrafts(d);
        renderSelectedHero();
        renderEqCard();
        showToast(d.gatt_session_open ? "Status sincronizado direto da caixa" : "Dados atualizados (BLE travado em grupo)");
      }
      await fetchSnapshot();
    } catch (e) {
      showToast(`Erro ao sincronizar: ${e}`, true);
      await fetchSnapshot();
    } finally {
      releaseBusy();
    }
  } else {
    await openSpeakerControl(sp.ble_mac);
  }
});

document.getElementById("heroDisconnectBtn").addEventListener("click", async () => {
  const sp = getSelectedSpeakerCard();
  if (!sp) return;
  await invoke("disconnect_active_speaker", { bleMac: sp.ble_mac });
  if (state.detail && state.detail.ble_mac.toLowerCase() === sp.ble_mac.toLowerCase()) {
    state.detail = null;
  }
  showToast(`Sessão BLE de ${sp.display_name} encerrada`);
  await fetchSnapshot();
});

document.getElementById("toneToggle").addEventListener("change", async (ev) => {
  const sp = getSelectedSpeakerCard();
  if (!sp) return;
  const enabled = ev.target.checked;
  try {
    const d = await invoke("set_feedback_tone", { bleMac: sp.ble_mac, enabled });
    state.detail = d;
    renderSelectedHero();
    showToast(`Sons de aviso ${enabled ? "ligados" : "desligados"}`);
    await fetchSnapshot();
  } catch (e) {
    ev.target.checked = !enabled;
    showToast(`Erro ao alterar sons: ${e}`, true);
  }
});

document.getElementById("eqCollapseBtn").addEventListener("click", () => {
  state.eqCollapsed = !state.eqCollapsed;
  document.getElementById("eqCard").classList.toggle("collapsed", state.eqCollapsed);
});

document.getElementById("eqResetBtn").addEventListener("click", () => {
  if (!state.detail) return;
  state.eqDraftSimple = [0, 0, 0];
  state.eqDraft5 = [0, 0, 0, 0, 0];
  state.eqDraft7 = [0, 0, 0, 0, 0, 0, 0];
  renderEqCard();
});

document.getElementById("eqApplyBtn").addEventListener("click", async () => {
  if (!state.detail) return;
  if (!acquireBusy("Aplicando equalizador na caixa...")) return;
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
      renderEqCard();
      showToast("Equalizador aplicado na caixa!");
    }
    await fetchSnapshot();
  } catch (e) {
    showToast(`Erro ao aplicar EQ: ${e}`, true);
  } finally {
    releaseBusy();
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
    btn.title = `Auralis v${state.appVersion} — Verificar atualizações`;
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
    badge.textContent = `v${info.current_version} → v${info.latest_version}`;
    title.textContent = `Auralis v${info.latest_version} disponível`;
    const sizeStr = info.size_bytes ? ` • ${fmtMb(info.size_bytes)}` : "";
    sub.textContent = `${info.installer_name || "Auralis_Setup_Universal.exe"}${sizeStr}`;
    notes.textContent =
      (info.release_notes && info.release_notes.trim()) ||
      "Nova versão disponível no GitHub Releases.";
    recheckBtn.classList.add("hidden");
    laterBtn.textContent = state.updateReady ? "Depois" : "Mais tarde";
    if (state.updateReady) {
      dlBtn.classList.add("hidden");
      rsBtn.classList.remove("hidden");
      progWrap.classList.remove("hidden");
    } else {
      dlBtn.classList.remove("hidden");
      dlBtn.disabled = state.updateDownloading;
      dlBtn.textContent = state.updateDownloading ? "Baixando..." : "Baixar";
      rsBtn.classList.add("hidden");
      if (!state.updateDownloading) progWrap.classList.add("hidden");
    }
  } else {
    badge.textContent = `v${info.current_version} • Build #${info.current_build || state.appBuild}`;
    title.textContent = "Auralis está atualizado";
    sub.textContent = `${state.appTarget} • GitHub Releases • ArthurA32/auralis`;
    notes.textContent = `Você já está na versão mais recente (v${info.current_version}).`;
    dlBtn.classList.add("hidden");
    rsBtn.classList.add("hidden");
    progWrap.classList.add("hidden");
    recheckBtn.classList.remove("hidden");
    laterBtn.textContent = "Fechar";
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
  dlBtn.textContent = "Baixando...";
  progWrap.classList.remove("hidden");
  const dlName = state.updateInfo.installer_name || "Auralis_Setup_Universal.exe";
  document.getElementById("updateProgressStage").textContent = `Baixando ${dlName}...`;
  document.getElementById("updateProgressPct").textContent = "0%";
  document.getElementById("updateProgressFill").style.width = "0%";
  document.getElementById("updateProgressFill").className = "mini-bar-fill";
  document.getElementById("updateProgressBytes").textContent = "Conectando...";

  try {
    const sha = await invoke("download_update", {
      version: state.updateInfo.latest_version,
      downloadUrl: state.updateInfo.download_url,
      sha256Url: state.updateInfo.sha256_url || null,
    });
    state.updateReady = true;
    document.getElementById("updateProgressStage").textContent = `Pronto • SHA-256 (${sha.slice(0, 10)}...)`;
    document.getElementById("updateProgressPct").textContent = "100%";
    document.getElementById("updateProgressFill").style.width = "100%";
    document.getElementById("updateProgressFill").className = "mini-bar-fill good";
    dlBtn.classList.add("hidden");
    rsBtn.classList.remove("hidden");
    showToast("Instalador pronto! Clique em Instalar e Reiniciar.");
  } catch (e) {
    dlBtn.disabled = false;
    dlBtn.textContent = "Tentar novamente";
    showToast(`Erro no download: ${e}`, true);
  } finally {
    state.updateDownloading = false;
  }
});

document.getElementById("updateRestartBtn").addEventListener("click", async () => {
  const rsBtn = document.getElementById("updateRestartBtn");
  rsBtn.disabled = true;
  rsBtn.textContent = "Instalando...";
  try {
    await invoke("apply_update_and_restart");
  } catch (e) {
    rsBtn.disabled = false;
    rsBtn.textContent = "Instalar e Reiniciar";
    showToast(`Erro ao disparar instalador: ${e}`, true);
  }
});

listen("update-available", (ev) => {
  if (ev.payload && ev.payload.update_available) {
    state.updateInfo = ev.payload;
    updateTopbarBadge();
    showToast(`Nova versão v${ev.payload.latest_version} disponível`);
  }
});

listen("update-progress", (ev) => {
  const p = ev.payload;
  if (!p) return;
  const pct = p.percent ?? 0;
  document.getElementById("updateProgressPct").textContent = `${pct}%`;
  document.getElementById("updateProgressFill").style.width = `${pct}%`;
  const totalTxt = p.total_bytes ? ` / ${fmtMb(p.total_bytes)}` : "";
  document.getElementById("updateProgressBytes").textContent = `${fmtMb(p.downloaded_bytes)}${totalTxt}`;
});

invoke("get_app_version")
  .then((info) => {
    if (info && info.version) {
      state.appVersion = info.version;
      state.appBuild = info.build || state.appBuild;
      state.appTarget = info.target || state.appTarget;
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
    showToast("Popup exibido no canto inferior direito!");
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

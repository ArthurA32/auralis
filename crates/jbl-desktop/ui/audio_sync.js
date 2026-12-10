// Auralis — Aba Audio Sync (Motor nativo WASAPI Loopback + Delay 1ms + Volume AVRCP Dual)
// Totalmente isolado do app.js (Caixas & BLE) para zero regressao.

(() => {
  const invoke = window.__TAURI__?.core?.invoke;
  if (!invoke) return;

  const syncState = {
    activeTab: "speakers",
    data: null,
    pollTimer: null,
    pollingBusy: false,
    masterDragging: false,
    loadedOnce: false,
  };

  function el(id) {
    return document.getElementById(id);
  }

  function peakToPct(linearPeak) {
    if (!linearPeak || linearPeak <= 0.0005) return 0;
    const db = 20 * Math.log10(Math.min(linearPeak, 1.0));
    return Math.max(0, Math.min(100, ((db + 54) / 54) * 100));
  }

  function updateVuBar(barId, linearPeak, baseClass) {
    const node = el(barId);
    if (!node) return;
    const pct = peakToPct(linearPeak);
    node.style.width = `${pct.toFixed(1)}%`;
    node.classList.toggle("hot", pct > 84);
    if (pct <= 84 && baseClass) {
      node.classList.add(baseClass);
    }
  }

  function setSyncError(msg) {
    const box = el("syncErrorBanner");
    const txt = el("syncErrorText");
    if (!box || !txt) return;
    if (msg) {
      txt.textContent = msg;
      box.classList.remove("hidden");
    } else {
      txt.textContent = "";
      box.classList.add("hidden");
    }
  }

  function updateNavIndicator(isRunning) {
    const dot = el("navSyncDot");
    if (!dot) return;
    dot.classList.toggle("hidden", !isRunning);
    dot.classList.toggle("live", isRunning);
  }

  function populateSelect(selectEl, items, selectedId, includeNone = false) {
    if (!selectEl) return;
    const prev = selectedId || "";
    const opts = [];
    for (const d of items || []) {
      const opt = document.createElement("option");
      opt.value = d.id;
      opt.textContent = d.display_label || d.friendly_name;
      if (d.id === prev) opt.selected = true;
      opts.push(opt);
    }
    if (includeNone) {
      const noneOpt = document.createElement("option");
      noneOpt.value = "__NONE__";
      noneOpt.textContent = "(Nenhuma - Canal Desativado)";
      if (prev === "__NONE__" || !prev) noneOpt.selected = true;
      opts.push(noneOpt);
    }
    selectEl.innerHTML = "";
    for (const o of opts) selectEl.appendChild(o);
  }

  function updateDelayUi(offsetMs, wideRange) {
    const maxRange = wideRange ? 1000 : 500;
    const slider = el("syncOffsetSlider");
    const manual = el("syncManualOffset");
    const disp = el("syncDelayDisplay");
    const badgeA = el("syncDelayBadgeA");
    const badgeB = el("syncDelayBadgeB");
    const wideChk = el("syncWideRangeCheck");

    if (wideChk) wideChk.checked = Boolean(wideRange);
    if (slider) {
      slider.min = String(-maxRange);
      slider.max = String(maxRange);
      slider.value = String(Math.round(offsetMs));
    }
    if (manual && document.activeElement !== manual) {
      manual.min = String(-maxRange);
      manual.max = String(maxRange);
      manual.value = String(Math.round(offsetMs));
    }

    const delayA = offsetMs > 0 ? Math.round(offsetMs) : 0;
    const delayB = offsetMs < 0 ? Math.round(-offsetMs) : 0;

    if (badgeA) badgeA.textContent = `Delay: +${delayA} ms`;
    if (badgeB) badgeB.textContent = `Delay: +${delayB} ms`;

    if (disp) {
      disp.classList.remove("ch-a", "ch-b");
      if (Math.abs(offsetMs) < 0.5) {
        disp.textContent = "SINCRONIZADO · 0 ms";
      } else if (offsetMs > 0) {
        disp.textContent = `CAIXA A ATRASADA +${delayA} ms`;
        disp.classList.add("ch-a");
      } else {
        disp.textContent = `CAIXA B ATRASADA +${delayB} ms`;
        disp.classList.add("ch-b");
      }
    }
  }

  function renderTelemetryParts(tel, hwA, hwB, masterScalar) {
    const isRunning = Boolean(tel?.is_running);
    updateNavIndicator(isRunning);

    const badge = el("syncRunBadge");
    if (badge) {
      badge.textContent = isRunning ? "Ativo" : "Parado";
      badge.className = isRunning ? "badge sage" : "badge gold";
    }

    const toggleBtn = el("syncToggleBtn");
    if (toggleBtn) {
      toggleBtn.textContent = isRunning ? "■ Parar Roteamento" : "▶ Iniciar Roteamento";
      toggleBtn.classList.toggle("running", isRunning);
    }

    const inStatus = el("syncInputStatus");
    if (inStatus && tel) {
      inStatus.textContent = tel.input_status || "Parado";
      inStatus.classList.toggle("live", isRunning && !tel.input_has_error);
      inStatus.classList.toggle("err", Boolean(tel.input_has_error));
    }

    if (tel) {
      updateVuBar("syncVuInL", tel.input_peak_l, "sage");
      updateVuBar("syncVuInR", tel.input_peak_r, "sage");
      updateVuBar("syncVuAL", tel.output_a?.peak_l, "gold");
      updateVuBar("syncVuAR", tel.output_a?.peak_r, "gold");
      updateVuBar("syncVuBL", tel.output_b?.peak_l, "steel");
      updateVuBar("syncVuBR", tel.output_b?.peak_r, "steel");
      renderChannelTelemetry("syncTeleA", tel.output_a);
      renderChannelTelemetry("syncTeleB", tel.output_b);
    }

    // Sliders de volume AVRCP (nao atropelar enquanto usuario arrasta)
    const masterSlider = el("syncMasterVolSlider");
    const masterVal = el("syncMasterVolVal");
    const anyHw = Boolean(hwA?.supported || hwB?.supported);
    if (masterSlider) {
      masterSlider.disabled = !anyHw;
      if (!syncState.masterDragging) {
        const pct = Math.round((masterScalar || 0) * 100);
        masterSlider.value = String(pct);
        if (masterVal) masterVal.textContent = `${pct}%`;
      }
    }

    const sA = el("syncHwVolASlider");
    const vA = el("syncHwVolAVal");
    if (sA && hwA) {
      sA.disabled = !hwA.supported;
      if (document.activeElement !== sA && !syncState.masterDragging) {
        const pct = Math.round((hwA.scalar || 0) * 100);
        sA.value = String(pct);
        if (vA) vA.textContent = hwA.supported ? `${pct}%` : "--";
      }
      el("syncMuteABtn")?.classList.toggle("active-red", Boolean(hwA.muted));
    }

    const sB = el("syncHwVolBSlider");
    const vB = el("syncHwVolBVal");
    if (sB && hwB) {
      sB.disabled = !hwB.supported;
      if (document.activeElement !== sB && !syncState.masterDragging) {
        const pct = Math.round((hwB.scalar || 0) * 100);
        sB.value = String(pct);
        if (vB) vB.textContent = hwB.supported ? `${pct}%` : "--";
      }
      el("syncMuteBBtn")?.classList.toggle("active-red", Boolean(hwB.muted));
    }

    // Travar seletores de entrada/saida enquanto rodando
    const inSel = el("syncInputSelect");
    const outASel = el("syncOutASelect");
    const outBSel = el("syncOutBSelect");
    if (inSel) inSel.disabled = isRunning;
    if (outASel) outASel.disabled = isRunning;
    if (outBSel) outBSel.disabled = isRunning;
  }

  function renderChannelTelemetry(elemId, st) {
    const node = el(elemId);
    if (!node || !st) return;
    node.classList.remove("live", "err");
    if (st.has_error) {
      node.textContent = `${st.status_text} — Verifique se a caixa está conectada como Áudio/Música no Bluetooth.`;
      node.classList.add("err");
    } else if (st.is_running) {
      const driftSign = st.drift_ppm >= 0 ? "+" : "";
      node.textContent = `${st.status_text} · Delay real: ${st.actual_delay_ms.toFixed(1)} ms · Drift: ${driftSign}${Math.round(st.drift_ppm)} ppm · Glitches: ${st.glitch_count}`;
      node.classList.add("live");
    } else {
      node.textContent = st.status_text || "Parado";
    }
  }

  function renderFullSyncState(d) {
    if (!d) return;
    syncState.data = d;

    // 1. Ponte Virtual
    const activeBridge = (d.bridges || []).find((b) => b.is_active);
    const selBridge = (d.bridges || []).find((b) => b.id === d.selected_bridge_id) || d.bridges?.[0] || null;
    const bTitle = el("syncBridgeTitle");
    const bSub = el("syncBridgeSub");
    const bBtn = el("syncEnableBridgeBtn");
    const bSel = el("syncBridgeSelect");

    populateSelect(bSel, d.bridges || [], selBridge?.id || "");
    if (bSel) bSel.classList.toggle("hidden", !(d.bridges && d.bridges.length));

    if (activeBridge) {
      if (bTitle) {
        bTitle.textContent = `OK · Ponte Ativa: ${activeBridge.short_label}`;
        bTitle.className = "sync-bridge-title";
      }
      if (bSub) bSub.textContent = "Selecione esta ponte como saída no FxSound e como Entrada abaixo.";
    } else if (selBridge) {
      if (bTitle) {
        bTitle.textContent = "Ponte Virtual Detectada (Desativada)";
        bTitle.className = "sync-bridge-title warn";
      }
      if (bSub) bSub.textContent = `Clique em "Ativar (1 Clique)" para liberar "${selBridge.friendly_name}".`;
    } else {
      if (bTitle) {
        bTitle.textContent = "Nenhuma Ponte Virtual encontrada";
        bTitle.className = "sync-bridge-title err";
      }
      if (bSub) bSub.textContent = "Opcional para FxSound: instale VB-Cable ou Steam Streaming Speakers.";
    }

    if (bBtn) {
      if (!selBridge) {
        bBtn.classList.add("hidden");
      } else {
        bBtn.classList.remove("hidden");
        bBtn.disabled = Boolean(selBridge.is_active);
        bBtn.textContent = selBridge.is_active ? "Ponte Ativa" : "Ativar (1 Clique)";
      }
    }

    // 2. Entrada & Saidas
    populateSelect(el("syncInputSelect"), d.inputs || [], d.selected_input_id, false);
    populateSelect(el("syncOutASelect"), d.outputs || [], d.selected_out_a_id, true);
    populateSelect(el("syncOutBSelect"), d.outputs || [], d.selected_out_b_id, true);

    const warnEl = el("syncInputWarning");
    if (warnEl) {
      if (d.warning_hint) {
        warnEl.textContent = d.warning_hint;
        warnEl.classList.remove("hidden");
      } else {
        warnEl.classList.add("hidden");
      }
    }

    // 3. Delay & Metronomo
    updateDelayUi(d.relative_offset_ms || 0, Boolean(d.wide_range));

    const pulseBtn = el("syncPulseBtn");
    if (pulseBtn) {
      pulseBtn.classList.toggle("active", Boolean(d.sync_pulse));
      pulseBtn.textContent = d.sync_pulse
        ? "● Pulso ATIVO (Clique para parar)"
        : "○ Pulso de Sincronia (Metrônomo)";
    }
    const muteMusicChk = el("syncMuteMusicPulseCheck");
    if (muteMusicChk) muteMusicChk.checked = Boolean(d.mute_music_pulse);

    // 4. Trim / Solo / Fase
    const trimA = el("syncTrimASlider");
    const trimAVal = el("syncTrimAVal");
    if (trimA) trimA.value = String(d.trim_db_a ?? 0);
    if (trimAVal) trimAVal.textContent = `${(d.trim_db_a ?? 0) > 0 ? "+" : ""}${(d.trim_db_a ?? 0).toFixed(1)} dB`;

    const trimB = el("syncTrimBSlider");
    const trimBVal = el("syncTrimBVal");
    if (trimB) trimB.value = String(d.trim_db_b ?? 0);
    if (trimBVal) trimBVal.textContent = `${(d.trim_db_b ?? 0) > 0 ? "+" : ""}${(d.trim_db_b ?? 0).toFixed(1)} dB`;

    el("syncSoloABtn")?.classList.toggle("active-gold", Boolean(d.solo_a));
    el("syncSoloBBtn")?.classList.toggle("active-steel", Boolean(d.solo_b));
    el("syncPhaseABtn")?.classList.toggle("active-amber", Boolean(d.phase_a));
    el("syncPhaseBBtn")?.classList.toggle("active-amber", Boolean(d.phase_b));

    // 5. Presets
    const presetSel = el("syncPresetSelect");
    if (presetSel) {
      const prevIdx = presetSel.value;
      presetSel.innerHTML = "";
      if (!d.presets || d.presets.length === 0) {
        const opt = document.createElement("option");
        opt.value = "";
        opt.textContent = "(Nenhum preset salvo)";
        presetSel.appendChild(opt);
      } else {
        for (const p of d.presets) {
          const opt = document.createElement("option");
          opt.value = String(p.index);
          opt.textContent = p.display_label;
          if (String(p.index) === prevIdx) opt.selected = true;
          presetSel.appendChild(opt);
        }
      }
    }

    const footer = el("syncFooterStatus");
    if (footer && d.status_message) {
      footer.textContent = d.status_message;
    }

    // 6. Telemetria + VU + Volumes
    renderTelemetryParts(d.telemetry, d.hw_vol_a, d.hw_vol_b, d.master_scalar);
  }

  async function loadFullState() {
    try {
      const d = await invoke("audio_sync_get_state");
      syncState.loadedOnce = true;
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  }

  function scheduleNextPoll() {
    if (syncState.pollTimer) {
      clearTimeout(syncState.pollTimer);
      syncState.pollTimer = null;
    }
    if (syncState.activeTab !== "audiosync") return;
    const running = Boolean(syncState.data?.telemetry?.is_running);
    const delayMs = running ? 50 : 650;
    syncState.pollTimer = setTimeout(async () => {
      if (syncState.activeTab !== "audiosync" || syncState.pollingBusy) {
        scheduleNextPoll();
        return;
      }
      syncState.pollingBusy = true;
      try {
        const t = await invoke("audio_sync_get_telemetry");
        if (t.devices_changed) {
          await loadFullState();
        } else {
          if (syncState.data) {
            syncState.data.telemetry = t.telemetry;
            syncState.data.hw_vol_a = t.hw_vol_a;
            syncState.data.hw_vol_b = t.hw_vol_b;
            syncState.data.master_scalar = t.master_scalar;
          }
          renderTelemetryParts(t.telemetry, t.hw_vol_a, t.hw_vol_b, t.master_scalar);
        }
      } catch (_) {}
      syncState.pollingBusy = false;
      scheduleNextPoll();
    }, delayMs);
  }

  function switchMode(mode) {
    syncState.activeTab = mode;
    const isSync = mode === "audiosync";
    el("tabSpeakersBtn")?.classList.toggle("active", !isSync);
    el("tabSpeakersBtn")?.setAttribute("aria-selected", String(!isSync));
    el("tabAudioSyncBtn")?.classList.toggle("active", isSync);
    el("tabAudioSyncBtn")?.setAttribute("aria-selected", String(isSync));

    el("viewSpeakers")?.classList.toggle("hidden", isSync);
    el("viewAudioSync")?.classList.toggle("hidden", !isSync);

    if (isSync) {
      loadFullState().then(scheduleNextPoll);
    } else if (syncState.pollTimer) {
      clearTimeout(syncState.pollTimer);
      syncState.pollTimer = null;
    }
  }

  // ==================== EVENT LISTENERS ====================
  el("tabSpeakersBtn")?.addEventListener("click", () => switchMode("speakers"));
  el("tabAudioSyncBtn")?.addEventListener("click", () => switchMode("audiosync"));

  el("syncCloseErrBtn")?.addEventListener("click", () => setSyncError(null));

  el("syncRefreshBtn")?.addEventListener("click", async () => {
    try {
      setSyncError(null);
      const d = await invoke("audio_sync_refresh_devices");
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncToggleBtn")?.addEventListener("click", async () => {
    try {
      setSyncError(null);
      const d = await invoke("audio_sync_toggle_routing");
      renderFullSyncState(d);
      scheduleNextPoll();
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncBridgeSelect")?.addEventListener("change", async (ev) => {
    try {
      const d = await invoke("audio_sync_select_devices", {
        bridgeId: ev.target.value,
      });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncEnableBridgeBtn")?.addEventListener("click", async () => {
    const id = el("syncBridgeSelect")?.value;
    if (!id) return;
    try {
      setSyncError(null);
      const d = await invoke("audio_sync_enable_bridge", { bridgeId: id });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncOpenFxSoundBtn")?.addEventListener("click", async () => {
    try {
      const msg = await invoke("audio_sync_open_fxsound");
      if (el("syncFooterStatus")) el("syncFooterStatus").textContent = msg;
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncInputSelect")?.addEventListener("change", async (ev) => {
    try {
      const d = await invoke("audio_sync_select_devices", { inputId: ev.target.value });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncOutASelect")?.addEventListener("change", async (ev) => {
    try {
      const d = await invoke("audio_sync_select_devices", { outAId: ev.target.value });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncOutBSelect")?.addEventListener("change", async (ev) => {
    try {
      const d = await invoke("audio_sync_select_devices", { outBId: ev.target.value });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  async function applyOffset(ms, wideOpt = null, persist = true) {
    try {
      const d = await invoke("audio_sync_set_offset", {
        offsetMs: ms,
        wideRange: wideOpt,
        persist,
      });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  }

  el("syncOffsetSlider")?.addEventListener("input", (ev) => {
    const val = Number(ev.target.value);
    updateDelayUi(val, Boolean(el("syncWideRangeCheck")?.checked));
    applyOffset(val, null, false);
  });

  el("syncOffsetSlider")?.addEventListener("change", (ev) => {
    const val = Number(ev.target.value);
    applyOffset(val, null, true);
  });

  el("refreshAllBtn")?.addEventListener("click", () => {
    if (syncState.activeTab === "audiosync") {
      invoke("audio_sync_refresh_devices").then(renderFullSyncState).catch(() => {});
    }
  });

  el("syncWideRangeCheck")?.addEventListener("change", (ev) => {
    const cur = Number(syncState.data?.relative_offset_ms || 0);
    applyOffset(cur, Boolean(ev.target.checked));
  });

  el("syncNudgeGrid")?.querySelectorAll("[data-delta]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const delta = Number(btn.dataset.delta);
      const cur = Number(syncState.data?.relative_offset_ms || 0);
      applyOffset(delta === 0 ? 0 : cur + delta, null);
    });
  });

  function applyManualOffset() {
    const raw = Number(el("syncManualOffset")?.value);
    if (!Number.isFinite(raw)) return;
    applyOffset(raw, Math.abs(raw) > 500 ? true : null);
  }

  el("syncManualApplyBtn")?.addEventListener("click", applyManualOffset);
  el("syncManualOffset")?.addEventListener("keydown", (ev) => {
    if (ev.key === "Enter") {
      ev.preventDefault();
      applyManualOffset();
    }
  });

  // Atalho de teclado igual ao JblAudioSync: Setas <- / -> (1 ms) e Shift + <- / -> (10 ms)
  window.addEventListener("keydown", (ev) => {
    if (syncState.activeTab !== "audiosync") return;
    const tag = document.activeElement?.tagName;
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (ev.key === "ArrowLeft" || ev.key === "ArrowRight") {
      ev.preventDefault();
      const step = ev.shiftKey ? 10 : 1;
      const cur = Number(syncState.data?.relative_offset_ms || 0);
      applyOffset(ev.key === "ArrowLeft" ? cur - step : cur + step, null);
    }
  });

  el("syncPulseBtn")?.addEventListener("click", async () => {
    const next = !Boolean(syncState.data?.sync_pulse);
    try {
      const d = await invoke("audio_sync_set_pulse", { enabled: next });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncMuteMusicPulseCheck")?.addEventListener("change", async (ev) => {
    try {
      const d = await invoke("audio_sync_set_pulse", { muteMusic: Boolean(ev.target.checked) });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  // Volume Mestre Proporcional (Gang Volume)
  const masterSlider = el("syncMasterVolSlider");
  masterSlider?.addEventListener("pointerdown", () => {
    syncState.masterDragging = true;
  });
  masterSlider?.addEventListener("input", async (ev) => {
    syncState.masterDragging = true;
    const pct = Number(ev.target.value);
    if (el("syncMasterVolVal")) el("syncMasterVolVal").textContent = `${pct}%`;
    try {
      const t = await invoke("audio_sync_set_master_volume", {
        scalar: pct / 100,
        dragging: true,
      });
      if (t.hw_vol_a?.supported && el("syncHwVolASlider")) {
        const pa = Math.round(t.hw_vol_a.scalar * 100);
        el("syncHwVolASlider").value = String(pa);
        if (el("syncHwVolAVal")) el("syncHwVolAVal").textContent = `${pa}%`;
      }
      if (t.hw_vol_b?.supported && el("syncHwVolBSlider")) {
        const pb = Math.round(t.hw_vol_b.scalar * 100);
        el("syncHwVolBSlider").value = String(pb);
        if (el("syncHwVolBVal")) el("syncHwVolBVal").textContent = `${pb}%`;
      }
    } catch (_) {}
  });
  masterSlider?.addEventListener("change", async (ev) => {
    const pct = Number(ev.target.value);
    syncState.masterDragging = false;
    try {
      await invoke("audio_sync_set_master_volume", {
        scalar: pct / 100,
        dragging: false,
      });
    } catch (_) {}
  });
  window.addEventListener("pointerup", () => {
    if (syncState.masterDragging) {
      syncState.masterDragging = false;
      const pct = Number(masterSlider?.value || 0);
      invoke("audio_sync_set_master_volume", { scalar: pct / 100, dragging: false }).catch(() => {});
    }
  });

  el("syncEqualizeVolBtn")?.addEventListener("click", async () => {
    try {
      const d = await invoke("audio_sync_equalize_volumes");
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  // Volume Hardware AVRCP individual A / B
  el("syncHwVolASlider")?.addEventListener("input", async (ev) => {
    const pct = Number(ev.target.value);
    if (el("syncHwVolAVal")) el("syncHwVolAVal").textContent = `${pct}%`;
    try {
      const t = await invoke("audio_sync_set_hw_volume", { channel: "a", scalar: pct / 100 });
      if (el("syncMasterVolSlider") && !syncState.masterDragging) {
        const mp = Math.round(t.master_scalar * 100);
        el("syncMasterVolSlider").value = String(mp);
        if (el("syncMasterVolVal")) el("syncMasterVolVal").textContent = `${mp}%`;
      }
    } catch (_) {}
  });

  el("syncHwVolBSlider")?.addEventListener("input", async (ev) => {
    const pct = Number(ev.target.value);
    if (el("syncHwVolBVal")) el("syncHwVolBVal").textContent = `${pct}%`;
    try {
      const t = await invoke("audio_sync_set_hw_volume", { channel: "b", scalar: pct / 100 });
      if (el("syncMasterVolSlider") && !syncState.masterDragging) {
        const mp = Math.round(t.master_scalar * 100);
        el("syncMasterVolSlider").value = String(mp);
        if (el("syncMasterVolVal")) el("syncMasterVolVal").textContent = `${mp}%`;
      }
    } catch (_) {}
  });

  // Trim Digital / Mudo / Solo / Fase 180°
  async function updateDsp(channel, patch) {
    try {
      const d = await invoke("audio_sync_set_channel_dsp", { channel, ...patch });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  }

  el("syncTrimASlider")?.addEventListener("input", (ev) => {
    const v = Number(ev.target.value);
    if (el("syncTrimAVal")) el("syncTrimAVal").textContent = `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`;
    updateDsp("a", { trimDb: v });
  });
  el("syncTrimBSlider")?.addEventListener("input", (ev) => {
    const v = Number(ev.target.value);
    if (el("syncTrimBVal")) el("syncTrimBVal").textContent = `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`;
    updateDsp("b", { trimDb: v });
  });
  el("syncTrimResetA")?.addEventListener("click", () => updateDsp("a", { trimDb: 0.0 }));
  el("syncTrimResetB")?.addEventListener("click", () => updateDsp("b", { trimDb: 0.0 }));

  el("syncMuteABtn")?.addEventListener("click", () =>
    updateDsp("a", { muted: !Boolean(syncState.data?.hw_vol_a?.muted) })
  );
  el("syncMuteBBtn")?.addEventListener("click", () =>
    updateDsp("b", { muted: !Boolean(syncState.data?.hw_vol_b?.muted) })
  );
  el("syncSoloABtn")?.addEventListener("click", () =>
    updateDsp("a", { solo: !Boolean(syncState.data?.solo_a) })
  );
  el("syncSoloBBtn")?.addEventListener("click", () =>
    updateDsp("b", { solo: !Boolean(syncState.data?.solo_b) })
  );
  el("syncPhaseABtn")?.addEventListener("click", () =>
    updateDsp("a", { phase: !Boolean(syncState.data?.phase_a) })
  );
  el("syncPhaseBBtn")?.addEventListener("click", () =>
    updateDsp("b", { phase: !Boolean(syncState.data?.phase_b) })
  );

  // Presets
  el("syncSavePresetBtn")?.addEventListener("click", async () => {
    try {
      const d = await invoke("audio_sync_save_preset", { customName: null });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncLoadPresetBtn")?.addEventListener("click", async () => {
    const val = el("syncPresetSelect")?.value;
    if (val === "" || val === undefined) return;
    try {
      const d = await invoke("audio_sync_load_preset", { index: Number(val) });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  el("syncDeletePresetBtn")?.addEventListener("click", async () => {
    const val = el("syncPresetSelect")?.value;
    if (val === "" || val === undefined) return;
    try {
      const d = await invoke("audio_sync_delete_preset", { index: Number(val) });
      renderFullSyncState(d);
    } catch (e) {
      setSyncError(String(e));
    }
  });

  // Ao abrir a janela, apenas verifica se o roteador ja estava rodando em background (bandeja!)
  invoke("audio_sync_get_telemetry")
    .then((t) => {
      if (t?.telemetry?.is_running) {
        updateNavIndicator(true);
      }
    })
    .catch(() => {});
})();

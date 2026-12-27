/* ========================================================
   ui-providers-nodes.js — Providers nodes graph view and standalone add-model modal
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== Providers Nodes Graph View (100% synced with PSTATE & Cards view) ===== */
const PROV_VIEW_MODE_KEY = 'decia_prov_view_mode';
const PROV_NODES_BASE_SCALE = 0.85; // 15% smaller default view at 100%
let PROV_NODES_VIEW = { tx: 0, ty: 0, zoom: 1, userPanned: false };
let PROV_NODES_BOUND = false;
let PROV_NODES_WIRE_DRAG = null;
let PROV_NODES_POP_STATE = null; // { poolType: 'llm'|'dec', provId: string, search: string }
let PROV_NODES_POP_DRAFTS = { llm: null, dec: null, audio: null }; // RAM-only drafts preserved on Esc / outside click
window.AUDIO_STATE = window.AUDIO_STATE || { transcription_model: '', speech_model: '', audio_models: [] };
window.SPEECH_SPEED = (typeof window.SPEECH_SPEED === 'number' && Number.isFinite(window.SPEECH_SPEED)) ? Math.min(3, Math.max(1, window.SPEECH_SPEED)) : 1;
let _speechSpeedSaveTimer = null;

function getSpeechSpeed(){
  const v = parseFloat(window.SPEECH_SPEED);
  return Number.isFinite(v) ? Math.min(3, Math.max(1, v)) : 1;
}

function _snapSpeechSpeed(raw){
  const v = Math.min(3, Math.max(1, Number(raw) || 1));
  const step = 0.25;
  const nearest = Math.round(v / step) * step;
  return (Math.abs(v - nearest) <= 0.05) ? Math.min(3, Math.max(1, nearest)) : Math.round(v * 100) / 100;
}

function _formatSpeechSpeed(v){
  const n = Math.round(Math.min(3, Math.max(1, Number(v) || 1)) * 100) / 100;
  return (Math.abs(n - Math.round(n)) < 0.001) ? (Math.round(n) + 'x') : (n.toFixed(2).replace(/0$/, '') + 'x');
}

function _syncSpeechSpeedUI(val){
  const pct = ((val - 1) / 2) * 100;
  document.querySelectorAll('.speech-speed-wrap').forEach(w => {
    const inp = w.querySelector('.speech-speed-range');
    if (inp && Math.abs(parseFloat(inp.value) - val) > 0.001) inp.value = String(val);
    const fill = w.querySelector('.speech-speed-fill');
    if (fill) fill.style.width = pct.toFixed(2) + '%';
    const badge = w.querySelector('.speech-speed-badge');
    if (badge) badge.textContent = _formatSpeechSpeed(val);
    w.querySelectorAll('.speech-speed-dot').forEach(dot => {
      const dv = parseFloat(dot.dataset.val);
      dot.classList.toggle('is-active', dv <= val + 0.005);
      dot.classList.toggle('is-exact', Math.abs(dv - val) < 0.01);
    });
  });
}

function _persistSpeechSpeed(val){
  if (_speechSpeedSaveTimer) clearTimeout(_speechSpeedSaveTimer);
  _speechSpeedSaveTimer = setTimeout(() => {
    _speechSpeedSaveTimer = null;
    fetch('/api/audio_models/set_speech_speed', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ speed: val }),
    }).catch(() => {});
  }, 160);
}

function onSpeechSpeedInput(el, commit){
  const val = _snapSpeechSpeed(el ? el.value : 1);
  window.SPEECH_SPEED = val;
  _syncSpeechSpeedUI(val);
  if (window._ACTIVE_TTS_AUDIO) {
    try {
      window._ACTIVE_TTS_AUDIO.preservesPitch = true;
      window._ACTIVE_TTS_AUDIO.playbackRate = val;
    } catch (_) {}
  }
  if (commit) _persistSpeechSpeed(val);
}

function jumpSpeechSpeed(val){
  const next = Math.min(3, Math.max(1, Math.round((Number(val) || 1) * 100) / 100));
  window.SPEECH_SPEED = next;
  _syncSpeechSpeedUI(next);
  if (window._ACTIVE_TTS_AUDIO) {
    try {
      window._ACTIVE_TTS_AUDIO.preservesPitch = true;
      window._ACTIVE_TTS_AUDIO.playbackRate = next;
    } catch (_) {}
  }
  _persistSpeechSpeed(next);
}

function _buildSpeechSpeedControlHtml(compact){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const val = getSpeechSpeed();
  const pct = ((val - 1) / 2) * 100;
  const ticks = [1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75, 3];
  const dotsHtml = ticks.map(t => {
    const left = ((t - 1) / 2) * 100;
    const cls = 'speech-speed-dot' + (t <= val + 0.005 ? ' is-active' : '') + (Math.abs(t - val) < 0.01 ? ' is-exact' : '');
    return '<button type="button" class="' + cls + '" data-val="' + t + '" style="left:' + left + '%" title="' + t + 'x" onclick="event.stopPropagation();jumpSpeechSpeed(' + t + ')"></button>';
  }).join('');
  return (
    '<div class="speech-speed-wrap' + (compact ? ' is-compact' : '') + '" onpointerdown="event.stopPropagation()" onmousedown="event.stopPropagation()" onclick="event.stopPropagation()">' +
      '<div class="speech-speed-head">' +
        '<span class="speech-speed-label">' + (isFa ? 'سرعت خواندن' : 'Reading Speed') + '</span>' +
        '<span class="speech-speed-badge">' + _formatSpeechSpeed(val) + '</span>' +
      '</div>' +
      '<div class="speech-speed-track-wrap">' +
        '<div class="speech-speed-track"><div class="speech-speed-fill" style="width:' + pct.toFixed(2) + '%"></div></div>' +
        '<div class="speech-speed-dots">' + dotsHtml + '</div>' +
        '<input type="range" class="speech-speed-range" min="1" max="3" step="0.01" value="' + val + '" oninput="onSpeechSpeedInput(this,false)" onchange="onSpeechSpeedInput(this,true)" aria-label="Reading speed" />' +
      '</div>' +
      '<div class="speech-speed-scale"><span>1x</span><span>2x</span><span>3x</span></div>' +
    '</div>'
  );
}
window.PROV_NODES_OPT_OPEN = false; // Left-column Optional Models section starts collapsed by default
let _pnAudioPollTimer = null;

function _pnIsAudioProviderEligible(id){
  if (!id) return false;
  return id === 'openrouter' || id === 'openai' || id === 'groq' || id === 'mistral' || id === 'custom-openai' || String(id).startsWith('custom-openai-');
}

function _pnParseAudioRole(field){
  const raw = String((window.AUDIO_STATE && window.AUDIO_STATE[field]) || '').trim();
  if (!raw || raw === 'disable' || raw === 'disabled') return null;
  const idx = raw.indexOf(':');
  if (idx <= 0) return null;
  const provId = raw.slice(0, idx).trim();
  const model = raw.slice(idx + 1).trim();
  return (provId && model) ? { provId, model, raw } : null;
}

function _pnParseTranscription(){ return _pnParseAudioRole('transcription_model'); }
function _pnParseSpeech(){ return _pnParseAudioRole('speech_model'); }

function _pnEnsureAudioPoll(){
  const list = (window.AUDIO_STATE && Array.isArray(window.AUDIO_STATE.audio_models)) ? window.AUDIO_STATE.audio_models : [];
  const hasPending = list.some(m => m && m.validating);
  if (!hasPending) {
    if (_pnAudioPollTimer) { clearInterval(_pnAudioPollTimer); _pnAudioPollTimer = null; }
    return;
  }
  if (_pnAudioPollTimer) return;
  _pnAudioPollTimer = setInterval(async () => {
    try {
      const prevMap = new Map(((window.AUDIO_STATE && window.AUDIO_STATE.audio_models) || []).map(x => [x.id, x]));
      const r = await fetch('/api/audio_models/status', { cache: 'no-store' });
      if (!r.ok) return;
      const d = await r.json();
      const nextList = Array.isArray(d.audio_models) ? d.audio_models : [];
      // Detect any model that was pending and got deleted by backend validation failure!
      prevMap.forEach((oldItem, id) => {
        if (oldItem && oldItem.validating && !nextList.some(n => n && n.id === id)) {
          const isFa = document.body.getAttribute('data-lang') === 'fa';
          if (typeof showNativeNotify === 'function') {
            showNativeNotify(isFa
              ? ('اعتبارسنجی مدل صوتی ناموفق بود: ' + oldItem.model)
              : ('Audio model validation failed: ' + oldItem.model));
          }
        }
      });
      window.AUDIO_STATE = {
        transcription_model: (d.transcription_model || '').trim(),
        speech_model: (d.speech_model || '').trim(),
        audio_models: nextList,
      };
      if (typeof d.speech_speed === 'number' && Number.isFinite(d.speech_speed)) {
        window.SPEECH_SPEED = Math.min(3, Math.max(1, d.speech_speed));
        _syncSpeechSpeedUI(window.SPEECH_SPEED);
      }
      if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
      if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
      if (typeof renderProviderNodes === 'function' && typeof getProvidersViewMode === 'function' && getProvidersViewMode() === 'nodes') {
        renderProviderNodes();
      }
      if (!nextList.some(m => m && m.validating)) {
        clearInterval(_pnAudioPollTimer);
        _pnAudioPollTimer = null;
      }
    } catch (_) {}
  }, 1100);
}

function toggleProvNodesOptional(){
  window.PROV_NODES_OPT_OPEN = !window.PROV_NODES_OPT_OPEN;
  renderProviderNodes();
}

function toggleProvNodesFullscreen(forceState){
  const wrap = document.getElementById('providerNodesWrap');
  const btn = document.getElementById('provNodesFsBtn');
  if (!wrap) return;
  const next = typeof forceState === 'boolean' ? forceState : !wrap.classList.contains('is-fullscreen');
  if (next && wrap.parentElement !== document.body) {
    // Reparent to document.body so no modal transform/backdrop-filter traps position:fixed!
    let ph = document.getElementById('provNodesPlaceholder');
    if (!ph) {
      ph = document.createElement('div');
      ph.id = 'provNodesPlaceholder';
      ph.style.display = 'none';
    }
    wrap.parentElement.insertBefore(ph, wrap);
    document.body.appendChild(wrap);
  } else if (!next) {
    const ph = document.getElementById('provNodesPlaceholder');
    if (ph && ph.parentElement) {
      ph.parentElement.insertBefore(wrap, ph);
      ph.remove();
    }
  }
  wrap.classList.toggle('is-fullscreen', next);
  if (btn) {
    const enter = btn.querySelector('.pn-fs-enter');
    const exit = btn.querySelector('.pn-fs-exit');
    if (enter) enter.style.display = next ? 'none' : '';
    if (exit) exit.style.display = next ? '' : 'none';
    btn.title = next ? 'Exit fullscreen (F11)' : 'Fullscreen (F11)';
  }
  _pnApplyTransform();
  requestAnimationFrame(drawProvNodeWires);
  setTimeout(drawProvNodeWires, 60);
}

function getProvidersViewMode(){
  try {
    return localStorage.getItem(PROV_VIEW_MODE_KEY) === 'nodes' ? 'nodes' : 'list';
  } catch (_) {
    return 'list';
  }
}

function setProvidersViewMode(mode){
  const m = mode === 'nodes' ? 'nodes' : 'list';
  try { localStorage.setItem(PROV_VIEW_MODE_KEY, m); } catch (_) {}
  applyProvidersViewMode();
}

function applyProvidersViewMode(){
  const mode = getProvidersViewMode();
  const isNodes = mode === 'nodes';
  const btnList = document.getElementById('provViewListBtn');
  const btnNodes = document.getElementById('provViewNodesBtn');
  if (btnList) btnList.classList.toggle('active', !isNodes);
  if (btnNodes) btnNodes.classList.toggle('active', isNodes);

  const titleGenRow = document.getElementById('provTitleGenRow');
  const divider = document.getElementById('provListDivider');
  const listEl = document.getElementById('providerList');
  const nodesWrap = document.getElementById('providerNodesWrap');
  const outerHint = document.getElementById('provNodesOuterHint');

  if (titleGenRow) titleGenRow.style.display = isNodes ? 'none' : '';
  if (divider) divider.style.display = isNodes ? 'none' : '';
  if (listEl) listEl.style.display = isNodes ? 'none' : '';
  if (nodesWrap) nodesWrap.style.display = isNodes ? '' : 'none';
  if (outerHint) outerHint.style.display = isNodes ? '' : 'none';

  if (isNodes) {
    initProvNodesViewport();
    renderProviderNodes();
    requestAnimationFrame(() => drawProvNodeWires());
    setTimeout(() => drawProvNodeWires(), 80);
  } else {
    closeProvNodesAddPopover(true);
    if (nodesWrap && nodesWrap.classList.contains('is-fullscreen')) {
      toggleProvNodesFullscreen(false);
    }
  }
}

function _pnEffectiveScale(){
  return PROV_NODES_BASE_SCALE * PROV_NODES_VIEW.zoom;
}

function _pnClampView(){
  PROV_NODES_VIEW.zoom = Math.max(0.55, Math.min(1.60, PROV_NODES_VIEW.zoom));
  const vp = document.getElementById('providerNodesViewport');
  const stage = document.getElementById('providerNodesStage');
  if (!vp || !stage) return;
  const vw = vp.clientWidth || 720;
  const vh = vp.clientHeight || 480;
  const eff = _pnEffectiveScale();
  const sw = Math.max(stage.scrollWidth || stage.offsetWidth || 760, 740) * eff;
  const sh = Math.max(stage.scrollHeight || stage.offsetHeight || 500, 460) * eff;
  // Content-aware padding so users can reach every model comfortably regardless of count or zoom.
  const padX = 140;
  const padY = 120;
  const minTx = Math.min(padX, vw - sw - padX);
  const maxTx = Math.max(-padX, Math.min(padX, (vw - sw) * 0.5 + padX));
  const minTy = Math.min(padY, vh - sh - padY);
  const maxTy = padY;
  PROV_NODES_VIEW.tx = Math.max(minTx, Math.min(maxTx, PROV_NODES_VIEW.tx));
  PROV_NODES_VIEW.ty = Math.max(minTy, Math.min(maxTy, PROV_NODES_VIEW.ty));
}

function _pnApplyTransform(){
  const stage = document.getElementById('providerNodesStage');
  const vp = document.getElementById('providerNodesViewport');
  const lbl = document.getElementById('provNodesZoomLbl');
  if (stage && vp && !PROV_NODES_VIEW.userPanned) {
    const eff = _pnEffectiveScale();
    const vw = vp.clientWidth || 720;
    const sw = Math.max(stage.scrollWidth || stage.offsetWidth || 860, 860) * eff;
    PROV_NODES_VIEW.tx = (vw - sw) * 0.5;
  }
  _pnClampView();
  const eff = _pnEffectiveScale();
  if (stage) {
    stage.style.transform = 'translate(' + PROV_NODES_VIEW.tx.toFixed(1) + 'px,' + PROV_NODES_VIEW.ty.toFixed(1) + 'px) scale(' + eff.toFixed(3) + ')';
  }
  if (lbl) lbl.textContent = Math.round(PROV_NODES_VIEW.zoom * 100) + '%';
}

function provNodesZoomBy(delta){
  PROV_NODES_VIEW.zoom += delta;
  _pnApplyTransform();
  requestAnimationFrame(drawProvNodeWires);
}

function provNodesResetView(){
  PROV_NODES_VIEW.tx = 0;
  PROV_NODES_VIEW.ty = 0;
  PROV_NODES_VIEW.zoom = 1;
  PROV_NODES_VIEW.userPanned = false;
  _pnApplyTransform();
  requestAnimationFrame(drawProvNodeWires);
}

function initProvNodesViewport(){
  if (PROV_NODES_BOUND) return;
  const vp = document.getElementById('providerNodesViewport');
  if (!vp) return;
  PROV_NODES_BOUND = true;

  let panning = false;
  let startX = 0, startY = 0, baseTx = 0, baseTy = 0;

  vp.addEventListener('pointerdown', ev => {
    if (ev.button !== 0) return;
    if (ev.target.closest('.pn-port, .pn-target, .pn-src-node, .pn-pool, .pn-optional-group, .pn-optional-head, .prov-nodes-hud, .pn-add-popover, button, input')) return;
    panning = true;
    startX = ev.clientX;
    startY = ev.clientY;
    baseTx = PROV_NODES_VIEW.tx;
    baseTy = PROV_NODES_VIEW.ty;
    vp.classList.add('is-panning');
    try { vp.setPointerCapture(ev.pointerId); } catch (_) {}
  });

  vp.addEventListener('pointermove', ev => {
    if (!panning) return;
    PROV_NODES_VIEW.userPanned = true;
    PROV_NODES_VIEW.tx = baseTx + (ev.clientX - startX);
    PROV_NODES_VIEW.ty = baseTy + (ev.clientY - startY);
    _pnApplyTransform();
  });

  const endPan = () => {
    if (!panning) return;
    panning = false;
    vp.classList.remove('is-panning');
  };
  vp.addEventListener('pointerup', endPan);
  vp.addEventListener('pointercancel', endPan);

  vp.addEventListener('wheel', ev => {
    if (ev.target.closest('.pn-add-popover, .pn-pop-backdrop')) return;
    ev.preventDefault();
    const step = ev.deltaY < 0 ? 0.08 : -0.08;
    const prevZ = PROV_NODES_VIEW.zoom;
    const nextZ = Math.max(0.55, Math.min(1.60, prevZ + step));
    if (nextZ === prevZ) return;
    const rect = vp.getBoundingClientRect();
    const px = ev.clientX - rect.left;
    const py = ev.clientY - rect.top;
    const ratio = nextZ / prevZ;
    PROV_NODES_VIEW.userPanned = true;
    PROV_NODES_VIEW.tx = px - (px - PROV_NODES_VIEW.tx) * ratio;
    PROV_NODES_VIEW.ty = py - (py - PROV_NODES_VIEW.ty) * ratio;
    PROV_NODES_VIEW.zoom = nextZ;
    _pnApplyTransform();
    requestAnimationFrame(drawProvNodeWires);
  }, { passive: false });

  window.addEventListener('resize', () => {
    const pane = document.getElementById('paneProviders');
    if (pane && pane.classList.contains('active') && getProvidersViewMode() === 'nodes') {
      requestAnimationFrame(drawProvNodeWires);
    }
  });
}

function _pnGetAutoNamingParsed(){
  const sel = document.getElementById('autoNamingModelSelect');
  const raw = sel ? (sel.value || '').trim() : '';
  if (!raw || raw === 'disable' || raw === 'disabled') return null;
  const idx = raw.indexOf(':');
  if (idx > 0) {
    return { provId: raw.slice(0, idx), model: raw.slice(idx + 1).trim(), raw };
  }
  const active = (PSTATE.providers || []).find(p => p && p.active_llm);
  return active ? { provId: active.id, model: raw, raw: active.id + ':' + raw } : null;
}

function _pnCollectPoolModels(){
  const provs = Array.isArray(PSTATE && PSTATE.providers) ? PSTATE.providers : [];
  const decItems = [];
  const llmItems = [];
  const seenDec = new Set();
  const seenLlm = new Set();

  provs.forEach(p => {
    if (!p || !p.id) return;
    const meta = getProviderMeta(p.id);
    const pName = getProviderDisplayName(p);

    if (!meta.noDecision) {
      const dm = String(p.decision_model || '').trim();
      if (dm) {
        const key = p.id + '::' + dm;
        if (!seenDec.has(key)) {
          seenDec.add(key);
          decItems.push({ provId: p.id, provName: pName, model: dm, key, isActive: !!p.active_decision });
        }
      }
    }

    const pushLlm = (rawM, origin) => {
      const m = String(rawM || '').trim();
      if (!m) return;
      const key = p.id + '::' + m;
      if (seenLlm.has(key)) return;
      seenLlm.add(key);
      llmItems.push({ provId: p.id, provName: pName, model: m, key, origin, isPrimary: origin === 'primary', isBackup: origin === 'backup' });
    };

    pushLlm(p.llm_model, 'primary');
    if (Array.isArray(p.backup_llm_models)) {
      p.backup_llm_models.forEach(m => pushLlm(m, 'backup'));
    }
    pushLlm(p.advisor_model, 'advisor');
  });

  const audioItems = [];
  const rawAudio = (window.AUDIO_STATE && Array.isArray(window.AUDIO_STATE.audio_models)) ? window.AUDIO_STATE.audio_models : [];
  rawAudio.forEach(e => {
    if (!e || !e.prov_id || !e.model) return;
    const pObj = provs.find(x => x && x.id === e.prov_id);
    audioItems.push({
      id: e.id || (e.prov_id + '::' + e.model),
      provId: e.prov_id,
      provName: pObj ? getProviderDisplayName(pObj) : e.prov_id,
      model: e.model,
      kind: e.validating ? 'pending' : ((e.kind && e.kind !== 'pending' && e.kind !== 'validating') ? e.kind : 'transcription'),
      validating: !!e.validating,
      key: e.prov_id + '::' + e.model,
    });
  });

  return { decItems, llmItems, audioItems };
}

function _pnGetActiveConnections(){
  const provs = Array.isArray(PSTATE && PSTATE.providers) ? PSTATE.providers : [];
  const conns = [];
  const add = (role, type, provId, model) => {
    const m = String(model || '').trim();
    if (!provId || !m) return;
    const p = provs.find(x => x && x.id === provId);
    conns.push({
      role,
      type,
      provId,
      provName: p ? getProviderDisplayName(p) : provId,
      model: m,
      key: provId + '::' + m,
    });
  };

  const activeLlm = provs.find(p => p && p.active_llm);
  if (activeLlm && activeLlm.llm_model) add('llm', 'llm', activeLlm.id, activeLlm.llm_model);

  const activeDec = provs.find(p => p && p.active_decision);
  if (activeDec && activeDec.decision_model) add('decision', 'dec', activeDec.id, activeDec.decision_model);

  const activeAdv = provs.find(p => p && p.active_advisor);
  if (activeAdv && activeAdv.advisor_model) add('advisor', 'llm', activeAdv.id, activeAdv.advisor_model);

  const titleParsed = _pnGetAutoNamingParsed();
  if (titleParsed && titleParsed.provId && titleParsed.model) {
    add('title', 'llm', titleParsed.provId, titleParsed.model);
  }

  const trParsed = _pnParseTranscription();
  if (trParsed && trParsed.provId && trParsed.model) {
    add('transcription', 'audio', trParsed.provId, trParsed.model);
  }

  const spParsed = _pnParseSpeech();
  if (spParsed && spParsed.provId && spParsed.model) {
    add('speech', 'speech', spParsed.provId, spParsed.model);
  }

  return conns;
}

function renderProviderNodes(){
  const targetsEl = document.getElementById('provNodesTargets');
  const poolsEl = document.getElementById('provNodesPools');
  if (!targetsEl || !poolsEl) return;

  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const { decItems, llmItems, audioItems } = _pnCollectPoolModels();
  const conns = _pnGetActiveConnections();
  const connectedSrcKeys = new Set(conns.map(c => c.type + '|' + c.key));

  const mainRoles = [
    {
      role: 'decision',
      accept: 'dec',
      title: isFa ? 'مدل Decision' : 'Decision Model',
      desc: isFa ? 'جهت تصمیم‌گیری سریع با سرعت بالا و هزینه پایین' : 'Fast, low-cost routing & quick decisions',
    },
    {
      role: 'llm',
      accept: 'llm',
      title: isFa ? 'مدل LLM' : 'LLM Model',
      desc: isFa ? 'مدل اصلی برای چت، کدنویسی و انجام تسک‌ها' : 'Main model for chat, coding & tasks',
    },
    {
      role: 'advisor',
      accept: 'llm',
      title: isFa ? 'مدل Advisor' : 'Advisor Model',
      desc: isFa ? 'مدل قوی‌تر برای بازبینی و مشاوره در مراحل پیچیده' : 'Stronger model for strategic review & advice',
    },
  ];
  const optionalRoles = [
    {
      role: 'title',
      accept: 'llm',
      title: isFa ? 'مدل تایتل جنریتور' : 'Title Generator Model',
      desc: isFa ? 'نام‌گذاری کوتاه و خودکار سشن‌های جدید' : 'Auto-generates short names for new chats',
    },
    {
      role: 'transcription',
      accept: 'audio',
      title: isFa ? 'مدل Transcription' : 'Transcription Model',
      desc: isFa ? 'تبدیل آنلاین گفتار به متن برای دستیار صوتی' : 'Online speech-to-text for Voice Assistant',
    },
    {
      role: 'speech',
      accept: 'speech',
      title: isFa ? 'مدل Speech' : 'Speech Model',
      desc: isFa ? 'خواندن صوتی متن پاسخ نهایی ایجنت' : 'Reads agent final responses aloud',
    },
  ];

  // Ensure default collapse state per pool: open if < 4 models, collapsed if >= 4 models.
  if (typeof window.PROV_NODES_COLLAPSED === 'undefined') {
    window.PROV_NODES_COLLAPSED = { dec: null, llm: null, audio: null };
  }
  const decCollapsed = window.PROV_NODES_COLLAPSED.dec === null ? decItems.length >= 4 : !!window.PROV_NODES_COLLAPSED.dec;
  const llmCollapsed = window.PROV_NODES_COLLAPSED.llm === null ? llmItems.length >= 4 : !!window.PROV_NODES_COLLAPSED.llm;
  const audioCollapsed = window.PROV_NODES_COLLAPSED.audio === null ? audioItems.length >= 4 : !!window.PROV_NODES_COLLAPSED.audio;

  // Sort LLM items: Primary models first (top), then Backup/Advisor below.
  llmItems.sort((a, b) => {
    const rank = it => it.origin === 'primary' ? 0 : (it.origin === 'backup' ? 1 : 2);
    return rank(a) - rank(b);
  });

  const renderTargetCard = r => {
    const myConns = conns.filter(c => c.role === r.role);
    const isConn = myConns.length > 0;
    const linksBlock =
      '<div class="pn-target-links">' +
      (isConn
        ? myConns.map(c =>
            '<span class="pn-link-chip ' + r.accept + '" title="' + escAttr(c.model + ' (' + c.provName + ')') + '">' +
              '<span class="pn-chip-txt">' + escapeHtml(c.model) + '</span>' +
              '<span class="pn-chip-prov">(' + escapeHtml(c.provName) + ')</span>' +
              '<button type="button" onclick="provNodesDisconnect(\'' + r.role + '\',\'' + escAttr(c.provId) + '\',\'' + escAttr(c.model) + '\')" title="' + escAttr(isFa ? 'قطع اتصال' : 'Unlink') + '">×</button>' +
            '</span>'
          ).join('')
        : '<span class="pn-link-empty">' + (isFa ? 'متصل نشده — پورت را بکشید' : 'Not connected — drag a wire') + '</span>') +
      '</div>';

    return (
      '<div class="pn-target accept-' + r.accept + '" data-role="' + r.role + '" data-accept-type="' + r.accept + '">' +
        '<div class="pn-target-head">' +
          '<span class="pn-target-title">' + escapeHtml(r.title) + '</span>' +
        '</div>' +
        '<div class="pn-target-desc">' + escapeHtml(r.desc) + '</div>' +
        linksBlock +
        (r.role === 'speech' ? _buildSpeechSpeedControlHtml(true) : '') +
        '<div class="pn-port in ' + r.accept + (isConn ? ' is-connected' : '') + '" data-port-dir="in" data-port-type="' + r.accept + '" data-role="' + r.role + '" title="' + escAttr(r.title) + '"></div>' +
      '</div>'
    );
  };

  const optChevSvg = '<svg class="pn-pool-chev" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>';
  const optOpen = !!window.PROV_NODES_OPT_OPEN;
  const optHasAnyConn = conns.some(c => c.role === 'title' || c.role === 'transcription' || c.role === 'speech');
  const optHasAudioConn = conns.some(c => c.role === 'transcription');
  const optHasSpeechConn = conns.some(c => c.role === 'speech');
  const optHasTitleConn = conns.some(c => c.role === 'title');
  const optPortType = (optHasSpeechConn && !optHasTitleConn && !optHasAudioConn) ? 'speech' : ((optHasAudioConn && !optHasTitleConn) ? 'audio' : 'llm');
  targetsEl.innerHTML = mainRoles.map(renderTargetCard).join('') +
    '<div class="pn-optional-group' + (optOpen ? '' : ' is-collapsed') + '" id="pnOptionalGroup">' +
      '<div class="pn-port in ' + optPortType + ' pn-opt-collapsed-port' + (optHasAnyConn ? ' is-connected' : '') + '" aria-hidden="true"></div>' +
      '<div class="pn-optional-head" onclick="event.stopPropagation();toggleProvNodesOptional()">' +
        '<span style="display:inline-flex;align-items:center;gap:5px;">' + optChevSvg + '<span>' + (isFa ? 'مدل‌های دلخواه' : 'Optional Models') + '</span></span>' +
        '<span class="pn-pool-count">' + optionalRoles.length + '</span>' +
      '</div>' +
      '<div class="pn-optional-body">' + optionalRoles.map(renderTargetCard).join('') + '</div>' +
    '</div>';

  const decRowsHtml = decItems.length
    ? decItems.map(item => {
        const isConn = connectedSrcKeys.has('dec|' + item.key);
        return (
          '<div class="pn-src-node" data-pool="dec" data-prov-id="' + escAttr(item.provId) + '" data-model="' + escAttr(item.model) + '" data-connected="' + (isConn ? '1' : '0') + '">' +
            '<div class="pn-port out dec' + (isConn ? ' is-connected' : '') + '" data-port-dir="out" data-port-type="dec" data-prov-id="' + escAttr(item.provId) + '" data-model="' + escAttr(item.model) + '" title="' + escAttr(isFa ? 'بکشید تا به Decision وصل شود' : 'Drag to connect to Decision') + '"></div>' +
            '<div class="pn-src-info">' +
              '<div class="pn-src-model" title="' + escAttr(item.model) + '">' + escapeHtml(item.model) + '</div>' +
              '<div class="pn-src-meta"><span class="pn-src-prov">' + escapeHtml(item.provName) + '</span></div>' +
            '</div>' +
            _pnRenderTestStatusHtml('dec', item.provId, item.model) +
          '</div>'
        );
      }).join('')
    : '<div class="pn-pool-empty">' + (isFa ? 'مدل دسیشنی اضافه نشده است' : 'No Decision models yet') + '</div>';

  const decHasAnyConn = conns.some(c => c.type === 'dec');
  const llmHasAnyConn = conns.some(c => c.type === 'llm');
  const audioHasAnyConn = conns.some(c => c.type === 'audio' || c.type === 'speech');

  const audioRowsHtml = audioItems.length
    ? audioItems.map(item => {
        const isValid = !!item.validating;
        const canTr = !isValid && item.kind === 'transcription';
        const canSp = !isValid && item.kind === 'speech';
        const canConnect = canTr || canSp;
        const portType = canSp ? 'speech' : 'audio';
        const isConn = canConnect && connectedSrcKeys.has(portType + '|' + item.key);
        const kindClass = isValid ? 'is-pending' : ('is-' + item.kind);
        const kindLabel = isValid ? (isFa ? 'بررسی…' : 'validating') : item.kind;
        const portHtml = canConnect
          ? '<div class="pn-port out ' + portType + (isConn ? ' is-connected' : '') + '" data-port-dir="out" data-port-type="' + portType + '" data-prov-id="' + escAttr(item.provId) + '" data-model="' + escAttr(item.model) + '" title="' + escAttr(canSp ? (isFa ? 'بکشید تا به Speech وصل شود' : 'Drag to connect to Speech') : (isFa ? 'بکشید تا به Transcription وصل شود' : 'Drag to connect to Transcription')) + '"></div>'
          : '';
        const spinHtml = isValid
          ? '<span class="pn-src-test-status is-loading" aria-label="Validating"><svg class="subtask-spinner" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" stroke-dasharray="42" stroke-dashoffset="20"/></svg></span>'
          : _pnRenderTestStatusHtml('audio', item.provId, item.model);
        return (
          '<div class="pn-src-node' + (isValid ? ' is-validating' : (!canConnect ? ' is-audio-readonly' : '')) + '" data-pool="audio" data-audio-kind="' + escAttr(item.kind) + '" data-validating="' + (isValid ? '1' : '0') + '" data-prov-id="' + escAttr(item.provId) + '" data-model="' + escAttr(item.model) + '" data-connected="' + (isConn ? '1' : '0') + '">' +
            portHtml +
            '<div class="pn-src-info">' +
              '<div class="pn-src-model" title="' + escAttr(item.model) + '">' + escapeHtml(item.model) + '</div>' +
              '<div class="pn-src-meta"><span class="pn-src-prov">' + escapeHtml(item.provName) + '</span><span class="pn-audio-badge ' + kindClass + '">' + escapeHtml(kindLabel) + '</span></div>' +
            '</div>' +
            spinHtml +
          '</div>'
        );
      }).join('')
    : '<div class="pn-pool-empty">' + (isFa ? 'مدل صوتی اضافه نشده است' : 'No Audio models yet') + '</div>';

  const llmRowsHtml = llmItems.length
    ? llmItems.map(item => {
        const isConn = connectedSrcKeys.has('llm|' + item.key);
        const isInactivePrimary = item.origin === 'primary' && !isConn;
        const canDrag = !isInactivePrimary;
        return (
          '<div class="pn-src-node' + (canDrag ? ' is-draggable' : ' is-inactive-primary') + '" data-pool="llm" data-prov-id="' + escAttr(item.provId) + '" data-model="' + escAttr(item.model) + '" data-origin="' + item.origin + '" data-connected="' + (isConn ? '1' : '0') + '" data-draggable="' + (canDrag ? '1' : '0') + '">' +
            '<div class="pn-port out llm' + (isConn ? ' is-connected' : '') + '" data-port-dir="out" data-port-type="llm" data-prov-id="' + escAttr(item.provId) + '" data-model="' + escAttr(item.model) + '" title="' + escAttr(isFa ? 'بکشید تا به یکی از مدل‌های LLM وصل شود' : 'Drag to connect to an LLM slot') + '"></div>' +
            '<div class="pn-src-info">' +
              '<div class="pn-src-model" title="' + escAttr(item.model) + '">' + escapeHtml(item.model) + '</div>' +
              '<div class="pn-src-meta"><span class="pn-src-prov">' + escapeHtml(item.provName) + '</span></div>' +
            '</div>' +
            _pnRenderTestStatusHtml('llm', item.provId, item.model) +
          '</div>'
        );
      }).join('')
    : '<div class="pn-pool-empty">' + (isFa ? 'مدل LLM اضافه نشده است' : 'No LLM models yet') + '</div>';

  const chevSvg = '<svg class="pn-pool-chev" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>';

  poolsEl.innerHTML =
    '<div class="pn-pool dec' + (decCollapsed ? ' is-collapsed' : '') + '" data-pool-box="dec" onclick="onProvNodesPoolClick(event,\'dec\')">' +
      '<div class="pn-port out dec pn-pool-collapsed-port' + (decHasAnyConn ? ' is-connected' : '') + '" aria-hidden="true"></div>' +
      '<div class="pn-pool-head">' +
        '<span class="pn-pool-title-grp">' +
          chevSvg +
          '<span class="pn-pool-title"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg><span>' + (isFa ? 'مدل‌های دسیشن' : 'Decision Models') + '</span></span>' +
          '<span class="pn-pool-count">' + decItems.length + '</span>' +
        '</span>' +
        '<button type="button" class="pn-pool-hdr-add" onclick="event.stopPropagation();openProvNodesAddPopover(\'dec\')" title="' + escAttr(isFa ? 'افزودن مدل دسیشن' : 'Add Decision model') + '">+</button>' +
      '</div>' +
      '<div class="pn-pool-list" id="pnDecPoolList">' + decRowsHtml + '</div>' +
    '</div>' +
    '<div class="pn-pool llm' + (llmCollapsed ? ' is-collapsed' : '') + '" data-pool-box="llm" onclick="onProvNodesPoolClick(event,\'llm\')">' +
      '<div class="pn-port out llm pn-pool-collapsed-port' + (llmHasAnyConn ? ' is-connected' : '') + '" aria-hidden="true"></div>' +
      '<div class="pn-pool-head">' +
        '<span class="pn-pool-title-grp">' +
          chevSvg +
          '<span class="pn-pool-title"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg><span>' + (isFa ? 'مدل‌های LLM' : 'LLM Models') + '</span></span>' +
          '<span class="pn-pool-count">' + llmItems.length + '</span>' +
        '</span>' +
        '<button type="button" class="pn-pool-hdr-add" onclick="event.stopPropagation();openProvNodesAddPopover(\'llm\')" title="' + escAttr(isFa ? 'افزودن مدل LLM' : 'Add LLM model') + '">+</button>' +
      '</div>' +
      '<div class="pn-pool-list" id="pnLlmPoolList">' + llmRowsHtml + '</div>' +
    '</div>' +
    '<div class="pn-pool audio' + (audioCollapsed ? ' is-collapsed' : '') + '" data-pool-box="audio" onclick="onProvNodesPoolClick(event,\'audio\')">' +
      '<div class="pn-port out audio pn-pool-collapsed-port' + (audioHasAnyConn ? ' is-connected' : '') + '" aria-hidden="true"></div>' +
      '<div class="pn-pool-head">' +
        '<span class="pn-pool-title-grp">' +
          chevSvg +
          '<span class="pn-pool-title"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg><span>' + (isFa ? 'مدل‌های صوتی' : 'Audio Models') + '</span></span>' +
          '<span class="pn-pool-count">' + audioItems.length + '</span>' +
        '</span>' +
        '<button type="button" class="pn-pool-hdr-add" onclick="event.stopPropagation();openProvNodesAddPopover(\'audio\')" title="' + escAttr(isFa ? 'افزودن مدل صوتی' : 'Add Audio model') + '">+</button>' +
      '</div>' +
      '<div class="pn-pool-list" id="pnAudioPoolList">' + audioRowsHtml + '</div>' +
    '</div>';

  _pnEnsureAudioPoll();

  _pnBindPortEvents();
  _pnBindSrcContextMenus();
  _pnApplyTransform();
  requestAnimationFrame(drawProvNodeWires);
}

function onProvNodesPoolClick(ev, poolType){
  if (PROV_NODES_WIRE_DRAG || window._PN_JUST_ENDED_WIRE_DRAG) return;
  if (ev.target.closest('.pn-src-node, .pn-pool-hdr-add, .pn-port, button, input')) return;
  if (typeof window.PROV_NODES_COLLAPSED === 'undefined') {
    window.PROV_NODES_COLLAPSED = { dec: null, llm: null };
  }
  const box = ev.currentTarget;
  const isNowCollapsed = box ? box.classList.contains('is-collapsed') : false;
  window.PROV_NODES_COLLAPSED[poolType] = !isNowCollapsed;
  renderProviderNodes();
}

window.PN_MODEL_TEST_STATE = window.PN_MODEL_TEST_STATE || {};

function _pnTestStateKey(pool, provId, model){
  return String(pool || '') + '|' + String(provId || '') + '|' + String(model || '');
}

function _pnRenderTestStatusHtml(pool, provId, model){
  const st = window.PN_MODEL_TEST_STATE[_pnTestStateKey(pool, provId, model)];
  if (!st || !st.status) return '';
  if (st.status === 'loading') {
    return '<span class="pn-src-test-status is-loading" aria-label="Testing"><svg class="subtask-spinner" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" stroke-dasharray="42" stroke-dashoffset="20"/></svg></span>';
  }
  if (st.status === 'ok') {
    return '<span class="pn-src-test-status is-ok">OK</span>';
  }
  const codeTxt = (st.code && Number(st.code) > 0) ? String(st.code) : 'FAIL';
  return '<span class="pn-src-test-status is-fail">' + escapeHtml(codeTxt) + '</span>';
}

function _pnApplyTestStatusDom(pool, provId, model){
  const html = _pnRenderTestStatusHtml(pool, provId, model);
  document.querySelectorAll('#provNodesPools .pn-src-node').forEach(n => {
    if (n.dataset.pool === pool && n.dataset.provId === provId && n.dataset.model === model) {
      const old = n.querySelector('.pn-src-test-status');
      if (old) old.remove();
      if (html) n.insertAdjacentHTML('beforeend', html);
    }
  });
}

function clearProvNodesTestStates(){
  const store = window.PN_MODEL_TEST_STATE || {};
  Object.keys(store).forEach(k => {
    if (store[k] && store[k].timer) clearTimeout(store[k].timer);
    delete store[k];
  });
  document.querySelectorAll('#provNodesPools .pn-src-test-status').forEach(el => el.remove());
}

function runProvNodeModelTest(pool, provId, model){
  const key = _pnTestStateKey(pool, provId, model);
  const store = window.PN_MODEL_TEST_STATE;
  if (pool === 'audio') {
    const entry = ((window.AUDIO_STATE && window.AUDIO_STATE.audio_models) || []).find(x => x && x.prov_id === provId && x.model === model);
    if (!entry || entry.validating) return; // Cannot ping while validating
    if (store[key] && store[key].timer) clearTimeout(store[key].timer);
    const token = Date.now() + '_' + Math.random();
    store[key] = { status: 'loading', code: 0, token, timer: null };
    _pnApplyTestStatusDom('audio', provId, model);
    fetch('/api/audio_models/test', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: provId, model }),
    }).then(r => r.json()).then(d => {
      const cur = store[key];
      if (!cur || cur.token !== token) return;
      const ok = !!(d && d.ok);
      const code = ok ? 200 : Number((d && d.status) || 0);
      cur.status = ok ? 'ok' : 'fail';
      cur.code = code;
      _pnApplyTestStatusDom('audio', provId, model);
      const pObj = (PSTATE.providers || []).find(x => x && x.id === provId);
      const pName = pObj ? getProviderDisplayName(pObj) : provId;
      const roleLbl = ok && d.kind ? String(d.kind).toUpperCase() : 'AUDIO';
      const msg = ok ? '' : String((d && d.error) || 'Audio probe failed');
      if (typeof connNotify === 'function') connNotify(pName, roleLbl, ok, code, msg);
      else if (typeof showNativeNotify === 'function') showNativeNotify(ok ? (pName + ' ' + roleLbl + ' — OK') : (pName + ' ' + roleLbl + ' — ' + msg));
      cur.timer = setTimeout(() => {
        if (store[key] && store[key].token === token) {
          delete store[key];
          _pnApplyTestStatusDom('audio', provId, model);
        }
      }, 10000);
    }).catch(() => {
      const cur = store[key];
      if (!cur || cur.token !== token) return;
      cur.status = 'fail';
      cur.code = 0;
      _pnApplyTestStatusDom('audio', provId, model);
      const pObj = (PSTATE.providers || []).find(x => x && x.id === provId);
      const pName = pObj ? getProviderDisplayName(pObj) : provId;
      if (typeof connNotifyNet === 'function') connNotifyNet(pName, 'AUDIO');
    });
    return;
  }
  if (typeof testProviderModel !== 'function') return;
  if (store[key] && store[key].timer) clearTimeout(store[key].timer);
  const token = Date.now() + '_' + Math.random();
  store[key] = { status: 'loading', code: 0, token: token, timer: null };
  _pnApplyTestStatusDom(pool, provId, model);
  const role = (pool === 'dec') ? 'decision' : 'llm';
  testProviderModel(provId, role, model, (ok, statusCode) => {
    const cur = store[key];
    if (!cur || cur.token !== token) return;
    cur.status = ok ? 'ok' : 'fail';
    cur.code = Number(statusCode || 0);
    _pnApplyTestStatusDom(pool, provId, model);
    cur.timer = setTimeout(() => {
      if (store[key] && store[key].token === token) {
        delete store[key];
        _pnApplyTestStatusDom(pool, provId, model);
      }
    }, 10000);
  });
}

function closePnSrcCtxMenu(){
  const m = document.getElementById('pnSrcCtxMenu');
  if (m) m.remove();
}

function _pnBindSrcContextMenus(){
  document.querySelectorAll('#provNodesPools .pn-src-node').forEach(node => {
    node.addEventListener('dblclick', ev => {
      if (node.classList.contains('is-editing')) return;
      if (ev.target && ev.target.closest && ev.target.closest('.pn-port, button, input')) return;
      ev.preventDefault();
      ev.stopPropagation();
      runProvNodeModelTest(node.dataset.pool, node.dataset.provId, node.dataset.model);
    });
    node.addEventListener('contextmenu', ev => {
      ev.preventDefault();
      ev.stopPropagation();
      if (typeof ev.stopImmediatePropagation === 'function') ev.stopImmediatePropagation();
      if (typeof hideDeciaContextMenu === 'function') hideDeciaContextMenu();
      const globalCtx = document.getElementById('deciaContextMenu');
      if (globalCtx) globalCtx.style.display = 'none';
      closePnSrcCtxMenu();
      const pool = node.dataset.pool;
      const provId = node.dataset.provId;
      const model = node.dataset.model;
      const isConn = node.dataset.connected === '1';
      const isValidating = node.dataset.validating === '1';
      const isFa = document.body.getAttribute('data-lang') === 'fa';

      const menu = document.createElement('div');
      menu.id = 'pnSrcCtxMenu';
      menu.className = 'pn-ctx-menu';
      menu.style.left = Math.min(window.innerWidth - 190, ev.clientX) + 'px';
      menu.style.top = Math.min(window.innerHeight - 140, ev.clientY) + 'px';

      if (pool === 'audio' && isValidating) {
        // During validation: ONLY Delete is available (interrupts validation cleanly)
        const delBtnOnly = document.createElement('button');
        delBtnOnly.type = 'button';
        delBtnOnly.className = 'pn-ctx-item danger';
        delBtnOnly.textContent = isFa ? 'حذف مدل' : 'Delete model';
        delBtnOnly.onclick = () => {
          closePnSrcCtxMenu();
          provNodesRemovePoolModel('audio', provId, model);
        };
        menu.appendChild(delBtnOnly);
        document.body.appendChild(menu);
        setTimeout(() => {
          const onOut = e => {
            if (!menu.contains(e.target)) {
              closePnSrcCtxMenu();
              document.removeEventListener('pointerdown', onOut, true);
            }
          };
          document.addEventListener('pointerdown', onOut, true);
        }, 10);
        return;
      }

      if (pool !== 'audio' || !isValidating) {
        const testBtn = document.createElement('button');
        testBtn.type = 'button';
        testBtn.className = 'pn-ctx-item';
        testBtn.textContent = isFa ? 'تست کانکشن' : 'Test connection';
        testBtn.onclick = () => {
          closePnSrcCtxMenu();
          runProvNodeModelTest(pool, provId, model);
        };
        menu.appendChild(testBtn);
      }

      if (pool !== 'audio') {
        const editBtn = document.createElement('button');
        editBtn.type = 'button';
        editBtn.className = 'pn-ctx-item';
        editBtn.textContent = isFa ? 'ویرایش نام مدل' : 'Edit model name';
        editBtn.onclick = () => {
          closePnSrcCtxMenu();
          _pnStartInlineModelEdit(node, pool, provId, model);
        };
        menu.appendChild(editBtn);
      }

      if (isConn) {
        const disBtn = document.createElement('button');
        disBtn.type = 'button';
        disBtn.className = 'pn-ctx-item';
        disBtn.textContent = isFa ? 'غیرفعال / قطع اتصال' : 'Disable / Disconnect';
        disBtn.onclick = () => {
          closePnSrcCtxMenu();
          _pnDisconnectAllForModel(pool, provId, model);
        };
        menu.appendChild(disBtn);
      }

      const delBtn = document.createElement('button');
      delBtn.type = 'button';
      delBtn.className = 'pn-ctx-item danger';
      delBtn.textContent = isFa ? 'حذف مدل' : 'Delete model';
      delBtn.onclick = () => {
        closePnSrcCtxMenu();
        provNodesRemovePoolModel(pool, provId, model);
      };
      menu.appendChild(delBtn);

      document.body.appendChild(menu);
      setTimeout(() => {
        const onOut = e => {
          if (!menu.contains(e.target)) {
            closePnSrcCtxMenu();
            document.removeEventListener('pointerdown', onOut, true);
          }
        };
        document.addEventListener('pointerdown', onOut, true);
      }, 10);
    });
  });
}

function _pnStartInlineModelEdit(node, pool, provId, oldModel){
  const nameEl = node.querySelector('.pn-src-model');
  if (!nameEl) return;
  node.classList.add('is-editing');
  const inp = document.createElement('input');
  inp.type = 'text';
  inp.className = 'pn-src-edit-in';
  inp.value = oldModel;
  nameEl.innerHTML = '';
  nameEl.appendChild(inp);
  inp.focus();
  inp.select();

  let done = false;
  const finish = commit => {
    if (done) return;
    done = true;
    node.classList.remove('is-editing');
    const nextModel = (inp.value || '').trim();
    if (!commit || !nextModel || nextModel === oldModel) {
      renderProviderNodes();
      return;
    }
    const p = (PSTATE.providers || []).find(x => x && x.id === provId);
    if (p) {
      if (pool === 'dec') {
        if (p.decision_model === oldModel) p.decision_model = nextModel;
      } else {
        if (p.llm_model === oldModel) p.llm_model = nextModel;
        if (Array.isArray(p.backup_llm_models)) {
          p.backup_llm_models = p.backup_llm_models.map(m => String(m || '').trim() === oldModel ? nextModel : m);
        }
        if (p.advisor_model === oldModel) p.advisor_model = nextModel;
        const tp = _pnGetAutoNamingParsed();
        if (tp && tp.provId === provId && tp.model === oldModel) {
          const sel = document.getElementById('autoNamingModelSelect');
          if (sel) {
            const nextVal = provId + ':' + nextModel;
            const opt = document.createElement('option');
            opt.value = nextVal;
            opt.textContent = nextModel + ' (' + getProviderDisplayName(p) + ')';
            sel.appendChild(opt);
            sel.value = nextVal;
            if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
          }
        }
      }
    }
    _pnCommitStateChange();
  };

  inp.addEventListener('keydown', e => {
    e.stopPropagation();
    if (e.key === 'Enter') finish(true);
    if (e.key === 'Escape') finish(false);
  });
  inp.addEventListener('blur', () => finish(true));
}

function _pnDisconnectAllForModel(pool, provId, model){
  const conns = _pnGetActiveConnections().filter(c => c.type === pool && c.provId === provId && c.model === model);
  if (!conns.length) return;
  conns.forEach(c => {
    const p = (PSTATE.providers || []).find(x => x && x.id === provId);
    if (c.role === 'decision' && p) p.active_decision = false;
    else if (c.role === 'llm' && p) p.active_llm = false;
    else if (c.role === 'advisor' && p) p.active_advisor = false;
    else if (c.role === 'backup' && p && Array.isArray(p.backup_llm_models)) {
      p.backup_llm_models = p.backup_llm_models.filter(m => String(m || '').trim() !== model);
    } else if (c.role === 'title') {
      const sel = document.getElementById('autoNamingModelSelect');
      if (sel) { sel.value = ''; if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel); }
    }
  });
  _pnCommitStateChange();
}

function _pnPortCenterInStage(el){
  const stage = document.getElementById('providerNodesStage');
  if (!stage || !el) return null;
  const sr = stage.getBoundingClientRect();
  const r = el.getBoundingClientRect();
  const z = _pnEffectiveScale() || 1;
  return {
    x: (r.left + r.width / 2 - sr.left) / z,
    y: (r.top + r.height / 2 - sr.top) / z,
  };
}

function _pnBezierPath(x1, y1, x2, y2){
  const dx = Math.max(46, Math.abs(x2 - x1) * 0.5);
  return 'M ' + x1.toFixed(1) + ' ' + y1.toFixed(1) +
         ' C ' + (x1 + dx).toFixed(1) + ' ' + y1.toFixed(1) + ', ' +
                 (x2 - dx).toFixed(1) + ' ' + y2.toFixed(1) + ', ' +
                 x2.toFixed(1) + ' ' + y2.toFixed(1);
}

function drawProvNodeWires(){
  const svg = document.getElementById('providerNodesWires');
  const stage = document.getElementById('providerNodesStage');
  if (!svg || !stage || stage.offsetParent === null) return;

  const conns = _pnGetActiveConnections();
  let html = '';

  conns.forEach(c => {
    let targetPort = stage.querySelector('.pn-port.in[data-role="' + c.role + '"]');
    const optGrp = stage.querySelector('#pnOptionalGroup');
    if (targetPort && optGrp && optGrp.classList.contains('is-collapsed') && optGrp.contains(targetPort)) {
      targetPort = optGrp.querySelector('.pn-opt-collapsed-port');
    }
    const poolBox = stage.querySelector('.pn-pool[data-pool-box="' + (c.type === 'speech' ? 'audio' : c.type) + '"]');
    let srcPort = null;
    if (poolBox && poolBox.classList.contains('is-collapsed')) {
      srcPort = poolBox.querySelector('.pn-pool-collapsed-port');
    } else {
      const srcPorts = Array.from(stage.querySelectorAll('.pn-port.out[data-port-type="' + c.type + '"]:not(.pn-pool-collapsed-port)'));
      srcPort = srcPorts.find(el => el.dataset.provId === c.provId && el.dataset.model === c.model);
    }
    if (!targetPort || !srcPort) return;
    const p1 = _pnPortCenterInStage(targetPort);
    const p2 = _pnPortCenterInStage(srcPort);
    if (!p1 || !p2) return;
    const d = _pnBezierPath(p1.x, p1.y, p2.x, p2.y);
    const isRedrag = PROV_NODES_WIRE_DRAG && PROV_NODES_WIRE_DRAG.replaceConn &&
      PROV_NODES_WIRE_DRAG.replaceConn.role === c.role &&
      PROV_NODES_WIRE_DRAG.replaceConn.provId === c.provId &&
      PROV_NODES_WIRE_DRAG.replaceConn.model === c.model;
    html += '<g class="pn-wire-grp' + (isRedrag ? ' is-redragging' : '') + '" data-role="' + c.role + '" data-prov-id="' + escAttr(c.provId) + '" data-model="' + escAttr(c.model) + '">';
    html += '<path class="pn-wire ' + c.type + '" d="' + d + '"></path>';
    html += '<path class="pn-wire-hit" d="' + d + '"><title>' + escAttr((document.body.getAttribute('data-lang') === 'fa' ? 'کلیک برای قطع اتصال: ' : 'Click to unlink: ') + c.model) + '</title></path>';
    html += '</g>';
  });

  if (PROV_NODES_WIRE_DRAG) {
    const wd = PROV_NODES_WIRE_DRAG;
    const d = _pnBezierPath(wd.x1, wd.y1, wd.x2, wd.y2);
    const discCls = wd.willDisconnect ? ' is-disconnect' : '';
    html += '<path class="pn-wire-temp ' + wd.portType + discCls + '" d="' + d + '"></path>';
  }

  svg.innerHTML = html;

  svg.querySelectorAll('.pn-wire-grp').forEach(g => {
    const hit = g.querySelector('.pn-wire-hit');
    if (hit) {
      hit.addEventListener('click', ev => {
        ev.stopPropagation();
        provNodesDisconnect(g.dataset.role, g.dataset.provId, g.dataset.model);
      });
    }
  });
}

function _pnBindPortEvents(){
  const stage = document.getElementById('providerNodesStage');
  const vp = document.getElementById('providerNodesViewport');
  if (!stage || !vp) return;

  stage.querySelectorAll('.pn-port').forEach(port => {
    port.addEventListener('pointerdown', ev => {
      if (ev.button !== 0) return;
      ev.preventDefault();
      ev.stopPropagation();
      const dir = port.dataset.portDir;
      const portType = port.dataset.portType;
      const p0 = _pnPortCenterInStage(port);
      if (!p0) return;

      // Detect if dragging from an already-connected port so we can temporarily detach visually
      // and move the wire cleanly on drop (restoring it if dropped on empty space).
      const conns = _pnGetActiveConnections();
      let replaceConn = null;
      if (dir === 'out') {
        const match = conns.find(c => c.type === portType && c.provId === (port.dataset.provId || '') && c.model === (port.dataset.model || ''));
        if (match) replaceConn = match;
      } else {
        const match = conns.find(c => c.role === (port.dataset.role || ''));
        if (match) replaceConn = match;
      }

      PROV_NODES_WIRE_DRAG = {
        dir,
        portType,
        provId: port.dataset.provId || '',
        model: port.dataset.model || '',
        role: port.dataset.role || '',
        replaceConn,
        willDisconnect: !!replaceConn,
        x1: p0.x,
        y1: p0.y,
        x2: p0.x,
        y2: p0.y,
      };
      vp.classList.add('is-wiring');
      drawProvNodeWires();

      // Highlight compatible drop targets
      const _pnSrcMatchesPort = (n, pt) => {
        if (!n) return false;
        if (pt === 'audio') return n.dataset.pool === 'audio' && n.dataset.audioKind === 'transcription' && n.dataset.validating !== '1';
        if (pt === 'speech') return n.dataset.pool === 'audio' && n.dataset.audioKind === 'speech' && n.dataset.validating !== '1';
        return n.dataset.pool === pt;
      };
      if (dir === 'out') {
        stage.querySelectorAll('.pn-target').forEach(t => {
          const ok = t.dataset.acceptType === portType;
          t.classList.toggle('is-drop-valid', ok);
          t.classList.toggle('is-drop-dim', !ok);
        });
      } else {
        stage.querySelectorAll('.pn-src-node').forEach(n => {
          const ok = _pnSrcMatchesPort(n, portType);
          n.classList.toggle('is-drop-dim', !ok);
        });
      }

      let lastClientX = ev.clientX;
      let lastClientY = ev.clientY;
      let autoPanRaf = null;

      const updateWireFromPointer = (cx, cy) => {
        if (!PROV_NODES_WIRE_DRAG) return;
        const sr = stage.getBoundingClientRect();
        const z = _pnEffectiveScale() || 1;
        PROV_NODES_WIRE_DRAG.x2 = (cx - sr.left) / z;
        PROV_NODES_WIRE_DRAG.y2 = (cy - sr.top) / z;

        stage.querySelectorAll('.pn-target.is-drop-hover').forEach(t => t.classList.remove('is-drop-hover'));
        const el = document.elementFromPoint(cx, cy);
        const hoverTarget = el && el.closest ? el.closest('.pn-target') : null;
        const hoverSrc = el && el.closest ? el.closest('.pn-src-node') : null;
        const hoverPort = el && el.closest ? el.closest('.pn-port') : null;
        const hoverPool = el && el.closest ? el.closest('.pn-pool') : null;
        const isOverAnyCard = !!(hoverTarget || hoverSrc || hoverPort || hoverPool);
        const onValidDrop = (dir === 'out' && hoverTarget && hoverTarget.dataset.acceptType === portType)
          || (dir === 'in' && hoverSrc && hoverSrc.dataset.pool === portType);
        if (dir === 'out' && hoverTarget && hoverTarget.dataset.acceptType === portType) {
          hoverTarget.classList.add('is-drop-hover');
        }
        // Only dragging over true empty canvas space signals disconnect (red wire);
        // hovering any origin or incompatible card keeps normal color and cancels on drop.
        PROV_NODES_WIRE_DRAG.willDisconnect = !!PROV_NODES_WIRE_DRAG.replaceConn && !onValidDrop && !isOverAnyCard;
        drawProvNodeWires();
      };

      const stepEdgePan = (distFromEdge, margin) => {
        const ratio = Math.min(1.6, Math.max(0.25, (margin - distFromEdge) / margin));
        return Math.min(3.0, Math.max(0.75, ratio * 2.1));
      };

      const tickAutoPan = () => {
        if (!PROV_NODES_WIRE_DRAG) {
          autoPanRaf = null;
          return;
        }
        const vr = vp.getBoundingClientRect();
        const margin = 52;
        let dx = 0;
        let dy = 0;
        if (lastClientY < vr.top + margin) {
          dy = stepEdgePan(lastClientY - vr.top, margin); // pan down (reveal upper content)
        } else if (lastClientY > vr.bottom - margin) {
          dy = -stepEdgePan(vr.bottom - lastClientY, margin); // pan up (reveal lower content)
        }
        if (lastClientX < vr.left + margin) {
          dx = stepEdgePan(lastClientX - vr.left, margin);
        } else if (lastClientX > vr.right - margin) {
          dx = -stepEdgePan(vr.right - lastClientX, margin);
        }
        if (dx !== 0 || dy !== 0) {
          const prevTx = PROV_NODES_VIEW.tx;
          const prevTy = PROV_NODES_VIEW.ty;
          PROV_NODES_VIEW.userPanned = true;
          PROV_NODES_VIEW.tx += dx;
          PROV_NODES_VIEW.ty += dy;
          _pnApplyTransform();
          if (PROV_NODES_VIEW.tx !== prevTx || PROV_NODES_VIEW.ty !== prevTy) {
            updateWireFromPointer(lastClientX, lastClientY);
          }
        }
        autoPanRaf = requestAnimationFrame(tickAutoPan);
      };
      autoPanRaf = requestAnimationFrame(tickAutoPan);

      const onMove = mv => {
        if (!PROV_NODES_WIRE_DRAG) return;
        lastClientX = mv.clientX;
        lastClientY = mv.clientY;
        updateWireFromPointer(lastClientX, lastClientY);
      };

      const onUp = up => {
        if (autoPanRaf !== null) {
          cancelAnimationFrame(autoPanRaf);
          autoPanRaf = null;
        }
        window._PN_JUST_ENDED_WIRE_DRAG = true;
        setTimeout(() => { window._PN_JUST_ENDED_WIRE_DRAG = false; }, 160);
        document.removeEventListener('pointermove', onMove);
        document.removeEventListener('pointerup', onUp);
        document.removeEventListener('pointercancel', onUp);
        vp.classList.remove('is-wiring');
        stage.querySelectorAll('.pn-target').forEach(t => t.classList.remove('is-drop-valid', 'is-drop-dim', 'is-drop-hover'));
        stage.querySelectorAll('.pn-src-node').forEach(n => n.classList.remove('is-drop-dim'));

        const wd = PROV_NODES_WIRE_DRAG;
        PROV_NODES_WIRE_DRAG = null;
        if (!wd) { drawProvNodeWires(); return; }

        const el = document.elementFromPoint(up.clientX, up.clientY);
        if (el) {
          const dropPort = el.closest ? el.closest('.pn-port') : null;
          const dropSrc = el.closest ? el.closest('.pn-src-node') : null;
          const dropTgt = el.closest ? el.closest('.pn-target') : null;
          const dropPool = el.closest ? el.closest('.pn-pool') : null;
          const droppedOnOrigin = (wd.dir === 'out' && ((dropSrc && dropSrc.dataset.provId === wd.provId && dropSrc.dataset.model === wd.model && dropSrc.dataset.pool === wd.portType)
              || (dropPort && dropPort.dataset.portDir === 'out' && dropPort.dataset.provId === wd.provId && dropPort.dataset.model === wd.model)))
            || (wd.dir === 'in' && ((dropTgt && dropTgt.dataset.role === wd.role)
              || (dropPort && dropPort.dataset.portDir === 'in' && dropPort.dataset.role === wd.role)));
          if (droppedOnOrigin) {
            drawProvNodeWires();
            return;
          }
          if (wd.dir === 'out') {
            if (dropTgt && dropTgt.dataset.acceptType === wd.portType) {
              const newRole = dropTgt.dataset.role;
              if (wd.replaceConn && wd.replaceConn.role !== newRole) {
                provNodesDisconnectSilent(wd.replaceConn.role, wd.replaceConn.provId, wd.replaceConn.model);
              }
              provNodesConnect(newRole, wd.provId, wd.model);
              return;
            }
          } else {
            if (dropSrc && _pnSrcMatchesPort(dropSrc, wd.portType)) {
              const newProv = dropSrc.dataset.provId;
              const newModel = dropSrc.dataset.model;
              if (wd.replaceConn && (wd.replaceConn.provId !== newProv || wd.replaceConn.model !== newModel)) {
                provNodesDisconnectSilent(wd.replaceConn.role, wd.replaceConn.provId, wd.replaceConn.model);
              }
              provNodesConnect(wd.role, newProv, newModel);
              return;
            }
          }
          // Dropped on any incompatible card, pool box, or port -> cancel drag without disconnecting!
          if (dropPort || dropSrc || dropTgt || dropPool) {
            drawProvNodeWires();
            return;
          }
        }
        // Dropped in true empty canvas space while re-dragging an existing connection -> disconnect it!
        if (wd.replaceConn) {
          provNodesDisconnect(wd.replaceConn.role, wd.replaceConn.provId, wd.replaceConn.model);
          return;
        }
        drawProvNodeWires();
      };

      document.addEventListener('pointermove', onMove);
      document.addEventListener('pointerup', onUp);
      document.addEventListener('pointercancel', onUp);
    });
  });
}

function _pnBindLlmReorder(){
  const list = document.getElementById('pnLlmPoolList');
  if (!list) return;
  list.querySelectorAll('.pn-src-node').forEach(row => {
    if (row.dataset.draggable !== '1') return;
    row.addEventListener('pointerdown', ev => {
      if (ev.button !== 0) return;
      if (ev.target.closest('.pn-port, .pn-src-edit-in, button, input')) return;
      ev.preventDefault();
      ev.stopPropagation();
      row.classList.add('is-dragging');
      let movedAny = false;

      const onMove = mv => {
        const siblings = Array.from(list.querySelectorAll('.pn-src-node'));
        const curIdx = siblings.indexOf(row);
        for (const sib of siblings) {
          if (sib === row || sib.dataset.draggable !== '1') continue;
          const rect = sib.getBoundingClientRect();
          const mid = rect.top + rect.height / 2;
          const sibIdx = siblings.indexOf(sib);
          if (curIdx < sibIdx && mv.clientY > mid) {
            list.insertBefore(row, sib.nextSibling);
            movedAny = true;
            break;
          } else if (curIdx > sibIdx && mv.clientY < mid) {
            list.insertBefore(row, sib);
            movedAny = true;
            break;
          }
        }
        drawProvNodeWires();
      };

      const onUp = () => {
        row.classList.remove('is-dragging');
        document.removeEventListener('pointermove', onMove);
        document.removeEventListener('pointerup', onUp);
        document.removeEventListener('pointercancel', onUp);
        if (!movedAny) return;

        // Persist per-provider ordering back into PSTATE.providers (first = llm_model, rest = backup_llm_models)
        const byProv = {};
        Array.from(list.querySelectorAll('.pn-src-node')).forEach(n => {
          const pid = n.dataset.provId;
          const mdl = n.dataset.model;
          if (!pid || !mdl) return;
          if (!byProv[pid]) byProv[pid] = [];
          if (!byProv[pid].includes(mdl)) byProv[pid].push(mdl);
        });
        Object.keys(byProv).forEach(pid => {
          const p = (PSTATE.providers || []).find(x => x && x.id === pid);
          if (!p) return;
          const arr = byProv[pid];
          p.llm_model = arr[0] || '';
          p.backup_llm_models = arr.slice(1, 21);
        });
        _pnCommitStateChange();
      };

      document.addEventListener('pointermove', onMove);
      document.addEventListener('pointerup', onUp);
      document.addEventListener('pointercancel', onUp);
    });
  });
}

function provNodesDisconnectSilent(role, provId, model){
  const p = (PSTATE.providers || []).find(x => x && x.id === provId);
  if (role === 'decision' && p) p.active_decision = false;
  else if (role === 'llm' && p) p.active_llm = false;
  else if (role === 'advisor' && p) p.active_advisor = false;
  else if (role === 'backup' && p && Array.isArray(p.backup_llm_models)) {
    p.backup_llm_models = p.backup_llm_models.filter(m => String(m || '').trim() !== model);
  } else if (role === 'title') {
    const sel = document.getElementById('autoNamingModelSelect');
    if (sel) { sel.value = ''; if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel); }
  } else if (role === 'transcription') {
    if (window.AUDIO_STATE) window.AUDIO_STATE.transcription_model = '';
    fetch('/api/audio_models/set_transcription', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: '', model: '' }),
    }).catch(() => {});
  } else if (role === 'speech') {
    if (window.AUDIO_STATE) window.AUDIO_STATE.speech_model = '';
    fetch('/api/audio_models/set_speech', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: '', model: '' }),
    }).catch(() => {});
  }
}

function _pnCommitStateChange(){
  if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
  if (typeof updateAutoNamingDropdown === 'function') updateAutoNamingDropdown();
  if (typeof renderProviders === 'function') renderProviders();
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
}

function provNodesConnect(role, provId, model){
  const p = (PSTATE.providers || []).find(x => x && x.id === provId);
  if (!p || !model) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  if (role === 'decision') {
    if (getProviderMeta(provId).noDecision) return;
    PSTATE.providers.forEach(other => { if (other.id !== provId) other.active_decision = false; });
    p.decision_model = model;
    p.active_decision = true;
  } else if (role === 'llm') {
    PSTATE.providers.forEach(other => { if (other.id !== provId) other.active_llm = false; });
    if (p.llm_model && p.llm_model !== model) {
      if (!Array.isArray(p.backup_llm_models)) p.backup_llm_models = [];
      p.backup_llm_models = p.backup_llm_models.filter(m => m !== model);
      if (!p.backup_llm_models.includes(p.llm_model)) p.backup_llm_models.unshift(p.llm_model);
    }
    p.llm_model = model;
    p.active_llm = true;
  } else if (role === 'advisor') {
    const hasAnyLlm = (PSTATE.providers || []).some(other => !!other.active_llm);
    if (!hasAnyLlm) {
      showNativeNotify(tUi('At least one active LLM Model is required to enable Advisor'));
      drawProvNodeWires();
      return;
    }
    PSTATE.providers.forEach(other => { if (other.id !== provId) other.active_advisor = false; });
    p.advisor_model = model;
    p.active_advisor = true;
  } else if (role === 'backup') {
    if (!Array.isArray(p.backup_llm_models)) p.backup_llm_models = [];
    // If a primary LLM model is connected to Backup LLM Models, demote it to backup
    // and clear the provider's primary LLM field (turning active_llm off if it was active).
    if (p.llm_model && String(p.llm_model).trim() === model) {
      p.llm_model = '';
      p.active_llm = false;
    }
    if (!p.backup_llm_models.includes(model)) {
      p.backup_llm_models.push(model);
      if (p.backup_llm_models.length > 20) p.backup_llm_models = p.backup_llm_models.slice(0, 20);
    }
  } else if (role === 'title') {
    const sel = document.getElementById('autoNamingModelSelect');
    const val = provId + ':' + model;
    if (sel) {
      let exists = Array.from(sel.options).some(o => o.value === val);
      if (!exists) {
        const opt = document.createElement('option');
        opt.value = val;
        opt.textContent = model + ' (' + getProviderDisplayName(p) + ')';
        sel.appendChild(opt);
      }
      sel.value = val;
      if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
    }
  } else if (role === 'transcription') {
    const entry = ((window.AUDIO_STATE && window.AUDIO_STATE.audio_models) || []).find(x => x && x.prov_id === provId && x.model === model);
    if (!entry || entry.validating || entry.kind !== 'transcription') {
      if (typeof showNativeNotify === 'function') {
        showNativeNotify(isFa ? 'فقط مدل‌های نوع Transcription قابل اتصال هستند' : 'Only validated Transcription models can be connected');
      }
      drawProvNodeWires();
      return;
    }
    fetch('/api/audio_models/set_transcription', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: provId, model }),
    }).then(r => r.json()).then(d => {
      if (!d || !d.ok) {
        if (typeof showNativeNotify === 'function') showNativeNotify((d && d.error) || 'Failed to set transcription model');
        drawProvNodeWires();
        return;
      }
      window.AUDIO_STATE = {
        transcription_model: (d.transcription_model || '').trim(),
        audio_models: Array.isArray(d.audio_models) ? d.audio_models : [],
      };
      if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
      renderProviderNodes();
      if (typeof showToast === 'function') showToast(isFa ? 'اتصال مدل Transcription ذخیره شد' : 'Transcription connection saved');
    }).catch(() => {});
    return;
  } else if (role === 'speech') {
    const entry = ((window.AUDIO_STATE && window.AUDIO_STATE.audio_models) || []).find(x => x && x.prov_id === provId && x.model === model);
    if (!entry || entry.validating || entry.kind !== 'speech') {
      if (typeof showNativeNotify === 'function') {
        showNativeNotify(isFa ? 'فقط مدل‌های نوع Speech قابل اتصال هستند' : 'Only validated Speech models can be connected');
      }
      drawProvNodeWires();
      return;
    }
    fetch('/api/audio_models/set_speech', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: provId, model }),
    }).then(r => r.json()).then(d => {
      if (!d || !d.ok) {
        if (typeof showNativeNotify === 'function') showNativeNotify((d && d.error) || 'Failed to set speech model');
        drawProvNodeWires();
        return;
      }
      window.AUDIO_STATE = {
        transcription_model: (d.transcription_model || '').trim(),
        speech_model: (d.speech_model || '').trim(),
        audio_models: Array.isArray(d.audio_models) ? d.audio_models : [],
      };
      if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
      if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
      renderProviderNodes();
      if (typeof showToast === 'function') showToast(isFa ? 'اتصال مدل Speech ذخیره شد' : 'Speech connection saved');
    }).catch(() => {});
    return;
  } else {
    return;
  }

  _pnCommitStateChange();
  if (typeof showToast === 'function') showToast(isFa ? 'اتصال نود ذخیره شد' : 'Node connection saved');
}

function provNodesDisconnect(role, provId, model){
  const p = (PSTATE.providers || []).find(x => x && x.id === provId);
  if (role === 'decision' && p) {
    p.active_decision = false;
  } else if (role === 'llm' && p) {
    p.active_llm = false;
  } else if (role === 'advisor' && p) {
    p.active_advisor = false;
  } else if (role === 'backup' && p) {
    if (Array.isArray(p.backup_llm_models)) {
      p.backup_llm_models = p.backup_llm_models.filter(m => String(m || '').trim() !== model);
    }
  } else if (role === 'title') {
    const sel = document.getElementById('autoNamingModelSelect');
    if (sel) {
      sel.value = '';
      if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
    }
  } else if (role === 'transcription') {
    fetch('/api/audio_models/set_transcription', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: '', model: '' }),
    }).then(r => r.json()).then(d => {
      window.AUDIO_STATE = {
        transcription_model: '',
        speech_model: (d && d.speech_model) ? d.speech_model : (window.AUDIO_STATE ? window.AUDIO_STATE.speech_model : ''),
        audio_models: (d && Array.isArray(d.audio_models)) ? d.audio_models : (window.AUDIO_STATE ? window.AUDIO_STATE.audio_models : []),
      };
      if (d && d.voice_disabled && typeof handleVoiceDisabledByTranscription === 'function') {
        handleVoiceDisabledByTranscription();
      }
      if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
      renderProviderNodes();
    }).catch(() => {});
    return;
  } else if (role === 'speech') {
    fetch('/api/audio_models/set_speech', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: '', model: '' }),
    }).then(r => r.json()).then(d => {
      window.AUDIO_STATE = {
        transcription_model: (d && d.transcription_model) ? d.transcription_model : (window.AUDIO_STATE ? window.AUDIO_STATE.transcription_model : ''),
        speech_model: '',
        audio_models: (d && Array.isArray(d.audio_models)) ? d.audio_models : (window.AUDIO_STATE ? window.AUDIO_STATE.audio_models : []),
      };
      if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
      if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
      renderProviderNodes();
    }).catch(() => {});
    return;
  }
  _pnCommitStateChange();
}

function provNodesRemovePoolModel(poolType, provId, model){
  if (poolType === 'audio') {
    fetch('/api/audio_models/delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: provId, model }),
    }).then(r => r.json()).then(d => {
      window.AUDIO_STATE = {
        transcription_model: (d && d.transcription_model) ? d.transcription_model : '',
        speech_model: (d && d.speech_model) ? d.speech_model : '',
        audio_models: (d && Array.isArray(d.audio_models)) ? d.audio_models : [],
      };
      if (d && d.voice_disabled && typeof handleVoiceDisabledByTranscription === 'function') {
        handleVoiceDisabledByTranscription();
      }
      if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
      if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
      renderProviderNodes();
    }).catch(() => {});
    return;
  }
  const p = (PSTATE.providers || []).find(x => x && x.id === provId);
  if (!p) return;
  if (poolType === 'dec') {
    if (p.decision_model === model) {
      p.decision_model = '';
      p.active_decision = false;
    }
  } else {
    if (p.llm_model === model) {
      const next = Array.isArray(p.backup_llm_models) && p.backup_llm_models.length ? p.backup_llm_models.shift() : '';
      p.llm_model = next || '';
      if (!p.llm_model) p.active_llm = false;
    } else if (Array.isArray(p.backup_llm_models)) {
      p.backup_llm_models = p.backup_llm_models.filter(m => String(m || '').trim() !== model);
    }
    if (p.advisor_model === model) {
      p.advisor_model = '';
      p.active_advisor = false;
    }
    const tp = _pnGetAutoNamingParsed();
    if (tp && tp.provId === provId && tp.model === model) {
      const sel = document.getElementById('autoNamingModelSelect');
      if (sel) { sel.value = ''; if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel); }
    }
  }
  _pnCommitStateChange();
}

/* ---- Standalone Add Model Modal (reuses exact Cards Provider Config Modal styles) ---- */
function _savePnPopDraft(){
  if (!PROV_NODES_POP_STATE) return;
  const st = PROV_NODES_POP_STATE;
  if (st.poolType === 'dec') {
    const inp = document.getElementById('pnPopDecInput');
    PROV_NODES_POP_DRAFTS.dec = {
      provId: st.provId,
      decVal: inp ? inp.value : '',
    };
  } else if (st.poolType === 'audio') {
    const inp = document.getElementById('pnPopAudioInput');
    PROV_NODES_POP_DRAFTS.audio = {
      provId: st.provId,
      search: st.search || '',
      audioVal: inp ? inp.value : '',
    };
  } else {
    const rows = Array.from(document.querySelectorAll('#pnPopLlmList .pcm-backup-input')).map(el => el.value || '');
    PROV_NODES_POP_DRAFTS.llm = {
      provId: st.provId,
      search: st.search || '',
      rows,
    };
  }
}

function openProvNodesAddPopover(poolType){
  const ov = document.getElementById('pnAddModalOverlay');
  const titleEl = document.getElementById('pnAddModalTitle');
  if (!ov) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const eligible = (PSTATE.providers || []).filter(p => {
    if (!p || !p.id) return false;
    const meta = getProviderMeta(p.id);
    if (poolType === 'dec') return !meta.noDecision;
    if (poolType === 'audio') return _pnIsAudioProviderEligible(p.id);
    return true;
  });
  if (!eligible.length) {
    showNativeNotify(poolType === 'audio'
      ? (isFa ? 'ابتدا یک پروایدر سازگار با مدل‌های صوتی (OpenRouter / OpenAI / Groq / Mistral / Custom) اضافه کنید' : 'Add an audio-compatible provider first (OpenRouter / OpenAI / Groq / Mistral / Custom)')
      : (isFa ? 'ابتدا از دکمه «افزودن ارائه‌دهنده» یک پروایدر اضافه کنید' : 'Add a provider first using “Add provider”'));
    return;
  }
  const draft = PROV_NODES_POP_DRAFTS[poolType];
  const initialProv = (draft && draft.provId && eligible.some(p => p.id === draft.provId))
    ? draft.provId
    : eligible[0].id;
  PROV_NODES_POP_STATE = {
    poolType,
    provId: initialProv,
    search: (draft && draft.search) ? draft.search : '',
  };
  if (titleEl) {
    titleEl.textContent = poolType === 'llm'
      ? (isFa ? 'افزودن مدل LLM' : 'Add LLM Model')
      : (poolType === 'audio'
        ? (isFa ? 'افزودن مدل صوتی' : 'Add Audio Model')
        : (isFa ? 'افزودن مدل Decision' : 'Add Decision Model'));
  }
  _renderProvNodesAddPopover(draft);
  ov.classList.add('open');
}

function closeProvNodesAddPopover(keepDraft){
  const ov = document.getElementById('pnAddModalOverlay');
  if (PROV_NODES_POP_STATE) {
    if (keepDraft) {
      _savePnPopDraft();
    } else {
      PROV_NODES_POP_DRAFTS[PROV_NODES_POP_STATE.poolType] = null;
    }
  }
  if (ov) ov.classList.remove('open');
  PROV_NODES_POP_STATE = null;
}

function _renderProvNodesAddPopover(draft){
  const body = document.getElementById('pnAddModalBody');
  if (!body || !PROV_NODES_POP_STATE) return;
  const st = PROV_NODES_POP_STATE;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const isLlm = st.poolType === 'llm';
  const isAudio = st.poolType === 'audio';
  const eligible = (PSTATE.providers || []).filter(p => {
    if (!p || !p.id) return false;
    if (isAudio) return _pnIsAudioProviderEligible(p.id);
    return isLlm ? true : !getProviderMeta(p.id).noDecision;
  });
  const selProv = eligible.find(p => p.id === st.provId) || eligible[0];
  st.provId = selProv.id;
  const meta = getProviderMeta(st.provId);
  const d = draft || null;

  let h = '';
  // Provider selector using existing field & button styles
  h += '<div class="field">';
  h += '  <label class="opt-title" style="font-size:.82rem;font-weight:700;"><span>' + (isFa ? 'انتخاب پروایدر فعال' : 'Select Active Provider') + '</span></label>';
  h += '  <div style="display:flex;flex-wrap:wrap;gap:6px;margin-top:4px;">';
  eligible.forEach(p => {
    const active = p.id === st.provId;
    h += '<button type="button" class="link-btn" style="display:inline-flex;align-items:center;gap:6px;padding:6px 11px;border-radius:8px;font-weight:600;font-size:.78rem;' + (active ? 'border-color:var(--accent);background:color-mix(in srgb,var(--accent) 16%,transparent);color:var(--text);' : '') + '" onclick="PROV_NODES_POP_STATE.provId=\'' + escAttr(p.id) + '\';PROV_NODES_POP_STATE.search=\'\';_renderProvNodesAddPopover();">' + providerIconSvg(p.id) + '<span>' + escapeHtml(getProviderDisplayName(p)) + '</span></button>';
  });
  h += '  </div>';
  h += '</div>';

  if (isAudio) {
    const audioVal = (d && typeof d.audioVal === 'string') ? d.audioVal : '';
    h += '<div class="prov-role active" style="margin-top:0;">';
    h += '  <div class="prov-role-head"><span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/></svg><span>' + (isFa ? 'مدل صوتی (Transcription / Speech / Realtime)' : 'Audio Model (Transcription / Speech / Realtime)') + '</span></span></div>';
    h += '  <div class="field"><label>' + tUi('Model Name') + '</label>';
    h += '    <input id="pnPopAudioInput" type="text" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" value="' + escAttr(audioVal) + '" placeholder="' + escAttr(isFa ? 'مثال: openai/whisper-large-v3' : 'e.g. openai/whisper-large-v3') + '" oninput="_savePnPopDraft()" onkeydown="if(event.key===\'Enter\')submitProvNodesAddPopover();" />';
    h += '  </div>';
    h += '</div>';
    h += '<div class="models-box show" style="margin-top:0;">';
    h += '  <div class="m-head"><span class="m-title">' + (isFa ? 'مدل‌های صوتی در دسترس' : 'Available Audio Models') + '</span>';
    h += '  <div class="m-head-actions">';
    h += '    <div class="m-search-wrap" id="pnPopMsWrap">';
    h += '      <div class="m-search-bar" onclick="if(!document.getElementById(\'pnPopMsWrap\').classList.contains(\'open\'))togglePnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\')">';
    h += '        <button type="button" class="m-search-btn" onclick="event.stopPropagation();togglePnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\')" aria-label="Search"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg></button>';
    h += '        <input id="pnPopSearch" class="m-search-input" type="text" autocomplete="off" spellcheck="false" value="' + escAttr(st.search || '') + '" placeholder="' + escAttr(tUi('Search loaded models…')) + '" oninput="PROV_NODES_POP_STATE.search=this.value;_savePnPopDraft();_renderPnPopAudioChips();" onkeydown="if(event.key===\'Escape\'){event.stopPropagation();clearPnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\',()=>{PROV_NODES_POP_STATE.search=\'\';_savePnPopDraft();_renderPnPopAudioChips();});}" />';
    h += '        <button type="button" class="m-search-close-btn" onclick="event.stopPropagation();clearPnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\',()=>{PROV_NODES_POP_STATE.search=\'\';_savePnPopDraft();_renderPnPopAudioChips();})" title="×">✕</button>';
    h += '      </div>';
    h += '    </div>';
    h += '    <button type="button" class="link-btn prov-loadbtn" onclick="loadAudioModelsForProvNodesPop()"><svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/></svg><span>' + tUi('Load list') + '</span></button>';
    h += '  </div></div>';
    h += '  <div id="pnPopChips" class="m-list" style="margin-top:.4rem;"></div>';
    h += '</div>';
  } else if (!isLlm) {
    const decVal = (d && typeof d.decVal === 'string') ? d.decVal : (selProv.decision_model || '');
    h += '<div class="prov-role active" style="margin-top:0;">';
    h += '  <div class="prov-role-head"><span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg><span>' + tUi('Decision Model') + '</span></span></div>';
    h += '  <div class="field"><label>' + tUi('Model Name') + '</label>';
    h += '    <input id="pnPopDecInput" type="text" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" value="' + escAttr(decVal) + '" placeholder="' + escAttr(isFa ? 'نام مدل دسیشن…' : 'Enter decision model name…') + '" oninput="_savePnPopDraft()" onkeydown="if(event.key===\'Enter\')submitProvNodesAddPopover();" />';
    h += '  </div>';
    h += '</div>';
  } else {
    h += '<div class="prov-role active" style="margin-top:0;">';
    h += '  <div class="prov-role-head"><span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg><span>' + tUi('LLM Model') + '</span></span></div>';
    h += '  <div class="field"><label>' + tUi('Model Name') + '</label>';
    h += '    <div id="pnPopLlmList" class="pcm-backup-list" style="margin-top:0;"></div>';
    h += '    <div class="pcm-backup-divider prov-drop-target" id="pnPopBackupDivider">';
    h += '      <button type="button" id="pnPopBackupAddBtn" class="pcm-backup-add-btn" onclick="addPnPopExtraRow(\'\')" title="' + escAttr(isFa ? 'افزودن مدل دیگر' : 'Add LLM model') + '">+</button>';
    h += '    </div>';
    h += '  </div>';
    h += '</div>';

    if (meta.models) {
      h += '<div class="models-box show" style="margin-top:0;">';
      h += '  <div class="m-head"><span class="m-title">' + tUi('Available Models') + '</span>';
      h += '  <div class="m-head-actions">';
      h += '    <div class="m-search-wrap" id="pnPopMsWrap">';
      h += '      <div class="m-search-bar" onclick="if(!document.getElementById(\'pnPopMsWrap\').classList.contains(\'open\'))togglePnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\')">';
      h += '        <button type="button" class="m-search-btn" onclick="event.stopPropagation();togglePnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\')" aria-label="Search"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg></button>';
      h += '        <input id="pnPopSearch" class="m-search-input" type="text" autocomplete="off" spellcheck="false" value="' + escAttr(st.search || '') + '" placeholder="' + escAttr(tUi('Search loaded models…')) + '" oninput="PROV_NODES_POP_STATE.search=this.value;_savePnPopDraft();_renderPnPopModelChips();" onkeydown="if(event.key===\'Escape\'){event.stopPropagation();clearPnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\',()=>{PROV_NODES_POP_STATE.search=\'\';_savePnPopDraft();_renderPnPopModelChips();});}" />';
      h += '        <button type="button" class="m-search-close-btn" onclick="event.stopPropagation();clearPnSearchWrap(\'pnPopMsWrap\',\'pnPopSearch\',()=>{PROV_NODES_POP_STATE.search=\'\';_savePnPopDraft();_renderPnPopModelChips();})" title="×">✕</button>';
      h += '      </div>';
      h += '    </div>';
      h += '    <button type="button" class="link-btn prov-loadbtn" onclick="loadModelsForProvNodesPop()"><svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/></svg><span>' + tUi('Load list') + '</span></button>';
      h += '  </div></div>';
      h += '  <div id="pnPopChips" class="m-list" style="margin-top:.4rem;"></div>';
      h += '</div>';
    }
  }

  body.innerHTML = h;

  if (isAudio) {
    if (window.PN_AUDIO_CACHE && window.PN_AUDIO_CACHE[st.provId]) {
      _renderPnPopAudioChips();
    }
    const aInp = document.getElementById('pnPopAudioInput');
    if (aInp) _bindModelDropInput(aInp, () => _savePnPopDraft());
  } else if (isLlm) {
    const initialRows = (d && Array.isArray(d.rows) && d.rows.length) ? d.rows : [''];
    initialRows.forEach(v => addPnPopExtraRow(v, true));
    if (meta.models && PROV_MODELS_CACHE[st.provId]) {
      _renderPnPopModelChips();
    }
    const pdDiv = document.getElementById('pnPopBackupDivider');
    const pdBtn = document.getElementById('pnPopBackupAddBtn');
    if (pdDiv) {
      pdDiv.addEventListener('dragenter', ev => { ev.preventDefault(); if (pdBtn) pdBtn.classList.add('drop-hover'); });
      pdDiv.addEventListener('dragover', ev => { ev.preventDefault(); if (ev.dataTransfer) ev.dataTransfer.dropEffect = 'copy'; if (pdBtn) pdBtn.classList.add('drop-hover'); });
      pdDiv.addEventListener('dragleave', ev => { if (!pdDiv.contains(ev.relatedTarget) && pdBtn) pdBtn.classList.remove('drop-hover'); });
      pdDiv.addEventListener('drop', ev => {
        ev.preventDefault();
        ev.stopPropagation();
        document.body.classList.remove('is-dragging-model');
        if (pdBtn) pdBtn.classList.remove('drop-hover');
        const m = (ev.dataTransfer && (ev.dataTransfer.getData('text/plain') || ev.dataTransfer.getData('decia/model-name'))) || '';
        const trimmed = m.trim();
        if (trimmed) {
          addPnPopExtraRow(trimmed, true);
          _savePnPopDraft();
        }
      });
    }
  }
}

function addPnPopExtraRow(val, skipFocus){
  const list = document.getElementById('pnPopLlmList');
  if (!list) return;
  const isFirst = list.children.length === 0;
  const row = document.createElement('div');
  row.className = 'pcm-backup-row' + (isFirst ? ' is-primary' : '');

  const inp = document.createElement('input');
  inp.type = 'text';
  inp.className = 'prov-drop-target pcm-backup-input';
  inp.autocomplete = 'off';
  inp.setAttribute('autocorrect', 'off');
  inp.setAttribute('autocapitalize', 'off');
  inp.spellcheck = false;
  inp.setAttribute('data-form-type', 'other');
  inp.value = val || '';
  inp.placeholder = tUi('Enter LLM model or drag from list…');
  inp.addEventListener('input', _savePnPopDraft);
  inp.addEventListener('keydown', e => { if (e.key === 'Enter') submitProvNodesAddPopover(); });
  inp.addEventListener('dragover', e => {
    e.preventDefault();
    inp.classList.add('model-drop-hover');
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
  });
  inp.addEventListener('dragleave', () => inp.classList.remove('model-drop-hover'));
  inp.addEventListener('drop', e => {
    e.preventDefault();
    e.stopPropagation();
    inp.classList.remove('model-drop-hover');
    document.body.classList.remove('is-dragging-model');
    const m = e.dataTransfer && (e.dataTransfer.getData('text/plain') || e.dataTransfer.getData('decia/model-name'));
    if (m) {
      inp.value = m.trim();
      inp.classList.add('flash-applied');
      setTimeout(() => inp.classList.remove('flash-applied'), 400);
      _savePnPopDraft();
    }
  });
  row.appendChild(inp);

  if (!isFirst) {
    const rem = document.createElement('button');
    rem.type = 'button';
    rem.className = 'pcm-backup-remove';
    rem.title = tUi('Remove');
    rem.textContent = '×';
    rem.onclick = () => { row.remove(); _savePnPopDraft(); };
    row.appendChild(rem);
  }

  list.appendChild(row);
  if (!val && !skipFocus) inp.focus();
}

function loadModelsForProvNodesPop(){
  if (!PROV_NODES_POP_STATE) return;
  const id = PROV_NODES_POP_STATE.provId;
  const chips = document.getElementById('pnPopChips');
  const p = (PSTATE.providers || []).find(x => x && x.id === id);
  if (!chips) return;
  chips.innerHTML = '<span style="font-size:0.72rem;color:var(--text-dim);">' + tUi('Loading…') + '</span>';
  fetch('/api/provider_models', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id: id, host: p ? (p.host || '') : '' }),
  })
  .then(r => r.json())
  .then(d => {
    PROV_MODELS_CACHE[id] = { models: d.models || [], meta: d.model_meta || {}, limit: 30, searchLimit: 30, searchOpen: false, searchQuery: '' };
    _renderPnPopModelChips();
  })
  .catch(e => {
    chips.innerHTML = '<span style="font-size:0.72rem;color:#f88;">' + tUi('Load failed: ') + e + '</span>';
  });
}

function _renderPnPopModelChips(){
  if (!PROV_NODES_POP_STATE) return;
  const id = PROV_NODES_POP_STATE.provId;
  const q = (PROV_NODES_POP_STATE.search || '').trim().toLowerCase();
  const chips = document.getElementById('pnPopChips');
  if (!chips) return;
  const cache = PROV_MODELS_CACHE[id];
  if (!cache || !Array.isArray(cache.models) || !cache.models.length) {
    chips.innerHTML = '<span style="font-size:0.72rem;color:var(--text-dim);">' + tUi('No models loaded') + '</span>';
    return;
  }
  const filtered = q ? cache.models.filter(m => String(m).toLowerCase().includes(q)) : cache.models;
  const slice = filtered.slice(0, 60);
  chips.innerHTML = '';
  slice.forEach(mid => {
    const c = buildModelChip(id, mid, (cache.meta && cache.meta[mid]) || {}, picked => {
      const inputs = Array.from(document.querySelectorAll('#pnPopLlmList .pcm-backup-input'));
      const emptyIn = inputs.find(el => !(el.value || '').trim());
      if (emptyIn) {
        emptyIn.value = picked;
      } else {
        addPnPopExtraRow(picked, true);
      }
      _savePnPopDraft();
    });
    chips.appendChild(c);
  });
  if (filtered.length > slice.length) {
    const more = document.createElement('span');
    more.style.cssText = 'font-size:0.69rem;color:var(--text-dim);padding:4px 6px;';
    more.textContent = '+' + (filtered.length - slice.length) + ' more…';
    chips.appendChild(more);
  }
}

function submitProvNodesAddPopover(){
  if (!PROV_NODES_POP_STATE) return;
  const st = PROV_NODES_POP_STATE;
  const p = (PSTATE.providers || []).find(x => x && x.id === st.provId);
  if (!p) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  if (st.poolType === 'audio') {
    const inp = document.getElementById('pnPopAudioInput');
    const val = inp ? inp.value.trim() : '';
    if (!val) {
      showNativeNotify(isFa ? 'نام مدل صوتی را وارد کنید' : 'Enter an audio model name');
      return;
    }
    fetch('/api/audio_models/add', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ prov_id: st.provId, model: val, activate_if_transcription: false }),
    }).then(r => r.json()).then(d => {
      if (d && Array.isArray(d.audio_models)) {
        window.AUDIO_STATE = {
          transcription_model: (d.transcription_model || '').trim(),
          audio_models: d.audio_models,
        };
      }
      renderProviderNodes();
      _pnEnsureAudioPoll();
    }).catch(() => {});
    closeProvNodesAddPopover(false);
    return;
  }
  if (st.poolType === 'dec') {
    const inp = document.getElementById('pnPopDecInput');
    const val = inp ? inp.value.trim() : '';
    if (!val) {
      showNativeNotify(isFa ? 'نام مدل دسیشن را وارد کنید' : 'Enter a Decision model name');
      return;
    }
    p.decision_model = val;
  } else {
    const vals = [];
    document.querySelectorAll('#pnPopLlmList .pcm-backup-input').forEach(el => {
      const v = (el.value || '').trim();
      if (v) vals.push(v);
    });
    if (!vals.length) {
      showNativeNotify(isFa ? 'حداقل یک نام مدل LLM وارد کنید' : 'Enter at least one LLM model name');
      return;
    }
    if (!Array.isArray(p.backup_llm_models)) p.backup_llm_models = [];
    vals.forEach(m => {
      if (!p.llm_model) {
        p.llm_model = m;
      } else if (p.llm_model !== m && !p.backup_llm_models.includes(m)) {
        p.backup_llm_models.push(m);
      }
    });
    p.backup_llm_models = p.backup_llm_models.slice(0, 20);
  }

  closeProvNodesAddPopover(false);
  _pnCommitStateChange();
}

/* ===== Audio Model Discovery (Nodes Add Modal) ===== */
window.PN_AUDIO_CACHE = window.PN_AUDIO_CACHE || {};

function loadAudioModelsForProvNodesPop(){
  if (!PROV_NODES_POP_STATE) return;
  const id = PROV_NODES_POP_STATE.provId;
  const chips = document.getElementById('pnPopChips');
  if (!chips) return;
  chips.innerHTML = '<span style="font-size:0.72rem;color:var(--text-dim);">' + tUi('Loading…') + '</span>';
  fetch('/api/audio_models/list', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ prov_id: id, only_transcription: false }),
  })
  .then(r => r.json())
  .then(d => {
    if (!d || !d.ok) {
      chips.innerHTML = '<span style="font-size:0.72rem;color:#f88;">' + escapeHtml((d && d.error) || 'Load failed') + '</span>';
      return;
    }
    window.PN_AUDIO_CACHE[id] = Array.isArray(d.models) ? d.models : [];
    _renderPnPopAudioChips();
  })
  .catch(e => {
    chips.innerHTML = '<span style="font-size:0.72rem;color:#f88;">' + tUi('Load failed: ') + escapeHtml(String(e)) + '</span>';
  });
}

function togglePnSearchWrap(wrapId, inputId){
  const wrap = document.getElementById(wrapId);
  if (!wrap) return;
  const open = wrap.classList.toggle('open');
  if (open) {
    const inp = document.getElementById(inputId);
    if (inp) setTimeout(() => inp.focus(), 40);
  }
}

function clearPnSearchWrap(wrapId, inputId, onClear){
  const wrap = document.getElementById(wrapId);
  const inp = document.getElementById(inputId);
  if (inp) inp.value = '';
  if (wrap) wrap.classList.remove('open');
  if (typeof onClear === 'function') onClear();
}

function _bindModelDropInput(inp, onChange){
  if (!inp) return;
  const allow = e => {
    e.preventDefault();
    e.stopPropagation();
    inp.classList.add('model-drop-hover');
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
  };
  inp.addEventListener('dragenter', allow);
  inp.addEventListener('dragover', allow);
  inp.addEventListener('dragleave', () => inp.classList.remove('model-drop-hover'));
  inp.addEventListener('drop', e => {
    e.preventDefault();
    e.stopPropagation();
    inp.classList.remove('model-drop-hover');
    document.body.classList.remove('is-dragging-model');
    const m = e.dataTransfer && (e.dataTransfer.getData('text/plain') || e.dataTransfer.getData('decia/model-name'));
    if (m) {
      inp.value = m.trim();
      inp.classList.add('flash-applied');
      setTimeout(() => inp.classList.remove('flash-applied'), 400);
      if (typeof onChange === 'function') onChange(inp.value);
    }
  });
}

function _buildAudioModelChip(provId, item, onPick, showKindBadge){
  const c = (typeof buildModelChip === 'function')
    ? buildModelChip(provId, item.id, {}, () => onPick(item.id))
    : (() => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'mchip';
        b.draggable = true;
        b.innerHTML = '<span class="mchip-name">' + escapeHtml(item.id) + '</span>';
        b.ondragstart = e => {
          e.dataTransfer.effectAllowed = 'copy';
          e.dataTransfer.setData('text/plain', item.id);
          e.dataTransfer.setData('decia/model-name', item.id);
          e.dataTransfer.setData('decia/provider-id', provId);
          b.classList.add('dragging');
          document.body.classList.add('is-dragging-model');
        };
        b.ondragend = () => {
          b.classList.remove('dragging');
          document.body.classList.remove('is-dragging-model');
        };
        b.onclick = () => onPick(item.id);
        return b;
      })();
  if (showKindBadge && item.kind) {
    const badge = document.createElement('span');
    badge.className = 'pn-audio-chip-badge pn-audio-badge is-' + item.kind;
    badge.textContent = item.kind;
    c.appendChild(badge);
  }
  c.oncontextmenu = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (typeof showDeciaContextMenu !== 'function') return;
    const items = [
      {
        label: tUi('Copy model name'),
        icon: '<svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
        action: () => {
          if (typeof copyText === 'function') copyText(item.id);
          else if (navigator.clipboard) navigator.clipboard.writeText(item.id).catch(() => {});
          if (typeof showToast === 'function') showToast(tUi('Model name copied'));
        }
      }
    ];
    if (item.kind === 'speech' || item.kind === 'transcription') {
      const isSp = item.kind === 'speech';
      items.push(
        { divider: true },
        {
          label: tUi(isSp ? 'Set as Speech' : 'Set as Transcription'),
          icon: isSp
            ? '<svg viewBox="0 0 24 24"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>'
            : '<svg viewBox="0 0 24 24"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/></svg>',
          action: () => onPick(item.id)
        }
      );
    }
    showDeciaContextMenu(items, e.clientX, e.clientY);
  };
  return c;
}

function _renderPnPopAudioChips(){
  if (!PROV_NODES_POP_STATE) return;
  const id = PROV_NODES_POP_STATE.provId;
  const q = (PROV_NODES_POP_STATE.search || '').trim().toLowerCase();
  const chips = document.getElementById('pnPopChips');
  if (!chips) return;
  const list = window.PN_AUDIO_CACHE[id] || [];
  if (!list.length) {
    chips.innerHTML = '<span style="font-size:0.72rem;color:var(--text-dim);">' + tUi('No models loaded') + '</span>';
    return;
  }
  const filtered = q ? list.filter(m => String(m.id || '').toLowerCase().includes(q) || String(m.kind || '').toLowerCase().includes(q)) : list;
  const slice = filtered.slice(0, 60);
  const frag = document.createDocumentFragment();
  slice.forEach(item => {
    const c = _buildAudioModelChip(id, item, picked => {
      const inp = document.getElementById('pnPopAudioInput');
      if (inp) {
        inp.value = picked;
        _savePnPopDraft();
      }
    }, true);
    frag.appendChild(c);
  });
  chips.innerHTML = '';
  chips.appendChild(frag);
  if (filtered.length > slice.length) {
    const more = document.createElement('span');
    more.style.cssText = 'font-size:0.69rem;color:var(--text-dim);padding:4px 6px;';
    more.textContent = '+' + (filtered.length - slice.length) + ' more…';
    chips.appendChild(more);
  }
}

/* ===== Cards View Dual Model Pickers (Title Generator & Transcription) ===== */
let _dualPickerOutsideFn = null;

function closeDualModelPicker(){
  const pop = document.getElementById('dualModelPickerPop');
  if (pop) pop.remove();
  if (_dualPickerOutsideFn) {
    document.removeEventListener('keydown', _dualPickerOutsideFn, true);
    _dualPickerOutsideFn = null;
  }
}

function updateDualModelPickers(){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const tBtn = document.getElementById('titleGenPickerBtn');
  const tTxt = document.getElementById('titleGenPickerTxt');
  const titleParsed = (typeof _pnGetAutoNamingParsed === 'function') ? _pnGetAutoNamingParsed() : null;
  if (tTxt) {
    if (titleParsed) {
      const p = (PSTATE.providers || []).find(x => x && x.id === titleParsed.provId);
      const pn = p ? getProviderDisplayName(p) : titleParsed.provId;
      tTxt.textContent = titleParsed.model + ' · ' + pn;
      if (tBtn) tBtn.classList.add('is-active');
    } else {
      tTxt.textContent = isFa ? 'غیرفعال' : 'Disable';
      if (tBtn) tBtn.classList.remove('is-active');
    }
  }

  const aBtn = document.getElementById('transcriptionPickerBtn');
  const aTxt = document.getElementById('transcriptionPickerTxt');
  const trParsed = (typeof _pnParseTranscription === 'function') ? _pnParseTranscription() : null;
  if (aTxt) {
    if (trParsed) {
      const p = (PSTATE.providers || []).find(x => x && x.id === trParsed.provId);
      const pn = p ? getProviderDisplayName(p) : trParsed.provId;
      aTxt.textContent = trParsed.model + ' · ' + pn;
      if (aBtn) aBtn.classList.add('is-active');
    } else {
      aTxt.textContent = isFa ? 'غیرفعال' : 'Disable';
      if (aBtn) aBtn.classList.remove('is-active');
    }
  }
  const sBtn = document.getElementById('speechPickerBtn');
  const sTxt = document.getElementById('speechPickerTxt');
  const spParsed = (typeof _pnParseSpeech === 'function') ? _pnParseSpeech() : null;
  if (sTxt) {
    if (spParsed) {
      const p = (PSTATE.providers || []).find(x => x && x.id === spParsed.provId);
      const pn = p ? getProviderDisplayName(p) : spParsed.provId;
      sTxt.textContent = spParsed.model + ' · ' + pn;
      if (sBtn) sBtn.classList.add('is-active');
    } else {
      sTxt.textContent = isFa ? 'غیرفعال' : 'Disable';
      if (sBtn) sBtn.classList.remove('is-active');
    }
  }
}

function openDualModelPicker(kind){
  closeDualModelPicker();
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const ov = document.createElement('div');
  ov.id = 'dualModelPickerPop';
  ov.className = 'pv-overlay open dual-picker-modal-ov';
  ov.dataset.kind = kind;
  ov.addEventListener('pointerdown', e => {
    if (e.target === ov) closeDualModelPicker();
  });

  const card = document.createElement('div');
  card.className = 'pv-window dual-picker-modal-card';
  card.setAttribute('role', 'dialog');

  const isTr = kind === 'transcription';
  const isSp = kind === 'speech';
  const isAudioKind = isTr || isSp;
  const targetAudioKind = isSp ? 'speech' : 'transcription';
  const titleText = isSp
    ? (isFa ? 'مدل Speech (خواندن صوتی متن)' : 'Speech Model (Text-to-Speech)')
    : (isTr
      ? (isFa ? 'مدل Transcription (تبدیل گفتار به متن)' : 'Transcription Model (Speech-to-Text)')
      : (isFa ? 'مدل تایتل جنریتور' : 'Title Generator Model'));
  const descText = isSp
    ? (isFa
      ? 'یک مدل آنلاین Speech برای خواندن صوتی جواب‌های نهایی ایجنت انتخاب یا اضافه کنید. فقط مدل‌های نوع Speech پذیرفته می‌شوند.'
      : 'Select or add an online Speech (TTS) model to read final agent responses aloud. Only validated Speech models are accepted.')
    : (isTr
      ? (isFa
        ? 'یک مدل آنلاین Transcription از پروایدرهای سازگار انتخاب یا اضافه کنید تا دستیار صوتی بدون دانلود مدل لوکال کار کند. فقط مدل‌های نوع Transcription پذیرفته می‌شوند.'
        : 'Select or add an online Transcription model from a compatible provider so the Voice Assistant works without local model downloads. Only validated Transcription models are accepted.')
      : (isFa
        ? 'یک مدل LLM برای نام‌گذاری کوتاه و خودکار سشن‌های جدید انتخاب کنید.'
        : 'Select an LLM model to automatically generate short names for new chat sessions.'));

  card.innerHTML =
    '<div class="pv-head dual-picker-modal-head">' +
      '<div>' +
        '<div class="dual-picker-modal-title">' + escapeHtml(titleText) + '</div>' +
        '<div class="dual-picker-modal-desc">' + escapeHtml(descText) + '</div>' +
        (isSp ? _buildSpeechSpeedControlHtml(false) : '') +
      '</div>' +
    '</div>' +
    '<div class="dual-picker-modal-body">' +
      (!isAudioKind
        ? '<div class="dual-picker-pop-head" style="padding:0 0 8px 0;border:none;"><input type="text" id="dualPickerSearch" class="dual-picker-search" placeholder="' + escAttr(isFa ? 'جستجو در مدل‌ها…' : 'Search models…') + '" /></div>'
        : '') +
      '<div class="dual-picker-list' + (!isAudioKind ? ' is-title' : '') + '" id="dualPickerList" style="' + (!isAudioKind ? 'min-height:220px;' : 'max-height:220px;') + 'border:1px solid rgba(255,255,255,0.08);border-radius:10px;padding:6px;"></div>' +
      (isAudioKind ? '<div id="dualPickerTrAddSection" class="dual-picker-tr-add"></div>' : '') +
    '</div>';

  ov.appendChild(card);
  document.body.appendChild(ov);

  const renderList = () => {
    const listEl = document.getElementById('dualPickerList');
    const qEl = document.getElementById('dualPickerSearch');
    if (!listEl) return;
    const q = (qEl ? qEl.value : '').trim().toLowerCase();
    let html = '';

    if (!isAudioKind) {
      const cur = _pnGetAutoNamingParsed();
      html += '<button type="button" class="dual-picker-item' + (!cur ? ' selected' : '') + '" data-sel-kind="title" data-val="">' +
        '<span class="dual-picker-item-name">' + (isFa ? 'غیرفعال' : 'Disable') + '</span></button>';
      // Show ALL providers that have any LLM or backup LLM model (active ones first).
      // Advisor models are intentionally excluded (heavy/expensive reasoning models).
      const orderedProvs = [
        ...(PSTATE.providers || []).filter(p => p && p.active_llm),
        ...(PSTATE.providers || []).filter(p => p && !p.active_llm),
      ];
      let renderedAnyGrp = false;
      orderedProvs.forEach(p => {
        if (!p || !p.id) return;
        const pName = getProviderDisplayName(p);
        const models = Array.from(new Set([
          p.llm_model,
          ...(Array.isArray(p.backup_llm_models) ? p.backup_llm_models : []),
        ].map(x => String(x || '').trim()).filter(Boolean)));
        const filtered = q ? models.filter(m => m.toLowerCase().includes(q) || pName.toLowerCase().includes(q)) : models;
        if (!filtered.length) return;
        if (renderedAnyGrp) html += '<div class="dual-picker-grp-sep"></div>';
        renderedAnyGrp = true;
        html += '<div class="dual-picker-grp">' + escapeHtml(pName) + '</div>';
        filtered.forEach(m => {
          const val = p.id + ':' + m;
          const isSel = cur && cur.provId === p.id && cur.model === m;
          html += '<button type="button" class="dual-picker-item' + (isSel ? ' selected' : '') + '" data-sel-kind="title" data-val="' + escAttr(val) + '">' +
            '<span class="dual-picker-item-name" title="' + escAttr(m) + '">' + escapeHtml(m) + '</span></button>';
        });
      });
    } else {
      const cur = isSp ? _pnParseSpeech() : _pnParseTranscription();
      html += '<button type="button" class="dual-picker-item' + (!cur ? ' selected' : '') + '" data-sel-kind="' + targetAudioKind + '" data-prov="" data-model="">' +
        '<span class="dual-picker-item-name">' + (isFa ? 'غیرفعال' : 'Disable') + '</span></button>';

      const validated = ((window.AUDIO_STATE && window.AUDIO_STATE.audio_models) || []).filter(m => m && !m.validating && m.kind === targetAudioKind);
      const byProv = new Map();
      validated.forEach(m => {
        if (!byProv.has(m.prov_id)) byProv.set(m.prov_id, []);
        byProv.get(m.prov_id).push(m.model);
      });
      byProv.forEach((models, pid) => {
        const p = (PSTATE.providers || []).find(x => x && x.id === pid);
        const pName = p ? getProviderDisplayName(p) : pid;
        const filtered = q ? models.filter(m => m.toLowerCase().includes(q) || pName.toLowerCase().includes(q)) : models;
        if (!filtered.length) return;
        html += '<div class="dual-picker-grp">' + escapeHtml(pName) + '</div>';
        filtered.forEach(m => {
          const isSel = cur && cur.provId === pid && cur.model === m;
          html += '<button type="button" class="dual-picker-item' + (isSel ? ' selected' : '') + '" data-sel-kind="' + targetAudioKind + '" data-prov="' + escAttr(pid) + '" data-model="' + escAttr(m) + '">' +
            '<span class="dual-picker-item-name" title="' + escAttr(m) + '">' + escapeHtml(m) + '</span>' +
            '<span class="pn-audio-badge is-' + targetAudioKind + '">' + targetAudioKind + '</span></button>';
        });
      });
      if (!validated.length) {
        html += '<div style="padding:12px 10px;font-size:0.74rem;color:var(--text-dim);text-align:center;">' +
          (isFa ? 'هنوز مدل Transcription تأییدشده‌ای اضافه نشده است. از بخش پایین یکی اضافه کنید.' : 'No validated Transcription models yet. Add and validate one below.') +
          '</div>';
      }
    }

    listEl.innerHTML = html;
    listEl.querySelectorAll('.dual-picker-item').forEach(btn => {
      btn.onclick = () => {
        if (btn.dataset.selKind === 'title') {
          const val = btn.dataset.val || '';
          const sel = document.getElementById('autoNamingModelSelect');
          if (sel) {
            if (val && !Array.from(sel.options).some(o => o.value === val)) {
              const opt = document.createElement('option');
              opt.value = val;
              opt.textContent = val;
              sel.appendChild(opt);
            }
            sel.value = val;
            onAutoNamingModelChange(val);
          }
          updateDualModelPickers();
          closeDualModelPicker();
        } else {
          const provId = btn.dataset.prov || '';
          const model = btn.dataset.model || '';
          const ep = isSp ? '/api/audio_models/set_speech' : '/api/audio_models/set_transcription';
          fetch(ep, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ prov_id: provId, model }),
          }).then(r => r.json()).then(d => {
            if (!d || !d.ok) {
              if (typeof showNativeNotify === 'function') showNativeNotify((d && d.error) || 'Failed');
              return;
            }
            window.AUDIO_STATE = {
              transcription_model: (d.transcription_model || '').trim(),
              speech_model: (d.speech_model || '').trim(),
              audio_models: Array.isArray(d.audio_models) ? d.audio_models : [],
            };
            if (d.voice_disabled && typeof handleVoiceDisabledByTranscription === 'function') {
              handleVoiceDisabledByTranscription();
            }
            if (d.voice_reenabled && typeof handleVoiceReenabledByTranscription === 'function') {
              handleVoiceReenabledByTranscription();
            }
            updateDualModelPickers();
            if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
            closeDualModelPicker();
          }).catch(() => {});
        }
      };
    });
  };

  renderList();
  const sEl = document.getElementById('dualPickerSearch');
  if (sEl) sEl.addEventListener('input', renderList);

  if (isAudioKind) {
    const addSec = document.getElementById('dualPickerTrAddSection');
    const eligible = (PSTATE.providers || []).filter(p => p && p.id && _pnIsAudioProviderEligible(p.id));
    if (addSec) {
      if (!eligible.length) {
        addSec.innerHTML = '<div style="font-size:0.75rem;color:var(--text-dim);padding:10px;text-align:center;">' +
          (isFa ? 'ابتدا یک پروایدر سازگار (OpenRouter / OpenAI / Groq / Mistral / Custom) اضافه کنید.' : 'Add a compatible provider first (OpenRouter / OpenAI / Groq / Mistral / Custom).') +
          '</div>';
      } else {
        let selPid = eligible[0].id;
        let loadSearchQuery = '';
        const renderAddSection = () => {
          const pills = eligible.map(p => {
            const active = p.id === selPid;
            return '<button type="button" class="link-btn dual-tr-prov-pill' + (active ? ' is-active' : '') + '" data-pid="' + escAttr(p.id) + '">' + providerIconSvg(p.id) + '<span>' + escapeHtml(getProviderDisplayName(p)) + '</span></button>';
          }).join('');
          addSec.innerHTML =
            '<div class="prov-role active" style="margin-top:0.75rem;">' +
              '<div class="prov-role-head"><span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/></svg><span>' + (isSp ? (isFa ? 'افزودن و اعتبارسنجی مدل Speech جدید' : 'Add & Validate Speech Model') : (isFa ? 'افزودن و اعتبارسنجی مدل Transcription جدید' : 'Add & Validate Transcription Model')) + '</span></span></div>' +
              '<div class="field" style="margin-bottom:0.55rem;"><label>' + (isFa ? 'پروایدر فعال' : 'Active Provider') + '</label><div style="display:flex;flex-wrap:wrap;gap:6px;margin-top:4px;">' + pills + '</div></div>' +
              '<div class="field"><label>' + tUi('Model Name') + '</label>' +
                '<div style="display:flex;gap:6px;align-items:center;">' +
                  '<input id="dualTrModelInput" type="text" autocomplete="off" spellcheck="false" style="flex:1;" placeholder="' + escAttr(isSp ? 'e.g. fish-audio/s3-pro:free' : (isFa ? 'مثال: openai/whisper-large-v3' : 'e.g. openai/whisper-large-v3')) + '" />' +
                  '<button type="button" id="dualTrTestBtn" class="link-btn prov-test" style="white-space:nowrap;">' + tUi('Test') + '</button>' +
                  '<button type="button" id="dualTrValidateBtn" class="link-btn" style="white-space:nowrap;height:34px;min-width:84px;padding:0 16px;font-size:0.78rem;font-weight:700;display:inline-flex;align-items:center;justify-content:center;border-radius:8px;background:var(--accent);color:#060b14;border:none;cursor:pointer;">' + (isFa ? 'فعال‌سازی' : 'Active') + '</button>' +
                '</div>' +
              '</div>' +
              '<div class="models-box show" style="margin-top:0.5rem;">' +
                '<div class="m-head"><span class="m-title">' + (isFa ? 'لیست مدل‌های Transcription' : 'Available Transcription Models') + '</span>' +
                  '<div class="m-head-actions">' +
                    '<div class="m-search-wrap" id="dualTrMsWrap">' +
                      '<div class="m-search-bar" onclick="if(!document.getElementById(\'dualTrMsWrap\').classList.contains(\'open\'))togglePnSearchWrap(\'dualTrMsWrap\',\'dualTrSearch\')">' +
                        '<button type="button" class="m-search-btn" onclick="event.stopPropagation();togglePnSearchWrap(\'dualTrMsWrap\',\'dualTrSearch\')" aria-label="Search"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg></button>' +
                        '<input id="dualTrSearch" class="m-search-input" type="text" autocomplete="off" spellcheck="false" value="' + escAttr(loadSearchQuery) + '" placeholder="' + escAttr(tUi('Search loaded models…')) + '" />' +
                        '<button type="button" id="dualTrSearchClose" class="m-search-close-btn" title="×">✕</button>' +
                      '</div>' +
                    '</div>' +
                    '<button type="button" id="dualTrLoadBtn" class="link-btn prov-loadbtn"><svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/></svg><span>' + tUi('Load list') + '</span></button>' +
                  '</div>' +
                '</div>' +
                '<div id="dualTrChips" class="m-list" style="margin-top:.35rem;max-height:130px;overflow-y:auto;"></div>' +
              '</div>' +
            '</div>';

          addSec.querySelectorAll('.dual-tr-prov-pill').forEach(pill => {
            pill.onclick = () => {
              selPid = pill.dataset.pid;
              loadSearchQuery = '';
              renderAddSection();
            };
          });

          const renderChips = () => {
            const chips = document.getElementById('dualTrChips');
            if (!chips) return;
            const all = (window.PN_AUDIO_CACHE && window.PN_AUDIO_CACHE[selPid] || []).filter(x => x.kind === targetAudioKind);
            if (!all.length) {
              chips.innerHTML = '<span style="font-size:0.72rem;color:var(--text-dim);">' + (isFa ? 'روی Load list بزنید تا مدل‌ها بدون مصرف توکن دریافت شوند.' : 'Click Load list to fetch transcription models (zero token cost).') + '</span>';
              return;
            }
            const sq = loadSearchQuery.trim().toLowerCase();
            const list = sq ? all.filter(x => String(x.id || '').toLowerCase().includes(sq)) : all;
            const frag = document.createDocumentFragment();
            list.slice(0, 60).forEach(item => {
              const c = _buildAudioModelChip(selPid, item, picked => {
                const inp = document.getElementById('dualTrModelInput');
                if (inp) inp.value = picked;
              }, false);
              frag.appendChild(c);
            });
            chips.innerHTML = '';
            chips.appendChild(frag);
          };
          renderChips();

          const searchInp = document.getElementById('dualTrSearch');
          if (searchInp) {
            searchInp.oninput = () => {
              loadSearchQuery = searchInp.value || '';
              renderChips();
            };
            searchInp.onkeydown = e => {
              if (e.key === 'Escape') {
                e.stopPropagation();
                loadSearchQuery = '';
                clearPnSearchWrap('dualTrMsWrap', 'dualTrSearch', renderChips);
              }
            };
          }
          const searchClose = document.getElementById('dualTrSearchClose');
          if (searchClose) {
            searchClose.onclick = e => {
              e.stopPropagation();
              loadSearchQuery = '';
              clearPnSearchWrap('dualTrMsWrap', 'dualTrSearch', renderChips);
            };
          }

          const inp = document.getElementById('dualTrModelInput');
          if (inp) _bindModelDropInput(inp);

          const testBtn = document.getElementById('dualTrTestBtn');
          if (testBtn) {
            testBtn.onclick = () => {
              const model = (inp && inp.value.trim()) || ((_pnParseTranscription() || {}).model) || '';
              if (!model) {
                if (typeof showNativeNotify === 'function') showNativeNotify(isFa ? 'نام مدل را وارد کنید' : 'Enter a model name');
                return;
              }
              testBtn.disabled = true;
              testBtn.textContent = '…';
              fetch('/api/audio_models/test', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ prov_id: selPid, model }),
              }).then(r => r.json()).then(d => {
                testBtn.disabled = false;
                if (d && d.ok) {
                  testBtn.textContent = 'OK (' + d.kind + ')';
                  setTimeout(() => { if (testBtn) testBtn.textContent = tUi('Test'); }, 4000);
                } else {
                  testBtn.textContent = 'FAIL';
                  if (typeof showNativeNotify === 'function') showNativeNotify((d && d.error) || 'Test failed');
                  setTimeout(() => { if (testBtn) testBtn.textContent = tUi('Test'); }, 4000);
                }
              }).catch(() => {
                testBtn.disabled = false;
                testBtn.textContent = 'FAIL';
                setTimeout(() => { if (testBtn) testBtn.textContent = tUi('Test'); }, 4000);
              });
            };
          }

          const loadBtn = document.getElementById('dualTrLoadBtn');
          if (loadBtn) {
            loadBtn.onclick = () => {
              const chips = document.getElementById('dualTrChips');
              if (chips) chips.innerHTML = '<span style="font-size:0.72rem;color:var(--text-dim);">' + tUi('Loading…') + '</span>';
              fetch('/api/audio_models/list', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ prov_id: selPid, only_transcription: !isSp }),
              }).then(r => r.json()).then(d => {
                if (!d || !d.ok) {
                  if (chips) chips.innerHTML = '<span style="font-size:0.72rem;color:#f88;">' + escapeHtml((d && d.error) || 'Load failed') + '</span>';
                  return;
                }
                window.PN_AUDIO_CACHE = window.PN_AUDIO_CACHE || {};
                window.PN_AUDIO_CACHE[selPid] = Array.isArray(d.models) ? d.models : [];
                renderChips();
              }).catch(e => {
                if (chips) chips.innerHTML = '<span style="font-size:0.72rem;color:#f88;">' + escapeHtml(String(e)) + '</span>';
              });
            };
          }

          const valBtn = document.getElementById('dualTrValidateBtn');
          const doValidate = () => {
            const model = inp ? inp.value.trim() : '';
            if (!model) {
              if (typeof showNativeNotify === 'function') showNativeNotify(isFa ? 'نام مدل Transcription را وارد کنید' : 'Enter a transcription model name');
              return;
            }
            if (valBtn) { valBtn.disabled = true; valBtn.textContent = isFa ? 'در حال بررسی…' : 'Validating…'; }
            const ep = isSp ? '/api/audio_models/set_speech' : '/api/audio_models/add';
            const body = isSp ? { prov_id: selPid, model } : { prov_id: selPid, model, activate_if_transcription: true };
            fetch(ep, {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify(body),
            }).then(r => r.json()).then(d => {
              if (valBtn) { valBtn.disabled = false; valBtn.textContent = isFa ? 'فعال‌سازی' : 'Active'; }
              if (!d || !d.ok) {
                if (typeof showNativeNotify === 'function') {
                  showNativeNotify((d && d.error) || (isFa ? 'اعتبارسنجی مدل ناموفق بود' : 'Model validation failed'));
                }
                return;
              }
              window.AUDIO_STATE = {
                transcription_model: (d.transcription_model || '').trim(),
                speech_model: (d.speech_model || '').trim(),
                audio_models: Array.isArray(d.audio_models) ? d.audio_models : [],
              };
              if (d.voice_reenabled && typeof handleVoiceReenabledByTranscription === 'function') {
                handleVoiceReenabledByTranscription();
              }
              updateDualModelPickers();
              if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
              closeDualModelPicker();
              if (typeof showToast === 'function') showToast(isSp ? (isFa ? 'مدل Speech تأیید و فعال شد' : 'Speech model verified and activated') : (isFa ? 'مدل Transcription تأیید و فعال شد' : 'Transcription model verified and activated'));
            }).catch(() => {
              if (valBtn) { valBtn.disabled = false; valBtn.textContent = isFa ? 'فعال‌سازی' : 'Active'; }
            });
          };
          if (valBtn) valBtn.onclick = doValidate;
          if (inp) inp.addEventListener('keydown', e => { if (e.key === 'Enter') doValidate(); });
        };
        renderAddSection();
      }
    }
  }

  _dualPickerOutsideFn = e => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (typeof e.stopImmediatePropagation === 'function') e.stopImmediatePropagation();
      closeDualModelPicker();
    }
  };
  document.addEventListener('keydown', _dualPickerOutsideFn, true);
}

function handleVoiceDisabledByTranscription(msgEn, msgFa){
  const chk = document.getElementById('voiceAssistantToggle');
  if (chk) {
    chk.checked = false;
    if (typeof syncSwitchStatusLabels === 'function') syncSwitchStatusLabels(chk.closest('label'));
  }
  if (typeof syncVoiceAssistantStream === 'function') syncVoiceAssistantStream(false);
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const txt = isFa
    ? (msgFa || 'دستیار صوتی غیرفعال شد چون مدل Transcription غیرفعال یا حذف شد.')
    : (msgEn || 'Voice Assistant was disabled because the Transcription model was disabled or removed.');
  if (typeof showNativeNotify === 'function') showNativeNotify(txt);
}

function handleVoiceReenabledByTranscription(msgEn, msgFa){
  const chk = document.getElementById('voiceAssistantToggle');
  if (chk) {
    chk.checked = true;
    if (typeof syncSwitchStatusLabels === 'function') syncSwitchStatusLabels(chk.closest('label'));
  }
  if (typeof syncVoiceAssistantStream === 'function') syncVoiceAssistantStream(true);
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const txt = isFa
    ? (msgFa || 'دستیار صوتی به‌طور خودکار با مدل آنلاین Transcription دوباره فعال شد.')
    : (msgEn || 'Voice Assistant was re-enabled automatically with the online Transcription model.');
  if (typeof showNativeNotify === 'function') showNativeNotify(txt);
}

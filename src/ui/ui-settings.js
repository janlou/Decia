/* ========================================================
   ui-settings.js — Connection-test plumbing, settings save/load, theme/template/font/accent, proxy
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ---- Test-run plumbing: fetch timeout + button loading state ---- */
const TEST_TIMEOUT_MS=15000;
function fetchWithTimeout(url,opts){opts=opts||{};const ctrl=('AbortController'in window)?new AbortController():null;let timer=null;
if(ctrl){opts.signal=ctrl.signal;timer=setTimeout(()=>ctrl.abort('timeout'),TEST_TIMEOUT_MS);}
return fetch(url,opts).finally(()=>{if(timer)clearTimeout(timer);});}
function withTimeout(promise){return Promise.race([promise,new Promise((_,rej)=>setTimeout(()=>rej(new Error('timeout')),TEST_TIMEOUT_MS))]);}
function btnLoadStart(btn){btn.dataset.busy='1';btn.dataset.orig=btn.innerHTML;btn.disabled=true;btn.style.opacity='.75';btn.innerHTML='<svg viewBox="0 0 24 24" class="btn-spin" style="width:13px;height:13px;stroke:currentColor;fill:none;stroke-width:2.4;stroke-linecap:round;"><circle cx="12" cy="12" r="9" stroke-dasharray="42" stroke-dashoffset="20"/></svg><span lang-en>Testing…</span><span lang-fa>در حال اتصال…</span>';}
function btnLoadEnd(btn){btn.disabled=false;btn.style.opacity='';btn.innerHTML=btn.dataset.orig;delete btn.dataset.busy;}

/* Global test lock: only ONE connection test at a time */
let testBusy=false;
/* test lock works on the DYNAMIC uniform cards: every .prov-test button + panel test */
function allTestBtns(){return Array.from(document.querySelectorAll('.prov-test'));}
function lockTestUI(starter){
if(testBusy)return false;
testBusy=true;
if(starter)btnLoadStart(starter);
allTestBtns().forEach(b=>{if(b!==starter){b.dataset.other='1';b.disabled=true;b.style.opacity='.55';}});
return true;}
function unlockTestUI(starter){
testBusy=false;
if(starter)btnLoadEnd(starter);
allTestBtns().forEach(b=>{if(b!==starter&&b.dataset.other){delete b.dataset.other;b.disabled=false;b.style.opacity='';}});}
function notifyTestBusy(){const fa=document.body.getAttribute('data-lang')==='fa';showNativeNotify(fa?'یک تست اتصال در حال اجراست':'A connection test is already running');}
function connFail(provider,role,e){if(e&&(e.name==='AbortError'||(e instanceof Error&&e.message==='timeout'))){showNativeNotify(provider+' ('+role+') FAIL (408): Request timeout');}else{connNotifyNet(provider,role);}}

function collectCurrentSettingsObject() {
  if (CUR_CONFIG_PROV_ID && document.getElementById('provConfigOverlay')?.classList.contains('open')) {
    const curP = PSTATE.providers.find(x => x.id === CUR_CONFIG_PROV_ID);
    if (curP) {
      const dmInput = document.getElementById('pcm-dm');
      const lmInput = document.getElementById('pcm-lm');
      const hostInput = document.getElementById('pcm-host');
      const swdInput = document.getElementById('pcm-swd');
      const swlInput = document.getElementById('pcm-swl');
      const amInput = document.getElementById('pcm-am');
      const swaInput = document.getElementById('pcm-swa');
      if (dmInput) curP.decision_model = dmInput.value.trim();
      if (lmInput) curP.llm_model = lmInput.value.trim();
      if (amInput) curP.advisor_model = amInput.value.trim();
      if (hostInput) curP.host = hostInput.value.trim();
      if (swdInput) {
        if (swdInput.checked) {
          PSTATE.providers.forEach(o => { if (o.id !== curP.id) o.active_decision = false; });
          curP.active_decision = true;
        } else {
          curP.active_decision = false;
        }
      }
      if (swlInput) {
        if (swlInput.checked) {
          PSTATE.providers.forEach(o => { if (o.id !== curP.id) o.active_llm = false; });
          curP.active_llm = true;
        } else {
          curP.active_llm = false;
        }
      }
      if (swaInput) {
        if (swaInput.checked) {
          PSTATE.providers.forEach(o => { if (o.id !== curP.id) o.active_advisor = false; });
          curP.active_advisor = true;
        } else {
          curP.active_advisor = false;
        }
      }
    }
  }
  PSTATE.providers.forEach(p => {
    if (document.getElementById('ph-' + p.id)) p.host = gv('ph-' + p.id);
    if (document.getElementById('dm-' + p.id)) p.decision_model = gv('dm-' + p.id);
    if (document.getElementById('lm-' + p.id)) p.llm_model = gv('lm-' + p.id);
    p.key = '';
  });
  collectAllMcpFromDom();
  const railEl = document.getElementById('railRange');
  const retryEl = document.getElementById('retryRange');
  const expertSubEl = document.getElementById('expertSubstepsInput');
  const expertNetEl = document.getElementById('expertNetworkRetriesInput');
  const expertDelayEl = document.getElementById('expertNetworkDelayInput');
  const advMaxEl = document.getElementById('advisorMaxUsesInput');
  const diffAutoEl = document.getElementById('diffAutoApplyToggle');
  const panEl = document.getElementById('panToggle');
  const proxyToggleEl = document.getElementById('proxyToggle');
  const proxyProtocolEl = document.getElementById('proxyProtocol');
  const proxyHostEl = document.getElementById('proxyHost');
  const proxyPortEl = document.getElementById('proxyPort');

  return {
    providers: PSTATE.providers,
    mcp_servers: MCP_SERVERS,
    proxy: {
      enabled: proxyToggleEl ? proxyToggleEl.checked : false,
      protocol: proxyProtocolEl ? proxyProtocolEl.value : 'http',
      host: proxyHostEl ? proxyHostEl.value.trim() : '',
      port: proxyPortEl && proxyPortEl.value ? parseInt(proxyPortEl.value, 10) : null
    },
    chat_minimap_lines: parseInt(railEl ? railEl.value : 10, 10) || 10,
    agent_retries: parseInt(retryEl ? retryEl.value : 2, 10),
    agent_gate: (LAST_SAVED_SETTINGS && LAST_SAVED_SETTINGS.agent_gate != null) ? LAST_SAVED_SETTINGS.agent_gate : 75,
    expert_substeps: expertSubEl ? (parseInt(expertSubEl.value, 10) || 35) : 35,
    expert_network_retries: Math.max(3, parseInt(expertNetEl ? expertNetEl.value : 10, 10) || 10),
    expert_network_delay: Math.max(1, parseInt(expertDelayEl ? expertDelayEl.value : 2, 10) || 2),
    advisor_max_uses: Math.min(10, Math.max(1, parseInt(advMaxEl ? advMaxEl.value : 3, 10) || 3)),
    subagents_enabled: (document.getElementById('subagentsToggle') ? document.getElementById('subagentsToggle').checked : false),
    agent_preclear_skip: false,
    diff_auto_apply: diffAutoEl ? diffAutoEl.checked : true,
    multi_provider_fallback: (document.getElementById('multiProviderFallbackToggle') ? document.getElementById('multiProviderFallbackToggle').checked : false),
    web_search_enabled: (document.getElementById('webSearchToggle') ? document.getElementById('webSearchToggle').checked : true),
    web_fetch_enabled: (document.getElementById('webFetchToggle') ? document.getElementById('webFetchToggle').checked : true),
    semantic_indexing_enabled: (document.getElementById('semanticIndexingToggle') ? document.getElementById('semanticIndexingToggle').checked : true),
    semantic_search_enabled: (document.getElementById('vectorSemanticToggle') ? document.getElementById('vectorSemanticToggle').checked : false),
    voice_assistant_enabled: (document.getElementById('voiceAssistantToggle') ? document.getElementById('voiceAssistantToggle').checked : false),
    voice_intent_threshold: (() => { const el = document.getElementById('voiceIntentThresholdRange'); const v = el ? parseFloat(el.value) : 0.5; return (!isNaN(v) && v >= 0.05 && v <= 0.99) ? Math.round(v * 100) / 100 : 0.5; })(),
    structural_symbol_search_enabled: (document.getElementById('structuralSearchToggle') ? document.getElementById('structuralSearchToggle').checked : true),
    auto_healing_enabled: true,
    browser_automation_enabled: (document.getElementById('browserAutomationToggle') ? document.getElementById('browserAutomationToggle').checked : false),
    prevent_sleep: (document.getElementById('preventSleepToggle') ? document.getElementById('preventSleepToggle').checked : false),
    keep_in_tray: (document.getElementById('keepInTrayToggle') ? document.getElementById('keepInTrayToggle').checked : false),
    auto_update_enabled: (document.getElementById('autoUpdateToggle') ? document.getElementById('autoUpdateToggle').checked : false),
    touch_pan: panEl ? panEl.checked : true,
    thinking_effort: (document.getElementById('chatEffortSelect') ? document.getElementById('chatEffortSelect').value : 'medium'),
    auto_naming_model: (document.getElementById('autoNamingModelSelect') ? document.getElementById('autoNamingModelSelect').value : ''),
    desktop_notifications: pendingNotifEnabled,
    notification_sound: pendingNotifSound,
    notification_volume: pendingNotifVolume,
    voice_widget_enabled: pendingVoiceWidgetEnabled,
    voice_sound_volume: pendingVoiceVolume,
    lang: pendingLang,
    accent: pendingAccent,
    theme: pendingTheme,
    font_size: pendingFontSize,
    ui_template: pendingUiTemplate,
    reduced_motion: reducedMotionEnabled,
    auto_collapse_details: true,
    auto_retry_rate_limit: autoRetryRateLimitEnabled
  };
}

let _autoSaveTimer = null;
function autoSaveSettings(immediate = false) {
  if (_autoSaveTimer) {
    clearTimeout(_autoSaveTimer);
    _autoSaveTimer = null;
  }
  if (immediate) {
    persistCurrentSettingsSilently();
  } else {
    _autoSaveTimer = setTimeout(() => {
      _autoSaveTimer = null;
      persistCurrentSettingsSilently();
    }, 300);
  }
}

function initSettingsAutoSave() {
  const modalEl = document.getElementById('modal');
  if (!modalEl || modalEl.dataset.autoSaveInit === '1') return;
  modalEl.dataset.autoSaveInit = '1';
  modalEl.addEventListener('change', () => {
    autoSaveSettings(true);
  });
  modalEl.addEventListener('input', () => {
    autoSaveSettings(false);
  });
}

let _settingsSaveInFlight = null;
function persistCurrentSettingsSilently(onSuccess) {
  const s = collectCurrentSettingsObject();
  const p = fetch('/api/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(s)
  })
  .then(r => {
    if (r.ok) {
      LAST_SAVED_SETTINGS = JSON.parse(JSON.stringify(s));
      savedAccent = pendingAccent;
      savedTheme = pendingTheme;
      savedNotifEnabled = pendingNotifEnabled;
      savedNotifSound = pendingNotifSound;
      savedNotifVolume = pendingNotifVolume;
      savedVoiceWidgetEnabled = pendingVoiceWidgetEnabled;
      savedVoiceVolume = pendingVoiceVolume;
      try{
        localStorage.setItem('decia_notifications', savedNotifEnabled ? '1' : '0');
        localStorage.setItem('decia_notif_sound', savedNotifSound ? '1' : '0');
        localStorage.setItem('decia_notif_volume', String(savedNotifVolume));
        localStorage.setItem('decia_voice_widget', savedVoiceWidgetEnabled ? '1' : '0');
        localStorage.setItem('decia_voice_volume', String(savedVoiceVolume));
      }catch(e){}
      if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
      if (typeof refreshCtx === 'function') refreshCtx();
      if (typeof onSuccess === 'function') onSuccess();
    }
  })
  .catch(() => {})
  .finally(() => {
    if (_settingsSaveInFlight === p) _settingsSaveInFlight = null;
  });
  _settingsSaveInFlight = p;
  return p;
}

async function flushPendingSettingsSave() {
  if (_autoSaveTimer) {
    clearTimeout(_autoSaveTimer);
    _autoSaveTimer = null;
    await persistCurrentSettingsSilently();
  } else if (_settingsSaveInFlight) {
    await _settingsSaveInFlight;
  }
}

function saveSettings(){
  const s = collectCurrentSettingsObject();
  fetch('/api/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(s)
  }).then(r => {
    if (r.ok) {
      applyLang(pendingLang);
      showNativeNotify('Settings saved');
      savedAccent = pendingAccent;
      savedTheme = pendingTheme;
      savedNotifEnabled = pendingNotifEnabled;
      savedNotifSound = pendingNotifSound;
      savedNotifVolume = pendingNotifVolume;
      savedVoiceWidgetEnabled = pendingVoiceWidgetEnabled;
      savedVoiceVolume = pendingVoiceVolume;
      try{
        localStorage.setItem('decia_notifications', savedNotifEnabled ? '1' : '0');
        localStorage.setItem('decia_notif_sound', savedNotifSound ? '1' : '0');
        localStorage.setItem('decia_notif_volume', String(savedNotifVolume));
        localStorage.setItem('decia_voice_widget', savedVoiceWidgetEnabled ? '1' : '0');
        localStorage.setItem('decia_voice_volume', String(savedVoiceVolume));
      }catch(e){}
      LAST_SAVED_SETTINGS = JSON.parse(JSON.stringify(s));
      if (s.proxy && !s.proxy.enabled) {
        PROXY_ERROR_ACTIVE = false;
        const alertEl = document.getElementById('proxyErrorAlert');
        if (alertEl) alertEl.style.display = 'none';
      }
      if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
      if (typeof refreshCtx === 'function') refreshCtx();
      setTimeout(refreshCtx, 300);
      setTimeout(checkProxyStatus, 400);
      closeModal();
    } else {
      showNativeNotify('Save failed (' + r.status + ')');
    }
  }).catch(e => showNativeNotify('Save error: ' + e.message));
}

/* Restore persisted settings + language on page load / refresh */
/* ---- Theme Mode (Dark / Light / System auto-detect) ---- */
let savedTheme = 'system', pendingTheme = 'system';
try {
  const sysThemeMedia = window.matchMedia('(prefers-color-scheme: dark)');
  sysThemeMedia.addEventListener('change', () => {
    if (pendingTheme === 'system') {
      applyTheme('system');
    }
  });
} catch(e) {}

function resolveTheme(th) {
  if (th === 'system') {
    return (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches) ? 'dark' : 'light';
  }
  return (th === 'light') ? 'light' : 'dark';
}

function applyTheme(th) {
  const norm = (th === 'light' || th === 'dark') ? th : 'system';
  const resolved = resolveTheme(norm);
  document.documentElement.setAttribute('data-theme', resolved);
  try { localStorage.setItem('decia_theme', norm); } catch (_) {}
  if (typeof applyAccent === 'function') applyAccent(pendingAccent || savedAccent || 'green');
  if (typeof renderSwatches === 'function') renderSwatches();
  try {
    fetch('/api/window/theme', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ theme: resolved })
    }).catch(() => {});
  } catch(e) {}
}

function setTheme(th) {
  pendingTheme = th;
  savedTheme = th;
  applyTheme(th);
  updateThemePickerUI(th);
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
}

function updateThemePickerUI(th) {
  const darkBtn = document.getElementById('btnThemeDark');
  const lightBtn = document.getElementById('btnThemeLight');
  const sysBtn = document.getElementById('btnThemeSystem');
  if (darkBtn) darkBtn.classList.toggle('active', th === 'dark');
  if (lightBtn) lightBtn.classList.toggle('active', th === 'light');
  if (sysBtn) sysBtn.classList.toggle('active', th === 'system');
}

let savedFontSize = 'default', pendingFontSize = 'default';
let savedUiTemplate = 'glass', pendingUiTemplate = 'glass';
let reducedMotionEnabled = false;
let autoCollapseDetailsEnabled = true;
let autoRetryRateLimitEnabled = true;

function applyUiTemplate(tpl) {
  const v = (tpl === 'classic' || tpl === 'liquid') ? tpl : 'glass';
  if (v === 'glass' || v === 'liquid') {
    document.documentElement.setAttribute('data-ui-template', v);
  } else {
    document.documentElement.removeAttribute('data-ui-template');
  }
  try { localStorage.setItem('decia_ui_template', v); } catch (_) {}
  if (typeof syncGlassEffects === 'function') syncGlassEffects();
  if (typeof syncLiquidEffects === 'function') syncLiquidEffects();
}

function updateTemplatePickerUI(tpl) {
  const v = (tpl === 'classic' || tpl === 'liquid') ? tpl : 'glass';
  const cBtn = document.getElementById('btnTemplateClassic');
  const gBtn = document.getElementById('btnTemplateGlass');
  const lBtn = document.getElementById('btnTemplateLiquid');
  if (cBtn) cBtn.classList.toggle('active', v === 'classic');
  if (gBtn) gBtn.classList.toggle('active', v === 'glass');
  if (lBtn) lBtn.classList.toggle('active', v === 'liquid');
}

function setUiTemplate(tpl) {
  const v = (tpl === 'classic' || tpl === 'liquid') ? tpl : 'glass';
  pendingUiTemplate = v;
  savedUiTemplate = v;
  applyUiTemplate(v);
  updateTemplatePickerUI(v);
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
}

try {
  const _initTpl = localStorage.getItem('decia_ui_template');
  if (_initTpl === 'classic' || _initTpl === 'liquid') {
    savedUiTemplate = pendingUiTemplate = _initTpl;
    applyUiTemplate(_initTpl);
    updateTemplatePickerUI(_initTpl);
  } else {
    savedUiTemplate = pendingUiTemplate = 'glass';
    applyUiTemplate('glass');
    updateTemplatePickerUI('glass');
  }
} catch (_) {
  applyUiTemplate('glass');
}

function applyFontSize(sz) {
  const v = (sz === 'small' || sz === 'large') ? sz : 'default';
  if (v === 'default') {
    document.documentElement.removeAttribute('data-font-size');
  } else {
    document.documentElement.setAttribute('data-font-size', v);
  }
}

function updateFontSizePickerUI(sz) {
  const v = (sz === 'small' || sz === 'large') ? sz : 'default';
  const sBtn = document.getElementById('btnFontSmall');
  const dBtn = document.getElementById('btnFontDefault');
  const lBtn = document.getElementById('btnFontLarge');
  if (sBtn) sBtn.classList.toggle('active', v === 'small');
  if (dBtn) dBtn.classList.toggle('active', v === 'default');
  if (lBtn) lBtn.classList.toggle('active', v === 'large');
}

function setFontSize(sz) {
  const v = (sz === 'small' || sz === 'large') ? sz : 'default';
  pendingFontSize = v;
  savedFontSize = v;
  applyFontSize(v);
  updateFontSizePickerUI(v);
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
}

function applyReducedMotion(on) {
  reducedMotionEnabled = !!on;
  if (reducedMotionEnabled) {
    document.documentElement.setAttribute('data-reduced-motion', '1');
  } else {
    document.documentElement.removeAttribute('data-reduced-motion');
  }
  if (typeof syncGlassEffects === 'function') syncGlassEffects();
  if (typeof syncLiquidEffects === 'function') syncLiquidEffects();
}

/* ---- accent theme presets: each swatch LIVE-recolors every accent-driven
   surface (Decia title, divider, send button, switches, hovers, rings, tips).
   The preview sticks ONLY after Save; Close snaps back to the saved one ---- */
const ACCENTS={
 green:{a:'#7ee787',b:'#58a6ff',p:'#eaffef',la:'#15803d',lb:'#0284c7',lp:'#dcfce7',en:'Green',fa:'سبز'},
 teal:{a:'#5eead4',b:'#38bdf8',p:'#e6fffb',la:'#0f766e',lb:'#0369a1',lp:'#ccfbf1',en:'Teal',fa:'فیروزه‌ای'},
 amber:{a:'#fbbf24',b:'#fb923c',p:'#fff1d9',la:'#b45309',lb:'#d97706',lp:'#fef3c7',en:'Amber',fa:'کهربایی'},
 gold:{a:'#ffd166',b:'#ef476f',p:'#ffeccb',la:'#b45309',lb:'#be123c',lp:'#fef3c7',en:'Gold-Red',fa:'طلایی-سرخ'},
 coral:{a:'#f87171',b:'#fb923c',p:'#ffe9e6',la:'#dc2626',lb:'#c2410c',lp:'#fee2e2',en:'Coral',fa:'مرجانی'},
 red:{a:'#ef4444',b:'#ff9d7a',p:'#ffe2e2',la:'#b91c1c',lb:'#dc2626',lp:'#fee2e2',en:'Red',fa:'سرخ'},
 blue:{a:'#60a5fa',b:'#818cf8',p:'#e0f2fe',la:'#2563eb',lb:'#4f46e5',lp:'#dbeafe',en:'Blue',fa:'آبی'},
 slate:{a:'#94a3b8',b:'#cbd5e1',p:'#f1f5f9',la:'#475569',lb:'#64748b',lp:'#e2e8f0',en:'Silver',fa:'نقره‌ای'},
 violet:{a:'#c084fc',b:'#f0abfc',p:'#f3e8ff',la:'#7e22ce',lb:'#9333ea',lp:'#f3e8ff',en:'Violet',fa:'بنفش'},
 pink:{a:'#f472b6',b:'#c084fc',p:'#ffe4f1',la:'#be185d',lb:'#7e22ce',lp:'#fce7f3',en:'Pink',fa:'صورتی'}
};
let savedAccent='green',pendingAccent='green';
function applyAccent(id){
 const A=ACCENTS[id]||ACCENTS.green;
 const isLight=document.documentElement.getAttribute('data-theme')==='light';
 const st=document.documentElement.style;
 st.setProperty('--accent',isLight?A.la:A.a);
 st.setProperty('--accent2',isLight?A.lb:A.b);
 st.setProperty('--accent-peak',isLight?A.lp:A.p);
}
function renderSwatches(){
 const w=document.getElementById('accentSwatches');if(!w)return;
 const isLight=document.documentElement.getAttribute('data-theme')==='light';
 w.innerHTML='';
 Object.keys(ACCENTS).forEach(id=>{
 const A=ACCENTS[id];
 const b=document.createElement('button');
 b.className='accent-sw'+(id===pendingAccent?' sel':'');
 const c1=isLight?A.la:A.a, c2=isLight?A.lb:A.b;
 b.style.background='radial-gradient(circle at 30% 30%,'+c1+' 0%,'+c2+' 135%)';
 b.dataset.tipEn=A.en;b.dataset.tipFa=A.fa;
 b.setAttribute('data-tip-en',A.en);
 b.setAttribute('data-tip-fa',A.fa);
 b.setAttribute('aria-label',A.en);
 b.onclick=()=>{pendingAccent=id;savedAccent=id;applyAccent(id);renderSwatches();if(typeof autoSaveSettings==='function')autoSaveSettings(true);};
 w.appendChild(b);
 });
}
renderSwatches();

let LAST_SAVED_SETTINGS=null;

function applySettingsData(s){
if(!s)return;
{
  const sel=document.getElementById('chatEffortSelect');
  if(sel){
    sel.value = s.thinking_effort || 'medium';
    adjustEffortSelectWidth(sel);
  }
}
LAST_SAVED_SETTINGS=s;
savedTheme = pendingTheme = (s.theme === 'light' || s.theme === 'dark') ? s.theme : 'system';
applyTheme(savedTheme);
updateThemePickerUI(savedTheme);
savedUiTemplate = pendingUiTemplate = (s.ui_template === 'classic' || s.ui_template === 'liquid') ? s.ui_template : 'glass';
applyUiTemplate(savedUiTemplate);
updateTemplatePickerUI(savedUiTemplate);
/* providers: prefer the uniform list; fall back to a legacy migration */
if(Array.isArray(s.providers)&&s.providers.length){
PSTATE.providers=s.providers.map(p=>({id:p.id,name:(p.name||'').trim(),key:'',host:p.host||p.decision_host||'',decision_model:p.decision_model||'',llm_model:p.llm_model||'',backup_llm_models:Array.isArray(p.backup_llm_models)?p.backup_llm_models.map(x=>String(x||'').trim()).filter(Boolean).slice(0,20):[],advisor_model:p.advisor_model||'',active_decision:!!p.active_decision,active_llm:!!p.active_llm,active_advisor:!!p.active_advisor,key_set:!!p.key_set}));
}else{
PSTATE.providers=[];
if((s.qwen_api_key||'')||(s.qwen_host||''))PSTATE.providers.push({id:'alibaba-qwen',key:'',host:s.qwen_host||'',decision_model:'',llm_model:'',active_decision:!!(s.qwen_api_key||''),active_llm:false,key_set:false});
if(s.openrouter_api_key||'')PSTATE.providers.push({id:'openrouter',key:'',host:'',decision_model:s.openrouter_jev_model||'',llm_model:s.openrouter_llm_model||'',active_decision:!PSTATE.providers.some(p=>p.active_decision),active_llm:true,key_set:false});
if(s.lmstudio_host||'')PSTATE.providers.push({id:'lmstudio',key:'',host:s.lmstudio_host,decision_model:'',llm_model:'',active_decision:false,active_llm:!PSTATE.providers.some(p=>p.active_llm),key_set:false});
}
renderProviders();
if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
window.AUDIO_STATE = {
  transcription_model: (s.transcription_model || '').trim(),
  speech_model: (s.speech_model || '').trim(),
  audio_models: Array.isArray(s.audio_models) ? s.audio_models : [],
};
const _spSpd = parseFloat(s.speech_speed);
window.SPEECH_SPEED = Number.isFinite(_spSpd) ? Math.min(3, Math.max(1, _spSpd)) : 1;
updateAutoNamingDropdown(s.auto_naming_model);
if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
const rl=parseInt(s.chat_minimap_lines ?? s.rail_lines,10);
setRailMax((rl>=5&&rl<=15)?rl:10);
const ar=parseInt(s.agent_retries,10);
const arv=(!isNaN(ar)&&ar>=0&&ar<=5)?ar:2;
const rr=document.getElementById('retryRange');if(rr)rr.value=arv;
const rrv=document.getElementById('retryRangeVal');if(rrv)rrv.textContent=arv;
const vit=parseFloat(s.voice_intent_threshold);
const vitv=(!isNaN(vit)&&vit>=0.05&&vit<=0.99)?vit:0.5;
const vitEl=document.getElementById('voiceIntentThresholdRange');if(vitEl)vitEl.value=vitv;
const vitvEl=document.getElementById('voiceIntentThresholdVal');if(vitvEl)vitvEl.textContent=vitv.toFixed(2);
const es=parseInt(s.expert_substeps,10);
const esv=(!isNaN(es)&&es>=1&&es<=30)?es:10;
const esEl=document.getElementById('expertSubstepsInput');
if(esEl)esEl.value=esv;
const enr=parseInt(s.expert_network_retries,10);
const enrv=(!isNaN(enr)&&enr>=3&&enr<=50)?enr:10;
const enrEl=document.getElementById('expertNetworkRetriesInput');
if(enrEl)enrEl.value=enrv;
const end=parseInt(s.expert_network_delay,10);
const endv=(!isNaN(end)&&end>=1&&end<=60)?end:2;
const endEl=document.getElementById('expertNetworkDelayInput');
if(endEl)endEl.value=endv;
const amu=parseInt(s.advisor_max_uses,10);
const amuv=(!isNaN(amu)&&amu>=1&&amu<=10)?amu:3;
const amuEl=document.getElementById('advisorMaxUsesInput');
if(amuEl)amuEl.value=amuv;
const subChk=document.getElementById('subagentsToggle');
if(subChk)subChk.checked=!!s.subagents_enabled;
const daChk=document.getElementById('diffAutoApplyToggle');
if(daChk)daChk.checked=(s.diff_auto_apply==null)?true:!!s.diff_auto_apply;
const mpfChk=document.getElementById('multiProviderFallbackToggle');
if(mpfChk)mpfChk.checked=(s.multi_provider_fallback==null)?false:!!s.multi_provider_fallback;
const wsChk=document.getElementById('webSearchToggle');
const wfChk=document.getElementById('webFetchToggle');
if(wfChk)wfChk.checked=(s.web_fetch_enabled==null)?true:!!s.web_fetch_enabled;
const siChk=document.getElementById('semanticIndexingToggle');
if(siChk)siChk.checked=(s.semantic_indexing_enabled==null)?true:!!s.semantic_indexing_enabled;
const vsChk=document.getElementById('vectorSemanticToggle');
if(vsChk)vsChk.checked=!!s.semantic_search_enabled;
const vaChk=document.getElementById('voiceAssistantToggle');
if(vaChk){vaChk.checked=!!s.voice_assistant_enabled;syncSwitchStatusLabels(vaChk.closest('label'));}
if(typeof syncVoiceAssistantStream==='function') syncVoiceAssistantStream(!!s.voice_assistant_enabled);
const ssChk=document.getElementById('structuralSearchToggle');
if(ssChk)ssChk.checked=(s.structural_symbol_search_enabled==null)?true:!!s.structural_symbol_search_enabled;
const baChk=document.getElementById('browserAutomationToggle');
let baVal = (s.browser_automation_enabled==null) ? false : !!s.browser_automation_enabled;
let wsVal = (s.web_search_enabled==null) ? true : !!s.web_search_enabled;
if(baChk) baChk.checked = baVal;
if(wsChk) wsChk.checked = wsVal;
updateBrowserTabVisibility(baVal);
const psChk=document.getElementById('preventSleepToggle');
const auChk=document.getElementById('autoUpdateToggle');
if(auChk){auChk.checked=!!s.auto_update_enabled;syncSwitchStatusLabels(auChk.closest('label'));}
if(psChk) psChk.checked = (s.prevent_sleep==null)?false:!!s.prevent_sleep;
const kitChk=document.getElementById('keepInTrayToggle');
const isDesk = isDesktopApp();
if(kitChk){
  kitChk.checked = (s.keep_in_tray==null)?false:!!s.keep_in_tray;
  if(!isDesk){
    kitChk.disabled = true;
    const kitLbl = document.getElementById('keepInTrayLabel');
    if(kitLbl){ kitLbl.style.opacity = '0.5'; kitLbl.style.cursor = 'not-allowed'; }
    const note = document.getElementById('trayDesktopOnlyNote');
    if(note) note.style.display = 'block';
  }
}
if(s.lang){applyLang(s.lang);}
panEnabled=(s.touch_pan==null)?true:!!s.touch_pan;
const pt=document.getElementById('panToggle');if(pt)pt.checked=panEnabled;
document.querySelectorAll('#sessList .sess-row').forEach(r=>{r.draggable=!panEnabled;});
savedFontSize=pendingFontSize=(s.font_size==='small'||s.font_size==='large')?s.font_size:'default';
applyFontSize(savedFontSize);
updateFontSizePickerUI(savedFontSize);
applyReducedMotion(s.reduced_motion===true);
const rmt=document.getElementById('reducedMotionToggle');if(rmt)rmt.checked=reducedMotionEnabled;
autoCollapseDetailsEnabled=true;
autoRetryRateLimitEnabled=(s.auto_retry_rate_limit==null)?true:!!s.auto_retry_rate_limit;
const arlt=document.getElementById('autoRetryRateLimitToggle');if(arlt)arlt.checked=autoRetryRateLimitEnabled;
savedAccent=pendingAccent=(s.accent&&ACCENTS[s.accent])?s.accent:'green';
applyAccent(savedAccent);
renderSwatches();
if(s.desktop_notifications !== undefined && s.desktop_notifications !== null){
  savedNotifEnabled = pendingNotifEnabled = !!s.desktop_notifications;
}
if(s.notification_sound !== undefined && s.notification_sound !== null){
  savedNotifSound = pendingNotifSound = !!s.notification_sound;
}
if(s.notification_volume !== undefined && s.notification_volume !== null){
  savedNotifVolume = pendingNotifVolume = Math.max(10, Math.min(100, parseInt(s.notification_volume, 10) || 70));
}
if(s.voice_widget_enabled !== undefined && s.voice_widget_enabled !== null){
  savedVoiceWidgetEnabled = pendingVoiceWidgetEnabled = !!s.voice_widget_enabled;
}else{
  savedVoiceWidgetEnabled = pendingVoiceWidgetEnabled = true;
}
if(s.voice_sound_volume !== undefined && s.voice_sound_volume !== null){
  savedVoiceVolume = pendingVoiceVolume = Math.max(10, Math.min(100, parseInt(s.voice_sound_volume, 10) || 70));
}
if (typeof syncSwitchStatusLabels === 'function') syncSwitchStatusLabels();
if(typeof syncNotifUI==='function') syncNotifUI();
setAccessLevel(s.access_level || 'ask', false);
if(Array.isArray(s.mcp_servers)){
  MCP_SERVERS=s.mcp_servers;
}else{
  MCP_SERVERS=[];
}
renderMcpServers();
const proxyConf = s.proxy || {
  enabled: s.proxy_enabled,
  protocol: s.proxy_protocol,
  host: s.proxy_host,
  port: s.proxy_port
};
const pToggle = document.getElementById('proxyToggle');
if(pToggle){
  pToggle.checked = !!proxyConf.enabled;
  toggleProxyUI(pToggle.checked);
}
const pProto = document.getElementById('proxyProtocol');
if(pProto) pProto.value = proxyConf.protocol || 'http';
const pHost = document.getElementById('proxyHost');
if(pHost) pHost.value = proxyConf.host || '';
const pPort = document.getElementById('proxyPort');
if(pPort) pPort.value = (proxyConf.port !== undefined && proxyConf.port !== null) ? proxyConf.port : '';
try { checkProxyStatus(); } catch(e){}
}

/* ===== Network Proxy Management & Health Checking ===== */
let PROXY_ERROR_ACTIVE = false;
let proxyCheckInFlight = false;

function toggleProxyUI(checked) {
  const box = document.getElementById('proxyConfigBox');
  if(box) {
    box.style.opacity = checked ? '1' : '0.45';
    box.style.pointerEvents = checked ? 'auto' : 'none';
  }
  const proto = document.getElementById('proxyProtocol');
  const host = document.getElementById('proxyHost');
  const port = document.getElementById('proxyPort');
  const testBtn = document.getElementById('btnTestProxy');
  if(proto) proto.disabled = !checked;
  if(host) host.disabled = !checked;
  if(port) port.disabled = !checked;
  if(testBtn) testBtn.disabled = !checked;
}

function testProxyConnection() {
  const btn = document.getElementById('btnTestProxy');
  const stText = document.getElementById('proxyTestStatusText');
  const proto = document.getElementById('proxyProtocol').value;
  const host = document.getElementById('proxyHost').value.trim();
  const port = parseInt(document.getElementById('proxyPort').value, 10);
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  if(!host || !port) {
    if(stText) stText.innerHTML = '<span style="color:#ef4444;">' + tUi('Host and port required') + '</span>';
    return;
  }

  if(btn) btn.disabled = true;
  if(stText) stText.innerHTML = '<span style="color:var(--text-dim);">' + tUi('Testing connection…') + '</span>';

  fetch('/api/proxy/test', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ protocol: proto, host: host, port: port })
  })
  .then(r => r.json())
  .then(j => {
    if(j.ok) {
      if(stText) stText.innerHTML = '<span style="color:#10b981;font-weight:600;display:inline-flex;align-items:center;gap:4px;">' + checkIconSvg(13) + '<span>' + tUi('Connection successful') + '</span></span>';
    } else {
      if(stText) stText.innerHTML = '<span style="color:#ef4444;font-weight:600;">✗ ' + tUi('Failed: ') + escapeHtml(j.error || 'Connection failed') + '</span>';
    }
  })
  .catch(err => {
    if(stText) stText.innerHTML = '<span style="color:#ef4444;font-weight:600;">✗ ' + escapeHtml(err.message) + '</span>';
  })
  .finally(() => {
    if(btn) btn.disabled = false;
  });
}

function checkProxyStatus() {
  if (proxyCheckInFlight) return;
  proxyCheckInFlight = true;
  fetch('/api/proxy/status', { cache: 'no-store' })
    .then(r => r.ok ? r.json() : null)
    .then(data => {
      const alertEl = document.getElementById('proxyErrorAlert');
      if (!data) return;

      if (data.enabled && !data.connected) {
        PROXY_ERROR_ACTIVE = true;
        if (alertEl) alertEl.style.display = 'flex';
      } else {
        PROXY_ERROR_ACTIVE = false;
        if (alertEl) alertEl.style.display = 'none';
      }
    })
    .catch(() => {})
    .finally(() => {
      proxyCheckInFlight = false;
    });
}

function handleProxyAlertClick(e) {
  if (e) e.stopPropagation();
  openModal();
}

setInterval(checkProxyStatus, 4000);
setTimeout(checkProxyStatus, 300);
setTimeout(checkProxyStatus, 1500);

function reloadSettingsFromBackend(){
fetch('/api/settings',{cache:'no-store'}).then(r=>r.ok?r.json():null).then(s=>{if(s)applySettingsData(s);}).catch(()=>{});
}
reloadSettingsFromBackend();

/* ===== Sessions: local persistent conversation threads =====
   A session is BORN WITH ITS FIRST MESSAGE (lazy): "+ New" only resets the
   page — nothing is registered until the user actually sends something.
   The ⋯ menu on each row carries rename/archive; active sessions can be
   grouped into folders by drag & drop; archived threads live collapsed
   below and are purged by the backend after 30 days. */
let SESS={id:null};
let SESS_BUSY=false;
function sessSave(){try{localStorage.setItem('decia_session',SESS.id||'');}catch(e){}}

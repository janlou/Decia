/* ========================================================
   ui-providers.js — Provider registry/cards, provider config modal, picker, connection tests, key modal
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== Uniform provider structure (current & future providers) =====
   PSTATE.providers mirrors the Rust ProviderCfg list; each card holds a
   decision section and an LLM section — every switch is EXCLUSIVE:
   activating one deactivates every other provider's same-role switch */
const PROVIDER_REGISTRY={
 'openrouter':{name:'OpenRouter',desc:'One key — decision endpoint + free LLMs',hasEndpoint:false,models:true},
 'opencode':{name:'OpenCode (Zen)',desc:'OpenCode Console personal API key (opencode.ai/console)',hasEndpoint:true,defaultEndpoint:'https://opencode.ai/zen/v1',models:true},
 'gemini':{name:'Google Gemini',desc:'Google AI Studio API Key (Free Tier + Gemini 2.5)',hasEndpoint:false,models:true},
 'groq':{name:'Groq',desc:'Ultra-fast inference API Key (Free Tier available)',hasEndpoint:false,models:true},
 'cerebras':{name:'Cerebras',desc:'High-speed Wafer-Scale API Key (Free Tier available)',hasEndpoint:false,models:true},
 'deepseek':{name:'DeepSeek',desc:'DeepSeek Chat & Reasoner API Key',hasEndpoint:false,models:true},
 'mistral':{name:'Mistral AI',desc:'Mistral & Codestral API Key',hasEndpoint:false,models:true},
 'openai':{name:'OpenAI',desc:'Official OpenAI API Key (GPT-4.1, o4-mini)',hasEndpoint:false,models:true},
 'xai':{name:'xAI (Grok)',desc:'Official xAI Grok API Key',hasEndpoint:false,models:true},
 'alibaba-qwen':{name:'Alibaba (Qwen)',desc:'DashScope-compatible decision + LLM endpoint',hasEndpoint:true,defaultEndpoint:'https://dashscope-intl.aliyuncs.com/compatible-mode/v1',models:true},
 'ollama':{name:'Ollama (Local)',desc:'Local Ollama OpenAI-compatible server',hasEndpoint:true,noKey:true,defaultEndpoint:'http://127.0.0.1:11434/v1',models:true},
 'lmstudio':{name:'LM Studio',desc:'Local LLM & Decision (OpenAI-compatible)',hasEndpoint:true,noKey:true,defaultEndpoint:'http://127.0.0.1:1234',models:true},
 'custom-openai':{name:'Custom OpenAI-Compatible',desc:'Any custom Base URL + optional API key',hasEndpoint:true,optionalKey:true,defaultEndpoint:'https://api.example.com/v1',models:true},
};
let PSTATE={providers:[]};
let PROV_MODELS_CACHE={};
let PROV_LAST_FOCUSED={};

function _getGlobalPrimaryLlmInfo(){
  if (!PSTATE || !Array.isArray(PSTATE.providers)) return null;
  const p = PSTATE.providers.find(x => x.active_llm && (x.llm_model || '').trim())
    || PSTATE.providers.find(x => x.active_llm)
    || null;
  if (!p) return null;
  const model = (p.llm_model || '').trim();
  if (!model) return null;
  return { prov: p, provId: p.id, model };
}

function _providerHasLlmModel(p, model){
  if (!p || !model) return false;
  if ((p.llm_model || '').trim() === model) return true;
  if ((p.advisor_model || '').trim() === model) return true;
  if (Array.isArray(p.backup_llm_models) && p.backup_llm_models.some(x => String(x || '').trim() === model)) return true;
  return false;
}

function _resolveSessionLlmInfo(){
  const raw = (typeof SESS !== 'undefined' && SESS && typeof SESS.llm_model === 'string')
    ? SESS.llm_model.trim()
    : 'primary';
  if (raw && raw !== 'primary' && raw.includes('::')) {
    const idx = raw.indexOf('::');
    const pid = raw.slice(0, idx);
    const mdl = raw.slice(idx + 2).trim();
    const hasProviders = !!(PSTATE && Array.isArray(PSTATE.providers) && PSTATE.providers.length > 0);
    if (!hasProviders) {
      return { isPrimary: false, prov: null, provId: pid, model: mdl, raw };
    }
    const p = PSTATE.providers.find(x => x.id === pid) || null;
    if (p && _providerHasLlmModel(p, mdl)) {
      return { isPrimary: false, prov: p, provId: pid, model: mdl, raw };
    }
    // Overridden model was deleted in Settings -> fall back to global primary seamlessly.
    if (typeof SESS !== 'undefined' && SESS) SESS.llm_model = 'primary';
  }
  const gp = _getGlobalPrimaryLlmInfo();
  if (gp) return { isPrimary: true, prov: gp.prov, provId: gp.provId, model: gp.model, raw: 'primary' };
  const decP = (PSTATE && Array.isArray(PSTATE.providers)) ? PSTATE.providers.find(x => x.active_decision) : null;
  if (decP && (decP.decision_model || '').trim()) {
    return { isPrimary: true, prov: decP, provId: decP.id, model: decP.decision_model.trim(), raw: 'primary' };
  }
  return null;
}

function syncActiveModelNameFromState(){
  if (!PSTATE || !Array.isArray(PSTATE.providers)) return;
  const resolved = _resolveSessionLlmInfo();
  const nameEl = document.getElementById('chatActiveModelName');
  const noModelText = tUi('No model configured');

  if (nameEl) {
    let totalLlms = 0;
    PSTATE.providers.forEach(p => {
      const seen = new Set();
      const prim = (p.llm_model || '').trim();
      if (prim) { seen.add(prim); totalLlms++; }
      if (Array.isArray(p.backup_llm_models)) {
        p.backup_llm_models.forEach(b => {
          const bm = String(b || '').trim();
          if (bm && !seen.has(bm)) { seen.add(bm); totalLlms++; }
        });
      }
    });
    nameEl.style.cursor = totalLlms > 1 ? 'pointer' : '';
  }

  if (resolved && resolved.model) {
    if (nameEl) {
      nameEl.textContent = resolved.model;
      nameEl.title = resolved.isPrimary ? resolved.model + ' (Primary)' : resolved.model;
      nameEl.classList.remove('no-model');
    }
    if (typeof CCTX === 'object' && CCTX) {
      CCTX.active_model_name = resolved.model;
      CCTX.model = resolved.model;
      CCTX.has_model = true;
    }
    return;
  }

  if (nameEl) {
    nameEl.textContent = noModelText;
    nameEl.title = noModelText;
    nameEl.classList.add('no-model');
  }
  if (typeof CCTX === 'object' && CCTX) {
    CCTX.active_model_name = '';
    CCTX.model = '';
    CCTX.has_model = false;
  }
}

function _setCurrentSessionLlmModel(nextVal){
  const clean = (nextVal && nextVal !== 'primary') ? nextVal : 'primary';
  if (typeof SESS !== 'undefined' && SESS) {
    SESS.llm_model = clean;
  }
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
  if (sid) {
    fetch('/api/sessions/update', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: sid, llm_model: clean }),
    }).then(() => {
      if (typeof refreshCtx === 'function') refreshCtx();
    }).catch(() => {});
  }
  syncActiveModelNameFromState();
}

function onChatModelNameClick(e){
  if (e) { e.preventDefault(); e.stopPropagation(); }
  if (!PSTATE || !Array.isArray(PSTATE.providers)) return;
  const curInfo = _resolveSessionLlmInfo();
  const gp = _getGlobalPrimaryLlmInfo();
  const items = [];
  let totalCount = 0;
  PSTATE.providers.forEach(p => {
    const pName = typeof provName === 'function' ? provName(p.id) : p.id;
    const primary = (p.llm_model || '').trim();
    const backups = Array.isArray(p.backup_llm_models) ? p.backup_llm_models.map(x => String(x || '').trim()).filter(Boolean) : [];
    const seenProv = new Set();
    const pushEntry = (mdl) => {
      const isGlobalPrimary = !!(gp && gp.provId === p.id && gp.model === mdl);
      const isCur = !!(curInfo && (
        (curInfo.isPrimary && isGlobalPrimary) ||
        (!curInfo.isPrimary && curInfo.provId === p.id && curInfo.model === mdl)
      ));
      const storeVal = isGlobalPrimary ? 'primary' : (p.id + '::' + mdl);
      items.push({
        label: mdl + (pName ? (' · ' + pName) : ''),
        icon: isCur ? '<svg viewBox="0 0 24 24"><polyline points="20 6 9 17 4 12"/></svg>' : '',
        active: isCur,
        action: () => {
          if (isCur) return;
          _setCurrentSessionLlmModel(storeVal);
        }
      });
    };
    if (primary) {
      seenProv.add(primary);
      totalCount++;
      pushEntry(primary);
    }
    backups.forEach(bMdl => {
      if (!bMdl || seenProv.has(bMdl)) return;
      seenProv.add(bMdl);
      totalCount++;
      pushEntry(bMdl);
    });
  });
  if (totalCount < 2 || typeof showDeciaContextMenu !== 'function') return;

  const el = document.getElementById('chatActiveModelName');
  const rect = el ? el.getBoundingClientRect() : { left: e.clientX, top: e.clientY, width: 0 };
  const clickX = (e && typeof e.clientX === 'number' && e.clientX > 0)
    ? e.clientX
    : (rect.left + (rect.width || 0) / 2);
  showDeciaContextMenu(items, clickX, rect.top, { alignAbove: true, centerX: true, maxVisibleItems: 8, scrollToActive: true });
}

function onModelInputFocus(id, role){
  PROV_LAST_FOCUSED[id] = role;
}

function isCustomOpenAiId(id){ return id === 'custom-openai' || String(id || '').startsWith('custom-openai-'); }
function getProviderMeta(id){
  if (PROVIDER_REGISTRY[id]) return PROVIDER_REGISTRY[id];
  if (isCustomOpenAiId(id)) return PROVIDER_REGISTRY['custom-openai'];
  return { name: id, desc: '' };
}
function getProviderDisplayName(pOrId){
  if (typeof pOrId === 'object' && pOrId) {
    const customName = (pOrId.name || '').trim();
    if (customName) return customName;
    if (isCustomOpenAiId(pOrId.id)) return 'Custom OpenAI-Compatible';
    return (getProviderMeta(pOrId.id) || {}).name || pOrId.id;
  }
  const found = (PSTATE.providers || []).find(x => x.id === pOrId);
  if (found && (found.name || '').trim()) return found.name.trim();
  return (getProviderMeta(pOrId) || {}).name || pOrId;
}
function nextCustomOpenAiId(){
  const used = new Set((PSTATE.providers || []).map(p => p.id));
  if (!used.has('custom-openai')) return 'custom-openai';
  let n = 2;
  while (used.has('custom-openai-' + n)) n++;
  return 'custom-openai-' + n;
}
function provName(id){return getProviderDisplayName(id);}
function formatEngineLabel(rawEngine){
  const raw = String(rawEngine || '').trim();
  if (!raw || raw === 'none') return 'agent';
  if (typeof isCustomOpenAiId === 'function' && isCustomOpenAiId(raw)) {
    const p = (PSTATE && Array.isArray(PSTATE.providers)) ? PSTATE.providers.find(x => x.id === raw) : null;
    const customName = (p && p.name) ? p.name.trim() : '';
    return customName || 'custom-openai';
  }
  return raw;
}

function providerIconSvg(id){
  const icons = PROVIDER_ICONS;
  const iconKey = icons[id] ? id : (isCustomOpenAiId(id) ? 'custom-openai' : id);
  const svg = icons[iconKey] || '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/></svg>';
  return '<span class="prov-icon-wrap" style="display:inline-flex;align-items:center;justify-content:center;flex-shrink:0;">' + svg + '</span>';
}
function escAttr(s){return String(s==null?'':s).replace(/&/g,'&amp;').replace(/"/g,'&quot;').replace(/</g,'&lt;');}function gv(id){const e=document.getElementById(id);return e?e.value:'';}
function pvGet(id,key){const p=PSTATE.providers.find(x=>x.id===id);return p?(p[key]!==undefined?p[key]:''):undefined;}
function newProvider(id){return {id:id,name:'',host:'',decision_model:'',llm_model:'',backup_llm_models:[],advisor_model:'',active_decision:false,active_llm:false,active_advisor:false,key_set:false};}

function pvSet(id,key,val){
const p=PSTATE.providers.find(x=>x.id===id);if(!p)return;
p[key]=val;
/* lmstudio unlocks its controls as soon as a host is typed */
if(id==='lmstudio'&&(key==='host'||key==='decision_host'))refreshProvGates(id);
}

function toggleRole(id,role,on){
PSTATE.providers.forEach(p=>{
if(p.id===id){if(role==='d')p.active_decision=on;else p.active_llm=on;}
else if(on){/* exclusive: only ONE active model per role across the list */
if(role==='d')p.active_decision=false;else p.active_llm=false;}
});
renderProviders();
syncActiveModelNameFromState();
if(typeof autoSaveSettings==='function') autoSaveSettings(true);
if(typeof refreshCtx==='function') setTimeout(refreshCtx, 80);
}
/* faint-red Remove with inline two-click confirm — NO browser confirm popup */
function removeProvider(ev,id){
  const btn=ev.currentTarget;
  ev.stopPropagation();
  if(btn.dataset.arm!=='1'){
    btn.dataset.arm='1';btn.classList.add('armed');
    btn.textContent = tUi('Confirm delete?');
    setTimeout(()=>{if(btn.dataset.arm==='1'){delete btn.dataset.arm;btn.classList.remove('armed');btn.innerHTML=animDeleteIconSvg(14);}},3800);
    return;
  }
  PSTATE.providers=PSTATE.providers.filter(x=>x.id!==id);
  renderProviders();
  syncActiveModelNameFromState();
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
  if(typeof refreshCtx==='function') setTimeout(refreshCtx, 80);
  fetch('/api/provider_delete',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id})}).catch(()=>{});
}

/* ---- compact provider card rendering ---- */
function renderProviders(){
  const host=document.getElementById('providerList');if(!host)return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(!PSTATE.providers.length){
    host.innerHTML='<div class="card-box" style="text-align:center;color:var(--text-dim);font-size:.82rem;padding:2rem 1.4rem;grid-column:1/-1;">'
      + '<svg viewBox="0 0 24 24" width="32" height="32" stroke="var(--text-dim)" fill="none" stroke-width="1.6" style="margin-bottom:.5rem;opacity:.5;"><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 1v3M15 1v3M9 20v3M15 20v3M20 9h3M20 14h3M1 9h3M1 14h3"/></svg>'
      + '<div><span lang-en>No providers added yet — click “Add provider” above.</span><span lang-fa>هنوز ارائه‌دهنده‌ای اضافه نشده است — روی دکمه «افزودن ارائه‌دهنده» کلیک کنید.</span></div>'
      + '</div>';
    return;
  }
  host.innerHTML=PSTATE.providers.map(p=>provCard(p.id)).join('');
  updateAutoNamingDropdown();
  if (typeof renderProviderNodes === 'function' && typeof getProvidersViewMode === 'function' && getProvidersViewMode() === 'nodes') {
    renderProviderNodes();
  }
}

function updateAutoNamingDropdown(savedVal){
  const sel = document.getElementById('autoNamingModelSelect');
  if(!sel) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const curVal = (savedVal !== undefined) ? (savedVal || '') : (sel.value || '');
  
  sel.innerHTML = '<option value="">' + tUi('Disable') + '</option>';
  
  const seen = new Set();
  const orderedProvs = [
    ...(PSTATE.providers || []).filter(p => p && p.active_llm),
    ...(PSTATE.providers || []).filter(p => p && !p.active_llm),
  ];
  orderedProvs.forEach(p => {
    if (!p || !p.id) return;
    const pName = provName(p.id);
    const allMdls = [p.llm_model, ...(Array.isArray(p.backup_llm_models) ? p.backup_llm_models : [])];
    allMdls.forEach(rawM => {
      const m = (rawM || '').trim();
      if(m){
        const val = p.id ? (p.id + ':' + m) : m;
        if(!seen.has(val)){
          seen.add(val);
          const opt = document.createElement('option');
          opt.value = val;
          opt.textContent = m + (pName ? (' (' + pName + ')') : '');
          sel.appendChild(opt);
        }
      }
    });
  });

  if(curVal && curVal !== 'disable' && curVal !== 'disabled'){
    let matched = false;
    for(let i = 0; i < sel.options.length; i++){
      const optVal = sel.options[i].value;
      if(optVal === curVal || optVal.endsWith(':' + curVal) || curVal.endsWith(':' + optVal)){
        sel.selectedIndex = i;
        matched = true;
        break;
      }
    }
    if(!matched){
      const sepIdx = curVal.indexOf(':');
      const pid = sepIdx > 0 ? curVal.slice(0, sepIdx) : '';
      const mdl = sepIdx > 0 ? curVal.slice(sepIdx + 1) : curVal;
      const pObj = pid ? (PSTATE.providers || []).find(x => x.id === pid) : null;
      if(pObj && mdl){
        const pName = provName(pObj.id);
        const opt = document.createElement('option');
        opt.value = curVal;
        opt.textContent = mdl + (pName ? (' (' + pName + ')') : '');
        sel.appendChild(opt);
        sel.value = curVal;
        matched = true;
      }
    }
    if(!matched){
      sel.value = '';
      if(typeof autoSaveSettings === 'function'){
        autoSaveSettings(true);
      }
    }
  } else {
    sel.value = '';
  }
  if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
  if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
}

function onAutoNamingModelChange(val){
  if(typeof autoSaveSettings === 'function'){
    autoSaveSettings(true);
  }
  if (typeof renderProviderNodes === 'function' && typeof getProvidersViewMode === 'function' && getProvidersViewMode() === 'nodes') {
    renderProviderNodes();
  }
}

function provCard(id){
  const r=getProviderMeta(id);
  const p=PSTATE.providers.find(x=>x.id===id)||newProvider(id);
  const displayName = getProviderDisplayName(p);
  const on=!!(p.active_decision||p.active_llm||p.active_advisor);
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  let roleBadges='';
  if(p.active_decision){
    roleBadges+='<span class="prov-role-badge" title="Active Decision Model" data-tip-en="Active Decision Model" data-tip-fa="مدل تصمیم‌گیر فعال"><svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2.2;"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg></span>';
  }
  if(p.active_llm){
    roleBadges+='<span class="prov-role-badge" title="Active LLM Model" data-tip-en="Active LLM Model" data-tip-fa="مدل LLM فعال"><svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2.2;"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg></span>';
  }
  if(p.active_advisor){
    roleBadges+='<span class="prov-role-badge" title="Active Advisor Model" data-tip-en="Active Advisor Model" data-tip-fa="مدل Advisor فعال"><svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2.2;"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/></svg></span>';
  }
  const badgesWrap=roleBadges?'<span class="prov-badges-wrap">'+roleBadges+'</span>':'';
  const keyText = r.noKey ? (p.host || r.defaultEndpoint || 'Local') : (r.optionalKey ? (p.host || (p.key_set ? tUi('Key Set') : 'Custom URL')) : (p.key_set ? tUi('Key Set') : tUi('No Key')));
  const keyGood = (r.noKey || r.optionalKey) ? Boolean((p.host || '').trim() || p.key_set || r.noKey) : !!p.key_set;

  let h='<div class="prov-card-compact card-box" data-id="'+id+'">';
  h+='<div class="prov-card-header">';
  h+='  <div style="display:flex;align-items:center;gap:.5rem;min-width:0;flex:1;">';
  h+='    <span class="prov-dot '+(on?'on':'')+'" title="'+(on?'Active':'Inactive')+'"></span>';
  h+='    '+providerIconSvg(id);
  h+='    <span class="prov-name" style="font-weight:700;font-size:0.9rem;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">'+escapeHtml(displayName)+'</span>';
  h+='  </div>';
  if(badgesWrap){
    h+=badgesWrap;
  }
  h+='</div>';
  h+='<p class="prov-card-desc" style="font-size:0.73rem;color:var(--text-dim);margin:0.42rem 0 0.65rem 0;line-height:1.4;flex:1;">'+r.desc+'</p>';
  h+='<div class="prov-card-badges-grid">';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">'+tUi('Auth Key')+'</span>';
  h+='    <span class="chip-val '+(keyGood?'good':'warn')+'" title="'+escAttr(keyText)+'">'+escapeHtml(keyText)+'</span>';
  h+='  </div>';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">'+tUi('Decision')+'</span>';
  h+='    <span class="chip-val '+(p.active_decision?'active-role':'')+'" title="'+escAttr(p.active_decision?(p.decision_model||'Active'):tUi('Off'))+'">'+(p.active_decision?escapeHtml(p.decision_model||'Active'):tUi('Off'))+'</span>';
  h+='  </div>';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">Advisor</span>';
  h+='    <span class="chip-val '+(p.active_advisor?'active-role':'')+'" title="'+escAttr(p.active_advisor?(p.advisor_model||'Active'):tUi('Off'))+'">'+(p.active_advisor?escapeHtml(p.advisor_model||'Active'):tUi('Off'))+'</span>';
  h+='  </div>';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">'+tUi('LLM Model')+'</span>';
  h+='    <span class="chip-val '+(p.active_llm?'active-role':'')+'" title="'+escAttr(p.active_llm?(p.llm_model||'Active'):tUi('Off'))+'">'+(p.active_llm?escapeHtml(p.llm_model||'Active'):tUi('Off'))+'</span>';
  h+='  </div>';
  h+='</div>';
  h+='<div class="prov-card-footer">';
  h+='  <button type="button" class="prov-remove" title="'+escAttr(tUi('Delete'))+'" onclick="removeProvider(event,\''+id+'\')">'+animDeleteIconSvg(14)+'</button>';
  h+='  <button type="button" class="prov-btn-config" onclick="openProviderConfigModal(\''+id+'\', false)">';
  h+='    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>';
  h+='    <span>'+tUi('Settings')+'</span>';
  h+='  </button>';
  h+='</div>';
  h+='</div>';
  return h;
}

/* ---- Dedicated Provider Config Modal (Unified Add / Edit) ---- */
let CUR_CONFIG_PROV_ID = null;
let CUR_CONFIG_IS_NEW = false;

function openProviderConfigModal(id, isNew){
  CUR_CONFIG_PROV_ID = id;
  CUR_CONFIG_IS_NEW = !!isNew;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const r = getProviderMeta(id);
  const p = isNew ? newProvider(id) : (PSTATE.providers.find(x => x.id === id) || newProvider(id));

  const ov = document.getElementById('provConfigOverlay');
  const titleEl = document.getElementById('provConfigTitle');
  const bodyEl = document.getElementById('provConfigBody');
  const saveBtnText = document.getElementById('provConfigSaveBtnText');
  if(!ov || !bodyEl) return;

  if (isCustomOpenAiId(id)) {
    // Editable provider name directly inside the modal header (empty & required when adding new; preserves legacy unnamed provider).
    const initialName = isNew ? '' : ((p.name || '').trim() || 'Custom OpenAI-Compatible');
    const ph = isFa ? 'نام پروایدر (اجباری)…' : 'Provider name (required)…';
    titleEl.innerHTML = '<input id="pcm-name" type="text" autocomplete="off" spellcheck="false" maxlength="64" value="' + escAttr(initialName) + '" placeholder="' + escAttr(ph) + '" style="width:min(320px,62vw);height:30px;padding:0 10px;border-radius:8px;border:1px solid color-mix(in srgb,var(--accent) 45%,rgba(255,255,255,.16));background:rgba(255,255,255,.06);color:var(--text);font-size:.9rem;font-weight:700;outline:none;" />';
  } else {
    titleEl.textContent = isNew
      ? tUi('Add Provider: {name}', { name: r.name })
      : tUi('Configure: {name}', { name: r.name });
  }

  saveBtnText.textContent = isNew
    ? tUi('Add Provider')
    : tUi('Save Settings');

  let h = '';

  // API Key / Host section
  if (r.noKey) {
    const defUrl = r.defaultEndpoint || 'http://127.0.0.1:1234';
    h += '<div class="field"><label class="opt-title" style="font-size:.82rem;font-weight:700;">'
      + '<svg class="opt-icon" style="width:14px;height:14px;" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>'
      + '<span>' + tUi('Base Server URL (Required)') + '</span>'
      + '</label><input id="pcm-host" name="pcm_host_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" value="' + escAttr(p.host || defUrl) + '" placeholder="' + escAttr(defUrl) + '" />'
      + '<p class="field-tip hint" style="font-size:0.72rem;color:var(--text-dim);opacity:0.75;margin-top:0.35rem;margin-bottom:0;line-height:1.45;font-weight:400;">' + tUi('Local server URL (default: {url}).', { url: defUrl }) + '</p></div>';
  } else {
    if (r.hasEndpoint) {
      const defEp = r.defaultEndpoint || '';
      const epReq = !!r.optionalKey;
      h += '<div class="field" style="margin-bottom:.5rem;"><label class="opt-title" style="font-size:.82rem;font-weight:700;">'
        + '<svg class="opt-icon" style="width:14px;height:14px;" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>'
        + '<span>' + tUi(epReq ? 'Base URL (Required)' : 'Custom Base URL (Optional)') + '</span>'
        + '</label><input id="pcm-host" name="pcm_host_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" value="' + escAttr(p.host || '') + '" placeholder="' + escAttr(defEp) + '" />'
        + '<p class="field-tip hint" style="font-size:0.72rem;color:var(--text-dim);opacity:0.75;margin-top:0.35rem;margin-bottom:0;line-height:1.45;font-weight:400;">' + tUi(epReq ? 'Enter your OpenAI-compatible Base URL.' : 'Leave empty to use the official provider endpoint.') + '</p></div>';
    }
    const keyReq = isNew && !r.optionalKey;
    h += '<div class="field"><label class="opt-title" style="font-size:.82rem;font-weight:700;">'
      + '<svg class="opt-icon" style="width:14px;height:14px;" viewBox="0 0 24 24"><circle cx="7.5" cy="15.5" r="5.5"/><path d="m21 2-9.6 9.6M15.5 7.5l3 3M18.5 4.5l3 3"/></svg>'
      + '<span>' + tUi(keyReq ? 'API Key (Required)' : (r.optionalKey ? 'API Key (Optional)' : 'API Key')) + '</span>'
      + (p.key_set ? (' <span style="font-size:.72rem;color:#10b981;font-weight:600;margin-inline-start:.4rem;display:inline-flex;align-items:center;gap:3px;">' + checkIconSvg(12) + '<span>' + tUi('Configured') + '</span></span>') : '')
      + '</label><div class="pw-wrap"><input id="pcm-key" name="pcm_key_' + id + '" type="password" placeholder="' + (p.key_set ? tUi('Enter new key to replace…') : tUi('Enter provider API key…')) + '" autocomplete="new-password" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" /><button type="button" class="pw-eye-btn" onclick="togglePwVisibility(this)" aria-label="Toggle password"><svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg></button></div>'
      + '<p class="field-tip hint" style="font-size:0.72rem;color:var(--text-dim);opacity:0.75;margin-top:0.35rem;margin-bottom:0;line-height:1.45;font-weight:400;">' + tUi('Key is stored encrypted locally and never transmitted elsewhere.') + '</p></div>';
  }

  // Decision model section
  if (!r.noDecision) {
    const isDecActive = !!p.active_decision;
    h += '<div class="prov-role ' + (isDecActive ? 'active' : 'inactive') + '" id="pcm-role-d" style="margin-top:.8rem;">'
      + '<div class="prov-role-head">'
      + '  <span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg><span>' + tUi('Decision Model') + '</span></span>'
      + '  <label class="switch" title="Activate Decision"><input type="checkbox" id="pcm-swd" ' + (isDecActive ? 'checked' : '') + ' onchange="const dm=document.getElementById(\'pcm-dm\');if(this.checked&&(!dm||!dm.value.trim())){this.checked=false;showNativeNotify(tUi(\'Enter a model name first\'));return;}document.getElementById(\'pcm-role-d\').className=\'prov-role \' + (this.checked?\'active\':\'inactive\')"><span class="slider"></span></label>'
      + '</div>'
      + '<div class="field"><label>' + tUi('Model Name') + '</label>'
      + '<div style="display:flex;gap:.5rem;">'
      + '  <input id="pcm-dm" name="pcm_dm_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" class="prov-drop-target" style="flex:1;" value="' + escAttr(p.decision_model || '') + '" placeholder="' + tUi('Enter decision model or drag from list…') + '" onfocus="PROV_LAST_FOCUSED[\'modal\']=\'dm\'" ondragover="event.preventDefault();this.classList.add(\'model-drop-hover\');event.dataTransfer.dropEffect=\'copy\';" ondragleave="this.classList.remove(\'model-drop-hover\');" ondrop="event.preventDefault();this.classList.remove(\'model-drop-hover\');const m=event.dataTransfer.getData(\'text/plain\')||event.dataTransfer.getData(\'decia/model-name\');if(m){this.value=m;PROV_LAST_FOCUSED[\'modal\']=\'dm\';this.classList.add(\'flash-applied\');setTimeout(()=>this.classList.remove(\'flash-applied\'),400);}" />'
      + '  <button type="button" class="link-btn prov-test" onclick="testProviderInModal(\'decision\', this)">' + tUi('Test') + '</button>'
      + '</div></div></div>';
  }

  // LLM model section (with embedded Use Advisor subsection at the bottom)
  const isLlmActive = !!p.active_llm;
  const isAdvActive = !!p.active_advisor;
  h += '<div class="prov-role ' + (isLlmActive ? 'active' : 'inactive') + '" id="pcm-role-l" style="margin-top:.8rem;">'
    + '<div class="prov-role-head">'
    + '  <span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg><span>' + tUi('LLM Model') + '</span></span>'
    + '  <label class="switch" title="Activate LLM"><input type="checkbox" id="pcm-swl" ' + (isLlmActive ? 'checked' : '') + ' onchange="const lm=document.getElementById(\'pcm-lm\');if(this.checked&&(!lm||!lm.value.trim())){this.checked=false;showNativeNotify(tUi(\'Enter a model name first\'));return;}document.getElementById(\'pcm-role-l\').className=\'prov-role \' + (this.checked?\'active\':\'inactive\')"><span class="slider"></span></label>'
    + '</div>'
    + '<div class="field"><label>' + tUi('Model Name') + '</label>'
    + '<div id="pcm-backup-list" class="pcm-backup-list" style="margin-top:0;"></div>'
    + '<div class="pcm-backup-divider prov-drop-target" id="pcm-backup-divider">'
    + '  <button type="button" id="pcm-backup-add-btn" class="pcm-backup-add-btn" onclick="addPcmBackupRow(\'\')" title="' + tUi('Add spare LLM model') + '">+</button>'
    + '</div>'
    + '</div>'
    + '<div id="pcm-role-a" style="margin-top:.85rem;padding-top:.75rem;border-top:1px solid rgba(255,255,255,0.08);">'
    + '  <div class="prov-role-head">'
    + '    <span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/></svg><span>' + tUi('Use Advisor') + '</span></span>'
    + '    <label class="switch" title="Use Advisor"><input type="checkbox" id="pcm-swa" ' + (isAdvActive ? 'checked' : '') + ' onchange="const f=document.getElementById(\'pcm-advisor-fields\');if(f)f.style.display=this.checked?\'block\':\'none\';"><span class="slider"></span></label>'
    + '  </div>'
    + '  <p style="font-size:0.71rem;color:var(--text-dim);margin:0.25rem 0 0.45rem 0;line-height:1.4;">' + tUi('Stronger frontier model for on-demand strategic consultation (requires at least one active LLM Model).') + '</p>'
    + '  <div id="pcm-advisor-fields" class="field" style="display:' + (isAdvActive ? 'block' : 'none') + ';"><label>' + tUi('Advisor Model Name') + '</label>'
    + '  <div style="display:flex;gap:.5rem;">'
    + '    <input id="pcm-am" name="pcm_am_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" class="prov-drop-target" style="flex:1;" value="' + escAttr(p.advisor_model || '') + '" placeholder="' + tUi('Enter advisor model or drag from list…') + '" onfocus="PROV_LAST_FOCUSED[\'modal\']=\'am\'" ondragover="event.preventDefault();this.classList.add(\'model-drop-hover\');event.dataTransfer.dropEffect=\'copy\';" ondragleave="this.classList.remove(\'model-drop-hover\');" ondrop="event.preventDefault();this.classList.remove(\'model-drop-hover\');const m=event.dataTransfer.getData(\'text/plain\')||event.dataTransfer.getData(\'decia/model-name\');if(m){this.value=m;PROV_LAST_FOCUSED[\'modal\']=\'am\';this.classList.add(\'flash-applied\');setTimeout(()=>this.classList.remove(\'flash-applied\'),400);}" />'
    + '    <button type="button" class="link-btn prov-test" onclick="testProviderInModal(\'advisor\', this)">' + tUi('Test') + '</button>'
    + '  </div></div>'
    + '</div>'
    + '</div>';

  // Available models list box
  if (r.models) {
    h += '<div class="models-box show" style="margin-top:.8rem;">'
      + '<div class="m-head"><span class="m-title">' + tUi('Available Models') + '</span>'
      + '<div class="m-head-actions">'
      + '<div class="m-search-wrap" id="pcm-ms-wrap">'
      + '<div class="m-search-bar" onclick="if(!document.getElementById(\'pcm-ms-wrap\').classList.contains(\'open\'))toggleModalModelSearch(\'' + id + '\')">'
      + '<button type="button" id="pcm-ms-btn" class="m-search-btn" onclick="event.stopPropagation();toggleModalModelSearch(\'' + id + '\')" title="' + tUi('Search models') + '" aria-label="' + tUi('Search models') + '"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg></button>'
      + '<input id="pcm-ms-in" class="m-search-input" type="text" autocomplete="off" spellcheck="false" placeholder="' + tUi('Search loaded models…') + '" oninput="onModalModelSearchInput(\'' + id + '\', this.value)" onkeydown="if(event.key===\'Escape\'){event.stopPropagation();clearModalModelSearch(\'' + id + '\', true);}" />'
      + '<button type="button" class="m-search-close-btn" onclick="event.stopPropagation();clearModalModelSearch(\'' + id + '\', true)" title="×">✕</button>'
      + '</div></div>'
      + '<button type="button" class="link-btn prov-loadbtn" onclick="loadModelsForModal()"><svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/></svg><span>' + tUi('Load list') + '</span></button>'
      + '</div></div>'
      + '<div id="pcm-ml" class="m-list" style="margin-top:.4rem;"></div>'
      + '<div id="pcm-mf" class="m-foot" style="margin-top:.4rem;display:none;"></div></div>';
  }

  bodyEl.innerHTML = h;
  addPcmBackupRow(p.llm_model || '', true);
  if (Array.isArray(p.backup_llm_models)) {
    p.backup_llm_models.slice(0, 20).forEach(m => addPcmBackupRow(m, true));
  }
  syncPcmLlmRoles();
  const bDiv = document.getElementById('pcm-backup-divider');
  const bBtn = document.getElementById('pcm-backup-add-btn');
  if (bDiv) {
    bDiv.addEventListener('dragenter', ev => {
      ev.preventDefault();
      if (bBtn) bBtn.classList.add('drop-hover');
    });
    bDiv.addEventListener('dragover', ev => {
      ev.preventDefault();
      if (ev.dataTransfer) ev.dataTransfer.dropEffect = 'copy';
      if (bBtn) bBtn.classList.add('drop-hover');
    });
    bDiv.addEventListener('dragleave', ev => {
      if (!bDiv.contains(ev.relatedTarget)) {
        if (bBtn) bBtn.classList.remove('drop-hover');
      }
    });
    bDiv.addEventListener('drop', ev => {
      ev.preventDefault();
      ev.stopPropagation();
      document.body.classList.remove('is-dragging-model');
      if (bBtn) bBtn.classList.remove('drop-hover');
      const m = (ev.dataTransfer && (ev.dataTransfer.getData('text/plain') || ev.dataTransfer.getData('decia/model-name'))) || '';
      const trimmed = m.trim();
      if (trimmed) {
        addPcmBackupRow(trimmed, true);
        const list = document.getElementById('pcm-backup-list');
        const lastInp = list && list.lastElementChild ? list.lastElementChild.querySelector('.pcm-backup-input') : null;
        if (lastInp) {
          lastInp.classList.add('flash-applied');
          setTimeout(() => lastInp.classList.remove('flash-applied'), 400);
        }
      }
    });
  }
  ov.classList.add('open');

  if (PROV_MODELS_CACHE[id]) {
    renderProviderModelsForModal(id);
  }
}

function closeProviderConfigModal(){
  const ov = document.getElementById('provConfigOverlay');
  if (ov) ov.classList.remove('open');
  CUR_CONFIG_PROV_ID = null;
  CUR_CONFIG_IS_NEW = false;
}

function submitProviderConfigModal(){
  const id = CUR_CONFIG_PROV_ID;
  if (!id) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const r = getProviderMeta(id);
  const nameInput = document.getElementById('pcm-name');
  const keyInput = document.getElementById('pcm-key');
  const hostInput = document.getElementById('pcm-host');
  const dmInput = document.getElementById('pcm-dm');
  const lmInput = document.getElementById('pcm-lm');
  const amInput = document.getElementById('pcm-am');
  const swdInput = document.getElementById('pcm-swd');
  const swlInput = document.getElementById('pcm-swl');
  const swaInput = document.getElementById('pcm-swa');

  const typedName = nameInput ? nameInput.value.trim() : '';
  const typedKey = keyInput ? keyInput.value.trim() : '';
  const typedHost = hostInput ? hostInput.value.trim() : '';

  if (isCustomOpenAiId(id) && !typedName) {
    showNativeNotify(isFa ? 'وارد کردن نام پروایدر کاستوم اجباری است' : 'Custom provider name is required');
    if (nameInput) nameInput.focus();
    return;
  }

  if (CUR_CONFIG_IS_NEW) {
    if (r.noKey || r.optionalKey) {
      if (!typedHost) {
        showNativeNotify(tUi('Base URL is required'));
        if (hostInput) hostInput.focus();
        return;
      }
    } else {
      if (!typedKey) {
        showNativeNotify(tUi('API Key is required'));
        if (keyInput) keyInput.focus();
        return;
      }
    }

    const p = newProvider(id);
    if (isCustomOpenAiId(id)) p.name = typedName;
    p.host = typedHost || p.host;
    if (dmInput) p.decision_model = dmInput.value.trim();
    if (lmInput) p.llm_model = lmInput.value.trim();
    p.backup_llm_models = collectPcmBackupModels();
    if (amInput) p.advisor_model = amInput.value.trim();
    p.active_decision = (swdInput ? swdInput.checked : false) && !!p.decision_model;
    p.active_llm = (swlInput ? swlInput.checked : false) && !!p.llm_model;
    p.active_advisor = (swaInput ? swaInput.checked : false) && !!p.advisor_model;

    const hasAnyLlm = p.active_llm || PSTATE.providers.some(other => other.id !== id && !!other.active_llm);
    if (p.active_advisor && !hasAnyLlm) {
      showNativeNotify(tUi('At least one active LLM Model is required to enable Advisor'));
      return;
    }

    if (p.active_decision) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_decision = false; });
    }
    if (p.active_llm) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_llm = false; });
    }
    if (p.active_advisor) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_advisor = false; });
    }

    if (typedKey) {
      p.key_set = true;
      fetch('/api/provider_key', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id: id, key: typedKey })
      }).catch(() => {});
    }

    PSTATE.providers.push(p);
    closeProviderConfigModal();
    renderProviders();
    syncActiveModelNameFromState();
    if(typeof autoSaveSettings==='function') autoSaveSettings(true);
    showNativeNotify(tUi('{name} provider added successfully', { name: isCustomOpenAiId(id) ? typedName : r.name }));
  } else {
    const p = PSTATE.providers.find(x => x.id === id);
    if (!p) return;
    if (isCustomOpenAiId(id)) p.name = typedName;
    if (hostInput) p.host = typedHost;
    if (dmInput) p.decision_model = dmInput.value.trim();
    if (lmInput) p.llm_model = lmInput.value.trim();
    p.backup_llm_models = collectPcmBackupModels();
    if (amInput) p.advisor_model = amInput.value.trim();

    const newDec = (swdInput ? swdInput.checked : false) && !!p.decision_model;
    const newLlm = (swlInput ? swlInput.checked : false) && !!p.llm_model;
    const newAdv = (swaInput ? swaInput.checked : false) && !!p.advisor_model;

    const hasAnyLlm = newLlm || PSTATE.providers.some(other => other.id !== id && !!other.active_llm);
    if (newAdv && !hasAnyLlm) {
      showNativeNotify(tUi('At least one active LLM Model is required to enable Advisor'));
      return;
    }

    if (newDec) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_decision = false; });
      p.active_decision = true;
    } else {
      p.active_decision = false;
    }

    if (newLlm) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_llm = false; });
      p.active_llm = true;
    } else {
      p.active_llm = false;
    }

    if (newAdv) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_advisor = false; });
      p.active_advisor = true;
    } else {
      p.active_advisor = false;
    }

    if (typedKey) {
      p.key_set = true;
      fetch('/api/provider_key', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id: id, key: typedKey })
      }).catch(() => {});
    }

    closeProviderConfigModal();
    renderProviders();
    syncActiveModelNameFromState();
    if(typeof autoSaveSettings==='function') autoSaveSettings(true);
    showNativeNotify(tUi('{name} settings updated', { name: r.name }));
  }
}

function updatePcmBackupAddBtn(){
  const list = document.getElementById('pcm-backup-list');
  const btn = document.getElementById('pcm-backup-add-btn');
  if (!list || !btn) return;
  const rows = list.querySelectorAll('.pcm-backup-row').length;
  btn.disabled = Math.max(0, rows - 1) >= 20;
}

function syncPcmLlmRoles(){
  const list = document.getElementById('pcm-backup-list');
  if (!list) return;
  const rows = Array.from(list.querySelectorAll('.pcm-backup-row'));
  const hasBackups = rows.length > 1;
  rows.forEach((row, idx) => {
    const isPrimary = idx === 0;
    const grip = row.querySelector('.pcm-backup-grip');
    const inp = row.querySelector('.pcm-backup-input');
    const remBtn = row.querySelector('.pcm-backup-remove');
    row.classList.toggle('is-primary', isPrimary);
    if (grip) grip.style.display = hasBackups ? 'inline-flex' : 'none';
    if (remBtn) remBtn.style.display = isPrimary ? 'none' : '';
    if (inp) {
      if (isPrimary) {
        inp.id = 'pcm-lm';
        inp.placeholder = tUi('Enter LLM model or drag from list…');
      } else {
        if (inp.id === 'pcm-lm') inp.removeAttribute('id');
        inp.placeholder = tUi('Enter spare LLM model or drag from list…');
      }
    }
  });
  updatePcmBackupAddBtn();
}

function collectPcmBackupModels(){
  const list = document.getElementById('pcm-backup-list');
  if (!list) return [];
  const out = [];
  const rows = Array.from(list.querySelectorAll('.pcm-backup-row'));
  rows.slice(1).forEach(row => {
    const inp = row.querySelector('.pcm-backup-input');
    const v = inp ? (inp.value || '').trim() : '';
    if (v) out.push(v);
  });
  return out.slice(0, 20);
}

function removePcmBackupRow(btn){
  const row = btn && btn.closest ? btn.closest('.pcm-backup-row') : null;
  if (row && !row.classList.contains('is-primary')) row.remove();
  syncPcmLlmRoles();
}

function addPcmBackupRow(val, skipFocus){
  const list = document.getElementById('pcm-backup-list');
  if (!list) return;
  if (list.querySelectorAll('.pcm-backup-row').length >= 21) {
    updatePcmBackupAddBtn();
    return;
  }
  const row = document.createElement('div');
  row.className = 'pcm-backup-row';

  const grip = document.createElement('span');
  grip.className = 'pcm-backup-grip';
  grip.title = tUi('Drag to reorder');
  grip.innerHTML = '<svg width="12" height="14" viewBox="0 0 12 16" fill="currentColor" aria-hidden="true"><circle cx="3.5" cy="3" r="1.3"/><circle cx="8.5" cy="3" r="1.3"/><circle cx="3.5" cy="8" r="1.3"/><circle cx="8.5" cy="8" r="1.3"/><circle cx="3.5" cy="13" r="1.3"/><circle cx="8.5" cy="13" r="1.3"/></svg>';
  grip.addEventListener('pointerdown', e => startPcmBackupDrag(e, row, list));

  const inp = document.createElement('input');
  inp.type = 'text';
  inp.className = 'prov-drop-target pcm-backup-input';
  inp.autocomplete = 'off';
  inp.setAttribute('autocorrect', 'off');
  inp.setAttribute('autocapitalize', 'off');
  inp.spellcheck = false;
  inp.setAttribute('data-form-type', 'other');
  inp.setAttribute('aria-autocomplete', 'none');
  inp.value = val || '';
  inp.placeholder = tUi('Enter spare LLM model or drag from list…');
  inp.addEventListener('focus', () => {
    PROV_LAST_FOCUSED['modal'] = row.classList.contains('is-primary') ? 'lm' : 'backup';
    PROV_LAST_FOCUSED['modalEl'] = inp;
  });
  inp.addEventListener('dragover', ev => {
    ev.preventDefault();
    inp.classList.add('model-drop-hover');
    ev.dataTransfer.dropEffect = 'copy';
  });
  inp.addEventListener('dragleave', () => inp.classList.remove('model-drop-hover'));
  inp.addEventListener('drop', ev => {
    ev.preventDefault();
    inp.classList.remove('model-drop-hover');
    const m = ev.dataTransfer.getData('text/plain') || ev.dataTransfer.getData('decia/model-name');
    if (m) {
      inp.value = m;
      PROV_LAST_FOCUSED['modal'] = row.classList.contains('is-primary') ? 'lm' : 'backup';
      PROV_LAST_FOCUSED['modalEl'] = inp;
      inp.classList.add('flash-applied');
      setTimeout(() => inp.classList.remove('flash-applied'), 400);
    }
  });

  const testBtn = document.createElement('button');
  testBtn.type = 'button';
  testBtn.className = 'link-btn prov-test';
  testBtn.textContent = tUi('Test');
  testBtn.onclick = () => testBackupLlmInModal(testBtn);

  const remBtn = document.createElement('button');
  remBtn.type = 'button';
  remBtn.className = 'pcm-backup-remove';
  remBtn.title = tUi('Remove');
  remBtn.textContent = '×';
  remBtn.onclick = () => removePcmBackupRow(remBtn);

  row.appendChild(grip);
  row.appendChild(inp);
  row.appendChild(testBtn);
  row.appendChild(remBtn);
  list.appendChild(row);
  syncPcmLlmRoles();
  if (!skipFocus) inp.focus();
}

function startPcmBackupDrag(e, row, list){
  if (e.button !== 0 && e.pointerType === 'mouse') return;
  e.preventDefault();
  row.classList.add('is-dragging');
  const reducedMotion = () => document.documentElement.getAttribute('data-reduced-motion') === '1';

  const onMove = ev => {
    const siblings = Array.from(list.querySelectorAll('.pcm-backup-row'));
    if (siblings.length < 2) return;
    const beforeTops = new Map();
    if (!reducedMotion()) {
      siblings.forEach(r => beforeTops.set(r, r.getBoundingClientRect().top));
    }
    let moved = false;
    for (const sib of siblings) {
      if (sib === row) continue;
      const rect = sib.getBoundingClientRect();
      const mid = rect.top + rect.height / 2;
      const rowIdx = siblings.indexOf(row);
      const sibIdx = siblings.indexOf(sib);
      if (rowIdx < sibIdx && ev.clientY > mid) {
        list.insertBefore(row, sib.nextSibling);
        moved = true;
        break;
      } else if (rowIdx > sibIdx && ev.clientY < mid) {
        list.insertBefore(row, sib);
        moved = true;
        break;
      }
    }
    if (moved && !reducedMotion()) {
      const afterRows = Array.from(list.querySelectorAll('.pcm-backup-row'));
      afterRows.forEach(r => {
        if (r === row) return;
        const prev = beforeTops.get(r);
        if (prev == null) return;
        const dy = prev - r.getBoundingClientRect().top;
        if (Math.abs(dy) > 0.5) {
          r.style.transition = 'none';
          r.style.transform = 'translateY(' + dy + 'px)';
          r.offsetHeight;
          r.style.transition = '';
          r.style.transform = '';
        }
      });
    }
  };

  const onUp = () => {
    row.classList.remove('is-dragging');
    syncPcmLlmRoles();
    document.removeEventListener('pointermove', onMove);
    document.removeEventListener('pointerup', onUp);
    document.removeEventListener('pointercancel', onUp);
  };

  document.addEventListener('pointermove', onMove);
  document.addEventListener('pointerup', onUp);
  document.addEventListener('pointercancel', onUp);
}

function testBackupLlmInModal(btn){
  const row = btn && btn.closest ? btn.closest('.pcm-backup-row') : null;
  const inp = row ? row.querySelector('.pcm-backup-input') : null;
  const typedModel = inp ? inp.value.trim() : '';
  runProviderTestInModal('llm', typedModel, btn);
}

function testProviderInModal(role, btn){
  const modelInput = document.getElementById(role === 'decision' ? 'pcm-dm' : (role === 'advisor' ? 'pcm-am' : 'pcm-lm'));
  const typedModel = modelInput ? modelInput.value.trim() : '';
  runProviderTestInModal(role, typedModel, btn);
}

function runProviderTestInModal(role, typedModel, btn){
  const id = CUR_CONFIG_PROV_ID;
  if (!id) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const r = PROVIDER_REGISTRY[id] || { name: id };
  const p = PSTATE.providers.find(x => x.id === id);
  const keyInput = document.getElementById('pcm-key');
  const typedKey = keyInput ? keyInput.value.trim() : '';
  const hostInput = document.getElementById('pcm-host');
  const typedHost = hostInput ? hostInput.value.trim() : '';

  if (r.noKey || r.optionalKey) {
    if (!typedHost) {
      showNativeNotify(tUi('Set the Base URL first'));
      return;
    }
  } else {
    if (!typedKey && !(p && p.key_set)) {
      showNativeNotify(tUi('Set the API key first'));
      return;
    }
  }

  const doTest = () => {
    const displayName = (p && typeof getProviderDisplayName === 'function') ? getProviderDisplayName(p) : (r.name || id);
    if (!lockTestUI(btn)) { notifyTestBusy(); return; }
    fetch('/api/provider_test', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: id, role: role, model: typedModel, host: typedHost })
    })
    .then(r2 => r2.json())
    .then(j => connNotify(displayName, role.toUpperCase(), !!j.ok, Number(j.status||0), String(j.msg||'')))
    .catch(() => connNotifyNet(displayName, role.toUpperCase()))
    .finally(() => unlockTestUI(btn));
  };

  if (typedKey) {
    fetch('/api/provider_key', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: id, key: typedKey })
    })
    .then(() => {
      if (p) p.key_set = true;
      doTest();
    })
    .catch(doTest);
  } else {
    doTest();
  }
}

function loadModelsForModal(){
  const id = CUR_CONFIG_PROV_ID;
  if (!id) return;
  const list = document.getElementById('pcm-ml');
  const foot = document.getElementById('pcm-mf');
  const hostInput = document.getElementById('pcm-host');
  const typedHost = hostInput ? hostInput.value.trim() : '';
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if (!list) return;

  list.innerHTML = '<span style="font-size:.75rem;color:var(--text-dim);">' + tUi('Loading…') + '</span>';
  if (foot) foot.style.display = 'none';

  fetch('/api/provider_models', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id: id, host: typedHost })
  })
  .then(r => r.json())
  .then(d => {
    const models = d.models || [];
    const meta = d.model_meta || {};
    PROV_MODELS_CACHE[id] = { models: models, meta: meta, limit: 20, searchLimit: 20, searchOpen: false, searchQuery: '' };
    renderProviderModelsForModal(id);
  })
  .catch(e => {
    list.innerHTML = '<span style="font-size:.75rem;color:#f88;">' + tUi('Load failed: ') + e + '</span>';
  });
}

function buildModelChip(id, mid, meta, onPick){
  const c = document.createElement('button');
  c.type = 'button';
  c.className = 'mchip';
  c.title = tUi('Click or drag to use this model');
  c.draggable = true;

  const nameSpan = document.createElement('span');
  nameSpan.className = 'mchip-name';
  nameSpan.textContent = mid;
  c.appendChild(nameSpan);

  const hasVis = !!(meta && meta.vision);
  if (hasVis) {
    const badges = document.createElement('span');
    badges.className = 'mchip-badges';
    const visSpan = document.createElement('span');
    visSpan.className = 'mchip-badge-icon';
    visSpan.title = tUi('Vision (Image input)');
    visSpan.innerHTML = '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
    badges.appendChild(visSpan);
    c.appendChild(badges);
  }

  c.ondragstart = (e) => {
    e.dataTransfer.effectAllowed = 'copy';
    e.dataTransfer.setData('text/plain', mid);
    e.dataTransfer.setData('decia/model-name', mid);
    e.dataTransfer.setData('decia/provider-id', id);
    c.classList.add('dragging');
    document.body.classList.add('is-dragging-model');
  };
  c.ondragend = () => {
    c.classList.remove('dragging');
    document.body.classList.remove('is-dragging-model');
    document.querySelectorAll('.model-drop-hover, .drop-hover').forEach(el => el.classList.remove('model-drop-hover', 'drop-hover'));
  };
  c.onclick = () => onPick(c);
  c.oncontextmenu = (e) => {
    e.preventDefault();
    e.stopPropagation();
    showModelChipContextMenu(id, mid, e.clientX, e.clientY);
  };
  return c;
}

function applyModelRoleFromMenu(provId, modelId, role){
  const inModal = CUR_CONFIG_PROV_ID === provId;
  const flashEl = (el) => {
    if (!el) return;
    el.classList.add('flash-applied');
    setTimeout(() => el.classList.remove('flash-applied'), 400);
  };

  if (role === 'title') {
    const sel = document.getElementById('autoNamingModelSelect');
    const val = provId ? (provId + ':' + modelId) : modelId;
    if (sel) {
      const exists = Array.from(sel.options).some(o => o.value === val);
      if (!exists) {
        const pName = typeof provName === 'function' ? provName(provId) : provId;
        const opt = document.createElement('option');
        opt.value = val;
        opt.textContent = modelId + (pName ? (' (' + pName + ')') : '');
        sel.appendChild(opt);
      }
      sel.value = val;
      if (typeof onAutoNamingModelChange === 'function') onAutoNamingModelChange(val);
    }
    if (typeof showToast === 'function') showToast(tUi('Title Generator model updated'));
    return;
  }

  if (inModal) {
    if (role === 'llm') {
      const el = document.getElementById('pcm-lm');
      if (el) { el.value = modelId; PROV_LAST_FOCUSED['modal'] = 'lm'; flashEl(el); }
    } else if (role === 'decision') {
      const el = document.getElementById('pcm-dm');
      if (el) { el.value = modelId; PROV_LAST_FOCUSED['modal'] = 'dm'; flashEl(el); }
    } else if (role === 'advisor') {
      const sw = document.getElementById('pcm-swa');
      const box = document.getElementById('pcm-advisor-fields');
      if (sw && !sw.checked) { sw.checked = true; }
      if (box) { box.style.display = 'block'; }
      const el = document.getElementById('pcm-am');
      if (el) { el.value = modelId; PROV_LAST_FOCUSED['modal'] = 'am'; flashEl(el); }
    }
    return;
  }

  if (role === 'llm' || role === 'decision') {
    const inputEl = document.getElementById((role === 'decision' ? 'dm-' : 'lm-') + provId);
    if (inputEl) {
      inputEl.value = modelId;
      pvSet(provId, role === 'decision' ? 'decision_model' : 'llm_model', modelId);
      flashEl(inputEl);
    }
    if (role === 'llm' && typeof syncActiveModelNameFromState === 'function') {
      syncActiveModelNameFromState();
    }
    if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
  } else if (role === 'advisor') {
    pvSet(provId, 'advisor_model', modelId);
    pvSet(provId, 'active_advisor', true);
    if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
  }
}

function showModelChipContextMenu(provId, modelId, x, y){
  if (typeof showDeciaContextMenu !== 'function') return;
  const reg = (typeof PROVIDER_REGISTRY !== 'undefined' && PROVIDER_REGISTRY[provId]) ? PROVIDER_REGISTRY[provId] : {};
  const items = [
    {
      label: tUi('Copy model name'),
      icon: '<svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
      action: () => {
        if (typeof copyText === 'function') copyText(modelId);
        else if (navigator.clipboard) navigator.clipboard.writeText(modelId).catch(() => {});
        if (typeof showToast === 'function') showToast(tUi('Model name copied'));
      }
    },
    { divider: true },
    {
      label: tUi('Use as LLM'),
      icon: '<svg viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'llm')
    },
    {
      label: tUi('Add to spare'),
      icon: '<svg viewBox="0 0 24 24"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>',
      action: () => addSpareModelFromMenu(provId, modelId)
    }
  ];
  if (!reg.noDecision) {
    items.push({
      label: tUi('Use as Decision'),
      icon: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'decision')
    });
  }
  items.push(
    {
      label: tUi('Use as Advisor'),
      icon: '<svg viewBox="0 0 24 24"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'advisor')
    },
    {
      label: tUi('Use as Title Generator'),
      icon: '<svg viewBox="0 0 24 24"><path d="M4 7V4h16v3"/><path d="M9 20h6"/><path d="M12 4v16"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'title')
    }
  );
  showDeciaContextMenu(items, x, y);
}

function addSpareModelFromMenu(provId, modelId){
  if (!modelId) return;
  const ov = document.getElementById('provConfigOverlay');
  if (ov && ov.classList.contains('open') && CUR_CONFIG_PROV_ID === provId) {
    addPcmBackupRow(modelId, true);
    const list = document.getElementById('pcm-backup-list');
    const last = list ? list.lastElementChild?.querySelector('.pcm-backup-input') : null;
    if (last) {
      last.classList.add('flash-applied');
      setTimeout(() => last.classList.remove('flash-applied'), 400);
    }
    if (typeof showToast === 'function') showToast(tUi('Spare model added'));
    return;
  }
  const p = PSTATE.providers.find(x => x.id === provId);
  if (p) {
    if (!Array.isArray(p.backup_llm_models)) p.backup_llm_models = [];
    if (p.backup_llm_models.length < 20) {
      p.backup_llm_models.push(modelId);
      if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
      if (typeof showToast === 'function') showToast(tUi('Spare model added'));
    }
  }
}

function toggleModalModelSearch(id){
  const cache = PROV_MODELS_CACHE[id];
  const wrap = document.getElementById('pcm-ms-wrap');
  const inp = document.getElementById('pcm-ms-in');
  if (!wrap) return;
  const open = !wrap.classList.contains('open');
  if (open) {
    wrap.classList.add('open');
    if (cache) cache.searchOpen = true;
    if (inp) setTimeout(() => inp.focus(), 60);
  } else {
    clearModalModelSearch(id, true);
  }
}

function onModalModelSearchInput(id, val){
  const cache = PROV_MODELS_CACHE[id];
  if (!cache) return;
  cache.searchQuery = (val || '').trim();
  cache.searchLimit = 20;
  renderProviderModelsForModal(id);
}

function clearModalModelSearch(id, closeBar){
  const cache = PROV_MODELS_CACHE[id];
  const wrap = document.getElementById('pcm-ms-wrap');
  const inp = document.getElementById('pcm-ms-in');
  if (inp) inp.value = '';
  if (cache) {
    cache.searchQuery = '';
    cache.searchLimit = 20;
    if (closeBar) cache.searchOpen = false;
  }
  if (closeBar && wrap) {
    wrap.classList.remove('open');
  }
  renderProviderModelsForModal(id);
}

function showMoreSearchModelsForModal(id){
  if (PROV_MODELS_CACHE[id]) {
    PROV_MODELS_CACHE[id].searchLimit = (PROV_MODELS_CACHE[id].searchLimit || 20) + 20;
    renderProviderModelsForModal(id);
  }
}

function renderProviderModelsForModal(id){
  const cache = PROV_MODELS_CACHE[id];
  if (!cache) return;
  const list = document.getElementById('pcm-ml');
  const foot = document.getElementById('pcm-mf');
  if (!list) return;
  list.innerHTML = '';
  const total = cache.models.length;
  if (!total) {
    list.innerHTML = '<span style="font-size:.75rem;color:var(--text-dim);">' + tUi('No models found.') + '</span>';
    if (foot) foot.style.display = 'none';
    return;
  }
  const q = (cache.searchQuery || '').trim().toLowerCase();
  const isSearching = q.length > 0;
  const pool = isSearching ? cache.models.filter(mid => mid.toLowerCase().includes(q)) : cache.models;
  const activeLimit = isSearching ? (cache.searchLimit || 20) : cache.limit;
  const items = pool.slice(0, activeLimit);
  if (!items.length) {
    list.innerHTML = '<span style="font-size:.75rem;color:var(--text-dim);">' + tUi('No matching models') + '</span>';
    if (foot) foot.style.display = 'none';
    return;
  }
  const metaMap = cache.meta || {};
  items.forEach(mid => {
    const c = buildModelChip(id, mid, metaMap[mid], (chipEl) => {
      const targetRole = PROV_LAST_FOCUSED['modal'] || 'lm';
      const targetInput = ((targetRole === 'lm' || targetRole === 'backup') && PROV_LAST_FOCUSED['modalEl'] && document.body.contains(PROV_LAST_FOCUSED['modalEl']))
        ? PROV_LAST_FOCUSED['modalEl']
        : document.getElementById(targetRole === 'dm' ? 'pcm-dm' : (targetRole === 'am' ? 'pcm-am' : 'pcm-lm'));
      if (targetInput) {
        targetInput.value = mid;
        targetInput.classList.add('flash-applied');
        setTimeout(() => targetInput.classList.remove('flash-applied'), 400);
      }
      markPicked(chipEl);
    });
    list.appendChild(c);
  });
  if (foot) {
    const poolTotal = pool.length;
    if (activeLimit < poolTotal) {
      foot.style.display = 'flex';
      const label = tUi('Show more ({shown} of {total})', { shown: items.length, total: poolTotal });
      const fnName = isSearching ? 'showMoreSearchModelsForModal' : 'showMoreModelsForModal';
      foot.innerHTML = '<button type="button" class="m-loadmore-btn" onclick="' + fnName + '(\'' + id + '\')">'
        + '<svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2;"><polyline points="6 9 12 15 18 9"/></svg>'
        + '<span>' + label + '</span>'
        + '</button>';
    } else {
      foot.style.display = 'none';
      foot.innerHTML = '';
    }
  }
}

function showMoreModelsForModal(id){
  if (PROV_MODELS_CACHE[id]) {
    PROV_MODELS_CACHE[id].limit += 20;
    renderProviderModelsForModal(id);
  }
}

/* ---- picker modal ("Add another") ---- */
function pvSearchPh(){return document.body.getAttribute('data-lang')==='fa'?'جستجو…':'Search…';}
function openProviderPicker(){document.getElementById('pvOverlay').classList.add('open');const si=document.getElementById('pvSearch');si.value='';si.placeholder=pvSearchPh();renderPickList();}
function closeProviderPicker(){document.getElementById('pvOverlay').classList.remove('open');}
function renderPickList(){
  const q=(gv('pvSearch')||'').toLowerCase();
  const list=document.getElementById('pvList');list.innerHTML='';
  const ids = Object.keys(PROVIDER_REGISTRY).filter(id=>{
    const r=PROVIDER_REGISTRY[id];
    return !q || ((r.name+' '+id+' '+r.desc).toLowerCase().indexOf(q)>=0);
  });
  ids.sort((a,b)=>{
    const aMulti = a === 'custom-openai';
    const bMulti = b === 'custom-openai';
    const aAdded = (!aMulti && PSTATE.providers.some(p=>p.id===a)) ? 1 : 0;
    const bAdded = (!bMulti && PSTATE.providers.some(p=>p.id===b)) ? 1 : 0;
    return aAdded - bAdded;
  });
  ids.forEach(id=>{
    const r=PROVIDER_REGISTRY[id];
    const isMulti = (id === 'custom-openai');
    const added=!isMulti && PSTATE.providers.some(p=>p.id===id);
    const b=document.createElement('button');b.className='pv-item'+(added?' added-ap':'');b.disabled=added;
    b.innerHTML='<b style="display:inline-flex;align-items:center;gap:.45rem;">'+providerIconSvg(id)+'<span>'+r.name+'</span></b><div class="pv-item-desc">'+r.desc+'</div>'+(added?'<span class="pv-tag"><span lang-en>Already added</span><span lang-fa>قبلاً اضافه شده</span></span>':'');
    if(!added)b.onclick=()=>{closeProviderPicker();openProviderConfigModal(isMulti ? nextCustomOpenAiId() : id, true);};
    list.appendChild(b);
  });
  if(!list.children.length)list.innerHTML='<div style="font-size:.78rem;color:var(--text-dim);text-align:center;padding:.8rem 0;"><span lang-en>No match.</span><span lang-fa>چیزی یافت نشد.</span></div>';
}

/* Load model list — targets the uniform card fields (per provider) */
function loadModels(id){
const list=document.getElementById('ml-'+id);const box=document.getElementById('mb-'+id);const foot=document.getElementById('mf-'+id);
if(!list||!box)return;
box.classList.add('show');
list.innerHTML='<span style="font-size:.75rem;color:var(--text-dim);"><span lang-en>Loading…</span><span lang-fa>در حال بارگذاری…</span></span>';
if(foot)foot.style.display='none';

fetch('/api/provider_models', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ id: id, host: gv('ph-'+id) })
})
.then(r=>r.json())
.then(d=>{
  const models=d.models||[];
  const meta=d.model_meta||{};
  PROV_MODELS_CACHE[id]={ models: models, meta: meta, limit: 20 };
  renderProviderModels(id);
})
.catch(e=>{
  list.innerHTML='<span style="font-size:.75rem;color:#f88;"><span lang-en>Load failed:</span><span lang-fa>خطا در بارگذاری:</span> '+e+'</span>';
});
}

function renderProviderModels(id){
  const cache=PROV_MODELS_CACHE[id];
  if(!cache)return;
  const list=document.getElementById('ml-'+id);
  const foot=document.getElementById('mf-'+id);
  if(!list)return;
  list.innerHTML='';
  const total=cache.models.length;
  if(!total){
    list.innerHTML='<span style="font-size:.75rem;color:var(--text-dim);"><span lang-en>No models found.</span><span lang-fa>مدلی یافت نشد.</span></span>';
    if(foot)foot.style.display='none';
    return;
  }
  const slice=cache.models.slice(0, cache.limit);
  const metaMap=cache.meta||{};
  slice.forEach(mid=>{
    const c=buildModelChip(id, mid, metaMap[mid], (chipEl)=>{
      applyModelToTarget(id, mid);
      markPicked(chipEl);
    });
    list.appendChild(c);
  });
  if(foot){
    if(cache.limit < total){
      foot.style.display='flex';
      const isFa=document.body.getAttribute('data-lang')==='fa';
      const label=tUi('Show more ({shown} of {total})',{shown:slice.length,total});
      foot.innerHTML='<button type="button" class="m-loadmore-btn" onclick="showMoreModels(\''+id+'\')">'
        +'<svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2;"><polyline points="6 9 12 15 18 9"/></svg>'
        +'<span>'+label+'</span>'
        +'</button>';
    } else {
      foot.style.display='none';
      foot.innerHTML='';
    }
  }
}

function showMoreModels(id){
  if(PROV_MODELS_CACHE[id]){
    PROV_MODELS_CACHE[id].limit += 20;
    renderProviderModels(id);
  }
}

function applyModelToTarget(id, mid){
  const targetRole=PROV_LAST_FOCUSED[id]||'lm';
  const targetInputId=(targetRole==='dm'?'dm-':'lm-')+id;
  const inputEl=document.getElementById(targetInputId);
  if(inputEl){
    inputEl.value=mid;
    pvSet(id, targetRole==='dm'?'decision_model':'llm_model', mid);
    inputEl.classList.add('flash-applied');
    setTimeout(()=>inputEl.classList.remove('flash-applied'), 400);
  }
}
function markPicked(el){el.parentElement.querySelectorAll('.mchip').forEach(c=>c.classList.remove('picked'));el.classList.add('picked');}

/* ---- per-card connection test (uniform: one implementation, any provider) ---- */
const OR_ATTR={'HTTP-Referer':'https://github.com/janlou/Decia','X-OpenRouter-Title':'Decia','X-Title':'Decia'};
/* ---- per-card connection test — probe runs IN THE BACKEND because the
   browser never holds a key; only the card's host/model inputs are sent ---- */
function _runProviderTestProbe(id, role, model, host, onDone){
const r=PROVIDER_REGISTRY[id]||{name:id};
const p=PSTATE.providers.find(x=>x.id===id);
const displayName=(p&&typeof getProviderDisplayName==='function')?getProviderDisplayName(p):(r.name||id);
const effectiveHost=(typeof host==='string'&&host.trim()!=='')?host.trim():((p&&p.host)||gv('ph-'+id)||'');
const locked=(id==='lmstudio')?(effectiveHost===''):!(p&&p.key_set);
if(locked){
  showNativeNotify((id==='lmstudio')?'Set the Host URL first':'Set the API key first');
  if(typeof onDone==='function') onDone(false, 0, 'not configured');
  return null;
}
const roleLabel=role.toUpperCase();
return fetch('/api/provider_test',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id,role:role,model:model,host:effectiveHost})})
.then(r2=>r2.json())
.then(j=>{
  const ok=!!j.ok;
  const st=Number(j.status||0);
  const msg=String(j.msg||'');
  connNotify(displayName,roleLabel,ok,st,msg);
  if(typeof onDone==='function') onDone(ok, st, msg);
})
.catch(()=>{
  connNotifyNet(displayName,roleLabel);
  if(typeof onDone==='function') onDone(false, 0, '');
});
}
function testProvider(id,role,btn){
const p=PSTATE.providers.find(x=>x.id===id);
const locked=(id==='lmstudio')?(gv('ph-'+id).trim()===''):!(p&&p.key_set);
if(locked){showNativeNotify((id==='lmstudio')?'Set the Host URL first':'Set the API key first');return null;}
if(!lockTestUI(btn)){notifyTestBusy();return null;}
const pr=_runProviderTestProbe(id,role,gv((role==='decision'?'dm-':'lm-')+id),gv('ph-'+id));
if(pr) pr.finally(()=>unlockTestUI(btn));
else unlockTestUI(btn);
return pr;}
function testProviderModel(id,role,model,onDone){
return _runProviderTestProbe(id,role,model,'',onDone);
}

/* ---- set-key modal (masked entry; save uploads ONCE, encrypted at rest) ---- */
function openKeyModal(id){
const ov=document.getElementById('kvOverlay');
ov.classList.add('open');ov.dataset.pid=id;
ov.querySelector('#kvTitle').textContent=provName(id);
const inp=document.getElementById('kvInput');
inp.value='';inp.type='password';
setTimeout(()=>{try{inp.focus();}catch(e){}},30);
}
function closeKeyModal(){const ov=document.getElementById('kvOverlay');ov.classList.remove('open');delete ov.dataset.pid;const inp=document.getElementById('kvInput');if(inp)inp.value='';}
function saveProviderKey(){
const ov=document.getElementById('kvOverlay');const id=ov.dataset.pid;
const key=document.getElementById('kvInput').value.trim();
if(!key){showNativeNotify('API key is empty');return;}
fetch('/api/provider_key',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id,key:key})})
.then(r=>r.json()).then(j=>{
if(j.ok){const p=PSTATE.providers.find(x=>x.id===id);if(p)p.key_set=true;closeKeyModal();renderProviders();showNativeNotify(provName(id)+' API key set');}
else{showNativeNotify('Set failed: '+(j.error||'unknown error'));}})
.catch(e=>showNativeNotify('Set error: '+e.message));}

/* Panel-level Test Connection: tests the DECISION role of whichever provider
   currently owns the active decision switch (else the first decision-capable card) */
function panelTestConnection(){
const btn=document.getElementById('btnPanelTest');
if(btn&&btn.dataset.busy)return;
const pd=PSTATE.providers.find(p=>p.active_decision&&!((PROVIDER_REGISTRY[p.id]||{}).noDecision))
||PSTATE.providers.find(p=>!((PROVIDER_REGISTRY[p.id]||{}).noDecision));
if(!pd){showNativeNotify('No decision-capable provider added');return;}
testProvider(pd.id,'decision',btn);
}

async function runActiveConnectionTest(btn){
  if(testBusy){
    if(typeof notifyTestBusy==='function') notifyTestBusy();
    return;
  }
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const decProv = PSTATE.providers.find(p => p.active_decision);
  const llmProv = PSTATE.providers.find(p => p.active_llm);
  const advProv = PSTATE.providers.find(p => p.active_advisor);

  if(!decProv && !llmProv && !advProv){
    showNativeNotify(tUi('No active model (LLM, Decision, or Advisor) is enabled'));
    return;
  }

  const statusEl = document.getElementById('activeConnStatus');
  if(!statusEl) return;

  if(typeof lockTestUI === 'function'){
    if(!lockTestUI(btn)){
      if(typeof notifyTestBusy==='function') notifyTestBusy();
      return;
    }
  } else {
    btnLoadStart(btn);
    testBusy = true;
  }

  const targets = [];
  if(decProv) targets.push({ key: 'Decision', role: 'decision', prov: decProv, model: decProv.decision_model || '', state: 'waiting' });
  if(llmProv) targets.push({ key: 'LLM', role: 'llm', prov: llmProv, model: llmProv.llm_model || '', state: 'waiting' });
  if(advProv) targets.push({ key: 'Advisor', role: 'advisor', prov: advProv, model: advProv.advisor_model || '', state: 'waiting' });

  const renderStatusBadges = () => {
    statusEl.innerHTML = targets.map(t => {
      const cls = t.state === 'ok' ? 'stat-ok' : (t.state === 'fail' ? 'stat-fail' : 'stat-waiting');
      return '<span class="conn-stat-badge ' + cls + '">' + t.key + ' ' + t.state + '</span>';
    }).join('<span class="conn-stat-sep">-</span>');
  };
  renderStatusBadges();

  try {
    for(const t of targets){
      try {
        const res = await fetch('/api/provider_test', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            id: t.prov.id,
            role: t.role,
            model: t.model,
            host: t.prov.host || ''
          })
        });
        const j = await res.json();
        t.state = (j && j.ok) ? 'ok' : 'fail';
      } catch(e) {
        t.state = 'fail';
      }
      renderStatusBadges();
    }
  } finally {
    if(typeof unlockTestUI === 'function'){
      unlockTestUI(btn);
    } else {
      btnLoadEnd(btn);
      testBusy = false;
    }

    const modal = document.getElementById('modal');
    const isModalOpen = modal && modal.classList.contains('open');
    if(!isModalOpen){
      const summary = targets.map(t => t.key + ' ' + t.state).join(' - ');
      if(summary){
        showNativeNotify(tUi('Connection test: ') + summary);
      }
    }
  }
}

/* ---- per-card connection test (uniform: one implementation, any provider) ---- */

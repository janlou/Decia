/* ========================================================
   ui-mind-skills.js — Project mind/rules, modal helpers, i18n helpers, skills management
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== Project Management: Project Memory & Pending Rules Management ===== */
let MIND_STATE = {
  project: '',
  content: '',
  pending: [],
  dreaming_running: false,
  semantic_search_active: false,
  force_semantic_search: false
};
let _editingMindRuleId = null;
let _mindToastTimer = null;
let _mindPollCounter = 0;

function toggleMindDrawer(){
  triggerBottomBtnAnim('#mindBtnFixed');
  const ov = document.getElementById('mindModalOverlay');
  if(!ov) return;
  if(ov.classList.contains('open')){
    closeMindDrawer();
  } else {
    openMindDrawer();
  }
}

async function openMindDrawer(){
  if(typeof SESS_IS_ARCHIVED !== 'undefined' && SESS_IS_ARCHIVED) return;
  const ov = document.getElementById('mindModalOverlay');
  if(!ov) return;
  ov.classList.add('open');
  _editingMindRuleId = null;
  if (typeof fetchProjects === 'function') fetchProjects();
  await refreshProjectMindState();
}

function closeMindDrawer(){
  const ov = document.getElementById('mindModalOverlay');
  if(ov) ov.classList.remove('open');
  _editingMindRuleId = null;
}

async function refreshProjectMindState(){
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = (typeof PROJ_STATE !== 'undefined' && PROJ_STATE && PROJ_STATE.current) ? PROJ_STATE.current : '';
    const url = '/api/projects/mind?session_id=' + encodeURIComponent(sid) + '&project=' + encodeURIComponent(proj);
    const res = await fetch(url);
    const data = await res.json();
    if(data && data.ok){
      MIND_STATE.project = data.project || proj || 'global project';
      MIND_STATE.content = data.content || '';
      MIND_STATE.pending = Array.isArray(data.pending) ? data.pending : [];
      MIND_STATE.dreaming_enabled = !!data.dreaming_enabled;
      MIND_STATE.dreaming_running = !!(data.dreaming_enabled && data.dreaming_running);
      MIND_STATE.require_approval = (data.require_approval === undefined) ? true : !!data.require_approval;
      MIND_STATE.semantic_search_active = !!data.semantic_search_active;
      MIND_STATE.force_semantic_search = !!(data.semantic_search_active && data.force_semantic_search);
      const dChk = document.getElementById('mindDreamingToggle');
      if(dChk) dChk.checked = MIND_STATE.dreaming_enabled;
      const dSpin = document.getElementById('mindDreamSpinner');
      if(dSpin) dSpin.style.display = MIND_STATE.dreaming_running ? 'inline-block' : 'none';
      const aChk = document.getElementById('mindRequireApprovalToggle');
      if(aChk) aChk.checked = MIND_STATE.require_approval;
      syncMindForceSemanticUI();
      if(_editingMindRuleId || _mindNotesEditMode){
        const headerBadge = document.getElementById('mindHeaderBadge');
        if(headerBadge) headerBadge.textContent = String(MIND_STATE.pending.length);
        const viewer = document.getElementById('mindDeciaViewer');
        if(viewer && viewer.value !== MIND_STATE.content) viewer.value = MIND_STATE.content;
        return;
      }
      renderMindUI();
    }
  } catch(err){
    console.error('Failed to fetch project mind state:', err);
  }
}

function renderMindUI(){
  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  const pending = Array.isArray(MIND_STATE.pending) ? MIND_STATE.pending : [];
  const count = pending.length;

  // Button glow and badge counter
  const mindBtn = document.getElementById('mindBtnFixed');
  const badgeCount = document.getElementById('mindBadgeCount');
  if(mindBtn){
    mindBtn.classList.toggle('has-pending', count > 0);
  }
  if(badgeCount){
    badgeCount.textContent = count > 99 ? '99+' : String(count);
    badgeCount.style.display = count > 0 ? 'inline-flex' : 'none';
  }

  // Header badge & project label
  const headerBadge = document.getElementById('mindHeaderBadge');
  if(headerBadge){
    headerBadge.textContent = String(count);
  }
  const mindProjLabel = document.getElementById('mindProjBtnLabel');
  if(mindProjLabel && PROJ_STATE && PROJ_STATE.current){
    mindProjLabel.textContent = PROJ_STATE.current;
  }

  // DECIA.md viewer (read-only)
  const viewer = document.getElementById('mindDeciaViewer');
  if(viewer){
    viewer.value = MIND_STATE.content || '';
    viewer.placeholder = tUi('(DECIA.md is empty)');
  }

  // Pending section visibility (hidden when require_approval is disabled)
  const pendingSec = document.getElementById('mindPendingSection');
  if(pendingSec){
    pendingSec.style.display = (MIND_STATE.require_approval === false) ? 'none' : '';
  }
  const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();

  // Pending list
  const list = document.getElementById('mindPendingList');
  if(!list) return;

  if(count === 0){
    list.innerHTML = `<div class="mind-empty-pending">${tUi('No pending rule suggestions.')}</div>`;
    return;
  }

  list.innerHTML = '';
  pending.forEach(item => {
    const isEditing = (_editingMindRuleId === item.id);
    const row = document.createElement('div');
    row.className = 'mind-pending-row';
    row.id = 'mindRow_' + item.id;

    if(isEditing){
      row.innerHTML = `
        <div style="flex:1;display:flex;align-items:flex-start;min-width:0;">
          <textarea id="mindEditInp_${item.id}" class="mind-edit-input" rows="3" onkeydown="if(event.key==='Enter'&&!event.shiftKey){event.preventDefault();saveEditMindRule('${item.id}');}if(event.key==='Escape')cancelEditMindRule();">${escapeHtml(item.rule)}</textarea>
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-shrink:0;">
          <button type="button" class="mind-btn-action approve" onclick="saveEditMindRule('${item.id}')" title="${tUi('Save')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>
            <span>${tUi('Save')}</span>
          </button>
          <button type="button" class="mind-btn-action edit" onclick="cancelEditMindRule()" title="${tUi('Cancel')}">
            <span>${tUi('Cancel')}</span>
          </button>
        </div>
      `;
    } else {
      row.innerHTML = `
        <div class="mind-rule-text" style="flex:1;min-width:0;line-height:1.45;word-break:break-word;">
          <span style="display:inline-block;margin-right:6px;color:var(--accent);font-weight:700;">•</span>
          <span>${escapeHtml(item.rule)}</span>
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-shrink:0;">
          <button type="button" class="mind-btn-action approve" onclick="approveMindRule('${item.id}')" title="${tUi('Approve & Add to DECIA.md')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>
            <span>${tUi('Approve')}</span>
          </button>
          <button type="button" class="mind-btn-action edit" onclick="startEditMindRule('${item.id}')" title="${tUi('Edit Rule')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>
            <span>${tUi('Edit')}</span>
          </button>
          <button type="button" class="mind-btn-action reject" onclick="rejectMindRule('${item.id}')" title="${tUi('Dismiss')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
            <span>${tUi('Dismiss')}</span>
          </button>
        </div>
      `;
    }
    list.appendChild(row);
  });
}

async function approveMindRule(id){
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = MIND_STATE.project || (typeof PROJ_STATE !== 'undefined' && PROJ_STATE.current ? PROJ_STATE.current : '');
    const res = await fetch('/api/projects/mind/approve', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, project: proj, id: id })
    });
    const d = await res.json();
    if(d && d.ok){
      MIND_STATE.content = d.content || '';
      MIND_STATE.pending = Array.isArray(d.pending) ? d.pending : [];
      renderMindUI();
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      showToast(tUi('Rule added to project memory (DECIA.md)'));
    }
  } catch(e){
    console.error('Failed to approve rule:', e);
  }
}

async function rejectMindRule(id){
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = MIND_STATE.project || (typeof PROJ_STATE !== 'undefined' && PROJ_STATE.current ? PROJ_STATE.current : '');
    const res = await fetch('/api/projects/mind/reject', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, project: proj, id: id })
    });
    const d = await res.json();
    if(d && d.ok){
      MIND_STATE.content = d.content || '';
      MIND_STATE.pending = Array.isArray(d.pending) ? d.pending : [];
      renderMindUI();
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      showToast(tUi('Suggestion dismissed'));
    }
  } catch(e){
    console.error('Failed to reject rule:', e);
  }
}

function startEditMindRule(id){
  _editingMindRuleId = id;
  renderMindUI();
  const inp = document.getElementById('mindEditInp_' + id);
  if(inp){
    inp.focus();
    inp.select();
  }
}

function cancelEditMindRule(){
  _editingMindRuleId = null;
  renderMindUI();
}

async function saveEditMindRule(id){
  const inp = document.getElementById('mindEditInp_' + id);
  if(!inp) return;
  const newRule = inp.value.trim();
  if(!newRule) return;
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = MIND_STATE.project || (typeof PROJ_STATE !== 'undefined' && PROJ_STATE.current ? PROJ_STATE.current : '');
    const res = await fetch('/api/projects/mind/edit', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, project: proj, id: id, rule: newRule })
    });
    const d = await res.json();
    if(d && d.ok){
      _editingMindRuleId = null;
      MIND_STATE.content = d.content || '';
      MIND_STATE.pending = Array.isArray(d.pending) ? d.pending : [];
      renderMindUI();
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      showToast(tUi('Rule suggestion updated'));
    }
  } catch(e){
    console.error('Failed to edit rule:', e);
  }
}

function showMindSuggestionToast(ruleText){
  let el = document.getElementById('mindToast');
  if(!el){
    el = document.createElement('div');
    el.id = 'mindToast';
    el.className = 'mind-toast-pill';
    el.onclick = (e) => {
      if(!e.target.closest('.mind-toast-close')){
        openMindDrawer();
      }
      el.classList.remove('show');
    };
    document.body.appendChild(el);
  }
  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  const cleanRule = (ruleText || '').trim();
  const preview = cleanRule.length > 55 ? cleanRule.slice(0, 52) + '…' : cleanRule;
  el.innerHTML = `
    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="flex-shrink:0;">
      <path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"/>
      <line x1="12" y1="7" x2="12" y2="13"/>
      <line x1="15" y1="10" x2="9" y2="10"/>
    </svg>
    <div style="display:flex;flex-direction:column;gap:1px;min-width:0;max-width:320px;">
      <span style="font-weight:700;font-size:0.75rem;color:var(--accent);">${tUi('Project\'s Memory: New Rule')}</span>
      <span style="font-size:0.74rem;color:var(--text-dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${escapeHtml(cleanRule)}">${escapeHtml(preview)}</span>
    </div>
    <button type="button" class="mind-toast-btn" onclick="openMindDrawer();event.stopPropagation();document.getElementById('mindToast').classList.remove('show');">${tUi('View')}</button>
    <span class="mind-toast-close" style="cursor:pointer;opacity:0.6;font-size:0.85rem;padding:0 2px;margin-left:4px;" onclick="event.stopPropagation();document.getElementById('mindToast').classList.remove('show');">✕</span>
  `;
  el.classList.add('show');
  clearTimeout(_mindToastTimer);
  _mindToastTimer = setTimeout(() => {
    el.classList.remove('show');
  }, 6500);
}

function triggerBottomBtnAnim(btnSelector){
  const btn = document.querySelector(btnSelector);
  if(!btn) return;
  btn.classList.add('kb-anim');
  setTimeout(() => {
    btn.classList.remove('kb-anim');
  }, 650);
}

function openModal(){triggerBottomBtnAnim('.settings-btn-fixed');if(typeof initSettingsAutoSave==='function'){initSettingsAutoSave();}if(typeof LAST_SAVED_SETTINGS!=='undefined'&&LAST_SAVED_SETTINGS){applySettingsData(LAST_SAVED_SETTINGS);}document.getElementById('modal').classList.add('open');if(typeof syncGlassEffects==='function')syncGlassEffects();if(typeof syncLiquidEffects==='function')syncLiquidEffects();const targetTab=PROXY_ERROR_ACTIVE?'network':'general';switchTab(targetTab);syncPendingLang();if(typeof fetchPlatformInfo==='function'){fetchPlatformInfo();}if(typeof initDesktopNotifications==='function'){initDesktopNotifications();}if(typeof reloadSettingsFromBackend==='function'){reloadSettingsFromBackend();}}
function closeModal(){
  if(document.activeElement) document.activeElement.blur();
  document.getElementById('modal').classList.remove('open');
  if(typeof syncGlassEffects==='function')syncGlassEffects();
  if(typeof syncLiquidEffects==='function')syncLiquidEffects();
  if(typeof closeProviderConfigModal==='function') closeProviderConfigModal();
  if(typeof clearProvNodesTestStates==='function') clearProvNodesTestStates();
  if(typeof _autoSaveTimer!=='undefined' && _autoSaveTimer){
    clearTimeout(_autoSaveTimer);
    _autoSaveTimer=null;
  }
  if(typeof syncActiveModelNameFromState==='function') syncActiveModelNameFromState();
  persistCurrentSettingsSilently(() => {
    if(typeof refreshCtx==='function') refreshCtx();
  });
  if(typeof refreshCtx==='function'){
    setTimeout(refreshCtx, 50);
  }
}
const SUPPORTED_LANGS=['en','fa','zh','es','de','fr','ru'];
function checkIconSvg(sz = 13) {
  return `<svg viewBox="0 0 24 24" width="${sz}" height="${sz}" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block;vertical-align:-2px;flex-shrink:0;"><polyline points="20 6 9 17 4 12"/></svg>`;
}

function tUi(enText,vars){
  const lang=(typeof currentLang!=='undefined'&&currentLang)?currentLang:(document.body.getAttribute('data-lang')||'en');
  const dicts=(typeof window!=='undefined'&&window.DECIA_I18N)?window.DECIA_I18N:null;
  const dict=(lang&&lang!=='en'&&dicts)?(dicts[lang]||null):null;
  let out=(dict&&Object.prototype.hasOwnProperty.call(dict,enText))?dict[enText]:enText;
  if(vars){
    for(const k of Object.keys(vars)){
      out=out.split('{'+k+'}').join(String(vars[k]));
    }
  }
  return out;
}
function applyUiTranslations(lang){
  const dicts=(typeof window!=='undefined'&&window.DECIA_I18N)?window.DECIA_I18N:null;
  const dict=(lang&&lang!=='en'&&dicts)?(dicts[lang]||null):null;
  document.querySelectorAll('[lang-en], .t-en').forEach(el=>{
    if(el.dataset.enOrig===undefined){
      if(el.children.length>0){el.dataset.hasHtml='1';return;}
      el.dataset.enOrig=el.textContent;
    }
    if(el.dataset.hasHtml==='1')return;
    const orig=el.dataset.enOrig;
    const key=orig.trim();
    el.textContent=(dict&&dict[key])?dict[key]:orig;
  });
  document.querySelectorAll('[data-tip-en]').forEach(el=>{
    const key=el.dataset.tipEn;
    if(key){el.title=(dict&&dict[key])?dict[key]:key;}
  });
}
function setLang(l){applyLang(l);if(typeof autoSaveSettings==='function')autoSaveSettings(true);}

/* Language: applied only after Save; preview inside modal is reverted on close */
let currentLang='en',pendingLang='en';
function applyLang(l){
  const norm=(l||'en').toString().trim().toLowerCase();
  currentLang=SUPPORTED_LANGS.includes(norm)?norm:'en';
  pendingLang=currentLang;
  document.body.setAttribute('data-lang',currentLang);
  const sel=document.getElementById('langSelect');
  if(sel){
    sel.value=currentLang;
    if(typeof initDeciaSelect==='function')initDeciaSelect(sel);
    if(typeof syncDeciaSelect==='function')syncDeciaSelect(sel);
  }
  try{if(typeof renderProviders==='function')renderProviders();}catch(e){}
  try{if(typeof renderSkillsList==='function')renderSkillsList();}catch(e){}
  try{if(typeof renderMcpServers==='function')renderMcpServers();}catch(e){}
  try{if(typeof renderRecommendedMcpGrid==='function')renderRecommendedMcpGrid();}catch(e){}
  try{if(typeof syncSwitchStatusLabels==='function')syncSwitchStatusLabels();}catch(e){}
  applyUiTranslations(currentLang);
  const phMap={
    zh:{pv:'搜索…',pi:'项目名称（最多32个字符）',si:'搜索消息...'},
    es:{pv:'Buscar…',pi:'Nombre del proyecto (máx. 32 caracteres)',si:'Buscar mensajes...'},
    de:{pv:'Suchen…',pi:'Projektname (max. 32 Zeichen)',si:'Nachrichten suchen...'},
    fr:{pv:'Rechercher…',pi:'Nom du projet (32 car. max)',si:'Rechercher des messages...'},
    ru:{pv:'Поиск…',pi:'Название проекта (макс. 32 симв.)',si:'Поиск сообщений...'},
    fa:{pv:'جستجو…',pi:'نام پروژه (حداکثر ۳۲ کاراکتر)',si:'جستجو در پیام‌ها...'},
    en:{pv:'Search…',pi:'Project name (max 32 chars)',si:'Search messages...'}
  };
  const ph=phMap[currentLang]||phMap.en;
  const pv=document.getElementById('pvSearch');if(pv)pv.placeholder=ph.pv;
  const pi=document.getElementById('newProjNameInput');if(pi)pi.placeholder=ph.pi;
  const si=document.getElementById('chatSearchInput');if(si)si.placeholder=ph.si;
  try{if(typeof updateSearchShortcutsUI==='function')updateSearchShortcutsUI();}catch(e){}
  try{if(typeof syncIntervalUnitLabels==='function')syncIntervalUnitLabels();}catch(e){}
  try{if(typeof updateChatModelBar==='function')updateChatModelBar(CCTX);}catch(e){}
  try{if(typeof updateOpenDirState==='function'&&platformCache)updateOpenDirState(platformCache);}catch(e){}
  try{if(typeof updateNotifPermissionUI==='function')updateNotifPermissionUI();}catch(e){}
  try{document.querySelectorAll('.feature-exclusive-badge').forEach(b=>{b.title=b.dataset.tipEn?tUi(b.dataset.tipEn):(b.dataset.tipFa||'');});}catch(e){}
  try{if(typeof renderMindUI==='function')renderMindUI();}catch(e){}
}
function syncPendingLang(){pendingLang=currentLang;const sel=document.getElementById('langSelect');if(sel){sel.value=currentLang;if(typeof syncDeciaSelect==='function')syncDeciaSelect(sel);}}

/* Tabs */
function switchTab(tab){
if (typeof _pttCapturing !== 'undefined' && _pttCapturing && typeof window._cancelPttCapture === 'function') {
  window._cancelPttCapture();
}
if (tab !== 'providers' && typeof clearProvNodesTestStates === 'function') {
  clearProvNodesTestStates();
}
document.getElementById('tabGeneral').classList.toggle('active',tab==='general');
document.getElementById('tabAppearance').classList.toggle('active',tab==='appearance');
document.getElementById('tabNotifications').classList.toggle('active',tab==='notifications');
document.getElementById('tabProviders').classList.toggle('active',tab==='providers');
if(document.getElementById('tabFeatures')) document.getElementById('tabFeatures').classList.toggle('active',tab==='features');
if(document.getElementById('tabSkills')) document.getElementById('tabSkills').classList.toggle('active',tab==='skills');
document.getElementById('tabMcp').classList.toggle('active',tab==='mcp');
if(document.getElementById('tabNetwork')) document.getElementById('tabNetwork').classList.toggle('active',tab==='network');
document.getElementById('tabPlatform').classList.toggle('active',tab==='platform');
if(document.getElementById('tabUpdates')) document.getElementById('tabUpdates').classList.toggle('active',tab==='updates');
document.getElementById('paneGeneral').classList.toggle('active',tab==='general');
document.getElementById('paneAppearance').classList.toggle('active',tab==='appearance');
document.getElementById('paneNotifications').classList.toggle('active',tab==='notifications');
document.getElementById('paneProviders').classList.toggle('active',tab==='providers');
if(document.getElementById('paneFeatures')) document.getElementById('paneFeatures').classList.toggle('active',tab==='features');
if(document.getElementById('paneSkills')) document.getElementById('paneSkills').classList.toggle('active',tab==='skills');
document.getElementById('paneMcp').classList.toggle('active',tab==='mcp');
if(document.getElementById('paneNetwork')) document.getElementById('paneNetwork').classList.toggle('active',tab==='network');
document.getElementById('panePlatform').classList.toggle('active',tab==='platform');
if(document.getElementById('paneUpdates')) document.getElementById('paneUpdates').classList.toggle('active',tab==='updates');
if(tab==='providers'){ if(typeof applyProvidersViewMode==='function') applyProvidersViewMode(); }
if(tab==='skills'){loadSkillsList(false);}
if(tab==='platform'){fillPlatform();}
if(tab==='updates'){refreshUpdateStatus();}
}

/* ===== Agent Skills Management ===== */
let SKILLS_CACHE = [];
let SKILL_ATTACHED_FILES = [];
let SKILL_PENDING_ZIP = null; // { filename, data_base64 }
let SKILL_SCHEMA_TIMER = null;
let SKILL_DROP_BOUND = false;

function syncSkillsI18n() {
  const map = {
    skillsTabTitle: 'Agent Skills',
    skillsTabDesc: 'Skills teach Decia reusable workflows via SKILL.md folders. Only enabled skill titles and short descriptions are sent in the system prompt; full instructions load on demand.',
    skillsDirLabel: 'Skills Folder:',
    skillsOpenFolderBtn: 'Open Folder',
    skillsAddBtnText: 'Add Skill',
    skillTabLblAdd: 'Add Skill',
    skillTabLblCreate: 'Create Skill',
    skillsRefreshText: 'Refresh',
    addSkillModalTitle: 'Add Skill',
    addSkillIntroText: 'Import an existing skill package (.zip archive or folder containing SKILL.md). Encrypted ZIP archives are also supported.',
    addSkillDropHint: 'Drop .zip file or folder here',
    addSkillPickZipBtn: 'Select .zip File',
    addSkillPwHint: 'This ZIP archive is password-protected. Enter the password to extract it.',
    addSkillPwLabel: 'Archive Password',
    addSkillPwCancelBtn: 'Cancel',
    addSkillPwUnlockBtn: 'Unlock & Import',
    skillNameLbl: 'Skill Name',
    skillDescLbl: 'Short Description (used to decide when to load this skill)',
    skillBodyLbl: 'Instructions (SKILL.md Markdown body)',
    skillAttachLbl: 'Attached Files (references / scripts)',
    skillAttachHint: 'Drop text files here or click to attach',
    skillCancelBtn: 'Cancel',
    skillSaveBtn: 'Save Skill',
  };
  for (const [id, key] of Object.entries(map)) {
    const el = document.getElementById(id);
    if (el) el.textContent = tUi(key);
  }
}

function bindSkillDropzonesOnce() {
  if (SKILL_DROP_BOUND) return;
  SKILL_DROP_BOUND = true;

  const addDz = document.getElementById('addSkillDropzone');
  if (addDz) {
    addDz.addEventListener('dragover', e => { e.preventDefault(); e.stopPropagation(); addDz.classList.add('drag-over'); });
    addDz.addEventListener('dragleave', e => { e.stopPropagation(); addDz.classList.remove('drag-over'); });
    addDz.addEventListener('drop', async e => {
      e.preventDefault();
      e.stopPropagation();
      addDz.classList.remove('drag-over');
      await handleAddSkillDrop(e.dataTransfer);
    });
  }

  const attDz = document.getElementById('skillAttachDropzone');
  if (attDz) {
    attDz.addEventListener('dragover', e => { e.preventDefault(); e.stopPropagation(); attDz.classList.add('drag-over'); });
    attDz.addEventListener('dragleave', e => { e.stopPropagation(); attDz.classList.remove('drag-over'); });
    attDz.addEventListener('drop', async e => {
      e.preventDefault();
      e.stopPropagation();
      attDz.classList.remove('drag-over');
      if (e.dataTransfer && e.dataTransfer.files) {
        await appendSkillAttachedFiles(Array.from(e.dataTransfer.files));
      }
    });
  }

  ['addSkillModalOverlay', 'createSkillModalOverlay'].forEach(mid => {
    const ov = document.getElementById(mid);
    if (ov) {
      ov.addEventListener('dragover', e => { e.preventDefault(); e.stopPropagation(); });
      ov.addEventListener('drop', e => { e.preventDefault(); e.stopPropagation(); });
    }
  });
}

function arrayBufferToBase64(buf) {
  const bytes = new Uint8Array(buf);
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

function togglePwVisibility(btn) {
  const wrap = btn && btn.closest('.pw-wrap');
  const inp = wrap ? wrap.querySelector('input') : null;
  if (!inp) return;
  const show = inp.type === 'password';
  inp.type = show ? 'text' : 'password';
  btn.innerHTML = show
    ? '<svg viewBox="0 0 24 24"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"/><line x1="1" y1="1" x2="23" y2="23"/></svg>'
    : '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
}

function resetPwEye(inputId) {
  const inp = document.getElementById(inputId);
  if (!inp) return;
  inp.type = 'password';
  const btn = inp.closest('.pw-wrap') ? inp.closest('.pw-wrap').querySelector('.pw-eye-btn') : null;
  if (btn) btn.innerHTML = '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
}

function switchSkillModalTab(tab) {
  const isAdd = tab === 'add';
  const bAdd = document.getElementById('skillTabBtnAdd');
  const bCreate = document.getElementById('skillTabBtnCreate');
  const pAdd = document.getElementById('skillTabPaneAdd');
  const pCreate = document.getElementById('skillTabPaneCreate');
  if (bAdd) bAdd.classList.toggle('active', isAdd);
  if (bCreate) bCreate.classList.toggle('active', !isAdd);
  if (pAdd) pAdd.classList.toggle('active', isAdd);
  if (pCreate) pCreate.classList.toggle('active', !isAdd);
  const titleEl = document.getElementById('addSkillModalTitle');
  if (titleEl && !(document.getElementById('skillModalBox') && document.getElementById('skillModalBox').classList.contains('is-edit'))) {
    titleEl.textContent = tUi(isAdd ? 'Add Skill' : 'Create Skill');
  }
  if (!isAdd) {
    setTimeout(() => {
      const inp = document.getElementById('skillEditName');
      if (inp) inp.focus();
    }, 30);
  }
}

let _skillCreateDraft = null;

function saveSkillCreateDraftIfNeeded() {
  const editIdEl = document.getElementById('skillEditId');
  if (editIdEl && editIdEl.value.trim()) return;
  const nEl = document.getElementById('skillEditName');
  const dEl = document.getElementById('skillEditDesc');
  const bEl = document.getElementById('skillEditBody');
  if (!nEl || !dEl || !bEl) return;
  _skillCreateDraft = {
    name: nEl.value || '',
    description: dEl.value || '',
    body: bEl.value || '',
    files: Array.isArray(SKILL_ATTACHED_FILES) ? SKILL_ATTACHED_FILES.map(f => ({ ...f })) : []
  };
}

function resetSkillCreateFields() {
  const errEl = document.getElementById('createSkillErrMsg');
  if (errEl) { errEl.style.display = 'none'; errEl.textContent = ''; }
  const idEl = document.getElementById('skillEditId');
  if (idEl) idEl.value = '';
  const nEl = document.getElementById('skillEditName');
  const dEl = document.getElementById('skillEditDesc');
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  if (_skillCreateDraft) {
    if (nEl) nEl.value = _skillCreateDraft.name || '';
    if (dEl) dEl.value = _skillCreateDraft.description || '';
    if (bEl) bEl.value = _skillCreateDraft.body || '';
    SKILL_ATTACHED_FILES = Array.isArray(_skillCreateDraft.files) ? _skillCreateDraft.files.map(f => ({ ...f })) : [];
  } else {
    SKILL_ATTACHED_FILES = [];
    if (nEl) nEl.value = '';
    if (dEl) dEl.value = '';
    if (bEl) {
      bEl.value = '## Purpose\nDescribe what this skill accomplishes.\n\n## Workflow\n1. Step one\n2. Step two\n\n## Rules & Constraints\n- Key constraints or edge cases';
    }
  }
  renderSkillAttachedFiles();
}

function openAddSkillModal() {
  syncSkillsI18n();
  bindSkillDropzonesOnce();
  SKILL_PENDING_ZIP = null;
  document.getElementById('addSkillPwBox').style.display = 'none';
  document.getElementById('addSkillPwInput').value = '';
  resetPwEye('addSkillPwInput');
  const st = document.getElementById('addSkillStatusMsg');
  st.style.display = 'none';
  st.textContent = '';
  document.getElementById('addSkillZipInput').value = '';
  resetSkillCreateFields();
  const box = document.getElementById('skillModalBox');
  if (box) box.classList.remove('is-edit');
  switchSkillModalTab('add');
  document.getElementById('addSkillModalOverlay').classList.add('open');
}

function closeAddSkillModal() {
  saveSkillCreateDraftIfNeeded();
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  document.getElementById('addSkillModalOverlay').classList.remove('open');
  SKILL_PENDING_ZIP = null;
}

function cancelSkillEditor() {
  const editIdEl = document.getElementById('skillEditId');
  if (!editIdEl || !editIdEl.value.trim()) {
    _skillCreateDraft = null;
  }
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  const modal = document.getElementById('addSkillModalOverlay');
  if (modal) modal.classList.remove('open');
}

function setAddSkillError(msg) {
  const st = document.getElementById('addSkillStatusMsg');
  if (!st) return;
  st.textContent = msg || '';
  st.style.display = msg ? 'block' : 'none';
}

async function handleAddSkillZipPicked(input) {
  const file = input && input.files && input.files[0];
  if (!file) return;
  await importSkillZipFile(file, null);
  input.value = '';
}

async function readEntryFilesRecursive(entry, prefix, out) {
  if (entry.isFile) {
    await new Promise(resolve => {
      entry.file(async file => {
        const buf = await file.arrayBuffer();
        out.push({ path: prefix + file.name, content_base64: arrayBufferToBase64(buf) });
        resolve();
      }, () => resolve());
    });
  } else if (entry.isDirectory) {
    const reader = entry.createReader();
    const entries = await new Promise(resolve => {
      const all = [];
      const readBatch = () => {
        reader.readEntries(batch => {
          if (!batch.length) resolve(all);
          else { all.push(...batch); readBatch(); }
        }, () => resolve(all));
      };
      readBatch();
    });
    for (const child of entries) {
      await readEntryFilesRecursive(child, prefix + entry.name + '/', out);
    }
  }
}

async function handleAddSkillDrop(dt) {
  setAddSkillError('');
  if (!dt) return;
  const items = dt.items ? Array.from(dt.items) : [];
  const entries = items.map(it => (it.webkitGetAsEntry ? it.webkitGetAsEntry() : null)).filter(Boolean);
  const dirEntry = entries.find(e => e.isDirectory);
  if (dirEntry) {
    const files = [];
    await readEntryFilesRecursive(dirEntry, '', files);
    const hasSkillMd = files.some(f => /(^|\/)skill\.md$/i.test(f.path));
    if (!hasSkillMd) {
      setAddSkillError(tUi('No SKILL.md found in the dropped folder'));
      return;
    }
    try {
      const r = await fetch('/api/skills/import_folder', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ folder_name: dirEntry.name, files })
      });
      const d = await r.json();
      if (d && d.ok) {
        SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
        renderSkillsList();
        closeAddSkillModal();
        showNativeNotify(tUi('Skill imported'));
      } else {
        setAddSkillError(tUi((d && d.error) || 'No SKILL.md found inside the imported archive or folder'));
      }
    } catch (err) {
      setAddSkillError(String(err));
    }
    return;
  }

  const file = dt.files && dt.files[0];
  if (file && /\.zip$/i.test(file.name)) {
    await importSkillZipFile(file, null);
  } else {
    setAddSkillError(tUi('Drop a .zip archive or skill folder containing SKILL.md here'));
  }
}

async function importSkillZipFile(file, password) {
  setAddSkillError('');
  const buf = await file.arrayBuffer();
  SKILL_PENDING_ZIP = { filename: file.name, data_base64: arrayBufferToBase64(buf) };
  await submitPendingSkillZip(password);
}

async function retryAddSkillWithPassword() {
  const pw = document.getElementById('addSkillPwInput').value || '';
  await submitPendingSkillZip(pw);
}

async function submitPendingSkillZip(password) {
  if (!SKILL_PENDING_ZIP) return;
  try {
    const r = await fetch('/api/skills/import_zip', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        filename: SKILL_PENDING_ZIP.filename,
        data_base64: SKILL_PENDING_ZIP.data_base64,
        password: password || null
      })
    });
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      renderSkillsList();
      closeAddSkillModal();
      showNativeNotify(tUi('Skill imported'));
    } else if (d && d.needs_password) {
      document.getElementById('addSkillPwBox').style.display = 'block';
      document.getElementById('addSkillPwInput').focus();
      if (d.invalid_password) setAddSkillError(tUi('Incorrect ZIP password'));
    } else {
      setAddSkillError(tUi((d && d.error) || 'No SKILL.md found inside the imported archive or folder'));
    }
  } catch (err) {
    setAddSkillError(String(err));
  }
}

async function loadSkillsList(forceSpin) {
  syncSkillsI18n();
  bindSkillDropzonesOnce();
  const refBtn = document.getElementById('skillsRefreshBtn');
  if (forceSpin && refBtn) refBtn.classList.add('is-spinning');
  try {
    const r = await fetch('/api/skills');
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      const dirEl = document.getElementById('skillsDirPath');
      if (dirEl && d.skills_dir) {
        dirEl.textContent = d.skills_dir;
        dirEl.title = d.skills_dir;
      }
      renderSkillsList();
    }
  } catch (e) {} finally {
    if (refBtn) {
      setTimeout(() => refBtn.classList.remove('is-spinning'), 250);
    }
  }
}

function renderSkillsList() {
  const list = document.getElementById('skillsList');
  if (!list) return;
  if (!SKILLS_CACHE.length) {
    list.innerHTML = `<div class="card-box" style="text-align:center;color:var(--text-dim);font-size:.8rem;padding:1.4rem;grid-column:1/-1;">${escapeHtml(tUi('No skills found in the skills folder yet. Drop a skill folder containing SKILL.md here or click Create Skill.'))}</div>`;
    return;
  }
  list.innerHTML = SKILLS_CACHE.map(s => {
    const badges = [
      s.is_builtin ? `<span class="badge" style="font-size:.64rem;background:color-mix(in srgb, var(--accent2) 15%, transparent);color:var(--accent2);border-color:color-mix(in srgb, var(--accent2) 30%, transparent);">${escapeHtml(tUi('Built-in'))}</span>` : '',
      (!s.is_builtin && s.has_scripts) ? '<span class="badge" style="font-size:.64rem;opacity:.85;">scripts/</span>' : '',
      (!s.is_builtin && s.has_references) ? '<span class="badge" style="font-size:.64rem;opacity:.85;">references/</span>' : ''
    ].filter(Boolean).join('');
    const delBtn = !s.is_builtin
      ? `<button type="button" class="prov-remove" title="${escapeHtml(tUi('Delete'))}" onclick="deleteSkillItem(event, '${escapeHtml(s.id)}')">${animDeleteIconSvg(14)}</button>`
      : '<span></span>';
    const editBtn = (!s.is_builtin && s.is_decia_created)
      ? `<button type="button" class="prov-btn-config" onclick="openSkillEditor('${escapeHtml(s.id)}')"><svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg><span>${escapeHtml(tUi('Edit'))}</span></button>`
      : '';
    return `
      <div class="prov-card-compact card-box skill-card" data-id="${escapeHtml(s.id)}">
        <div class="prov-card-header">
          <div style="display:flex;align-items:center;gap:.48rem;min-width:0;flex:1;">
            <span class="prov-dot ${s.enabled ? 'on' : ''}"></span>
            <span class="prov-name" style="font-weight:700;font-size:.86rem;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${escapeHtml(s.name)}">${escapeHtml(s.name)}</span>
          </div>
          <label class="switch" style="flex-shrink:0;" title="${escapeHtml(s.name)}">
            <input type="checkbox" ${s.enabled ? 'checked' : ''} onchange="toggleSkillEnabled('${escapeHtml(s.id)}', this.checked)">
            <span class="slider"></span>
          </label>
        </div>
        <div style="display:flex;align-items:center;gap:.35rem;flex-wrap:wrap;margin-top:.32rem;">
          <code style="font-size:.67rem;opacity:.68;background:rgba(255,255,255,0.05);padding:.1rem .38rem;border-radius:4px;">${escapeHtml(s.id)}${s.is_builtin ? '' : '/'}</code>
          ${badges}
        </div>
        <p class="skill-card-desc" title="${escapeHtml(s.description || '')}">${escapeHtml(s.description || '')}</p>
        <div class="prov-card-footer">
          ${delBtn}
          ${editBtn}
        </div>
      </div>`;
  }).join('');
}

async function toggleSkillEnabled(id, enabled) {
  const card = document.querySelector(`.skill-card[data-id="${id}"]`);
  if (card) {
    const dot = card.querySelector('.prov-dot');
    if (dot) dot.classList.toggle('on', !!enabled);
  }
  try {
    const r = await fetch('/api/skills/toggle', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, enabled })
    });
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : SKILLS_CACHE;
      showNativeNotify(tUi(enabled ? 'Skill enabled' : 'Skill disabled'));
    }
  } catch (e) {}
  if (Array.isArray(MCP_SERVERS)) {
    let changedMcp = false;
    MCP_SERVERS.forEach(m => {
      const isLinked = (m.linked_skill === id) || ((id === 'forma' || id === 'decia-kroma') && m.id === id);
      if (isLinked && Boolean(m.enabled) !== Boolean(enabled)) {
        m.enabled = !!enabled;
        changedMcp = true;
        const mCard = document.querySelector(`.mcp-card[data-id="${m.id}"]`);
        if (mCard) {
          const mChk = mCard.querySelector('.mcp-enabled-chk');
          if (mChk) mChk.checked = !!enabled;
          const mDot = mCard.querySelector('.prov-dot');
          if (mDot) mDot.classList.toggle('on', !!enabled);
        }
      }
    });
    if (changedMcp && typeof persistCurrentSettingsSilently === 'function') {
      persistCurrentSettingsSilently();
    }
  }
}

function classifySkillFileSubdir(filename) {
  return /\.(py|sh|js|ts|ps1|bat|cmd|rb|pl)$/i.test(filename) ? 'scripts' : 'references';
}

async function handleSkillFilesPicked(input) {
  if (input && input.files && input.files.length) {
    await appendSkillAttachedFiles(Array.from(input.files));
    input.value = '';
  }
}

async function appendSkillAttachedFiles(files) {
  for (const f of files) {
    if (f.size > 2 * 1024 * 1024) continue;
    const content = await f.text();
    const subdir = classifySkillFileSubdir(f.name);
    const idx = SKILL_ATTACHED_FILES.findIndex(x => x.name === f.name && x.subdir === subdir);
    if (idx >= 0) {
      SKILL_ATTACHED_FILES[idx].content = content;
    } else {
      SKILL_ATTACHED_FILES.push({ name: f.name, subdir, description: '', content });
    }
  }
  renderSkillAttachedFiles();
  scheduleSyncSkillSchema();
}

function renderSkillAttachedFiles() {
  const wrap = document.getElementById('skillAttachedFilesList');
  if (!wrap) return;
  if (!SKILL_ATTACHED_FILES.length) {
    wrap.innerHTML = '';
    return;
  }
  wrap.innerHTML = SKILL_ATTACHED_FILES.map((f, idx) => `
    <div class="skill-file-row" data-idx="${idx}">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:.5rem;">
        <div style="display:flex;align-items:center;gap:.3rem;min-width:0;">
          <code style="font-size:.73rem;font-weight:600;">${escapeHtml(f.subdir)}/${escapeHtml(f.name)}</code>
          <span class="req-star" title="Required">*</span>
        </div>
        <button type="button" class="dir-btn" style="padding:.12rem .42rem;font-size:.7rem;color:#ef4444;" onclick="removeSkillAttachedFile(${idx})">✕</button>
      </div>
      <textarea rows="2" maxlength="240" placeholder="${escapeHtml(tUi('Required description for this file...'))}" oninput="updateSkillFileDesc(${idx}, this.value, this)">${escapeHtml(f.description || '')}</textarea>
    </div>
  `).join('');
}

function updateSkillFileDesc(idx, val, inpEl) {
  if (!SKILL_ATTACHED_FILES[idx]) return;
  SKILL_ATTACHED_FILES[idx].description = val;
  if (inpEl && inpEl.closest('.skill-file-row')) {
    inpEl.closest('.skill-file-row').classList.toggle('missing-desc', !val.trim());
  }
  scheduleSyncSkillSchema();
}

function removeSkillAttachedFile(idx) {
  SKILL_ATTACHED_FILES.splice(idx, 1);
  renderSkillAttachedFiles();
  scheduleSyncSkillSchema();
}

function scheduleSyncSkillSchema() {
  clearTimeout(SKILL_SCHEMA_TIMER);
  SKILL_SCHEMA_TIMER = setTimeout(async () => {
    const bodyEl = document.getElementById('skillEditBody');
    if (!bodyEl) return;
    try {
      const r = await fetch('/api/skills/sync_schema', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ body: bodyEl.value || '', files: SKILL_ATTACHED_FILES })
      });
      const d = await r.json();
      if (d && d.ok && typeof d.body === 'string') {
        bodyEl.value = d.body;
      }
    } catch (e) {}
  }, 260);
}

async function openSkillEditor(id) {
  syncSkillsI18n();
  bindSkillDropzonesOnce();
  const modal = document.getElementById('addSkillModalOverlay');
  if (!modal) return;
  const box = document.getElementById('skillModalBox');
  if (box) box.classList.toggle('is-edit', !!id);
  const errEl = document.getElementById('createSkillErrMsg');
  errEl.style.display = 'none';
  errEl.textContent = '';
  const titleEl = document.getElementById('addSkillModalTitle');
  if (titleEl) titleEl.textContent = tUi(id ? 'Edit Skill' : 'Create Skill');
  document.getElementById('skillEditId').value = id || '';
  SKILL_ATTACHED_FILES = [];

  if (!id) {
    resetSkillCreateFields();
    switchSkillModalTab('create');
    modal.classList.add('open');
    return;
  }

  switchSkillModalTab('create');
  try {
    const r = await fetch('/api/skills/get', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id })
    });
    const d = await r.json();
    if (d && d.ok) {
      document.getElementById('skillEditName').value = d.name || '';
      document.getElementById('skillEditDesc').value = d.description || '';
      document.getElementById('skillEditBody').value = d.body || '';
      SKILL_ATTACHED_FILES = Array.isArray(d.files) ? d.files : [];
      renderSkillAttachedFiles();
      modal.classList.add('open');
    }
  } catch (e) {}
}

function closeSkillEditor() {
  saveSkillCreateDraftIfNeeded();
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  const modal = document.getElementById('addSkillModalOverlay');
  if (modal) modal.classList.remove('open');
}

async function saveSkillFromEditor() {
  const errEl = document.getElementById('createSkillErrMsg');
  errEl.style.display = 'none';
  const id = (document.getElementById('skillEditId').value || '').trim();
  const name = (document.getElementById('skillEditName').value || '').trim();
  const description = (document.getElementById('skillEditDesc').value || '').trim();
  const body = document.getElementById('skillEditBody').value || '';

  if (!name) {
    errEl.textContent = tUi('Skill name is required');
    errEl.style.display = 'block';
    return;
  }
  let missingIdx = -1;
  SKILL_ATTACHED_FILES.forEach((f, idx) => {
    const row = document.querySelector(`#skillAttachedFilesList .skill-file-row[data-idx="${idx}"]`);
    const empty = !(f.description || '').trim();
    if (row) row.classList.toggle('missing-desc', empty);
    if (empty && missingIdx < 0) missingIdx = idx;
  });
  if (missingIdx >= 0) {
    errEl.textContent = tUi('Please enter a description for every attached file');
    errEl.style.display = 'block';
    return;
  }

  try {
    const r = await fetch('/api/skills/save', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        id: id || null,
        name,
        description,
        body,
        files: SKILL_ATTACHED_FILES
      })
    });
    const d = await r.json();
    if (d && d.ok) {
      if (!id) _skillCreateDraft = null;
      const bEl = document.getElementById('skillEditBody');
      if (bEl) bEl.style.height = '';
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      const modal = document.getElementById('addSkillModalOverlay');
      if (modal) modal.classList.remove('open');
      renderSkillsList();
      showNativeNotify(tUi('Skill saved'));
    } else {
      errEl.textContent = (d && d.error) || 'Save failed';
      errEl.style.display = 'block';
    }
  } catch (e) {
    errEl.textContent = String(e);
    errEl.style.display = 'block';
  }
}

async function deleteSkillItem(ev, id) {
  const btn = ev.currentTarget;
  ev.stopPropagation();
  const skillObj = (SKILLS_CACHE || []).find(s => s.id === id);
  if (skillObj && skillObj.linked_mcp_id) {
    openDepDeleteModal({
      itemName: skillObj.name || id,
      depName: skillObj.linked_mcp_name || skillObj.linked_mcp_id,
      depSectionEn: 'MCP Servers',
      depSectionFa: 'سرورهای MCP',
      onConfirm: async () => {
        try {
          const r = await fetch('/api/skills/delete', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ id })
          });
          const d = await r.json();
          if (d && d.ok) {
            SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
            renderSkillsList();
            if (d.deleted_mcp_id) {
              MCP_SERVERS = (MCP_SERVERS || []).filter(x => x.id !== d.deleted_mcp_id);
              renderMcpServers();
              if (typeof loadRecommendedMcps === 'function') loadRecommendedMcps();
            }
            showNativeNotify(tUi('Skill deleted'));
          }
        } catch (e) {}
      }
    });
    return;
  }
  if (btn.dataset.arm !== '1') {
    btn.dataset.arm = '1';
    btn.classList.add('armed');
    btn.textContent = tUi('Confirm delete?');
    setTimeout(() => {
      if (btn.dataset.arm === '1') {
        delete btn.dataset.arm;
        btn.classList.remove('armed');
        btn.innerHTML = animDeleteIconSvg(14);
      }
    }, 3800);
    return;
  }
  try {
    const r = await fetch('/api/skills/delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id })
    });
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      renderSkillsList();
      if (d.deleted_mcp_id) {
        MCP_SERVERS = (MCP_SERVERS || []).filter(x => x.id !== d.deleted_mcp_id);
        renderMcpServers();
        if (typeof loadRecommendedMcps === 'function') loadRecommendedMcps();
      }
      showNativeNotify(tUi('Skill deleted'));
    }
  } catch (e) {}
}

async function openSkillsFolder() {
  try {
    await fetch('/api/skills/open_dir', { method: 'POST' });
  } catch (e) {}
}

/* ========================================================
   ui-automations.js — Automations drawer, schedule form and list
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ========================================================
   AUTOMATIONS & RECURRING LOOPS MANAGER
   ======================================================== */
window.AUTOMATION_STATE = {
  automations: [],
  lastSeenEventTs: 0
};

function toggleAutomationDrawer(){
  triggerBottomBtnAnim('.automation-btn-fixed');
  const ov = document.getElementById('automationModalOverlay');
  if(!ov) return;
  if(ov.classList.contains('open')){
    closeAutomationDrawer();
  } else {
    openAutomationDrawer();
  }
}

async function openAutomationDrawer(){
  const ov = document.getElementById('automationModalOverlay');
  if(!ov) return;
  ov.classList.add('open');
  cancelAutomationForm();
  await refreshAutomationsList();
}

function closeAutomationDrawer(){
  const ov = document.getElementById('automationModalOverlay');
  if(ov) ov.classList.remove('open');
}

function syncIntervalUnitLabels(){
  const sel = document.getElementById('autoFormIntervalUnit');
  if(!sel) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const cur = sel.value || 'm';
  sel.innerHTML = `
    <option value="m">${tUi('Minutes')}</option>
    <option value="h">${tUi('Hours')}</option>
    <option value="d">${tUi('Days')}</option>
  `;
  sel.value = cur;
  if(typeof initDeciaSelect === 'function') initDeciaSelect(sel);
  if(typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
}

function setAutoScheduleType(type){
  const t = (type === 'daily') ? 'daily' : 'interval';
  const hidden = document.getElementById('autoFormScheduleType');
  if(hidden) hidden.value = t;
  const intField = document.getElementById('autoFormIntervalField');
  const dailyField = document.getElementById('autoFormDailyField');
  if(intField) intField.style.display = (t === 'daily') ? 'none' : '';
  if(dailyField) dailyField.style.display = (t === 'daily') ? '' : 'none';
  const bInt = document.getElementById('autoSchedBtnInterval');
  const bDay = document.getElementById('autoSchedBtnDaily');
  if(bInt) bInt.classList.toggle('active', t === 'interval');
  if(bDay) bDay.classList.toggle('active', t === 'daily');
}

window._autoFormDraft = null;

function saveAutoFormDraft(){
  const ov = document.getElementById('autoFormModalOverlay');
  if(!ov || !ov.classList.contains('open')) return;
  window._autoFormDraft = {
    id: document.getElementById('autoFormId')?.value || '',
    name: document.getElementById('autoFormName')?.value || '',
    session_id: document.getElementById('autoFormSession')?.value || '',
    schedule_type: (document.getElementById('autoFormScheduleType')?.value === 'daily') ? 'daily' : 'interval',
    interval_num: document.getElementById('autoFormIntervalNum')?.value || '30',
    interval_unit: document.getElementById('autoFormIntervalUnit')?.value || 'm',
    daily_time: document.getElementById('autoFormDailyTime')?.value || '09:00',
    max_runs: document.getElementById('autoFormMaxRuns')?.value || '',
    prompt: document.getElementById('autoFormPrompt')?.value || ''
  };
}

function closeAutomationFormModal(){
  saveAutoFormDraft();
  const ov = document.getElementById('autoFormModalOverlay');
  if(ov) ov.classList.remove('open');
}

function openNewAutomationForm(){
  const ov = document.getElementById('autoFormModalOverlay');
  if(ov) ov.classList.add('open');
  const title = document.getElementById('autoFormTitle');
  if(title) title.innerHTML = '<span lang-en>Create Automation</span><span lang-fa>ایجاد اتوماسیون جدید</span>';
  syncIntervalUnitLabels();
  const d = (window._autoFormDraft && !window._autoFormDraft.id) ? window._autoFormDraft : null;
  document.getElementById('autoFormId').value = '';
  document.getElementById('autoFormName').value = d ? d.name : '';
  document.getElementById('autoFormIntervalNum').value = d ? d.interval_num : '30';
  const dtEl = document.getElementById('autoFormDailyTime');
  if(dtEl) dtEl.value = d ? d.daily_time : '09:00';
  setAutoScheduleType(d ? d.schedule_type : 'interval');
  document.getElementById('autoFormPrompt').value = d ? d.prompt : '';
  document.getElementById('autoFormMaxRuns').value = d ? d.max_runs : '';
  const unitSel = document.getElementById('autoFormIntervalUnit');
  if(unitSel){
    unitSel.value = d ? d.interval_unit : 'm';
    if(typeof initDeciaSelect === 'function') initDeciaSelect(unitSel);
    if(typeof syncDeciaSelect === 'function') syncDeciaSelect(unitSel);
  }
  populateSessionDropdown('autoFormSession', (d && d.session_id) ? d.session_id : ((typeof SESS!=='undefined'&&SESS)?SESS.id:null));
}

function openEditAutomationForm(id){
  const auto = (window.AUTOMATION_STATE.automations || []).find(a => a.id === id);
  if(!auto) return;
  const ov = document.getElementById('autoFormModalOverlay');
  if(ov) ov.classList.add('open');
  const title = document.getElementById('autoFormTitle');
  if(title) title.innerHTML = '<span lang-en>Edit Automation</span><span lang-fa>ویرایش اتوماسیون</span>';
  syncIntervalUnitLabels();
  const d = (window._autoFormDraft && window._autoFormDraft.id === auto.id) ? window._autoFormDraft : null;
  document.getElementById('autoFormId').value = auto.id;
  document.getElementById('autoFormName').value = d ? d.name : (auto.name || '');
  document.getElementById('autoFormMaxRuns').value = d ? d.max_runs : (auto.max_runs || '');

  const schedType = d ? d.schedule_type : ((auto.schedule_type === 'daily') ? 'daily' : 'interval');
  setAutoScheduleType(schedType);
  const dtEl = document.getElementById('autoFormDailyTime');
  if(dtEl) dtEl.value = d ? d.daily_time : (auto.daily_time || '09:00');
  const unitSel = document.getElementById('autoFormIntervalUnit');
  if(d){
    document.getElementById('autoFormIntervalNum').value = d.interval_num;
    if(unitSel) unitSel.value = d.interval_unit;
  } else {
    let secs = auto.interval_secs || 1800;
    if(secs >= 86400 && secs % 86400 === 0){
      document.getElementById('autoFormIntervalNum').value = secs / 86400;
      if(unitSel) unitSel.value = 'd';
    } else if(secs >= 3600 && secs % 3600 === 0){
      document.getElementById('autoFormIntervalNum').value = secs / 3600;
      if(unitSel) unitSel.value = 'h';
    } else {
      document.getElementById('autoFormIntervalNum').value = Math.max(5, Math.round(secs / 60));
      if(unitSel) unitSel.value = 'm';
    }
  }
  if(unitSel){
    if(typeof initDeciaSelect === 'function') initDeciaSelect(unitSel);
    if(typeof syncDeciaSelect === 'function') syncDeciaSelect(unitSel);
  }

  document.getElementById('autoFormPrompt').value = d ? d.prompt : (auto.prompt || '');
  populateSessionDropdown('autoFormSession', (d && d.session_id) ? d.session_id : auto.session_id);
}

function cancelAutomationForm(){
  window._autoFormDraft = null;
  const ov = document.getElementById('autoFormModalOverlay');
  if(ov) ov.classList.remove('open');
}

function populateSessionDropdown(selectId, defaultSessionId){
  const sel = document.getElementById(selectId);
  if(!sel) return;
  sel.innerHTML = '';

  fetch('/api/sessions').then(r => r.json()).then(data => {
    const allSessions = (data && Array.isArray(data.sessions)) ? data.sessions : [];
    const sessions = allSessions.filter(s => !s.archived);
    let currentFound = false;
    for(const s of sessions){
      const opt = document.createElement('option');
      opt.value = s.id;
      const isCur = (typeof SESS!=='undefined' && SESS && s.id === SESS.id);
      opt.textContent = (s.name || s.id) + (isCur ? ' (Current)' : '');
      if(s.id === defaultSessionId || (!defaultSessionId && isCur)){
        opt.selected = true;
        currentFound = true;
      }
      sel.appendChild(opt);
    }
    const isCurArchived = (typeof SESS !== 'undefined' && SESS && SESS.id)
      ? allSessions.some(s => s.id === SESS.id && s.archived)
      : false;
    if(!currentFound && typeof SESS!=='undefined' && SESS && SESS.id && !isCurArchived && !SESS.archived){
      const opt = document.createElement('option');
      opt.value = SESS.id;
      opt.textContent = (SESS.name || SESS.id) + ' (Current)';
      opt.selected = true;
      sel.appendChild(opt);
    } else if(sel.options.length === 0){
      const opt = document.createElement('option');
      opt.value = '';
      opt.disabled = true;
      opt.selected = true;
      const isFa = document.body.getAttribute('data-lang') === 'fa';
      opt.textContent = tUi('No active sessions');
      sel.appendChild(opt);
    }
    if(typeof initDeciaSelect === 'function') initDeciaSelect(sel);
    if(typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
  }).catch(()=>{});
  if(typeof initDeciaSelect === 'function') initDeciaSelect(sel);
  if(typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
}

async function submitAutomationForm(){
  const id = document.getElementById('autoFormId').value;
  const name = document.getElementById('autoFormName').value.trim();
  const sessionId = document.getElementById('autoFormSession').value;
  const schedule_type = (document.getElementById('autoFormScheduleType')?.value === 'daily') ? 'daily' : 'interval';
  const daily_time = (document.getElementById('autoFormDailyTime')?.value || '').trim();
  const intVal = parseInt(document.getElementById('autoFormIntervalNum').value) || 30;
  const intUnit = document.getElementById('autoFormIntervalUnit').value;
  const prompt = document.getElementById('autoFormPrompt').value.trim();
  const maxRunsRaw = document.getElementById('autoFormMaxRuns').value.trim();
  const max_runs = maxRunsRaw ? (parseInt(maxRunsRaw) || null) : null;

  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(!name){
    showNativeNotify(tUi('Automation name cannot be empty'));
    return;
  }
  if(!sessionId){
    showNativeNotify(tUi('Please select a session'));
    return;
  }
  if(schedule_type === 'daily' && !/^\d{1,2}:\d{2}$/.test(daily_time)){
    showNativeNotify(tUi('Time (24h)') + ' (HH:MM)');
    return;
  }

  let multiplier = 60;
  if(intUnit === 'h') multiplier = 3600;
  else if(intUnit === 'd') multiplier = 86400;

  let interval_secs = (schedule_type === 'daily') ? 86400 : (intVal * multiplier);
  if(schedule_type !== 'daily' && interval_secs < 300) interval_secs = 300;

  try {
    const res = await fetch('/api/automations', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({
        id: id || undefined,
        name,
        session_id: sessionId,
        interval_secs,
        schedule_type,
        daily_time: (schedule_type === 'daily') ? daily_time : null,
        prompt: prompt || null,
        max_runs,
        enabled: true
      })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify(tUi('Automation saved successfully'));
      cancelAutomationForm();
      await refreshAutomationsList();
    } else {
      showNativeNotify(d.error || 'Failed to save automation');
    }
  } catch(e){
    showNativeNotify('Error: ' + e.message);
  }
}

async function toggleAutomationEnabled(id){
  try {
    const res = await fetch('/api/automations/toggle', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id })
    });
    const d = await res.json();
    if(d.ok){
      await refreshAutomationsList();
    } else if(d.error) {
      showNativeNotify(d.error);
    }
  } catch(e){}
}

async function runAutomationNow(id){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const auto = (window.AUTOMATION_STATE.automations || []).find(a => a.id === id);
  const targetSession = auto ? auto.session_id : null;
  try {
    const res = await fetch('/api/automations/run_now', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify(tUi('Automation triggered'));
      setTimeout(refreshAutomationsList, 600);
      // Strictly sync ONLY if the user is CURRENTLY looking at this exact target session!
      if(targetSession && typeof SESS !== 'undefined' && SESS && SESS.id === targetSession){
        syncActiveSessionEvents(targetSession);
        startActiveSessionSync(targetSession);
      }
    } else if(d.error) {
      showNativeNotify(d.error);
      await refreshAutomationsList();
    }
  } catch(e){}
}

let _pendingDeleteAutoId = null;
let _pendingDeleteTimer = null;

function resetAllDeleteButtonsUI(){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  document.querySelectorAll('.auto-act-btn.delete-pending').forEach(b => {
    b.classList.remove('delete-pending');
    b.innerHTML = animDeleteIconSvg(12);
    b.title = tUi('Delete');
  });
}

function cancelDeleteConfirmation(){
  if(_pendingDeleteTimer){
    clearTimeout(_pendingDeleteTimer);
    _pendingDeleteTimer = null;
  }
  _pendingDeleteAutoId = null;
  resetAllDeleteButtonsUI();
}

async function deleteAutomationItem(btn, id){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(_pendingDeleteAutoId === id){
    // Second click within window: perform deletion!
    cancelDeleteConfirmation();
    try {
      const res = await fetch('/api/automations/delete', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({ id })
      });
      const d = await res.json();
      if(d.ok){
        showNativeNotify(tUi('Automation deleted'));
        await refreshAutomationsList();
      }
    } catch(e){}
    return;
  }

  // First click: prompt inline on button (no browser modal/confirm)
  cancelDeleteConfirmation();
  _pendingDeleteAutoId = id;

  if(btn){
    btn.classList.add('delete-pending');
    btn.innerHTML = `<span style="font-size:0.68rem;font-weight:700;color:#fff;">${tUi('Confirm?')}</span>`;
    btn.title = tUi('Click again to confirm delete');

    btn.onmouseleave = () => {
      if(_pendingDeleteAutoId !== id) return;
      if(_pendingDeleteTimer) clearTimeout(_pendingDeleteTimer);
      _pendingDeleteTimer = setTimeout(() => {
        if(_pendingDeleteAutoId === id){
          cancelDeleteConfirmation();
        }
      }, 3000);
    };

    btn.onmouseenter = () => {
      if(_pendingDeleteAutoId === id && _pendingDeleteTimer){
        clearTimeout(_pendingDeleteTimer);
        _pendingDeleteTimer = null;
      }
    };
  }
}

async function refreshAutomationsList(){
  try {
    const res = await fetch('/api/automations');
    const d = await res.json();
    const list = (d && Array.isArray(d.automations)) ? d.automations : [];
    window.AUTOMATION_STATE.automations = list;

    const countEl = document.getElementById('automationTotalCount');
    if(countEl) countEl.textContent = list.length;

    const hasEnabled = list.some(a => a.enabled);
    const dot = document.getElementById('automationDot');
    if(dot) dot.classList.toggle('active', hasEnabled);

    const emptyEl = document.getElementById('autoEmptyState');
    const cardsEl = document.getElementById('autoCardsList');
    if(!cardsEl) return;

    if(list.length === 0){
      if(emptyEl) emptyEl.style.display = 'flex';
      cardsEl.innerHTML = '';
      return;
    }

    if(emptyEl) emptyEl.style.display = 'none';

    const now = Date.now();
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    let html = '';
    for(const a of list){
      const isDaily = (a.schedule_type === 'daily' && a.daily_time);
      const schedBadge = isDaily
        ? `<span class="auto-badge daily" title="${tUi('Daily at')} ${escapeHtml(a.daily_time)}"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15.5 14"/></svg> ${escapeHtml(a.daily_time)}</span>`
        : `<span class="auto-badge interval">${(a.interval_secs >= 86400) ? (Math.round(a.interval_secs/86400) + 'd') : (a.interval_secs >= 3600) ? (Math.round(a.interval_secs/3600) + 'h') : (Math.round(a.interval_secs/60) + 'm')}</span>`;

      let statusClass = !a.enabled ? 'status-paused' :
                        (a.last_status === 'running') ? 'status-running' :
                        (a.last_status === 'waiting') ? 'status-waiting' :
                        (a.last_status === 'failed') ? 'status-failed' : 'status-success';

      let statusText = !a.enabled ? tUi('PAUSED') :
                       (a.last_status === 'running') ? tUi('RUNNING') :
                       (a.last_status === 'waiting') ? tUi('WAITING') :
                       (a.last_status === 'failed') ? tUi('FAILED') : tUi('ACTIVE');

      let nextStr = '—';
      if(a.enabled && a.next_run_at){
        const diffMs = a.next_run_at - now;
        if(diffMs <= 0){
          nextStr = tUi('Due now');
        } else {
          const diffMins = Math.ceil(diffMs / 60000);
          nextStr = diffMins > 60 ? (Math.floor(diffMins/60) + 'h ' + (diffMins%60) + 'm') : (diffMins + 'm');
        }
      }

      let lastRunStr = tUi('Never');
      if(a.last_run_at){
        const agoMins = Math.floor((now - a.last_run_at) / 60000);
        lastRunStr = agoMins < 1 ? tUi('Just now') : (agoMins < 60 ? (agoMins + 'm') : (Math.floor(agoMins/60) + 'h'));
      }

      const promptBadge = a.prompt
        ? `<span class="auto-badge interval" style="display:inline-flex;align-items:center;gap:4px;"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg> <span>${tUi('Prompt')}</span></span>`
        : `<span class="auto-badge interval" style="display:inline-flex;align-items:center;gap:4px;"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><path d="M21.5 2v6h-6M21.34 15.57a10 10 0 1 1-.57-8.38l5.67-5.67"/></svg> <span>${tUi('Sync')}</span></span>`;

      const runsInfo = a.max_runs
        ? `<span>${tUi('Runs: ')}<b>${a.run_count || 0}/${a.max_runs}</b></span>`
        : (a.run_count ? `<span>${tUi('Runs: ')}<b>${a.run_count}</b></span>` : '');

      const isSessArch = !!a.session_archived;
      const disAttr = isSessArch ? 'disabled style="opacity:0.45;cursor:not-allowed;"' : '';
      html += `
        <div class="auto-card">
          <div class="auto-card-left">
            <div class="auto-card-head">
              <span class="auto-card-name">${escapeHtml(a.name)}</span>
              <span class="auto-badge sess">[${escapeHtml(a.session_id)}]</span>
              ${isSessArch ? `<span class="auto-badge" style="color:#f87171;border-color:rgba(239,68,68,0.35);background:rgba(239,68,68,0.1);">${tUi('Archived')}</span>` : ''}
              ${schedBadge}
              ${promptBadge}
              <span class="auto-badge ${statusClass}">${statusText}</span>
            </div>
            <div class="auto-card-details">
              <span>${tUi('Next: ')}<b>${nextStr}</b></span>
              <span>${tUi('Last: ')}${lastRunStr}</span>
              ${runsInfo}
              ${a.last_error ? `<span style="color:#ef4444;display:inline-flex;align-items:center;gap:3px;" title="${escapeHtml(a.last_error)}"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/></svg> ${escapeHtml(a.last_error.slice(0, 32))}</span>` : ''}
            </div>
          </div>
          <div class="auto-card-right">
            <button type="button" class="auto-act-btn" ${disAttr} onclick="toggleAutomationEnabled('${escapeHtml(a.id)}')" title="${isSessArch ? tUi('Cannot enable for archived session') : (a.enabled ? tUi('Pause') : tUi('Enable'))}">
              ${a.enabled
                ? `<svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg> <span>${tUi('Pause')}</span>`
                : `<svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg> <span>${tUi('Enable')}</span>`}
            </button>
            <button type="button" class="auto-act-btn" ${disAttr} onclick="runAutomationNow('${escapeHtml(a.id)}')" title="${tUi('Run Now')}" style="color:var(--accent);">
              <svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
              <span>${tUi('Run')}</span>
            </button>
            <button type="button" class="auto-act-btn" onclick="openEditAutomationForm('${escapeHtml(a.id)}')" title="${tUi('Edit')}">
              <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/></svg>
            </button>
            ${(() => {
              const isPendingDel = (_pendingDeleteAutoId === a.id);
              const delBtnClass = isPendingDel ? 'auto-act-btn auto-del-btn delete-pending' : 'auto-act-btn auto-del-btn';
              const delBtnContent = isPendingDel
                ? `<span style="font-size:0.68rem;font-weight:700;color:#fff;">${tUi('Confirm?')}</span>`
                : animDeleteIconSvg(12);
              const delBtnTitle = isPendingDel
                ? tUi('Click again to confirm delete')
                : tUi('Delete');
              const delEvents = isPendingDel
                ? `onmouseleave="if(_pendingDeleteAutoId==='${escapeHtml(a.id)}'){if(_pendingDeleteTimer)clearTimeout(_pendingDeleteTimer);_pendingDeleteTimer=setTimeout(cancelDeleteConfirmation,3000);}" onmouseenter="if(_pendingDeleteTimer){clearTimeout(_pendingDeleteTimer);_pendingDeleteTimer=null;}"`
                : '';
              return `<button type="button" class="${delBtnClass}" onclick="deleteAutomationItem(this, '${escapeHtml(a.id)}')" title="${delBtnTitle}" ${delEvents}>${delBtnContent}</button>`;
            })()}
          </div>
        </div>
      `;
    }
    cardsEl.innerHTML = html;
  } catch(e){}
}

let _syncingActiveSession = false;
let _activeSyncInterval = null;

function startActiveSessionSync(sessionId){
  if(_activeSyncInterval) clearInterval(_activeSyncInterval);
  _activeSyncInterval = setInterval(() => {
    if(typeof SESS === 'undefined' || !SESS || SESS.id !== sessionId){
      clearInterval(_activeSyncInterval);
      _activeSyncInterval = null;
      return;
    }
    syncActiveSessionEvents(sessionId);
  }, 1200);
}

function stopActiveSessionSync(){
  if(_activeSyncInterval){
    clearInterval(_activeSyncInterval);
    _activeSyncInterval = null;
  }
}

async function syncActiveSessionEvents(sessionId){
  if(typeof SESS === 'undefined' || !SESS || !SESS.id || SESS.id !== sessionId || _syncingActiveSession) return;
  _syncingActiveSession = true;
  try {
    const res = await fetch('/api/sessions/events?id=' + encodeURIComponent(SESS.id));
    const d = await res.json();
    if(d && Array.isArray(d.events)){
      const evs = d.events.filter(Boolean);
      const msgContainer = document.getElementById('messages');
      if(!msgContainer || SESS.id !== sessionId) return;

      const emptyNotice = msgContainer.querySelector('.empty-notice');
      if(emptyNotice && evs.length > 0){
        emptyNotice.remove();
      }

      // Check rendered user message timestamps
      const renderedUserTs = new Set();
      msgContainer.querySelectorAll('.msg-row.user').forEach(r => {
        if(r.dataset.ts) renderedUserTs.add(r.dataset.ts);
      });

      // Render any missing user messages
      for(const ev of evs){
        if(ev.ev === 'user_msg'){
          const tsKey = String(ev.ts || '');
          if(!renderedUserTs.has(tsKey)){
            renderedUserTs.add(tsKey);
            renderUserBubble(ev.text || '', ev.ts, Boolean(ev.automation_id), ev.automation_name, ev.attachments, ev.folders, false, Boolean(ev.edited));
          }
        }
      }

      // Check turn completion state
      let lastUserMsgIdx = -1;
      let lastReplyIdx = -1;
      evs.forEach((ev, idx) => {
        if(ev.ev === 'user_msg') lastUserMsgIdx = idx;
        else if(!ev.ev && ev.reply !== undefined) lastReplyIdx = idx;
      });

      const isPending = (lastUserMsgIdx !== -1 && lastReplyIdx < lastUserMsgIdx);
      const runningSession = SESS_RUNS[sessionId];
      if(runningSession && runningSession.bubble){
        return;
      }
      let workingBubble = document.getElementById('activeWorkingBubble');
      if(!workingBubble && isPending){
        const userRows = msgContainer.querySelectorAll('.msg-row.user');
        const lastUR = userRows.length ? userRows[userRows.length - 1] : null;
        if(lastUR && lastUR.nextElementSibling && lastUR.nextElementSibling.classList && lastUR.nextElementSibling.classList.contains('bubble') && lastUR.nextElementSibling.classList.contains('agent') && lastUR.nextElementSibling.dataset.finalized !== '1'){
          workingBubble = lastUR.nextElementSibling;
        }
      }

      if(isPending && d.working){
        const startTs = (lastUserMsgIdx !== -1 && evs[lastUserMsgIdx] && evs[lastUserMsgIdx].ts) ? Number(evs[lastUserMsgIdx].ts) : Date.now();
        if(!workingBubble){
          if(!runningSession || !runningSession.bubble){
            workingBubble = document.createElement('div');
            workingBubble.className = 'bubble agent active-automation-run';
            workingBubble.id = 'activeWorkingBubble';
            workingBubble.dataset.sessionId = sessionId;
            workingBubble.dataset.t0 = String(startTs);
            workingBubble.innerHTML = '<div class="label">Decia • working...</div><div class="agent-flow"></div>';
            msgContainer.appendChild(workingBubble);
            agentDots(workingBubble, true);
            startDotsTimer();
            scrollChat();
          } else {
            workingBubble = runningSession.bubble;
            if(!msgContainer.contains(workingBubble)){
              msgContainer.appendChild(workingBubble);
            }
          }
        }
        if(workingBubble){
          if(!workingBubble.dataset.t0){
            workingBubble.dataset.t0 = String(startTs);
          }
          if(!workingBubble._seenEvents) workingBubble._seenEvents = new Set();
          const interEvents = evs.slice(lastUserMsgIdx + 1);
          interEvents.forEach((iev, ievIdx) => {
            const k = getAgentEventKey(iev, ievIdx);
            if(iev.ev && k && !workingBubble._seenEvents.has(k)){
              handleAgentEvent(workingBubble, iev, true);
            }
          });
          agentDots(workingBubble, true);
          startDotsTimer();
        }
      }

      // Final turn completion: reply has landed after last user message
      if(!isPending && lastReplyIdx > lastUserMsgIdx){
        const finalEv = evs[lastReplyIdx];
        if(!workingBubble && runningSession && runningSession.bubble){
          workingBubble = runningSession.bubble;
        }
        if(workingBubble && workingBubble.dataset.finalized !== '1'){
          workingBubble.dataset.finalized = '1';
          agentDots(workingBubble, false);
          workingBubble.removeAttribute('id');
          workingBubble.classList.remove('active-automation-run');
          
          const finalEvCopy = Object.assign({}, finalEv, {ev: 'final'});
          if(finalEvCopy.duration_ms === undefined || finalEvCopy.duration_ms === null){
            if(finalEv.ts && lastUserMsgIdx !== -1 && evs[lastUserMsgIdx] && evs[lastUserMsgIdx].ts){
              const diff = Number(finalEv.ts) - Number(evs[lastUserMsgIdx].ts);
              if(diff > 0) finalEvCopy.duration_ms = diff;
            } else if(workingBubble.dataset.t0){
              const diff = Date.now() - Number(workingBubble.dataset.t0);
              if(diff > 0) finalEvCopy.duration_ms = diff;
            }
          }

          handleAgentEvent(workingBubble, finalEvCopy);

          const autoTag = finalEv.automation_id
            ? `<span class="auto-msg-pill" style="display:inline-flex;align-items:center;gap:4px;padding:1px 6px;border-radius:4px;background:rgba(88,166,255,0.18);color:#58a6ff;font-size:0.68rem;font-weight:700;margin-left:6px;"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 6 12 12 16 14"/></svg><span>${escapeHtml(finalEv.automation_name || 'Automation')}</span></span>`
            : '';
          const lbl = formatEngineLabel(finalEv.engine) + ' • ' + (finalEv.action || 'chat') + autoTag;
          const lblEl = workingBubble.querySelector('.label');
          if(lblEl) lblEl.innerHTML = lbl;

          workingBubble.querySelectorAll('.tcall.working').forEach(t => t.classList.remove('working'));
          workingBubble.querySelectorAll('.live').forEach(l => l.classList.remove('live'));
          scrollChat();
        } else if(!workingBubble) {
          const renderedRepliesCount = msgContainer.querySelectorAll('.bubble.agent:not(.active-automation-run)').length;
          let replyCount = 0;
          for(let k = 0; k < evs.length; k++){
            const ev = evs[k];
            if(!ev.ev && ev.reply !== undefined){
              if(ev.interrupted){
                let superseded = false;
                for(let m = k + 1; m < evs.length; m++){
                  if(evs[m].ev === 'user_msg') break;
                  if(!evs[m].ev && evs[m].reply !== undefined){ superseded = true; break; }
                }
                if(superseded) continue;
              }
              replyCount++;
            }
          }
          if(replyCount > renderedRepliesCount){
            const a = document.createElement('div');
            a.className = 'bubble agent';
            a.dataset.finalized = '1';
            const autoTag = finalEv.automation_id
              ? `<span class="auto-msg-pill" style="display:inline-flex;align-items:center;gap:4px;padding:1px 6px;border-radius:4px;background:rgba(88,166,255,0.18);color:#58a6ff;font-size:0.68rem;font-weight:700;margin-left:6px;"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 6 12 12 16 14"/></svg><span>${escapeHtml(finalEv.automation_name || 'Automation')}</span></span>`
              : '';
            a.innerHTML = '<div class="label">' + formatEngineLabel(finalEv.engine) + ' • ' + (finalEv.action || 'chat') + autoTag + '</div>';
            msgContainer.appendChild(a);
            agentAppendReply(a, finalEv.reply || '—');
            const dList = (finalEv.diffs && finalEv.diffs.length > 0) ? finalEv.diffs : (finalEv.diff ? [finalEv.diff] : []);
            if(dList && dList.length > 0){
              renderDiffsComponent(a, dList);
            }
            if(finalEv.exported_files && finalEv.exported_files.length > 0){
              renderExportsComponent(a, finalEv.exported_files);
            }
            scrollChat();
          }
        }
        setSendWorking(false);
        updateSendWorkingUI();
        stopActiveSessionSync();
      }

      // If backend reports session is NOT working, ensure working spinner and sync state are completely stopped!
      if(!d.working){
        if(workingBubble && workingBubble.dataset.finalized !== '1'){
          workingBubble.dataset.finalized = '1';
          agentDots(workingBubble, false);
          workingBubble.removeAttribute('id');
          workingBubble.classList.remove('active-automation-run');
          const isFa = document.body.getAttribute('data-lang') === 'fa';
          const lbl = workingBubble.querySelector('.label');
          if(lbl && lbl.textContent.includes('working')){
            lbl.textContent = 'Decia • ' + tUi('incomplete');
          }
          if(!workingBubble.querySelector('.txt') && !workingBubble.querySelector('.agent-flow > *')){
            agentAppendReply(workingBubble, tUi('Execution was interrupted or completed before replay.'));
          }
        }
        setSendWorking(false);
        updateSendWorkingUI();
        stopActiveSessionSync();
      }
    }
  } catch(e){} finally {
    _syncingActiveSession = false;
  }
}

async function pollAutomationsStatus(){
  try {
    const res = await fetch('/api/automations/status');
    const d = await res.json();
    if(d.ok){
      if(d.automations && Array.isArray(d.automations)){
        const hasEnabled = d.automations.some(a => a.enabled);
        const dot = document.getElementById('automationDot');
        if(dot && !dot.classList.contains('pulsing')){
          dot.classList.toggle('active', hasEnabled);
        }
      }
      if(d.latest_event){
        const evt = d.latest_event;
        const isCurrentSession = (typeof SESS!=='undefined' && SESS && SESS.id === evt.session_id);

        if(evt.ev === 'trigger' && evt.ts > (window.AUTOMATION_STATE.lastSeenEventTs || 0)){
          window.AUTOMATION_STATE.lastSeenEventTs = evt.ts;
          
          const dot = document.getElementById('automationDot');
          if(dot){
            dot.classList.add('pulsing');
            setTimeout(() => dot.classList.remove('pulsing'), 5000);
          }

          const autoName = evt.automation_name || 'Automation';
          const msg = isCurrentSession
            ? tUi('Automation "{name}" is running in current session…', { name: autoName })
            : tUi('Automation "{name}" is running in session [{id}]…', { name: autoName, id: evt.session_id });

          showNativeNotify(msg);

          if(isCurrentSession){
            syncActiveSessionEvents(evt.session_id);
            startActiveSessionSync(evt.session_id);
          }
        } else if(evt.ev === 'completed' && isCurrentSession && evt.ts > (window.AUTOMATION_STATE.lastSeenCompletedTs || 0)){
          window.AUTOMATION_STATE.lastSeenCompletedTs = evt.ts;
          syncActiveSessionEvents(evt.session_id);
        }
      }
    }

    const ov = document.getElementById('automationModalOverlay');
    if(ov && ov.classList.contains('open')){
      refreshAutomationsList();
    }
  } catch(e){}
  try {
    _mindPollCounter = (_mindPollCounter || 0) + 1;
    if(_mindPollCounter % 2 === 0){
      refreshProjectMindState();
    }
  } catch(e){}
}
setInterval(pollAutomationsStatus, 2000);

function animDeleteIconSvg(size = 14) {
  return `<svg class="anim-del-icon" viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><g class="anim-del-lid"><path d="M3 6h18"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></g><path class="anim-del-body" d="M19 8v12c0 1-1 2-2 2H7c-1 0-2-1-2-2V8"/><line class="anim-del-line" x1="10" y1="11" x2="10" y2="17"/><line class="anim-del-line" x1="14" y1="11" x2="14" y2="17"/></svg>`;
}

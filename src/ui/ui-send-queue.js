/* ========================================================
   ui-send-queue.js — Message queue, stop/pause, slash commands, compact, git actions, sendMsg
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ========================================================
   ==== Message Queue (صف انتظار) Engine ===================
   ======================================================== */
const SESSION_QUEUES = {};
const MAX_QUEUE_SIZE = 5;

function getCurrentQueueId(){
  return SESS.id || '__draft__';
}

function getQueue(sid){
  if(!sid) sid = getCurrentQueueId();
  if(!SESSION_QUEUES[sid]) SESSION_QUEUES[sid] = [];
  return SESSION_QUEUES[sid];
}

let EDITING_QUEUED_MSG = null;
const SESSION_TIPS = {};

function getTips(sid){
  if(!sid) sid = getCurrentQueueId();
  if(!SESSION_TIPS[sid]) SESSION_TIPS[sid] = [];
  return SESSION_TIPS[sid];
}

function closeStopCtxMenu(){
  const existing = document.getElementById('stopCtxMenu');
  if(existing) existing.remove();
}

function openStopCtxMenu(evt){
  closeStopCtxMenu();
  const menu = document.createElement('div');
  menu.id = 'stopCtxMenu';
  menu.className = 'stop-ctx-menu';

  const qBtn = document.createElement('button');
  qBtn.type = 'button';
  qBtn.className = 'stop-ctx-item';
  qBtn.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/></svg><span>${escapeHtml(tUi('Add to send queue'))}</span>`;
  qBtn.addEventListener('click', () => {
    closeStopCtxMenu();
    sendMsg();
  });

  const tBtn = document.createElement('button');
  tBtn.type = 'button';
  tBtn.className = 'stop-ctx-item is-tip';
  tBtn.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg><span>${escapeHtml(tUi('Send as tip'))}</span>`;
  tBtn.addEventListener('click', () => {
    closeStopCtxMenu();
    submitTipFromCompose();
  });

  menu.appendChild(qBtn);
  menu.appendChild(tBtn);
  document.body.appendChild(menu);

  const mw = menu.offsetWidth || 200;
  const mh = menu.offsetHeight || 76;
  const x = Math.min(Math.max(8, evt.clientX - mw / 2), window.innerWidth - mw - 8);
  const y = Math.max(8, evt.clientY - mh - 8);
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
}

document.addEventListener('click', (e) => {
  const menu = document.getElementById('stopCtxMenu');
  if(menu && !menu.contains(e.target)) closeStopCtxMenu();
});
document.addEventListener('keydown', (e) => {
  if(e.key === 'Escape') closeStopCtxMenu();
});

(function bindStopRightClick(){
  const sb = document.getElementById('sendBtn');
  if(!sb || sb._stopCtxBound) return;
  sb._stopCtxBound = true;
  sb.addEventListener('contextmenu', (e) => {
    const isWorking = sb.classList.contains('working') || Boolean(SESS.id && SESS_RUNS[SESS.id]);
    if(!isWorking) return;
    e.preventDefault();
    e.stopPropagation();
    if(typeof e.stopImmediatePropagation === 'function') e.stopImmediatePropagation();
    if(typeof hideDeciaContextMenu === 'function') hideDeciaContextMenu();
    openStopCtxMenu(e);
  }, true);
})();

async function submitTipFromCompose(){
  const text = (typeof composeValue === 'function' ? composeValue() : '').trim();
  if(!text) return;
  const sid = getCurrentQueueId();
  if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.isTip && EDITING_QUEUED_MSG.sid === sid){
    const targetId = EDITING_QUEUED_MSG.msgId;
    EDITING_QUEUED_MSG = null;
    await saveEditedTip(sid, targetId, text);
    return;
  }
  const tipId = 'tip-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
  const tips = getTips(sid);
  tips.push({ id: tipId, text, ts: Date.now() });
  composeEl.innerHTML = '';
  normalizeEditorLines(false);
  blurComposeEditor();
  renderQueuedTray();
  try{
    await fetch('/api/agent/tip', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, action: 'add', id: tipId, text })
    });
  }catch(_){}
}

async function saveEditedTip(sid, tipId, text){
  const tips = getTips(sid);
  const item = tips.find(t => t.id === tipId);
  if(item){
    item.text = text;
    delete item._editing;
  }
  composeEl.innerHTML = '';
  normalizeEditorLines(false);
  blurComposeEditor();
  renderQueuedTray();
  try{
    const res = await fetch('/api/agent/tip', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, action: 'update', id: tipId, text })
    });
    const j = await res.json().catch(() => null);
    if(j && j.ok === false && j.error === 'already_sent'){
      const idx = tips.findIndex(t => t.id === tipId);
      if(idx !== -1) tips.splice(idx, 1);
      renderQueuedTray();
      if(typeof showNativeNotify === 'function') showNativeNotify(tUi('Tip already sent'));
    }
  }catch(_){}
}

async function cancelTipMsg(sid, tipId){
  if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.isTip && EDITING_QUEUED_MSG.sid === sid && EDITING_QUEUED_MSG.msgId === tipId){
    EDITING_QUEUED_MSG = null;
    composeEl.innerHTML = '';
    normalizeEditorLines();
  }
  const tips = SESSION_TIPS[sid];
  if(tips){
    const idx = tips.findIndex(t => t.id === tipId);
    if(idx !== -1) tips.splice(idx, 1);
  }
  renderQueuedTray();
  try{
    const res = await fetch('/api/agent/tip', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, action: 'remove', id: tipId })
    });
    const j = await res.json().catch(() => null);
    if(j && j.ok === false && j.error === 'already_sent'){
      if(typeof showNativeNotify === 'function') showNativeNotify(tUi('Tip already sent'));
    }
  }catch(_){}
}

function editTipMsg(sid, tipId){
  const tips = SESSION_TIPS[sid];
  if(!tips || !tips.length) return;
  const item = tips.find(t => t.id === tipId);
  if(!item) return;
  if(EDITING_QUEUED_MSG) cancelEditingQueuedMsg();
  EDITING_QUEUED_MSG = {
    sid: sid,
    msgId: tipId,
    isTip: true,
    origText: item.text,
    origFolders: [],
    origAttachments: [],
    origRailText: ''
  };
  item._editing = true;
  renderQueuedTray();
  fillBidi(composeEl, item.text || '', []);
  normalizeEditorLines();
  composeEl.focus();
}

function renderQueuedTray(){
  const tray = document.getElementById('queuedMessagesTray');
  if(!tray) return;
  const sid = getCurrentQueueId();
  const q = SESSION_QUEUES[sid] || [];
  const tips = SESSION_TIPS[sid] || [];
  if(q.length === 0 && tips.length === 0){
    tray.style.display = 'none';
    tray.innerHTML = '';
    return;
  }
  tray.style.display = 'flex';

  // Render in reverse so the oldest message (FIFO index 0) appears at the bottom!
  const renderedQueue = [...q].reverse().map(item => {
    const queuePos = q.indexOf(item) + 1;
    let previewText = item.text || '';
    if(item.attachments && item.attachments.length > 0){
      const attNames = item.attachments.map(a => a.name).join(', ');
      previewText = previewText ? `📎 ${previewText}` : `📎 ${attNames}`;
    }
    if(!previewText) previewText = '...';

    if(item._editing){
      return `<div class="queued-msg-item is-editing" data-qid="${item.id}">
        <div class="queued-msg-left">
          <span class="queued-msg-badge">#${queuePos}</span>
          <span class="queued-msg-text" style="opacity:0.85; font-style:italic;">
            <svg style="width:12px;height:12px;display:inline-block;vertical-align:-1px;margin-inline-end:4px" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/></svg>${tUi('Editing message...')}
          </span>
        </div>
        <div class="queued-msg-actions">
          <button type="button" class="queued-act-btn cancel" onclick="cancelEditingQueuedMsg()" data-tip-en="Cancel editing" data-tip-fa="لغو ویرایش" aria-label="Cancel editing">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
          </button>
        </div>
      </div>`;
    }

    return `<div class="queued-msg-item" data-qid="${item.id}">
      <div class="queued-msg-left">
        <span class="queued-msg-badge">#${queuePos}</span>
        <span class="queued-msg-text" title="${escapeHtml(previewText)}">${escapeHtml(previewText)}</span>
      </div>
      <div class="queued-msg-actions">
        <button type="button" class="queued-act-btn send-now" onclick="sendNowQueuedMsg('${escapeHtml(sid)}', '${item.id}')" data-tip-en="Send Now (interrupt active)" data-tip-fa="ارسال فوری (توقف کار قبلی)" aria-label="Send Now">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
        </button>
        <button type="button" class="queued-act-btn edit" onclick="editQueuedMsg('${escapeHtml(sid)}', '${item.id}')" data-tip-en="Edit" data-tip-fa="ویرایش پیام" aria-label="Edit">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/></svg>
        </button>
        <button type="button" class="queued-act-btn cancel" onclick="cancelQueuedMsg('${escapeHtml(sid)}', '${item.id}')" data-tip-en="Cancel" data-tip-fa="لغو" aria-label="Cancel">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
        </button>
      </div>
    </div>`;
  }).join('');

  // Tips appear BELOW queued messages (higher priority), newest tip on TOP of previous tips.
  const renderedTips = [...tips].reverse().map(item => {
    const previewText = item.text || '...';
    if(item._editing){
      return `<div class="queued-msg-item is-tip is-editing" data-tip-qid="${item.id}">
        <div class="queued-msg-left">
          <span class="queued-msg-badge">${escapeHtml(tUi('Next step'))}</span>
          <span class="queued-msg-text" style="opacity:0.85; font-style:italic;">
            <svg style="width:12px;height:12px;display:inline-block;vertical-align:-1px;margin-inline-end:4px" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/></svg>${tUi('Editing tip...')}
          </span>
        </div>
        <div class="queued-msg-actions">
          <button type="button" class="queued-act-btn cancel" onclick="cancelEditingQueuedMsg()" data-tip-en="Cancel editing" data-tip-fa="لغو ویرایش" aria-label="Cancel editing">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
          </button>
        </div>
      </div>`;
    }
    return `<div class="queued-msg-item is-tip" data-tip-qid="${item.id}">
      <div class="queued-msg-left">
        <span class="queued-msg-badge">${escapeHtml(tUi('Next step'))}</span>
        <span class="queued-msg-text" title="${escapeHtml(previewText)}">${escapeHtml(previewText)}</span>
      </div>
      <div class="queued-msg-actions">
        <button type="button" class="queued-act-btn edit" onclick="editTipMsg('${escapeHtml(sid)}', '${item.id}')" data-tip-en="Edit" data-tip-fa="ویرایش پیام" aria-label="Edit">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/></svg>
        </button>
        <button type="button" class="queued-act-btn cancel" onclick="cancelTipMsg('${escapeHtml(sid)}', '${item.id}')" data-tip-en="Cancel" data-tip-fa="لغو" aria-label="Cancel">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
        </button>
      </div>
    </div>`;
  }).join('');

  tray.innerHTML = renderedQueue + renderedTips;
}

function cancelQueuedMsg(sid, msgId){
  if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.sid === sid && EDITING_QUEUED_MSG.msgId === msgId){
    EDITING_QUEUED_MSG = null;
    composeEl.innerHTML = '';
    PENDING_ATTACHMENTS = [];
    renderAttachmentsTray();
    normalizeEditorLines();
  }
  const q = SESSION_QUEUES[sid];
  if(!q || !q.length) return;
  const idx = q.findIndex(m => m.id === msgId);
  if(idx === -1) return;
  q.splice(idx, 1);
  renderQueuedTray();
}

function cancelEditingQueuedMsg(){
  if(!EDITING_QUEUED_MSG) return;
  const { sid, msgId, isTip, origText, origFolders, origAttachments, origRailText } = EDITING_QUEUED_MSG;
  EDITING_QUEUED_MSG = null;

  if(isTip){
    const tips = SESSION_TIPS[sid];
    if(tips){
      const item = tips.find(t => t.id === msgId);
      if(item){
        item.text = origText;
        delete item._editing;
      }
    }
  } else {
    const q = SESSION_QUEUES[sid];
    if(q){
      const item = q.find(m => m.id === msgId);
      if(item){
        item.text = origText;
        item.folders = origFolders;
        item.attachments = origAttachments;
        item.railText = origRailText;
        delete item._editing;
      }
    }
  }

  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines();
  renderQueuedTray();

  const isWorking = Boolean(sid && SESS_RUNS[sid]);
  if(!isWorking){
    processNextInQueue(sid);
  }
}

function editQueuedMsg(sid, msgId){
  const q = SESSION_QUEUES[sid];
  if(!q || !q.length) return;
  const item = q.find(m => m.id === msgId);
  if(!item) return;

  if(EDITING_QUEUED_MSG){
    cancelEditingQueuedMsg();
  }

  EDITING_QUEUED_MSG = {
    sid: sid,
    msgId: msgId,
    origText: item.text,
    origFolders: [...(item.folders || [])],
    origAttachments: [...(item.attachments || [])],
    origRailText: item.railText
  };
  item._editing = true;
  renderQueuedTray();

  fillBidi(composeEl, item.text || '', item.folders || []);
  PENDING_ATTACHMENTS = [...(item.attachments || [])];
  renderAttachmentsTray();
  normalizeEditorLines();
  composeEl.focus();
}

function sendNowQueuedMsg(sid, msgId){
  if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.sid === sid && EDITING_QUEUED_MSG.msgId === msgId){
    const v = composeValue().trim();
    const sentFolders = extractInlineFolders(composeEl);
    const railText = (document.getElementById('sideRailInput')?.value || '').trim();
    const item = (SESSION_QUEUES[sid] || []).find(m => m.id === msgId);
    if(item){
      if(v || (PENDING_ATTACHMENTS && PENDING_ATTACHMENTS.length > 0)){
        item.text = v;
        item.folders = sentFolders;
        item.railText = railText;
        item.attachments = [...PENDING_ATTACHMENTS];
      }
      delete item._editing;
    }
    EDITING_QUEUED_MSG = null;
    composeEl.innerHTML = '';
    PENDING_ATTACHMENTS = [];
    renderAttachmentsTray();
    normalizeEditorLines();
  }
  const q = SESSION_QUEUES[sid];
  if(!q || !q.length) return;
  const idx = q.findIndex(m => m.id === msgId);
  if(idx === -1) return;
  const [item] = q.splice(idx, 1);
  delete item._editing;
  renderQueuedTray();
  interruptActive();
  setTimeout(() => {
    executeQueuedMessage(item, sid);
  }, 120);
}

function executeQueuedMessage(item, sid){
  if(SESS_IS_ARCHIVED){ delete SESS_QUEUE_DISPATCHING[sid || getCurrentQueueId()]; showArchiveToast(); return; }
  const targetSid = sid || SESS.id || '__draft__';

  if(!SESS.id || SESS.id === targetSid){
    const c = document.getElementById('messages');
    c.querySelectorAll('.empty-notice, .reverted-notice').forEach(el => el.remove());

    const userEls = renderUserBubble(item.text || '', item.ts || Date.now(), false, null, item.attachments, item.folders, true);

    const a = document.createElement('div');
    a.className = 'bubble agent';
    a.innerHTML = '<div class="label">Decia</div><div class="agent-flow"></div>';
    a.dataset.t0 = String(Date.now());
    agentDots(a, true);
    c.appendChild(a);
    scrollChat();

    activeSession().then(realSid => {
      sessAppend({
        ev: 'user_msg',
        text: item.text,
        folders: item.folders,
        ts: Date.now(),
        attachments: item.attachments
      }).catch(()=>{});
      sendStream(a, item.text, realSid, item.attachments, userEls ? userEls.row : null, userEls ? userEls.bubble : null);
    }).catch(() => {
      sendStream(a, item.text, targetSid, item.attachments, userEls ? userEls.row : null, userEls ? userEls.bubble : null);
    });
  } else {
    // Queued message running in a background session
    fetch('/api/sessions/append', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        id: targetSid,
        ev: {
          ev: 'user_msg',
          text: item.text,
          folders: item.folders,
          ts: Date.now(),
          attachments: item.attachments
        }
      })
    }).catch(()=>{});
    const dummyA = document.createElement('div');
    dummyA.innerHTML = '<div class="label">Decia</div><div class="agent-flow"></div>';
    sendStream(dummyA, item.text, targetSid, item.attachments);
  }
}

const SESS_QUEUE_DISPATCHING = {};
const SESS_QUEUE_TIMERS = {};

function processNextInQueue(sid){
  if(!sid) sid = getCurrentQueueId();
  if(WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === sid) return;
  if(SESS_QUEUE_DISPATCHING[sid]) return;
  const q = SESSION_QUEUES[sid];
  if(!q || q.length === 0) return;
  if(SESS_RUNS[sid] || (ACTIVE_RUN && ACTIVE_RUN.sid === sid)) return;
  if(SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[sid]) return;
  if(q[0]._editing) return;
  SESS_QUEUE_DISPATCHING[sid] = true;
  const item = q.shift();
  delete item._editing;
  renderQueuedTray();
  executeQueuedMessage(item, sid);
}

/* per-session active execution tracking so switching sessions never aborts background work */
const SESS_RUNS={};
let WAITING_FOR_EDIT = null;
const EDIT_WORKING_BTN_HTML = '<button type="button" class="working-edit-btn" onclick="editWorkingMessage(this)" data-tip-en="Pause / Edit" data-tip-fa="توقف موقت / ویرایش" aria-label="Pause / Edit"><svg class="anim-pause-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect class="pause-bar-l" height="16" rx="1" width="4" x="6" y="4"/><rect class="pause-bar-r" height="16" rx="1" width="4" x="14" y="4"/></svg></button>';
const RESUME_ICON_SVG = '<svg viewBox="0 0 24 24" fill="currentColor" stroke="none"><polygon points="6,4 20,12 6,20"/></svg>';
const PAUSE_SMALL_SVG = '<svg class="anim-pause-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect class="pause-bar-l" height="16" rx="1" width="4" x="6" y="4"/><rect class="pause-bar-r" height="16" rx="1" width="4" x="14" y="4"/></svg>';

function updateWaitingEditBtnState(){
  if(!WAITING_FOR_EDIT || WAITING_FOR_EDIT.sid !== (SESS.id || '__draft__')) return;
  const { userRow, agentBubble, origText } = WAITING_FOR_EDIT;
  if(!userRow) return;
  const eb = userRow.querySelector('.working-edit-btn');
  const cur = (typeof composeValue === 'function' ? composeValue() : (composeEl ? composeEl.textContent : '')).trim();
  const orig = String(origText || '').trim();
  const canContinue = (cur === '' || cur === orig);
  if(eb){
    if(canContinue){
      eb.innerHTML = RESUME_ICON_SVG;
      eb.dataset.tipEn = 'Continue / Cancel edit';
      eb.dataset.tipFa = 'ادامه / لغو ویرایش';
      eb.setAttribute('aria-label', 'Continue / Cancel edit');
      eb.onclick = function(ev){ ev.stopPropagation(); resumeWaitingForEdit(); };
      eb.classList.add('is-resume');
    } else {
      eb.innerHTML = PAUSE_SMALL_SVG;
      eb.dataset.tipEn = 'Waiting for edit';
      eb.dataset.tipFa = 'در انتظار ویرایش';
      eb.setAttribute('aria-label', 'Waiting for edit');
      eb.onclick = null;
      eb.classList.remove('is-resume');
    }
  }
  if(agentBubble){
    const dots = agentBubble.querySelector('.dots');
    if(dots){
      let contBtn = dots.querySelector('.waiting-continue-btn');
      if(canContinue){
        if(!contBtn){
          contBtn = document.createElement('button');
          contBtn.type = 'button';
          contBtn.className = 'waiting-continue-btn';
          contBtn.innerHTML = RESUME_ICON_SVG + '<span><span lang-en>Continue</span><span lang-fa>ادامه</span></span>';
          contBtn.onclick = function(ev){ ev.stopPropagation(); resumeWaitingForEdit(); };
          dots.appendChild(contBtn);
        }
      } else if(contBtn){
        contBtn.remove();
      }
    }
  }
}

function resumeWaitingForEdit(){
  if(!WAITING_FOR_EDIT) return;
  const { sid, userRow, userBubble, agentBubble, origText, origAttachments, elapsedBeforeEdit } = WAITING_FOR_EDIT;
  WAITING_FOR_EDIT = null;

  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines(false);
  blurComposeEditor();

  if(userRow){
    userRow.classList.remove('waiting-for-edit');
    userRow.classList.add('working');
    const badge = userRow.querySelector('.waiting-edit-badge');
    if(badge) badge.remove();
    const eb = userRow.querySelector('.working-edit-btn');
    if(eb){
      eb.classList.remove('is-resume');
      eb.innerHTML = PAUSE_SMALL_SVG;
      eb.dataset.tipEn = 'Pause / Edit';
      eb.dataset.tipFa = 'توقف موقت / ویرایش';
      eb.setAttribute('aria-label', 'Pause / Edit');
      eb.onclick = function(){ editWorkingMessage(this); };
    }
  }

  if(agentBubble){
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const dots = agentBubble.querySelector('.dots');
    if(dots){
      const contBtn = dots.querySelector('.waiting-continue-btn');
      if(contBtn) contBtn.remove();
    }
    agentBubble.id = 'activeWorkingBubble';
    if(elapsedBeforeEdit && elapsedBeforeEdit > 0){
      agentBubble.dataset.t0 = String(Date.now() - elapsedBeforeEdit);
    }
    agentDots(agentBubble, true);
    setDotsStatus(agentBubble, tUi('Resuming…'));
    const lbl = agentBubble.querySelector('.label');
    if(lbl) lbl.textContent = 'Decia';
    sendStream(agentBubble, origText, sid === '__draft__' ? '' : sid, origAttachments || [], userRow, userBubble);
  } else {
    setSendWorking(false);
    updateSendWorkingUI();
  }
}

function updateSendWorkingUI(){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const hasLimitBanner = Boolean(sid && typeof SESSION_LIMIT_BANNERS !== 'undefined' && SESSION_LIMIT_BANNERS[sid]);
  const hasRetryBanner = Boolean(sid && typeof SESSION_RETRY_BANNERS !== 'undefined' && SESSION_RETRY_BANNERS[sid]);
  const isWorking = Boolean((sid && SESS_RUNS[sid]) || (WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === sid) || hasLimitBanner || hasRetryBanner);
  setSendWorking(isWorking);
  renderQueuedTray();
}

/* streams the new NDJSON endpoint; falls back to the classic JSON endpoint */
function sendStream(a,v,sid,attachments,userRow,userBubble){
const targetSid=sid||SESS.id||'';
if(a && targetSid) a.dataset.sessionId=targetSid;
/* unique run id + abort controller: the pause button can interrupt BOTH the
   client stream and (via /api/agent/cancel) the backend flow at checkpoints */
const runId='run-'+Date.now().toString(36)+Math.random().toString(36).slice(2,8);
const ctrl=('AbortController'in window)?new AbortController():null;
const runObj={
  id:runId,
  abort:ctrl?(function(){return ctrl.abort.bind(ctrl);})():null,
  bubble:a,
  userRow:userRow||null,
  userBubble:userBubble||null,
  text:v,
  attachments:attachments||[],
  sid:targetSid
};
ACTIVE_RUN=runObj;
if(targetSid){
  SESS_RUNS[targetSid]=runObj;
  delete SESS_QUEUE_DISPATCHING[targetSid];
  if(typeof clearComposeDraft==='function') clearComposeDraft(targetSid);
  if(typeof refreshSessRowIndicators==='function') refreshSessRowIndicators();
}
if(sid && sid !== targetSid){ delete SESS_QUEUE_DISPATCHING[sid]; }
updateSendWorkingUI();

const reqBody = {
  message: v,
  run_id: runId,
  session_id: targetSid
};
if(attachments && attachments.length > 0){
  reqBody.attachments = attachments;
}

fetch('/api/agent/stream',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(reqBody),signal:ctrl?ctrl.signal:undefined}).then(async r=>{
if(!r.ok||!r.body){
const d=await r.json().catch(()=>({reply:'HTTP '+r.status}));
a.querySelector('.label').textContent='Decia';
agentAppendReply(a,((d&&d.reply)||'Agent error'));return;
}
const reader=r.body.getReader();const dec=new TextDecoder();let buf='';
for(;;){
const chunk=await reader.read();if(chunk.done)break;
buf+=dec.decode(chunk.value,{stream:true});
let i;
while((i=buf.indexOf('\n'))>=0){
const line=buf.slice(0,i);buf=buf.slice(i+1);
if(!line.trim())continue;
let ev=null;try{ev=JSON.parse(line);}catch(err){}
if(ev){if(!ev.ev&&ev.reply!==undefined)ev.ev='final';if(ev.ev)handleAgentEvent(a,ev,true);}
}
}
if(!a.querySelector('.txt') && !a._connPaused){
  agentDots(a,false);
  a.querySelectorAll('.subtask-spinner').forEach(sp=>sp.remove());
  a.querySelectorAll('.subagent-card.running').forEach(c=>{c.classList.remove('running');c.classList.add('failed');});
  const durMs = a.dataset.t0 ? Math.max(0, Date.now() - Number(a.dataset.t0)) : 0;
  collapseAgentFlow(a, durMs, 'Stopped');
  agentAppendReply(a,'Stream ended unexpectedly');
}
}).catch(e=>{
if(runObj.autoReverted || runObj.isEditing || (WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === targetSid)){
  return;
}
agentDots(a,false);
if(e&&e.name==='AbortError'){
/* user pressed the pause button: show the interrupt notice instead of an error */
showInterrupt(a);return;
}
a._connPaused = true;
if(targetSid){
  SESSION_RETRY_BANNERS[targetSid] = {
    sid: targetSid,
    bubble: a,
    lastPrompt: v || '',
    resumable: false
  };
  syncConnRetryBanner();
}
}).finally(()=>{
const isRateLimitPaused = Boolean(targetSid && SESSION_LIMIT_BANNERS[targetSid]);
if(targetSid&&SESS_RUNS[targetSid]===runObj){delete SESS_RUNS[targetSid];if(typeof refreshSessRowIndicators==='function')refreshSessRowIndicators();}
if(ACTIVE_RUN===runObj){ACTIVE_RUN=null;}
if(!isRateLimitPaused){
  if(runObj.userRow){
    runObj.userRow.classList.remove('working');
    const eb = runObj.userRow.querySelector('.working-edit-btn');
    if(eb) eb.remove();
  }
  const strayUserRow = document.querySelector('#messages .msg-row.user.working');
  if(strayUserRow && SESS.id === targetSid){
    strayUserRow.classList.remove('working');
    const eb = strayUserRow.querySelector('.working-edit-btn');
    if(eb) eb.remove();
  }
}
if(!isRateLimitPaused && targetSid){
  if(typeof SESSION_TIPS === 'object' && Array.isArray(SESSION_TIPS[targetSid]) && SESSION_TIPS[targetSid].length > 0){
    delete SESSION_TIPS[targetSid];
    if(typeof renderQueuedTray === 'function') renderQueuedTray();
    fetch('/api/agent/tip', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ action: 'clear', session_id: targetSid })
    }).catch(() => {});
  }
}
if(SESS.id===targetSid){
  if(!isRateLimitPaused && !runObj.isEditing && !(WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === targetSid)){
    agentDots(a,false);
    updateSendWorkingUI();
  } else if(isRateLimitPaused){
    agentDots(a,true);
    updateSendWorkingUI();
  }
}
if(targetSid){
  if(SESS_QUEUE_TIMERS[targetSid]) clearTimeout(SESS_QUEUE_TIMERS[targetSid]);
  SESS_QUEUE_TIMERS[targetSid] = setTimeout(()=>{
    delete SESS_QUEUE_TIMERS[targetSid];
    if(!isRateLimitPaused && !runObj.isEditing && !(WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === targetSid)){
      processNextInQueue(targetSid);
    }
  },250);
}
});
}

/* ---- Check for pending session focus (e.g. clicking OS permission banner) without holding an extra SSE slot ---- */
(function bindDapFocusSessionPoll(){
  if (window._dapFocusPollBound) return;
  window._dapFocusPollBound = true;
  const checkPending = () => {
    fetch('/api/window/pending_focus').then(r => r.json()).then(msg => {
      if (msg && msg.session_id) {
        const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
        if (curSid === msg.session_id) {
          if (typeof syncAccessBannerForCurrentSession === 'function') {
            syncAccessBannerForCurrentSession();
          }
          return;
        }
        if (typeof openSession === 'function') openSession(msg.session_id);
      }
    }).catch(() => {});
  };
  window.addEventListener('focus', checkPending);
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) checkPending();
  });
})();

/* ---- pause / interrupt: the send button becomes a working-stop button ---- */
let ACTIVE_RUN=null;
const PAUSE_ICON='<svg id="stopIcon" class="anim-stop-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><rect class="stop-square" x="7" y="7" width="10" height="10" rx="2"/></svg>';
const SEND_ICON='<svg id="sendIcon" class="anim-send-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path class="chevron-left-path" d="m15 18-6-6 6-6"/></svg>';
function setSendWorking(on){
const b=document.getElementById('sendBtn');if(!b)return;
if(WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === (SESS.id||'')){
  b.classList.add('working');
  b.innerHTML=PAUSE_ICON;
  b.dataset.tipEn='Cancel edit';
  b.dataset.tipFa='لغو ویرایش';
  b.setAttribute('aria-label','Cancel edit');
  return;
}
if(b.classList.contains('working')===on)return;
if(on){window._deciaTurnStartMs=Date.now();b.classList.add('working');b.innerHTML=PAUSE_ICON;b.dataset.tipEn='Stop';b.dataset.tipFa='توقف';b.setAttribute('aria-label','Stop');}
else{b.classList.remove('working');b.innerHTML=SEND_ICON;b.dataset.tipEn='Send';b.dataset.tipFa='ارسال';b.setAttribute('aria-label','Send');setTimeout(refreshCtx,500);}
}

function sendBtnClick(){
if(SESS_IS_ARCHIVED){showArchiveToast();return;}
if(WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === (SESS.id || '')){
  cancelWaitingForEdit();
  return;
}
const b=document.getElementById('sendBtn');
if(b&&b.classList.contains('working')){
  interruptActive();
  return;
}
sendMsg();
}

function interruptActive(){
const sid=SESS.id;
const run=(sid&&SESS_RUNS[sid])||null;
const activeBubble=(run&&run.bubble)?run.bubble:null;
const userRow=(run&&run.userRow&&document.body.contains(run.userRow))?run.userRow:null;
const hasAnyStep=activeBubble?Boolean(activeBubble.querySelector('.tcall, .subtask-hdr, .subagent-card, .txt, .diff-pill-btn')):true;
const msgListEl=document.getElementById('messages');
const userMsgCount=msgListEl?msgListEl.querySelectorAll('.msg-row.user').length:0;
const isFirstAndOnlyMsg=userMsgCount<=1;
const shouldAutoRevert=Boolean(run && !run.isEditing && userRow && !hasAnyStep && !isFirstAndOnlyMsg);

if(sid&&SESS_RUNS[sid]){delete SESS_RUNS[sid];if(typeof refreshSessRowIndicators==='function')refreshSessRowIndicators();}
if(ACTIVE_RUN && (!sid || ACTIVE_RUN.sid === sid)){ACTIVE_RUN=null;}
// If user manually clicks Stop while a limit or retry banner is visible, dismiss it too.
let stoppedPausedBubble = null;
if(sid && typeof SESSION_LIMIT_BANNERS !== 'undefined' && SESSION_LIMIT_BANNERS[sid]){
  stoppedPausedBubble = SESSION_LIMIT_BANNERS[sid].bubble || null;
  if(typeof clearRateLimitEntry === 'function') clearRateLimitEntry(sid, true);
}
if(sid && typeof SESSION_RETRY_BANNERS !== 'undefined' && SESSION_RETRY_BANNERS[sid]){
  if(!stoppedPausedBubble) stoppedPausedBubble = SESSION_RETRY_BANNERS[sid].bubble || null;
  delete SESSION_RETRY_BANNERS[sid];
  if(typeof syncConnRetryBanner === 'function') syncConnRetryBanner();
}
if(stoppedPausedBubble && document.body.contains(stoppedPausedBubble)){
  stoppedPausedBubble.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
  if(typeof collapseAgentFlow === 'function') collapseAgentFlow(stoppedPausedBubble, null, 'Stopped');
}
updateSendWorkingUI();
hideAccessBanner();
if(shouldAutoRevert){
  run.autoReverted=true;
  const ts=userRow.dataset.ts?Number(userRow.dataset.ts):0;
  const txt=userRow.dataset.msg||run.text||'';
  if(run.abort){try{run.abort();}catch(e){}}
  fetch('/api/agent/cancel',{
    method:'POST',
    headers:{'Content-Type':'application/json'},
    body:JSON.stringify({run_id:run?run.id:undefined, session_id:sid})
  }).catch(()=>{});
  const toRemove=[];
  let curr=userRow;
  while(curr){
    toRemove.push(curr);
    curr=curr.nextElementSibling;
  }
  toRemove.forEach(el=>el.remove());
  if(typeof railMsgs!=='undefined'){
    railMsgs=railMsgs.filter(item=>!item.el || document.body.contains(item.el));
    railStart=Math.max(0,Math.min(Math.max(0,railMsgs.length-(typeof RAIL_MAX!=='undefined'?RAIL_MAX:10)),railStart));
    railRender();
  }
  const msgContainer=document.getElementById('messages');
  if(msgContainer && msgContainer.children.length===0){
    if(sid && typeof showNoMessagesNotice==='function'){
      showNoMessagesNotice();
    } else if(typeof showEmptySessionNotice==='function'){
      showEmptySessionNotice();
    }
  }
  const curCompose=composeValue().trim();
  const curAtts=PENDING_ATTACHMENTS&&PENDING_ATTACHMENTS.length>0;
  if(!curCompose && !curAtts && txt){
    setComposeText(txt);
  }
  if(sid){
    const waitAppend=userRow._appendPromise?userRow._appendPromise.catch(()=>{}):Promise.resolve();
    waitAppend.finally(()=>{
      fetch('/api/sessions/truncate',{
        method:'POST',
        headers:{'Content-Type':'application/json'},
        body:JSON.stringify({id:sid,ts:ts,text:txt,revert_files:false})
      }).finally(()=>{setTimeout(refreshCtx,300);});
    });
  }
  return;
}
if(run&&run.abort){try{run.abort();}catch(e){}}
fetch('/api/agent/cancel',{
  method:'POST',
  headers:{'Content-Type':'application/json'},
  body:JSON.stringify({run_id:run?run.id:undefined, session_id:sid})
}).catch(()=>{});
}

function editWorkingMessage(btn){
  if(SESS_IS_ARCHIVED){ showArchiveToast(); return; }
  const row = btn.closest('.msg-row.user');
  const b = btn.closest('.bubble');
  const sid = SESS.id || '__draft__';
  const run = (sid && SESS_RUNS[sid]) || (ACTIVE_RUN && ACTIVE_RUN.sid === sid ? ACTIVE_RUN : null);

  const origText = (run && run.text !== undefined) ? run.text : (row ? (row.dataset.msg || '') : '');
  const origFolders = (run && run.folders) || [];
  const origAttachments = (run && run.attachments) ? [...run.attachments] : [];
  const agentBubble = (run && run.bubble) || document.getElementById('activeWorkingBubble') || document.querySelector('#messages .bubble.agent:last-of-type');
  const t0 = Number(agentBubble && agentBubble.dataset ? agentBubble.dataset.t0 : 0);
  const elapsedBeforeEdit = (t0 && t0 > 0) ? Math.max(0, Date.now() - t0) : 0;

  // 1. Mark run as being edited BEFORE calling interruptActive
  if(run) run.isEditing = true;

  // 2. Setup WAITING_FOR_EDIT state
  WAITING_FOR_EDIT = {
    sid: sid,
    userRow: row,
    userBubble: b,
    agentBubble: agentBubble,
    origText: origText,
    origFolders: origFolders,
    origAttachments: origAttachments,
    elapsedBeforeEdit: elapsedBeforeEdit
  };

  // 3. Immediately interrupt previous execution on both client stream and backend AI provider
  interruptActive();

  // 4. Mark user bubble as waiting for edit (keep working-edit-btn so it can act as Continue / Cancel edit)
  if(row){
    row.classList.remove('working');
    row.classList.add('waiting-for-edit');
    const bhead = b ? b.querySelector('.bhead') : null;
    if(bhead && !bhead.querySelector('.waiting-edit-badge')){
      const lbl = bhead.querySelector('.label');
      if(lbl){
        lbl.insertAdjacentHTML('afterend', '<span class="waiting-edit-badge"><span lang-en>Waiting for edit</span><span lang-fa>در انتظار ویرایش</span></span>');
      }
    }
  }

  // 5. Maintain working-like state in agent bubble: animated hourglass + "Waiting for edit..."
  if(agentBubble){
    const f = agentBubble.querySelector('.agent-flow');
    if(f){
      f.querySelectorAll('.tcall.working, .step-wrap.open').forEach(el => {
        el.classList.remove('working', 'open');
      });
    }
    const txt = agentBubble.querySelector('.txt');
    if(txt) txt.remove();
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    setDotsStatus(agentBubble, tUi('Waiting for edit…'));
    const dots = agentBubble.querySelector('.dots');
    if(dots){
      const sb = dots.querySelector('.skip-btn');
      if(sb) sb.style.display = 'none';
      const tm = dots.querySelector('.dots-timer');
      if(tm){
        tm.style.display = 'none';
        tm.textContent = '';
      }
    }
    const flowTm = agentBubble.querySelector('.flow-wrap-head .dots-timer');
    if(flowTm && elapsedBeforeEdit > 0){
      flowTm.textContent = formatDotsElapsed(elapsedBeforeEdit);
    }
    scrollChat();
  }

  // 6. Populate text in the chat input area and focus at the end
  fillBidi(composeEl, origText, origFolders);
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines();
  composeEl.focus();
  try {
    const range = document.createRange();
    range.selectNodeContents(composeEl);
    range.collapse(false);
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  } catch(e){}

  // 7. Keep send button in stop/cancel mode and sync Pause/Continue button state
  setSendWorking(true);
  updateWaitingEditBtnState();
  if(composeEl && !composeEl._waitingEditBound){
    composeEl._waitingEditBound = true;
    composeEl.addEventListener('input', updateWaitingEditBtnState);
  }
}

function cancelWaitingForEdit(){
  if(!WAITING_FOR_EDIT) return;
  const { sid, userRow, agentBubble, elapsedBeforeEdit } = WAITING_FOR_EDIT;
  if(userRow){
    userRow.classList.remove('waiting-for-edit', 'working');
    const badge = userRow.querySelector('.waiting-edit-badge');
    if(badge) badge.remove();
    const eb = userRow.querySelector('.working-edit-btn');
    if(eb) eb.remove();
  }
  if(agentBubble){
    agentDots(agentBubble, false);
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const rText = tUi('Command interrupted by user.');
    const lbl = agentBubble.querySelector('.label');
    if(lbl) lbl.textContent = 'Decia • stopped';
    collapseAgentFlow(agentBubble, elapsedBeforeEdit || 0, rText);
    if(!agentBubble.querySelector('.txt')){
      agentAppendReply(agentBubble, rText);
    }
  }
  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines();
  WAITING_FOR_EDIT = null;
  setSendWorking(false);
  updateSendWorkingUI();
  setTimeout(() => { processNextInQueue(sid); }, 250);
}
/* a distinct quiet line inside the agent bubble: the run was interrupted */
function showInterrupt(a){
try{
const pre = a ? a.querySelector('.agent-pre-msg') : null;
if(pre) pre.remove();
agentDots(a,false);
const isFa=document.body.getAttribute('data-lang')==='fa';
const rText=tUi('Command interrupted by user.');
let durMs=null;
if(a&&a.dataset&&a.dataset.t0){
  const t0=Number(a.dataset.t0);
  if(!isNaN(t0)&&t0>0)durMs=Math.max(0,Date.now()-t0);
}
const lbl=a?a.querySelector('.label'):null;
if(lbl)lbl.textContent='Decia • stopped';
collapseAgentFlow(a,durMs,rText);
if(!a.querySelector('.txt')){
  agentAppendReply(a,rText);
}
if(a && a._turn_diffs && a._turn_diffs.length > 0 && !a.querySelector('.diff-card, .diff-accordion, .diff-summary-wrap')){
  renderDiffsComponent(a, a._turn_diffs);
}
scrollChat();
}catch(e){}
}
/* ========================================================
   ==== Slash Commands & Context Compaction Engine ========
   ======================================================== */
const SLASH_COMMANDS = [
  {
    cmd: '/compact',
    usage: '/compact [notes]',
    descEn: 'Compact session context & free up token space',
    descFa: 'فشرده‌سازی سوابق کانتکست و آزادسازی حافظه',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>`
  },
  {
    cmd: '/new',
    usage: '/new',
    descEn: 'Create a new fresh chat session',
    descFa: 'شروع سشن گفتگوی جدید و تازه',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>`
  },
  {
    cmd: '/clear',
    usage: '/clear',
    descEn: 'Clear messages in current session',
    descFa: 'پاکسازی پیام‌های سشن فعلی',
    icon: animDeleteIconSvg(16)
  },
  {
    cmd: '/archive',
    usage: '/archive',
    descEn: 'Archive this session (read-only mode)',
    descFa: 'آرشیو کردن این سشن (حالت فقط‌خواندنی)',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="21 8 21 21 3 21 3 8"/><rect x="1" y="3" width="22" height="5"/><line x1="10" y1="12" x2="14" y2="12"/></svg>`
  },
  {
    cmd: '/git',
    usage: '/git [status | commit <msg>]',
    descEn: 'Inspect Git status or commit changes',
    descFa: 'بررسی وضعیت مخزن گیت یا ثبت کامیت',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="6" y1="3" x2="6" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/></svg>`
  },
  {
    cmd: '/search',
    usage: '/search',
    descEn: 'Search in conversation messages',
    descFa: 'جستجو در پیام‌های گفتگوی جاری',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>`
  },
  {
    cmd: '/settings',
    usage: '/settings',
    descEn: 'Open agent configuration & settings',
    descFa: 'باز کردن پنجره تنظیمات ایجنت',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>`
  },
  {
    cmd: '/heal',
    usage: '/heal',
    descEn: 'Auto-heal & verify project build / tests',
    descFa: 'خودترمیمی و بررسی خودکار کامپایل و تست‌های پروژه',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 2a2 2 0 0 0-2 2v5H4a2 2 0 0 0-2 2v2a2 2 0 0 0 2 2h5v5a2 2 0 0 0 2 2h2a2 2 0 0 0 2-2v-5h5a2 2 0 0 0 2-2v-2a2 2 0 0 0-2-2h-5V4a2 2 0 0 0-2-2z"/></svg>`
  },
  {
    cmd: '/search-code',
    usage: '/search-code <query>',
    descEn: 'Semantic & structural code search via BM25',
    descFa: 'جستجوی معنایی و ساختاری در کدهای پروژه',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/><path d="m8 11 2 2 4-4"/></svg>`
  },
  {
    cmd: '/terminal',
    usage: '/terminal',
    descEn: 'Open or toggle Terminal & Monitored Processes',
    descFa: 'باز کردن یا بستن ترمینال و فرآیندها',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`
  },
  {
    cmd: '/automations',
    usage: '/automations',
    descEn: 'Open or toggle Scheduled Automations',
    descFa: 'باز کردن یا بستن اتوماسیون‌های زمان‌بندی‌شده',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></svg>`
  },
  {
    cmd: '/memory',
    usage: '/memory',
    descEn: 'Open or toggle Mind & Memory drawer',
    descFa: 'باز کردن یا بستن کشوی ذهن و حافظه',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a4 4 0 0 0-4 4v1a3 3 0 0 0-3 3v1a3 3 0 0 0 1 5.83V18a4 4 0 0 0 8 0v-1.17A3 3 0 0 0 19 11v-1a3 3 0 0 0-3-3V6a4 4 0 0 0-4-4z"/></svg>`
  },
  {
    cmd: '/browser',
    usage: '/browser',
    descEn: 'Open or toggle built-in Browser drawer',
    descFa: 'باز کردن یا بستن کشوی مرورگر داخلی',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>`
  },
  {
    cmd: '/export',
    usage: '/export [pdf | md]',
    descEn: 'Export current session as PDF or Markdown',
    descFa: 'خروجی گرفتن از سشن فعلی با فرمت PDF یا Markdown',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>`
  },
  {
    cmd: '/help',
    usage: '/help',
    descEn: 'Display available slash commands',
    descFa: 'نمایش لیست دستورات اسلش و راهنما',
    icon: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><line x1="12" y1="17" x2="12.01" y2="17"/></svg>`
  }
];

let _slashSelectedIdx = 0;
let _slashFilteredMatches = [];

function isSlashCmdPopVisible(){
  const pop = document.getElementById('slashCmdPop');
  return pop && pop.style.display !== 'none';
}

function hideSlashCmdPop(){
  const pop = document.getElementById('slashCmdPop');
  if(pop) pop.style.display = 'none';
  _slashSelectedIdx = 0;
  _slashFilteredMatches = [];
}

function showSlashCmdPop(query){
  const pop = document.getElementById('slashCmdPop');
  const list = document.getElementById('slashCmdList');
  if(!pop || !list) return;

  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const rawQ = (query || '').trim();
  const q = (rawQ.startsWith('/') ? rawQ.slice(1) : rawQ).toLowerCase();

  if(!q){
    _slashFilteredMatches = [...SLASH_COMMANDS];
  } else {
    // 1. Strict prefix match on command name (e.g. 'c' -> '/compact', '/clear')
    const prefixMatches = SLASH_COMMANDS.filter(item => item.cmd.slice(1).toLowerCase().startsWith(q));
    if(prefixMatches.length > 0){
      _slashFilteredMatches = prefixMatches;
    } else {
      // 2. Substring match on command name (e.g. 'act' -> '/compact')
      const nameMatches = SLASH_COMMANDS.filter(item => item.cmd.slice(1).toLowerCase().includes(q));
      if(nameMatches.length > 0){
        _slashFilteredMatches = nameMatches;
      } else {
        // 3. Persian text or exact word prefix in English description
        _slashFilteredMatches = SLASH_COMMANDS.filter(item => {
          return item.descFa.toLowerCase().includes(q) ||
                 item.descEn.toLowerCase().split(/\s+/).some(w => w.startsWith(q));
        });
      }
    }
  }

  if(_slashFilteredMatches.length === 0){
    hideSlashCmdPop();
    return;
  }

  if(_slashSelectedIdx >= _slashFilteredMatches.length){
    _slashSelectedIdx = 0;
  }

  list.innerHTML = _slashFilteredMatches.map((item, idx) => {
    const isSel = idx === _slashSelectedIdx;
    const desc = tUi(item.descEn);
    return `
      <div class="slash-cmd-item ${isSel ? 'selected' : ''}" data-idx="${idx}" onclick="selectSlashCmdByIndex(${idx})">
        <span class="slash-cmd-item-icon">${item.icon}</span>
        <span class="slash-cmd-item-name">${item.cmd}</span>
        <span class="slash-cmd-item-desc">${escapeHtml(desc)}</span>
      </div>
    `;
  }).join('');

  pop.style.display = 'flex';
  scrollSlashSelectedIntoView();
}

function scrollSlashSelectedIntoView(){
  const list = document.getElementById('slashCmdList');
  if(!list) return;
  const selEl = list.querySelector('.slash-cmd-item.selected');
  if(selEl){
    selEl.scrollIntoView({ block: 'nearest' });
  }
}

function navigateSlashCmd(dir){
  if(_slashFilteredMatches.length === 0) return;
  _slashSelectedIdx = (_slashSelectedIdx + dir + _slashFilteredMatches.length) % _slashFilteredMatches.length;
  const list = document.getElementById('slashCmdList');
  if(!list) return;
  list.querySelectorAll('.slash-cmd-item').forEach((el, idx) => {
    el.classList.toggle('selected', idx === _slashSelectedIdx);
  });
  scrollSlashSelectedIntoView();
}

function selectSlashCmdByIndex(idx){
  if(idx >= 0 && idx < _slashFilteredMatches.length){
    _slashSelectedIdx = idx;
    applySelectedSlashCmd();
  }
}

function applySelectedSlashCmd(){
  if(_slashFilteredMatches.length === 0 || _slashSelectedIdx < 0 || _slashSelectedIdx >= _slashFilteredMatches.length) return;
  const chosen = _slashFilteredMatches[_slashSelectedIdx];
  const ed = document.getElementById('composeText');
  if(!ed) return;

  hideSlashCmdPop();
  setComposeText(chosen.cmd + ' ');
}

function handleSlashCmdInput(){
  const ed = document.getElementById('composeText');
  if(!ed) return;
  const raw = (typeof composeValue === 'function' ? composeValue() : (ed.innerText || ed.textContent || '')).replace(/\u200b/g, '').trimStart();
  if(raw.startsWith('/')){
    const spaceIdx = raw.indexOf(' ');
    if(spaceIdx === -1){
      const query = raw.slice(1);
      showSlashCmdPop(query);
    }else{
      hideSlashCmdPop();
    }
  }else{
    hideSlashCmdPop();
  }
}

/* Render the distinct Compact Divider */
function renderCompactDivider(notes, opts){
  const c = document.getElementById('messages');
  if(!c) return null;
  const o = opts || {};
  const wrap = document.createElement('div');
  wrap.className = 'compact-collapse' + (o.auto ? '' : ' open');
  if(o.auto) wrap.dataset.auto = '1';

  const labelTxt = o.phase === 'starting'
    ? tUi('Starting compaction…')
    : (o.phase === 'running' ? tUi('Compacting history…') : tUi('Prior history compacted'));

  const iconSvg = (o.phase === 'starting' || o.phase === 'running')
    ? '<svg class="spin-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" style="width:12px;height:12px;animation:spin 1s linear infinite;"><line x1="12" y1="2" x2="12" y2="6"/><line x1="12" y1="18" x2="12" y2="22"/><line x1="4.93" y1="4.93" x2="7.76" y2="7.76"/><line x1="16.24" y1="16.24" x2="19.07" y2="19.07"/><line x1="2" y1="12" x2="6" y2="12"/><line x1="18" y1="12" x2="22" y2="12"/><line x1="4.93" y1="19.07" x2="7.76" y2="16.24"/><line x1="16.24" y1="7.76" x2="19.07" y2="4.93"/></svg>'
    : '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" style="width:12px;height:12px;"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>';

  wrap.innerHTML = `
    <div class="compact-divider">
      <div class="compact-divider-line"></div>
      <button type="button" class="compact-divider-text" onclick="const w=this.closest('.compact-collapse');if(w)w.classList.toggle('open');">
        <span class="compact-ico">${iconSvg}</span>
        <span class="compact-divider-label">${escapeHtml(labelTxt)}</span>
        <span class="compact-chev">▶</span>
      </button>
      <div class="compact-divider-line"></div>
    </div>
    <div class="compact-collapse-body"></div>
  `;
  if(o.insertBefore && o.insertBefore.parentNode === c){
    c.insertBefore(wrap, o.insertBefore);
  } else {
    c.appendChild(wrap);
  }
  c.scrollTop = c.scrollHeight;
  return wrap;
}

function updateCompactCollapseState(wrap, phase, summary, notes, isAuto){
  if(!wrap) return;
  const icoEl = wrap.querySelector('.compact-ico');
  const lblEl = wrap.querySelector('.compact-divider-label');
  const bodyEl = wrap.querySelector('.compact-collapse-body');
  if(phase === 'starting'){
    if(lblEl) lblEl.textContent = tUi('Starting compaction…');
  } else if(phase === 'running'){
    if(lblEl) lblEl.textContent = tUi('Compacting history…');
  } else {
    if(icoEl) icoEl.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" style="width:12px;height:12px;"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>';
    if(lblEl) lblEl.textContent = tUi('Prior history compacted');
    if(isAuto){
      wrap.classList.remove('open');
    } else {
      wrap.classList.add('open');
    }
    if(bodyEl && summary !== undefined){
      let hdr = '';
      if(notes && String(notes).trim()){
        hdr = `<div style="font-size:0.75rem;color:var(--text-dim);margin-bottom:0.5rem;"><i>${tUi('User notes:')} ${escapeHtml(notes)}</i></div>`;
      }
      renderBubbleMd(bodyEl, hdr, summary);
    }
    markPreCompactMessages();
  }
}

/* Mark all user messages prior to the latest compact divider as compacted (read-only) */
function markPreCompactMessages(){
  const c = document.getElementById('messages');
  if(!c) return;
  const dividers = c.querySelectorAll('.compact-collapse, .compact-divider');
  if(!dividers || dividers.length === 0) return;
  const lastNode = dividers[dividers.length - 1];
  const lastRoot = lastNode.closest ? (lastNode.closest('.compact-collapse') || lastNode) : lastNode;
  const children = Array.from(c.children);
  const divIdx = children.indexOf(lastRoot);
  if(divIdx < 0) return;
  for(let i = 0; i < divIdx; i++){
    const el = children[i];
    if(el && el.classList && el.classList.contains('msg-row') && el.classList.contains('user')){
      el.classList.add('is-compacted');
      el.classList.remove('is-sticky-follower');
    }
  }
}

/* Attach summary to the latest compact collapse (or create one if missing) */
function renderCompactSummaryBubble(summary, notes, isAuto){
  const c = document.getElementById('messages');
  if(!c) return;
  const collapses = c.querySelectorAll('.compact-collapse');
  let target = collapses.length ? collapses[collapses.length - 1] : null;
  if(!target){
    target = renderCompactDivider(notes, { auto: !!isAuto });
  }
  updateCompactCollapseState(target, 'done', summary, notes, !!isAuto);
  c.scrollTop = c.scrollHeight;
}

function renderBubbleMd(bubbleEl, headerHtml, mdText){
  bubbleEl.innerHTML = headerHtml + '<div class="txt md-body"></div>';
  const mdEl = bubbleEl.querySelector('.md-body');
  if(mdEl && typeof mdBlocks === 'function') mdBlocks(mdEl, String(mdText || ''), false);
}

function alignTcallHeadPills(fwb){
  if(!fwb || !fwb.isConnected || fwb.clientWidth < 40) return;
  const heads = Array.from(fwb.querySelectorAll('.tcall-head')).filter(h => h.querySelector('.term-open-pill-btn'));
  if(heads.length === 0) return;
  if(heads.length === 1){
    heads[0].style.width = '';
    const p = heads[0].querySelector('.term-open-pill-btn');
    if(p) p.style.marginInlineStart = '';
    return;
  }
  const rows = [];
  for(const head of heads){
    const pill = head.querySelector('.term-open-pill-btn');
    if(!pill) continue;
    head.style.width = 'max-content';
    pill.style.marginInlineStart = '0';
    const hRect = head.getBoundingClientRect();
    const pRect = pill.getBoundingClientRect();
    if(hRect.width <= 0 || pRect.width <= 0) continue;
    const leftEnd = Math.max(0, hRect.width - pRect.width);
    rows.push({ head, pill, leftEnd, pillW: pRect.width });
  }
  if(rows.length < 2) return;

  const sorted = rows.slice().sort((a, b) => a.leftEnd - b.leftEnd);
  const CLUSTER_THRESHOLD = 135;
  const clusters = [];
  let cur = [sorted[0]];
  let curMin = sorted[0].leftEnd;
  for(let i = 1; i < sorted.length; i++){
    if(sorted[i].leftEnd - curMin <= CLUSTER_THRESHOLD){
      cur.push(sorted[i]);
    } else {
      clusters.push(cur);
      cur = [sorted[i]];
      curMin = sorted[i].leftEnd;
    }
  }
  clusters.push(cur);

  for(const cl of clusters){
    let maxLeft = 0;
    let maxPill = 0;
    for(const r of cl){
      if(r.leftEnd > maxLeft) maxLeft = r.leftEnd;
      if(r.pillW > maxPill) maxPill = r.pillW;
    }
    for(const r of cl){
      const parentW = r.head.parentElement ? r.head.parentElement.clientWidth : fwb.clientWidth;
      const avail = Math.max(120, (parentW > 40 ? parentW : fwb.clientWidth) - 2);
      const targetW = Math.min(avail, Math.ceil(maxLeft + maxPill + 10));
      r.head.style.width = targetW + 'px';
      r.pill.style.marginInlineStart = 'auto';
    }
  }
}

function updateFlowWrapScrollCue(fwb){
  if(!fwb || !fwb.classList) return;
  const scrollable = fwb.scrollHeight > fwb.clientHeight + 3;
  fwb.classList.toggle('has-scroll-top', scrollable && fwb.scrollTop > 3);
  fwb.classList.toggle('has-scroll-bot', scrollable && (fwb.scrollTop + fwb.clientHeight < fwb.scrollHeight - 3));
  if(!fwb._alignScheduled){
    fwb._alignScheduled = true;
    requestAnimationFrame(()=>{
      fwb._alignScheduled = false;
      alignTcallHeadPills(fwb);
    });
  }
}
function showFlowWrapScrollbar(fwb, ms){
  if(!fwb || !fwb.classList) return;
  updateFlowWrapScrollCue(fwb);
  fwb.classList.add('sb-active');
  if(fwb._sbHideTimer) clearTimeout(fwb._sbHideTimer);
  fwb._sbHideTimer = setTimeout(()=>{
    fwb._sbHideTimer = null;
    if(!fwb._sbHovered){
      fwb.classList.remove('sb-active');
    }
  }, ms || 1600);
}
(function initFlowWrapScrollHelper(){
  const host = document.getElementById('messages');
  if(!host || host._fwbHelperBound) return;
  host._fwbHelperBound = true;
  host.addEventListener('wheel', (e)=>{
    const fwb = e.target && e.target.closest ? e.target.closest('.flow-wrap-body') : null;
    if(!fwb) return;
    if(e.deltaY < 0){
      fwb._autoFollow = false;
    }
  }, { passive: true });
  host.addEventListener('scroll', (e)=>{
    const fwb = e.target && e.target.closest ? e.target.closest('.flow-wrap-body') : null;
    if(!fwb) return;
    const curTop = fwb.scrollTop;
    const prevTop = (typeof fwb._lastScrollTop === 'number') ? fwb._lastScrollTop : curTop;
    fwb._lastScrollTop = curTop;
    if(fwb._progScroll){
      fwb._progScroll = false;
      updateFlowWrapScrollCue(fwb);
      return;
    }
    const distFromBot = fwb.scrollHeight - fwb.clientHeight - curTop;
    if(curTop < prevTop - 0.5){
      fwb._autoFollow = false;
    } else if(curTop > prevTop + 0.5 && distFromBot <= 4){
      fwb._autoFollow = true;
    }
    showFlowWrapScrollbar(fwb, 1500);
  }, true);
  host.addEventListener('mousemove', (e)=>{
    const fwb = e.target && e.target.closest ? e.target.closest('.flow-wrap-body') : null;
    host.querySelectorAll('.flow-wrap-body.sb-active').forEach(el=>{
      if(el !== fwb && el._sbHovered){
        el._sbHovered = false;
        showFlowWrapScrollbar(el, 1400);
      }
    });
    if(fwb){
      fwb._sbHovered = true;
      showFlowWrapScrollbar(fwb, 1800);
    }
  }, { passive: true });
  host.addEventListener('click', (e)=>{
    const fwb = e.target && e.target.closest ? e.target.closest('.flow-wrap-body') : null;
    if(fwb) requestAnimationFrame(()=>updateFlowWrapScrollCue(fwb));
  }, true);
  host.addEventListener('mouseleave', (e)=>{
    host.querySelectorAll('.flow-wrap-body.sb-active').forEach(fwb=>{
      fwb._sbHovered = false;
      if(fwb._sbHideTimer) clearTimeout(fwb._sbHideTimer);
      fwb._sbHideTimer = setTimeout(()=>{
        fwb._sbHideTimer = null;
        if(!fwb._sbHovered) fwb.classList.remove('sb-active');
      }, 1200);
    });
  }, { passive: true });
  if(typeof MutationObserver !== 'undefined'){
    new MutationObserver((mutations)=>{
      const touchedFwbs = new Set();
      for(const m of mutations){
        const el = m.target && m.target.nodeType === 1 ? m.target : (m.target ? m.target.parentElement : null);
        const fwb = el && el.closest ? el.closest('.flow-wrap-body') : null;
        if(fwb) touchedFwbs.add(fwb);
      }
      if(touchedFwbs.size === 0) return;
      touchedFwbs.forEach(fwb=>{
        const wrap = fwb.closest('.flow-wrap');
        if(!wrap || !wrap.classList.contains('open')) return;
        const isLiveWrap = Boolean(fwb.closest('.bubble.agent')?.querySelector('.dots-timer'));
        if(isLiveWrap && fwb._autoFollow !== false){
          const targetTop = Math.max(0, fwb.scrollHeight - fwb.clientHeight);
          if(Math.abs(fwb.scrollTop - targetTop) > 1){
            fwb._progScroll = true;
            fwb.scrollTop = targetTop;
            fwb._lastScrollTop = fwb.scrollTop;
            requestAnimationFrame(()=>{ fwb._progScroll = false; });
          }
        }
        updateFlowWrapScrollCue(fwb);
      });
    }).observe(host, { childList: true, subtree: true });
  }
})();

/* Execute Compact Action */
async function runCompactAction(notes){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
  if(!sid || window._compactInProgress) return;
  window._compactInProgress = true;

  const collapseEl = renderCompactDivider(notes, { auto: false, phase: 'starting' });
  setTimeout(() => {
    if(window._compactInProgress && collapseEl){
      updateCompactCollapseState(collapseEl, 'running', undefined, notes, false);
    }
  }, 150);

  try {
    const res = await fetch('/api/session/compact', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: sid, notes: notes || '' })
    });
    const data = await res.json();

    if(data.ok && data.summary){
      updateCompactCollapseState(collapseEl, 'done', data.summary, notes, false);
      showToast(tUi('Conversation context compacted successfully'));
      setTimeout(refreshCtx, 300);
    } else {
      if(collapseEl) collapseEl.remove();
      showToast(data.error || tUi('Compaction failed'));
    }
  } catch(e) {
    if(collapseEl) collapseEl.remove();
    showToast(tUi('Network error during compaction'));
  } finally {
    window._compactInProgress = false;
  }
}

/* Execute Git Action */
async function runGitCommandAction(arg){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const c = document.getElementById('messages');
  if(!c) return;

  const b = document.createElement('div');
  b.className = 'bubble agent';
  b.innerHTML = '<div class="label">Git • Version Control</div><div class="agent-flow"><div class="dots-pulse" style="display:inline-flex;gap:4px;"><span>•</span><span>•</span><span>•</span></div> ' + tUi('Checking git repository...') + '</div>';
  c.appendChild(b);
  c.scrollTop = c.scrollHeight;

  const sub = (arg || '').toLowerCase().trim();
  if(sub.startsWith('commit')){
    const commitMsg = arg.slice(6).trim();
    try {
      const res = await fetch('/api/agent', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          message: 'git commit ' + (commitMsg || 'Update files'),
          session_id: sid,
          access_level: 'auto'
        })
      });
      const d = await res.json();
      renderBubbleMd(b, '<div class="label">Git • Commit</div>', d.reply || 'Commit completed.');
      updateGitStatusBadge();
    } catch(e) {
      b.innerHTML = '<div class="label">Git • Error</div><div style="color:#ef4444;">' + tUi('Failed to commit') + '</div>';
    }
    return;
  }

  try {
    const res = await fetch('/api/git/status?session_id=' + encodeURIComponent(sid));
    const d = await res.json();
    if(d.ok && d.status){
      renderBubbleMd(b, '<div class="label">Git • Repository Status</div>', d.status);
      updateGitStatusBadge();
    } else {
      b.innerHTML = '<div class="label">Git • Status</div><div style="color:var(--text-dim);">' + escapeHtml(d.error || tUi('Not a git repository')) + '</div>';
    }
  } catch(e) {
    b.innerHTML = '<div class="label">Git • Error</div><div style="color:#ef4444;">' + tUi('Git command failed') + '</div>';
  }
}

function triggerGitQuickStatus(e){
  if(e) e.stopPropagation();
  runGitCommandAction('');
}

async function updateGitStatusBadge(){
  const badge = document.getElementById('gitBranchBadge');
  const label = document.getElementById('gitBranchName');
  if(!badge || !label) return;
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  try {
    const res = await fetch('/api/git/status?session_id=' + encodeURIComponent(sid));
    const data = await res.json();
    if(data.ok && data.is_repo){
      let branch = 'git';
      const m = data.status.match(/Branch:\s*`([^`]+)`/);
      if(m && m[1]) branch = m[1];
      label.textContent = branch;
      badge.style.display = 'inline-flex';
    } else {
      badge.style.display = 'none';
    }
  } catch(e) {
    badge.style.display = 'none';
  }
}

function showHelpMessage(){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const c = document.getElementById('messages');
  if(!c) return;

  const rows = SLASH_COMMANDS.map(cmd => {
    const label = escapeHtml(cmd.usage || cmd.cmd);
    return `<tr><td style="padding:5px 10px;font-family:monospace;font-weight:700;color:var(--accent);white-space:nowrap;">${label}</td><td style="padding:5px 10px;color:var(--text);">${tUi(cmd.descEn)}</td></tr>`;
  }).join('');

  const shortcuts = [
    { key: 'Enter', descEn: 'Send message (in compose editor)' },
    { key: 'Shift+Enter', descEn: 'Insert new line (in compose editor)' },
    { key: 'Ctrl+, / ⌘, / Esc', descEn: 'Toggle / Close Settings (or close active modal)' },
    { key: 'Tab / Ctrl+S / ⌘S', descEn: 'Toggle Sessions list (when outside message editor)' },
    { key: 'Ctrl+P / ⌘P', descEn: 'Toggle Project Management drawer' },
    { key: 'Ctrl+T / ⌘T', descEn: 'Toggle Terminal & Monitored Processes' },
    { key: 'Ctrl+Shift+A / Alt+A', descEn: 'Toggle Scheduled Automations drawer' },
    { key: 'Ctrl+F / ⌘F', descEn: 'Search messages in current session' },
    { key: 'Ctrl (Hold)', descEn: 'Hold Ctrl to preview button shortcuts' },
  ];

  const scRows = shortcuts.map(sc => {
    return `<tr><td style="padding:5px 10px;font-family:monospace;font-weight:700;color:var(--accent);"><kbd style="background:rgba(255,255,255,0.08);padding:2px 6px;border-radius:4px;border:1px solid rgba(255,255,255,0.15);font-size:0.75rem;">${sc.key}</kbd></td><td style="padding:5px 10px;color:var(--text);">${tUi(sc.descEn)}</td></tr>`;
  }).join('');

  const b = document.createElement('div');
  b.className = 'bubble agent';
  b.innerHTML = `
    <div class="label">Decia • ${tUi('Commands & Shortcuts Guide')}</div>
    <div class="md-body">
      <p style="margin-bottom:0.5rem;"><b>${tUi('Available Slash Commands:')}</b></p>
      <table style="width:100%;border-collapse:collapse;font-size:0.82rem;margin-top:0.4rem;background:rgba(255,255,255,0.02);border:1px solid rgba(255,255,255,0.06);border-radius:8px;">
        <tbody>${rows}</tbody>
      </table>
      <p style="margin-top:1rem;margin-bottom:0.5rem;"><b>${tUi('Keyboard Shortcuts:')}</b></p>
      <table style="width:100%;border-collapse:collapse;font-size:0.82rem;margin-top:0.4rem;background:rgba(255,255,255,0.02);border:1px solid rgba(255,255,255,0.06);border-radius:8px;">
        <tbody>${scRows}</tbody>
      </table>
    </div>
  `;
  c.appendChild(b);
  c.scrollTop = c.scrollHeight;
}

function clearCurrentSessionMessages(){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
  if(!sid) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(!confirm(tUi('Clear all messages in this session?'))) return;
  fetch('/api/sessions/truncate', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id: sid, ts: 0, revert_files: false })
  }).then(r => r.json()).then(d => {
    if(d.ok){
      const c = document.getElementById('messages');
      if(c) c.innerHTML = '';
      if(sid && typeof showNoMessagesNotice==='function'){
        showNoMessagesNotice();
      } else {
        showEmptySessionNotice();
      }
      setTimeout(refreshCtx, 300);
    }
  });
}

function archiveCurrentSession(){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
  if(!sid) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(!confirm(tUi('Archive this session?'))) return;
  fetch('/api/sessions/update', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id: sid, archived: true })
  }).then(r => r.json()).then(d => {
    if(d.ok){
      loadSessionsList();
      loadSession(sid);
    }
  });
}

async function runAutoHealCommand(){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const c = document.getElementById('messages');
  if(!c) return;

  const b = document.createElement('div');
  b.className = 'bubble agent';
  b.innerHTML = '<div class="label">Decia • Agentic Auto-Healing</div><div class="agent-flow"><div class="dots-pulse" style="display:inline-flex;gap:4px;"><span>•</span><span>•</span><span>•</span></div> ' + tUi('Verifying project build & tests...') + '</div>';
  c.appendChild(b);
  c.scrollTop = c.scrollHeight;

  try {
    const res = await fetch('/api/auto_heal', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid })
    });
    const data = await res.json();
    const rep = data.report || {};
    const success = data.ok;
    b.innerHTML = `
      <div class="label">Decia • Agentic Auto-Healing</div>
      <div class="md-body">
        <p style="font-weight:700;color:${success ? 'var(--accent)' : '#ef4444'};margin-bottom:0.4rem;">
          ${success ? tUi('✓ Project verification clean') : tUi('✗ Verification issues detected')}
        </p>
        <p style="font-size:0.84rem;margin:0.25rem 0;"><b>Command:</b> <code>${escapeHtml(rep.command || 'cargo check')}</code></p>
        <p style="font-size:0.84rem;margin:0.25rem 0;"><b>Attempts:</b> ${rep.attempts || 0}/${rep.max_attempts || 3}</p>
        <div style="font-size:0.82rem;white-space:pre-wrap;background:rgba(0,0,0,0.3);padding:8px 12px;border-radius:6px;border:1px solid rgba(255,255,255,0.08);margin-top:0.5rem;">${escapeHtml(rep.final_message || '')}</div>
      </div>
    `;
    c.scrollTop = c.scrollHeight;
  } catch(e) {
    b.innerHTML = `<div class="label">Decia • Agentic Auto-Healing</div><div class="md-body" style="color:#ef4444;">${tUi('Failed to communicate with auto-heal service')}</div>`;
  }
}

async function runCodeSearchCommand(query){
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const c = document.getElementById('messages');
  if(!c) return;

  if(!query || !query.trim()){
    showToast(tUi('Please specify a query: /search-code <query>'));
    return;
  }

  const b = document.createElement('div');
  b.className = 'bubble agent';
  b.innerHTML = '<div class="label">Decia • Semantic Code Search</div><div class="agent-flow"><div class="dots-pulse" style="display:inline-flex;gap:4px;"><span>•</span><span>•</span><span>•</span></div> ' + tUi('Indexing & searching codebase via BM25...') + '</div>';
  c.appendChild(b);
  c.scrollTop = c.scrollHeight;

  try {
    const res = await fetch('/api/code_search', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, query: query.trim(), limit: 6 })
    });
    const data = await res.json();
    renderBubbleMd(b, '<div class="label">Decia • Semantic Code Search</div>', data.formatted || tUi('No matches found.'));
    c.scrollTop = c.scrollHeight;
  } catch(e) {
    b.innerHTML = `<div class="label">Decia • Semantic Code Search</div><div class="md-body" style="color:#ef4444;">${tUi('Error searching codebase')}</div>`;
  }
}

function handleSlashCommand(text){
  const trimmed = text.trim();
  if(!trimmed.startsWith('/')) return false;

  const spaceIdx = trimmed.indexOf(' ');
  const cmd = (spaceIdx === -1 ? trimmed : trimmed.substring(0, spaceIdx)).toLowerCase();
  const arg = (spaceIdx === -1 ? '' : trimmed.substring(spaceIdx + 1)).trim();

  hideSlashCmdPop();

  if(cmd === '/compact'){
    runCompactAction(arg);
    return true;
  }
  if(cmd === '/new'){
    newSession();
    return true;
  }
  if(cmd === '/clear'){
    clearCurrentSessionMessages();
    return true;
  }
  if(cmd === '/archive'){
    archiveCurrentSession();
    return true;
  }
  if(cmd === '/git'){
    runGitCommandAction(arg);
    return true;
  }
  if(cmd === '/heal'){
    runAutoHealCommand();
    return true;
  }
  if(cmd === '/search-code'){
    runCodeSearchCommand(arg);
    return true;
  }
  if(cmd === '/terminal'){
    if(typeof toggleTerminalDrawer === 'function') toggleTerminalDrawer();
    return true;
  }
  if(cmd === '/automations'){
    if(typeof toggleAutomationDrawer === 'function') toggleAutomationDrawer();
    return true;
  }
  if(cmd === '/memory'){
    if(typeof toggleMindDrawer === 'function') toggleMindDrawer();
    return true;
  }
  if(cmd === '/browser'){
    if(typeof toggleBrowserDrawer === 'function') toggleBrowserDrawer();
    return true;
  }
  if(cmd === '/export'){
    if(typeof SESS !== 'undefined' && SESS && SESS.id){
      const fmt = (arg || 'pdf').toLowerCase().trim();
      if(fmt === 'md' || fmt === 'markdown'){
        if(typeof exportSessionAsMd === 'function') exportSessionAsMd(SESS);
      } else {
        if(typeof exportSessionAsPdf === 'function') exportSessionAsPdf(SESS);
      }
    }
    return true;
  }
  if(cmd === '/search'){
    toggleChatSearch(true, true);
    return true;
  }
  if(cmd === '/settings'){
    openModal();
    return true;
  }
  if(cmd === '/help'){
    showHelpMessage();
    return true;
  }
  return false;
}

function blurComposeEditor(){
  if(composeEl){
    try { composeEl.blur(); } catch(e){}
  }
  if(window.getSelection){
    try { window.getSelection().removeAllRanges(); } catch(e){}
  }
  if(document.activeElement && typeof document.activeElement.blur === 'function'){
    try { document.activeElement.blur(); } catch(e){}
  }
  setTimeout(() => {
    if(composeEl){
      try { composeEl.blur(); } catch(e){}
    }
    if(window.getSelection){
      try { window.getSelection().removeAllRanges(); } catch(e){}
    }
    if(document.activeElement && typeof document.activeElement.blur === 'function'){
      try { document.activeElement.blur(); } catch(e){}
    }
  }, 20);
}

function sendMsg(){
if(SESS_IS_ARCHIVED){showArchiveToast();return;}
const sentFolders = Array.from(composeEl.querySelectorAll('.inline-folder-chip')).map(ch => ({
  name: ch.dataset.folderName || '',
  path: ch.dataset.path || ch.dataset.folderName || ''
})).filter(f => f.name && f.path);
const railText = editorParas().map(p=>p.textContent.replace(/\u200b/g,'')).join(' ').trim();
const v=composeValue().trim();
if(v.startsWith('/') && handleSlashCommand(v)){
  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines(false);
  blurComposeEditor();
  return;
}
const hasAtts = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS.length > 0;
if(!v && !hasAtts)return;
blurComposeEditor();
if(typeof SESS !== 'undefined' && SESS && SESS.id && SESSION_RETRY_BANNERS[SESS.id]){
  delete SESSION_RETRY_BANNERS[SESS.id];
  syncConnRetryBanner();
}
if(typeof SESS !== 'undefined' && SESS && SESS.id && SESSION_LIMIT_BANNERS[SESS.id]){
  clearRateLimitEntry(SESS.id, true);
}

if(WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === (SESS.id || '__draft__')){
  const editTarget = WAITING_FOR_EDIT;
  const hasNewAtts = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS.length > 0;
  const finalAttachments = hasNewAtts ? [...PENDING_ATTACHMENTS] : (editTarget.origAttachments || []);
  const finalFolders = sentFolders.length > 0 ? sentFolders : (editTarget.origFolders || []);
  if(!v && finalAttachments.length === 0) return;

  WAITING_FOR_EDIT = null;
  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines(false);
  blurComposeEditor();

  const newTs = Date.now();
  const b = editTarget.userBubble;
  const row = editTarget.userRow;
  if(b && row){
    row.dataset.msg = v;
    row.dataset.ts = String(newTs);
    row.classList.remove('waiting-for-edit');
    row.classList.add('working');
    const badge = row.querySelector('.waiting-edit-badge');
    if(badge) badge.remove();

    const bhead = b.querySelector('.bhead');
    if(bhead){
      const wBadge = bhead.querySelector('.waiting-edit-badge');
      if(wBadge) wBadge.remove();
      if(!bhead.querySelector('.edited-tag')){
        const lbl = bhead.querySelector('.label');
        if(lbl){
          lbl.insertAdjacentHTML('afterend', '<span class="edited-tag">(edited)</span>');
        }
      }
      let eb = bhead.querySelector('.working-edit-btn');
      if(!eb){
        bhead.insertAdjacentHTML('afterbegin', EDIT_WORKING_BTN_HTML);
      }
      const timeEl = bhead.querySelector('.msg-time');
      if(timeEl){
        const nowD = new Date(newTs);
        const two = n => String(n).padStart(2, '0');
        const dateStr = nowD.toLocaleDateString(undefined, {month:'short', day:'numeric'}).replace(/[\u200e]/g, '');
        timeEl.textContent = two(nowD.getHours()) + ':' + two(nowD.getMinutes()) + ' · ' + dateStr;
      }
    }

    b.querySelectorAll('.user-msg-body,span[lang-en],span[lang-fa]').forEach(s => fillBidi(s, v, finalFolders));

    let attWrap = b.querySelector('.msg-attachments');
    if(finalAttachments.length > 0){
      if(!attWrap){
        attWrap = document.createElement('div');
        attWrap.className = 'msg-attachments';
        b.appendChild(attWrap);
      }
      attWrap.innerHTML = finalAttachments.map(att => {
        const isImg = (att.mime_type && att.mime_type.startsWith('image/')) || Boolean(att.data_url);
        const sizeStr = formatFileSize(att.size || 0);
        if(isImg && att.data_url){
          return `<div class="msg-attach-chip" onclick="openImageLightbox('${encodeURIComponent(att.data_url)}', '${encodeURIComponent(att.name)}')">
            <img src="${att.data_url}" class="msg-attach-thumb" alt="${escapeHtml(att.name)}" />
            <div class="msg-attach-meta">
              <span class="msg-attach-name">${escapeHtml(att.name)}</span>
              <span class="msg-attach-size">${sizeStr}</span>
            </div>
          </div>`;
        } else {
          const ext = att.name.split('.').pop().slice(0, 4) || 'FILE';
          const fileInfo = getFileTypeInfo(att.name);
          const linesStr = att.lines ? `${att.lines}L` : '';
          const infoStr = linesStr ? `${linesStr} • ${sizeStr}` : sizeStr;
          return `<div class="msg-attach-chip non-img">
            <div class="attach-chip-icon" style="user-select:none;-webkit-user-select:none;">${fileInfo.iconSvg || escapeHtml(ext.toUpperCase())}</div>
            <div class="msg-attach-meta">
              <span class="msg-attach-name">${escapeHtml(att.name)}</span>
              <span class="msg-attach-size">${escapeHtml(infoStr)}</span>
            </div>
          </div>`;
        }
      }).join('');
    } else if(attWrap){
      attWrap.remove();
    }
  }

  let a = editTarget.agentBubble;
  const c = document.getElementById('messages');
  if(!a || !a.parentNode){
    a = document.createElement('div');
    a.className = 'bubble agent';
    a.innerHTML = '<div class="label">Decia</div><div class="agent-flow"></div>';
    a.dataset.t0 = String(newTs);
    c.appendChild(a);
  } else {
    const lbl = a.querySelector('.label');
    if(lbl) lbl.textContent = 'Decia';
    const txt = a.querySelector('.txt');
    if(txt) txt.remove();
    const oldPre = a.querySelector('.agent-pre-msg');
    if(oldPre) oldPre.remove();
    let flow = a.querySelector('.agent-flow');
    if(!flow){
      a.insertAdjacentHTML('beforeend', '<div class="agent-flow"></div>');
      flow = a.querySelector('.agent-flow');
    }
    flow.querySelectorAll('.step-wrap.open').forEach(s => s.classList.remove('open'));
    flow.querySelectorAll('.tcall.working, .tcall.preview').forEach(t => t.classList.remove('working', 'preview'));
    a.dataset.t0 = String(newTs);
  }
  agentDots(a, true);
  const tm = a.querySelector('.dots-timer');
  if(tm){
    tm.style.display = '';
    tm.textContent = '0s';
  }
  startDotsTimer();
  scrollChat(true);

  sessAppend({ev:'user_msg_edit', text:v, folders:finalFolders, ts:newTs, attachments:finalAttachments}).catch(()=>{});

  sendStream(a, v, editTarget.sid, finalAttachments, row, b);
  return;
}

/* while THIS session has an active run, sendMsg adds the message to its queue */
const curQid = getCurrentQueueId();
const curQueue = getQueue(curQid);
const isWorking = Boolean(SESS.id && SESS_RUNS[SESS.id])
  || Boolean(SESS_QUEUE_DISPATCHING[curQid])
  || curQueue.some(m => !m._editing);

if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.sid === getCurrentQueueId()){
  if(EDITING_QUEUED_MSG.isTip){
    const targetId = EDITING_QUEUED_MSG.msgId;
    const tipSid = EDITING_QUEUED_MSG.sid;
    EDITING_QUEUED_MSG = null;
    saveEditedTip(tipSid, targetId, v);
    return;
  }
  const targetId = EDITING_QUEUED_MSG.msgId;
  const q = getQueue(EDITING_QUEUED_MSG.sid);
  const item = q.find(m => m.id === targetId);
  EDITING_QUEUED_MSG = null;

  if(item){
    item.text = v;
    item.folders = sentFolders;
    item.railText = railText;
    item.attachments = [...PENDING_ATTACHMENTS];
    item.ts = Date.now();
    delete item._editing;
  }
  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines(false);
  blurComposeEditor();
  renderQueuedTray();

  if(!isWorking){
    processNextInQueue(getCurrentQueueId());
  }
  return;
}

if(isWorking){
  const sid = getCurrentQueueId();
  const q = getQueue(sid);
  if(q.length >= MAX_QUEUE_SIZE){
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    showNativeNotify(tUi('Message queue is full (max 5 messages)'));
    return;
  }
  q.push({
    id: 'qm-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 7),
    text: v,
    folders: sentFolders,
    railText: railText,
    attachments: [...PENDING_ATTACHMENTS],
    ts: Date.now()
  });
  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines(false);
  blurComposeEditor();
  renderQueuedTray();
  return;
}
const c=document.getElementById('messages');
c.querySelectorAll('.empty-notice, .reverted-notice').forEach(el=>el.remove());

const sentAttachments = [...PENDING_ATTACHMENTS];
PENDING_ATTACHMENTS = [];
renderAttachmentsTray();

const b=document.createElement('div');b.className='bubble msg-fly';
/* header lives INSIDE the user's own bubble: YOU label — timestamp — copy icon */
const now=new Date();
const two=n=>String(n).padStart(2,'0');
const hh=two(now.getHours()),mi=two(now.getMinutes());
const dateStr=now.toLocaleDateString(undefined,{month:'short',day:'numeric'}).replace(/[\u200e]/g,'');
b.innerHTML='<div class="bhead">'+EDIT_WORKING_BTN_HTML+'<span class="label">YOU</span><span class="msg-time">'+hh+':'+mi+' · '+dateStr+'</span><div class="msg-actions"><button type="button" class="jump-msg-btn" data-tip-en="Jump to message" data-tip-fa="پرش به پیام" aria-label="Jump to message"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5"/><path d="m5 12 7-7 7 7"/></svg></button><button type="button" class="back-msg-btn" data-tip-en="Back to here" data-tip-fa="بازگشت به اینجا" aria-label="back to here"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5v0a5.5 5.5 0 0 1-5.5 5.5H11"/></svg></button><button type="button" class="copy-msg-btn" data-tip-en="Copy" data-tip-fa="کپی" aria-label="copy message"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg></button></div></div><div class="user-msg-body"></div>';
if(v){
  b.querySelectorAll('.user-msg-body,span[lang-en],span[lang-fa]').forEach(s=>fillBidi(s,v,sentFolders));
}

if(sentAttachments.length > 0){
  const attWrap=document.createElement('div');
  attWrap.className='msg-attachments';
  attWrap.innerHTML=sentAttachments.map(att => {
    const isImg = (att.mime_type && att.mime_type.startsWith('image/')) || Boolean(att.data_url);
    const sizeStr = formatFileSize(att.size || 0);
    if(isImg && att.data_url){
      return `<div class="msg-attach-chip" onclick="openImageLightbox('${encodeURIComponent(att.data_url)}', '${encodeURIComponent(att.name)}')">
        <img src="${att.data_url}" class="msg-attach-thumb" alt="${escapeHtml(att.name)}" />
        <div class="msg-attach-meta">
          <span class="msg-attach-name">${escapeHtml(att.name)}</span>
          <span class="msg-attach-size">${sizeStr}</span>
        </div>
      </div>`;
    } else {
      const ext = att.name.split('.').pop().slice(0, 4) || 'FILE';
      const fileInfo = getFileTypeInfo(att.name);
      const linesStr = att.lines ? `${att.lines}L` : '';
      const infoStr = linesStr ? `${linesStr} • ${sizeStr}` : sizeStr;
      return `<div class="msg-attach-chip non-img">
        <div class="attach-chip-icon" style="user-select:none;-webkit-user-select:none;">${fileInfo.iconSvg || escapeHtml(ext.toUpperCase())}</div>
        <div class="msg-attach-meta">
          <span class="msg-attach-name">${escapeHtml(att.name)}</span>
          <span class="msg-attach-size">${escapeHtml(infoStr)}</span>
        </div>
      </div>`;
    }
  }).join('');
  b.appendChild(attWrap);
}

const row=document.createElement('div');row.className='msg-row user working';
row.dataset.ts=String(now.getTime());
row.dataset.msg=v;
row.appendChild(b);
c.appendChild(row);composeEl.innerHTML='';normalizeEditorLines(false);blurComposeEditor();scrollChat(true);setTimeout(()=>{b.classList.remove('msg-fly');},600);
if(railText||v) railAdd(b,railText||v,now.getTime());
const a=document.createElement('div');a.className='bubble agent';
a.innerHTML='<div class="label">Decia</div><div class="agent-flow"></div>';
a.dataset.t0=String(Date.now());
agentDots(a,true);
c.appendChild(a);scrollChat(true);
/* LAZY sessions: the thread registers itself right BEFORE the first send —
   "+ New" and page refreshes never create empty sessions */
if(SESS_BUSY)return;
SESS_BUSY=true;
activeSession().then(sid=>{
  SESS_BUSY=false;
  const ap=sessAppend({ev:'user_msg',text:v,folders:sentFolders,ts:now.getTime(),attachments:sentAttachments}).then(res=>{
    if(res&&res.ts)row.dataset.ts=String(res.ts);
  }).catch(()=>{});
  if(row) row._appendPromise=ap;
  sendStream(a,v,sid,sentAttachments,row,b);
}).catch(()=>{SESS_BUSY=false;sendStream(a,v,SESS.id,sentAttachments,row,b);});
}
function sanitizeHost(h){h=h.trim();if(!h)h='https://ws-f4ovj13pyjiovvqk.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1/systemone';h=h.replace(/\/v1\/?$/i,'').replace(/\/compatible-mode\/?$/i,'').replace(/\/$/,'');return h;}

/* Standard connection-notify: PROVIDER (ROLE) OK/FAIL (STATUS): MESSAGE */
function statusMsg(s){return tUi({200:'Connection Success',201:'Connection Success',400:'Invalid request payload',401:'Invalid or missing API key',402:'Quota exhausted, add funds',403:'Access denied or quota exhausted',404:'Endpoint not found',408:'Request timeout',429:'Rate limit exceeded, retry later',500:'Internal server error',502:'Bad gateway',503:'Service unavailable, try later',504:'Gateway timeout'}[s]||'Unexpected error');}
function extractMsg(text){try{const d=JSON.parse(text);return (d&&d.error&&d.error.message)||d.message||null;}catch(e){return null;}}
function connNotify(provider,role,ok,status,text){const st=Number(status);const em=extractMsg(text||'');let msg;
if(ok){msg=(st===200||st===201)?tUi('Connection Success'):(em?tUi(String(em).substring(0,140)):(text&&text.trim()?tUi(String(text).substring(0,140)):statusMsg(st)));}
else{msg=em?tUi(String(em).substring(0,140)):(text&&text.trim()&&!text.trim().startsWith('<')?tUi(String(text).substring(0,140)):statusMsg(st));}
showNativeNotify(provider+' ('+role+') '+(ok?'OK':'FAIL')+' ('+(st||0)+'): '+msg);}
function connNotifyNet(provider,role){showNativeNotify(provider+' ('+role+') FAIL (0): '+tUi('No connection to service'));}

/* ========================================================
   ui-compose.js — Divider resize, toast, compose collapse, message rail, sticky follower, RTL paragraphs
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ---- divider drag: the mousedown handler referenced startResize which was
   never defined → the split stayed frozen at its default position ---- */
let resizeRaf=null;
function startResize(e){
  e.preventDefault();
  document.body.classList.add('resizing');
  const div=document.getElementById('divider');
  if(div)div.classList.add('dragging');
  window.addEventListener('mousemove',resizeMove);
  window.addEventListener('mouseup',resizeEnd);
}
function resizeMove(e){
  if(resizeRaf)return;
  const clientX=e.clientX;
  resizeRaf=requestAnimationFrame(()=>{
    resizeRaf=null;
    const app=document.querySelector('.app');
    if(!app)return;
    const rect=app.getBoundingClientRect();
    const totalWidth=rect.width;
    if(totalWidth<=0)return;

    const chatCol=document.getElementById('chatCol');
    const composeCol=document.getElementById('composeCol');
    const divider=document.getElementById('divider');
    if(!chatCol||!composeCol)return;

    const dividerWidth=(divider&&divider.offsetWidth)?divider.offsetWidth:4;
    const minChatPx=totalWidth*0.5;
    const minComposePx=320;
    const maxChatPx=Math.max(minChatPx, totalWidth - minComposePx - dividerWidth);

    const splitX=clientX-rect.left;
    const clampedChatPx=Math.max(minChatPx, Math.min(maxChatPx, splitX));
    const chatPct=(clampedChatPx/totalWidth)*100;
    const composePct=Math.max(0, ((totalWidth - clampedChatPx - dividerWidth)/totalWidth)*100);

    chatCol.style.flex='1 1 '+chatPct+'%';
    composeCol.style.flex='0 0 '+composePct+'%';
    composeCol.style.width='';
    composeCol.style.maxWidth='';
  });
}
function resizeEnd(){
  if(resizeRaf){cancelAnimationFrame(resizeRaf);resizeRaf=null;}
  document.body.classList.remove('resizing');
  const div=document.getElementById('divider');
  if(div)div.classList.remove('dragging');
  window.removeEventListener('mousemove',resizeMove);
  window.removeEventListener('mouseup',resizeEnd);
  if(typeof _scheduleChildBrowserBounds==='function'){ _lastChildBoundsSig=''; _scheduleChildBrowserBounds(); }
}

let COMPOSE_SAVED_FLEX=null;
let toastTimer=null;
function showToast(text){
  let t=document.getElementById('appToast');
  if(!t){
    t=document.createElement('div');
    t.id='appToast';
    t.className='toast-pill';
    document.body.appendChild(t);
  }
  t.textContent=text;
  t.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer=setTimeout(()=>{t.classList.remove('show');},2600);
}
function showArchiveToast(){
  const isFa=(document.body.getAttribute('data-lang')==='fa');
  showToast(tUi('This session is archived and read-only'));
}

let COMPOSE_SAVED_PX = 0;
let _composeAnimTimer = null;
function toggleComposeCollapse(collapse){
  if(!collapse && SESS_IS_ARCHIVED) return;
  const col=document.getElementById('composeCol');
  const div=document.getElementById('divider');
  const pill=document.getElementById('showChatPill');
  const _curTpl=document.documentElement.getAttribute('data-ui-template');
  const isGlass=(_curTpl==='glass');
  const isLiquid=(_curTpl==='liquid');
  if(_composeAnimTimer){ clearTimeout(_composeAnimTimer); _composeAnimTimer=null; }
  if(collapse){
    if(col.style.flex&&col.style.flex!=='0 0 0px'){
      COMPOSE_SAVED_FLEX=col.style.flex;
    }
    if(isLiquid){
      liquidComposeCollapse(col);
    }else if(isGlass){
      glassComposeCollapse(col);
    }else{
      classicComposeCollapse(col);
    }
    col.classList.add('collapsed');
    document.body.classList.add('compose-collapsed');
    if(div)div.classList.add('collapsed');
    if(pill)pill.classList.remove('active');
    setTimeout(()=>{
      if(pill&&col.classList.contains('collapsed')&&!SESS_IS_ARCHIVED){
        pill.classList.add('active');
      }
    }, isLiquid ? LIQUID_PILL_SHOW_DELAY : (isGlass ? GLASS_PILL_SHOW_DELAY : CLASSIC_PILL_SHOW_DELAY));
    if(isLiquid){
      liquidComposeCollapseCleanup(col);
    }else if(isGlass){
      glassComposeCollapseCleanup(col);
    }
    // When compose/input is hidden, search bar stays open by default
    try{
      if(typeof toggleChatSearch==='function') toggleChatSearch(true, false);
    }catch(e){}
  }else{
    if(pill)pill.classList.remove('active');
    if(isLiquid){
      liquidComposeExpand(col, div);
    }else if(isGlass){
      glassComposeExpand(col, div);
    }else{
      classicComposeExpand(col, div);
    }
    try{
      if(typeof hideTip === 'function') hideTip();
      const inp = document.getElementById('chatSearchInput');
      if(inp && !inp.value.trim() && typeof toggleChatSearch === 'function'){
        toggleChatSearch(false);
      }
    }catch(e){}
    setTimeout(()=>{
      const ed = document.getElementById('composeText');
      if(ed && document.activeElement !== ed && (!document.activeElement || !document.activeElement.closest || !document.activeElement.closest('.browser-area'))){
        ed.focus();
      }
    }, isLiquid ? LIQUID_EXPAND_FOCUS_DELAY : (isGlass ? GLASS_EXPAND_FOCUS_DELAY : CLASSIC_EXPAND_FOCUS_DELAY));
  }
}

/* Send with animation: message slides from right into left, then agent via Decision */
document.getElementById('composeText').addEventListener('keydown',function(e){
if(SESS_IS_ARCHIVED){
  if(e.key==='Enter'){
    e.preventDefault();
    showArchiveToast();
  }
  return;
}
if(typeof isSlashCmdPopVisible === 'function' && isSlashCmdPopVisible()){
  if(e.key==='ArrowDown'){
    e.preventDefault();
    navigateSlashCmd(1);
    return;
  }
  if(e.key==='ArrowUp'){
    e.preventDefault();
    navigateSlashCmd(-1);
    return;
  }
  if(e.key==='Enter'||e.key==='Tab'){
    e.preventDefault();
    applySelectedSlashCmd();
    return;
  }
  if(e.key==='Escape'){
    e.preventDefault();
    hideSlashCmdPop();
    return;
  }
}
if(e.key==='Escape'&&WAITING_FOR_EDIT&&WAITING_FOR_EDIT.sid===(SESS.id||'')){
  e.preventDefault();
  cancelWaitingForEdit();
  return;
}
if(e.key==='Escape'&&EDITING_QUEUED_MSG&&EDITING_QUEUED_MSG.sid===getCurrentQueueId()){
  e.preventDefault();
  cancelEditingQueuedMsg();
  return;
}
/* Enter sends (like the Send button); Shift+Enter starts a NEW PARAGRAPH; other modifiers do nothing */
if(e.key==='Enter'&&!e.shiftKey&&!e.ctrlKey&&!e.altKey&&!e.metaKey){e.preventDefault();sendMsg();}
else if(e.key==='Enter'&&e.shiftKey&&!e.ctrlKey&&!e.altKey&&!e.metaKey){e.preventDefault();newPara();}
else if(e.key==='Backspace'||e.key==='Delete'){
  const sel=window.getSelection();
  if(sel&&sel.rangeCount>0&&sel.isCollapsed){
    const r=sel.getRangeAt(0);
    let chipToDelete=null;
    if(e.key==='Backspace'){
      if(r.startContainer.nodeType===Node.TEXT_NODE){
        if(r.startOffset===0){
          const prev=r.startContainer.previousSibling;
          if(prev&&prev.nodeType===Node.ELEMENT_NODE&&prev.classList.contains('inline-folder-chip')){
            chipToDelete=prev;
          }
        }else if(r.startOffset===1&&r.startContainer.textContent===' '){
          const prev=r.startContainer.previousSibling;
          if(prev&&prev.nodeType===Node.ELEMENT_NODE&&prev.classList.contains('inline-folder-chip')){
            chipToDelete=prev;
            r.startContainer.remove();
          }
        }
      }else if(r.startContainer.nodeType===Node.ELEMENT_NODE){
        if(r.startOffset>0){
          const prev=r.startContainer.childNodes[r.startOffset-1];
          if(prev&&prev.nodeType===Node.ELEMENT_NODE&&prev.classList.contains('inline-folder-chip')){
            chipToDelete=prev;
          }
        }
      }
    }else if(e.key==='Delete'){
      if(r.startContainer.nodeType===Node.TEXT_NODE){
        if(r.startOffset===r.startContainer.textContent.length){
          const next=r.startContainer.nextSibling;
          if(next&&next.nodeType===Node.ELEMENT_NODE&&next.classList.contains('inline-folder-chip')){
            chipToDelete=next;
          }
        }
      }else if(r.startContainer.nodeType===Node.ELEMENT_NODE){
        if(r.startOffset<r.startContainer.childNodes.length){
          const next=r.startContainer.childNodes[r.startOffset];
          if(next&&next.nodeType===Node.ELEMENT_NODE&&next.classList.contains('inline-folder-chip')){
            chipToDelete=next;
          }
        }
      }
    }
    if(chipToDelete){
      e.preventDefault();
      const parent=chipToDelete.parentNode;
      const prevSib=chipToDelete.previousSibling;
      chipToDelete.remove();
      if(parent){
        const nr=document.createRange();
        if(prevSib){
          if(prevSib.nodeType===Node.TEXT_NODE){
            nr.setStart(prevSib,prevSib.textContent.length);
          }else{
            nr.setStartAfter(prevSib);
          }
        }else{
          nr.setStart(parent,0);
        }
        nr.collapse(true);
        sel.removeAllRanges();
        sel.addRange(nr);
      }
      normalizeEditorLines();
    }
  }
}
});

/* ---- Chat Minimap: lazy-load-synced user message map with real DB indices
   and up to 3 collapsed date-range dots above / below the visible window ---- */
let RAIL_MAX=10;
let railMsgs=[];   /* each: {dbIndex: 1-based real DB index, ts: ms, text: string, el: bubble|null} */
let railStart=0;   /* first index in railMsgs shown as a line */
let _railBatchSuppress=false;

function _formatRailDisplayText(text, folders){
  let out = String(text || '');
  if(Array.isArray(folders) && folders.length > 0){
    const sorted = [...folders].filter(f => f && f.path).sort((a, b) => b.path.length - a.path.length);
    for(const f of sorted){
      out = out.split(f.path).join(f.name);
    }
  }
  out = out.replace(/\s+/g, ' ').trim();
  return out;
}

function setRailMax(n){
  const v = Math.max(5, Math.min(15, isNaN(n) ? 10 : Math.round(n)));
  RAIL_MAX = v;
  const r = document.getElementById('railRange'), lv = document.getElementById('railRangeVal');
  if(r){ r.value = v; }
  if(lv){ lv.textContent = v; }
  railStart = Math.max(0, Math.min(Math.max(0, railMsgs.length - RAIL_MAX), railStart));
  railRender();
}
function railRangeLive(){
  const v = parseInt(document.getElementById('railRange').value, 10);
  setRailMax(v);
}
function retryRangeLive(){document.getElementById('retryRangeVal').textContent=document.getElementById('retryRange').value;}
function gateRangeLive(){document.getElementById('gateRangeVal').textContent=document.getElementById('gateRange').value+'%';}
function voiceIntentThresholdLive(v){const el=document.getElementById('voiceIntentThresholdVal');const n=parseFloat(v);if(el)el.textContent=(isNaN(n)?0.5:n).toFixed(2);}
function stepNumber(id, delta){
  const el = document.getElementById(id);
  if(!el) return;
  const min = el.min !== '' ? parseInt(el.min, 10) : -Infinity;
  const max = el.max !== '' ? parseInt(el.max, 10) : Infinity;
  const step = el.step !== '' ? parseInt(el.step, 10) : 1;
  let val = (parseInt(el.value, 10) || min) + (delta * step);
  if(val < min) val = min;
  if(val > max) val = max;
  el.value = val;
  el.dispatchEvent(new Event('input', {bubbles: true}));
  el.dispatchEvent(new Event('change', {bubbles: true}));
}

/** Seed the entire minimap from ALL user_msg events in SQLite so DB indices (#N)
 *  and date-range dots stay 100% accurate before older chunks are lazy-loaded. */
function railSeedFromEvents(evs){
  railMsgs = [];
  railStart = 0;
  if(!Array.isArray(evs) || evs.length === 0){
    railRender();
    return;
  }
  let dbIdx = 0;
  for(let i = 0; i < evs.length; i++){
    const ev = evs[i];
    if(!ev || ev.ev !== 'user_msg') continue;
    dbIdx++;
    const tsNum = Number(ev.ts || 0) || 0;
    const rawTxt = _formatRailDisplayText(ev.text || '', ev.folders);
    const hasAtt = Array.isArray(ev.attachments) && ev.attachments.length > 0;
    const disp = rawTxt || (hasAtt ? '[Attachment]' : '');
    railMsgs.push({
      dbIndex: dbIdx,
      ts: tsNum,
      text: disp,
      el: null
    });
  }
  railStart = Math.max(0, railMsgs.length - RAIL_MAX);
  railRender();
}

/** Link a rendered user bubble to its pre-seeded DB entry (during initial/lazy load),
 *  or append a brand-new live message at the end. */
function railAdd(el, text, ts){
  const tsNum = Number(ts || 0) || 0;
  const disp = String(text || '').replace(/\s+/g, ' ').trim();
  if(railMsgs.length > 0){
    // Exact timestamp match to an unlinked entry (handles lazy-loaded older chunks cleanly)
    let match = null;
    if(tsNum > 0){
      for(let i = railMsgs.length - 1; i >= 0; i--){
        const it = railMsgs[i];
        if(!it.el && it.ts === tsNum){
          match = it;
          break;
        }
      }
      if(!match){
        for(let i = railMsgs.length - 1; i >= 0; i--){
          const it = railMsgs[i];
          if(!it.el && it.ts > 0 && Math.abs(it.ts - tsNum) <= 5 && it.text === disp){
            match = it;
            break;
          }
        }
      }
    }
    if(match){
      match.el = el;
      if(disp && !match.text) match.text = disp;
      railRender();
      return;
    }
  }
  // Brand-new live message sent by user
  const follow = railMsgs.length <= RAIL_MAX || railStart >= Math.max(0, railMsgs.length - RAIL_MAX);
  const nextDbIdx = railMsgs.length > 0 ? ((railMsgs[railMsgs.length - 1].dbIndex || railMsgs.length) + 1) : 1;
  railMsgs.push({
    dbIndex: nextDbIdx,
    ts: tsNum || Date.now(),
    text: disp || '[Attachment]',
    el: el
  });
  if(follow){
    railStart = Math.max(0, railMsgs.length - RAIL_MAX);
  }
  railRender();
}

function railReset(){
  railMsgs = [];
  railStart = 0;
  const rail = document.getElementById('msgRail');
  if(rail) rail.innerHTML = '';
  const wrap = document.getElementById('stickyFollowerWrap');
  if(wrap){ wrap.classList.remove('visible'); wrap.style.display = 'none'; }
  _currentStickyRow = null;
  railTipHide();
}

function getTopmostVisibleRailIndex(){
  const count = railMsgs.length;
  if(!count) return -1;
  const container = document.getElementById('messages') || document.getElementById('chatCol');
  if(!container) return 0;
  const cRect = container.getBoundingClientRect();
  const topThreshold = Math.max(0, cRect.top);
  const bottomThreshold = Math.min(window.innerHeight, cRect.bottom);

  let firstLoadedIdx = -1;
  // 1. If any rendered user message is currently visible in viewport, pick topmost
  for(let i = 0; i < count; i++){
    const item = railMsgs[i];
    if(!item || !item.el || !item.el.isConnected) continue;
    if(firstLoadedIdx === -1) firstLoadedIdx = i;
    const targetEl = item.el.closest('.msg-row') || item.el;
    const r = targetEl.getBoundingClientRect();
    if(r.bottom > topThreshold + 12 && r.top < bottomThreshold){
      return i;
    }
  }

  // 2. Preserve the last user message scrolled past (reading a long agent reply)
  let lastPassedIdx = -1;
  for(let i = 0; i < count; i++){
    const item = railMsgs[i];
    if(!item || !item.el || !item.el.isConnected) continue;
    const targetEl = item.el.closest('.msg-row') || item.el;
    const r = targetEl.getBoundingClientRect();
    if(r.top <= topThreshold + 30){
      lastPassedIdx = i;
    } else {
      break;
    }
  }
  if(lastPassedIdx >= 0) return lastPassedIdx;
  return firstLoadedIdx >= 0 ? firstLoadedIdx : 0;
}

function railHighlightActive(){
  const activeIdx = getTopmostVisibleRailIndex();
  const lines = document.querySelectorAll('#msgRail .rail-line');
  lines.forEach(l => {
    const idx = parseInt(l.dataset.idx, 10);
    l.classList.toggle('active', idx === activeIdx);
  });
}

/* ---- Smart Date-Range Bucketing (strictly <= 3 dots per side!) ---- */
function _railStartOfWeek(d){
  const dt = new Date(d.getFullYear(), d.getMonth(), d.getDate());
  const day = (dt.getDay() + 6) % 7; // Monday = 0
  dt.setDate(dt.getDate() - day);
  return dt;
}

function _railBucketKey(ts, mode, yearSpan){
  const d = new Date(ts || 0);
  if(mode === 'day'){
    return d.getFullYear() + '-' + (d.getMonth() + 1) + '-' + d.getDate();
  }
  if(mode === 'week'){
    const w = _railStartOfWeek(d);
    return 'W' + w.getFullYear() + '-' + (w.getMonth() + 1) + '-' + w.getDate();
  }
  if(mode === 'month'){
    return 'M' + d.getFullYear() + '-' + (d.getMonth() + 1);
  }
  if(mode === 'year'){
    return 'Y' + d.getFullYear();
  }
  const span = yearSpan || 2;
  return 'YS' + span + '-' + Math.floor(d.getFullYear() / span);
}

function _formatRailDateShort(ts, isFa){
  if(!ts || ts <= 0) return '';
  try {
    const locale = isFa ? 'fa-IR' : 'en-US';
    return new Date(ts).toLocaleDateString(locale, { year: 'numeric', month: 'short', day: 'numeric' });
  } catch(_) {
    const d = new Date(ts);
    return d.getFullYear() + '/' + (d.getMonth() + 1) + '/' + d.getDate();
  }
}

function _formatRailBucketRange(minTs, maxTs, isFa){
  if(!minTs && !maxTs) return isFa ? 'پیام‌های قدیمی‌تر' : 'Earlier messages';
  const a = _formatRailDateShort(minTs || maxTs, isFa);
  const b = _formatRailDateShort(maxTs || minTs, isFa);
  if(a === b) return a;
  return isFa ? (a + ' تا ' + b) : (a + ' – ' + b);
}

function _bucketRailSlice(startIdx, endIdx){
  if(endIdx <= startIdx) return [];
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const modes = [
    ['day', 1], ['week', 1], ['month', 1], ['year', 1],
    ['multi-year', 2], ['multi-year', 3], ['multi-year', 5],
    ['multi-year', 10], ['multi-year', 20], ['multi-year', 50]
  ];
  let chosen = null;
  for(const [mode, span] of modes){
    const buckets = [];
    let curKey = null;
    let cur = null;
    for(let i = startIdx; i < endIdx; i++){
      const it = railMsgs[i];
      const ts = (it && it.ts > 0) ? it.ts : 0;
      const k = ts > 0 ? _railBucketKey(ts, mode, span) : 'nodate';
      if(k !== curKey){
        if(cur) buckets.push(cur);
        curKey = k;
        cur = { firstIdx: i, lastIdx: i, count: 1, minTs: ts, maxTs: ts };
      } else {
        cur.lastIdx = i;
        cur.count++;
        if(ts > 0 && (cur.minTs === 0 || ts < cur.minTs)) cur.minTs = ts;
        if(ts > cur.maxTs) cur.maxTs = ts;
      }
    }
    if(cur) buckets.push(cur);
    chosen = buckets;
    if(buckets.length <= 3) break;
  }
  // Absolute safety guarantee: never emit more than 3 dots
  if(chosen && chosen.length > 3){
    const total = endIdx - startIdx;
    const per = Math.ceil(total / 3);
    const clamped = [];
    for(let s = startIdx; s < endIdx; s += per){
      const e = Math.min(endIdx, s + per);
      let minTs = 0, maxTs = 0;
      for(let j = s; j < e; j++){
        const ts = railMsgs[j].ts || 0;
        if(ts > 0 && (minTs === 0 || ts < minTs)) minTs = ts;
        if(ts > maxTs) maxTs = ts;
      }
      clamped.push({ firstIdx: s, lastIdx: e - 1, count: e - s, minTs, maxTs });
    }
    chosen = clamped;
  }
  return (chosen || []).map(b => ({
    firstIdx: b.firstIdx,
    lastIdx: b.lastIdx,
    count: b.count,
    label: _formatRailBucketRange(b.minTs, b.maxTs, isFa)
  }));
}

function jumpToRailMessage(targetIdx){
  if(targetIdx < 0 || targetIdx >= railMsgs.length) return;
  const item = railMsgs[targetIdx];
  if(!item) return;

  const curActiveIdx = getTopmostVisibleRailIndex();
  const needsLoad = !item.el || !item.el.isConnected;
  const isFar = needsLoad || curActiveIdx < 0 || Math.abs(targetIdx - curActiveIdx) > 3;

  // Ensure the minimap window immediately centers on target
  if(railMsgs.length > RAIL_MAX){
    railStart = Math.max(0, Math.min(railMsgs.length - RAIL_MAX, targetIdx - Math.floor((RAIL_MAX - 1) / 2)));
  }

  // If the target message is in an unloaded older chunk, render up to it in ONE single batch (zero freeze!)
  if(needsLoad && typeof loadSessionChunksUntilTs === 'function'){
    loadSessionChunksUntilTs(item.ts);
  }

  const performJump = () => {
    const it = railMsgs[targetIdx];
    if(!it || !it.el || !it.el.isConnected) return false;
    const target = it.el.closest('.msg-row') || it.el;
    const c = document.getElementById('messages');
    const reduced = document.documentElement.getAttribute('data-reduced-motion') === '1';
    if(isFar || reduced){
      if(c){
        const prevBeh = c.style.scrollBehavior;
        c.style.scrollBehavior = 'auto';
        target.scrollIntoView({ behavior: 'auto', block: 'start' });
        c.style.scrollBehavior = prevBeh;
      } else {
        target.scrollIntoView({ behavior: 'auto', block: 'start' });
      }
    } else {
      target.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
    it.el.style.transition = reduced ? 'none' : 'box-shadow .3s ease';
    it.el.style.boxShadow = '0 0 0 2px color-mix(in srgb, var(--accent) 75%, transparent), 0 0 12px color-mix(in srgb, var(--accent) 32%, transparent)';
    setTimeout(() => { if(it.el) it.el.style.boxShadow = ''; }, 850);
    railRender();
    setTimeout(railFollowScroll, isFar ? 60 : 320);
    return true;
  };

  if(!performJump()){
    requestAnimationFrame(performJump);
  }
}

function railRender(){
  if(_railBatchSuppress) return;
  const rail = document.getElementById('msgRail');
  if(!rail) return;
  rail.innerHTML = '';
  const total = railMsgs.length;
  if(total === 0) return;

  railStart = Math.max(0, Math.min(Math.max(0, total - RAIL_MAX), railStart));
  const end = Math.min(total, railStart + RAIL_MAX);
  const activeIdx = getTopmostVisibleRailIndex();
  const clearNear = () => rail.querySelectorAll('.rail-line.is-near').forEach(el => el.classList.remove('is-near'));

  const _isRailItemBookmarked = it => {
    if (!it || !window._SESSION_BOOKMARKS || window._SESSION_BOOKMARKS.size === 0) return false;
    if (it.el) {
      let sib = it.el.nextElementSibling;
      while (sib && !sib.classList.contains('user')) {
        const b = sib.classList && sib.classList.contains('agent') ? sib : (sib.querySelector ? sib.querySelector('.bubble.agent') : null);
        if (b && b.dataset && b.dataset.msgKey && window._SESSION_BOOKMARKS.has(String(b.dataset.msgKey))) return true;
        sib = sib.nextElementSibling;
      }
    }
    return it.ts ? window._SESSION_BOOKMARKS.has(String(it.ts)) : false;
  };
  const _countBookmarkedInBucket = bucket => {
    let n = 0;
    const f = Math.max(0, Number(bucket.firstIdx || 0));
    const l = Math.min(total - 1, Number(bucket.lastIdx || 0));
    for (let k = f; k <= l; k++) {
      if (_isRailItemBookmarked(railMsgs[k])) n++;
    }
    return n;
  };

  const makeDotEl = (bucket, isAbove) => {
    const bmCnt = _countBookmarkedInBucket(bucket);
    bucket.bmCount = bmCnt;
    const dot = document.createElement('div');
    dot.className = 'rail-dot' + (bmCnt > 0 ? ' has-bookmark' : '');
    dot.setAttribute('role', 'button');
    dot.setAttribute('aria-label', bucket.label + ' (' + bucket.count + ')');
    dot.addEventListener('mouseenter', () => {
      clearNear();
      railDotTipShow(bucket, dot);
    });
    dot.addEventListener('mouseleave', () => {
      railTipHide();
    });
    dot.addEventListener('click', () => {
      railTipHide();
      jumpToRailMessage(isAbove ? bucket.firstIdx : bucket.lastIdx);
    });
    return dot;
  };

  // Top collapsed date-range dots (max 3)
  const aboveBuckets = _bucketRailSlice(0, railStart);
  if(aboveBuckets.length > 0){
    const topGrp = document.createElement('div');
    topGrp.className = 'rail-dot-group is-top';
    aboveBuckets.forEach(b => topGrp.appendChild(makeDotEl(b, true)));
    rail.appendChild(topGrp);
  }

  // Visible message lines
  const linesGrp = document.createElement('div');
  linesGrp.className = 'rail-lines-group';
  for(let i = railStart; i < end; i++){
    const it = railMsgs[i];
    const isBm = _isRailItemBookmarked(it);
    const line = document.createElement('div');
    line.className = 'rail-line' + (i === activeIdx ? ' active' : '') + (!it.el ? ' is-unloaded' : '') + (isBm ? ' is-bookmarked' : '');
    line.dataset.idx = String(i);
    line.dataset.bm = isBm ? '1' : '0';
    const dbNum = it.dbIndex || (i + 1);
    line.setAttribute('role', 'button');
    line.setAttribute('aria-label', 'Jump to message ' + dbNum);
    const rawBarW = Math.round(Math.max(10, Math.min(22, 10 + (it.text || '').length / 10)));
    const barW = isBm ? Math.max(8, rawBarW - 5) : rawBarW;
    line.style.setProperty('--rl-w', barW + 'px');
    line.addEventListener('mouseenter', () => {
      clearNear();
      if(line.previousElementSibling) line.previousElementSibling.classList.add('is-near');
      if(line.nextElementSibling) line.nextElementSibling.classList.add('is-near');
      railTipShow(i, line);
    });
    line.addEventListener('mouseleave', () => {
      clearNear();
      railTipHide();
    });
    line.addEventListener('click', () => {
      railTipHide();
      jumpToRailMessage(i);
    });
    linesGrp.appendChild(line);
  }
  rail.appendChild(linesGrp);

  // Bottom collapsed date-range dots (max 3)
  const belowBuckets = _bucketRailSlice(end, total);
  if(belowBuckets.length > 0){
    const botGrp = document.createElement('div');
    botGrp.className = 'rail-dot-group is-bottom';
    belowBuckets.forEach(b => botGrp.appendChild(makeDotEl(b, false)));
    rail.appendChild(botGrp);
  }
}

function _positionRailTip(tip, anchorEl){
  const r = (anchorEl && anchorEl.getBoundingClientRect) ? anchorEl.getBoundingClientRect() : { top: window.innerHeight / 2, bottom: window.innerHeight / 2, right: 44 };
  let top = Math.round((r.top + r.bottom) / 2);
  const pad = 24;
  if(top < pad) top = pad;
  if(top > window.innerHeight - pad) top = window.innerHeight - pad;
  tip.style.left = Math.round((r.right || 44) + 12) + 'px';
  tip.style.top = top + 'px';
  tip.classList.add('show');
}

function railTipShow(i, anchorEl){
  const tip = document.getElementById('railTip');
  if(!tip || !railMsgs[i]) return;
  const it = railMsgs[i];
  const dbNum = it.dbIndex || (i + 1);
  let t = (it.text || '').replace(/\s+/g, ' ').trim();
  if(t.length > 88){ t = t.slice(0, 88) + '…'; }
  tip.innerHTML = '<span class="rail-tip-idx">#' + dbNum + '</span><span class="rail-tip-txt"></span>';
  const txtEl = tip.querySelector('.rail-tip-txt');
  if(txtEl) txtEl.textContent = t;
  if (anchorEl && anchorEl.dataset && anchorEl.dataset.bm === '1') {
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const bmNote = document.createElement('div');
    bmNote.className = 'rail-tip-bm';
    bmNote.textContent = isFa ? 'بوکمارک شده' : 'Bookmarked';
    tip.appendChild(bmNote);
  }
  _positionRailTip(tip, anchorEl);
}

function railDotTipShow(bucket, anchorEl){
  const tip = document.getElementById('railTip');
  if(!tip || !bucket) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const countTxt = isFa ? (bucket.count + ' پیام') : (bucket.count + (bucket.count === 1 ? ' msg' : ' msgs'));
  tip.innerHTML = '<span class="rail-tip-idx rail-tip-count"></span><span class="rail-tip-txt"></span>';
  tip.querySelector('.rail-tip-count').textContent = countTxt;
  tip.querySelector('.rail-tip-txt').textContent = bucket.label;
  if (bucket.bmCount && bucket.bmCount > 0) {
    const bmNote = document.createElement('div');
    bmNote.className = 'rail-tip-bm';
    bmNote.textContent = isFa
      ? (bucket.bmCount + ' پیام بوکمارک شده در این مجموعه')
      : (bucket.bmCount + (bucket.bmCount === 1 ? ' bookmarked message in this group' : ' bookmarked messages in this group'));
    tip.appendChild(bmNote);
  }
  _positionRailTip(tip, anchorEl);
}

function railTipMove(){}
function railTipHide(){const tip=document.getElementById('railTip');if(tip)tip.classList.remove('show');}

/* single mouse wheel handler over the rail — proportional, gentle speed */
let railWheelAcc = 0;
(function(){
  const railEl = document.getElementById('msgRail');
  if(!railEl) return;
  railEl.addEventListener('wheel', function(e){
    e.preventDefault();
    const count = railMsgs.length;
    if(count <= RAIL_MAX) return;
    railWheelAcc += e.deltaY;
    const steps = Math.trunc(railWheelAcc / 60);
    if(!steps) return;
    railWheelAcc -= steps * 60;
    const next = Math.max(0, Math.min(count - RAIL_MAX, railStart + steps));
    if(next !== railStart){
      railStart = next;
      railRender();
    }
  }, { passive: false });
})();

/* when the user scrolls the chat, the rail follows: it shows the messages
   centered around activeIdx so that both past and upcoming messages are pre-loaded */
function railFollowScroll(){
  const count=railMsgs.length;
  if(!count){return;}
  const activeIdx=getTopmostVisibleRailIndex();
  if(activeIdx>=0 && count > RAIL_MAX){
    const idealStart = Math.max(0, Math.min(count - RAIL_MAX, activeIdx - Math.floor((RAIL_MAX - 1) / 2)));
    if(idealStart !== railStart){
      railStart = idealStart;
      railRender();
      return;
    }
  }
  railHighlightActive();
}
['messages','chatCol'].forEach(id=>{const c=document.getElementById(id);if(c){c.addEventListener('scroll',()=>{requestAnimationFrame(railFollowScroll);},{passive:true});}});
window.addEventListener('resize',()=>{requestAnimationFrame(railFollowScroll);});

/* ---- Sticky Follower User Message controller (the actual message follows, returns home on scroll) ---- */
let _currentStickyRow = null;

function jumpToStickyUserMsg(row, e){
  if(e){
    if(e.cancelable) e.preventDefault();
    e.stopPropagation();
  }
  if(!row || !document.body.contains(row)) return;
  hideTip();
  const m = document.getElementById('messages');
  if(!m) return;

  // Un-stick the row first and clear transform so its static layout position can be read precisely
  row.classList.remove('is-sticky-follower');
  row.style.transform = '';
  const b = row.querySelector('.bubble');
  if(b){
    b.removeAttribute('data-tip-en');
    b.removeAttribute('data-tip-fa');
  }

  // Exact static distance from top of messages scrollable content to row
  const staticTop = parseFloat(row.dataset.staticTop || String(row.offsetTop));
  const targetTop = Math.max(0, staticTop - 20);

  smoothScrollChatToTarget(targetTop, () => {
    if(row) {
      row.classList.remove('is-sticky-follower');
      row.style.transform = '';
      const b = row.querySelector('.bubble');
      if(b){
        b.removeAttribute('data-tip-en');
        b.removeAttribute('data-tip-fa');
        // Flash a subtle accent pulse to highlight user message
        b.style.transition = 'box-shadow .35s ease';
        b.style.boxShadow = '0 0 0 2px var(--accent), 0 0 16px color-mix(in srgb, var(--accent) 35%, transparent)';
        setTimeout(() => { b.style.boxShadow = ''; }, 1000);
      }
    }
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
  });
}

function smoothScrollChatToTarget(targetTop, onDone){
  const c = document.getElementById('messages') || document.getElementById('chatCol');
  if(!c) return;
  if(typeof panRaf !== 'undefined' && panRaf) cancelAnimationFrame(panRaf);
  if(typeof pan !== 'undefined'){ pan.on = false; pan.active = false; }
  const panEl = document.getElementById('chatCol');
  if(panEl) panEl.classList.remove('panning');
  if(typeof stopJumpAnimation === 'function') stopJumpAnimation();
  _isChatProgrammaticScroll = true;
  _isJumping = true;
  const startTop = c.scrollTop;
  const distance = targetTop - startTop;
  if(Math.abs(distance) <= 2){
    c.scrollTop = targetTop;
    _isJumping = false;
    _isChatProgrammaticScroll = false;
    if(onDone) onDone();
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    if(typeof railFollowScroll === 'function') railFollowScroll();
    return;
  }
  const startTime = performance.now();
  const duration = Math.min(420, Math.max(180, Math.abs(distance) * 0.2));
  function step(now){
    if(!_isJumping) return;
    const elapsed = now - startTime;
    const progress = Math.min(1, elapsed / duration);
    const ease = 1 - Math.pow(1 - progress, 3);
    c.scrollTop = startTop + distance * ease;
    _lastChatScrollTop = c.scrollTop;
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    if(typeof railFollowScroll === 'function') railFollowScroll();
    if(progress < 1){
      _jumpRaf = requestAnimationFrame(step);
    } else {
      c.scrollTop = targetTop;
      _isJumping = false;
      _isChatProgrammaticScroll = false;
      if(onDone) onDone();
      if(typeof updateStickyFollower === 'function') updateStickyFollower();
      if(typeof railFollowScroll === 'function') railFollowScroll();
    }
  }
  _jumpRaf = requestAnimationFrame(step);
}

function updateStickyFollower(){
  if(_isJumping) return;
  const messages = document.getElementById('messages');
  if(!messages){
    if(_currentStickyRow){
      _currentStickyRow.classList.remove('is-sticky-follower');
      _currentStickyRow.style.transform = '';
      _currentStickyRow = null;
    }
    return;
  }

  const userRows = Array.from(messages.querySelectorAll('.msg-row.user'));
  if(!userRows.length){
    if(_currentStickyRow){
      _currentStickyRow.classList.remove('is-sticky-follower');
      _currentStickyRow.style.transform = '';
      _currentStickyRow = null;
    }
    return;
  }

  function clearAllSticky(){
    userRows.forEach(r => {
      r.classList.remove('is-sticky-follower');
      r.style.transform = '';
      const b = r.querySelector('.bubble');
      if(b){
        b.removeAttribute('data-tip-en');
        b.removeAttribute('data-tip-fa');
      }
    });
    _currentStickyRow = null;
  }

  // Continuously record staticTop on all rows while they are not sticky
  userRows.forEach(r => {
    if(!r.classList.contains('is-sticky-follower')){
      r.dataset.staticTop = String(r.offsetTop);
    }
  });

  // If user is at or near the top of the chat, no message should ever be sticky
  if(messages.scrollTop <= 25){
    clearAllSticky();
    return;
  }

  // If there is only 1 user message and no following content (or it's the very first message with no reply yet)
  if(userRows.length === 1 && (!userRows[0].nextElementSibling || userRows[0] === messages.lastElementChild)){
    clearAllSticky();
    return;
  }

  const currentScrollTop = messages.scrollTop;
  const cRect = messages.getBoundingClientRect();
  const MIN_TURN_SPAN = 380; // Minimum content height between messages to qualify for a sticky follower

  let candidateIdx = -1;
  for(let i = 0; i < userRows.length; i++){
    const row = userRows[i];
    if(row.classList.contains('is-compacted')){
      continue;
    }
    const staticTop = parseFloat(row.dataset.staticTop || String(row.offsetTop));
    const nextRow = userRows[i + 1] || null;
    const nextStaticTop = nextRow ? parseFloat(nextRow.dataset.staticTop || String(nextRow.offsetTop)) : messages.scrollHeight;
    const turnSpan = nextStaticTop - staticTop;

    // 1. If distance between messages is short, do NOT activate sticky follower for this turn
    if(turnSpan < MIN_TURN_SPAN){
      continue;
    }

    // 2. User must have scrolled down past this user message
    if(currentScrollTop < staticTop + 45){
      continue;
    }

    // 3. If there is a next message, check if user has already scrolled past this turn completely
    if(nextRow && currentScrollTop >= nextStaticTop + 45){
      continue;
    }

    // 4. When scrolling down, as soon as the user reaches the next message (it enters viewport),
    // the sticky follower disappears! Also when scrolling up, user must scroll far enough away
    // from the next message before this follower can reappear.
    if(nextRow){
      const nrRect = nextRow.getBoundingClientRect();
      const reachThreshold = cRect.bottom - 60;
      if(nrRect.top < reachThreshold){
        continue;
      }
    }

    candidateIdx = i;
    break;
  }

  if(candidateIdx < 0){
    clearAllSticky();
    return;
  }

  const activeRow = userRows[candidateIdx];

  // Remove sticky from all other rows
  userRows.forEach(r => {
    if(r !== activeRow){
      r.classList.remove('is-sticky-follower');
      r.style.transform = '';
      const b = r.querySelector('.bubble');
      if(b){
        b.removeAttribute('data-tip-en');
        b.removeAttribute('data-tip-fa');
      }
    }
  });

  // Mark activeRow as sticky follower
  activeRow.style.transform = '';
  if(!activeRow.classList.contains('is-sticky-follower')){
    activeRow.classList.add('is-sticky-follower');
    const b = activeRow.querySelector('.bubble');
    if(b){
      b.setAttribute('data-tip-en', 'Jump to message');
      b.setAttribute('data-tip-fa', 'پرش به پیام');
    }
  }
  syncStickyMsgPreview(activeRow);
  _currentStickyRow = activeRow;
}
function syncStickyMsgPreview(row){
  if(!row) return;
  const b = row.querySelector('.bubble');
  const body = b && b.querySelector('.user-msg-body');
  if(!b || !body) return;
  let preview = b.querySelector('.sticky-msg-preview');
  if(!preview){
    preview = document.createElement('div');
    preview.className = 'sticky-msg-preview';
    body.insertAdjacentElement('afterend', preview);
  }
  const raw = (body.innerText || body.textContent || '').replace(/\s+/g, ' ').trim();
  const w = Math.round(preview.clientWidth || b.clientWidth || 0);
  if(preview.dataset.src === raw && preview.dataset.w === String(w)) return;
  preview.dataset.src = raw;
  preview.dataset.w = String(w);
  const isRtl = typeof paraIsRtl === 'function' ? paraIsRtl(raw) : false;
  preview.setAttribute('dir', isRtl ? 'rtl' : 'ltr');
  preview.style.textAlign = isRtl ? 'right' : 'left';
  if(!raw){
    preview.textContent = '';
    return;
  }
  preview.textContent = raw;
  if(w <= 0) return;

  const measureLines = (el) => {
    const tn = el.firstChild;
    if(!tn || tn.nodeType !== 3) return [];
    const range = document.createRange();
    range.selectNodeContents(tn);
    const rects = Array.from(range.getClientRects()).filter(r => r.width > 0.5 && r.height > 0.5);
    const lines = [];
    for(const r of rects){
      const last = lines[lines.length - 1];
      if(!last || Math.abs(r.top - last.top) > r.height * 0.45){
        lines.push({ top: r.top, left: r.left, right: r.right });
      } else {
        last.left = Math.min(last.left, r.left);
        last.right = Math.max(last.right, r.right);
      }
    }
    return lines.map(l => l.right - l.left);
  };

  const fullLines = measureLines(preview);
  const limitW = w * 0.55;
  if(fullLines.length < 2 || (fullLines.length === 2 && fullLines[1] <= limitW)){
    return;
  }
  const words = raw.split(' ');
  let lo = 1, hi = words.length, best = 1;
  while(lo <= hi){
    const mid = (lo + hi) >> 1;
    preview.textContent = words.slice(0, mid).join(' ') + '...';
    const ls = measureLines(preview);
    const fits = ls.length < 2 || (ls.length === 2 && ls[1] <= limitW);
    if(fits){
      best = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  preview.textContent = words.slice(0, best).join(' ') + '...';
}
window.addEventListener('resize', () => { requestAnimationFrame(updateStickyFollower); });

/* ---- Bidirectional paragraphs: Persian-led or Persian-majority → RTL ---- */
const FA_RE=/[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF]/,EN_RE=/[A-Za-z]/;
function paraIsRtl(t){
const s=(t||'').trim();if(!s)return false;
let fa=0,en=0,first=null;
for(const ch of s){
if(FA_RE.test(ch)){fa++;if(first===null)first='fa';}
else if(EN_RE.test(ch)){en++;if(first===null)first='en';}
}
/* starts with Persian → RTL; otherwise the Persian/English balance decides */
return first==='fa'||(fa>0&&fa>en);
}
function createFolderChipElement(name, path){
  const span=document.createElement('span');
  span.className='inline-folder-chip';
  span.setAttribute('contenteditable','false');
  span.dataset.folderName=name;
  span.dataset.path=path||name;
  if(path){span.title=path;}
  span.innerHTML='<svg class="folder-chip-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 8 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg><span class="folder-chip-name">'+escapeHtml(name)+'</span>';
  span.addEventListener('click', (e) => {
    openFolderMenu(span.dataset.path || span.dataset.folderName, span.dataset.folderName, e);
  });
  span.addEventListener('contextmenu', (e) => {
    openFolderMenu(span.dataset.path || span.dataset.folderName, span.dataset.folderName, e);
  });
  return span;
}

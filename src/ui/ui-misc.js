/* ========================================================
   ui-misc.js — Pan drag, hover copy/back, access level, connection monitor, clipboard, context menu, live session name
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== touch-like pan drag over the chat page =====
   Grab & drag anywhere in the chat column pans the message list like a phone.
   Buttons, links, inputs and ANY clickable element (pointer cursor, delegated
   handlers included) are fully excluded — an incomplete click on them never
   turns into a pan. Text selection is suppressed only while panning. */
const panEl=document.getElementById('chatCol');
let panEnabled=true;
const PAN_SKIP='a,button,input,select,textarea,label,summary,img,[contenteditable]';
const pan={on:false,active:false,x:0,y:0,st:0,pt:0,v:0,lt:0};
let panRaf=null;
document.addEventListener('change',function(e){
  if(!e.target)return;
  if(e.target.id==='panToggle'){
    panEnabled=e.target.checked;
    document.querySelectorAll('#sessList .sess-row').forEach(r=>{ r.draggable = !panEnabled; });
  }
  if(e.target.id==='reducedMotionToggle')applyReducedMotion(e.target.checked);
  if(e.target.id==='autoRetryRateLimitToggle')autoRetryRateLimitEnabled=!!e.target.checked;
});

/* Touch-style panning inside the Sessions list (#sessList) when panEnabled is ON;
   when panEnabled is OFF, native drag-and-drop (session ID dragging) stays active. */
(function(){
  const fwPan = { on:false, active:false, y:0, x:0, st:0, pt:0, v:0, lt:0, raf:null, el:null };
  document.addEventListener('mousedown', function(e){
    if(fwPan.raf){ cancelAnimationFrame(fwPan.raf); fwPan.raf = null; }
    fwPan.on = false; fwPan.active = false; fwPan.v = 0; fwPan.el = null;
    if(!panEnabled || e.button !== 0) return;
    const fwb = e.target && e.target.closest ? e.target.closest('.flow-wrap-body') : null;
    if(!fwb || fwb.scrollHeight <= fwb.clientHeight + 2) return;
    // Never pan when interacting with or selecting text inside input/output boxes or controls.
    if(e.target.closest('.tc-io, .tc-io-body, .codebox, pre, code, button, a, input, textarea, select, .step-note-full, .step-advisor-in, .step-advisor-out')) return;
    fwPan.on = true;
    fwPan.el = fwb;
    fwPan.x = e.clientX;
    fwPan.y = e.clientY;
    fwPan.st = fwb.scrollTop;
    fwPan.pt = fwb.scrollTop;
    fwPan.lt = performance.now();
  }, true);
  window.addEventListener('mousemove', function(e){
    if(!fwPan.on || !fwPan.el) return;
    if(!fwPan.active){
      if(Math.abs(e.clientY - fwPan.y) < 5 && Math.abs(e.clientX - fwPan.x) < 5) return;
      fwPan.active = true;
      fwPan.el.classList.add('panning');
    }
    e.preventDefault();
    const fwb = fwPan.el;
    fwb.scrollTop = fwPan.st - (e.clientY - fwPan.y);
    const now = performance.now(), dt = Math.max(1, now - fwPan.lt);
    fwPan.v = 0.75 * fwPan.v + 0.25 * (fwb.scrollTop - fwPan.pt) / dt;
    fwPan.pt = fwb.scrollTop;
    fwPan.lt = now;
  });
  window.addEventListener('mouseup', function(){
    if(!fwPan.on) return;
    const was = fwPan.active;
    const fwb = fwPan.el;
    fwPan.on = false;
    fwPan.active = false;
    if(fwb) fwb.classList.remove('panning');
    if(!was || !fwb) return;
    const eatClick = function(ev){ ev.stopPropagation(); ev.preventDefault(); };
    window.addEventListener('click', eatClick, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', eatClick, true), 120);
    let v = Math.max(-2.4, Math.min(2.4, fwPan.v));
    if(Math.abs(v) < 0.12) return;
    let last = performance.now();
    const step = function(){
      const now = performance.now(), dt = now - last; last = now;
      const before = fwb.scrollTop;
      fwb.scrollTop += v * dt;
      v *= Math.pow(0.94, dt / 16.7);
      if(Math.abs(v) < 0.04 || fwb.scrollTop === before) return;
      fwPan.raf = requestAnimationFrame(step);
    };
    fwPan.raf = requestAnimationFrame(step);
  });
})();

(function(){
  const sessPan = { on:false, active:false, justDragged:false, y:0, x:0, st:0, pt:0, v:0, lt:0, raf:null, list:null };
  document.addEventListener('mousedown', function(e){
    if(sessPan.raf){ cancelAnimationFrame(sessPan.raf); sessPan.raf = null; }
    sessPan.on = false; sessPan.active = false; sessPan.v = 0;
    if(!panEnabled || e.button !== 0) return;
    const list = e.target && e.target.closest ? e.target.closest('#sessList') : null;
    if(!list) return;
    if(e.target.closest('button, input, textarea, .sess-dots, .sess-mini')) return;
    sessPan.on = true;
    sessPan.list = list;
    sessPan.x = e.clientX;
    sessPan.y = e.clientY;
    sessPan.st = list.scrollTop;
    sessPan.pt = list.scrollTop;
    sessPan.lt = performance.now();
  }, true);
  window.addEventListener('mousemove', function(e){
    if(!sessPan.on || !sessPan.list) return;
    if(!sessPan.active){
      if(Math.abs(e.clientY - sessPan.y) < 5 && Math.abs(e.clientX - sessPan.x) < 5) return;
      sessPan.active = true;
      sessPan.list.classList.add('panning');
    }
    e.preventDefault();
    const list = sessPan.list;
    list.scrollTop = sessPan.st - (e.clientY - sessPan.y);
    const now = performance.now(), dt = Math.max(1, now - sessPan.lt);
    sessPan.v = 0.75 * sessPan.v + 0.25 * (list.scrollTop - sessPan.pt) / dt;
    sessPan.pt = list.scrollTop;
    sessPan.lt = now;
  });
  window.addEventListener('mouseup', function(){
    if(!sessPan.on) return;
    const was = sessPan.active;
    const list = sessPan.list;
    sessPan.on = false;
    sessPan.active = false;
    if(list) list.classList.remove('panning');
    if(!was || !list) return;
    sessPan.justDragged = true;
    window._sessPanJustDragged = true;
    setTimeout(() => { sessPan.justDragged = false; window._sessPanJustDragged = false; }, 240);
    let v = Math.max(-2.4, Math.min(2.4, sessPan.v));
    if(Math.abs(v) < 0.12) return;
    let last = performance.now();
    const step = function(){
      const now = performance.now(), dt = now - last; last = now;
      const before = list.scrollTop;
      list.scrollTop += v * dt;
      v *= Math.pow(0.94, dt / 16.7);
      if(Math.abs(v) < 0.04 || list.scrollTop === before) return;
      sessPan.raf = requestAnimationFrame(step);
    };
    sessPan.raf = requestAnimationFrame(step);
  });
  document.addEventListener('dragstart', function(e){
    if(panEnabled && e.target && e.target.closest && e.target.closest('#sessList .sess-row')){
      e.preventDefault();
    }
  }, true);
  document.addEventListener('click', function(e){
    if(sessPan.justDragged){
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);
})();
panEl.addEventListener('mousedown',function(e){
  if(typeof panRaf !== 'undefined' && panRaf) { cancelAnimationFrame(panRaf); panRaf = null; }
  pan.v = 0; pan.active = false; pan.on = false;
  if(typeof stopJumpAnimation === 'function' && !e.target.closest('#chatDownBtn') && !e.target.closest('.jump-msg-btn') && !e.target.closest('.is-sticky-follower')) stopJumpAnimation();
  if(!panEnabled)return;
  if(e.button!==0)return;
  const t=e.target;
  if(!t.closest)return;
  if(t.closest('.compose-area')||t.closest('.compose-editor')||t.closest('.divider'))return;
  if(t.closest(PAN_SKIP))return;
  /* If clicked inside any message bubble or chrome controls, allow normal text selection and interaction */
  if(t.closest('.bubble')||t.closest('.msg-row')||t.closest('.chat-header')||t.closest('.chat-top-right')||t.closest('.chat-unarchive-bar')||t.closest('.chat-down')||t.closest('.is-sticky-follower')||t.closest('.jump-msg-btn'))return;
  /* anything rendered with a pointer cursor is clickable (covers delegated click handlers too) */
  let n=t;
  while(n&&n!==panEl){
    if(getComputedStyle(n).cursor==='pointer')return;
    n=n.parentElement;
  }
  cancelAnimationFrame(panRaf);
  const m=document.getElementById('messages');
  pan.on=true;pan.active=false;
  pan.x=e.clientX;pan.y=e.clientY;pan.st=m.scrollTop;pan.pt=m.scrollTop;
  pan.v=0;pan.lt=performance.now();
});
window.addEventListener('mousemove',function(e){
  if(!pan.on)return;
  if(window.getSelection && window.getSelection().toString().length > 0){
    pan.on=false;pan.active=false;panEl.classList.remove('panning');return;
  }
  if(!pan.active){
    if(Math.abs(e.clientY-pan.y)<4&&Math.abs(e.clientX-pan.x)<4)return;
    pan.active=true;panEl.classList.add('panning');
    if(window.getSelection){const s=window.getSelection();if(s.rangeCount)s.removeAllRanges();}
  }
  e.preventDefault();
  if(window.getSelection){const s=window.getSelection();if(s.rangeCount)s.removeAllRanges();}
  const m=document.getElementById('messages');
  m.scrollTop=pan.st-(e.clientY-pan.y);
  const panDist = m.scrollHeight - m.scrollTop - m.clientHeight;
  if(panDist > 60){ USER_CHAT_SCROLLED_UP = true; } else { USER_CHAT_SCROLLED_UP = false; }
  const now=performance.now(),dt=Math.max(1,now-pan.lt);
  pan.v=0.75*pan.v+0.25*(m.scrollTop-pan.pt)/dt;
  pan.pt=m.scrollTop;pan.lt=now;
  if(typeof updateStickyFollower === 'function') updateStickyFollower();
  if(typeof railFollowScroll === 'function') railFollowScroll();
});
window.addEventListener('mouseup',function(){
  if(!pan.on)return;
  const was=pan.active;pan.on=false;pan.active=false;
  panEl.classList.remove('panning');
  if(was&&window.getSelection){const s=window.getSelection();if(s.rangeCount)s.removeAllRanges();}
  if(!was)return;
  /* touch-like flick: glide with exponential decay */
  let v=Math.max(-2.4,Math.min(2.4,pan.v));
  if(Math.abs(v)<0.15)return;
  const m=document.getElementById('messages');
  let last=performance.now();
  const step=function(){
    const now=performance.now(),dt=now-last;last=now;
    const before=m.scrollTop;
    m.scrollTop+=v*dt;
    const glideDist = m.scrollHeight - m.scrollTop - m.clientHeight;
    if(glideDist > 60){ USER_CHAT_SCROLLED_UP = true; } else { USER_CHAT_SCROLLED_UP = false; }
    v*=Math.pow(0.94,dt/16.7);
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    if(typeof railFollowScroll === 'function') railFollowScroll();
    if(Math.abs(v)<0.04||m.scrollTop===before){return;}
    panRaf=requestAnimationFrame(step);
  };
  panRaf=requestAnimationFrame(step);
});
/* while actively panning, text selection and drag are strictly prevented */
panEl.addEventListener('selectstart',function(e){if(pan.active)e.preventDefault();});
panEl.addEventListener('dragstart',function(e){if(pan.active)e.preventDefault();});

/* Capture-phase interception: immediately trigger jump when user taps or clicks sticky follower or jump button, even during active scroll or touch */
let _lastStickyJumpTime = 0;
function handleStickyFollowerActivation(target, e){
  if(!target || !target.closest) return false;
  const jumpBtn = target.closest('.jump-msg-btn');
  if(jumpBtn){
    if(Date.now() - _lastStickyJumpTime < 350) return true;
    _lastStickyJumpTime = Date.now();
    if(e && e.cancelable) e.preventDefault();
    if(e) e.stopPropagation();
    if(typeof panRaf !== 'undefined' && panRaf){ cancelAnimationFrame(panRaf); panRaf = null; }
    if(typeof pan !== 'undefined'){ pan.on = false; pan.active = false; pan.v = 0; }
    const row = jumpBtn.closest('.msg-row.user');
    if(row && !row.classList.contains('is-compacted')) jumpToStickyUserMsg(row, e);
    return true;
  }
  const stickyRow = target.closest('.msg-row.user.is-sticky-follower');
  if(stickyRow && !stickyRow.classList.contains('is-compacted') && !target.closest('a, button, input, textarea, [contenteditable]')){
    if(window.getSelection && window.getSelection().toString().length > 0) return false;
    if(Date.now() - _lastStickyJumpTime < 350) return true;
    _lastStickyJumpTime = Date.now();
    if(e && e.cancelable) e.preventDefault();
    if(e) e.stopPropagation();
    if(typeof panRaf !== 'undefined' && panRaf){ cancelAnimationFrame(panRaf); panRaf = null; }
    if(typeof pan !== 'undefined'){ pan.on = false; pan.active = false; pan.v = 0; }
    jumpToStickyUserMsg(stickyRow, e);
    return true;
  }
  return false;
}

['pointerdown', 'touchstart', 'click'].forEach(evtName => {
  document.addEventListener(evtName, function(e){
    handleStickyFollowerActivation(e.target, e);
  }, true);
});

/* ===== hover copy & back buttons under own user messages (delegated: messages are dynamic) ===== */
const COPY_ICON='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
const CHECK_ICON='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>';
document.getElementById('messages').addEventListener('click',function(e){
  const copyBtn=e.target.closest&&e.target.closest('.copy-msg-btn');
  if(copyBtn){
    const row=copyBtn.closest('.msg-row');
    const bubble=row&&row.querySelector('.bubble');
    if(!bubble)return;
    let txt=(row&&row.dataset&&typeof row.dataset.msg==='string')?row.dataset.msg:'';
    if(!txt){
      const ps=bubble.querySelectorAll('.msg-p');
      if(ps&&ps.length){
        txt=Array.from(ps).map(p=>p.textContent.replace(/\u200b/g,'')).join('\n');
      }else{
        const span=bubble.querySelector('.user-msg-body,span[lang-en],span[lang-fa]');
        txt=span?(span.innerText||span.textContent).trim():bubble.textContent.trim();
      }
    }
    const copy=txt&&navigator.clipboard&&navigator.clipboard.writeText
      ?navigator.clipboard.writeText(txt):Promise.reject(new Error('no clipboard'));
    copy.then(()=>flashCopied(copyBtn)).catch(()=>{
      /* fallback for when the Clipboard API is unavailable */
      try{
        const ta=document.createElement('textarea');ta.value=txt;ta.style.position='fixed';ta.style.opacity='0';
        document.body.appendChild(ta);ta.select();document.execCommand('copy');ta.remove();flashCopied(copyBtn);
      }catch(err){}
    });
    return;
  }
  const backBtn=e.target.closest&&e.target.closest('.back-msg-btn');
  if(backBtn){
    if(SESS_IS_ARCHIVED || document.body.classList.contains('is-archived')){
      showArchiveToast();
      return;
    }
    const row=backBtn.closest('.msg-row.user');
    if(!row || row.classList.contains('is-compacted'))return;
    const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const isBusy = Boolean(typeof SESS_RUNS==='object' && curSid && SESS_RUNS[curSid])
      || Boolean(typeof WAITING_FOR_EDIT!=='undefined' && WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === curSid)
      || row.classList.contains('working')
      || row.classList.contains('waiting-for-edit');
    if(isBusy)return;
    const bubble=row.querySelector('.bubble');
    if(!bubble)return;
    hideTip();

    let hasDiff=false;
    let currCheck=row;
    while(currCheck){
      if(currCheck.querySelector && (currCheck.querySelector('.diff-pill-btn') || currCheck.querySelector('[data-diff-id]'))){
        hasDiff=true;
        break;
      }
      if(currCheck.textContent && currCheck.textContent.includes('diff_id:')){
        hasDiff=true;
        break;
      }
      currCheck=currCheck.nextElementSibling;
    }

    const msgEn='Are you sure you want to revert back to this message? All subsequent turns and agent replies will be deleted from this session.';
    const msgFa='آیا از بازگشت به این پیام و حذف پیام‌های پس از آن مطمئن هستید؟ تمام پیام‌های بعدی و پاسخ‌های ایجنت از این سشن حذف خواهند شد.';
    showConfirmDialog(msgEn,msgFa,hasDiff).then(res=>{
      if(!res)return;
      const revertFiles=res.revertFiles!==false;

      const span=bubble.querySelector('.user-msg-body,span[lang-en],span[lang-fa]');
      const txt=row.dataset.msg||(span?(span.innerText||span.textContent).trim():bubble.textContent.trim());
      const ts=row.dataset.ts?Number(row.dataset.ts):0;

      interruptActive();

      const toRemove=[];
      let curr=row;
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

      setComposeText(txt);

      if(typeof SESS!=='undefined'&&SESS&&SESS.id){
        fetch('/api/sessions/truncate',{
          method:'POST',
          headers:{'Content-Type':'application/json'},
          body:JSON.stringify({id:SESS.id,ts:ts,text:txt,revert_files:revertFiles})
        }).finally(()=>{
          setTimeout(refreshCtx,300);
        });
      }else{
        setTimeout(refreshCtx,300);
      }
    });
  }
});
function flashCopied(btn){
  btn.classList.add('copied');btn.innerHTML=CHECK_ICON;
  setTimeout(()=>{btn.classList.remove('copied');btn.innerHTML=COPY_ICON;},900);
}

/* ==== AccessLevel: shield button, level popover, consent banner ==== */
let accessPending=null;
const PENDING_ACCESS_ASKS={};
function syncAccessBannerForCurrentSession(){
  const curSid=(typeof SESS!=='undefined'&&SESS&&SESS.id)?SESS.id:'';
  const entry=curSid?PENDING_ACCESS_ASKS[curSid]:null;
  if(entry && entry.expiresAt && entry.expiresAt>Date.now()){
    const remSec=Math.max(1,Math.ceil((entry.expiresAt-Date.now())/1000));
    showAccessAsk(Object.assign({},entry,{timeout_sec:remSec}));
  }else{
    if(curSid && entry) delete PENDING_ACCESS_ASKS[curSid];
    hideAccessBanner();
  }
}
function escAccess(s){return String(s==null?'':s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');}
function toggleAccessPop(e){
  if(e)e.stopPropagation();
  const pop=document.getElementById('accessPop');
  pop.classList.toggle('open');
  document.getElementById('shieldBtn').classList.toggle('active',pop.classList.contains('open'));
}
function setAccessLevel(lv,save=true){
  lv = lv || 'ask';
  document.querySelectorAll('.access-opt').forEach(b=>b.classList.toggle('active',b.dataset.level===lv));
  const pop=document.getElementById('accessPop');
  if(pop&&save)pop.classList.remove('open');
  const sb=document.getElementById('shieldBtn');
  if(sb&&save)sb.classList.remove('active');
  if(save)fetch('/api/access_level',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({level:lv})}).catch(()=>{});
}
document.addEventListener('click',e=>{
  const w=document.querySelector('.access-wrap');
  const pop=document.getElementById('accessPop');
  if(pop&&pop.classList.contains('open')&&w&&!w.contains(e.target)){pop.classList.remove('open');document.getElementById('shieldBtn').classList.remove('active');}
});
let accessCountdownTimer=null;
let accessCountdownSec=30;
function updateAccessDenyTimerUI(){
  const el=document.getElementById('accessDenyTimer');
  if(!el)return;
  el.textContent=(accessCountdownSec>0)?('('+accessCountdownSec+'s)'):'';
}
function hideAccessBanner(){
  if(accessCountdownTimer){clearInterval(accessCountdownTimer);accessCountdownTimer=null;}
  const el=document.getElementById('accessDenyTimer');
  if(el)el.textContent='';
  const b=document.getElementById('accessBanner');
  if(b)b.classList.remove('show');
  accessPending=null;
}
function showAccessAsk(ev){
  if(accessCountdownTimer){clearInterval(accessCountdownTimer);accessCountdownTimer=null;}
  accessPending=ev.ask_id;
  accessCountdownSec=(ev && ev.timeout_sec)?Number(ev.timeout_sec):30;
  updateAccessDenyTimerUI();
  const t=document.getElementById('accessBannerText');
  if(t){
    const kind=(ev.kind==='write')
      ?'<span lang-en>write access</span><span lang-fa>دسترسی نوشتن</span>'
      :'<span lang-en>read access</span><span lang-fa>دسترسی خواندن</span>';
    t.innerHTML='<span lang-en>Decia requests</span><span lang-fa>دشیا درخواست</span> '+kind+' <span lang-en>to</span><span lang-fa>به</span> <span class="access-dir">'+escAccess(ev.dir||'')+'</span>';
  }
  const b=document.getElementById('accessBanner');
  if(b)b.classList.add('show');
  accessCountdownTimer=setInterval(()=>{
    accessCountdownSec=Math.max(0,accessCountdownSec-1);
    updateAccessDenyTimerUI();
    if(accessCountdownSec<=0){
      hideAccessBanner();
    }
  },1000);
}
function answerAccess(d){
  const ask=accessPending;
  const curSid=(typeof SESS!=='undefined'&&SESS&&SESS.id)?SESS.id:'';
  if(curSid && PENDING_ACCESS_ASKS[curSid] && PENDING_ACCESS_ASKS[curSid].ask_id===ask){
    delete PENDING_ACCESS_ASKS[curSid];
  }
  hideAccessBanner();
  if(ask)fetch('/api/access/answer',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({ask_id:ask,answer:d})}).catch(()=>{});
}

let capabilityPending=null;
let capabilityCountdownTimer=null;
let capabilityCountdownSec=30;

function showCapabilityAsk(ev){
  capabilityPending=ev.ask_id;
  capabilityCountdownSec=ev.timeout_sec||30;
  const isFa=document.body.getAttribute('data-lang')==='fa';
  const name=(currentLang==='fa'&&ev.name_fa)?ev.name_fa:(ev.name_en?tUi(ev.name_en):tUi('feature'));
  const t=document.getElementById('capabilityBannerText');
  if(t){
    t.innerHTML=tUi('The model wants to use {name}, which is currently disabled. Enable it?',{name:'<strong>'+escapeHtml(name)+'</strong>'});
  }
  const cd=document.getElementById('capabilityCountdown');
  if(cd)cd.textContent=capabilityCountdownSec+'s';
  const b=document.getElementById('capabilityBanner');
  if(b)b.classList.add('show');

  if(capabilityCountdownTimer)clearInterval(capabilityCountdownTimer);
  capabilityCountdownTimer=setInterval(()=>{
    capabilityCountdownSec--;
    if(cd)cd.textContent=capabilityCountdownSec+'s';
    if(capabilityCountdownSec<=0){
      clearInterval(capabilityCountdownTimer);
      capabilityCountdownTimer=null;
      answerCapability('dismiss');
    }
  },1000);
}

function hideCapabilityBanner(){
  if(capabilityCountdownTimer){
    clearInterval(capabilityCountdownTimer);
    capabilityCountdownTimer=null;
  }
  const b=document.getElementById('capabilityBanner');
  if(b)b.classList.remove('show');
  capabilityPending=null;
}

function answerCapability(ans){
  const ask=capabilityPending;
  hideCapabilityBanner();
  if(ask){
    fetch('/api/capability/answer',{
      method:'POST',
      headers:{'Content-Type':'application/json'},
      body:JSON.stringify({ask_id:ask,answer:ans})
    }).catch(()=>{});
  }
}

/* ===== Live Port Connection Monitor (online / connecting...) ===== */
function isDesktopMode(){
  return !!(
    window.__TAURI__ ||
    window.__TAURI_INTERNALS__ ||
    window.__DECIA_DESKTOP__ ||
    (window.chrome && window.chrome.webview) ||
    new URLSearchParams(window.location.search).has('desktop')
  );
}

let CONN_STATE='connecting';
let CONN_FAIL_COUNT=0;
function updateConnStatus(isOnline){
  const el=document.getElementById('connStatus');
  if(!el)return;
  if(isDesktopMode()){
    el.style.display='none';
    return;
  }
  const next=isOnline?'online':'connecting';
  if(CONN_STATE===next&&el.querySelector('.conn-text').textContent)return;
  CONN_STATE=next;
  el.className='conn-status '+next;
  const txt=el.querySelector('.conn-text');
  if(txt)txt.textContent=isOnline?'online':'connecting...';
}
if(isDesktopMode()){
  const el=document.getElementById('connStatus');
  if(el)el.style.display='none';
}

function checkConnStatus(){
  const ctrl=new AbortController();
  const tid=setTimeout(()=>ctrl.abort(),5000);
  fetch('/api/platform',{method:'GET',signal:ctrl.signal,cache:'no-store'})
    .then(r=>{
      clearTimeout(tid);
      CONN_FAIL_COUNT=0;
      updateConnStatus(r.ok);
    })
    .catch(()=>{
      clearTimeout(tid);
      CONN_FAIL_COUNT++;
      if(CONN_FAIL_COUNT>=2){
        updateConnStatus(false);
      }
    });
}
checkConnStatus();
setInterval(checkConnStatus,4000);
window.addEventListener('online',checkConnStatus);
window.addEventListener('offline',()=>{CONN_FAIL_COUNT=2;updateConnStatus(false);});

/* Terminal live status polling */
checkActiveProcessesAndUpdateDot();
setInterval(checkActiveProcessesAndUpdateDot, 3500);

/* ===== Native System Clipboard Helper (Bypasses Browser Permission Prompts) ===== */
async function getSystemClipboardText(){
  try {
    const res = await fetch('/api/clipboard', { cache: 'no-store' });
    const data = await res.json();
    if(data && data.ok && typeof data.text === 'string'){
      return data.text;
    }
  }catch(e){}
  return '';
}

/* ===== Custom Decia Context Menu ===== */
function initDeciaContextMenu(){
  let menu = document.getElementById('deciaContextMenu');
  if(!menu){
    menu = document.createElement('div');
    menu.id = 'deciaContextMenu';
    menu.className = 'decia-ctx-menu';
    menu.style.display = 'none';
    menu.setAttribute('role', 'menu');
    document.body.appendChild(menu);
  }

  function hideMenu(){
    hideDeciaContextMenu();
  }

  document.addEventListener('pointerdown', e=>{
    if(e.button === 0 && !menu.contains(e.target)) hideMenu();
  }, true);
  document.addEventListener('dragstart', hideMenu, true);
  document.addEventListener('click', e=>{
    if(!menu.contains(e.target)) hideMenu();
  }, true);
  window.addEventListener('resize', hideMenu);
  window.addEventListener('scroll', e=>{
    if(e && e.target && (e.target === menu || (menu.contains && menu.contains(e.target)))) return;
    hideMenu();
  }, true);
  document.addEventListener('keydown', e=>{
    if(e.key === 'Escape') hideMenu();
  });

  window.addEventListener('contextmenu', function(e){
    e.preventDefault();

    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const t = (en, _fa) => tUi(en);

    const target = e.target;
    if(target.closest('#sendBtn') && (document.getElementById('stopCtxMenu') || (document.getElementById('sendBtn')?.classList.contains('working')))){
      hideDeciaContextMenu();
      return;
    }
    if(target.closest('#stopCtxMenu')){
      hideDeciaContextMenu();
      return;
    }
    if(target.closest('#sessionsModal, .sess-row, .sess-mini, .sess-drawer, .sess-folder, .sess-list, #sessMenu')){
      hideDeciaContextMenu();
      return;
    }
    if(target.closest('#liveSessionNameWrap')){
      hideDeciaContextMenu();
      return;
    }
    const modelNameEl = target.closest('#chatActiveModelName');
    if(modelNameEl && !modelNameEl.classList.contains('no-model')){
      const mdl = (modelNameEl.textContent || '').trim();
      if(mdl){
        showDeciaContextMenu([{
          label: tUi('Copy model name'),
          icon: '<svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
          action: () => {
            if(typeof copyText === 'function') copyText(mdl);
            else if(navigator.clipboard) navigator.clipboard.writeText(mdl).catch(()=>{});
            if(typeof showToast === 'function') showToast(tUi('Model name copied'));
          }
        }], e.clientX, e.clientY);
        return;
      }
    }
    const cmdChipEl = target.closest('.chat-cmd-chip');
    if(cmdChipEl){
      openCmdMenu(cmdChipEl.dataset.command || cmdChipEl.textContent.trim(), e);
      return;
    }
    const fileChipEl = target.closest('.chat-file-chip');
    if(fileChipEl){
      openFileMenuForChip(fileChipEl, e);
      return;
    }
    const folderChipEl = target.closest('.chat-folder-chip') || target.closest('.inline-folder-chip');
    if(folderChipEl){
      openFolderMenu(folderChipEl.dataset.fullPath || folderChipEl.dataset.path || folderChipEl.dataset.folderName, folderChipEl.dataset.folderName || folderChipEl.dataset.displayName, e);
      return;
    }
    const chatLinkEl = target.closest('.chat-link');
    if(chatLinkEl){
      openLinkMenu(chatLinkEl.dataset.url || chatLinkEl.href || chatLinkEl.textContent, e);
      return;
    }
    const linkEl = target.closest('a[href]');
    const composeEl = target.closest('#composeText') || target.closest('.compose-editor') || target.closest('.compose-col');
    const composeText = document.getElementById('composeText');
    const inputEl = target.closest('input[type="text"], input:not([type]), textarea');
    const preEl = target.closest('pre');

    const winSel = window.getSelection();
    const selText = winSel ? winSel.toString() : '';
    const hasWinSel = selText.trim().length > 0;

    let hasInputSel = false;
    let inputSelText = '';
    if(inputEl){
      const s = inputEl.selectionStart;
      const end = inputEl.selectionEnd;
      if(typeof s === 'number' && typeof end === 'number' && s !== end){
        hasInputSel = true;
        inputSelText = inputEl.value.substring(s, end);
      }
    }

    const items = [];

    // 1. Link right-click
    if(linkEl && linkEl.href){
      openLinkMenu(linkEl.dataset.url || linkEl.href, e);
      return;
    }

    // 2. Compose area right-click (editor contenteditable #composeText or inside .compose-col)
    else if(composeEl && composeText){
      if(hasWinSel){
        items.push({
          label: t('Copy', 'کپی'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
          action: () => {
            if(navigator.clipboard) navigator.clipboard.writeText(selText);
          }
        });
        const fullCompose = (composeText.innerText || '').trim();
        if(selText.trim().length < fullCompose.length){
          items.push({
            label: t('Copy All', 'کپی همه'),
            icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/></svg>',
            action: () => {
              if(navigator.clipboard) navigator.clipboard.writeText(composeText.innerText || '');
            }
          });
        }
        items.push({
          label: t('Cut', 'برش'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><line x1="20" y1="4" x2="8.12" y2="15.88"/><line x1="14.47" y1="14.48" x2="20" y2="20"/><line x1="8.12" y1="8.12" x2="12" y2="12"/></svg>',
          action: () => {
            if(navigator.clipboard) navigator.clipboard.writeText(selText);
            document.execCommand('delete');
            composeText.dispatchEvent(new Event('input', { bubbles: true }));
          }
        });
      }

      // Always show Paste in compose box (pure native backend clipboard; never triggers Edge permission prompt)
      items.push({
        label: t('Paste', 'جای‌گذاری'),
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/></svg>',
        action: async () => {
          composeText.focus();
          const text = await getSystemClipboardText();
          if(text){
            document.execCommand('insertText', false, text);
            composeText.dispatchEvent(new Event('input', { bubbles: true }));
          }
        }
      });

      if((composeText.innerText || '').trim().length > 0){
        items.push({
          label: t('Select All', 'انتخاب همه'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 11 12 14 22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg>',
          action: () => {
            composeText.focus();
            const sel = window.getSelection();
            const range = document.createRange();
            range.selectNodeContents(composeText);
            if(sel){
              sel.removeAllRanges();
              sel.addRange(range);
            }
          }
        });
      }
    }

    // 3. Form input / Textarea fields (modal, settings, search inputs)
    else if(inputEl){
      if(hasInputSel){
        items.push({
          label: t('Copy', 'کپی'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
          action: () => {
            if(navigator.clipboard) navigator.clipboard.writeText(inputSelText);
          }
        });
        if(inputSelText.length < inputEl.value.length){
          items.push({
            label: t('Copy All', 'کپی همه'),
            icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/></svg>',
            action: () => {
              if(navigator.clipboard) navigator.clipboard.writeText(inputEl.value);
            }
          });
        }
        if(!inputEl.readOnly && !inputEl.disabled){
          items.push({
            label: t('Cut', 'برش'),
            icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><line x1="20" y1="4" x2="8.12" y2="15.88"/><line x1="14.47" y1="14.48" x2="20" y2="20"/><line x1="8.12" y1="8.12" x2="12" y2="12"/></svg>',
            action: () => {
              if(navigator.clipboard) navigator.clipboard.writeText(inputSelText);
              const s = inputEl.selectionStart;
              const end = inputEl.selectionEnd;
              inputEl.setRangeText('', s, end, 'end');
              inputEl.dispatchEvent(new Event('input', { bubbles: true }));
            }
          });
        }
      }
      if(!inputEl.readOnly && !inputEl.disabled){
        items.push({
          label: t('Paste', 'جای‌گذاری'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/></svg>',
          action: async () => {
            inputEl.focus();
            const text = await getSystemClipboardText();
            if(text){
              const s = inputEl.selectionStart !== null ? inputEl.selectionStart : inputEl.value.length;
              const end = inputEl.selectionEnd !== null ? inputEl.selectionEnd : s;
              inputEl.setRangeText(text, s, end, 'end');
              inputEl.dispatchEvent(new Event('input', { bubbles: true }));
            }
          }
        });
      }
      if(inputEl.value.length > 0){
        items.push({
          label: t('Select All', 'انتخاب همه'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 11 12 14 22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg>',
          action: () => {
            inputEl.select();
          }
        });
        if(!inputEl.readOnly && !inputEl.disabled){
          items.push({
            label: t('Clear', 'پاک کردن'),
            icon: animDeleteIconSvg(14),
            action: () => {
              inputEl.focus();
              inputEl.select();
              if(!document.execCommand('delete')){
                inputEl.value = '';
              }
              inputEl.dispatchEvent(new Event('input', { bubbles: true }));
            }
          });
        }
      }
    }
    // 4. Chat / conversation text selection
    else if(!inputEl && hasWinSel){
      const bubble = target.closest('.bubble') || (winSel.anchorNode && winSel.anchorNode.parentElement ? winSel.anchorNode.parentElement.closest('.bubble') : null);

      items.push({
        label: t('Copy', 'کپی'),
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
        action: () => {
          if(navigator.clipboard) navigator.clipboard.writeText(selText);
        }
      });

      if(bubble){
        const bubbleBody = bubble.querySelector('.md-body') || bubble;
        const fullBubbleText = (bubbleBody.innerText || '').trim();
        if(selText.trim().length < fullBubbleText.length){
          items.push({
            label: t('Select All', 'انتخاب همه'),
            icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 11 12 14 22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg>',
            action: () => {
              const range = document.createRange();
              range.selectNodeContents(bubbleBody);
              winSel.removeAllRanges();
              winSel.addRange(range);
            }
          });
        }
      }

      const cleanShort = selText.trim();
      if(cleanShort.length >= 2 && cleanShort.length <= 70 && !cleanShort.includes('\n')){
        items.push({
          label: t('Search in Chat', 'جستجو در گفتگو'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>',
          action: () => {
            if(typeof toggleChatSearch === 'function') toggleChatSearch(true, true);
            const inp = document.getElementById('chatSearchInput');
            if(inp){
              inp.value = cleanShort;
              inp.focus();
              if(typeof runChatSearch === 'function') runChatSearch();
            }
          }
        });
      }
    }
    // 5. Code block helper
    else if(!hasWinSel && !inputEl && preEl){
      items.push({
        label: t('Copy Code', 'کپی کد'),
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>',
        action: () => {
          if(navigator.clipboard) navigator.clipboard.writeText(preEl.innerText || '');
        }
      });
    }

    // 6. General fallback options (e.g. clicked on chat background or app chrome)
    if(items.length === 0){
      if(composeText){
        items.push({
          label: t('Paste into Compose', 'جای‌گذاری در پیام'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/></svg>',
          action: async () => {
            composeText.focus();
            const text = await getSystemClipboardText();
            if(text){
              document.execCommand('insertText', false, text);
              composeText.dispatchEvent(new Event('input', { bubbles: true }));
            }
          }
        });
      }
      items.push({
        label: t('New Conversation', 'گفتگوی جدید'),
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>',
        action: () => {
          if(typeof newSession === 'function') newSession();
        }
      });
      items.push({
        label: t('Toggle Theme', 'تغییر تم (روشن / تاریک)'),
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="5"/><path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/></svg>',
        action: () => {
          const cur = document.documentElement.getAttribute('data-theme') || 'dark';
          if(typeof setTheme === 'function') setTheme(cur === 'dark' ? 'light' : 'dark');
        }
      });
    }

    // Render custom menu
    showDeciaContextMenu(items, e.clientX, e.clientY);
  }, true);
}

/* ===== Live Session Name In Chat Header ===== */
function updateLiveSessionName(name){
  const wrap = document.getElementById('liveSessionNameWrap');
  const span = document.getElementById('liveSessionName');
  if(!wrap || !span) return;
  const trimmed = (name || '').trim();
  const isUnnamed = !trimmed || trimmed.startsWith('sess-');
  if(isUnnamed){
    wrap.style.display = 'none';
    span.textContent = '';
    span.title = '';
    return;
  }
  wrap.style.display = 'inline-flex';
  span.textContent = trimmed;
  span.title = trimmed;
}

function openLiveSessionNameMenu(e){
  e.preventDefault();
  e.stopPropagation();
  const span = document.getElementById('liveSessionName');
  if(!span) return;
  const currentName = span.textContent.trim();
  if(!currentName) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  const items = [
    {
      label: tUi('Copy session name'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
      action: () => {
        if(navigator.clipboard){
          navigator.clipboard.writeText(currentName);
        }
        showToast(tUi('Session name copied'));
      }
    },
    {
      label: tUi('Copy session ID'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="9" x2="20" y2="9"/><line x1="4" y1="15" x2="20" y2="15"/><line x1="10" y1="3" x2="8" y2="21"/><line x1="16" y1="3" x2="14" y2="21"/></svg>',
      action: () => {
        const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? String(SESS.id) : '';
        if(!sid) return;
        if(navigator.clipboard){
          navigator.clipboard.writeText(sid);
        }
        showToast(tUi('Session ID copied'));
      }
    },
    {
      label: tUi('Edit session name'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>',
      action: () => {
        startLiveSessionNameEdit();
      }
    }
  ];
  showDeciaContextMenu(items, e.clientX, e.clientY);
}

function startLiveSessionNameEdit(){
  const wrap = document.getElementById('liveSessionNameWrap');
  const span = document.getElementById('liveSessionName');
  if(!wrap || !span) return;
  const curName = span.textContent.trim();
  const inp = document.createElement('input');
  inp.type = 'text';
  inp.className = 'live-session-name-input';
  inp.value = curName;
  inp.maxLength = 25;
  const updateInpWidth = () => {
    inp.style.width = Math.max(inp.value.length || 1, 3) + 'ch';
  };
  updateInpWidth();
  inp.oninput = updateInpWidth;
  span.style.display = 'none';
  span.parentNode.insertBefore(inp, span);
  inp.focus();
  inp.select();

  let finished = false;
  const done = (save) => {
    if(finished) return;
    finished = true;
    const newName = inp.value.trim();
    inp.remove();
    span.style.display = '';
    if(save && newName && newName !== curName && SESS.id){
      SESS.name = newName;
      updateLiveSessionName(newName);
      try {
        fetch('/api/sessions/update', {
          method: 'POST',
          headers: {'Content-Type': 'application/json'},
          body: JSON.stringify({ id: SESS.id, name: newName })
        }).then(() => {
          if(typeof loadSessionsList === 'function') loadSessionsList();
        }).catch(()=>{});
      } catch(e){}
    } else {
      updateLiveSessionName(curName);
    }
  };

  inp.onkeydown = (e) => {
    if(e.key === 'Enter') done(true);
    if(e.key === 'Escape') done(false);
    e.stopPropagation();
  };
  inp.onblur = () => done(false);
}

/* Pre-fetch platform info & initialize notifications */
adjustEffortSelectWidth();
fetchPlatformInfo();
initDesktopNotifications();
initChatSearchListeners();
initDeciaContextMenu();

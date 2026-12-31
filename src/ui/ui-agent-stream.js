/* ========================================================
   ui-agent-stream.js — Stream helpers, jump-to-latest, context meter, agent flow, markdown/codebox rendering
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ---- Live agent stream: tool trace, retries and dots — step by step ---- */
let USER_CHAT_SCROLLED_UP = false;
let _lastChatScrollTop = 0;
let _isChatProgrammaticScroll = false;

function scrollChat(force = false){
  if(window._suppressScrollChat) return;
  const c = document.getElementById('messages');
  if(!c) return;
  if(force){
    USER_CHAT_SCROLLED_UP = false;
    _isChatProgrammaticScroll = true;
    c.scrollTop = c.scrollHeight;
    _lastChatScrollTop = c.scrollTop;
    setTimeout(() => { _isChatProgrammaticScroll = false; }, 40);
    chatScrollUpdate();
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    if(typeof railFollowScroll === 'function') railFollowScroll();
    return;
  }
  if(USER_CHAT_SCROLLED_UP){
    // User explicitly scrolled up to read earlier messages or steps: DO NOT pull down!
    return;
  }
  _isChatProgrammaticScroll = true;
  c.scrollTop = c.scrollHeight;
  _lastChatScrollTop = c.scrollTop;
  setTimeout(() => { _isChatProgrammaticScroll = false; }, 40);
  if(typeof updateStickyFollower === 'function') updateStickyFollower();
  if(typeof railFollowScroll === 'function') railFollowScroll();
}

/* ---- styled floating tips (the same pill look as the left-rail hints):
   any element with data-tip-en/data-tip-fa gets a glassy tooltip above it,
   resolved per CURRENT language, following mouseenter/focus; delegation
   covers dynamically created buttons (copy icons, working/stop state) ---- */
let tipEl=null;
function tipFor(el){
  const fa=document.body.getAttribute('data-lang')==='fa';
  return fa?(el.dataset.tipFa||el.dataset.tipEn||''):(el.dataset.tipEn||el.dataset.tipFa||'');
}
function showTip(el){
  // In collapsed or archived mode, fixed action buttons already display their label statically underneath
  const isCollapsedOrArch = document.body.classList.contains('compose-collapsed') ||
                            document.body.classList.contains('is-archived') ||
                            document.body.getAttribute('data-archived') === '1' ||
                            Boolean(window.SESS_IS_ARCHIVED);
  if(isCollapsedOrArch && el.closest('.bottom-fixed-nav, .settings-btn-fixed, .sessions-btn-fixed, .terminal-btn-fixed, .automation-btn-fixed')){
    hideTip();
    return;
  }
  const txt=tipFor(el);
  if(!txt){hideTip();return;}
  if(!tipEl){tipEl=document.createElement('div');tipEl.id='deciaTip';tipEl.className='rail-tip';document.body.appendChild(tipEl);}
  tipEl.textContent=txt;
  tipEl.style.left='0px';tipEl.style.top='0px';
  tipEl.classList.add('show');
  const r=el.getBoundingClientRect(),tr=tipEl.getBoundingClientRect();
  let x=r.left+r.width/2-tr.width/2;
  x=Math.max(8,Math.min(window.innerWidth-tr.width-8,x));
  let y=r.top-tr.height-10;
  if(y<8)y=r.bottom+10;
  tipEl.style.left=x+'px';tipEl.style.top=y+'px';
}
function hideTip(){if(tipEl)tipEl.classList.remove('show');}
document.addEventListener('mouseover',e=>{const t=e.target.closest('[data-tip-en]');if(t)showTip(t);else hideTip();});
document.addEventListener('mouseout',e=>{if(e.target.closest&&e.target.closest('[data-tip-en]'))hideTip();});
document.addEventListener('mousedown',hideTip);

/* ---- jump-to-latest button: appears while the user has scrolled up (and
   the chat holds at least ~3 messages). Sticks to the BOTTOM-CENTER of the
   chat column; clicking glides back to the newest ---- */
function chatScrollers(){return ['messages','chatCol'].map(id=>document.getElementById(id)).filter(Boolean);}

let _jumpRaf = null;
let _isJumping = false;

function stopJumpAnimation(){
  if(_isJumping){
    _isJumping = false;
    if(_jumpRaf) cancelAnimationFrame(_jumpRaf);
    _isChatProgrammaticScroll = false;
    const c = document.getElementById('messages');
    if(c) _lastChatScrollTop = c.scrollTop;
    chatScrollUpdate();
  }
}

function onChatScroll(e){
  const c = document.getElementById('messages');
  if(!c) return;
  if(_isChatProgrammaticScroll){
    _lastChatScrollTop = c.scrollTop;
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    return;
  }
  if(_isJumping){
    stopJumpAnimation();
  }
  const dist = c.scrollHeight - c.scrollTop - c.clientHeight;
  if(dist <= 40){
    // User reached the bottom -> re-engage auto-scroll
    USER_CHAT_SCROLLED_UP = false;
  } else if(c.scrollTop < _lastChatScrollTop - 6 && dist > 60){
    // User scrolled UP away from bottom -> do not pull them down
    USER_CHAT_SCROLLED_UP = true;
  }
  _lastChatScrollTop = c.scrollTop;
  chatScrollUpdate();
  if(typeof updateStickyFollower === 'function') updateStickyFollower();
}

function chatScrollUpdate(){
  const btn=document.getElementById('chatDownBtn');if(!btn)return;
  const n=document.querySelectorAll('#messages .bubble').length;
  let far=false;
  if(n>=3){
    for(const c of chatScrollers()){
      const dist=c.scrollHeight-c.scrollTop-c.clientHeight;
      if(dist>550){far=true;break;}
    }
  }
  btn.classList.toggle('show',far);
}

function jumpToLatest(){
  hideTip();
  // Cancel any ongoing pan/touch drag or flick
  if(typeof panRaf !== 'undefined' && panRaf) cancelAnimationFrame(panRaf);
  if(typeof pan !== 'undefined'){ pan.on = false; pan.active = false; }
  const panEl = document.getElementById('chatCol');
  if(panEl) panEl.classList.remove('panning');

  stopJumpAnimation();

  USER_CHAT_SCROLLED_UP = false;
  _isChatProgrammaticScroll = true;
  _isJumping = true;

  const btn = document.getElementById('chatDownBtn');
  if(btn) btn.classList.remove('show');

  const c = document.getElementById('messages') || document.getElementById('chatCol');
  if(!c){
    _isJumping = false;
    _isChatProgrammaticScroll = false;
    return;
  }

  const startTop = c.scrollTop;
  const targetTop = c.scrollHeight - c.clientHeight;
  const distance = targetTop - startTop;

  if(Math.abs(distance) <= 2){
    c.scrollTop = targetTop;
    _isJumping = false;
    _isChatProgrammaticScroll = false;
    USER_CHAT_SCROLLED_UP = false;
    chatScrollUpdate();
    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    if(typeof railFollowScroll === 'function') railFollowScroll();
    return;
  }

  const startTime = performance.now();
  const duration = Math.min(460, Math.max(220, Math.abs(distance) * 0.22));

  function jumpStep(now){
    if(!_isJumping) return;
    const elapsed = now - startTime;
    const progress = Math.min(1, elapsed / duration);
    // Smooth easeOutCubic
    const ease = 1 - Math.pow(1 - progress, 3);
    c.scrollTop = startTop + distance * ease;
    _lastChatScrollTop = c.scrollTop;

    if(typeof updateStickyFollower === 'function') updateStickyFollower();
    if(typeof railFollowScroll === 'function') railFollowScroll();

    if(progress < 1){
      _jumpRaf = requestAnimationFrame(jumpStep);
    } else {
      c.scrollTop = c.scrollHeight - c.clientHeight;
      _isJumping = false;
      _isChatProgrammaticScroll = false;
      USER_CHAT_SCROLLED_UP = false;
      chatScrollUpdate();
      if(typeof updateStickyFollower === 'function') updateStickyFollower();
      if(typeof railFollowScroll === 'function') railFollowScroll();
    }
  }
  _jumpRaf = requestAnimationFrame(jumpStep);
}

['messages','chatCol'].forEach(id=>{
  const c=document.getElementById(id);
  if(c){
    c.addEventListener('scroll', onChatScroll, {passive:true});
    c.addEventListener('wheel', e => {
      if(_isJumping) stopJumpAnimation();
      if(e.deltaY < -1){
        USER_CHAT_SCROLLED_UP = true;
      } else if(e.deltaY > 1){
        const m = document.getElementById('messages');
        if(m && (m.scrollHeight - m.scrollTop - m.clientHeight <= 60)){
          USER_CHAT_SCROLLED_UP = false;
        }
      }
    }, {passive:true});
    c.addEventListener('touchstart', e => {
      if(_isJumping && !e.target.closest('#chatDownBtn') && !e.target.closest('.jump-msg-btn') && !e.target.closest('.is-sticky-follower')) stopJumpAnimation();
    }, {passive:true});
    c.addEventListener('touchmove', e => {
      if(_isJumping && !e.target.closest('#chatDownBtn') && !e.target.closest('.jump-msg-btn') && !e.target.closest('.is-sticky-follower')) stopJumpAnimation();
    }, {passive:true});
  }
});

/* ---- session context meter: asks the backend for the ACTIVE model's real
   context window (fetched LIVE from the provider API — no local cache) and
   how much of it this session's transcript would occupy. Refreshes on: boot,
   session switch, every finished run. The LATEST request always wins. ---- */
let CCTX=null;
function fmtTok(n){try{return Number(n).toLocaleString('en-US');}catch(e){return String(n);}}
let CCTX_SEQ=0; /* inflight-request token: the LATEST request always wins */
let CCTX_SID=null; /* sid last rendered — a switch (incl. "+ New") drops the previous view */

function adjustEffortSelectWidth(sel) {
  if (!sel) sel = document.getElementById('chatEffortSelect');
  if (!sel) return;
  const val = (sel.value || 'medium').toLowerCase();
  sel.setAttribute('data-val', val);
  if (val === 'low') {
    sel.style.width = '54px';
  } else if (val === 'high') {
    sel.style.width = '60px';
  } else {
    sel.style.width = '78px';
  }
}

function updateChatModelBar(d) {
  if (!d) d = (typeof CCTX === 'object' && CCTX) ? CCTX : {};
  const fa = document.body.getAttribute('data-lang') === 'fa';
  const nameEl = document.getElementById('chatActiveModelName');
  const selEl = document.getElementById('chatEffortSelect');
  if (nameEl) {
    const sessResolved = (typeof _resolveSessionLlmInfo === 'function' && typeof SESS !== 'undefined' && SESS && SESS.llm_model)
      ? _resolveSessionLlmInfo()
      : null;
    const rawName = (sessResolved && sessResolved.model)
      ? sessResolved.model
      : (d.active_model_name || d.model || '').trim();
    if ((d.has_model || (sessResolved && sessResolved.model)) && rawName.length > 0) {
      nameEl.textContent = rawName;
      nameEl.title = (sessResolved && sessResolved.isPrimary) ? rawName + ' (Primary)' : rawName;
      nameEl.classList.remove('no-model');
    } else {
      const fallback = fa ? '\u0645\u062f\u0644\u06cc \u062a\u0646\u0638\u06cc\u0645 \u0646\u0634\u062f\u0647' : 'No model configured';
      nameEl.textContent = fallback;
      nameEl.title = fallback;
      nameEl.classList.add('no-model');
    }
  }
  if (selEl) {
    const wrapEl = document.getElementById('chatEffortWrap');
    const effort = (d && d.thinking_effort) ? d.thinking_effort : (selEl.value || 'medium');
    selEl.value = effort;
    adjustEffortSelectWidth(selEl);
    const unsupported = !!(d && d.has_model && d.supports_reasoning_effort === false);
    selEl.disabled = unsupported;
    if (wrapEl) {
      wrapEl.classList.toggle('disabled', unsupported);
      wrapEl.title = unsupported
        ? (fa ? 'این مدل از تغییر حالت Reasoning پشتیبانی نمی‌کند' : 'Reasoning effort is not supported by this model')
        : (fa ? 'میزان استدلال مدل (Reasoning Effort)' : 'Thinking effort mode');
    }
  }
}

function changeThinkingEffort(val) {
  const selEl = document.getElementById('chatEffortSelect');
  if (selEl) adjustEffortSelectWidth(selEl);
  fetch('/api/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ thinking_effort: val })
  })
  .then(r => r.json())
  .then(s => {
    if (s && s.thinking_effort) {
      if (typeof CCTX === 'object' && CCTX) {
        CCTX.thinking_effort = s.thinking_effort;
      }
      if (selEl) {
        selEl.value = s.thinking_effort;
        adjustEffortSelectWidth(selEl);
      }
    }
  })
  .catch(e => console.error('Error changing thinking effort:', e));
}

function refreshCtx(){
  const sid=(typeof SESS!=='undefined'&&SESS?SESS.id:null)||'';
  const my=++CCTX_SEQ;
  const ring=document.getElementById('ctxRing');
  const pct=document.getElementById('ctxPct');
  const pop=document.getElementById('ctxPop');
  if(sid!==CCTX_SID){
    /* session changed (switch / new / empty): zero the view NOW — never
       let the previous session's numbers linger while the fetch flies */
    CCTX_SID=sid;
    const isLightNow = document.documentElement.getAttribute('data-theme') === 'light';
    if(ring)ring.style.background = isLightNow ? 'conic-gradient(rgba(0,0,0,.12) 0deg)' : 'conic-gradient(rgba(255,255,255,.10) 0deg)';
    if(pct)pct.textContent='—';
    if(pop){
      const faLoad = document.body.getAttribute('data-lang')==='fa';
      const emptyOrLoad = !sid
        ? (faLoad ? 'کانتکست خالی است' : 'Context is empty')
        : (faLoad ? 'در حال محاسبه...' : 'Calculating...');
      pop.innerHTML='<div class="ctx-head">'+(faLoad?'کانتکست سشن':'Session context')+'</div><div class="ctx-row"><span style="color:var(--text-dim);">'+emptyOrLoad+'</span><span>'+(sid?'…':'0')+'</span></div>';
    }
  }
  const ctxUrl = '/api/context?' + (sid ? ('session=' + encodeURIComponent(sid) + '&') : '') + '_t=' + Date.now();
  fetch(ctxUrl, { cache: 'no-store' })
    .then(r=>r.json())
    .then(d=>{
      if(my!==CCTX_SEQ)return; /* a newer refresh already took over */
      CCTX=d;updateChatModelBar(d);
      if(!ring||!pct)return;
      const known=!!d.known;
      const isLight = document.documentElement.getAttribute('data-theme') === 'light';
      let pctVal = 0;
      if (known && d.limit > 0 && d.used > 0) {
        pctVal = Math.min(100, Math.max(1, Math.ceil((d.used * 100) / d.limit)));
      } else if (known && typeof d.pct === 'number') {
        pctVal = d.pct > 0 ? Math.max(1, d.pct) : 0;
      }
      const angle = known ? Math.max(0, Math.min(100, pctVal)) * 3.6 : 0;
      if (isLight) {
        ring.style.background = known
          ? ('conic-gradient(color-mix(in srgb, var(--accent) 80%, #000 20%) ' + angle + 'deg, rgba(0,0,0,.12) 0deg)')
          : 'conic-gradient(rgba(0,0,0,.25) 90deg, rgba(0,0,0,.12) 90deg)';
      } else {
        ring.style.background = known
          ? ('conic-gradient(var(--accent) ' + angle + 'deg, rgba(255,255,255,.10) 0deg)')
          : 'conic-gradient(rgba(255,255,255,.22) 90deg, rgba(255,255,255,.10) 90deg)';
      }
      pct.textContent=sid?(known?(pctVal>=100?'FULL':(pctVal+'%')):'?'):'—';
      if(pctVal >= 85 && !window._compactInProgress && sid && (typeof SESS_IS_ARCHIVED === 'undefined' || !SESS_IS_ARCHIVED) && (d.turns || 0) >= 4){
        if(!window._lastAutoCompactSid || window._lastAutoCompactSid !== sid){
          window._lastAutoCompactSid = sid;
          runCompactAction('');
        }
      }
      /* bilingual popover rows */
      const fa=document.body.getAttribute('data-lang')==='fa';
      const num='\u200e'+fmtTok(d.used)+' / '+fmtTok(d.limit)+(d.exact?(fa?' (دقیق)':' (exact)'):(fa?' (تخمینی)':' (est.)'));
      const cachePct=(d.used>0&&d.cached_tokens>0)?Math.min(100,Math.round((d.cached_tokens*100)/d.used)):0;
      const isEmptyCtx = (!d.used || d.used === 0) && (!d.turns || d.turns === 0);
      const rows=isEmptyCtx?[
        [fa?'وضعیت:':'Status:', fa?'کانتکست خالی است':'Context is empty'],
        ...(d.model?[[fa?'مدل:':'Model:', d.model]]:[]),
        ...(d.provider?[[fa?'پرووایدر:':'Provider:', formatEngineLabel(d.provider)]]:[])
      ]:(known?[
        [fa?'مدل:':'Model:', d.model],
        [fa?'پرووایدر:':'Provider:', formatEngineLabel(d.provider)],
        [fa?'مصرف:':'Used:', num],
        ...(d.next_turn_est>0?[[fa?'مصرف نوبت بعدی:':'Next turn use:', '\u200e~'+fmtTok(d.next_turn_est)]]:[]),
        ...(d.cached_tokens>0?[[fa?'کش (Cache Hit):':'Cached:', '\u200e'+fmtTok(d.cached_tokens)+' ('+cachePct+'%)']]:[]),
        ...(d.tools_tokens>0?[[fa?'اسکیمای ابزارها:':'Tool schemas:', '\u200e'+fmtTok(d.tools_tokens)]]:[]),
        [fa?'پیام‌های سشن:':'Session turns:', fmtTok(d.turns||0)]
      ]:[
        [fa?'مدل:':'Model:', d.model||'-'],
        [fa?'پرووایدر:':'Provider:', d.provider?formatEngineLabel(d.provider):'-'],
        [fa?'مصرف:':'Used:', '\u200e'+fmtTok(d.used)],
        ...(d.next_turn_est>0?[[fa?'مصرف نوبت بعدی:':'Next turn use:', '\u200e~'+fmtTok(d.next_turn_est)]]:[]),
        [fa?'پیام‌های سشن:':'Session turns:', fmtTok(d.turns||0)]
      ]);
      const head='<div class="ctx-head">'+(fa?'کانتکست سشن':'Session context')+'</div>';
      if(pop)pop.innerHTML=head+rows.map(r=>'<div class="ctx-row"><span>'+r[0]+'</span><span style="direction:ltr;text-align:right;">'+r[1]+'</span></div>').join('');
    })
    .catch(()=>{});
}
/* refresh right after each finished run (usage grows), plus first paint */
setTimeout(refreshCtx,600);
/* open/close the popover on real hover or keyboard focus (a class beats
   :hover/:focus-within quirks in some embedded webviews) */
(function(){
  const w=document.getElementById('ctxWrap');
  if(!w)return;
  const pop=document.getElementById('ctxPop');
  w.addEventListener('mouseenter',()=>{if(pop)pop.classList.add('open');});
  w.addEventListener('mouseleave',()=>{if(pop)pop.classList.remove('open');});
  const m=document.getElementById('ctxMeter');
  if(m){
    m.addEventListener('focus',()=>{if(pop)pop.classList.add('open');});
    m.addEventListener('blur',()=>{if(pop)pop.classList.remove('open');});
  }
})();
let _dotsTimerInterval = null;
function formatDotsElapsed(ms){
  if(!ms || ms < 0) ms = 0;
  const totalSec = ms / 1000;
  if(totalSec < 60){
    return totalSec.toFixed(1) + 's';
  }
  const mins = Math.floor(totalSec / 60);
  const remSec = (totalSec % 60).toFixed(1);
  return mins + 'm ' + (remSec < 10 ? '0' : '') + remSec + 's';
}

function tickDotsTimers(){
  const timers = document.querySelectorAll('.dots-timer');
  if(!timers.length){
    if(_dotsTimerInterval){
      clearInterval(_dotsTimerInterval);
      _dotsTimerInterval = null;
    }
    return;
  }
  const now = Date.now();
  timers.forEach(t => {
    if(t.style.display === 'none') return;
    const bubble = t.closest('.bubble.agent') || t.parentElement?.closest('.bubble');
    if(!bubble) return;
    if(WAITING_FOR_EDIT && WAITING_FOR_EDIT.agentBubble === bubble) return;
    if(bubble._connPaused || bubble._rateLimited){
      if(!bubble.dataset.pausedAt){
        bubble.dataset.pausedAt = String(now);
      }
      return;
    }
    if(bubble.dataset.pausedAt){
      const pausedDur = Math.max(0, now - Number(bubble.dataset.pausedAt));
      bubble.dataset.t0 = String((Number(bubble.dataset.t0) || now) + pausedDur);
      delete bubble.dataset.pausedAt;
    }
    const t0 = Number(bubble.dataset.t0) || now;
    const elapsed = Math.max(0, now - t0);
    t.textContent = formatDotsElapsed(elapsed);
  });
}

function startDotsTimer(){
  tickDotsTimers();
  if(!_dotsTimerInterval){
    _dotsTimerInterval = setInterval(tickDotsTimers, 100);
  }
}

const DOTS_HOURGLASS_SVG = '<svg class="anim-hourglass-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><g class="hourglass-anim-group"><path d="M5 22h14"/><path d="M5 2h14"/><path d="M17 22v-4.172a2 2 0 0 0-.586-1.414L12 12l-4.414 4.414A2 2 0 0 0 7 17.828V22"/><path d="M7 2v4.172a2 2 0 0 0 .586 1.414L12 12l4.414-4.414A2 2 0 0 0 17 6.172V2"/></g></svg>';

function getActionHumanTitle(toolOrAction){
  const t = (toolOrAction || '').toLowerCase().trim();
  if(!t) return tUi('Working…');
  if(t === 'read' || t.includes('read_file')) return tUi('Reading file…');
  if(t === 'edit' || t.includes('edit_file') || t.includes('patch')) return tUi('Writing file…');
  if(t.includes('write_file') || t.includes('create_file')) return tUi('Writing file…');
  if(t === 'file' || t.includes('delete_file')) return tUi('Deleting file…');
  if(t === 'find' || t.includes('list_files') || t.includes('search_files') || t.includes('code_search')) return tUi('Searching files…');
  if(t === 'shell' || t.includes('run_terminal_command') || t.includes('exec_command') || t.includes('run_command') || t.includes('terminal') || t.includes('cmd')) return tUi('Running terminal command…');
  if(t.includes('web_search')) return tUi('Searching web…');
  if(t.includes('browser_') || t.includes('web_fetch')) return tUi('Browsing web…');
  if(t.includes('expert')) return tUi('Writing code…');
  return tUi('Running {tool}…', { tool: t });
}

function initAgentFlow(a){
  if(!a) return null;
  let flow = a.querySelector('.agent-flow');
  if(!flow){
    flow = document.createElement('div');
    flow.className = 'agent-flow';
    const txt = a.querySelector('.txt');
    if(txt) a.insertBefore(flow, txt);
    else a.appendChild(flow);
  }
  let wrap = flow.querySelector('.flow-wrap');
  if(!wrap){
    wrap = document.createElement('div');
    wrap.className = 'flow-wrap open';
    const arrowHtml = '<span class="flow-wrap-arrow">▶</span>';
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const headLabel = tUi('Working for ');
    wrap.innerHTML = '<div class="flow-wrap-head">' + arrowHtml + '<span class="fw-done"><span class="fw-status-text">' + escapeHtml(headLabel) + '</span><span class="dots-timer">0s</span></span></div><div class="flow-wrap-body"></div>';
    flow.appendChild(wrap);
  }
  return wrap;
}

function agentDots(a,add){
  let d=a.querySelector('.dots');
  if(add){
    if(!a.dataset.t0){
      a.dataset.t0 = String(Date.now());
    }
    initAgentFlow(a);
    if(!d){
      d=document.createElement('div');
      d.className='dots';
      d.innerHTML='<span class="dots-hourglass">' + DOTS_HOURGLASS_SVG + '</span><span class="dots-status"></span><button type="button" class="skip-btn" style="display:none;">skip</button>';
      a.appendChild(d);
    } else {
      if(!d.querySelector('.dots-hourglass')){
        const hg = document.createElement('span');
        hg.className = 'dots-hourglass';
        hg.innerHTML = DOTS_HOURGLASS_SVG;
        d.insertBefore(hg, d.firstChild);
      }
      const oldTm = d.querySelector('.dots-timer');
      if(oldTm) oldTm.remove();
      if(!d.querySelector('.dots-status')){
        const st = document.createElement('span');
        st.className = 'dots-status';
        d.appendChild(st);
      }
      if(!d.querySelector('.skip-btn')){
        const sb = document.createElement('button');
        sb.type = 'button';
        sb.className = 'skip-btn';
        sb.style.display = 'none';
        sb.textContent = 'skip';
        d.appendChild(sb);
      }
    }
    startDotsTimer();
    return;
  }
  if(d){
    d.remove();
    const remaining = document.querySelectorAll('.dots-timer');
    if(!remaining.length && _dotsTimerInterval){
      clearInterval(_dotsTimerInterval);
      _dotsTimerInterval = null;
    }
  }
}
const STATUS_SVG_BRAIN = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block;vertical-align:-2px;margin-inline-end:5px;"><path d="M9.5 2A2.5 2.5 0 0 1 12 4.5v15a2.5 2.5 0 0 1-4.96.44 2.5 2.5 0 0 1-2.96-3.08 3 3 0 0 1-.34-5.58 2.5 2.5 0 0 1 1.32-4.24 2.5 2.5 0 0 1 4.44-5.04z"/><path d="M14.5 2A2.5 2.5 0 0 0 12 4.5v15a2.5 2.5 0 0 0 4.96.44 2.5 2.5 0 0 0 2.96-3.08 3 3 0 0 0 .34-5.58 2.5 2.5 0 0 0-1.32-4.24 2.5 2.5 0 0 0-4.44-5.04z"/></svg>';
const STATUS_SVG_WRITE = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block;vertical-align:-2px;margin-inline-end:5px;"><path d="M17 3a2.828 2.828 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5L17 3z"/></svg>';
const STATUS_SVG_CHECK = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block;vertical-align:-2px;margin-inline-end:5px;"><polyline points="20 6 9 17 4 12"/></svg>';

function setDotsStatus(a,text){
agentDots(a,true);
const st=a.querySelector('.dots-status');
if(st){
  if(typeof text==='string' && text.includes('<svg')){
    st.innerHTML=text;
  }else{
    st.textContent=text||'';
  }
}
}
function animateReplyLines(container){
  const items = Array.from(container.children);
  if(!items.length){ scrollChat(); return; }

  const scrollContainer = document.getElementById('messages') || document.getElementById('chatCol');

  // 1. Hide all items FIRST with display:none so they do NOT take up vertical space prematurely!
  for(let i=0; i<items.length; i++){
    const el = items[i];
    el.style.display = 'none';
    el.style.opacity = '0';
    el.style.transform = 'translateY(4px)';
    el.style.transition = 'opacity 0.14s ease-out, transform 0.14s ease-out';
  }

  function getDistFromBottom(){
    if(!scrollContainer) return 0;
    return scrollContainer.scrollHeight - scrollContainer.scrollTop - scrollContainer.clientHeight;
  }

  // 2. NOW check whether user is at bottom or watching the new reply
  let shouldAutoScroll = true;
  if(scrollContainer){
    const distFromBottom = getDistFromBottom();
    const bubble = container.closest('.bubble') || container;
    const bubbleRect = bubble.getBoundingClientRect();
    const scRect = scrollContainer.getBoundingClientRect();
    // Is the top of the new response bubble visible in the viewport or right near the bottom edge?
    const isBubbleInView = (bubbleRect.top <= scRect.bottom + 60);

    // If the user has scrolled significantly up (> 120px) AND the bubble is not in view
    if(distFromBottom > 120 && !isBubbleInView){
      shouldAutoScroll = false;
    } else {
      // User is at bottom waiting for reply -> auto-scroll
      shouldAutoScroll = true;
      scrollContainer.scrollTop = scrollContainer.scrollHeight;
    }
  }

  let idx = 0;
  const lineDelay = Math.max(12, Math.min(28, Math.round(420 / Math.max(1, items.length))));
  let timer = null;
  let isProgrammaticScroll = false;

  function cleanupItem(el){
    if(!el) return;
    el.style.opacity = '';
    el.style.transform = '';
    el.style.transition = '';
  }

  function cleanupListeners(){
    if(scrollContainer){
      scrollContainer.removeEventListener('wheel', onWheel);
      scrollContainer.removeEventListener('scroll', onScroll);
    }
    container.removeEventListener('click', skipAnimation);
  }

  function onWheel(e){
    if(!scrollContainer) return;
    if(e.deltaY < -2){
      // User wheeled UP during reveal -> pause auto-scrolling so user can read
      shouldAutoScroll = false;
    } else if(e.deltaY > 2){
      // User wheeled DOWN -> if they get near bottom, resume auto-scrolling
      const dist = getDistFromBottom();
      if(dist <= 100){
        shouldAutoScroll = true;
      }
    }
  }

  let lastScrollTop = scrollContainer ? scrollContainer.scrollTop : 0;
  function onScroll(){
    if(!scrollContainer) return;
    if(isProgrammaticScroll){
      lastScrollTop = scrollContainer.scrollTop;
      return;
    }
    const curScrollTop = scrollContainer.scrollTop;
    const dist = getDistFromBottom();

    // If user scrolled up significantly away from the bottom
    if(curScrollTop < lastScrollTop - 6 && dist > 50){
      shouldAutoScroll = false;
    } else if(dist <= 40){
      // User scrolled or returned back down to bottom -> re-enable auto-scroll!
      shouldAutoScroll = true;
    }
    lastScrollTop = curScrollTop;
  }

  if(scrollContainer){
    scrollContainer.addEventListener('wheel', onWheel, { passive: true });
    scrollContainer.addEventListener('scroll', onScroll, { passive: true });
  }

  function skipAnimation(){
    if(timer) clearTimeout(timer);
    cleanupListeners();
    for(let i=0; i<items.length; i++){
      items[i].style.display = '';
      cleanupItem(items[i]);
    }
    if(shouldAutoScroll && scrollContainer){
      isProgrammaticScroll = true;
      scrollContainer.scrollTop = scrollContainer.scrollHeight;
      setTimeout(() => { isProgrammaticScroll = false; }, 30);
    }
  }

  function revealNext(){
    if(!container.isConnected){
      if(timer) clearTimeout(timer);
      cleanupListeners();
      return;
    }
    if(idx < items.length){
      const el = items[idx];
      el.style.display = '';
      void el.offsetWidth; // Force reflow so opacity/transform transition animates
      el.style.opacity = '1';
      el.style.transform = 'translateY(0)';
      setTimeout(() => cleanupItem(el), 180);
      idx++;
      if(shouldAutoScroll && scrollContainer){
        isProgrammaticScroll = true;
        scrollContainer.scrollTop = scrollContainer.scrollHeight;
        lastScrollTop = scrollContainer.scrollTop;
        setTimeout(() => { isProgrammaticScroll = false; }, 20);
      }
      timer = setTimeout(revealNext, lineDelay);
    } else {
      cleanupListeners();
      if(shouldAutoScroll && scrollContainer){
        isProgrammaticScroll = true;
        scrollContainer.scrollTop = scrollContainer.scrollHeight;
        setTimeout(() => { isProgrammaticScroll = false; }, 30);
      }
    }
  }

  container.addEventListener('click', skipAnimation);
  revealNext();
}

function agentAppendReply(a,text,animate=false){
const div=document.createElement('div');div.className='txt';a.appendChild(div);
const t=String(text);
/* file-content results (read_file) render as a fenced code box with the
   format tag in the corner and a copy button */
const m=t.match(/^(?:\[Tool\]\s*)?read_file(?:\s*→|:)\s*content of '([^']+?)'(?: \([^)]*shown\)|):\n?([\s\S]*)$/s);
const mcpMatch=t.match(/^(?:(\d+\.\s*)?\[MCP Result:\s*([^\]]+)\]\s*\n?)([\s\S]*)$/);
if(m){
fillBidi(div,'read_file: content of '+m[1]+':');
div.appendChild(document.createElement('br'));
div.appendChild(codeBox(m[1],m[2]));
}else if(mcpMatch){
const numPrefix=mcpMatch[1]||'';
const toolName=mcpMatch[2].trim();
const rawBody=mcpMatch[3].trim();
let linkVal=null;
try{const parsed=JSON.parse(rawBody);if(parsed&&parsed.link)linkVal=parsed.link;}catch(e){}
const wrap=document.createElement('div');wrap.className='mcp-result-box';
wrap.innerHTML='<div class="mcp-result-header">'+numPrefix+'<span class="tl-badge fix">MCP</span> '+escapeHtml(toolName)+'</div>';
if(linkVal){
wrap.insertAdjacentHTML('beforeend','<a href="'+escapeHtml(linkVal)+'" target="_blank" rel="noopener noreferrer" class="mcp-result-link"><svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/></svg> '+escapeHtml(linkVal)+'</a>');
}else{
wrap.appendChild(codeBox('mcp-result.json',rawBody,'JSON'));
}
div.appendChild(wrap);
}else{
renderMd(div,fmtList(t),true);
}
if(div.querySelector('.flow-rtl')){
  a.classList.add('has-rtl');
  div.classList.add('has-rtl');
}
if(div.querySelector('.codebox, .md-table-wrap, .mcp-result-box')){
  a.classList.add('has-centered-blocks');
}
if (typeof ensureAgentFooter === 'function') {
  ensureAgentFooter(a, t);
}
if(animate && div.children.length > 0){
animateReplyLines(div);
}else{
scrollChat();
}
}
function normalizeLangBadge(extOrLang){
  if(!extOrLang) return 'TEXT';
  const raw = String(extOrLang).trim().toLowerCase();
  const map = {
    'py': 'PYTHON',
    'python': 'PYTHON',
    'pyw': 'PYTHON',
    'js': 'JAVASCRIPT',
    'javascript': 'JAVASCRIPT',
    'mjs': 'JAVASCRIPT',
    'cjs': 'JAVASCRIPT',
    'ts': 'TYPESCRIPT',
    'typescript': 'TYPESCRIPT',
    'tsx': 'TYPESCRIPT REACT',
    'jsx': 'JAVASCRIPT REACT',
    'rs': 'RUST',
    'rust': 'RUST',
    'go': 'GO',
    'golang': 'GO',
    'cpp': 'C++',
    'cxx': 'C++',
    'cc': 'C++',
    'c': 'C',
    'h': 'C/C++ HEADER',
    'hpp': 'C++ HEADER',
    'cs': 'C#',
    'csharp': 'C#',
    'java': 'JAVA',
    'kt': 'KOTLIN',
    'kts': 'KOTLIN',
    'rb': 'RUBY',
    'ruby': 'RUBY',
    'php': 'PHP',
    'sh': 'BASH',
    'bash': 'BASH',
    'zsh': 'ZSH',
    'ps1': 'POWERSHELL',
    'powershell': 'POWERSHELL',
    'html': 'HTML',
    'htm': 'HTML',
    'css': 'CSS',
    'scss': 'SCSS',
    'sass': 'SASS',
    'less': 'LESS',
    'json': 'JSON',
    'yaml': 'YAML',
    'yml': 'YAML',
    'toml': 'TOML',
    'xml': 'XML',
    'sql': 'SQL',
    'md': 'MARKDOWN',
    'markdown': 'MARKDOWN',
    'dockerfile': 'DOCKERFILE',
    'txt': 'TEXT',
    'bat': 'BATCH',
    'cmd': 'BATCH',
    'vue': 'VUE',
    'svelte': 'SVELTE',
    'swift': 'SWIFT',
    'dart': 'DART',
    'lua': 'LUA',
    'r': 'R',
    'zig': 'ZIG'
  };
  return map[raw] || raw.toUpperCase();
}

/* builds a code box: mono body + format badge from the file extension + copy */
function mapHljsLang(hint){
  let raw = String(hint || '').trim().toLowerCase();
  if(!raw) return '';
  if(raw.includes('/') || raw.includes('\\') || raw.includes('.')){
    const base = raw.split(/[/\\]/).pop() || '';
    if(base === 'dockerfile' || base.startsWith('dockerfile.')) return 'dockerfile';
    if(base === 'makefile' || base.startsWith('makefile.')) return 'makefile';
    if(base.endsWith('.d.ts')) return 'typescript';
    const m = base.match(/\.([a-z0-9_+#-]+)$/);
    raw = m ? m[1] : base;
  }
  const aliases = {
    py: 'python', pyw: 'python',
    js: 'javascript', mjs: 'javascript', cjs: 'javascript', jsx: 'javascript',
    ts: 'typescript', mts: 'typescript', cts: 'typescript', tsx: 'typescript',
    rs: 'rust', golang: 'go',
    'c++': 'cpp', cc: 'cpp', cxx: 'cpp', hpp: 'cpp', hxx: 'cpp',
    'c#': 'csharp', cs: 'csharp',
    kt: 'kotlin', kts: 'kotlin',
    rb: 'ruby', erb: 'ruby',
    sh: 'bash', zsh: 'bash', shell: 'bash',
    ps1: 'powershell', psm1: 'powershell', psd1: 'powershell',
    bat: 'dos', cmd: 'dos', batch: 'dos',
    yml: 'yaml', toml: 'ini', conf: 'ini', env: 'ini',
    md: 'markdown', html: 'xml', htm: 'xml', svg: 'xml', vue: 'xml', svelte: 'xml',
    gql: 'graphql', make: 'makefile', docker: 'dockerfile',
    sass: 'scss', phtml: 'php',
  };
  return aliases[raw] || raw;
}

function highlightCodeHtml(text, langHint, autoFallback = false){
  const src = typeof text === 'string' ? text : '';
  if(!src) return '';
  if(typeof hljs !== 'undefined' && hljs){
    try{
      const mapped = mapHljsLang(langHint);
      if(mapped && hljs.getLanguage(mapped)){
        return hljs.highlight(src, { language: mapped, ignoreIllegals: true }).value;
      }
      if(autoFallback && src.length <= 40000){
        return hljs.highlightAuto(src).value;
      }
    }catch(_e){}
  }
  return escapeHtml(src);
}

function codeBox(path,text,lang){
const box=document.createElement('div');box.className='codebox';
const rawExt = lang || ((path.match(/\.([A-Za-z0-9]+)\s*$/)||[])[1]||'');
const badge = normalizeLangBadge(rawExt);
const iconInfo = getFileTypeInfo(path || (rawExt ? ('dummy.' + rawExt) : 'dummy.txt'));
const head=document.createElement('div');head.className='codebox-head';
head.innerHTML='<span class="cb-lang">'+iconInfo.iconSvg+'<span>'+escapeHtml(badge)+'</span></span>'+(path?'<span class="cb-path"></span>':'')+'<button type="button" class="cb-copy" data-tip-en="Copy" data-tip-fa="کپی"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>Copy</button>';
if(path)head.querySelector('.cb-path').textContent=path;
const body=document.createElement('pre');body.className='cb-body hljs';
const cleanText=typeof text==='string'?text.replace(/\n+$/,''):'';
body.innerHTML=highlightCodeHtml(cleanText, rawExt || path, true);
box.appendChild(head);box.appendChild(body);
return box;
}
/* inline markdown: **bold**, `code`, interactive links & file chips */
function mdInline(into,line,isAgentFinal=false){
  String(line).split('**').forEach((part,i)=>{
    if(!part)return;
    if(i%2===1){
      const b=document.createElement('b');
      renderInlineFormattedContent(b,part,isAgentFinal);
      into.appendChild(b);
      return;
    }
    renderInlineFormattedContent(into,part,isAgentFinal);
  });
}
/* one line of free reply text, direction-aware (same para logic as fillBidi) */
function mdLine(el,line,mod,isAgentFinal=false,forceRtl=null){
  const d=document.createElement('div');
  const isRtl = (forceRtl !== null && forceRtl !== undefined) ? forceRtl : paraIsRtl(line);
  d.className='msg-p '+mod+' '+(isRtl?'flow-rtl':'flow-ltr');
  mdInline(d,line,isAgentFinal);
  el.appendChild(d);
}

function getPrecedingTextRtl(el){
  if(el && el.children){
    for(let k = el.children.length - 1; k >= 0; k--){
      const child = el.children[k];
      const txt = (child.textContent || '').replace(/\u200b/g, '').trim();
      if(!txt) continue;
      if(child.classList && child.classList.contains('flow-rtl')) return true;
      if(child.classList && child.classList.contains('flow-ltr')) return false;
    }
  }
  return document.body.getAttribute('data-lang') === 'fa';
}

function renderListBlock(el, listItems, isAgentFinal){
  if(!listItems || !listItems.length) return;
  let rtlCount = 0;
  let ltrCount = 0;
  for(const item of listItems){
    if(paraIsRtl(item.text)){
      rtlCount++;
    } else {
      ltrCount++;
    }
  }

  let listIsRtl;
  if(rtlCount > ltrCount){
    listIsRtl = true;
  } else if(ltrCount > rtlCount){
    listIsRtl = false;
  } else {
    // Tied: select the dominant direction of preceding text
    listIsRtl = getPrecedingTextRtl(el);
  }

  for(const item of listItems){
    mdLine(el, item.text, 'md-li', isAgentFinal, listIsRtl);
  }
}
/* markdown-aware agent reply body: fenced ``` blocks render as the SAME
   code box the file-content path uses (lang badge in the corner + copy
   button); free text keeps per-line bidi; # headings, bullets, > quotes,
   --- rules and inline spans are honoured. Unterminated fences still box. */
function renderMd(el,text,isAgentFinal=false){
  const src=String(text);
  const re=/(?:^|\r?\n)```([A-Za-z0-9+#._-]*)[^\S\r\n]*\r?\n?([\s\S]*?)(?:```|$)/g;
  let last=0,m;
  while((m=re.exec(src))){
    mdBlocks(el,src.slice(last,m.index),isAgentFinal);
    el.appendChild(codeBox('',m[2],m[1]||''));
    last=m.index+m[0].length;
  }
  mdBlocks(el,src.slice(last),isAgentFinal);
}
function isMdTableDelimiter(line){
  const trimmed = line.trim();
  if(!trimmed.includes('-') || !trimmed.includes('|')) return false;
  const parts = trimmed.replace(/^\|/, '').replace(/\|$/, '').split('|');
  if(!parts.length) return false;
  return parts.every(p => /^[\s:]*-{1,}[\s:]*$/.test(p.trim()));
}

function parseTableDelimiter(line){
  const parts = line.trim().replace(/^\|/, '').replace(/\|$/, '').split('|');
  return parts.map(p => {
    const s = p.trim();
    const start = s.startsWith(':');
    const end = s.endsWith(':');
    if(start && end) return 'center';
    if(end) return 'right';
    if(start) return 'left';
    return '';
  });
}

function parseTableRow(line){
  const safe = line.trim().replace(/\\\|/g, '\u0000');
  const stripped = safe.replace(/^\|/, '').replace(/\|$/, '');
  return stripped.split('|').map(cell => cell.replace(/\u0000/g, '|').trim());
}

function renderTableElement(el, tableData, alignments, isAgentFinal=false){
  if(!tableData.length) return;
  const wrap = document.createElement('div');
  wrap.className = 'md-table-wrap';
  const table = document.createElement('table');
  table.className = 'md-table';

  const sampleText = tableData.slice(0, 3).map(r => r.join(' ')).join(' ');
  const isRtl = paraIsRtl(sampleText);
  table.classList.add(isRtl ? 'flow-rtl' : 'flow-ltr');
  table.setAttribute('dir', isRtl ? 'rtl' : 'ltr');

  const thead = document.createElement('thead');
  const headerTr = document.createElement('tr');
  const headers = tableData[0];
  headers.forEach((cellText, colIdx) => {
    const th = document.createElement('th');
    const align = alignments[colIdx] || '';
    if(align) th.style.textAlign = align;
    mdInline(th, cellText, isAgentFinal);
    headerTr.appendChild(th);
  });
  thead.appendChild(headerTr);
  table.appendChild(thead);

  if(tableData.length > 1){
    const tbody = document.createElement('tbody');
    for(let r = 1; r < tableData.length; r++){
      const tr = document.createElement('tr');
      const row = tableData[r];
      for(let colIdx = 0; colIdx < headers.length; colIdx++){
        const td = document.createElement('td');
        const align = alignments[colIdx] || '';
        if(align) td.style.textAlign = align;
        const cellText = row[colIdx] !== undefined ? row[colIdx] : '';
        mdInline(td, cellText, isAgentFinal);
        tr.appendChild(td);
      }
      tbody.appendChild(tr);
    }
    table.appendChild(tbody);
  }

  wrap.appendChild(table);
  el.appendChild(wrap);
}

function mdBlocks(el,seg,isAgentFinal=false){
  if(!seg.trim())return;
  const lines = seg.split(/\r?\n/);
  let i = 0;
  while(i < lines.length){
    const line = lines[i];
    const l = line.trim();
    if(!l){
      const d = document.createElement('div');
      d.className = 'msg-p flow-ltr';
      d.textContent = '\u200b';
      el.appendChild(d);
      i++;
      continue;
    }

    if(line.includes('|') && i + 1 < lines.length && isMdTableDelimiter(lines[i+1])){
      const tableData = [];
      tableData.push(parseTableRow(line));
      const alignments = parseTableDelimiter(lines[i+1]);
      i += 2;
      while(i < lines.length && lines[i].trim() !== '' && lines[i].includes('|') && !isMdTableDelimiter(lines[i])){
        tableData.push(parseTableRow(lines[i]));
        i++;
      }
      if(tableData.length >= 1){
        renderTableElement(el, tableData, alignments, isAgentFinal);
        continue;
      }
    }

    let dm=l.match(/(?:(?:\[Tool\]\s*)?(?:create_file|edit_file|write_file|append_file):?\s*)?(?:edited|created)\s+'([^']+?)'\s+\((?:new file,\s*)?\+(\d+)(?:\s*-(\d+))?,\s*diff_id:([a-zA-Z0-9_-]+)\)/);
    if(dm){
      el.appendChild(createDiffPillBtn(dm[1], parseInt(dm[2],10)||0, parseInt(dm[3],10)||0, dm[4]));
      i++;
      continue;
    }
    let m;
    if((m=l.match(/^#{1,4}\s+(.*)$/))){mdLine(el,m[1],'md-h',isAgentFinal);i++;continue;}

    const bulletMatch = l.match(/^[-*•]\s+(.*)$/);
    if(bulletMatch){
      const listItems = [];
      while(i < lines.length){
        const curL = lines[i].trim();
        const mb = curL.match(/^[-*•]\s+(.*)$/);
        if(mb){
          listItems.push({ text: '• ' + mb[1] });
          i++;
        } else {
          break;
        }
      }
      renderListBlock(el, listItems, isAgentFinal);
      continue;
    }

    const numMatch = l.match(/^([\d\u06F0-\u06F9]+[.)])\s+(.*)$/);
    if(numMatch){
      const listItems = [];
      while(i < lines.length){
        const curL = lines[i].trim();
        const mn = curL.match(/^([\d\u06F0-\u06F9]+[.)])\s+(.*)$/);
        if(mn){
          listItems.push({ text: mn[1] + ' ' + mn[2] });
          i++;
        } else {
          break;
        }
      }
      renderListBlock(el, listItems, isAgentFinal);
      continue;
    }

    if((m=l.match(/^>\s?(.*)$/))){mdLine(el,m[1],'md-q',isAgentFinal);i++;continue;}
    if(/^(?:-{3,}|\*{3,})$/.test(l)){el.appendChild(Object.assign(document.createElement('hr'),{className:'md-hr'}));i++;continue;}
    mdLine(el,line,'md-p',isAgentFinal);
    i++;
  }
}
/* backend emits "dir  name" / "file name" listing lines — render them with icons.
   Only applied when the text actually IS a listing (≥2 prefixed lines or the
   "N items in 'x'" header) so ordinary sentences never mutate. */
function fmtList(t){
  t=String(t);
  const isList=/:?items in '/.test(t)||((t.match(/^(dir |file )/m)||[]).length>=2);
  if(!isList)return t;
  return t.split('\n').map(l=>{
    const m=l.match(/^(dir|file)\s+(.*)$/);
    if(m)return (m[1]==='dir'?'📁 ':'📄 ')+m[2];
    const h=l.match(/^(.+? items in .+)$/);
    if(h)return '📂 '+h[1];
    return l;
  }).join('\n');
}
/* format tool arg for concise summary in collapse header: extracts filename for paths */
function formatToolArgShort(tool, s){
  if(!s) return '';
  let str = String(s).trim();
  str = str.replace('http: //', 'http://').replace('https: //', 'https://');
  if(tool === 'browser_navigate' || (tool && tool.startsWith('browser_')) || tool === 'web_fetch' || str.startsWith('http://') || str.startsWith('https://')){
    const maxLen = 65;
    if(str.length > maxLen){
      return str.slice(0, maxLen) + '…';
    }
    return str;
  }
  const fileTools = ['read', 'edit', 'file', 'find', 'read_file', 'write_file', 'create_file', 'edit_file', 'delete_file', 'read_folder_text', 'list_files', 'list_dir', 'open_file', 'mkdir', 'rename_file', 'copy_file'];
  if(fileTools.includes(tool)){
    const clean = str.replace(/[/\\]+$/, '');
    const lastSlash = Math.max(clean.lastIndexOf('/'), clean.lastIndexOf('\\'));
    if(lastSlash >= 0 && lastSlash < clean.length - 1){
      return clean.slice(lastSlash + 1);
    }
  }
  if(str.length > 50){
    return str.slice(0, 50) + '…';
  }
  return str;
}
function canonicalToolDisplayName(tool){
  const t = String(tool || '').trim();
  const map = {
    read_file: 'read',
    list_files: 'read',
    list_dir: 'read',
    run_terminal_command: 'shell',
    run_command: 'shell',
    exec_command: 'shell',
    find_files: 'find',
    grep_search: 'find',
    search_files: 'find',
    edit_file: 'edit',
    create_file: 'edit',
    write_file: 'edit',
    delete_file: 'file',
    rename_file: 'file',
    copy_file: 'file',
  };
  return map[t] || t;
}
/* one collapse PER ATTEMPT: head = tool + args summary; open while running */
function tcallHtml(tool,args,status){
const displayTool = canonicalToolDisplayName(tool);
const short = (displayTool === 'batch' || displayTool === 'run_flow') ? '' : (args||[]).map(s=>formatToolArgShort(displayTool, s)).filter(Boolean).join(' · ');
let nameClass='tcall-name';
let badge='';
if(status==='ok'){
  nameClass+=' done';
}else if(status==='err'||status==='fail'){
  nameClass+=' bad';
}else if(status==='working'||!status){
  badge='<span class="tcall-badge working"><span class="tcall-dot"></span><span class="tcall-dot"></span><span class="tcall-dot"></span></span>';
}
return '<div class="tcall" data-tool="'+escapeHtml(displayTool)+'"><div class="tcall-head"><span class="tcall-arrow"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 18 6-6-6-6"/></svg></span>'+badge+'<span class="'+nameClass+'">'+escapeHtml(displayTool)+'</span><span class="tcall-args">'+escapeHtml(short||'…')+'</span></div><div class="tcall-detail"></div><div class="tcall-trail"></div></div>';
}
/* one delegated listener: attempt folds, the mother fold, code-copy buttons */
document.addEventListener('click',e=>{
const h=e.target.closest('.tcall-head');
if(h){
  if(e.target.closest('.term-open-pill-btn') || e.target.closest('.browser-live-pill-btn')) return;
  const tc=h.parentElement;
  const detail=tc?tc.querySelector('.tcall-detail'):null;
  const trail=tc?tc.querySelector('.tcall-trail'):null;
  const hasSub=(detail && detail.innerHTML.trim() !== '') || (trail && trail.children.length > 0) || (tc && tc.classList.contains('has-children'));
  if(hasSub){
    const isOpen = tc.classList.toggle('open');
    if(!isOpen){ tc.querySelectorAll('.open').forEach(el => el.classList.remove('open')); }
  }
  return;
}
const m=e.target.closest('.flow-wrap-head');
if(m){
  const wrap = m.parentElement;
  const fwb=wrap?wrap.querySelector('.flow-wrap-body'):null;
  if(fwb && fwb.children.length > 0){
    const reduced = document.documentElement.getAttribute('data-reduced-motion') === '1';
    const isOpening = !wrap.classList.contains('open');
    if(isOpening){
      wrap.classList.add('open');
      if(!reduced){
        const items = Array.from(fwb.children);
        items.forEach((el, idx) => {
          el.classList.add('fw-step-in');
          el.style.setProperty('--fw-delay', Math.min(idx * 24, 240) + 'ms');
        });
        wrap.classList.add('fw-anim-open');
        fwb.classList.add('fw-body-anim');
        const targetH = Math.min(fwb.scrollHeight, 430);
        fwb.style.maxHeight = '0px';
        fwb.style.opacity = '0';
        void fwb.offsetHeight;
        fwb.style.maxHeight = targetH + 'px';
        fwb.style.opacity = '1';
        const animStart = performance.now();
        const followScroll = () => {
          if(!fwb.classList.contains('fw-body-anim')) return;
          if(typeof scrollChat === 'function') scrollChat();
          if(performance.now() - animStart < 360) requestAnimationFrame(followScroll);
        };
        requestAnimationFrame(followScroll);
        clearTimeout(fwb._fwAnimTimer);
        fwb._fwAnimTimer = setTimeout(() => {
          wrap.classList.remove('fw-anim-open');
          fwb.classList.remove('fw-body-anim');
          fwb.style.maxHeight = '';
          fwb.style.opacity = '';
          items.forEach(el => {
            el.classList.remove('fw-step-in');
            el.style.removeProperty('--fw-delay');
          });
          if(typeof updateFlowWrapScrollCue === 'function') updateFlowWrapScrollCue(fwb);
          if(typeof scrollChat === 'function') scrollChat();
        }, 420);
      } else if(typeof updateFlowWrapScrollCue === 'function'){
        requestAnimationFrame(() => updateFlowWrapScrollCue(fwb));
      }
    } else {
      clearTimeout(fwb._fwAnimTimer);
      if(!reduced){
        fwb.classList.add('fw-body-anim');
        const curH = Math.min(fwb.scrollHeight, 430);
        fwb.style.maxHeight = curH + 'px';
        fwb.style.opacity = '1';
        void fwb.offsetHeight;
        fwb.style.maxHeight = '0px';
        fwb.style.opacity = '0';
        fwb._fwAnimTimer = setTimeout(() => {
          wrap.classList.remove('open', 'fw-anim-open');
          wrap.querySelectorAll('.open').forEach(el => el.classList.remove('open'));
          fwb.classList.remove('fw-body-anim');
          fwb.style.maxHeight = '';
          fwb.style.opacity = '';
        }, 280);
      } else {
        wrap.classList.remove('open', 'fw-anim-open');
        wrap.querySelectorAll('.open').forEach(el => el.classList.remove('open'));
      }
    }
  }
  return;
}
const sgh=e.target.closest('.subtask-group-head');
if(sgh){
  const sg=sgh.closest('.subtask-group');
  if(sg){
    const isOpen = sg.classList.toggle('open');
    if(!isOpen){ sg.querySelectorAll('.open').forEach(el => el.classList.remove('open')); }
    const fwb = sg.closest('.flow-wrap-body');
    if(fwb && typeof updateFlowWrapScrollCue === 'function'){ requestAnimationFrame(() => updateFlowWrapScrollCue(fwb)); }
  }
  return;
}
const sw=e.target.closest('.step-wrap-head');
if(sw){
  const wrap=sw.parentElement;
  const body=wrap?wrap.querySelector('.step-wrap-body'):null;
  if(body && body.children.length > 0){
    const isOpen = wrap.classList.toggle('open');
    if(!isOpen){ wrap.querySelectorAll('.open').forEach(el => el.classList.remove('open')); }
  }
  return;
}
const cb=e.target.closest('.cb-copy');
if(cb){
const box=cb.closest('.codebox');const body=box&&box.querySelector('.cb-body');
const txt=body?body.textContent:'';
const done=()=>{cb.classList.add('copied');cb.innerHTML=checkIconSvg(12)+'<span>Copied</span>';setTimeout(()=>{cb.classList.remove('copied');cb.innerHTML='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>Copy';},900);};
const c=txt&&navigator.clipboard&&navigator.clipboard.writeText?navigator.clipboard.writeText(txt):Promise.reject();
c.then(done).catch(()=>{try{const ta=document.createElement('textarea');ta.value=txt;ta.style.position='fixed';ta.style.opacity='0';document.body.appendChild(ta);ta.select();document.execCommand('copy');ta.remove();done();}catch(err){}});
}
});

function formatFlowDuration(durMs){
  const num = Number(durMs || 0);
  if(num <= 0) return '0s';
  const totalSecs = Math.max(1, Math.round(num / 1000));
  if(totalSecs >= 60){
    const mins = Math.floor(totalSecs / 60);
    const secs = totalSecs % 60;
    return `${mins}m and ${secs}s`;
  }
  return `${totalSecs}s`;
}

function markSubtaskCompleted(group){
  if(!group) return;
  group.classList.remove('active', 'pending', 'open');
  group.classList.add('done');
  const sp = group.querySelector('.subtask-spinner, .subtask-pending');
  const checkSvg = '<svg class="subtask-circle-check" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" class="circle-path"/><path d="m9 12 2 2 4-4" class="check-path"/></svg>';
  if(sp){
    const d = document.createElement('div');
    d.innerHTML = checkSvg;
    sp.replaceWith(d.firstElementChild);
  } else if(!group.querySelector('.subtask-circle-check')){
    const head = group.querySelector('.subtask-group-head') || group;
    const title = group.querySelector('.subtask-title, .plan-item-title');
    if(head && title){
      const d = document.createElement('div');
      d.innerHTML = checkSvg;
      head.insertBefore(d.firstElementChild, title);
    }
  }
}

function collapseAgentFlow(a, durMs, replyText, forceStopped){
  if(!a) return;
  const wrap = initAgentFlow(a);
  if(!wrap) return;
  const flow = a.querySelector('.agent-flow');
  if(flow){
    const prev = flow.querySelector('.tcall.working');
    if(prev) prev.classList.remove('open','working');
    flow.querySelectorAll('.tcall.working').forEach(t=>t.classList.remove('working'));
    flow.querySelectorAll('.tcall-badge.working').forEach(b=>{
      const tc = b.closest('.tcall');
      if(tc){
        const nm = tc.querySelector('.tcall-name');
        if(nm){ nm.classList.remove('done'); nm.classList.add('bad'); }
      }
      b.remove();
    });
    flow.querySelectorAll('.tcall.open').forEach(t=>t.classList.remove('open'));
    flow.querySelectorAll('.live').forEach(l=>l.classList.remove('live'));
    flow.querySelectorAll('.step-wrap.open').forEach(s=>s.classList.remove('open'));
  }
  let d = (durMs !== undefined && durMs !== null && !isNaN(durMs) && Number(durMs) > 0) ? Number(durMs) : null;
  if((d === null || d <= 0) && a.dataset && a.dataset.t0){
    const t0 = Number(a.dataset.t0);
    if(!isNaN(t0) && t0 > 0){
      d = Math.max(0, Date.now() - t0);
    }
  }
  const formatted = formatFlowDuration(d || 0);
  const r0 = String(replyText || '').trim();
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const isStopped = (typeof forceStopped === 'boolean')
    ? forceStopped
    : (
        r0 === 'Stopped' ||
        r0 === 'Stopped.' ||
        r0.startsWith('Stopped:') ||
        r0.startsWith('Stopped —') ||
        r0.startsWith('Notice:') ||
        r0.startsWith('Error:') ||
        r0.startsWith('Failed:') ||
        r0.startsWith('Request failed') ||
        r0.startsWith('Request interrupted') ||
        r0.startsWith('متوقف شد')
      );
  const headLabel = isStopped
    ? tUi('Stopped in ')
    : tUi('Done in ');

  const statusSpan = wrap.querySelector('.fw-status-text');
  if(statusSpan) statusSpan.textContent = headLabel;
  let durEl = wrap.querySelector('.dots-timer') || wrap.querySelector('.fw-dur');
  if(durEl){
    durEl.classList.remove('dots-timer');
    durEl.classList.add('fw-dur');
    durEl.textContent = formatted;
  }
  wrap.classList.remove('open');
  const fwb = wrap.querySelector('.flow-wrap-body');
  const planScope = wrap || fwb;
  const hasPlans = !!(planScope && planScope.querySelectorAll('.plan-item').length > 0);
  if((fwb && fwb.children.length > 0) || hasPlans){
    wrap.classList.add('has-children');
    if (fwb) {
      fwb.querySelectorAll('.open').forEach(el => el.classList.remove('open'));
    }
    if (planScope) {
      planScope.querySelectorAll('.plan-item').forEach(p => markSubtaskCompleted(p));
      planScope.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
    }
    if (fwb) {
      fwb.querySelectorAll('.subtask-group').forEach(g => {
        const body = g.querySelector('.subtask-group-body');
        const hasToolSteps = body && Array.from(body.children).some(ch => !ch.classList.contains('subtask-msg'));
        if(!hasToolSteps && g.classList.contains('pending')){
          g.remove();
          return;
        }
        markSubtaskCompleted(g);
        const h = g.querySelector('.subtask-group-head');
        if(h) h.style.display = 'flex';
      });
    }
  }
}

function isBrowserAutomationEnabled(){
  const ba = document.getElementById('browserAutomationToggle');
  return !!(ba && ba.checked);
}

function canSmartSwitchToBrowser(){
  // 1. Web automation must be explicitly enabled in settings
  if(!isBrowserAutomationEnabled()) return false;

  // 2. Right col tabs bar and browser tab button must exist and be visible
  const tabsBar = document.getElementById('rightColTabsBar');
  if(tabsBar && tabsBar.style.display === 'none') return false;
  const tabBrowserBtn = document.getElementById('tabBrowserBtn');
  if(!tabBrowserBtn || tabBrowserBtn.style.display === 'none') return false;

  // 3. User must NOT have focused the compose editor or anything inside compose body
  const ed = document.getElementById('composeText');
  if(ed && (document.activeElement === ed || ed.contains(document.activeElement))){
    return false;
  }
  const composeBody = document.getElementById('composeBody');
  if(composeBody && composeBody.contains(document.activeElement) && document.activeElement !== document.body){
    return false;
  }

  // 4. Compose editor must be completely empty (no text entered by user)
  let val = '';
  if(typeof composeValue === 'function'){
    val = composeValue();
  } else if(ed){
    val = ed.innerText || ed.textContent || '';
  }
  val = (val || '').replace(/\u200b/g, '').trim();
  if(val.length > 0){
    return false;
  }

  return true;
}

function triggerBrowserSmartSwitchIfEligible(isLive){
  if(!isLive) return;
  if(typeof canSmartSwitchToBrowser === 'function' && canSmartSwitchToBrowser()){
    const tabBrowserBtn = document.getElementById('tabBrowserBtn');
    if(tabBrowserBtn && !tabBrowserBtn.classList.contains('active')){
      if(typeof switchRightTab === 'function') switchRightTab('browser');
    }
  }
  if(typeof fetchBrowserState === 'function') fetchBrowserState(true);
}

function getAgentEventKey(ev, fallbackIdx){
  if(!ev) return null;
  if(ev.event_id) return String(ev.event_id);
  if(ev.ts && ev.ev){
    return ev.ev + '_' + ev.ts + '_' + (ev.proc_id || '') + '_' + (ev.tool || '') + '_' + (ev.step_index !== undefined ? ev.step_index : '') + '_' + (ev.n !== undefined ? ev.n : '');
  }
  return (ev.ev || 'ev') + '_' + (fallbackIdx !== undefined ? fallbackIdx : '');
}

function handleAgentEvent(a,ev,isLive=false){
if(!a) return;
const bubbleSid = (a.dataset && a.dataset.sessionId) || '';
const isCurrentView = !bubbleSid || (typeof SESS !== 'undefined' && SESS && SESS.id === bubbleSid);
const isUiLive = Boolean(isLive && isCurrentView);
if(!a._seenEvents) a._seenEvents = new Set();
if(ev){
  const evKey = (ev.event_id) ? String(ev.event_id) : (ev.ts && ev.ev) ? (ev.ev + '_' + ev.ts + '_' + (ev.proc_id || '') + '_' + (ev.tool || '') + '_' + (ev.step_index !== undefined ? ev.step_index : '') + '_' + (ev.n !== undefined ? ev.n : '')) : null;
  if(evKey && a._seenEvents.has(evKey) && isLive && ev.ev !== 'ping'){
    return;
  }
  if(evKey){
    a._seenEvents.add(evKey);
  }
}
const wrap = initAgentFlow(a);
const flow = a.querySelector('.agent-flow');
if(!flow)return;
const fwb = wrap ? wrap.querySelector('.flow-wrap-body') : flow;
const getActiveTcall = () => {
  const working = flow.querySelectorAll('.tcall.working');
  if (working.length) return working[working.length - 1];
  const steps = flow.querySelectorAll('.step-wrap');
  for (let i = steps.length - 1; i >= 0; i--) {
    const tcs = steps[i].querySelectorAll('.tcall');
    if (tcs.length) return tcs[tcs.length - 1];
  }
  const allTcs = flow.querySelectorAll('.tcall');
  return allTcs.length ? allTcs[allTcs.length - 1] : null;
};
const getStepTarget = () => {
  return fwb || flow;
};
const getToolTargetContainer = () => {
  if(fwb){
    const steps = fwb.querySelectorAll('.step-wrap');
    if(steps.length > 0){
      const lastStepBody = steps[steps.length - 1].querySelector('.step-wrap-body');
      if(lastStepBody) return lastStepBody;
    }
    return fwb;
  }
  return flow;
};
const getOrCreatePlanChecklist = () => {
  const hostWrap = wrap || fwb;
  if(!hostWrap) return null;
  let cl = hostWrap.querySelector('.plan-checklist');
  if(!cl){
    cl = document.createElement('div');
    cl.className = 'plan-checklist';
    if(wrap && fwb && fwb.parentNode === wrap){
      wrap.insertBefore(cl, fwb);
    } else {
      hostWrap.prepend(cl);
    }
  }
  return cl;
};
if(ev.ev==='compact_status'){
  const c = document.getElementById('messages');
  if(c){
    let insertBeforeEl = null;
    const prevUser = a.previousElementSibling;
    if(prevUser && prevUser.classList && prevUser.classList.contains('msg-row') && prevUser.classList.contains('user')){
      insertBeforeEl = prevUser;
    } else {
      insertBeforeEl = a;
    }
    if(!a._liveCompactEl || !a._liveCompactEl.isConnected){
      a._liveCompactEl = renderCompactDivider(ev.notes || '', { auto: !!ev.auto, phase: ev.phase || 'starting', insertBefore: insertBeforeEl });
    } else {
      updateCompactCollapseState(a._liveCompactEl, ev.phase || 'done', ev.summary, ev.notes || '', !!ev.auto);
    }
    if(ev.phase === 'done' && typeof refreshCtx === 'function'){
      setTimeout(refreshCtx, 300);
    }
  }
  return;
}
if(ev.ev==='subtask_start'){
  a._isDualMode = true;
  if(fwb){
    const cl = getOrCreatePlanChecklist();
    const subTitle = (ev.title || '').trim() || 'Sub-task';
    const items = Array.from(cl.querySelectorAll('.plan-item'));
    const curActive = items.find(g => g.classList.contains('active') && g.dataset.subtaskTitle === subTitle);
    if(curActive) return;
    if(!ev.parallel){
      items.filter(g => g.classList.contains('active')).forEach(g => markSubtaskCompleted(g));
    }
    const spinnerHtml = isLive
      ? '<svg class="subtask-spinner" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" stroke-dasharray="42" stroke-dashoffset="20"/></svg>'
      : '<svg class="subtask-pending" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/></svg>';
    const existingPending = items.find(g => g.classList.contains('pending') && g.dataset.subtaskTitle === subTitle)
      || items.find(g => g.classList.contains('pending'));
    if(existingPending){
      existingPending.classList.remove('pending');
      existingPending.classList.add('active');
      const pendIcon = existingPending.querySelector('.subtask-pending');
      if(pendIcon && isLive){
        const tmp = document.createElement('div');
        tmp.innerHTML = spinnerHtml;
        pendIcon.replaceWith(tmp.firstElementChild);
      }
    } else {
      const item = document.createElement('div');
      item.className = 'plan-item active';
      item.dataset.subtaskTitle = subTitle;
      item.setAttribute('dir', 'ltr');
      item.innerHTML = spinnerHtml + '<span class="plan-item-title" title="' + escapeHtml(subTitle) + '">' + escapeHtml(subTitle) + '</span>';
      cl.appendChild(item);
    }
    if(wrap) wrap.classList.add('has-children');
  }
  return;
}
if(ev.ev==='subtask_done'){
  const planScope = wrap || fwb;
  if(planScope){
    const title = (ev.title || '').trim();
    const items = Array.from(planScope.querySelectorAll('.plan-item, .subtask-group'));
    let targetGroup = title ? items.find(g => g.dataset.subtaskTitle === title) : null;
    if(!targetGroup){
      targetGroup = items.find(g => g.classList.contains('active'));
    }
    if(targetGroup){
      markSubtaskCompleted(targetGroup);
    }
  }
  return;
}
if(ev.ev==='subtask_all_done'){
  const planScope = wrap || fwb;
  if(planScope){
    planScope.querySelectorAll('.plan-item.active, .plan-item.pending, .subtask-group.active').forEach(g => markSubtaskCompleted(g));
    planScope.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
  }
  return;
}
if(ev.ev==='subagent_start'){
  if(fwb){
    const sid = ev.id || ('sub_' + Date.now());
    const role = (ev.role || 'Sub-Agent').trim();
    const task = (ev.task || '').trim();
    const mode = (ev.mode || 'read').toLowerCase() === 'write' ? 'write' : 'read';
    const isolated = !!ev.isolated;
    const card = document.createElement('div');
    card.className = 'subagent-card running';
    card.dataset.subId = sid;
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const badgeTxt = tUi('Working...');
    const modeTxt = mode === 'write'
      ? (isolated ? tUi('Write · Worktree') : tUi('Write'))
      : tUi('Read');
    card.innerHTML =
      '<div class="subagent-head" onclick="this.parentElement.classList.toggle(\'expanded\')">' +
        '<span class="subagent-ico" style="display:inline-flex;align-items:center;color:var(--accent);"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="10" rx="2"/><circle cx="12" cy="5" r="2"/><path d="M12 7v4"/><line x1="8" y1="16" x2="8" y2="16"/><line x1="16" y1="16" x2="16" y2="16"/></svg></span>' +
        '<span class="subagent-role">' + escapeHtml(role) + '</span>' +
        '<span class="subagent-mode-pill ' + mode + '">' + escapeHtml(modeTxt) + '</span>' +
        '<span class="subagent-badge">' + badgeTxt + '</span>' +
        '<span class="subagent-chev">▾</span>' +
      '</div>' +
      '<div class="subagent-step">' + escapeHtml(task) + '</div>' +
      '<div class="subagent-body"></div>';
    fwb.appendChild(card);
    if(wrap) wrap.classList.add('has-children');
  }
  return;
}
if(ev.ev==='subagent_step'){
  if(fwb && ev.id){
    const card = fwb.querySelector(`.subagent-card[data-sub-id="${CSS.escape(ev.id)}"]`);
    if(card){
      const stepEl = card.querySelector('.subagent-step');
      if(stepEl) stepEl.textContent = ev.text || '';
    }
  }
  return;
}
if(ev.ev==='subagent_done'){
  if(fwb && ev.id){
    const card = fwb.querySelector(`.subagent-card[data-sub-id="${CSS.escape(ev.id)}"]`);
    if(card){
      card.classList.remove('running');
      card.classList.add(ev.ok === false ? 'failed' : 'done');
      const isFa = document.body.getAttribute('data-lang') === 'fa';
      const badge = card.querySelector('.subagent-badge');
      if(badge){
        const tCount = ev.turns || 1;
        badge.textContent = ev.ok === false
          ? tUi('Failed')
          : tUi('Done · {count} turns', { count: tCount });
      }
      const body = card.querySelector('.subagent-body');
      if(body && ev.summary){
        body.textContent = ev.summary;
      }
    }
  }
  return;
}
if(ev.ev==='rate_limit_paused'){
  const sid = ev.session_id || (typeof SESS !== 'undefined' && SESS ? SESS.id : '') || '';
  a._connPaused = true;
  a._rateLimited = true;
  agentDots(a, true);
  if(isLive && sid){
    if(SESSION_RETRY_BANNERS[sid]){
      delete SESSION_RETRY_BANNERS[sid];
      syncConnRetryBanner();
    }
    const curRun = (typeof SESS_RUNS !== 'undefined' && SESS_RUNS[sid]) || (typeof ACTIVE_RUN !== 'undefined' && ACTIVE_RUN && ACTIVE_RUN.sid === sid ? ACTIVE_RUN : null);
    showRateLimitBannerForSession(sid, a, curRun ? curRun.userRow : null, !!ev.resumable, (curRun && curRun.text) ? curRun.text : '');
  }
  return;
}
if(ev.ev==='connection_paused'){
  const sid = ev.session_id || (typeof SESS !== 'undefined' && SESS ? SESS.id : '') || '';
  if(sid && SESSION_LIMIT_BANNERS[sid]) return;
  a._connPaused = true;
  agentDots(a, false);
  a.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
  a.querySelectorAll('.subagent-card.running').forEach(c => { c.classList.remove('running'); c.classList.add('failed'); });
  if(isLive && sid){
    const curRun = (typeof SESS_RUNS !== 'undefined' && SESS_RUNS[sid]) || (typeof ACTIVE_RUN !== 'undefined' && ACTIVE_RUN && ACTIVE_RUN.sid === sid ? ACTIVE_RUN : null);
    SESSION_RETRY_BANNERS[sid] = {
      sid,
      bubble: a,
      lastPrompt: (curRun && curRun.text) ? curRun.text : '',
      resumable: !!ev.resumable
    };
    syncConnRetryBanner();
  }
  return;
}
if(ev.ev==='decision_fallback'){
  if(isLive){
    const isFa = document.body.getAttribute('data-lang')==='fa';
    const shortErr = (ev.error || '').trim();
    const msg = tUi('Decision engine error{err} — continuing with main LLM', { err: shortErr ? ' (' + shortErr + ')' : '' });
    showNativeNotify(msg);
  }
  return;
}
if(ev.ev==='decision_match_start'){
  a._isDualMode = true;
  if(ev.tasks && Array.isArray(ev.tasks)){
    a._plannedTasks = ev.tasks.slice();
    const planScope = wrap || fwb;
    if(planScope && (planScope.querySelectorAll('.plan-item').length === 0 || ev.replace)){
      const cl = getOrCreatePlanChecklist();
      if(ev.replace) cl.innerHTML = '';
      ev.tasks.forEach((t, idx) => {
        const subTitle = String(t || '').trim() || 'Sub-task';
        const g = document.createElement('div');
        const isFirstLive = isLive && idx === 0;
        g.className = isFirstLive ? 'plan-item active' : 'plan-item pending';
        g.dataset.subtaskTitle = subTitle;
        g.setAttribute('dir', 'ltr');
        const iconSvg = isFirstLive
          ? '<svg class="subtask-spinner" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" stroke-dasharray="42" stroke-dashoffset="20"/></svg>'
          : '<svg class="subtask-pending" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/></svg>';
        g.innerHTML = iconSvg + '<span class="plan-item-title" title="' + escapeHtml(subTitle) + '">' + escapeHtml(subTitle) + '</span>';
        cl.appendChild(g);
      });
      if(wrap) wrap.classList.add('has-children');
    }
  }
  return;
}
if(ev.ev==='suggest_rule'){
  if(isLive && ev.rule){
    showMindSuggestionToast(ev.rule);
  }
  if(typeof refreshProjectMindState === 'function'){
    refreshProjectMindState();
  }
  return;
}
if(ev.ev==='file_diff' && ev.diff){
window.DIFF_STORE = window.DIFF_STORE || {};
window.DIFF_STORE[ev.diff.diff_id] = ev.diff;
if(!a._turn_diffs) a._turn_diffs = [];
if(!a._turn_diffs.some(d => d.diff_id === ev.diff.diff_id)){
  a._turn_diffs.push(ev.diff);
}
return;
}
if(ev.ev==='session_name' && ev.name){
  if(typeof SESS!=='undefined' && SESS && (!SESS.id || SESS.id === ev.id)){
    if(SESS.userRenamed && SESS.id === ev.id){
      return;
    }
    SESS.name = ev.name;
    if(typeof updateLiveSessionName==='function') updateLiveSessionName(ev.name);
  }
  if(typeof renderSessions==='function') renderSessions();
  return;
}
const dimAgentMsg = () => {
  flow.querySelectorAll('.tl-agent-msg').forEach(el => el.classList.add('done'));
};

function buildStepNoteCard(kind, text, isRtl){
  const isTip = kind === 'tip';
  const raw = String(text || '').trim();
  const card = document.createElement('div');
  card.className = 'step-note-row ' + (isTip ? 'is-tip' : 'is-agent-note');
  card.setAttribute('dir', 'ltr');

  const head = document.createElement('div');
  head.className = 'step-note-head';

  const arrow = document.createElement('span');
  arrow.className = 'step-note-arrow';
  arrow.innerHTML = '<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 18 6-6-6-6"/></svg>';
  head.appendChild(arrow);

  const label = document.createElement('span');
  label.className = 'step-note-label';
  label.textContent = isTip ? "User's Tip" : "Agent's Note";
  head.appendChild(label);

  const full = document.createElement('div');
  full.className = 'step-note-full';
  // Match conversation bidi alignment per content instead of forcing LTR
  if(typeof fillBidi === 'function'){
    fillBidi(full, raw);
  } else {
    full.setAttribute('dir', isRtl ? 'rtl' : 'ltr');
    full.style.textAlign = isRtl ? 'right' : 'left';
    full.textContent = raw;
  }

  head.addEventListener('click', () => {
    card.classList.toggle('open');
  });

  card.appendChild(head);
  card.appendChild(full);
  return card;
}

if(ev.ev==='user_tip'){
  const tipText = (ev.text || '').trim();
  if(!tipText) return;
  if(ev.id && typeof SESSION_TIPS === 'object'){
    const tipSid = (typeof getCurrentQueueId === 'function') ? getCurrentQueueId() : '';
    const arr = SESSION_TIPS[tipSid];
    if(arr){
      const idx = arr.findIndex(t => t.id === ev.id);
      if(idx !== -1){
        arr.splice(idx, 1);
        if(typeof renderQueuedTray === 'function') renderQueuedTray();
      }
    }
  }
  const isRtl = (typeof paraIsRtl === 'function') ? paraIsRtl(tipText) : /[\u0600-\u06FF]/.test(tipText);
  const target = (typeof getToolTargetContainer === 'function' && fwb) ? getToolTargetContainer(fwb) : fwb;
  if(target){
    // Deduplicate on live/reload if the exact tip id was already appended
    if(ev.id && target.querySelector(`[data-tip-id="${CSS.escape(String(ev.id))}"]`)) return;
    const card = buildStepNoteCard('tip', tipText, isRtl);
    if(ev.id) card.dataset.tipId = String(ev.id);
    target.appendChild(card);
    if(wrap) wrap.classList.add('has-children');
    if(isLive) if(isCurrentView) scrollChat();
  }
  return;
}

if(ev.ev==='agent_message'){
  const msgText = (ev.text || '').trim();
  if(!msgText) return;

  const isRtl = (typeof paraIsRtl === 'function') ? paraIsRtl(msgText) : /[\u0600-\u06FF]/.test(msgText);
  const dirAttr = isRtl ? 'dir="rtl"' : 'dir="ltr"';
  const dirStyle = isRtl ? 'direction:rtl;text-align:right;' : 'direction:ltr;text-align:left;';

  // Check if identical message is already active in bubble
  const existingPre = a.querySelector('.agent-pre-msg');
  if(existingPre && existingPre.dataset.rawText === msgText){
    return;
  }

  // Always record every interim message as a collapsible `agent note` card inside the steps timeline
  // (works identically both live and on session reload, keeping earlier interim notes readable).
  const noteTarget = (typeof getToolTargetContainer === 'function' && fwb) ? getToolTargetContainer(fwb) : fwb;
  if(noteTarget){
    const noteCard = buildStepNoteCard('agent-note', msgText, isRtl);
    noteTarget.appendChild(noteCard);
    if(wrap) wrap.classList.add('has-children');
  }

  // In the chat view (outside/below collapse): show the active message prominently, full color
  if(isLive){
    let pre = existingPre;
    if(!pre){
      pre = document.createElement('div');
      pre.className = 'agent-pre-msg txt';
      pre.style.marginTop = '0.55rem';
      pre.style.marginBottom = '0.45rem';
      pre.style.padding = '0';
      pre.style.background = 'none';
      pre.style.border = 'none';
      pre.style.fontSize = '0.92rem';
      pre.style.fontWeight = 'normal';
      pre.style.lineHeight = '1.6';
      pre.style.animation = 'fadeIn 0.2s ease-out';

      const dots = a.querySelector('.dots');
      if(dots) a.insertBefore(pre, dots);
      else a.appendChild(pre);
    }
    pre.dataset.rawText = msgText;
    pre.classList.remove('done');
    pre.setAttribute('dir', isRtl ? 'rtl' : 'ltr');
    pre.style.direction = isRtl ? 'rtl' : 'ltr';
    pre.style.textAlign = isRtl ? 'right' : 'left';
    pre.style.unicodeBidi = 'isolate';
    pre.style.color = 'var(--text)';
    pre.style.fontWeight = 'normal';
    pre.style.opacity = '1';
    pre.innerHTML = '';
    renderMd(pre, fmtList(msgText), true);
    if(pre.querySelector('.flow-rtl')){
      a.classList.add('has-rtl');
      pre.classList.add('has-rtl');
    }
    if(isCurrentView) scrollChat();
  }
  return;
}
if(ev.ev==='agent_message_clear'){
  const pre = a.querySelector('.agent-pre-msg');
  if(pre) pre.remove();
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='access_ask'){
  // Ignore stale/replayed access_ask events from history (older than 28s)
  const evTs = Number(ev.ts || 0);
  const isFreshAsk = !evTs || (Date.now() - evTs) < 28000;
  if(!isLive || !isFreshAsk) return;
  const askSid = bubbleSid || (typeof SESS !== 'undefined' && SESS ? SESS.id : '');
  if(askSid && typeof PENDING_ACCESS_ASKS === 'object'){
    PENDING_ACCESS_ASKS[askSid] = Object.assign({}, ev, {
      session_id: askSid,
      expiresAt: Date.now() + ((Number(ev.timeout_sec) || 30) * 1000)
    });
  }
  if(isUiLive) showAccessAsk(ev);
  return;
}
if(ev.ev==='access_reply'){
  const askSid = bubbleSid || (typeof SESS !== 'undefined' && SESS ? SESS.id : '');
  if(askSid && typeof PENDING_ACCESS_ASKS === 'object'){
    delete PENDING_ACCESS_ASKS[askSid];
  }
  if(isUiLive) hideAccessBanner();
  return;
}
if(ev.ev==='access_blocked'){
  const askSid = bubbleSid || (typeof SESS !== 'undefined' && SESS ? SESS.id : '');
  if(askSid && typeof PENDING_ACCESS_ASKS === 'object'){
    delete PENDING_ACCESS_ASKS[askSid];
  }
  if(isUiLive) hideAccessBanner();
  return;
}
if(ev.ev==='capability_ask'){if(isUiLive) showCapabilityAsk(ev);return;}
if(ev.ev==='capability_reply'){
  if(isUiLive) hideCapabilityBanner();
  if(ev.status === 'enabled'){
    if(ev.capability === 'web_search' || !ev.capability){
      const ws = document.getElementById('webSearchEnabled');
      if(ws) ws.checked = true;
    }
    if(ev.capability === 'browser_automation'){
      const ba = document.getElementById('browserAutomationToggle');
      if(ba) ba.checked = true;
    }
  }
  return;
}
if(ev.ev==='title_generating'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const lbl=a.querySelector('.label');
if(lbl)lbl.textContent='Decia • '+tUi('Generating title');
setDotsStatus(a, tUi('Generating title…'));
agentDots(a, true);
if(isUiLive) setSendWorking(true);
return;
}
if(ev.ev==='planning_start'){
a._isDualMode = (ev.mode === 'dual_orchestrator');
const isFa=document.body.getAttribute('data-lang')==='fa';
const lbl=a.querySelector('.label');
if(lbl)lbl.textContent=formatEngineLabel(ev.engine)+' • '+tUi('Working');
setDotsStatus(a, tUi('Working…'));
agentDots(a, true);
if(isUiLive) setSendWorking(true);
return;
}
if(ev.ev==='llm_phase'){
const phase=ev.phase||'working';
const lbl=a.querySelector('.label');
const eng=(lbl&&lbl.textContent.includes('•'))?lbl.textContent.split('•')[0].trim():'AI';
if(phase==='thinking'){
  if(lbl)lbl.textContent=eng+' • '+tUi('Thinking');
  setDotsStatus(a, STATUS_SVG_BRAIN + tUi('Thinking…'));
}else if(phase==='typing'){
  if(lbl)lbl.textContent=eng+' • '+tUi('Typing');
  setDotsStatus(a, STATUS_SVG_WRITE + tUi('Typing…'));
}else if(phase==='decision'){
  if(lbl)lbl.textContent=eng+' • Decision';
  setDotsStatus(a, tUi('Consulting Decision…'));
}else if(phase==='advisor'){
  if(lbl)lbl.textContent=eng+' • Advisor';
  setDotsStatus(a, tUi('Consulting Advisor…'));
}else{
  if(lbl)lbl.textContent=eng+' • '+tUi('Working');
  setDotsStatus(a, tUi('Working…'));
}
agentDots(a, true);
return;
}
if(ev.ev==='route'){
let lbl=formatEngineLabel(ev.engine);
if(ev.action&&ev.action!=='chat')lbl+=' • '+ev.action;
a.querySelector('.label').textContent=lbl;
if(ev.action && (ev.action.startsWith('browser_') || ev.action.includes('browser'))){
  triggerBrowserSmartSwitchIfEligible(isLive);
}
return;
}
if(ev.ev==='preclear_preview'){
dimAgentMsg();
/* the planned call BEFORE it runs: a NORMAL collapse card (identical styling
   to a regular tool call, with its planned args visible), plus unified action
   verifying status and skip button in dots */
let pv=flow.querySelector('.tcall.preview');
if(!pv){
const targetContainer = getToolTargetContainer();
targetContainer.insertAdjacentHTML('beforeend',tcallHtml(ev.tool||'tool',ev.args||[]));
pv=targetContainer.lastElementChild;
const parentStep = targetContainer.closest ? targetContainer.closest('.step-wrap') : null;
if(parentStep) {
  parentStep.classList.add('has-children','has-tcall');
  parentStep.classList.remove('open');
  const sh = parentStep.querySelector('.step-wrap-head');
  if(sh) sh.style.display = 'none';
}
pv.classList.add('open','preview','has-children');
if(wrap) wrap.classList.add('has-children');
const dd=pv.querySelector('.tcall-detail');
if(dd){dd.textContent='planned args:\n'+(ev.args||[]).map((x,i)=>('  ['+i+'] '+(x===''?'(empty)':x))).join('\n');}
if(isCurrentView) scrollChat();
}
agentDots(a,true);
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, tUi('Verifying action…'));
const dots=a.querySelector('.dots');
if(dots){
  const vb=dots.querySelector('.skip-btn');
  if(vb){
    vb.style.display='inline-block';
    vb.classList.remove('done');
    vb.onclick=()=>{
      if(vb.classList.contains('done'))return;
      vb.classList.add('done');
      setDotsStatus(a, tUi('Skipped — executing as previewed…'));
      const curRun=(SESS.id&&SESS_RUNS[SESS.id])||(ACTIVE_RUN&&ACTIVE_RUN.sid===SESS.id?ACTIVE_RUN:null);
      if(curRun&&curRun.id){
        fetch('/api/agent/skip_preclear',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({run_id:curRun.id})}).catch(()=>{});
      }
    };
  }
}
return;
}
if(ev.ev==='preclear_skip'){
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, tUi('Skipped — executing as previewed…'));
const dots=a.querySelector('.dots');
if(dots){
  const vb=dots.querySelector('.skip-btn');
  if(vb) vb.classList.add('done');
}
agentDots(a,true);return;
}
if(ev.ev==='ping'){
agentDots(a,true);
if(isUiLive) setSendWorking(true);
return;
}
if(ev.ev==='expert_chunk'){
if(isUiLive) setSendWorking(true);
const isFa=document.body.getAttribute('data-lang')==='fa';
const kb=(ev.chars/1024).toFixed(1);
const lines = ev.lines || 0;
let statusStr;
if(lines <= 0){
  statusStr = STATUS_SVG_BRAIN + tUi('Analyzing architecture & reasoning code structure…');
} else {
  statusStr = STATUS_SVG_WRITE + tUi('Writing code: {lines} lines ({kb} KB)…', { lines, kb });
}
setDotsStatus(a,statusStr);
const tc=getActiveTcall();
if(tc){
let el=tc.querySelector('.tl.expert');
if(!el){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl expert live"><span class="tl-badge fix">Expert</span> <span class="exp-status">'+statusStr+'</span><div class="exp-preview"></div></div>');
el=tc.querySelector('.tl.expert');
}else{
el.classList.add('live');
const st=el.querySelector('.exp-status');
if(st){
  if(typeof statusStr==='string' && statusStr.includes('<svg')){
    st.innerHTML=statusStr;
  }else{
    st.textContent=statusStr;
  }
}
const pr=el.querySelector('.exp-preview');
if(pr&&ev.preview){pr.textContent=ev.preview;}
}
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='expert_done'){
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, STATUS_SVG_CHECK + tUi('Code applied to file ({lines} lines)', { lines: ev.lines }));
const tc=getActiveTcall();
if(tc){
let el=tc.querySelector('.tl.expert');
if(el){
el.classList.remove('live');
el.classList.add('ok');
const kb=(ev.chars/1024).toFixed(1);
el.innerHTML='<span class="tl-badge fix">Expert</span> ' + STATUS_SVG_CHECK + ' ' + tUi('Code successfully applied to file ({lines} lines, {kb} KB)', { lines: ev.lines, kb });
}
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='expert_start'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const initStatus = STATUS_SVG_BRAIN + tUi('Analyzing architecture & reasoning code structure…');
setDotsStatus(a,initStatus);
if(isUiLive) setSendWorking(true);
const tc=getActiveTcall();
if(tc){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl expert live"><span class="tl-badge fix">Expert</span> <span class="exp-status">'+initStatus+'</span><div class="exp-preview"></div></div>');
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='expert_thinking'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const thinkStatus = STATUS_SVG_BRAIN + tUi('Reasoning & designing code logic…');
setDotsStatus(a, thinkStatus);
if(isUiLive) setSendWorking(true);
const tc=getActiveTcall();
if(tc){
let el=tc.querySelector('.tl.expert');
if(el){
const st=el.querySelector('.exp-status');
if(st){
  if(typeof thinkStatus==='string' && thinkStatus.includes('<svg')){
    st.innerHTML=thinkStatus;
  }else{
    st.textContent=thinkStatus;
  }
}
}
}
return;
}
if(ev.ev==='expert_step'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const stepLabel = ev.max_steps ? (ev.step + '/' + ev.max_steps) : ('' + ev.step);
setDotsStatus(a,tUi('Substep {step}…',{step:stepLabel}));
if(isUiLive) setSendWorking(true);
const tc=getActiveTcall();
if(tc){
let el=tc.querySelector('.tl.expert');
if(!el){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl expert"><span class="tl-badge fix">Expert</span> step '+stepLabel+'…</div>');
}else{
el.innerHTML='<span class="tl-badge fix">Expert</span> step '+stepLabel+'…';
}
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='expert_loop_detected'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const msg=tUi('Loop detector: stalled cycle halted to preserve tokens');
setDotsStatus(a,msg);
const tc=getActiveTcall();
if(tc){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl" style="color:var(--text-muted);font-size:11px"><span class="tl-badge fix" style="background:#f59e0b;color:#000">LoopGuard</span> '+msg+'</div>');
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='batch_step_start'){
dimAgentMsg();
const tc = getActiveTcall();
if(tc){
  const toolDisp = canonicalToolDisplayName(ev.tool || 'tool');
  if(!Array.isArray(tc._batchTools)) tc._batchTools = [];
  if(toolDisp && !tc._batchTools.includes(toolDisp)){
    tc._batchTools.push(toolDisp);
  }
  const parentArgs = tc.querySelector(':scope > .tcall-head > .tcall-args');
  if(parentArgs){
    parentArgs.textContent = tc._batchTools.join(', ');
    parentArgs.title = tc._batchTools.join(', ');
  }
  const trail = tc.querySelector(':scope > .tcall-trail') || tc;
  let wrap = trail.querySelector('.batch-children');
  if(!wrap){
    wrap = document.createElement('div');
    wrap.className = 'batch-children';
    trail.appendChild(wrap);
  }
  const argArr = Array.isArray(ev.args) ? ev.args.map(x => String(x)) : [];
  const temp = document.createElement('div');
  temp.innerHTML = tcallHtml(ev.tool || 'tool', argArr, 'working');
  const child = temp.firstElementChild;
  if(child){
    child.classList.add('batch-child');
    child.setAttribute('data-idx', String(ev.index || ''));
    const dd = child.querySelector('.tcall-detail');
    const argsFull = argArr.map(x => String(x)).join('\n');
    if(dd && argsFull){
      const box = document.createElement('div');
      box.className = 'tc-io tc-in';
      box.innerHTML = '<span class="tc-io-glyph">›</span><div class="tc-io-body"></div>';
      box.querySelector('.tc-io-body').textContent = argsFull;
      dd.appendChild(box);
    }
    wrap.appendChild(child);
    a._activeBatchChild = child;
  }
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='batch_step_done'){
const tc = getActiveTcall();
if(tc){
  const child = tc.querySelector('.batch-child[data-idx="'+String(ev.index || '')+'"]') || a._activeBatchChild;
  if(child){
    const nm = child.querySelector('.tcall-name');
    if(nm){
      nm.classList.remove('done','bad');
      nm.classList.add(ev.ok ? 'done' : 'bad');
    }
    const badge = child.querySelector('.tcall-badge.working');
    if(badge) badge.remove();
    const outStr = ev.out ? String(ev.out) : '';
    const dd = child.querySelector('.tcall-detail');
    if(dd && outStr){
      const box = document.createElement('div');
      box.className = 'tc-io ' + (ev.ok ? 'tc-out' : 'tc-err');
      box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
      box.querySelector('.tc-io-body').textContent = outStr;
      dd.appendChild(box);
    }
    const trail = child.querySelector('.tcall-trail');
    if(trail){
      const first = (ev.ok ? 'done: ' : 'failed: ') + (outStr.split('\n')[0] || '');
      trail.insertAdjacentHTML('beforeend', '<div class="tl ' + (ev.ok ? 'ok' : 'err') + '">' + escapeHtml(first).slice(0, 84) + '</div>');
    }
    if(!ev.ok) child.classList.add('open');
  }
}
a._activeBatchChild = null;
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='cmd_start'){
dimAgentMsg();
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a,tUi('Running: ')+ev.command);
if(isUiLive) setSendWorking(true);
activateTerminalDot(true);
recordTerminalStart(ev);
const tc = getActiveTcall();
const bc = a._activeBatchChild || null;
const btnHtml =
  '<button type="button" class="term-open-pill-btn" style="flex:0 0 auto;margin-inline-start:auto;font-size:0.68rem;padding:1px 6px;cursor:pointer;" onclick="event.stopPropagation();openTerminalDrawer(\''+escapeHtml(ev.proc_id)+'\')">'+
  '<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg> '+
  tUi('Terminal')+
  '</button>';
if(bc){
  const thead = bc.querySelector('.tcall-head');
  if(thead && !thead.querySelector('.term-open-pill-btn')){
    thead.insertAdjacentHTML('beforeend', btnHtml);
  } else if(thead && thead.querySelector('.term-open-pill-btn')){
    thead.querySelector('.term-open-pill-btn').setAttribute('onclick', 'event.stopPropagation();openTerminalDrawer(\''+escapeHtml(ev.proc_id)+'\')');
  }
} else if(tc){
  const thead = tc.querySelector('.tcall-head');
  if(thead && !thead.querySelector('.term-open-pill-btn')){
    thead.insertAdjacentHTML('beforeend', btnHtml);
  } else if(thead && thead.querySelector('.term-open-pill-btn')){
    thead.querySelector('.term-open-pill-btn').setAttribute('onclick', 'event.stopPropagation();openTerminalDrawer(\''+escapeHtml(ev.proc_id)+'\')');
  }

  let el=tc.querySelector('.tl.cmd-live[data-proc="'+ev.proc_id+'"]');
  if(!el){
    tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend',
      '<div class="tl cmd-live live" data-proc="'+escapeHtml(ev.proc_id)+'" style="margin-top:3px;max-width:100%;display:inline-flex;align-items:center;gap:8px;flex-wrap:nowrap;min-width:0;">'+
      '<span class="tl-badge fix" style="flex:0 0 auto;white-space:nowrap;">'+escapeHtml(ev.shell || 'CMD')+'</span>'+
      '<code style="font-family:monospace;font-size:0.78rem;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;min-width:0;flex:0 1 auto;" title="'+escapeHtml(ev.command)+'">'+escapeHtml(ev.command)+'</code>'+
      '</div>'
    );
  }
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='cmd_stdout'){
const evKey = ev.ts ? (ev.proc_id + '_' + ev.ts + '_' + (ev.text || '')) : (ev.proc_id + '_' + (ev.stream || '') + '_' + (ev.text || ''));
recordTerminalOutput(ev.proc_id, ev.stream, ev.text, evKey);
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='cmd_backgrounded'){
const isFa=document.body.getAttribute('data-lang')==='fa';
recordTerminalBackgrounded(ev.proc_id, ev.message);
setDotsStatus(a,tUi('Process running in background…'));
const tc = flow.querySelector('.tl.cmd-live[data-proc="'+ev.proc_id+'"]')?.closest('.tcall') || getActiveTcall();
if(tc){
const el=tc.querySelector('.tl.cmd-live[data-proc="'+ev.proc_id+'"]');
if(el){
el.classList.remove('live');
el.classList.add('bg-running');
}
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='cmd_end'){
const isFa=document.body.getAttribute('data-lang')==='fa';
recordTerminalEnd(ev.proc_id, ev.status, ev.exit_code);
const ok=(ev.status==='completed' && ev.exit_code===0);
setDotsStatus(a,ok?tUi('Finished'):tUi('Command failed'));
const tc = flow.querySelector('.tl.cmd-live[data-proc="'+ev.proc_id+'"]')?.closest('.tcall') || getActiveTcall();
if(tc){
const el=tc.querySelector('.tl.cmd-live[data-proc="'+ev.proc_id+'"]');
if(el){
el.classList.remove('live');
el.classList.add(ok?'ok':'err');
}
}
checkActiveProcessesAndUpdateDot();
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='tool_start'){
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, getActionHumanTitle(ev.tool));
const dots=a.querySelector('.dots');
if(dots){const sb=dots.querySelector('.skip-btn');if(sb)sb.style.display='none';}
if(isUiLive) setSendWorking(true);
if(ev.tool && ev.tool.startsWith('browser_')){
  triggerBrowserSmartSwitchIfEligible(isLive);
}
const targetContainer = getToolTargetContainer();
targetContainer.insertAdjacentHTML('beforeend',tcallHtml(ev.tool||'tool',ev.args||[]));
const parentStep = targetContainer.closest ? targetContainer.closest('.step-wrap') : null;
if(parentStep) {
  parentStep.classList.add('has-children','has-tcall');
  parentStep.classList.remove('open');
  const sh = parentStep.querySelector('.step-wrap-head');
  if(sh) sh.style.display = 'none';
}
const tc=targetContainer.lastElementChild;
tc.classList.add('open','working','has-children');
if(wrap) wrap.classList.add('has-children');
if(ev.tool && ev.tool.startsWith('browser_')){
  const thead = tc.querySelector('.tcall-head');
  if(thead && !thead.querySelector('.browser-live-pill-btn')){
    thead.insertAdjacentHTML('beforeend',
      '<button type="button" class="term-open-pill-btn browser-live-pill-btn" style="flex:0 0 auto;margin-inline-start:auto;font-size:0.68rem;padding:1px 6px;cursor:pointer;" onclick="event.stopPropagation();if(typeof switchRightTab===\'function\')switchRightTab(\'browser\');">' +
      '<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" style="vertical-align:-1px;margin-right:3px;"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>' +
      tUi('Live Browser') +
      '</button>'
    );
  }
}
const dd=tc.querySelector('.tcall-detail');
if(dd){
  dd.innerHTML = '';
  const isEditTool = (ev.tool === 'edit_file' || ev.tool === 'create_file' || ev.tool === 'write_file');
  const inTxt = isEditTool
    ? ((ev.args && ev.args[0]) ? String(ev.args[0]) : '')
    : (ev.args||[]).map((x,i)=>((ev.args||[]).length>1 ? '['+i+'] ' : '')+(x===''?'(empty)':x)).join('\n');
  if(inTxt){
    const box = document.createElement('div');
    box.className = 'tc-io tc-in';
    box.innerHTML = '<span class="tc-io-glyph">›</span><div class="tc-io-body"></div>';
    box.querySelector('.tc-io-body').textContent = inTxt;
    dd.appendChild(box);
  }
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='step'){
const isFa=document.body.getAttribute('data-lang')==='fa';
if(ev.text && (ev.text.startsWith('browser_') || ev.text.startsWith('browser '))){
  triggerBrowserSmartSwitchIfEligible(isLive);
}
if(ev.total_steps && ev.total_steps > 0 && ev.step_index){
  setDotsStatus(a,tUi('Working on step ')+ev.step_index+tUi('/')+ev.total_steps+'…');
} else {
  setDotsStatus(a, tUi('Working on step…'));
}
const dotsStep=a.querySelector('.dots');
if(dotsStep){const sb=dotsStep.querySelector('.skip-btn');if(sb)sb.style.display='none';}
if(isUiLive) setSendWorking(true);
flow.querySelectorAll('.step-wrap.open').forEach(s=>s.classList.remove('open'));
flow.querySelectorAll('.tcall.working').forEach(t=>t.classList.remove('open','working'));
const rawStepText = (ev.text || '').trim();
let stepTool = '';
let stepRest = rawStepText;
const firstSpace = rawStepText.indexOf(' ');
if(firstSpace !== -1){
  stepTool = rawStepText.slice(0, firstSpace).trim();
  stepRest = rawStepText.slice(firstSpace + 1).trim();
} else {
  stepTool = rawStepText;
  stepRest = '';
}
stepTool = canonicalToolDisplayName(stepTool);
const toolHtml = stepTool ? '<span class="step-tool-name">'+escapeHtml(stepTool)+'</span>' : '';
const restHtml = stepRest ? '<span class="step-text">'+escapeHtml(stepRest)+'</span>' : '';
const stepTarget = getStepTarget();
stepTarget.insertAdjacentHTML('beforeend',
'<div class="step-wrap"'+(ev.step_index ? ' data-step="'+ev.step_index+'"' : '')+'>'+
'<div class="step-wrap-head"><span class="step-wrap-arrow"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 18 6-6-6-6"/></svg></span>'+toolHtml+restHtml+'</div>'+
'<div class="step-wrap-body"></div>'+
'</div>');
if(wrap) wrap.classList.add('has-children');
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='attempt'){
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, getActionHumanTitle(ev.tool||'tool'));
if(isLive && fwb){
  fwb.querySelectorAll('.tcall.working').forEach(oldTc=>{
    oldTc.classList.remove('working','open');
    const oldBadge = oldTc.querySelector('.tcall-head .tcall-badge');
    if(oldBadge && oldBadge.classList.contains('working')){
      oldBadge.classList.remove('working');
      oldBadge.classList.add('done');
      oldBadge.textContent = tUi('done');
    }
  });
}
const dotsAtt=a.querySelector('.dots');
if(dotsAtt){const sb=dotsAtt.querySelector('.skip-btn');if(sb)sb.style.display='none';}
if(ev.tool && ev.tool.startsWith('browser_')){
  triggerBrowserSmartSwitchIfEligible(isLive);
}
/* the previous attempt's work is over (done or failed) — its fold closes,
   the new attempt opens BELOW and stays open until ITS own work ends */
const prev=flow.querySelector('.tcall.working');
if(prev)prev.classList.remove('open','working');
/* a preclear preview card becomes THE attempt card — the planned call simply
   starts running (args refreshed in case the LLM corrected the parameters) */
const pv=flow.querySelector('.tcall.preview');
if(pv){
pv.classList.remove('preview');
pv.classList.add('open','working');
const parentStep = pv.closest ? pv.closest('.step-wrap') : null;
if(parentStep) {
  parentStep.classList.add('has-children','has-tcall');
  parentStep.classList.remove('open');
  const sh = parentStep.querySelector('.step-wrap-head');
  if(sh) sh.style.display = 'none';
}
pv.classList.add('has-children');
if(wrap) wrap.classList.add('has-children');
const pa = pv.querySelector('.tcall-args');
if(pa && canonicalToolDisplayName(ev.tool || '') !== 'batch'){
  pa.textContent=(ev.args||[]).map(s=>formatToolArgShort(ev.tool, s)).filter(Boolean).join(' · ')||'…';
}
const dd=pv.querySelector('.tcall-detail');
if(dd){dd.textContent='args:\n'+(ev.args||[]).map((x,i)=>('  ['+i+'] '+(x===''?'(empty)':x))).join('\n');}
if(isCurrentView) scrollChat();return;
}
const targetContainer = getToolTargetContainer();
targetContainer.insertAdjacentHTML('beforeend',tcallHtml(ev.tool||'tool',ev.args||[]));
const parentStep = targetContainer.closest ? targetContainer.closest('.step-wrap') : null;
if(parentStep) {
  parentStep.classList.add('has-children','has-tcall');
  parentStep.classList.remove('open');
  const sh = parentStep.querySelector('.step-wrap-head');
  if(sh) sh.style.display = 'none';
}
const tc=targetContainer.lastElementChild;
tc.classList.add('open','working','has-children');
if(wrap) wrap.classList.add('has-children');
if(ev.tool && ev.tool.startsWith('browser_')){
  const thead = tc.querySelector('.tcall-head');
  if(thead && !thead.querySelector('.browser-live-pill-btn')){
    thead.insertAdjacentHTML('beforeend',
      '<button type="button" class="term-open-pill-btn browser-live-pill-btn" style="flex:0 0 auto;margin-inline-start:auto;font-size:0.68rem;padding:1px 6px;cursor:pointer;" onclick="event.stopPropagation();if(typeof switchRightTab===\'function\')switchRightTab(\'browser\');">' +
      '<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" style="vertical-align:-1px;margin-right:3px;"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>' +
      tUi('Live Browser') +
      '</button>'
    );
  }
}
const dd=tc.querySelector('.tcall-detail');
if(dd){
  dd.innerHTML = '';
  const isEditTool = (ev.tool === 'edit_file' || ev.tool === 'create_file' || ev.tool === 'write_file');
  const inTxt = isEditTool
    ? ((ev.args && ev.args[0]) ? String(ev.args[0]) : '')
    : (ev.args||[]).map((x,i)=>((ev.args||[]).length>1 ? '['+i+'] ' : '')+(x===''?'(empty)':x)).join('\n');
  if(inTxt){
    const box = document.createElement('div');
    box.className = 'tc-io tc-in';
    box.innerHTML = '<span class="tc-io-glyph">›</span><div class="tc-io-body"></div>';
    box.querySelector('.tc-io-body').textContent = inTxt;
    dd.appendChild(box);
  }
}
if(isCurrentView) scrollChat();return;
}
if(ev.ev==='result'){
if(isLive && typeof fetchBrowserState === 'function') fetchBrowserState(true);
const activeSubtaskPre = (a._isDualMode && fwb) ? fwb.querySelector('.subtask-group.active') : null;
const stepScopePre = activeSubtaskPre ? activeSubtaskPre.querySelector('.subtask-group-body') : (fwb || flow);
let activeStepPre = null;
if(stepScopePre){
  const stepsPre = stepScopePre.querySelectorAll('.step-wrap');
  if(stepsPre.length > 0) activeStepPre = stepsPre[stepsPre.length - 1];
}
if(!activeStepPre) activeStepPre = flow.querySelector('.step-wrap.open');
const activeStepHasTcall = activeStepPre ? Boolean(activeStepPre.querySelector('.tcall')) : true;
const tc = activeStepHasTcall ? getActiveTcall() : null;
if(!tc && activeStepPre){
  const out = (ev.out || '');
  const sbody = activeStepPre.querySelector('.step-wrap-body');
  if(sbody && out){
    const dmStep = ev.ok && out.match(/(?:edited|created)\s+'([^']+?)'\s+\((?:new file,\s*)?\+(\d+)(?:\s*-(\d+))?,\s*diff_id:([a-zA-Z0-9_-]+)\)/);
    if(dmStep){
      const addN = parseInt(dmStep[2], 10) || 0;
      const remN = parseInt(dmStep[3], 10) || 0;
      const box = document.createElement('div');
      box.className = 'tc-io tc-out';
      box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
      box.querySelector('.tc-io-body').textContent = 'diff_id: ' + dmStep[4] + '  (+' + addN + ' / -' + remN + ' lines)';
      sbody.appendChild(box);
      const shead = activeStepPre.querySelector('.step-wrap-head');
      if(shead && !shead.querySelector('.diff-open-pill-btn')){
        shead.insertAdjacentHTML('beforeend',
          '<button type="button" class="term-open-pill-btn diff-open-pill-btn" style="flex:0 0 auto;margin-inline-start:auto;font-size:0.68rem;padding:1px 6px;cursor:pointer;" onclick="event.stopPropagation();openDiffModal(\''+escapeHtml(dmStep[4])+'\')">'+
          '<span lang-en>View diff</span><span lang-fa>مشاهده تغییرات</span></button>'
        );
      }
    } else {
      const outTxt = fmtList(out.split('\n').slice(0, 8).join('\n'));
      if(outTxt){
        const box = document.createElement('div');
        box.className = 'tc-io ' + (ev.ok ? 'tc-out' : 'tc-err');
        box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
        box.querySelector('.tc-io-body').textContent = outTxt;
        sbody.appendChild(box);
      }
    }
    activeStepPre.classList.add('has-children');
  }
}
if(tc){
tc.classList.remove('working','open');
const b=tc.querySelector('.tcall-head .tcall-badge');
if(b){
  b.remove();
}
tc.classList.add('has-children');
const out=(ev.out||'');
/* file-content outputs get the code box directly inside the fold */
const cm=ev.ok&&out.match(/^content of '([^']+?)'(?: \([^)]*shown\)|):\n?([\s\S]*)$/s);
const dd=tc.querySelector('.tcall-detail');
const dm=ev.ok&&out.match(/(?:edited|created)\s+'([^']+?)'\s+\((?:new file,\s*)?\+(\d+)(?:\s*-(\d+))?,\s*diff_id:([a-zA-Z0-9_-]+)\)/);
const nm=tc.querySelector('.tcall-name');
const toolKey=canonicalToolDisplayName(tc.getAttribute('data-tool')||(nm?nm.textContent:''));
const hideStepOut = ev.ok && (toolKey==='read' || toolKey==='find' || toolKey==='code_search');
if(dm){
  if(dd && !hideStepOut){
    const addN = parseInt(dm[2],10)||0;
    const remN = parseInt(dm[3],10)||0;
    const box = document.createElement('div');
    box.className = 'tc-io tc-out';
    box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
    box.querySelector('.tc-io-body').textContent = 'diff_id: ' + dm[4] + '  (+' + addN + ' / -' + remN + ' lines)';
    dd.appendChild(box);
  }
  const thead = tc.querySelector('.tcall-head');
  if(thead && !thead.querySelector('.diff-open-pill-btn')){
    thead.insertAdjacentHTML('beforeend',
      '<button type="button" class="term-open-pill-btn diff-open-pill-btn" style="flex:0 0 auto;margin-inline-start:auto;font-size:0.68rem;padding:1px 6px;cursor:pointer;" onclick="event.stopPropagation();openDiffModal(\''+escapeHtml(dm[4])+'\')">'+
      '<span lang-en>View diff</span><span lang-fa>مشاهده تغییرات</span></button>'
    );
  }
} else if(cm){
if(dd && !hideStepOut){
  const box = document.createElement('div');
  box.className = 'tc-io tc-out has-codebox';
  box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
  box.querySelector('.tc-io-body').appendChild(codeBox(cm[1],cm[2]));
  dd.appendChild(box);
}
const lm=out.match(/^content of '[^']+?' \(lines (\d+-\d+ of \d+)(?: shown)?\):/);
if(lm){
  const tArgs = tc.querySelector('.tcall-args');
  if(tArgs && !tArgs.textContent.includes('lines ') && !/\d+\.\.\d+/.test(tArgs.textContent)){
    tArgs.textContent = (tArgs.textContent ? tArgs.textContent + ' · ' : '') + 'lines ' + lm[1];
  }
}
}else if(dd && !hideStepOut){
const outTxt = fmtList(out.split('\n').slice(0,8).join('\n'));
if(outTxt){
  const box = document.createElement('div');
  box.className = 'tc-io ' + (ev.ok ? 'tc-out' : 'tc-err');
  box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
  box.querySelector('.tc-io-body').textContent = outTxt;
  dd.appendChild(box);
}
}
const first=(ev.ok?'done: '+(out.split('\n')[0]||''):'failed: '+out.split('\n')[0]);
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl '+(ev.ok?'ok':'err')+'">'+escapeHtml(first).slice(0,84)+'</div>');
if(nm){
  nm.classList.remove('done','bad');
  nm.classList.add(ev.ok?'done':'bad');
}
}
const activeSubtask = (a._isDualMode && fwb) ? fwb.querySelector('.subtask-group.active') : null;
const stepScope = activeSubtask ? activeSubtask.querySelector('.subtask-group-body') : (fwb || flow);
let activeStep = null;
if(stepScope){
  const steps = stepScope.querySelectorAll('.step-wrap');
  if(steps.length > 0) activeStep = steps[steps.length - 1];
}
if(!activeStep) activeStep = flow.querySelector('.step-wrap.open');
if(activeStep){
  const snm = activeStep.querySelector('.step-tool-name');
  if(snm){
    snm.classList.remove('done','bad');
    snm.classList.add(ev.ok ? 'done' : 'bad');
  }
  const lmStep = ev.ok && (ev.out||'').match(/^content of '[^']+?' \(lines (\d+-\d+ of \d+)(?: shown)?\):/);
  if(lmStep){
    const stxt = activeStep.querySelector('.step-text');
    if(stxt && !stxt.textContent.includes('lines ')){
      stxt.textContent += ' (lines ' + lmStep[1] + ')';
    }
  }
}
agentDots(a,true);return;
}
if(ev.ev==='verify'){
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, tUi('Verifying result…'));
const dotsV=a.querySelector('.dots');
if(dotsV){const sb=dotsV.querySelector('.skip-btn');if(sb)sb.style.display='none';}
agentDots(a,true);return;
}
if(ev.ev==='rethink'){
agentDots(a,true);return;
}
if(ev.ev==='fix'){
const tc=getActiveTcall();
if(tc){
const kind=(ev.kind==='already-exists')?'file exists':(ev.kind==='missing-target')?'target not found':'failure';
const n=(ev.cands||[]).length;
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl fix"><span class="tl-badge fix">Recovery</span> '+kind+', '+n+' candidate'+(n===1?'':'s')+' found…</div>');
}
agentDots(a,true);return;
}
if(ev.ev==='fixpick'){
const tc=getActiveTcall();
if(tc){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl fix ok"><span class="tl-badge fix">Fix</span> '+(ev.pick||'')+'</div>');
const dd=tc.querySelector('.tcall-detail');
if(dd && ev.pick){
  const box = document.createElement('div');
  box.className = 'tc-io tc-out';
  box.innerHTML = '<span class="tc-io-glyph">‹</span><div class="tc-io-body"></div>';
  box.querySelector('.tc-io-body').textContent = 'recovery: ' + ev.pick;
  dd.appendChild(box);
}
}
agentDots(a,true);return;
}
if(ev.ev==='gate'){
if(ev.result===undefined&&ev.conf!==undefined){
flow.insertAdjacentHTML('beforeend','<div class="tl tl-gate"><span class="tl-badge">Confidence</span> '+Math.round(ev.conf*100)+'% — below gate, double-checking…</div>');
}else{
const talk=ev.result==='just_talk';
flow.insertAdjacentHTML('beforeend','<div class="tl tl-gate '+(talk?'tl-ok2':'')+'"><span class="tl-badge">Routing</span> '+(talk?'just talk → chat mode':'confirmed → run')+'</div>');
}
agentDots(a,true);
return;
}
    if(ev.ev==='llm_opinion'){
      return;
    }
    if(ev.ev==='advisor_start'){
      const num=ev.use_num||1;
      const maxU=ev.max_uses||3;
      const mdl=escapeHtml(ev.model||'Advisor');
      setDotsStatus(a, tUi('Consulting Advisor ({num}/{max})…', { num, max: maxU }));
      agentDots(a, true);
      if(isUiLive) setSendWorking(true);
      const stepTarget = getStepTarget();
      stepTarget.insertAdjacentHTML('beforeend',
        '<div class="step-wrap step-advisor live" data-advisor-use="'+num+'">'+
        '<div class="step-wrap-head"><span class="step-wrap-arrow"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 18 6-6-6-6"/></svg></span>'+
        '<span class="step-tool-name">advisor</span>'+
        '<span class="step-text">'+mdl+' ('+num+'/'+maxU+')</span>'+
        '</div>'+
        '<div class="step-wrap-body"><div class="step-advisor-card"><div class="step-advisor-in" dir="auto" style="padding:6px 10px;font-size:0.78rem;color:var(--text-dim);border-bottom:1px solid var(--border, rgba(255,255,255,0.06));">'+escapeHtml(ev.question||'')+'</div><div class="step-advisor-out" dir="auto" style="padding:6px 10px;font-size:0.78rem;white-space:pre-wrap;line-height:1.55;"></div></div></div>'+
        '</div>'
      );
      if(wrap) wrap.classList.add('has-children');
      if(isCurrentView) scrollChat();
      return;
    }
    if(ev.ev==='advisor_done'){
      const num=ev.use_num||1;
      const maxU=ev.max_uses||3;
      const ok=ev.ok!==false;
      setDotsStatus(a, ok ? tUi('Advisor guidance received ✓') : tUi('Advisor consultation failed'));
      const sw=flow.querySelector('.step-wrap.step-advisor.live')||flow.querySelector('.step-wrap.step-advisor:last-of-type');
      if(sw){
        sw.classList.remove('live');
        const txtEl=sw.querySelector('.step-text');
        if(txtEl){
          txtEl.textContent=(ev.model||'Advisor')+' ('+num+'/'+maxU+')'+(ok?'':' — '+(ev.summary||'error').slice(0,80));
          if(!ok) txtEl.style.color='var(--err, #ef4444)';
        }
        const bodyEl=sw.querySelector('.step-advisor-out');
        if(bodyEl){
          bodyEl.textContent=ev.summary||(ok?'':'error');
          if(!ok) bodyEl.style.color='var(--err, #ef4444)';
        }
      }
      if(isCurrentView) scrollChat();
      return;
    }
if(ev.ev==='auto_heal_start'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  setDotsStatus(a, tUi('Auto-healing: verifying build ({cmd})…', { cmd: ev.command }));
  if(isUiLive) setSendWorking(true);
  flow.insertAdjacentHTML('beforeend',
    '<div class="tl tl-autoheal live" style="margin-top:3px;"><span class="tl-badge fix">Auto-Heal</span> ' +
    tUi('Verifying project build: {cmd}', { cmd: '<code>'+escapeHtml(ev.command||'')+'</code>' }) +
    '</div>'
  );
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='auto_heal_pass'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  setDotsStatus(a, tUi('Build clean & verified ✓'));
  const tc=flow.querySelector('.tl.tl-autoheal.live')||flow.querySelector('.tl.tl-autoheal:last-of-type');
  if(tc){
    tc.classList.remove('live');
    tc.classList.add('ok');
    tc.innerHTML = '<span class="tl-badge ok">Auto-Heal</span> ' + STATUS_SVG_CHECK + ' ' + tUi('Verification passed cleanly without errors.');
  }
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='auto_heal_fail'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  setDotsStatus(a, tUi('Build error detected, auto-repairing…'));
  const tc=flow.querySelector('.tl.tl-autoheal.live')||flow.querySelector('.tl.tl-autoheal:last-of-type');
  if(tc){
    tc.classList.remove('live');
    tc.classList.add('err');
    tc.innerHTML = '<span class="tl-badge err">Auto-Heal</span> ' + tUi('Build error detected: ') + '<span class="autoheal-err-snip" style="font-family:monospace;font-size:0.75rem;">' + escapeHtml((ev.error||'').slice(0, 100)) + '…</span>';
  }
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='auto_heal_attempt'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  const att = ev.attempt || 1;
  const maxAtt = ev.max_attempts || 3;
  setDotsStatus(a, tUi('Auto-healing attempt {att}/{max}…', { att, max: maxAtt }));
  flow.insertAdjacentHTML('beforeend',
    '<div class="tl tl-autoheal live" style="margin-top:3px;"><span class="tl-badge fix">Auto-Heal</span> ' +
    tUi('Attempt {att} fixing build error {target}…', { att, target: ev.target_file ? '<code>'+escapeHtml(ev.target_file)+'</code>' : '' }) +
    '</div>'
  );
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='auto_heal_resolved'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  setDotsStatus(a, tUi('Auto-heal resolved build error ✓'));
  const tc=flow.querySelector('.tl.tl-autoheal.live')||flow.querySelector('.tl.tl-autoheal:last-of-type');
  if(tc){
    tc.classList.remove('live');
    tc.classList.add('ok');
    tc.innerHTML = '<span class="tl-badge ok">Auto-Heal</span> ' + STATUS_SVG_CHECK + ' ' + tUi('Error resolved in attempt {att} — build verified.', { att: ev.attempt });
  }
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='auto_heal_exhausted'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  setDotsStatus(a, tUi('Auto-healing exhausted max attempts'));
  const tc=flow.querySelector('.tl.tl-autoheal.live')||flow.querySelector('.tl.tl-autoheal:last-of-type');
  if(tc){
    tc.classList.remove('live');
    tc.classList.add('err');
    tc.innerHTML = '<span class="tl-badge err">Auto-Heal</span> ' + tUi('Could not automatically resolve error after {att} attempts.', { att: ev.attempts });
  }
  if(isCurrentView) scrollChat();
  return;
}
if(ev.ev==='final'){
if(ev.paused){
  a._connPaused = true;
  if(ev.rate_limited){ a._rateLimited = true; }
  return;
}
if(ev.ok && typeof SESS !== 'undefined' && SESS && SESS.id){
  delete SESSION_LIMIT_ATTEMPTS[SESS.id];
}
const pre = a.querySelector('.agent-pre-msg');
if(pre){
  const lastMsg = pre.dataset.rawText;
  if(fwb && lastMsg){
    const activeGroup = fwb.querySelector('.subtask-group.active');
    if(activeGroup){
      activeGroup.classList.remove('active', 'open');
      const body = activeGroup.querySelector('.subtask-group-body');
      const hasToolSteps = body && Array.from(body.children).some(ch => !ch.classList.contains('subtask-msg'));
      if(hasToolSteps){
        let head = activeGroup.querySelector('.subtask-group-head');
        if(!head){
          head = document.createElement('div');
          head.className = 'subtask-group-head';
          activeGroup.insertBefore(head, activeGroup.firstChild);
        }
        const isFa = document.body.getAttribute('data-lang') === 'fa';
        const title = activeGroup.dataset.subtaskTitle || tUi('Sub-task');
        head.setAttribute('dir', 'ltr');
        head.style.direction = 'ltr';
        head.style.textAlign = 'left';
        head.innerHTML = '<span class="subtask-arrow">▶</span><svg class="subtask-circle-check" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" class="circle-path"/><path d="m9 12 2 2 4-4" class="check-path"/></svg><span class="subtask-title" title="' + escapeHtml(title) + '">' + escapeHtml(title) + '</span>';
        head.style.display = 'flex';

        let msgEl = body.querySelector('.subtask-msg');
        if(!msgEl){
          const lastIsRtl = (typeof paraIsRtl === 'function') ? paraIsRtl(lastMsg) : /[\u0600-\u06FF]/.test(lastMsg);
          msgEl = document.createElement('div');
          msgEl.className = 'subtask-msg';
          msgEl.setAttribute('dir', lastIsRtl ? 'rtl' : 'ltr');
          msgEl.style.cssText = lastIsRtl ? 'direction:rtl;text-align:right;' : 'direction:ltr;text-align:left;';
          msgEl.innerHTML = (typeof mdToHtml === 'function') ? mdToHtml(lastMsg) : escapeHtml(lastMsg);
          body.insertBefore(msgEl, body.firstChild);
        }
        if(wrap) wrap.classList.add('has-children');
      } else {
        activeGroup.remove();
      }
    }
  }
  pre.remove();
}
if(fwb){
  fwb.querySelectorAll('.subtask-group').forEach(g => markSubtaskCompleted(g));
  fwb.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
}
agentDots(a,false);
collapseAgentFlow(a, ev.duration_ms, ev.reply, ev.ok === false || ev.interrupted === true);
a.querySelectorAll('.tcall.working').forEach(tc=>{
  tc.classList.remove('working','open');
  const b = tc.querySelector('.tcall-head .tcall-badge');
  if(b && b.classList.contains('working')){ b.classList.remove('working'); b.classList.add('done'); }
});
a.querySelectorAll('.subtask-spinner').forEach(sp=>sp.remove());
a.querySelector('.label').textContent=formatEngineLabel(ev.engine)+' • '+(ev.action||'chat');
agentAppendReply(a,ev.reply||'—', true);
const turnDiffs = (ev.diffs && ev.diffs.length > 0) ? ev.diffs : (ev.diff ? [ev.diff] : (a._turn_diffs || []));
if(turnDiffs && turnDiffs.length > 0){
  renderDiffsComponent(a, turnDiffs);
}
if(ev.exported_files && ev.exported_files.length > 0){
  renderExportsComponent(a, ev.exported_files);
}
if(isUiLive){
  setSendWorking(false);
  updateSendWorkingUI();
}
sendDesktopNotification(ev.reply, false, ev.session_title, ev.duration_ms, bubbleSid || (typeof SESS !== 'undefined' && SESS ? SESS.id : ''));
}
}

/* ===== Agent Final Reply Footer (Timestamp + Copy / Speech TTS / Bookmark) ===== */
window._SESSION_BOOKMARKS = window._SESSION_BOOKMARKS || new Set();
window._TTS_BLOB_CACHE = window._TTS_BLOB_CACHE || new Map();
window._ACTIVE_TTS_AUDIO = null;
window._ACTIVE_TTS_BTN = null;

function _hasActiveSpeechModel(){
  return Boolean(window.AUDIO_STATE && String(window.AUDIO_STATE.speech_model || '').trim());
}

function _formatRelativeAgo(tsMs){
  const n = Number(tsMs || 0);
  if (!(n > 1000000000)) return '';
  const diffSec = Math.max(0, Math.floor((Date.now() - n) / 1000));
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if (diffSec < 60) return isFa ? 'همین الان' : 'just now';
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return isFa ? ('حدود ' + mins + ' دقیقه پیش') : (mins === 1 ? 'around 1m ago' : (mins + 'm ago'));
  const hours = Math.floor(mins / 60);
  if (hours < 24) return isFa ? ('حدود ' + hours + ' ساعت پیش') : (hours + 'h ago');
  const days = Math.floor(hours / 24);
  if (days < 30) return isFa ? ('حدود ' + days + ' روز پیش') : (days + 'd ago');
  const months = Math.floor(days / 30);
  if (months < 12) return isFa ? ('حدود ' + months + ' ماه پیش') : (months + 'month ago');
  const years = Math.floor(days / 365);
  return isFa ? ('حدود ' + years + ' سال پیش') : (years + 'y ago');
}

function _formatFooterDateTime(tsMs){
  const n = Number(tsMs || 0);
  const d = (n > 1000000000) ? new Date(n) : new Date();
  const two = x => String(x).padStart(2, '0');
  const abs = d.getFullYear() + '-' + two(d.getMonth() + 1) + '-' + two(d.getDate()) + ' ' + two(d.getHours()) + ':' + two(d.getMinutes());
  const rel = _formatRelativeAgo(d.getTime());
  return rel ? (abs + ' (' + rel + ')') : abs;
}

function updateAllAgentRelativeTimes(){
  document.querySelectorAll('#messages .agent-footer-time[data-ts-ms]').forEach(el => {
    const ts = Number(el.dataset.tsMs || 0);
    if (ts > 1000000000) el.textContent = _formatFooterDateTime(ts);
  });
}

if (!window._agentRelTimeTimer) {
  window._agentRelTimeTimer = setInterval(updateAllAgentRelativeTimes, 60000);
}

function _extractAgentPlainText(bubbleEl){
  const txt = bubbleEl ? bubbleEl.querySelector('.txt') : null;
  if (!txt) return '';
  return String(txt.innerText || txt.textContent || '').trim();
}

function _extractAgentSpeakableText(bubbleEl){
  const txt = bubbleEl ? bubbleEl.querySelector('.txt') : null;
  if (!txt) return '';
  const clone = txt.cloneNode(true);
  clone.querySelectorAll('.codebox, .md-table-wrap, .mcp-result-box, pre, table, svg, button').forEach(el => el.remove());
  let out = String(clone.innerText || clone.textContent || '');
  out = out
    .replace(/https?:\/\/\S+/g, '')
    .replace(/[#*_`~>|]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  return out;
}

const _AGENT_COPY_SVG = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
const _AGENT_CHECK_SVG = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>';
const _AGENT_SPEECH_SVG = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
const _AGENT_STOP_SVG = '<svg viewBox="0 0 24 24" width="13" height="13" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>';
const _AGENT_SPIN_SVG = '<svg class="subtask-spinner" viewBox="0 0 24 24" width="13" height="13"><circle cx="12" cy="12" r="10" fill="none" stroke="currentColor" stroke-width="2.5" stroke-dasharray="42" stroke-dashoffset="20"/></svg>';
const _AGENT_BM_SVG = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"/></svg>';

function _clearTtsWordHighlight(){
  if (window._TTS_HL_RAF) {
    cancelAnimationFrame(window._TTS_HL_RAF);
    window._TTS_HL_RAF = 0;
  }
  const st = window._TTS_HL_STATE;
  if (st && st.txtEl && typeof st.origHtml === 'string') {
    st.txtEl.innerHTML = st.origHtml;
  }
  window._TTS_HL_STATE = null;
}

function _prepareTtsWordHighlight(bubbleEl){
  _clearTtsWordHighlight();
  const txtEl = bubbleEl ? bubbleEl.querySelector('.txt') : null;
  if (!txtEl) return;
  const origHtml = txtEl.innerHTML;
  const skipSelector = '.codebox, .md-table-wrap, .mcp-result-box, pre, table, svg, button';
  const walker = document.createTreeWalker(txtEl, NodeFilter.SHOW_TEXT, {
    acceptNode(node){
      if (!node || !node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
      const p = node.parentElement;
      if (p && p.closest(skipSelector)) return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    }
  });
  const nodes = [];
  let n;
  while ((n = walker.nextNode())) nodes.push(n);
  const spans = [];
  const cumWeights = [];
  let totalW = 0;
  for (const textNode of nodes) {
    const raw = textNode.nodeValue || '';
    const parts = raw.split(/(\s+)/);
    const frag = document.createDocumentFragment();
    for (const part of parts) {
      if (!part) continue;
      if (/^\s+$/.test(part)) {
        frag.appendChild(document.createTextNode(part));
      } else {
        const sp = document.createElement('span');
        sp.className = 'tts-word';
        sp.textContent = part;
        frag.appendChild(sp);
        spans.push(sp);
        const cleanLen = part.replace(/[#*_`~>|]/g, '').length;
        let w = Math.max(1.2, cleanLen);
        if (/[.!?؟\n]$/.test(part)) w += 4.2;
        else if (/[,،;:]$/.test(part)) w += 2.2;
        totalW += w;
        cumWeights.push(totalW);
      }
    }
    if (textNode.parentNode) textNode.parentNode.replaceChild(frag, textNode);
  }
  if (!spans.length || totalW <= 0) {
    txtEl.innerHTML = origHtml;
    return;
  }
  window._TTS_HL_STATE = { txtEl, origHtml, spans, cumWeights, totalW, activeIdx: -1 };
}

function _tickTtsWordHighlight(){
  const audio = window._ACTIVE_TTS_AUDIO;
  const st = window._TTS_HL_STATE;
  if (!audio || !st || !st.spans.length) return;
  const dur = audio.duration;
  if (Number.isFinite(dur) && dur > 0) {
    const prog = Math.min(1, Math.max(0, audio.currentTime / dur));
    const target = prog * st.totalW;
    let lo = 0, hi = st.cumWeights.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (st.cumWeights[mid] < target) lo = mid + 1;
      else hi = mid;
    }
    if (lo !== st.activeIdx) {
      if (st.activeIdx >= 0 && st.spans[st.activeIdx]) {
        st.spans[st.activeIdx].classList.remove('is-speaking');
      }
      st.activeIdx = lo;
      if (st.spans[lo]) st.spans[lo].classList.add('is-speaking');
    }
  }
  window._TTS_HL_RAF = requestAnimationFrame(_tickTtsWordHighlight);
}

function _stopActiveTts(){
  _clearTtsWordHighlight();
  if (window._ACTIVE_TTS_AUDIO) {
    try { window._ACTIVE_TTS_AUDIO.pause(); window._ACTIVE_TTS_AUDIO.currentTime = 0; } catch (_) {}
    window._ACTIVE_TTS_AUDIO = null;
  }
  if (window._ACTIVE_TTS_BTN) {
    window._ACTIVE_TTS_BTN.classList.remove('is-playing', 'is-loading');
    window._ACTIVE_TTS_BTN.innerHTML = _AGENT_SPEECH_SVG;
    window._ACTIVE_TTS_BTN = null;
  }
}

function refreshAgentSpeechButtons(){
  const show = _hasActiveSpeechModel();
  document.querySelectorAll('.agent-act-btn.is-speech').forEach(btn => {
    btn.style.display = show ? '' : 'none';
  });
  if (!show) _stopActiveTts();
}

function refreshAgentBookmarkButtons(){
  const set = window._SESSION_BOOKMARKS || new Set();
  document.querySelectorAll('#messages .bubble.agent').forEach(b => {
    const mk = b.dataset.msgKey || '';
    const isBm = mk && set.has(mk);
    b.classList.toggle('is-bookmarked', !!isBm);
    const btn = b.querySelector('.agent-act-btn.is-bookmark');
    if (btn) btn.classList.toggle('is-bookmarked', !!isBm);
  });
  if (typeof railRender === 'function') railRender();
}

async function loadSessionBookmarks(sid){
  window._SESSION_BOOKMARKS = new Set();
  if (!sid) {
    refreshAgentBookmarkButtons();
    return;
  }
  try {
    const r = await fetch('/api/sessions/bookmarks?session_id=' + encodeURIComponent(sid), { cache: 'no-store' });
    if (r.ok) {
      const d = await r.json();
      if (d && Array.isArray(d.bookmarks)) {
        window._SESSION_BOOKMARKS = new Set(d.bookmarks.map(String));
      }
    }
  } catch (_) {}
  refreshAgentBookmarkButtons();
}

function ensureAgentFooter(a, rawText){
  if (!a || a.querySelector('.agent-reply-footer')) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const rawTs = a.dataset.t0 || a.dataset.ts || String(Date.now());
  a.dataset.msgKey = String(rawTs);
  a.dataset.rawReply = String(rawText || '');

  const isBm = window._SESSION_BOOKMARKS && window._SESSION_BOOKMARKS.has(String(rawTs));
  if (isBm) a.classList.add('is-bookmarked');

  const foot = document.createElement('div');
  foot.className = 'agent-reply-footer';

  const timeEl = document.createElement('span');
  timeEl.className = 'agent-footer-time';
  const tsMsNum = (Number(rawTs) > 1000000000) ? Number(rawTs) : Date.now();
  timeEl.dataset.tsMs = String(tsMsNum);
  timeEl.textContent = _formatFooterDateTime(tsMsNum);
  foot.appendChild(timeEl);

  const acts = document.createElement('div');
  acts.className = 'agent-footer-actions';

  // 1. Bookmark button (swapped with Copy per UX request)
  const bmBtn = document.createElement('button');
  bmBtn.type = 'button';
  bmBtn.className = 'agent-act-btn is-bookmark' + (isBm ? ' is-bookmarked' : '');
  bmBtn.title = isFa ? 'بوکمارک پیام' : 'Bookmark message';
  bmBtn.innerHTML = _AGENT_BM_SVG;
  bmBtn.onclick = async ev => {
    ev.stopPropagation();
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const mk = String(a.dataset.msgKey || '');
    if (!sid || !mk) return;
    const next = !window._SESSION_BOOKMARKS.has(mk);
    if (next) window._SESSION_BOOKMARKS.add(mk);
    else window._SESSION_BOOKMARKS.delete(mk);
    a.classList.toggle('is-bookmarked', next);
    bmBtn.classList.toggle('is-bookmarked', next);
    if (typeof railRender === 'function') railRender();
    if (typeof CHAT_SEARCH_STATE !== 'undefined' && CHAT_SEARCH_STATE.bookmarkOnly && typeof runChatSearch === 'function') {
      runChatSearch();
    }
    try {
      await fetch('/api/sessions/bookmark', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ session_id: sid, msg_key: mk, bookmarked: next }),
      });
    } catch (_) {}
  };
  acts.appendChild(bmBtn);

  // 2. Speech (TTS) button — visible ONLY when a Speech model is configured
  const spBtn = document.createElement('button');
  spBtn.type = 'button';
  spBtn.className = 'agent-act-btn is-speech';
  spBtn.title = isFa ? 'خواندن صوتی پاسخ' : 'Read response aloud';
  spBtn.innerHTML = _AGENT_SPEECH_SVG;
  spBtn.style.display = _hasActiveSpeechModel() ? '' : 'none';
  spBtn.onclick = async ev => {
    ev.stopPropagation();
    if (window._ACTIVE_TTS_BTN === spBtn) {
      _stopActiveTts();
      return;
    }
    _stopActiveTts();
    const speakText = _extractAgentSpeakableText(a);
    if (!speakText) {
      if (typeof showNativeNotify === 'function') {
        showNativeNotify(isFa ? 'متن قابل خواندن در این پاسخ وجود ندارد' : 'No readable text in this response');
      }
      return;
    }
    spBtn.classList.add('is-loading');
    spBtn.innerHTML = _AGENT_SPIN_SVG;
    const cacheKey = String((window.AUDIO_STATE && window.AUDIO_STATE.speech_model) || '') + '|' + speakText;
    try {
      let blobUrl = window._TTS_BLOB_CACHE.get(cacheKey);
      if (!blobUrl) {
        const resp = await fetch('/api/audio_models/speech_synthesize', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ text: speakText }),
        });
        if (!resp.ok) {
          let errTxt = 'Speech failed (' + resp.status + ')';
          try {
            const j = await resp.json();
            if (j && j.error) errTxt = j.error;
          } catch (_) {}
          throw new Error(errTxt);
        }
        const rawBlob = await resp.blob();
        const blob = (rawBlob.type && rawBlob.type.startsWith('audio/'))
          ? rawBlob
          : new Blob([rawBlob], { type: 'audio/mpeg' });
        blobUrl = URL.createObjectURL(blob);
        window._TTS_BLOB_CACHE.set(cacheKey, blobUrl);
      }
      const audio = new Audio(blobUrl);
      const speed = (typeof getSpeechSpeed === 'function') ? getSpeechSpeed() : (Number(window.SPEECH_SPEED) || 1);
      audio.preservesPitch = true;
      audio.playbackRate = Math.min(3, Math.max(1, speed || 1));
      window._ACTIVE_TTS_AUDIO = audio;
      window._ACTIVE_TTS_BTN = spBtn;
      spBtn.classList.remove('is-loading');
      spBtn.classList.add('is-playing');
      spBtn.innerHTML = _AGENT_STOP_SVG;
      _prepareTtsWordHighlight(a);
      audio.onended = () => { if (window._ACTIVE_TTS_BTN === spBtn) _stopActiveTts(); };
      audio.onerror = () => { if (window._ACTIVE_TTS_BTN === spBtn) _stopActiveTts(); };
      await audio.play();
      if (window._ACTIVE_TTS_AUDIO === audio) _tickTtsWordHighlight();
    } catch (e) {
      spBtn.classList.remove('is-loading', 'is-playing');
      spBtn.innerHTML = _AGENT_SPEECH_SVG;
      if (typeof showNativeNotify === 'function') {
        showNativeNotify(String((e && e.message) || e || 'Speech synthesis error'));
      }
    }
  };
  acts.appendChild(spBtn);

  // 3. Copy button (plain text body)
  const copyBtn = document.createElement('button');
  copyBtn.type = 'button';
  copyBtn.className = 'agent-act-btn is-copy';
  copyBtn.title = isFa ? 'کپی متن پاسخ' : 'Copy answer text';
  copyBtn.innerHTML = _AGENT_COPY_SVG;
  copyBtn.onclick = ev => {
    ev.stopPropagation();
    const text = _extractAgentPlainText(a) || String(a.dataset.rawReply || '');
    if (!text) return;
    navigator.clipboard.writeText(text).then(() => {
      copyBtn.innerHTML = _AGENT_CHECK_SVG;
      setTimeout(() => { copyBtn.innerHTML = _AGENT_COPY_SVG; }, 1200);
    }).catch(() => {});
  };
  acts.appendChild(copyBtn);

  foot.appendChild(acts);
  a.appendChild(foot);
}

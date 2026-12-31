/* ========================================================
   ui-notifications-search.js — Desktop notifications/sound and chat message search
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== Desktop Notifications & Sound ===== */
let notifAudioCtx = null;
function getNotifAudioContext(){
  if(!notifAudioCtx){
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if(AudioCtx) notifAudioCtx = new AudioCtx();
  }
  if(notifAudioCtx && notifAudioCtx.state === 'suspended'){
    notifAudioCtx.resume().catch(()=>{});
  }
  return notifAudioCtx;
}

let savedNotifEnabled = true, pendingNotifEnabled = true;
let savedNotifSound = false, pendingNotifSound = false;
let savedNotifVolume = 70, pendingNotifVolume = 70;
let savedVoiceWidgetEnabled = true, pendingVoiceWidgetEnabled = true;
let savedVoiceVolume = 70, pendingVoiceVolume = 70;

function getNotifVolume(){
  const modal = document.getElementById('modal');
  if(modal && modal.classList.contains('open')){
    return pendingNotifVolume;
  }
  return savedNotifVolume;
}

function getVoiceVolume(){
  const modal = document.getElementById('modal');
  if(modal && modal.classList.contains('open')){
    return pendingVoiceVolume;
  }
  return savedVoiceVolume;
}

function playNotificationChime(volPercent){
  try{
    const ctx = getNotifAudioContext();
    if(!ctx) return;
    const vol = typeof volPercent === 'number' ? volPercent : getNotifVolume();
    if(vol <= 0) return;

    const masterGain = ctx.createGain();
    masterGain.gain.setValueAtTime((vol / 100) * 0.22, ctx.currentTime);
    masterGain.connect(ctx.destination);

    const now = ctx.currentTime;
    // Two-tone harmonic chime: Note 1 (D5 ~587.3Hz) -> Note 2 (A5 ~880Hz)
    const osc1 = ctx.createOscillator();
    const gain1 = ctx.createGain();
    osc1.type = 'sine';
    osc1.frequency.setValueAtTime(587.33, now);
    gain1.gain.setValueAtTime(0, now);
    gain1.gain.linearRampToValueAtTime(0.8, now + 0.02);
    gain1.gain.exponentialRampToValueAtTime(0.001, now + 0.35);
    osc1.connect(gain1);
    gain1.connect(masterGain);
    osc1.start(now);
    osc1.stop(now + 0.36);

    const osc2 = ctx.createOscillator();
    const gain2 = ctx.createGain();
    osc2.type = 'triangle';
    osc2.frequency.setValueAtTime(880.0, now + 0.12);
    gain2.gain.setValueAtTime(0, now + 0.12);
    gain2.gain.linearRampToValueAtTime(1.0, now + 0.14);
    gain2.gain.exponentialRampToValueAtTime(0.001, now + 0.65);
    osc2.connect(gain2);
    gain2.connect(masterGain);
    osc2.start(now + 0.12);
    osc2.stop(now + 0.66);
  }catch(err){
    console.warn('Audio chime error:', err);
  }
}

async function playVoiceWakeChime(volPercent){
  try{
    const ctx = getNotifAudioContext();
    if(!ctx) return;
    if(ctx.state === 'suspended'){
      await ctx.resume().catch(()=>{});
    }
    const rawVol = typeof volPercent === 'number' ? volPercent : getVoiceVolume();
    const vol = Math.max(10, Math.min(100, rawVol || 70));

    const masterGain = ctx.createGain();
    masterGain.gain.setValueAtTime((vol / 100) * 0.20, ctx.currentTime);
    masterGain.connect(ctx.destination);

    const now = ctx.currentTime;
    const notes = [
      { freq: 783.99, t: 0.00, dur: 0.16 }, // G5
      { freq: 987.77, t: 0.08, dur: 0.18 }, // B5
      { freq: 1318.51, t: 0.16, dur: 0.34 } // E6
    ];
    for(const n of notes){
      const osc = ctx.createOscillator();
      const g = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(n.freq, now + n.t);
      g.gain.setValueAtTime(0, now + n.t);
      g.gain.linearRampToValueAtTime(0.85, now + n.t + 0.015);
      g.gain.exponentialRampToValueAtTime(0.001, now + n.t + n.dur);
      osc.connect(g);
      g.connect(masterGain);
      osc.start(now + n.t);
      osc.stop(now + n.t + n.dur + 0.02);
    }
  }catch(err){
    console.warn('Voice wake chime error:', err);
  }
}

function playTestChime(){
  playNotificationChime(pendingNotifVolume);
}

function notifVolumeLive(val){
  pendingNotifVolume = Math.max(10, Math.min(100, parseInt(val, 10) || 10));
  savedNotifVolume = pendingNotifVolume;
  try{ localStorage.setItem('decia_notif_volume', String(savedNotifVolume)); }catch(e){}
  const valEl = document.getElementById('notifVolumeVal');
  if(valEl) valEl.textContent = pendingNotifVolume + '%';
  if(typeof autoSaveSettings==='function') autoSaveSettings(false);
}

function playVoiceTestChime(){
  playVoiceWakeChime(pendingVoiceVolume);
}

function voiceVolumeLive(val){
  pendingVoiceVolume = Math.max(10, Math.min(100, parseInt(val, 10) || 10));
  savedVoiceVolume = pendingVoiceVolume;
  try{ localStorage.setItem('decia_voice_volume', String(savedVoiceVolume)); }catch(e){}
  const valEl = document.getElementById('voiceVolumeVal');
  if(valEl) valEl.textContent = pendingVoiceVolume + '%';
  if(typeof autoSaveSettings==='function') autoSaveSettings(false);
}

function toggleVoiceWidget(checked){
  pendingVoiceWidgetEnabled = !!checked;
  savedVoiceWidgetEnabled = pendingVoiceWidgetEnabled;
  try{ localStorage.setItem('decia_voice_widget', savedVoiceWidgetEnabled ? '1' : '0'); }catch(e){}
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
}

function toggleDesktopNotifSound(checked){
  pendingNotifSound = checked;
  savedNotifSound = checked;
  try{ localStorage.setItem('decia_notif_sound', checked ? '1' : '0'); }catch(e){}
  updateNotifSoundUI(checked);
  if(checked){
    playNotificationChime(pendingNotifVolume);
  }
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
}

function updateNotifSoundUI(soundOn){
  const box = document.getElementById('notifVolumeBox');
  if(!box) return;
  box.style.opacity = soundOn ? '1' : '0.42';
  box.style.pointerEvents = soundOn ? 'auto' : 'none';
}

function isDesktopApp(){
  return window.location.search.includes('desktop=1') || !!window.__TAURI__ || !!window.__TAURI_INTERNALS__ || (typeof platformCache !== 'undefined' && platformCache && platformCache.runtime === 'desktop');
}

function syncNotifUI(){
  const toggle = document.getElementById('desktopNotifToggle');
  const soundToggle = document.getElementById('desktopNotifSoundToggle');
  const volRange = document.getElementById('notifVolumeRange');
  const volVal = document.getElementById('notifVolumeVal');
  const status = document.getElementById('desktopNotifStatus');
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const supported = ('Notification' in window) || isDesktopApp();

  if(toggle){
    if(isDesktopApp()){
      toggle.checked = pendingNotifEnabled;
      toggle.disabled = false;
    }else if(!supported){
      toggle.checked = false;
      toggle.disabled = true;
      if(status) status.innerHTML = '<span style="color:#d29922;">' + tUi('Device does not support notifications.') + '</span>';
    }else{
      toggle.checked = pendingNotifEnabled;
      toggle.disabled = false;
    }
  }

  if(soundToggle){
    soundToggle.checked = pendingNotifSound;
    updateNotifSoundUI(pendingNotifSound);
  }

  if(volRange && volVal){
    volRange.value = pendingNotifVolume;
    volVal.textContent = pendingNotifVolume + '%';
  }

  const vwToggle = document.getElementById('voiceWidgetToggle');
  const vvRange = document.getElementById('voiceVolumeRange');
  const vvVal = document.getElementById('voiceVolumeVal');
  if(vwToggle){ vwToggle.checked = pendingVoiceWidgetEnabled; }
  if(vvRange && vvVal){
    vvRange.value = pendingVoiceVolume;
    vvVal.textContent = pendingVoiceVolume + '%';
  }

  updateNotifPermissionUI();
}

function initDesktopNotifications(){
  try{
    const saved = localStorage.getItem('decia_notifications');
    savedNotifEnabled = saved === null ? true : (saved === '1');
    const savedSound = localStorage.getItem('decia_notif_sound');
    savedNotifSound = savedSound === '1';
    const savedVol = localStorage.getItem('decia_notif_volume');
    savedNotifVolume = savedVol !== null ? Math.max(10, Math.min(100, parseInt(savedVol, 10) || 70)) : 70;
    const savedVW = localStorage.getItem('decia_voice_widget');
    savedVoiceWidgetEnabled = savedVW === null ? true : (savedVW === '1');
    const savedVV = localStorage.getItem('decia_voice_volume');
    savedVoiceVolume = savedVV !== null ? Math.max(10, Math.min(100, parseInt(savedVV, 10) || 70)) : 70;
  }catch(e){}

  if(typeof LAST_SAVED_SETTINGS !== 'undefined' && LAST_SAVED_SETTINGS){
    if(LAST_SAVED_SETTINGS.desktop_notifications !== undefined && LAST_SAVED_SETTINGS.desktop_notifications !== null){
      savedNotifEnabled = !!LAST_SAVED_SETTINGS.desktop_notifications;
    }
    if(LAST_SAVED_SETTINGS.notification_sound !== undefined && LAST_SAVED_SETTINGS.notification_sound !== null){
      savedNotifSound = !!LAST_SAVED_SETTINGS.notification_sound;
    }
    if(LAST_SAVED_SETTINGS.notification_volume !== undefined && LAST_SAVED_SETTINGS.notification_volume !== null){
      savedNotifVolume = Math.max(10, Math.min(100, parseInt(LAST_SAVED_SETTINGS.notification_volume, 10) || 70));
    }
    if(LAST_SAVED_SETTINGS.voice_widget_enabled !== undefined && LAST_SAVED_SETTINGS.voice_widget_enabled !== null){
      savedVoiceWidgetEnabled = !!LAST_SAVED_SETTINGS.voice_widget_enabled;
    }
    if(LAST_SAVED_SETTINGS.voice_sound_volume !== undefined && LAST_SAVED_SETTINGS.voice_sound_volume !== null){
      savedVoiceVolume = Math.max(10, Math.min(100, parseInt(LAST_SAVED_SETTINGS.voice_sound_volume, 10) || 70));
    }
  }

  pendingNotifEnabled = savedNotifEnabled;
  pendingNotifSound = savedNotifSound;
  pendingNotifVolume = savedNotifVolume;
  pendingVoiceWidgetEnabled = savedVoiceWidgetEnabled;
  pendingVoiceVolume = savedVoiceVolume;
  syncNotifUI();
}

function updateNotifPermissionUI(){
  const status = document.getElementById('desktopNotifStatus');
  if(!status) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(isDesktopApp()){
    status.innerHTML = '<span style="color:#2ea043;font-weight:600;display:inline-flex;align-items:center;gap:4px;">' + checkIconSvg(13) + '<span>' + tUi('Windows desktop notifications active.') + '</span></span>';
    return;
  }
  if(!('Notification' in window)){
    status.innerHTML = '<span style="color:#d29922;">' + tUi('Desktop notifications not supported.') + '</span>';
    return;
  }
  const perm = Notification.permission;
  if(perm === 'denied'){
    status.innerHTML = '<span style="color:#d29922;">' + tUi('Notifications disabled in system settings.') + '</span>';
  }else if(perm === 'granted'){
    status.innerHTML = '<span style="color:#2ea043;font-weight:600;display:inline-flex;align-items:center;gap:4px;">' + checkIconSvg(13) + '<span>' + tUi('Notification permission granted.') + '</span></span>';
  }else{
    status.innerHTML = '<span style="color:var(--text-dim);">' + tUi('Notifications activate when permission is granted.') + '</span>';
  }
}

function toggleDesktopNotif(checked){
  pendingNotifEnabled = checked;
  savedNotifEnabled = checked;
  try{ localStorage.setItem('decia_notifications', checked ? '1' : '0'); }catch(e){}
  if(!isDesktopApp() && checked && ('Notification' in window) && Notification.permission === 'default'){
    Notification.requestPermission().then(() => {
      updateNotifPermissionUI();
    });
  } else {
    updateNotifPermissionUI();
  }
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
}

let lastDesktopNotifTime = 0;

async function getActiveSessionTitle(sid){
  try {
    const targetId = sid || (typeof SESS !== 'undefined' && SESS ? SESS.id : '');
    const activeRow = targetId
      ? document.querySelector(`.sess-row[data-sess-id="${CSS.escape(targetId)}"]`)
      : document.querySelector('.sess-row.current');
    if(activeRow){
      const nameEl = activeRow.querySelector('.sess-name, .sess-title');
      if(nameEl && nameEl.textContent && nameEl.textContent.trim()){
        return nameEl.textContent.trim();
      }
    }
    if(targetId){
      const res = await fetch('/api/sessions');
      const d = await res.json();
      if(d && Array.isArray(d.sessions)){
        const found = d.sessions.find(x => x && x.id === targetId);
        if(found && found.name && String(found.name).trim()) return String(found.name).trim();
      }
    }
  } catch(_e){}
  return '';
}

function formatNotifDuration(ms){
  const totalSec = Math.max(1, Math.round((ms || 1000) / 1000));
  if(totalSec < 60){
    return tUi('{sec}s', { sec: totalSec });
  }
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return secs > 0 ? tUi('{min}m {sec}s', { min: mins, sec: secs }) : tUi('{min}m', { min: mins });
}

async function sendDesktopNotification(replyText, force, sessionTitle, durationMs, sessionId){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const notifEnabled = force ? true : savedNotifEnabled;
  const soundToggle = document.getElementById('desktopNotifSoundToggle');
  const soundEnabled = force ? (soundToggle ? soundToggle.checked : savedNotifSound) : savedNotifSound;

  if(!notifEnabled && !soundEnabled && !force) return;

  // Debounce notification calls to prevent double toasts
  const now = Date.now();
  if(!force && (now - lastDesktopNotifTime < 2500)){
    return;
  }
  lastDesktopNotifTime = now;

  // Platform & window focus check:
  if(!force){
    const isBackground = document.hidden || !document.hasFocus();
    if(!isBackground) return;
  }

  // Play audio chime ONLY if sound is strictly enabled!
  if(soundEnabled){
    playNotificationChime(getNotifVolume());
  }

  const sTitle = (sessionTitle || (!force ? await getActiveSessionTitle(sessionId) : '') || '').trim();
  const elapsedMs = (typeof durationMs === 'number' && durationMs > 0)
    ? durationMs
    : (window._deciaTurnStartMs ? Math.max(1000, Date.now() - window._deciaTurnStartMs) : 1000);
  const durText = formatNotifDuration(elapsedMs);
  const title = tUi('Decia — Finished working');
  const body = force
    ? (replyText || tUi('This is a test notification from Decia.'))
    : (sTitle
        ? tUi('Session "{title}" finished in {dur}.', { title: sTitle, dur: durText })
        : tUi('Finished in {dur}.', { dur: durText }));

  // 1. Send native OS toast via backend API with sound flag (prevents OS chime when sound is disabled)
  fetch('/api/notify', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ title, body, sound: soundEnabled })
  }).catch(()=>{});

  // 2. Also send standard web Notification if granted
  if(!isDesktopApp() && ('Notification' in window) && Notification.permission === 'granted'){
    try{
      const iconUrl = window.location.origin + '/assets/decia_vector.png';
      const n = new Notification(title, {
        body: body,
        icon: iconUrl,
        badge: iconUrl,
        tag: 'decia-task',
        requireInteraction: true,
        silent: !soundEnabled
      });
      n.onclick = function(){
        try { window.focus(); } catch(e){}
        fetch('/api/window/focus', { method: 'POST' }).catch(()=>{});
        this.close();
      };
    }catch(err){}
  }
}

function testNotificationClick(){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const soundToggle = document.getElementById('desktopNotifSoundToggle');
  const soundOn = soundToggle ? soundToggle.checked : pendingNotifSound;
  if(soundOn){
    playTestChime();
  }
  sendDesktopNotification(tUi('This is a test notification from Decia.'), true);
  if(typeof showNotification === 'function'){
    showNotification(tUi('Test notification sent'));
  }
}

/* ===== Chat Messages Search System ===== */
let CHAT_SEARCH_STATE = {
  open: false,
  matches: [],       // array of { bubble: HTMLElement, marks: HTMLElement[] }
  currentIndex: -1,
  query: ''
};

function isMacPlatform() {
  return typeof navigator !== 'undefined' && navigator.platform && navigator.platform.toUpperCase().indexOf('MAC') >= 0;
}

function updateSearchShortcutsUI() {
  const isMac = isMacPlatform();
  const shortcut = isMac ? '⌘F' : 'Ctrl+F';
  const btn = document.getElementById('chatSearchBtn');
  if (btn) {
    btn.dataset.tipEn = `Search messages (${shortcut})`;
    btn.dataset.tipFa = `جستجوی پیام‌ها (${shortcut})`;
    btn.setAttribute('data-tip-en', `Search messages (${shortcut})`);
    btn.setAttribute('data-tip-fa', `جستجوی پیام‌ها (${shortcut})`);
  }
}

function clearSearchHighlights() {
  document.querySelectorAll('.search-match-bubble, .search-match-current').forEach(el => {
    el.classList.remove('search-match-bubble', 'search-match-current');
  });

  const marks = Array.from(document.querySelectorAll('.chat-search-mark'));
  marks.forEach(m => {
    const parent = m.parentNode;
    if (parent) {
      parent.replaceChild(document.createTextNode(m.textContent), m);
      parent.normalize();
    }
  });
}

function highlightTextNodesInElement(element, query) {
  if (!element || !query) return [];
  const qLower = query.toLowerCase();
  const createdMarks = [];

  const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT, {
    acceptNode: function(node) {
      if (!node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
      const parent = node.parentElement;
      if (!parent) return NodeFilter.FILTER_REJECT;
      const tag = parent.tagName.toLowerCase();
      if (tag === 'script' || tag === 'style' || tag === 'button' || parent.classList.contains('chat-search-mark') || parent.classList.contains('msg-actions') || parent.classList.contains('label')) {
        return NodeFilter.FILTER_REJECT;
      }
      return NodeFilter.FILTER_ACCEPT;
    }
  });

  const textNodes = [];
  while (walker.nextNode()) {
    textNodes.push(walker.currentNode);
  }

  textNodes.forEach(node => {
    const val = node.nodeValue;
    const valLower = val.toLowerCase();
    let idx = valLower.indexOf(qLower);
    if (idx === -1) return;

    const frag = document.createDocumentFragment();
    let lastIdx = 0;
    while (idx !== -1) {
      if (idx > lastIdx) {
        frag.appendChild(document.createTextNode(val.substring(lastIdx, idx)));
      }
      const matchText = val.substring(idx, idx + query.length);
      const mark = document.createElement('mark');
      mark.className = 'chat-search-mark';
      mark.textContent = matchText;
      frag.appendChild(mark);
      createdMarks.push(mark);

      lastIdx = idx + query.length;
      idx = valLower.indexOf(qLower, lastIdx);
    }
    if (lastIdx < val.length) {
      frag.appendChild(document.createTextNode(val.substring(lastIdx)));
    }
    if (node.parentNode) {
      node.parentNode.replaceChild(frag, node);
    }
  });

  return createdMarks;
}

function toggleChatSearchBookmarkFilter(ev) {
  if (ev) ev.stopPropagation();
  CHAT_SEARCH_STATE.bookmarkOnly = !CHAT_SEARCH_STATE.bookmarkOnly;
  const btn = document.getElementById('chatSearchBookmarkBtn');
  if (btn) btn.classList.toggle('active', !!CHAT_SEARCH_STATE.bookmarkOnly);
  runChatSearch();
}

function runChatSearch() {
  const input = document.getElementById('chatSearchInput');
  const counter = document.getElementById('chatSearchCounter');
  if (!input) return;

  const query = input.value.trim();
  const bmOnly = !!CHAT_SEARCH_STATE.bookmarkOnly;
  clearSearchHighlights();
  CHAT_SEARCH_STATE.query = query;
  CHAT_SEARCH_STATE.matches = [];
  CHAT_SEARCH_STATE.currentIndex = -1;

  if (!query && !bmOnly) {
    if (counter) counter.textContent = '';
    return;
  }

  const selector = bmOnly
    ? '#messages .bubble.agent.is-bookmarked'
    : '#messages .bubble:not(.empty-notice)';
  const bubbles = Array.from(document.querySelectorAll(selector));
  const matches = [];

  bubbles.forEach(b => {
    if (!query && bmOnly) {
      b.classList.add('search-match-bubble');
      matches.push({ bubble: b, marks: [] });
    } else {
      const text = b.innerText || b.textContent || '';
      if (text.toLowerCase().includes(query.toLowerCase())) {
        const marks = highlightTextNodesInElement(b, query);
        b.classList.add('search-match-bubble');
        matches.push({ bubble: b, marks: marks });
      }
    }
  });

  if (bmOnly) matches.reverse();
  CHAT_SEARCH_STATE.matches = matches;

  if (matches.length > 0) {
    CHAT_SEARCH_STATE.currentIndex = 0;
    focusCurrentMatch();
  } else {
    if (counter) {
      const isFa = document.body.getAttribute('data-lang') === 'fa';
      counter.textContent = tUi('0/0');
    }
  }
}

function focusCurrentMatch() {
  const { matches, currentIndex } = CHAT_SEARCH_STATE;
  const counter = document.getElementById('chatSearchCounter');
  if (!matches || matches.length === 0 || currentIndex < 0) {
    if (counter) counter.textContent = '';
    return;
  }

  document.querySelectorAll('.search-match-current').forEach(el => el.classList.remove('search-match-current'));
  document.querySelectorAll('.chat-search-mark.active').forEach(el => el.classList.remove('active'));

  const item = matches[currentIndex];
  if (item && item.bubble) {
    item.bubble.classList.add('search-match-current');
    if (item.marks && item.marks.length > 0) {
      item.marks.forEach(m => m.classList.add('active'));
    }
    item.bubble.scrollIntoView({ behavior: 'smooth', block: 'center' });
  }

  if (counter) {
    counter.textContent = `${currentIndex + 1}/${matches.length}`;
  }
}

function navigateSearch(step) {
  const input = document.getElementById('chatSearchInput');
  if (!input || (!input.value.trim() && !CHAT_SEARCH_STATE.bookmarkOnly)) return;

  if (CHAT_SEARCH_STATE.matches.length === 0 || CHAT_SEARCH_STATE.query !== input.value.trim()) {
    runChatSearch();
    return;
  }

  const len = CHAT_SEARCH_STATE.matches.length;
  CHAT_SEARCH_STATE.currentIndex = (CHAT_SEARCH_STATE.currentIndex + step + len) % len;
  focusCurrentMatch();
}

function toggleChatSearch(forceState, focusInput = true) {
  const wrap = document.getElementById('chatSearchWrap');
  const input = document.getElementById('chatSearchInput');
  if (!wrap || !input) return;

  const shouldOpen = (typeof forceState === 'boolean') ? forceState : !wrap.classList.contains('open');
  CHAT_SEARCH_STATE.open = shouldOpen;

  if (shouldOpen) {
    wrap.classList.add('open');
    if (focusInput) {
      setTimeout(() => {
        input.focus();
        input.select();
      }, 60);
    }
    if (input.value.trim()) {
      runChatSearch();
    }
  } else {
    wrap.classList.remove('open');
    clearSearchHighlights();
    CHAT_SEARCH_STATE.matches = [];
    CHAT_SEARCH_STATE.currentIndex = -1;
    CHAT_SEARCH_STATE.query = '';
    CHAT_SEARCH_STATE.bookmarkOnly = false;
    const bmBtn = document.getElementById('chatSearchBookmarkBtn');
    if (bmBtn) bmBtn.classList.remove('active');
    const counter = document.getElementById('chatSearchCounter');
    if (counter) counter.textContent = '';
  }
}

function onChatSearchBtnClick(e) {
  if (e && e.stopPropagation) e.stopPropagation();
  const wrap = document.getElementById('chatSearchWrap');
  const input = document.getElementById('chatSearchInput');
  if (!wrap) return;

  if (!wrap.classList.contains('open')) {
    toggleChatSearch(true, true);
  } else {
    if (input && input.value.trim().length > 0) {
      if (CHAT_SEARCH_STATE.matches.length > 0 && CHAT_SEARCH_STATE.query === input.value.trim()) {
        navigateSearch(1);
      } else {
        runChatSearch();
      }
    } else if (input) {
      input.focus();
    }
  }
}

function onChatSearchCloseClick(e) {
  if (e && e.stopPropagation) e.stopPropagation();
  const input = document.getElementById('chatSearchInput');
  if (input) {
    input.value = '';
  }
  clearSearchHighlights();
  CHAT_SEARCH_STATE.matches = [];
  CHAT_SEARCH_STATE.currentIndex = -1;
  CHAT_SEARCH_STATE.query = '';
  CHAT_SEARCH_STATE.bookmarkOnly = false;
  const bmBtn = document.getElementById('chatSearchBookmarkBtn');
  if (bmBtn) bmBtn.classList.remove('active');
  const counter = document.getElementById('chatSearchCounter');
  if (counter) counter.textContent = '';

  const col = document.getElementById('composeCol');
  const isCollapsed = col && col.classList.contains('collapsed');
  if (!isCollapsed) {
    toggleChatSearch(false);
  } else if (input) {
    input.focus();
  }
}

function initChatSearchListeners() {
  const searchBar = document.getElementById('chatSearchBar');
  if (searchBar) {
    searchBar.addEventListener('click', function(e) {
      const wrap = document.getElementById('chatSearchWrap');
      if (wrap && !wrap.classList.contains('open')) {
        toggleChatSearch(true, true);
        return;
      }
      if (!e.target.closest('button')) {
        const inp = document.getElementById('chatSearchInput');
        if (inp && document.activeElement !== inp) {
          inp.focus();
        }
      }
    });
  }

  const input = document.getElementById('chatSearchInput');
  if (!input) return;

  input.addEventListener('input', function() {
    runChatSearch();
  });

  input.addEventListener('keydown', function(e) {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (this.value.trim().length > 0) {
        if (CHAT_SEARCH_STATE.matches.length === 0 || CHAT_SEARCH_STATE.query !== this.value.trim()) {
          runChatSearch();
        } else {
          navigateSearch(e.shiftKey ? -1 : 1);
        }
      }
    } else if (e.key === 'Escape') {
      e.preventDefault();
      const col = document.getElementById('composeCol');
      const isCollapsed = col && col.classList.contains('collapsed');
      if (!isCollapsed) {
        toggleChatSearch(false);
      } else {
        this.value = '';
        runChatSearch();
      }
    }
  });

  // When search is open and chat is not hidden: if input is empty, clicking anywhere closes search
  document.addEventListener('click', function(e) {
    const wrap = document.getElementById('chatSearchWrap');
    if (!wrap || !wrap.classList.contains('open')) return;

    const col = document.getElementById('composeCol');
    const isCollapsed = col && col.classList.contains('collapsed');
    if (isCollapsed) return;

    if (wrap.contains(e.target)) return;

    const inp = document.getElementById('chatSearchInput');
    if (!inp || !inp.value.trim()) {
      toggleChatSearch(false);
    }
  });

  window.addEventListener('keydown', function(e) {
    const isMac = isMacPlatform();
    const isModKey = isMac ? (e.key === 'Meta' || e.metaKey) : (e.key === 'Control' || e.ctrlKey);
    if (isModKey && !e.altKey) {
      document.body.classList.add('show-sc-hints');
    }
    const hasCtrl = isMac ? e.metaKey : (e.ctrlKey || e.metaKey);
    const code = e.code || '';
    // Disable default Edge/WebView2 browser shortcuts (Print, Save, Open, View Source, Find Next, Caret Browsing, History/Downloads, Reload, Back/Forward)
    if (
      code === 'F3' || code === 'F5' || code === 'F7' ||
      (e.altKey && !hasCtrl && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) ||
      (hasCtrl && !e.altKey && (
        code === 'KeyP' || code === 'KeyS' || code === 'KeyO' || code === 'KeyU' ||
        code === 'KeyG' || code === 'KeyH' || code === 'KeyJ' || code === 'KeyD' ||
        code === 'KeyR' || code === 'KeyL' || code === 'KeyE'
      ))
    ) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

  window.addEventListener('keyup', function(e) {
    const isMac = isMacPlatform();
    const stillHeld = isMac ? e.metaKey : e.ctrlKey;
    if (!stillHeld || e.key === 'Control' || e.key === 'Meta') {
      document.body.classList.remove('show-sc-hints');
    }
  }, true);
  window.addEventListener('blur', function() {
    document.body.classList.remove('show-sc-hints');
  });
  document.addEventListener('visibilitychange', function() {
    if (document.hidden) document.body.classList.remove('show-sc-hints');
  });

  window.addEventListener('keydown', function(e) {
    const isMac = isMacPlatform();
    const hasCtrl = isMac ? e.metaKey : (e.ctrlKey || e.metaKey);
    const isFKey = e.code === 'KeyF' || e.key === 'f' || e.key === 'F' || e.key === 'ب';

    if (hasCtrl && isFKey) {
      const modal = document.getElementById('modal');
      if (modal && modal.classList.contains('open')) return;
      const autoFormModal = document.getElementById('autoFormModalOverlay');
      if (autoFormModal && autoFormModal.classList.contains('open')) return;
      const autoModal = document.getElementById('automationModalOverlay');
      if (autoModal && autoModal.classList.contains('open')) return;
      const provConfigOverlay = document.getElementById('provConfigOverlay');
      if (provConfigOverlay && provConfigOverlay.classList.contains('open')) {
        closeProviderConfigModal();
        return;
      }

      const pvOverlay = document.getElementById('pvOverlay');
      if (pvOverlay && pvOverlay.style.display === 'flex') return;

      e.preventDefault();
      e.stopPropagation();
      toggleChatSearch(true, true);
      return;
    }

    // Ctrl+P / Cmd+P: Open / Toggle Project Management Drawer
    const isPKey = e.code === 'KeyP' || e.key === 'p' || e.key === 'P' || e.key === 'ح';
    if (hasCtrl && !e.shiftKey && !e.altKey && isPKey) {
      e.preventDefault();
      e.stopPropagation();
      toggleMindDrawer();
      return;
    }

    // Ctrl+S / Cmd+S: Open / Toggle Sessions Drawer
    const isSKey = e.code === 'KeyS' || e.key === 's' || e.key === 'S' || e.key === 'س';
    if (hasCtrl && !e.shiftKey && !e.altKey && isSKey) {
      e.preventDefault();
      e.stopPropagation();
      SessionsToggle();
      return;
    }

    // Ctrl+, / Cmd+,: Toggle Settings Modal
    if (hasCtrl && !e.shiftKey && !e.altKey && (e.code === 'Comma' || e.key === ',' || e.key === 'و')) {
      e.preventDefault();
      e.stopPropagation();
      const modal = document.getElementById('modal');
      if (modal && modal.classList.contains('open')) closeModal();
      else openModal();
      return;
    }

    // Ctrl+T / Cmd+T: Open / Toggle Terminal Drawer
    const isTKey = e.code === 'KeyT' || e.key === 't' || e.key === 'T' || e.key === 'ف';
    if (hasCtrl && isTKey) {
      e.preventDefault();
      e.stopPropagation();
      toggleTerminalDrawer();
      return;
    }

    // Ctrl+Shift+A / Cmd+Shift+A or Alt+A: Open / Toggle Automations Drawer
    const isAKey = e.code === 'KeyA' || e.key === 'a' || e.key === 'A' || e.key === 'ش';
    if ((hasCtrl && e.shiftKey && isAKey) || (e.altKey && isAKey)) {
      e.preventDefault();
      e.stopPropagation();
      toggleAutomationDrawer();
      return;
    }

    // Tab: Open / Toggle Sessions List (also works when compose box is focused, blurring compose)
    if (e.key === 'Tab') {
      const activeEl = document.activeElement;
      const activeTag = (activeEl && activeEl.tagName) ? activeEl.tagName.toLowerCase() : '';
      const isCompose = Boolean(activeEl && (activeEl.id === 'compose' || (typeof composeEl !== 'undefined' && activeEl === composeEl)));
      const isEditable = !isCompose && (activeTag === 'input' || activeTag === 'textarea' || (activeEl && activeEl.isContentEditable));
      if (!isEditable && (typeof isSlashCmdPopVisible !== 'function' || !isSlashCmdPopVisible())) {
        e.preventDefault();
        e.stopPropagation();
        if (isCompose && typeof activeEl.blur === 'function') {
          activeEl.blur();
        }
        SessionsToggle();
        return;
      }
    }

    // When chat compose is collapsed / hidden, pressing Enter reveals chat without sending
    if (e.key === 'Enter') {
      const col = document.getElementById('composeCol');
      if (col && col.classList.contains('collapsed') && !SESS_IS_ARCHIVED) {
        const target = e.target;
        if (target && target.id === 'chatSearchInput') return;
        const modal = document.getElementById('modal');
        if (modal && modal.classList.contains('open')) return;
        const autoFormModal = document.getElementById('autoFormModalOverlay');
        if (autoFormModal && autoFormModal.classList.contains('open')) return;
        const autoModal = document.getElementById('automationModalOverlay');
        if (autoModal && autoModal.classList.contains('open')) return;
        const provConfigOverlay = document.getElementById('provConfigOverlay');
      if (provConfigOverlay && provConfigOverlay.classList.contains('open')) {
        closeProviderConfigModal();
        return;
      }

      const pvOverlay = document.getElementById('pvOverlay');
        if (pvOverlay && pvOverlay.style.display === 'flex') return;
        const projModal = document.getElementById('newProjModal');
        if (projModal && projModal.classList.contains('open')) return;

        e.preventDefault();
        e.stopPropagation();
        toggleComposeCollapse(false);
        setTimeout(() => {
          const ed = document.getElementById('composeText');
          if (ed) ed.focus();
        }, 120);
        return;
      }
    }

    if (e.key === 'F11') {
      const pane = document.getElementById('paneProviders');
      const wrap = document.getElementById('providerNodesWrap');
      if (pane && pane.classList.contains('active') && wrap && wrap.style.display !== 'none' && typeof toggleProvNodesFullscreen === 'function') {
        e.preventDefault();
        e.stopPropagation();
        toggleProvNodesFullscreen();
        return;
      }
    }

    if (e.key === 'Escape') {
      const dualPop = document.getElementById('dualModelPickerPop');
      if (dualPop && typeof closeDualModelPicker === 'function') {
        e.preventDefault();
        e.stopPropagation();
        closeDualModelPicker();
        return;
      }
      const pnPop = document.getElementById('pnAddModalOverlay');
      if (pnPop && pnPop.classList.contains('open') && typeof closeProvNodesAddPopover === 'function') {
        e.preventDefault();
        e.stopPropagation();
        closeProvNodesAddPopover(true);
        return;
      }
      const pnWrapFs = document.getElementById('providerNodesWrap');
      if (pnWrapFs && pnWrapFs.classList.contains('is-fullscreen') && typeof toggleProvNodesFullscreen === 'function') {
        e.preventDefault();
        e.stopPropagation();
        toggleProvNodesFullscreen(false);
        return;
      }
      if (typeof _pttCapturing !== 'undefined' && _pttCapturing && typeof window._cancelPttCapture === 'function') {
        e.preventDefault();
        e.stopPropagation();
        window._cancelPttCapture();
        return;
      }
      // Topmost project overlays first (z-index 100400 / 100300): Create Project sits
      // above Project Selection, so Escape closes them from the top down.
      const createProjOv = document.getElementById('createProjModalOverlay');
      if (createProjOv && createProjOv.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        closeCreateProjModal();
        return;
      }
      const projSelectOv = document.getElementById('projSelectModalOverlay');
      if (projSelectOv && projSelectOv.classList.contains('open')) {
        const psInput = document.getElementById('projSelectFilterInput');
        if (psInput && document.activeElement === psInput && psInput.value) {
          // First Escape clears an active filter, matching the input's own handler.
          e.preventDefault();
          e.stopPropagation();
          psInput.value = '';
          onProjSelectFilterInput('');
          return;
        }
        e.preventDefault();
        e.stopPropagation();
        closeProjSelectModal();
        return;
      }

      const wrap = document.getElementById('chatSearchWrap');
      if (wrap && wrap.classList.contains('open')) {
        const col = document.getElementById('composeCol');
        const isCollapsed = col && col.classList.contains('collapsed');
        const input = document.getElementById('chatSearchInput');
        if (document.activeElement === input || !isCollapsed) {
          if (!isCollapsed) {
            toggleChatSearch(false);
            return;
          } else if (input && input.value) {
            input.value = '';
            runChatSearch();
            return;
          }
        }
      }

      if (typeof isSlashCmdPopVisible === 'function' && isSlashCmdPopVisible()) {
        hideSlashCmdPop();
        return;
      }

      const expOv = document.getElementById('exportedFileModalOverlay');
      if (expOv && expOv.classList.contains('open')) {
        closeExportedFileModal();
        return;
      }

      const lb = document.getElementById('imageLightboxOverlay');
      if (lb && lb.classList.contains('open')) {
        closeImageLightbox();
        return;
      }

      const termOv = document.getElementById('terminalModalOverlay');
      if (termOv && termOv.classList.contains('open')) {
        closeTerminalDrawer();
        return;
      }

      const diffOv = document.getElementById('diffModalOverlay');
      if (diffOv && diffOv.classList.contains('open')) {
        closeDiffModal();
        return;
      }

      const autoFormModal = document.getElementById('autoFormModalOverlay');
      if (autoFormModal && autoFormModal.classList.contains('open')) {
        closeAutomationFormModal();
        return;
      }

      const autoModal = document.getElementById('automationModalOverlay');
      if (autoModal && autoModal.classList.contains('open')) {
        closeAutomationDrawer();
        return;
      }

      const mindModal = document.getElementById('mindModalOverlay');
      if (mindModal && mindModal.classList.contains('open')) {
        closeMindDrawer();
        return;
      }

      const confOv = document.getElementById('confirmOverlay');
      if (confOv && confOv.classList.contains('open')) {
        confirmClose(false);
        return;
      }

      const provConfigOverlay = document.getElementById('provConfigOverlay');
      if (provConfigOverlay && provConfigOverlay.classList.contains('open')) {
        closeProviderConfigModal();
        return;
      }

      const pvOverlay = document.getElementById('pvOverlay');
      if (pvOverlay && (pvOverlay.classList.contains('open') || pvOverlay.style.display === 'flex')) {
        closeProviderPicker();
        return;
      }

      const kvOverlay = document.getElementById('kvOverlay');
      if (kvOverlay && kvOverlay.classList.contains('open')) {
        closeKeyModal();
        return;
      }

      const projModal = document.getElementById('newProjModal');
      if (projModal && projModal.classList.contains('open')) {
        closeNewProjectModal();
        return;
      }

      const sessMenu = document.getElementById('sessMenu');
      if (sessMenu && sessMenu.classList.contains('open')) {
        closeSessions();
        return;
      }

      const whatsNewM = document.getElementById('whatsNewModal');
      if (whatsNewM && whatsNewM.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        closeWhatsNewModal();
        return;
      }
      const updateChkM = document.getElementById('updateCheckModal');
      if (updateChkM && updateChkM.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        closeUpdateCheckModal();
        return;
      }
      const mcpM = document.getElementById('mcpModalOverlay');
      if (mcpM && mcpM.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        closeMcpModal();
        return;
      }
      const addSkillM = document.getElementById('addSkillModalOverlay');
      if (addSkillM && addSkillM.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        closeAddSkillModal();
        return;
      }
      const createSkillM = document.getElementById('createSkillModalOverlay');
      if (createSkillM && createSkillM.classList.contains('open')) {
        e.preventDefault();
        e.stopPropagation();
        closeSkillEditor();
        return;
      }

      const modal = document.getElementById('modal');
      if (modal && modal.classList.contains('open')) {
        closeModal();
        return;
      }

      // If no modal/overlay is open and Escape is completely free: Open Settings!
      e.preventDefault();
      e.stopPropagation();
      openModal();
      return;
    }
  }, true);

  updateSearchShortcutsUI();
}

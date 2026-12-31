/* ========================================================
   ui-browser.js — Browser automation panel and voice/update helpers
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ================= Browser Automation ================= */
let currentBrowserState = null;
let browserPollInterval = null;

function updateBrowserTabVisibility(enabled) {
  const tabsBar = document.getElementById('rightColTabsBar');
  if (tabsBar) tabsBar.style.display = 'inline-flex';
}

if (!window.__deciaBackdropTracker) {
  window.__deciaBackdropTracker = true;
  window.__deciaMouseDownTarget = null;
  document.addEventListener('mousedown', e => {
    window.__deciaMouseDownTarget = e.target;
  }, true);
}
function shouldCloseBackdrop(e, overlayEl, alsoAllowBody) {
  if (!e || !overlayEl) return false;
  const down = window.__deciaMouseDownTarget;
  const upOk = (e.target === overlayEl) || (alsoAllowBody && e.target && e.target.classList && e.target.classList.contains('image-lightbox-body'));
  const downOk = (down === overlayEl) || (alsoAllowBody && down && down.classList && down.classList.contains('image-lightbox-body'));
  return Boolean(upOk && downOk);
}

function syncSwitchStatusLabels(root) {
  const scope = root || document;
  scope.querySelectorAll('.switch input[type="checkbox"]').forEach(chk => {
    const lbl = chk.closest('label');
    if (!lbl) return;
    const statusSpan = Array.from(lbl.children).find(el => !el.classList.contains('switch'));
    if (!statusSpan) return;
    const enEl = statusSpan.querySelector('[lang-en]');
    const faEl = statusSpan.querySelector('[lang-fa]');
    if (enEl && (enEl.textContent === 'Enabled' || enEl.textContent === 'Disabled')) {
      enEl.textContent = chk.checked ? 'Enabled' : 'Disabled';
    }
    if (faEl && (faEl.textContent === 'فعال' || faEl.textContent === 'غیرفعال')) {
      faEl.textContent = chk.checked ? 'فعال' : 'غیرفعال';
    }
    statusSpan.style.color = chk.checked ? '' : 'var(--text-dim)';
  });
}

if (!window.__deciaSwitchLabelListener) {
  window.__deciaSwitchLabelListener = true;
  document.addEventListener('change', e => {
    if (e.target && e.target.matches && e.target.matches('.switch input[type="checkbox"]')) {
      syncSwitchStatusLabels(e.target.closest('label'));
    }
  });
  document.addEventListener('DOMContentLoaded', () => syncSwitchStatusLabels());
}

function onBrowserAutomationToggleChange(checked) {
  if (checked) {
    const ws = document.getElementById('webSearchToggle');
    if (ws && ws.checked) {
      ws.checked = false;
      onWebSearchToggleChange(false);
    }
  }
  updateBrowserTabVisibility(checked);
  syncSwitchStatusLabels();
}

function onWebSearchToggleChange(checked) {
  if (checked) {
    const ba = document.getElementById('browserAutomationToggle');
    if (ba && ba.checked) {
      ba.checked = false;
      onBrowserAutomationToggleChange(false);
    }
  }
  syncSwitchStatusLabels();
}

function switchRightTab(tab) {
  const composeBtn = document.getElementById('tabComposeBtn');
  const browserBtn = document.getElementById('tabBrowserBtn');
  const composeBody = document.getElementById('composeBody');
  const browserArea = document.getElementById('browserArea');
  const titleHeading = document.getElementById('composeTitleHeading');

  if (tab === 'browser') {
    if (composeBtn) composeBtn.classList.remove('active');
    if (browserBtn) browserBtn.classList.add('active');
    if (titleHeading) {
      titleHeading.innerHTML = '<span lang-en>Browser</span><span lang-fa>مرورگر</span>';
    }
    if (composeBody) composeBody.style.display = 'none';
    if (browserArea) {
      browserArea.style.display = 'flex';
      startBrowserPolling();
      setupBrowserWheelListener();
      initBrowserDrawerResize();
    }
  } else {
    if (browserBtn) browserBtn.classList.remove('active');
    if (composeBtn) composeBtn.classList.add('active');
    if (titleHeading) {
      titleHeading.innerHTML = '<span lang-en>Compose</span><span lang-fa>نوشتن</span>';
    }
    if (browserArea) browserArea.style.display = 'none';
    if (composeBody) composeBody.style.display = 'flex';
    stopBrowserPolling();
    if (_childBrowserSupported && _childBrowserActive) {
      _syncChildBrowserBounds(true);
    }
  }
}

let scrollThrottleTimer = null;
let accumulatedWheelDelta = 0;

function setupBrowserWheelListener() {
  initBrowserDrawerResize();
  const container = document.getElementById('browserViewportContainer');
  if (!container || container._hasWheelListener) return;
  container._hasWheelListener = true;

  container.addEventListener('wheel', (e) => {
    const wrap = document.getElementById('browserCanvasWrap');
    if (!wrap || wrap.style.display === 'none') return;

    // Check if the canvas wrap itself has scrollable overflow
    const maxScroll = wrap.scrollHeight - wrap.clientHeight;
    const isScrollable = maxScroll > 2;

    if (isScrollable) {
      const atTop = wrap.scrollTop <= 4;
      const atBottom = wrap.scrollTop >= maxScroll - 4;

      // When rolling wheel within local scroll bounds, move wrap.scrollTop smoothly and immediately!
      if ((e.deltaY > 0 && !atBottom) || (e.deltaY < 0 && !atTop)) {
        wrap.scrollTop += e.deltaY;
        e.preventDefault();
        e.stopPropagation();
        return;
      }
    }

    // When hitting local boundaries or when canvas fits fully without scrollbar, drive remote CDP scroll
    e.preventDefault();
    e.stopPropagation();

    accumulatedWheelDelta += e.deltaY;
    if (scrollThrottleTimer) return;

    // Always drive live remote CDP mouseWheel smoothly with exact delta!
    e.preventDefault();
    e.stopPropagation();

    const img = document.getElementById('browserLiveImg');
    let wx = 400, wy = 300;
    if (img) {
      const rect = img.getBoundingClientRect();
      const natW = img.naturalWidth || 1080;
      const natH = img.naturalHeight || 1350;
      if (rect.width > 0 && rect.height > 0) {
        wx = Math.round(Math.max(0, Math.min(natW, (e.clientX - rect.left) * (natW / rect.width))));
        wy = Math.round(Math.max(0, Math.min(natH, (e.clientY - rect.top) * (natH / rect.height))));
      }
    }
    _pendingWheelDx += (e.deltaX || 0);
    accumulatedWheelDelta += (e.deltaY || 0);
    _pendingWheelX = wx;
    _pendingWheelY = wy;
    if (scrollThrottleTimer) return;

    scrollThrottleTimer = setTimeout(async () => {
      const dx = Math.round(_pendingWheelDx);
      const dy = Math.round(accumulatedWheelDelta);
      const sx = _pendingWheelX;
      const sy = _pendingWheelY;
      _pendingWheelDx = 0;
      accumulatedWheelDelta = 0;
      scrollThrottleTimer = null;
      if (dx === 0 && dy === 0) return;
      try {
        await fetch('/api/browser/wheel', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ x: sx, y: sy, dx, dy })
        });
        _kickBrowserLiveFrame();
      } catch (_) {}
    }, 36);
  }, { passive: false });
}

let _pendingWheelDx = 0;
let _pendingWheelX = 400;
let _pendingWheelY = 300;
let _browserFetchInFlight = false;
let _browserFrameInFlight = false;
let _browserFrameTimer = null;
let _browserFrameBlobUrl = null;
let _browserLoadingSticky = false;
let _browserNavEpoch = 0;
let _lastBrowserElsSig = '';
let _lastBrowserLogsSig = '';

function _setBrowserLoadingBar(on) {
  const bar = document.getElementById('browserLoadBar');
  if (!bar) return;
  bar.classList.toggle('active', Boolean(on));
}

function _kickBrowserLiveFrame() {
  if (_browserFrameTimer) {
    clearTimeout(_browserFrameTimer);
    _browserFrameTimer = null;
  }
  if (!_browserFrameInFlight) {
    _pullBrowserLiveFrame();
  }
}

async function _pullBrowserLiveFrame() {
  const area = document.getElementById('browserArea');
  if (!area || area.style.display === 'none' || document.hidden) return;
  if (_browserFrameInFlight) return;
  _browserFrameInFlight = true;
  let loadHdr = false;
  const myEpoch = _browserNavEpoch;
  try {
    const res = await fetch('/api/browser/frame?t=' + Date.now(), { cache: 'no-store' });
    if (res.status === 200 && myEpoch === _browserNavEpoch) {
      const urlHdr = res.headers.get('x-decia-browser-url') || '';
      loadHdr = res.headers.get('x-decia-browser-loading') === '1';
      if (!_browserLoadingSticky) _setBrowserLoadingBar(loadHdr);
      const urlInput = document.getElementById('browserUrlInput');
      if (urlInput && urlHdr && document.activeElement !== urlInput && urlInput.value !== urlHdr) {
        urlInput.value = urlHdr;
      }
      const blob = await res.blob();
      if (myEpoch !== _browserNavEpoch) {
        // Discard stale frame captured before a newer navigation
      } else if (blob && blob.size > 100) {
        const nextUrl = URL.createObjectURL(blob);
        const liveImg = document.getElementById('browserLiveImg');
        const emptyState = document.getElementById('browserEmptyState');
        const canvasWrap = document.getElementById('browserCanvasWrap');
        if (emptyState) emptyState.style.display = 'none';
        if (canvasWrap && canvasWrap.style.display === 'none') {
          canvasWrap.style.display = 'flex';
          setupBrowserWheelListener();
        }
        if (liveImg) {
          const prevUrl = _browserFrameBlobUrl;
          _browserFrameBlobUrl = nextUrl;
          liveImg.src = nextUrl;
          if (prevUrl) {
            setTimeout(() => { try { URL.revokeObjectURL(prevUrl); } catch (_) {} }, 120);
          }
        } else {
          URL.revokeObjectURL(nextUrl);
        }
      }
    }
  } catch (_) {}
  finally {
    _browserFrameInFlight = false;
    const area2 = document.getElementById('browserArea');
    if (area2 && area2.style.display !== 'none' && browserPollInterval !== null) {
      const nextDelay = (loadHdr || _browserLoadingSticky) ? 320 : ((currentBrowserState && currentBrowserState.is_active) ? 900 : 1800);
      _browserFrameTimer = setTimeout(_pullBrowserLiveFrame, nextDelay);
    }
  }
}

function _scheduleNextBrowserPoll() {
  stopBrowserPolling();
  const browserArea = document.getElementById('browserArea');
  if (!browserArea || browserArea.style.display === 'none') return;
  browserPollInterval = setTimeout(async function tick() {
    browserPollInterval = null;
    const area = document.getElementById('browserArea');
    if (!area || area.style.display === 'none') return;
    await fetchBrowserState(true);
    if (area.style.display !== 'none') {
      browserPollInterval = setTimeout(tick, 2200);
    }
  }, 2200);
  _pullBrowserLiveFrame();
}

let _childBrowserSupported = null;
let _childBrowserActive = false;
let _lastChildBoundsSig = '';
let _childBoundsRaf = null;
let _childStateTimer = null;
let _childObserversBound = false;

async function _detectChildBrowser() {
  try {
    const res = await fetch('/api/browser/child/state', { cache: 'no-store' });
    if (res.ok) {
      const d = await res.json();
      _childBrowserSupported = Boolean(d && d.supported);
      _childBrowserActive = Boolean(d && d.active);
      return d;
    }
  } catch (_) {}
  _childBrowserSupported = false;
  return null;
}

function _isChildBrowserObscured() {
  const area = document.getElementById('browserArea');
  if (!area || area.style.display === 'none' || document.hidden) return true;
  if (document.body.classList.contains('compose-collapsed')) return true;
  if (document.body.classList.contains('resizing') || window._browserDrawerResizing) return true;
  if (document.querySelector('.modal-overlay.open, .image-lightbox-overlay.open, .diff-modal-overlay.open, .pv-overlay.open, .skill-modal-overlay.open, .terminal-modal-overlay.open, #sessMenu.open, .sess-mini, .proj-pop.open')) return true;
  const ctx = document.querySelector('.decia-ctx-menu');
  if (ctx && ctx.style.display !== 'none' && ctx.offsetParent !== null) return true;
  const pnCtx = document.querySelector('.pn-ctx-menu');
  if (pnCtx && pnCtx.style.display !== 'none' && pnCtx.offsetParent !== null) return true;
  return false;
}

function _getChildViewportRect() {
  const vp = document.getElementById('browserViewportContainer');
  if (!vp) return { x: 0, y: 0, w: 0, h: 0 };
  const r = vp.getBoundingClientRect();
  return {
    x: Math.round(r.left),
    y: Math.round(r.top + 3),
    w: Math.max(0, Math.round(r.width)),
    h: Math.max(0, Math.round(r.height - 3))
  };
}

function _syncChildBrowserBounds(forceHide = false) {
  if (!_childBrowserSupported || !_childBrowserActive) return;
  const obscured = forceHide || _isChildBrowserObscured();
  const rect = obscured ? { x: 0, y: 0, w: 0, h: 0 } : _getChildViewportRect();
  const visible = !obscured && rect.w >= 20 && rect.h >= 20;
  const sig = `${rect.x},${rect.y},${rect.w},${rect.h},${visible ? 1 : 0}`;
  if (sig === _lastChildBoundsSig) return;
  _lastChildBoundsSig = sig;
  fetch('/api/browser/child/bounds', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ x: rect.x, y: rect.y, w: rect.w, h: rect.h, visible })
  }).catch(() => {});
}

function _scheduleChildBrowserBounds() {
  if (_childBoundsRaf) return;
  _childBoundsRaf = requestAnimationFrame(() => {
    _childBoundsRaf = null;
    _syncChildBrowserBounds();
  });
}

function _bindChildBrowserObservers() {
  if (_childObserversBound) return;
  _childObserversBound = true;
  window.addEventListener('resize', () => { _lastChildBoundsSig = ''; _scheduleChildBrowserBounds(); }, { passive: true });
  document.addEventListener('visibilitychange', _scheduleChildBrowserBounds);
  if (typeof ResizeObserver !== 'undefined') {
    const ro = new ResizeObserver(_scheduleChildBrowserBounds);
    const vp = document.getElementById('browserViewportContainer');
    const col = document.getElementById('composeCol');
    const drw = document.getElementById('browserDrawer');
    if (vp) ro.observe(vp);
    if (col) ro.observe(col);
    if (drw) ro.observe(drw);
  }
  const mo = new MutationObserver(_scheduleChildBrowserBounds);
  mo.observe(document.body, { attributes: true, subtree: true, attributeFilter: ['class', 'style'] });
}

function _stopChildBrowserPoll() {
  if (_childStateTimer) {
    clearTimeout(_childStateTimer);
    _childStateTimer = null;
  }
}

function _pollChildBrowserState() {
  _stopChildBrowserPoll();
  const area = document.getElementById('browserArea');
  if (!area || area.style.display === 'none') return;
  _childStateTimer = setTimeout(async function tick() {
    _childStateTimer = null;
    const area2 = document.getElementById('browserArea');
    if (!area2 || area2.style.display === 'none') return;
    try {
      const res = await fetch('/api/browser/child/state', { cache: 'no-store' });
      if (res.ok) {
        const st = await res.json();
        _childBrowserActive = Boolean(st && st.active);
        const urlInput = document.getElementById('browserUrlInput');
        if (urlInput && st.url && document.activeElement !== urlInput && urlInput.value !== st.url) {
          urlInput.value = st.url;
        }
        _setBrowserLoadingBar(Boolean(st.loading));
        const statusDot = document.getElementById('browserStatusDot');
        const statusText = document.getElementById('browserStatusText');
        const activeDot = document.getElementById('browserActiveDot');
        const emptyState = document.getElementById('browserEmptyState');
        const canvasWrap = document.getElementById('browserCanvasWrap');
        if (activeDot) activeDot.style.display = _childBrowserActive ? 'inline-block' : 'none';
        if (_childBrowserActive) {
          if (emptyState) emptyState.style.display = 'none';
          if (canvasWrap) canvasWrap.style.display = 'none';
          if (statusDot) statusDot.className = 'browser-status-dot ' + (st.loading ? 'busy' : 'active');
          if (statusText) statusText.textContent = st.loading ? 'Loading…' : 'Native';
          _scheduleChildBrowserBounds();
        } else {
          if (emptyState) emptyState.style.display = 'flex';
          if (canvasWrap) canvasWrap.style.display = 'none';
          if (statusDot) statusDot.className = 'browser-status-dot';
          if (statusText) statusText.textContent = 'Idle';
        }
      }
    } catch (_) {}
    if (area2.style.display !== 'none') {
      _childStateTimer = setTimeout(tick, 500);
    }
  }, 150);
}

async function browserReloadPage() {
  if (_childBrowserSupported) {
    if (_childBrowserActive) {
      await fetch('/api/browser/child/reload', { method: 'POST' }).catch(() => {});
      _setBrowserLoadingBar(true);
      _pollChildBrowserState();
    } else {
      browserNavigateFromInput();
    }
    return;
  }
  fetchBrowserState();
}

async function startBrowserPolling() {
  if (_childBrowserSupported === null) {
    await _detectChildBrowser();
  }
  if (_childBrowserSupported) {
    stopBrowserPolling();
    _bindChildBrowserObservers();
    _lastChildBoundsSig = '';
    _syncChildBrowserBounds();
    _pollChildBrowserState();
    return;
  }
  fetchBrowserState();
  _scheduleNextBrowserPoll();
}

function stopBrowserPolling() {
  _stopChildBrowserPoll();
  if (browserPollInterval) {
    clearTimeout(browserPollInterval);
    browserPollInterval = null;
  }
  if (_browserFrameTimer) {
    clearTimeout(_browserFrameTimer);
    _browserFrameTimer = null;
  }
}

async function fetchBrowserState(isPoll = false) {
  if (isPoll && _browserFetchInFlight) return;
  _browserFetchInFlight = true;
  try {
    const res = await fetch('/api/browser/state');
    if (!res.ok) return;
    const state = await res.json();
    renderBrowserState(state, isPoll);
  } catch (err) {
    if (!isPoll) console.error('Fetch browser state error:', err);
  } finally {
    _browserFetchInFlight = false;
  }
}

function renderBrowserState(state, isPoll = false) {
  currentBrowserState = state;
  const urlInput = document.getElementById('browserUrlInput');
  const statusDot = document.getElementById('browserStatusDot');
  const statusText = document.getElementById('browserStatusText');
  const emptyState = document.getElementById('browserEmptyState');
  const canvasWrap = document.getElementById('browserCanvasWrap');
  const liveImg = document.getElementById('browserLiveImg');
  const activeDot = document.getElementById('browserActiveDot');
  const elCount = document.getElementById('browserElementCount');
  const logCount = document.getElementById('browserLogCount');

  if (activeDot) activeDot.style.display = state.is_active ? 'inline-block' : 'none';
  if (!state.is_active) {
    _browserLoadingSticky = false;
    if (typeof _setBrowserLoadingBar === 'function') _setBrowserLoadingBar(false);
  }

  if (urlInput) {
    urlInput.setAttribute('autocomplete', 'off');
    urlInput.setAttribute('autocorrect', 'off');
    urlInput.setAttribute('autocapitalize', 'off');
    urlInput.setAttribute('spellcheck', 'false');
    if (state.url && document.activeElement !== urlInput) {
      if (!state.url.startsWith('chrome-error://') && state.url !== 'about:blank') {
        urlInput.value = state.url;
      }
    }
  }

  if (statusDot) {
    statusDot.className = 'browser-status-dot ' + (state.is_active ? 'active' : '');
  }
  if (statusText) {
    let act = state.last_action || 'Active';
    if (act.startsWith('Navigated to ')) act = 'Navigated';
    statusText.textContent = state.is_active ? act : 'Idle';
  }

  if (state.screenshot && state.screenshot.length > 50) {
    if (emptyState) emptyState.style.display = 'none';
    if (canvasWrap) {
      canvasWrap.style.display = 'flex';
      setupBrowserWheelListener();
    }
    if (liveImg && (!isPoll || !_browserFrameBlobUrl) && liveImg.src !== state.screenshot) {
      liveImg.src = state.screenshot;
    }
    if (liveImg) liveImg.removeAttribute('title');
  } else {
    if (emptyState) emptyState.style.display = 'flex';
    if (canvasWrap) canvasWrap.style.display = 'none';
  }

  renderBrowserElements(state.elements || []);
  renderBrowserLogs(state.network_logs || []);

  if (elCount) elCount.textContent = (state.elements || []).length;
  if (logCount) logCount.textContent = (state.network_logs || []).length;
}

function renderBrowserElements(elements) {
  const list = document.getElementById('browserElementsList');
  const empty = document.getElementById('browserEmptyElementsMsg');
  if (!list) return;
  const sig = (elements && elements.length)
    ? elements.length + ':' + elements.map(e => `${e.index}|${e.role}|${e.text}`).join('~')
    : '0';
  if (sig === _lastBrowserElsSig) return;
  _lastBrowserElsSig = sig;
  list.innerHTML = '';
  if (!elements || elements.length === 0) {
    if (empty) empty.style.display = 'block';
    return;
  }
  if (empty) empty.style.display = 'none';

  elements.forEach(el => {
    const item = document.createElement('div');
    item.className = 'browser-interactive-item';

    const left = document.createElement('div');
    left.style.display = 'flex';
    left.style.alignItems = 'center';
    left.style.gap = '0.4rem';
    left.style.overflow = 'hidden';

    const badge = document.createElement('span');
    badge.className = 'browser-item-badge';
    badge.textContent = `[${el.index}]`;

    const role = document.createElement('span');
    role.className = 'browser-item-role';
    role.textContent = (el.role === 'a') ? 'link' : el.role;

    const text = document.createElement('span');
    text.className = 'browser-item-text';
    text.textContent = el.text || '—';
    text.title = el.text;

    left.appendChild(badge);
    left.appendChild(role);
    left.appendChild(text);

    const right = document.createElement('div');
    right.style.display = 'flex';
    right.style.alignItems = 'center';
    right.style.gap = '0.3rem';
    right.style.flexShrink = '0';

    const clickBtn = document.createElement('button');
    clickBtn.type = 'button';
    clickBtn.className = 'browser-item-act-btn';
    clickBtn.textContent = 'Click';
    clickBtn.onclick = (e) => {
      e.stopPropagation();
      browserClick(el.index);
    };
    right.appendChild(clickBtn);

    const rLow = (el.role || '').toLowerCase();
    if (rLow.includes('input') || rLow.includes('textbox') || rLow.includes('search') || rLow.includes('textarea') || rLow.includes('combobox')) {
      const typeBtn = document.createElement('button');
      typeBtn.type = 'button';
      typeBtn.className = 'browser-item-act-btn';
      typeBtn.textContent = 'Type';
      typeBtn.onclick = async (e) => {
        e.stopPropagation();
        const desc = `[${el.index}] ${el.text ? `"${el.text}"` : el.role}`;
        const txt = await showBrowserCustomPrompt(desc);
        if (txt != null && txt.trim() !== '') {
          browserType(el.index, txt);
        }
      };
      right.appendChild(typeBtn);
    }

    item.appendChild(left);
    item.appendChild(right);
    list.appendChild(item);
  });
}

function renderBrowserLogs(logs) {
  const list = document.getElementById('browserLogsList');
  const empty = document.getElementById('browserEmptyLogsMsg');
  if (!list) return;
  list.innerHTML = '';
  if (!logs || logs.length === 0) {
    if (empty) empty.style.display = 'block';
    return;
  }
  if (empty) empty.style.display = 'none';

  logs.slice().reverse().forEach(l => {
    const item = document.createElement('div');
    item.className = 'browser-log-item';

    const status = document.createElement('span');
    const s = l.status || 0;
    if (s === 0 || (l.mime_type && l.mime_type.includes('Failed'))) {
      status.className = 'browser-log-status s5xx';
      status.textContent = 'Failed';
    } else {
      status.className = 'browser-log-status ' + (s >= 500 ? 's5xx' : s >= 400 ? 's4xx' : s >= 300 ? 's3xx' : 's2xx');
      status.textContent = s || '...';
    }

    const method = document.createElement('span');
    method.className = 'browser-log-method';
    method.textContent = l.method || 'GET';

    const url = document.createElement('span');
    url.className = 'browser-log-url';
    url.textContent = l.url;
    url.title = l.url;

    item.appendChild(status);
    item.appendChild(method);
    item.appendChild(url);
    list.appendChild(item);
  });
}

async function browserNavigate(url) {
  if (!url || !url.trim()) return;
  let target = url.trim();
  if (!target.startsWith('http://') && !target.startsWith('https://') && !target.startsWith('file://')) {
    if (/^[a-zA-Z]:[\\/]/.test(target)) {
      target = 'file:///' + target.replace(/\\/g, '/');
    } else {
      target = 'https://' + target;
    }
  }
  const statusDot = document.getElementById('browserStatusDot');
  const statusText = document.getElementById('browserStatusText');
  if (statusDot) statusDot.className = 'browser-status-dot busy';
  if (statusText) statusText.textContent = 'Navigating...';
  if (_childBrowserSupported === null) {
    await _detectChildBrowser();
  }
  if (_childBrowserSupported) {
    _bindChildBrowserObservers();
    const rect = _getChildViewportRect();
    const emptyState = document.getElementById('browserEmptyState');
    const canvasWrap = document.getElementById('browserCanvasWrap');
    if (emptyState) emptyState.style.display = 'none';
    if (canvasWrap) canvasWrap.style.display = 'none';
    _setBrowserLoadingBar(true);
    try {
      const ep = _childBrowserActive ? '/api/browser/child/navigate' : '/api/browser/child/open';
      const body = _childBrowserActive
        ? { url: target }
        : { url: target, x: rect.x, y: rect.y, w: Math.max(100, rect.w), h: Math.max(100, rect.h) };
      await fetch(ep, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body)
      });
      _childBrowserActive = true;
      const activeDot = document.getElementById('browserActiveDot');
      if (activeDot) activeDot.style.display = 'inline-block';
      _lastChildBoundsSig = '';
      _scheduleChildBrowserBounds();
      _pollChildBrowserState();
    } catch (err) {
      console.error('Child navigate error:', err);
    }
    return;
  }
  try {
    const res = await fetch('/api/browser/navigate', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ url: target })
    });
    const data = await res.json();
    if (data.ok && data.state) {
      renderBrowserState(data.state);
    } else if (data.error) {
      if (typeof showToast === 'function') showToast('Browser: ' + data.error);
    }
  } catch (err) {
    console.error('Navigate error:', err);
  } finally {
    fetchBrowserState();
    _kickBrowserLiveFrame();
  }
}

function browserNavigateFromInput() {
  const inp = document.getElementById('browserUrlInput');
  if (inp && inp.value.trim()) {
    browserNavigate(inp.value.trim());
  }
}

async function browserClick(index, x, y) {
  const statusDot = document.getElementById('browserStatusDot');
  const statusText = document.getElementById('browserStatusText');
  if (statusDot) statusDot.className = 'browser-status-dot busy';
  if (statusText) statusText.textContent = (x != null && y != null) ? `Clicking (${x}, ${y})...` : `Clicking [${index}]...`;
  try {
    const payload = (x != null && y != null) ? { x, y } : { index: parseInt(index, 10) };
    const res = await fetch('/api/browser/click', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    const data = await res.json();
    if (data.ok && data.state) {
      renderBrowserState(data.state);
    }
  } catch (err) {
    console.error('Click error:', err);
  } finally {
    setTimeout(() => fetchBrowserState(true), 220);
  }
}

async function browserType(index, text, pressEnter = true) {
  const statusDot = document.getElementById('browserStatusDot');
  const statusText = document.getElementById('browserStatusText');
  if (statusDot) statusDot.className = 'browser-status-dot busy';
  if (statusText) statusText.textContent = `Typing into [${index}]...`;
  try {
    const res = await fetch('/api/browser/type', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ index: parseInt(index, 10), text, press_enter: pressEnter })
    });
    const data = await res.json();
    if (data.ok && data.state) {
      renderBrowserState(data.state);
    }
  } catch (err) {
    console.error('Type error:', err);
  } finally {
    setTimeout(() => fetchBrowserState(true), 220);
  }
}

let browserPromptResolver = null;

function showBrowserCustomPrompt(label, defaultVal = '') {
  return new Promise((resolve) => {
    browserPromptResolver = resolve;
    const modal = document.getElementById('browserPromptModal');
    const lbl = document.getElementById('browserPromptLabel');
    const inp = document.getElementById('browserPromptInput');
    if (lbl) lbl.textContent = label;
    if (inp) {
      inp.value = defaultVal;
      if (modal) modal.classList.add('open');
      setTimeout(() => inp.focus(), 60);
    }
  });
}

function closeBrowserPromptModal() {
  const modal = document.getElementById('browserPromptModal');
  if (modal) modal.classList.remove('open');
  if (browserPromptResolver) {
    browserPromptResolver(null);
    browserPromptResolver = null;
  }
}

function submitBrowserPromptModal() {
  const modal = document.getElementById('browserPromptModal');
  const inp = document.getElementById('browserPromptInput');
  const val = inp ? inp.value : '';
  if (modal) modal.classList.remove('open');
  if (browserPromptResolver) {
    browserPromptResolver(val);
    browserPromptResolver = null;
  }
}

async function browserScroll(direction) {
  try {
    const res = await fetch('/api/browser/scroll', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ direction })
    });
    const data = await res.json();
    if (data.ok && data.state) {
      renderBrowserState(data.state);
      const wrap = document.getElementById('browserCanvasWrap');
      if (wrap) {
        if (direction === 'down') {
          wrap.scrollTop = 0;
        } else if (direction === 'up') {
          wrap.scrollTop = Math.max(0, wrap.scrollHeight - wrap.clientHeight);
        }
      }
    }
  } catch (err) {
    console.error('Scroll error:', err);
  }
}

let _browserClickToken = 0;
let _browserHistBusy = false;

async function browserGoHistory(delta) {
  if (_childBrowserSupported) {
    const d = delta < 0 ? -1 : 1;
    await fetch('/api/browser/child/history', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ delta: d })
    }).catch(() => {});
    _setBrowserLoadingBar(true);
    _pollChildBrowserState();
    return;
  }
  if (_browserHistBusy) return;
  _browserHistBusy = true;
  const d = delta < 0 ? -1 : 1;
  _browserNavEpoch++;
  _browserLoadingSticky = true;
  if (typeof _setBrowserLoadingBar === 'function') _setBrowserLoadingBar(true);
  const myTok = ++_browserClickToken;
  try {
    const res = await fetch('/api/browser/history', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ delta: d })
    });
    const data = await res.json().catch(() => ({}));
    if (data && data.moved) {
      const urlInput = document.getElementById('browserUrlInput');
      if (urlInput && data.url) urlInput.value = data.url;
      _kickBrowserLiveFrame();
      setTimeout(() => _kickBrowserLiveFrame(), 250);
      setTimeout(() => _kickBrowserLiveFrame(), 650);
      setTimeout(() => fetchBrowserState(true), 900);
    }
  } catch (err) {
    console.error('History nav error:', err);
  } finally {
    _browserHistBusy = false;
    setTimeout(() => {
      if (myTok === _browserClickToken) {
        _browserLoadingSticky = false;
        if (typeof _setBrowserLoadingBar === 'function') _setBrowserLoadingBar(false);
      }
    }, 650);
  }
}

async function browserCloseSession() {
  _browserLoadingSticky = false;
  if (typeof _setBrowserLoadingBar === 'function') _setBrowserLoadingBar(false);
  if (_childBrowserSupported) {
    await fetch('/api/browser/child/close', { method: 'POST' }).catch(() => {});
    _childBrowserActive = false;
    const activeDot = document.getElementById('browserActiveDot');
    if (activeDot) activeDot.style.display = 'none';
    _lastChildBoundsSig = '';
    const urlInput = document.getElementById('browserUrlInput');
    if (urlInput) urlInput.value = '';
    const emptyState = document.getElementById('browserEmptyState');
    const canvasWrap = document.getElementById('browserCanvasWrap');
    const statusDot = document.getElementById('browserStatusDot');
    const statusText = document.getElementById('browserStatusText');
    if (emptyState) emptyState.style.display = 'flex';
    if (canvasWrap) canvasWrap.style.display = 'none';
    if (statusDot) statusDot.className = 'browser-status-dot';
    if (statusText) statusText.textContent = 'Idle';
    return;
  }
  try {
    await fetch('/api/browser/close', { method: 'POST' });
    _browserLoadingSticky = false;
    if (typeof _setBrowserLoadingBar === 'function') _setBrowserLoadingBar(false);
    fetchBrowserState();
  } catch (err) {
    console.error('Close error:', err);
  }
}

async function handleBrowserCanvasClick(e) {
  const img = document.getElementById('browserLiveImg');
  if (!img) return;
  try { img.focus({ preventScroll: true }); } catch (_) {}
  const rect = img.getBoundingClientRect();
  if (!rect.width || !rect.height) return;
  const natW = img.naturalWidth || 1080;
  const natH = img.naturalHeight || 1350;
  const clickX = Math.round((e.clientX - rect.left) * (natW / rect.width));
  const clickY = Math.round((e.clientY - rect.top) * (natH / rect.height));

  // Instant expanding click ripple right where the user clicked
  const cursor = document.getElementById('browserCursorOverlay');
  if (cursor) {
    cursor.classList.remove('ripple');
    cursor.style.left = (e.clientX - rect.left) + 'px';
    cursor.style.top = (e.clientY - rect.top) + 'px';
    void cursor.offsetWidth;
    cursor.classList.add('ripple');
  }

  const myTok = ++_browserClickToken;
  _browserLoadingSticky = true;
  _setBrowserLoadingBar(true);
  const statusDot = document.getElementById('browserStatusDot');
  const statusText = document.getElementById('browserStatusText');
  if (statusDot) statusDot.className = 'browser-status-dot busy';
  if (statusText) statusText.textContent = `Clicking (${clickX}, ${clickY})...`;

  try {
    await fetch('/api/browser/fast_click', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ x: clickX, y: clickY })
    });
    _kickBrowserLiveFrame();
    setTimeout(() => _kickBrowserLiveFrame(), 180);
  } catch (err) {
    console.error('Fast click error:', err);
  } finally {
    setTimeout(() => {
      if (myTok === _browserClickToken) {
        _browserLoadingSticky = false;
        _setBrowserLoadingBar(false);
        if (statusDot) statusDot.className = 'browser-status-dot active';
        if (statusText) statusText.textContent = 'Live';
      }
    }, 320);
  }
}

async function handleBrowserCanvasKey(e) {
  if (!e) return;
  const k = e.key || '';
  if (!k || k === 'Control' || k === 'Shift' || k === 'Alt' || k === 'Meta') return;
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  e.preventDefault();
  e.stopPropagation();
  const isPrintable = k.length === 1 && k !== ' ';
  try {
    await fetch('/api/browser/key', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(isPrintable ? { key: '', text: k } : { key: k, text: null })
    });
    _kickBrowserLiveFrame();
  } catch (_) {}
}

function toggleBrowserDrawer() {
  const drawer = document.getElementById('browserDrawer');
  if (drawer) {
    drawer.classList.toggle('collapsed');
    if (typeof _scheduleChildBrowserBounds === 'function') {
      _lastChildBoundsSig = '';
      _scheduleChildBrowserBounds();
      setTimeout(() => { _lastChildBoundsSig = ''; _scheduleChildBrowserBounds(); }, 230);
    }
  }
}

function initBrowserDrawerResize() {
  const resizer = document.getElementById('browserDrawerResizer');
  const drawer = document.getElementById('browserDrawer');
  const body = document.getElementById('browserDrawerBody');
  if (!resizer || !drawer || !body || resizer._hasResizeInit) return;
  resizer._hasResizeInit = true;

  let startY = 0;
  let startHeight = 0;

  function onMouseMove(e) {
    const deltaY = startY - e.clientY;
    const viewport = document.getElementById('browserViewportContainer');
    const maxH = viewport && viewport.parentElement ? Math.round(viewport.parentElement.clientHeight * 0.65) : 380;
    const newH = Math.max(50, Math.min(maxH, startHeight + deltaY));
    body.style.height = newH + 'px';
    if (drawer.classList.contains('collapsed')) {
      drawer.classList.remove('collapsed');
    }
    if (drawer.classList.contains('maximized')) {
      drawer.classList.remove('maximized');
    }
  }

  function onMouseUp() {
    window._browserDrawerResizing = false;
    resizer.classList.remove('dragging');
    document.removeEventListener('mousemove', onMouseMove);
    document.removeEventListener('mouseup', onMouseUp);
    if (typeof _scheduleChildBrowserBounds === 'function') {
      _lastChildBoundsSig = '';
      _scheduleChildBrowserBounds();
    }
  }

  resizer.addEventListener('mousedown', (e) => {
    e.preventDefault();
    window._browserDrawerResizing = true;
    if (typeof _syncChildBrowserBounds === 'function') _syncChildBrowserBounds(true);
    startY = e.clientY;
    startHeight = body.getBoundingClientRect().height || 120;
    resizer.classList.add('dragging');
    document.addEventListener('mousemove', onMouseMove);
    document.addEventListener('mouseup', onMouseUp);
  });
}

function switchDrawerTab(tab) {
  const tabEl = document.getElementById('drawerTabElements');
  const tabLog = document.getElementById('drawerTabLogs');
  const paneEl = document.getElementById('drawerPaneElements');
  const paneLog = document.getElementById('drawerPaneLogs');
  if (tab === 'logs') {
    if (tabEl) tabEl.classList.remove('active');
    if (tabLog) tabLog.classList.add('active');
    if (paneEl) paneEl.style.display = 'none';
    if (paneLog) paneLog.style.display = 'block';
  } else {
    if (tabLog) tabLog.classList.remove('active');
    if (tabEl) tabEl.classList.add('active');
    if (paneLog) paneLog.style.display = 'none';
    if (paneEl) paneEl.style.display = 'block';
  }
}

try { initSettingsAutoSave(); } catch(e){}
try { refreshProjectMindState(); } catch(e){}

// ── Hybrid Vector Semantic Search Download & Status Manager ─────────────────
let _semanticPollTimer = null;
let _semanticLastState = null;
let _selectedSemanticModelId = null;

function formatBytesMB(bytes) {
  if (!bytes || bytes <= 0) return '0 MB';
  return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
}

function updateSemanticConfirmButton(st) {
  const btn = document.getElementById('semanticConfirmDownloadBtn');
  if (!btn || !st || !Array.isArray(st.models)) return;
  const m = st.models.find(x => x.id === _selectedSemanticModelId) || st.models[0];
  if (!m) return;

  if (m.installed) {
    btn.innerHTML = '<span lang-en>Enable</span><span lang-fa>فعالسازی</span>';
    btn.disabled = false;
    btn.style.opacity = '';
    btn.style.cursor = '';
  } else {
    btn.textContent = tUi('Download & Enable');
    const ready = Boolean(m.probed && m.available);
    btn.disabled = !ready;
    btn.style.opacity = ready ? '' : '0.5';
    btn.style.cursor = ready ? '' : 'not-allowed';
  }
}

function selectSemanticModel(id) {
  _selectedSemanticModelId = id;
  if (_semanticLastState) {
    renderSemanticModelList(_semanticLastState);
  }
}

function renderSemanticModelList(st) {
  const listEl = document.getElementById('semanticModelList');
  if (!listEl || !st || !Array.isArray(st.models)) return;

  if (!_selectedSemanticModelId || !st.models.some(m => m.id === _selectedSemanticModelId)) {
    const installedModel = st.models.find(m => m.installed);
    _selectedSemanticModelId = (st.model_id && st.models.some(m => m.id === st.model_id))
      ? st.model_id
      : (installedModel ? installedModel.id : st.models[st.models.length - 1].id);
  }

  const isFa = (document.documentElement.getAttribute('data-lang') === 'fa');
  listEl.innerHTML = st.models.map(m => {
    const selected = m.id === _selectedSemanticModelId;
    const title = tUi(m.label_en);
    const desc = tUi(m.desc_en);
    let sizeHtml = '';
    if (m.installed) {
      const tag = tUi('Installed');
      sizeHtml = `<span class="semantic-model-size installed">${formatBytesMB(m.local_bytes)} · ${tag}</span>`;
    } else if (!m.probed) {
      sizeHtml = `<span class="semantic-model-size">${tUi('Calculating...')}</span>`;
    } else if (m.available) {
      sizeHtml = `<span class="semantic-model-size">${formatBytesMB(m.remote_bytes)}</span>`;
    } else {
      sizeHtml = `<span class="semantic-model-size unavailable">${tUi('Unavailable')}</span>`;
    }
    return `
      <label class="semantic-model-row${selected ? ' selected' : ''}" onclick="selectSemanticModel('${m.id}')">
        <div class="semantic-model-info">
          <div class="semantic-model-title">${title}</div>
          <div class="semantic-model-desc">${desc}</div>
        </div>
        <div class="semantic-model-right">
          ${sizeHtml}
          <input type="radio" class="semantic-model-radio" name="semanticModelChoice" value="${m.id}" ${selected ? 'checked' : ''} onchange="selectSemanticModel('${m.id}')" />
        </div>
      </label>
    `;
  }).join('');

  updateSemanticConfirmButton(st);
}

function renderSemanticToast(st) {
  _semanticLastState = st;
  const toast = document.getElementById('semanticDownloadToast');
  const chk = document.getElementById('vectorSemanticToggle');
  const semActive = Boolean(st && st.enabled && st.installed);
  if (chk) {
    chk.checked = semActive;
    syncSwitchStatusLabels(chk.closest('label'));
  }
  if (typeof MIND_STATE !== 'undefined') {
    MIND_STATE.semantic_search_active = semActive;
    if (!semActive) MIND_STATE.force_semantic_search = false;
    if (typeof syncMindForceSemanticUI === 'function') syncMindForceSemanticUI();
  }
  if (!toast || !st) return;

  if (st.downloading || (!st.installed && (st.paused || st.has_partial))) {
    toast.style.display = 'block';
    const pct = Math.min(100, Math.max(0, Math.round(st.progress_pct || 0)));
    const pctEl = document.getElementById('semanticDlPct');
    const bytesEl = document.getElementById('semanticDlBytes');
    const barEl = document.getElementById('semanticDlBar');
    const lblEl = document.getElementById('semanticDlLabel');
    const pauseBtn = document.getElementById('semanticDlPauseBtn');
    const pauseIcon = document.getElementById('semanticDlPauseIcon');
    const pauseText = document.getElementById('semanticDlPauseText');

    if (pctEl) pctEl.textContent = pct + '%';
    if (bytesEl) bytesEl.textContent = formatBytesMB(st.downloaded_bytes) + ' / ' + formatBytesMB(st.total_bytes);
    if (barEl) barEl.style.width = pct + '%';

    if (st.downloading) {
      if (lblEl) lblEl.innerHTML = '<span lang-en>Downloading model</span><span lang-fa>در حال دانلود مدل</span>';
      if (pauseBtn) { pauseBtn.classList.remove('continue'); pauseBtn.classList.add('pause'); }
      if (pauseIcon) pauseIcon.innerHTML = '<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>';
      if (pauseText) pauseText.innerHTML = '<span lang-en>Pause</span><span lang-fa>توقف</span>';
    } else {
      if (lblEl) lblEl.innerHTML = '<span lang-en>Download paused</span><span lang-fa>دانلود متوقف شد</span>';
      if (pauseBtn) { pauseBtn.classList.remove('pause'); pauseBtn.classList.add('continue'); }
      if (pauseIcon) pauseIcon.innerHTML = '<polygon points="6 4 20 12 6 20 6 4"/>';
      if (pauseText) pauseText.innerHTML = '<span lang-en>Continue</span><span lang-fa>ادامه</span>';
    }
  } else {
    toast.style.display = 'none';
  }

  if (st.downloading) {
    startSemanticPolling();
  } else {
    stopSemanticPolling();
  }
}

function startSemanticPolling() {
  if (_semanticPollTimer) return;
  _semanticPollTimer = setInterval(async () => {
    try {
      const r = await fetch('/api/semantic/status', { cache: 'no-store' });
      if (!r.ok) return;
      const st = await r.json();
      renderSemanticToast(st);
      if (st.installed && st.enabled) {
        stopSemanticPolling();
        if (typeof notify === 'function') {
          notify(t('Semantic search model ready & enabled.', 'مدل جستجوی معنایی با موفقیت دانلود و فعال شد.'));
        }
      } else if (st.error && !st.downloading) {
        stopSemanticPolling();
        if (typeof notify === 'function') notify(st.error);
      }
    } catch (_) {}
  }, 500);
}

function stopSemanticPolling() {
  if (_semanticPollTimer) {
    clearInterval(_semanticPollTimer);
    _semanticPollTimer = null;
  }
}

async function refreshSemanticStatus() {
  try {
    const r = await fetch('/api/semantic/status', { cache: 'no-store' });
    if (!r.ok) return;
    const st = await r.json();
    // On app reopen with incomplete download: toggle stays disabled & toast hidden until user re-enables
    const toast = document.getElementById('semanticDownloadToast');
    const chk = document.getElementById('vectorSemanticToggle');
    if (chk) {
      chk.checked = Boolean(st.enabled && st.installed);
      syncSwitchStatusLabels(chk.closest('label'));
    }
    _semanticLastState = st;
    if (st.downloading || (!st.installed && (st.paused || st.has_partial))) {
      renderSemanticToast(st);
    } else if (toast) {
      toast.style.display = 'none';
    }
  } catch (_) {}
}

async function onVectorSemanticToggleChange(chk) {
  if (!chk) return;
    if (!chk.checked) {
    MIND_STATE.semantic_search_active = false;
    MIND_STATE.force_semantic_search = false;
    if (typeof syncMindForceSemanticUI === 'function') syncMindForceSemanticUI();
    try {
      const r = await fetch('/api/semantic/toggle', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: false })
      });
      if (r.ok) renderSemanticToast(await r.json());
    } catch (_) {}
    return;
  }

  // Keep toggle OFF until chosen model is enabled/downloaded
  chk.checked = false;
  syncSwitchStatusLabels(chk.closest('label'));

  // Open modal immediately if we don't already know of an active/partial download
  const modal = document.getElementById('semanticDownloadModal');
  if (_semanticLastState && !_semanticLastState.has_partial && !_semanticLastState.downloading) {
    _selectedSemanticModelId = _semanticLastState.model_id || _selectedSemanticModelId || null;
    renderSemanticModelList(_semanticLastState);
    if (modal) modal.classList.add('open');
  }

  // User turned it ON: check backend status
  try {
    const r = await fetch('/api/semantic/status', { cache: 'no-store' });
    if (!r.ok) {
      if (modal) modal.classList.add('open');
      return;
    }
    const st = await r.json();
    _semanticLastState = st;

    if (st.has_partial || st.downloading) {
      if (modal) modal.classList.remove('open');
      // Directly resume incomplete download without modal
      const rr = await fetch('/api/semantic/download/resume', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ model_id: st.model_id })
      });
      if (rr.ok) renderSemanticToast(await rr.json());
      return;
    }

    // Show modal (using RAM-cached probe if already completed on startup)
    _selectedSemanticModelId = st.model_id || _selectedSemanticModelId || null;
    renderSemanticModelList(st);
    if (modal) modal.classList.add('open');

    const allProbed = Array.isArray(st.models) && st.models.length > 0 && st.models.every(m => m.probed);
    if (!allProbed) {
      const pr = await fetch('/api/semantic/probe', { method: 'POST' });
      if (pr.ok) {
        const pst = await pr.json();
        _semanticLastState = pst;
        renderSemanticModelList(pst);
      }
    }
  } catch (_) {
    if (modal && _semanticLastState) {
      renderSemanticModelList(_semanticLastState);
      modal.classList.add('open');
    }
  }
}

function cancelSemanticDownloadModal() {
  const modal = document.getElementById('semanticDownloadModal');
  if (modal) modal.classList.remove('open');
  const chk = document.getElementById('vectorSemanticToggle');
  if (chk) {
    chk.checked = false;
    syncSwitchStatusLabels(chk.closest('label'));
  }
}

async function confirmSemanticDownloadModal() {
  const modal = document.getElementById('semanticDownloadModal');
  if (modal) modal.classList.remove('open');
  const modelId = _selectedSemanticModelId;
  const m = _semanticLastState && Array.isArray(_semanticLastState.models)
    ? _semanticLastState.models.find(x => x.id === modelId)
    : null;
  try {
    if (m && m.installed) {
      const r = await fetch('/api/semantic/toggle', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: true, model_id: modelId })
      });
      if (r.ok) renderSemanticToast(await r.json());
    } else {
      const r = await fetch('/api/semantic/download/start', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ model_id: modelId })
      });
      if (r.ok) renderSemanticToast(await r.json());
    }
  } catch (_) {}
}

async function togglePauseSemanticDownload() {
  try {
    const isDownloading = _semanticLastState && _semanticLastState.downloading;
    const url = isDownloading ? '/api/semantic/download/pause' : '/api/semantic/download/resume';
    const r = await fetch(url, { method: 'POST' });
    if (r.ok) renderSemanticToast(await r.json());
  } catch (_) {}
}

async function cancelSemanticDownload() {
  stopSemanticPolling();
  try {
    const r = await fetch('/api/semantic/download/cancel', { method: 'POST' });
    if (r.ok) renderSemanticToast(await r.json());
  } catch (_) {}
}

try { refreshSemanticStatus(); } catch(e){}

// ── Decia Voice Assistant (Wake-word + Whisper GGML Download + Compose Routing) ──
let _voiceLastState = null;
let _selectedVoiceModelId = null;
let _voiceEventSource = null;
let _voicePollTimer = null;
let _voiceStreamInCompose = false;
let _voiceAppFocusedOnWake = false;
let _voiceUtteranceActive = false;

function reportVoiceStreamTarget(inCompose) {
  fetch('/api/voice/stream_target', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ in_compose: Boolean(inCompose) })
  }).catch(() => {});
}

function setComposeTextSilent(el, text) {
  if (!el) return;
  el.textContent = String(text || '');
  el.dispatchEvent(new Event('input', { bubbles: true }));
}

function insertVoiceTranscriptIntoCompose(text, targetSid, opts) {
  const clean = String(text || '').trim();
  if (!clean) return;
  if (opts && opts.sent_as_tip) {
    const tipSid = targetSid || ((typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '');
    if (tipSid && typeof getTips === 'function') {
      const tips = getTips(tipSid);
      tips.push({
        id: opts.tip_id || ('tip_' + Date.now()),
        text: clean,
        ts: Date.now()
      });
      if (typeof renderQueuedTray === 'function') renderQueuedTray();
    }
    return;
  }
  const dispatchText = async () => {
    if (typeof SESS_IS_ARCHIVED !== 'undefined' && SESS_IS_ARCHIVED) {
      if (typeof showArchiveToast === 'function') showArchiveToast();
      return;
    }
    const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const isWorking = Boolean(
      (curSid && typeof SESS_RUNS !== 'undefined' && SESS_RUNS[curSid]) ||
      (typeof WAITING_FOR_EDIT !== 'undefined' && WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === curSid)
    );
    if (curSid && opts && opts.check_dap_tip) {
      try {
        const r = await fetch('/api/agent/tip', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ session_id: curSid, action: 'add_if_dap', text: clean })
        });
        const j = await r.json();
        if (j && j.added_as_tip) {
          if (typeof getTips === 'function') {
            const tips = getTips(curSid);
            tips.push({ id: j.id || ('tip_' + Date.now()), text: clean, ts: Date.now() });
            if (typeof renderQueuedTray === 'function') renderQueuedTray();
          }
          return;
        }
      } catch (_) {}
    }
    if (isWorking) {
      if (typeof getQueue === 'function' && typeof getCurrentQueueId === 'function') {
        const qid = getCurrentQueueId();
        const q = getQueue(qid);
        q.push({
          id: 'q_' + Date.now() + '_' + Math.random().toString(36).slice(2, 6),
          text: clean,
          folders: [],
          railText: clean,
          attachments: [],
          ts: Date.now()
        });
        if (typeof renderQueuePanel === 'function') renderQueuePanel();
        else if (typeof renderQueuedTray === 'function') renderQueuedTray();
        return;
      }
    }
    const el = document.getElementById('composeText');
    if (!el) return;
    el.textContent = clean;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    if (typeof sendMsg === 'function') {
      sendMsg();
    } else {
      el.focus();
    }
  };
  const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  if (targetSid && targetSid !== curSid && typeof openSession === 'function') {
    openSession(targetSid);
    setTimeout(dispatchText, 260);
  } else {
    dispatchText();
  }
}

function handleVoiceAction(data) {
  if (!data || !data.action) return;
  if (data.action === 'new_session') {
    if (typeof newSession === 'function') newSession();
  } else if (data.action === 'switch_session' && data.target_session_id) {
    const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    if (data.target_session_id !== curSid && typeof openSession === 'function') {
      openSession(data.target_session_id);
    }
  } else if (data.action === 'stop_working') {
    const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const running = (curSid && typeof SESS_RUNS !== 'undefined' && SESS_RUNS[curSid]) ||
      (typeof ACTIVE_RUN !== 'undefined' && ACTIVE_RUN && (!curSid || ACTIVE_RUN.sid === curSid));
    if (running && typeof sendBtnClick === 'function') {
      sendBtnClick();
    }
  } else if (data.action === 'open_tab') {
    const tab = data.tab || '';
    if (tab === 'settings' && typeof openModal === 'function') openModal();
    else if (tab.startsWith('settings:') && typeof openModal === 'function') {
      openModal();
      const subTab = tab.slice('settings:'.length);
      if (typeof switchTab === 'function') switchTab(subTab);
    }
    else if (tab === 'projects' && typeof toggleMindDrawer === 'function') toggleMindDrawer();
    else if (tab === 'automations' && typeof toggleAutomationDrawer === 'function') toggleAutomationDrawer();
    else if (tab === 'terminal' && typeof toggleTerminalDrawer === 'function') toggleTerminalDrawer();
    else if (tab === 'browser' && typeof switchRightTab === 'function') switchRightTab('browser');
    else if (tab === 'context') {
      const cw = document.getElementById('ctxWrap');
      const cm = document.getElementById('ctxMeter');
      if (cw) cw.classList.add('open');
      if (cm) cm.focus();
    } else if (tab === 'sessions') {
      const sm = document.getElementById('sessMenu');
      if (sm && !sm.classList.contains('open') && typeof openSessions === 'function') openSessions();
    }
  }
}

let _voiceListenHideTimer = null;
function showVoiceListenPill() {
  if (_voiceListenHideTimer) { clearTimeout(_voiceListenHideTimer); _voiceListenHideTimer = null; }
  let el = document.getElementById('voiceListenPill');
  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  if (!el) {
    el = document.createElement('div');
    el.id = 'voiceListenPill';
    el.className = 'toast-pill voice-listen-pill';
    const txt = document.createElement('span');
    txt.id = 'voiceListenPillText';
    const btn = document.createElement('button');
    btn.id = 'voiceListenCancelBtn';
    btn.type = 'button';
    btn.className = 'voice-listen-cancel';
    btn.addEventListener('click', () => {
      hideVoiceListenPill(true);
      fetch('/api/voice/cancel', { method: 'POST' }).catch(() => {});
    });
    el.appendChild(txt);
    el.appendChild(btn);
    document.body.appendChild(el);
  }
  const txtEl = document.getElementById('voiceListenPillText');
  const btnEl = document.getElementById('voiceListenCancelBtn');
  el.dir = isFa ? 'rtl' : 'ltr';
  if (txtEl) txtEl.textContent = isFa ? 'دشیا در حال گوش دادن به دستور شماست' : 'Decia is listening to your command';
  if (btnEl) btnEl.textContent = isFa ? 'لغو' : 'Cancel';
  el.classList.add('show');
}
function hideVoiceListenPill(immediate) {
  if (_voiceListenHideTimer) { clearTimeout(_voiceListenHideTimer); _voiceListenHideTimer = null; }
  const el = document.getElementById('voiceListenPill');
  if (!el) return;
  if (immediate) {
    el.classList.remove('show');
  } else {
    _voiceListenHideTimer = setTimeout(() => {
      const cur = document.getElementById('voiceListenPill');
      if (cur) cur.classList.remove('show');
    }, 1300);
  }
}

function syncVoiceAssistantStream(enabled) {
  if (enabled) {
    if (_voiceEventSource && _voiceEventSource.readyState !== EventSource.CLOSED) return;
    try {
      const es = new EventSource('/api/voice/events');
      es.onmessage = (ev) => {
        try {
          const data = JSON.parse(ev.data || '{}');
          if (!data) return;
          if (data.ev === 'wake_detected') {
            _voiceUtteranceActive = true;
            _voiceAppFocusedOnWake = document.hasFocus();
            _voiceStreamInCompose = false;
            const composeEl = document.getElementById('composeText');
            if (_voiceAppFocusedOnWake && composeEl && String(composeEl.textContent || '').trim() === '') {
              _voiceStreamInCompose = true;
              reportVoiceStreamTarget(true);
            } else {
              reportVoiceStreamTarget(false);
            }
            const nowMs = Date.now();
            if (!window._lastVoiceWakeChimeAt || (nowMs - window._lastVoiceWakeChimeAt) > 900) {
              window._lastVoiceWakeChimeAt = nowMs;
              playVoiceWakeChime();
            }
            showVoiceListenPill();
          } else if (data.ev === 'voice_stream_partial') {
            if (!_voiceUtteranceActive) return;
            const composeEl = document.getElementById('composeText');
            if (!_voiceStreamInCompose && composeEl && (_voiceAppFocusedOnWake || document.hasFocus()) && String(composeEl.textContent || '').trim() === '') {
              _voiceStreamInCompose = true;
              reportVoiceStreamTarget(true);
            }
            if (_voiceStreamInCompose && composeEl && typeof data.text === 'string') {
              setComposeTextSilent(composeEl, data.text);
            }
          } else if (data.ev === 'voice_done') {
            _voiceUtteranceActive = false;
            _voiceAppFocusedOnWake = false;
            hideVoiceListenPill(Boolean(data.cancelled));
            if (data.cancelled) {
              if (_voiceStreamInCompose) {
                const composeEl = document.getElementById('composeText');
                setComposeTextSilent(composeEl, '');
              }
              _voiceStreamInCompose = false;
              reportVoiceStreamTarget(false);
            }
          } else if (data.ev === 'voice_action') {
            if (_voiceStreamInCompose) {
              const composeEl = document.getElementById('composeText');
              setComposeTextSilent(composeEl, '');
              _voiceStreamInCompose = false;
              reportVoiceStreamTarget(false);
            }
            handleVoiceAction(data);
          } else if (data.ev === 'voice_transcript' && data.text) {
            if (_voiceStreamInCompose) {
              _voiceStreamInCompose = false;
              reportVoiceStreamTarget(false);
              const clean = String(data.text || '').trim();
              const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
              const targetSid = data.target_session_id || '';
              const composeEl = document.getElementById('composeText');
              if (targetSid && targetSid !== curSid && typeof openSession === 'function') {
                setComposeTextSilent(composeEl, '');
                openSession(targetSid);
                setTimeout(() => {
                  const targetEl = document.getElementById('composeText');
                  setComposeTextSilent(targetEl, clean);
                  if (targetEl) targetEl.focus();
                }, 260);
              } else {
                setComposeTextSilent(composeEl, clean);
                if (composeEl) composeEl.focus();
              }
            } else {
              insertVoiceTranscriptIntoCompose(data.text, data.target_session_id || '', data);
            }
          } else if (data.ev === 'voice_disabled_by_transcription') {
            if (typeof handleVoiceDisabledByTranscription === 'function') {
              handleVoiceDisabledByTranscription(data.message_en, data.message_fa);
            }
          } else if (data.ev === 'voice_reenabled_by_transcription') {
            if (typeof handleVoiceReenabledByTranscription === 'function') {
              handleVoiceReenabledByTranscription(data.message_en, data.message_fa);
            }
          } else if (data.ev === 'audio_models_updated') {
            if (Array.isArray(data.audio_models)) {
              window.AUDIO_STATE = {
                transcription_model: (data.transcription_model || '').trim(),
                speech_model: (data.speech_model || '').trim(),
                audio_models: data.audio_models,
              };
            }
            if (typeof updateDualModelPickers === 'function') updateDualModelPickers();
            if (typeof refreshAgentSpeechButtons === 'function') refreshAgentSpeechButtons();
            if (typeof renderProviderNodes === 'function' && typeof getProvidersViewMode === 'function' && getProvidersViewMode() === 'nodes') {
              renderProviderNodes();
            }
            if (data.status === 'error' && data.error && typeof showNativeNotify === 'function') {
              showNativeNotify(data.error);
            }
          }
        } catch (_) {}
      };
      es.onerror = () => {
        if (es.readyState === EventSource.CLOSED) {
          if (_voiceEventSource === es) _voiceEventSource = null;
          setTimeout(() => {
            const chk = document.getElementById('voiceAssistantToggle');
            if (chk && chk.checked) syncVoiceAssistantStream(true);
          }, 3000);
        }
      };
      _voiceEventSource = es;
    } catch (_) {}
  } else if (_voiceEventSource) {
    try { _voiceEventSource.close(); } catch (_) {}
    _voiceEventSource = null;
  }
}

function updateVoiceConfirmButton(st) {
  const btn = document.getElementById('voiceConfirmDownloadBtn');
  if (!btn || !st || !Array.isArray(st.models)) return;
  if (_selectedVoiceModelId === 'voice-online') {
    const ok = Boolean(st.online_available);
    btn.innerHTML = '<span lang-en>Enable</span><span lang-fa>فعالسازی</span>';
    btn.disabled = !ok;
    btn.style.opacity = ok ? '' : '0.5';
    btn.style.cursor = ok ? '' : 'not-allowed';
    return;
  }
  const m = st.models.find(x => x.id === _selectedVoiceModelId);
  if (!m) return;
  if (!m.downloadable) {
    btn.textContent = 'Soon';
    btn.disabled = true;
    btn.style.opacity = '0.5';
    btn.style.cursor = 'not-allowed';
  } else if (m.installed) {
    btn.innerHTML = '<span lang-en>Enable</span><span lang-fa>فعالسازی</span>';
    btn.disabled = false;
    btn.style.opacity = '';
    btn.style.cursor = '';
  } else {
    btn.textContent = tUi('Download & Enable');
    const ready = Boolean(m.probed && m.available);
    btn.disabled = !ready;
    btn.style.opacity = ready ? '' : '0.5';
    btn.style.cursor = ready ? '' : 'not-allowed';
  }
}

function renderVoiceModelList(st) {
  const listEl = document.getElementById('voiceModelList');
  if (!listEl) return;
  const models = (st && Array.isArray(st.models)) ? st.models : [];
  if (!models.length) {
    listEl.innerHTML = '';
    return;
  }
  const appLang = (typeof currentLang !== 'undefined' && currentLang) ? currentLang : (document.body.getAttribute('data-lang') || 'en');
  const isFa = appLang === 'fa';
  const onlineAvail = Boolean(st && st.online_available);
  const onlineValidSel = _selectedVoiceModelId === 'voice-online' && onlineAvail;
  if (!onlineValidSel && (!_selectedVoiceModelId || !models.some(m => m.id === _selectedVoiceModelId && m.downloadable))) {
    const installedM = models.find(m => m.installed && m.downloadable);
    const langMatch = models.find(m => m.lang === appLang && m.downloadable);
    const savedOnline = (st && st.model_id === 'voice-online' && onlineAvail);
    const savedMatch = (!savedOnline && st && st.model_id) ? models.find(m => m.id === st.model_id && m.downloadable) : null;
    const firstEnabled = models.find(m => m.downloadable);
    _selectedVoiceModelId = savedOnline
      ? 'voice-online'
      : (savedMatch ? savedMatch.id : (installedM ? installedM.id : (langMatch ? langMatch.id : (firstEnabled ? firstEnabled.id : models[0].id))));
  }
  const onlineSel = _selectedVoiceModelId === 'voice-online';
  const onlineTitle = isFa ? 'از مدل آنلاین استفاده میکنم' : 'Use online model';
  const onlineDesc = onlineAvail
    ? escapeHtml((st && st.online_label) || (isFa ? 'مدل Transcription فعال' : 'Active Transcription model'))
    : (isFa ? 'ابتدا در تنظیمات پروایدرها یک مدل Transcription فعال کنید' : 'Configure a Transcription model in Providers first');
  const onlineRowHtml = `<label class="semantic-model-row${onlineSel ? ' selected' : ''}${onlineAvail ? '' : ' disabled'}"${onlineAvail ? ` onclick="selectVoiceModelCard('voice-online')"` : ' style="opacity:0.5;cursor:not-allowed;"'}>
    <div class="semantic-model-info">
      <div class="semantic-model-title">${escapeHtml(onlineTitle)}</div>
      <div class="semantic-model-desc">${onlineDesc}</div>
    </div>
    <div class="semantic-model-right">
      <input type="radio" class="semantic-model-radio" name="voiceModelChoice" value="voice-online" ${onlineSel ? 'checked' : ''} ${onlineAvail ? `onchange="selectVoiceModelCard('voice-online')"` : 'disabled'} />
    </div>
  </label>`;
  listEl.innerHTML = onlineRowHtml + models.map(m => {
    const isSoon = !m.downloadable;
    const sel = !isSoon && m.id === _selectedVoiceModelId;
    let badgeHtml = '';
    if (isSoon) {
      badgeHtml = `<span class="semantic-model-size">${escapeHtml(m.lang.toUpperCase())} · Soon</span>`;
    } else if (m.installed) {
      badgeHtml = `<span class="semantic-model-size installed">${formatBytesMB(m.local_bytes)} · ${tUi('Installed')}</span>`;
    } else if (!m.probed) {
      badgeHtml = `<span class="semantic-model-size">${tUi('Calculating...')}</span>`;
    } else if (m.available) {
      badgeHtml = `<span class="semantic-model-size">${formatBytesMB(m.remote_bytes)}</span>`;
    } else {
      badgeHtml = `<span class="semantic-model-size unavailable">${tUi('Unavailable')}</span>`;
    }
    const langs = Array.isArray(m.langs) && m.langs.length ? m.langs : [String(m.lang || '').toUpperCase()].filter(Boolean);
    const langsHtml = langs.map((code, idx) =>
      `<span class="voice-lang-badge${idx === 0 ? ' primary' : ''}">${escapeHtml(code)}</span>`
    ).join('');
    return `<label class="semantic-model-row${sel ? ' selected' : ''}${isSoon ? ' disabled' : ''}"${isSoon ? ' style="opacity:0.5;cursor:not-allowed;"' : ` onclick="selectVoiceModelCard('${escapeHtml(m.id)}')"`}>
      <div class="semantic-model-info">
        <div class="semantic-model-title voice-model-title-row">
          <span>${escapeHtml(m.name)}</span>
          <span class="voice-lang-badges">${langsHtml}</span>
        </div>
      </div>
      <div class="semantic-model-right">
        ${badgeHtml}
        <input type="radio" class="semantic-model-radio" name="voiceModelChoice" value="${escapeHtml(m.id)}" ${sel ? 'checked' : ''} ${isSoon ? 'disabled' : `onchange="selectVoiceModelCard('${escapeHtml(m.id)}')"`} />
      </div>
    </label>`;
  }).join('');
  updateVoiceConfirmButton(st);
}

function selectVoiceModelCard(id) {
  if (id === 'voice-online') {
    if (!_voiceLastState || !_voiceLastState.online_available) return;
    _selectedVoiceModelId = id;
    renderVoiceModelList(_voiceLastState);
    return;
  }
  if (_voiceLastState && Array.isArray(_voiceLastState.models)) {
    const m = _voiceLastState.models.find(x => x.id === id);
    if (m && !m.downloadable) return;
  }
  _selectedVoiceModelId = id;
  if (_voiceLastState) renderVoiceModelList(_voiceLastState);
}

function renderVoiceToast(st) {
  _voiceLastState = st;
  const toast = document.getElementById('voiceDownloadToast');
  const chk = document.getElementById('voiceAssistantToggle');
  if (chk && st) {
    chk.checked = !!st.enabled;
    syncSwitchStatusLabels(chk.closest('label'));
  }
  syncVoiceAssistantStream(Boolean(st && st.enabled));
  if (!toast || !st) return;

  if (st.downloading || (!st.installed && (st.paused || st.has_partial))) {
    toast.style.display = 'block';
    const pct = Math.min(100, Math.max(0, Math.round(st.progress_pct || 0)));
    const pctEl = document.getElementById('voiceDlPct');
    const bytesEl = document.getElementById('voiceDlBytes');
    const barEl = document.getElementById('voiceDlBar');
    const lblEl = document.getElementById('voiceDlLabel');
    const pauseBtn = document.getElementById('voiceDlPauseBtn');
    const pauseIcon = document.getElementById('voiceDlPauseIcon');
    const pauseText = document.getElementById('voiceDlPauseText');

    if (pctEl) pctEl.textContent = pct + '%';
    if (bytesEl) bytesEl.textContent = formatBytesMB(st.downloaded_bytes) + ' / ' + formatBytesMB(st.total_bytes);
    if (barEl) barEl.style.width = pct + '%';

    if (st.downloading) {
      if (lblEl) lblEl.innerHTML = '<span lang-en>Downloading voice model</span><span lang-fa>در حال دانلود مدل صوتی</span>';
      if (pauseBtn) { pauseBtn.classList.remove('continue'); pauseBtn.classList.add('pause'); }
      if (pauseIcon) pauseIcon.innerHTML = '<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>';
      if (pauseText) pauseText.innerHTML = '<span lang-en>Pause</span><span lang-fa>توقف</span>';
    } else {
      if (lblEl) lblEl.innerHTML = '<span lang-en>Voice download paused</span><span lang-fa>دانلود مدل صوتی متوقف شد</span>';
      if (pauseBtn) { pauseBtn.classList.remove('pause'); pauseBtn.classList.add('continue'); }
      if (pauseIcon) pauseIcon.innerHTML = '<polygon points="6 4 20 12 6 20 6 4"/>';
      if (pauseText) pauseText.innerHTML = '<span lang-en>Continue</span><span lang-fa>ادامه</span>';
    }
  } else {
    toast.style.display = 'none';
  }

  if (st.downloading) {
    startVoicePolling();
  } else {
    stopVoicePolling();
  }
}

function startVoicePolling() {
  if (_voicePollTimer) return;
  _voicePollTimer = setInterval(async () => {
    try {
      const r = await fetch('/api/voice/status', { cache: 'no-store' });
      if (!r.ok) return;
      const st = await r.json();
      renderVoiceToast(st);
      if (st.installed && st.enabled) {
        stopVoicePolling();
        if (typeof showNativeNotify === 'function') {
          showNativeNotify(tUi('Voice model ready & enabled (listening for "Decia")'));
        }
      } else if (st.error && !st.downloading) {
        stopVoicePolling();
        if (typeof showNativeNotify === 'function') showNativeNotify(st.error);
      }
    } catch (_) {}
  }, 500);
}

function stopVoicePolling() {
  if (_voicePollTimer) {
    clearInterval(_voicePollTimer);
    _voicePollTimer = null;
  }
}

async function refreshVoiceStatus() {
  try {
    const r = await fetch('/api/voice/status', { cache: 'no-store' });
    if (!r.ok) return;
    const st = await r.json();
    _voiceLastState = st;
    const chk = document.getElementById('voiceAssistantToggle');
    if (chk) {
      chk.checked = !!st.enabled;
      syncSwitchStatusLabels(chk.closest('label'));
    }
    syncVoiceActivationUI(st.activation_mode || 'wake', st.ptt_hotkey || 'F9');
    syncVoiceAssistantStream(!!st.enabled);
    if (st.downloading || (!st.installed && (st.paused || st.has_partial))) {
      renderVoiceToast(st);
    } else {
      const toast = document.getElementById('voiceDownloadToast');
      if (toast) toast.style.display = 'none';
    }
  } catch (_) {}
}

function syncVoiceActivationUI(mode, hotkey){
  const m = (mode === 'ptt') ? 'ptt' : 'wake';
  if (hotkey && hotkey !== 'Press key...' && hotkey !== 'کلید را بزنید...') {
    window._lastSavedPttHotkey = hotkey;
  }
  const bWake = document.getElementById('voiceModeBtnWake');
  const bPtt = document.getElementById('voiceModeBtnPtt');
  if (bWake) bWake.classList.toggle('active', m === 'wake');
  if (bPtt) bPtt.classList.toggle('active', m === 'ptt');
  const btn = document.getElementById('voicePttHotkeyBtn');
  if (btn) btn.style.display = (m === 'ptt') ? '' : 'none';
  const lbl = document.getElementById('voicePttHotkeyLabel');
  if (lbl && (hotkey || window._lastSavedPttHotkey)) {
    lbl.textContent = hotkey || window._lastSavedPttHotkey;
  }
}

async function setVoiceActivationMode(mode, hotkeyOverride){
  const m = (mode === 'ptt') ? 'ptt' : 'wake';
  const curText = document.getElementById('voicePttHotkeyLabel')?.textContent?.trim();
  const safeCur = (curText && curText !== 'Press key...' && curText !== 'کلید را بزنید...') ? curText : null;
  const hk = hotkeyOverride || window._lastSavedPttHotkey || safeCur || 'F9';
  syncVoiceActivationUI(m, hk);
  try {
    const r = await fetch('/api/voice/activation', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ mode: m, hotkey: hk })
    });
    if (r.ok) {
      const st = await r.json();
      _voiceLastState = st;
      syncVoiceActivationUI(st.activation_mode || m, st.ptt_hotkey || hk);
    }
  } catch (_) {}
}

let _pttCapturing = false;
let _pttInvalidTimer = null;
window._cancelPttCapture = null;
function _setPttSuspended(suspended){
  fetch('/api/voice/ptt_suspend', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ suspended: !!suspended })
  }).catch(() => {});
}

function startVoicePttCapture(btn){
  if (!btn) return;
  // Clicking the button while it is waiting cancels capture and restores the previous key.
  if (_pttCapturing) {
    if (typeof window._cancelPttCapture === 'function') window._cancelPttCapture();
    return;
  }
  _pttCapturing = true;
  _setPttSuspended(true);
  btn.classList.remove('invalid-flash');
  btn.classList.add('recording');
  const lbl = document.getElementById('voicePttHotkeyLabel');
  const prev = (lbl && lbl.textContent && lbl.textContent.trim())
    ? lbl.textContent.trim()
    : (window._lastSavedPttHotkey || 'F9');
  // Leave the button empty while waiting so the pulsing state is unmistakable.
  if (lbl) lbl.textContent = '';

  const heldKeys = [];
  let committed = false;

  const normalizeKey = (e) => {
    let main = e.code || e.key;
    if (main === 'AltRight' || (e.key === 'Alt' && e.location === 2)) return 'RightAlt';
    if (main === 'AltLeft' || e.key === 'Alt') return 'Alt';
    if (main === 'ShiftRight' || (e.key === 'Shift' && e.location === 2)) return 'RightShift';
    if (main === 'ShiftLeft' || e.key === 'Shift') return 'Shift';
    if (main === 'MetaRight' || main === 'OSRight') return 'MetaRight';
    if (main === 'MetaLeft' || main === 'OSLeft' || e.key === 'Meta') return 'Win';
    if (main.startsWith('Key') && main.length === 4) return main.slice(3).toUpperCase();
    if (main.startsWith('Digit') && main.length === 6) return main.slice(5);
    if (main === 'Space' || e.key === ' ') return 'Space';
    return main;
  };

  const commitCombo = async (combo) => {
    if (committed) return;
    committed = true;
    window._lastSavedPttHotkey = combo;
    cleanup(combo);
    await setVoiceActivationMode('ptt', combo);
  };

  const onKeyDown = async (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (committed) return;
    if (e.key === 'Escape' || e.code === 'Escape') {
      if (typeof e.stopImmediatePropagation === 'function') e.stopImmediatePropagation();
      cleanup(prev);
      return;
    }
    // Disallow Ctrl as a Push-to-Talk key (reserved for hold-to-cancel); keep button text empty and flash red briefly.
    if (e.key === 'Control' || e.ctrlKey || e.code === 'ControlLeft' || e.code === 'ControlRight') {
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      if (typeof showToast === 'function') {
        showToast(isFa ? 'کلید Ctrl برای کنسل کردن دستیار صوتی رزرو شده است' : 'Ctrl is reserved for cancelling the voice assistant');
      }
      heldKeys.length = 0;
      if (lbl) lbl.textContent = '';
      btn.classList.add('invalid-flash');
      clearTimeout(_pttInvalidTimer);
      _pttInvalidTimer = setTimeout(() => { btn.classList.remove('invalid-flash'); }, 900);
      return;
    }
    if (e.repeat) return;
    const tok = normalizeKey(e);
    if (!tok) return;
    if (!heldKeys.includes(tok)) {
      heldKeys.push(tok);
    }
    if (heldKeys.length >= 2) {
      // Max 2 keys: immediately commit as soon as the 2nd key is pressed.
      await commitCombo(heldKeys[0] + '+' + heldKeys[1]);
      return;
    }
    // Show first held key as live preview while waiting for either release (1-key) or 2nd key (2-key combo).
    if (lbl) lbl.textContent = heldKeys[0] + '+';
  };

  const onKeyUp = async (e) => {
    if (committed) return;
    e.preventDefault();
    e.stopPropagation();
    if (heldKeys.length === 1) {
      await commitCombo(heldKeys[0]);
    }
  };

  const cleanup = (text) => {
    _pttCapturing = false;
    window._cancelPttCapture = null;
    clearTimeout(_pttInvalidTimer);
    btn.classList.remove('recording', 'invalid-flash');
    if (lbl) lbl.textContent = text;
    window.removeEventListener('keydown', onKeyDown, true);
    window.removeEventListener('keyup', onKeyUp, true);
    window.removeEventListener('mousedown', onMouseDown, true);
    window.removeEventListener('blur', onBlur, true);
    // Brief grace delay so the user releasing the just-recorded key doesn't trigger PTT immediately.
    setTimeout(() => _setPttSuspended(false), 350);
  };

  window._cancelPttCapture = () => cleanup(prev);

  const onMouseDown = (e) => {
    if (!btn.contains(e.target)) {
      cleanup(prev);
    }
  };
  const onBlur = () => cleanup(prev);

  window.addEventListener('keydown', onKeyDown, true);
  window.addEventListener('keyup', onKeyUp, true);
  window.addEventListener('mousedown', onMouseDown, true);
  window.addEventListener('blur', onBlur, true);
}

async function onVoiceAssistantToggleChange(chk) {
  if (!chk) return;
  if (!chk.checked) {
    syncVoiceAssistantStream(false);
    try {
      const r = await fetch('/api/voice/toggle', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: false })
      });
      if (r.ok) renderVoiceToast(await r.json());
    } catch (_) {}
    return;
  }

  // Keep toggle OFF until user confirms in modal or active download finishes
  chk.checked = false;
  syncSwitchStatusLabels(chk.closest('label'));

  const modal = document.getElementById('voiceDownloadModal');
  if (_voiceLastState && !_voiceLastState.has_partial && !_voiceLastState.downloading) {
    renderVoiceModelList(_voiceLastState);
    if (modal) modal.classList.add('open');
  }
  try {
    const r = await fetch('/api/voice/status', { cache: 'no-store' });
    if (!r.ok) return;
    const st = await r.json();
    _voiceLastState = st;
    if (st.has_partial || st.downloading) {
      if (modal) modal.classList.remove('open');
      const rr = await fetch('/api/voice/download/resume', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ model_id: st.active_download_model || st.model_id })
      });
      if (rr.ok) renderVoiceToast(await rr.json());
      return;
    }
    renderVoiceModelList(st);
    if (modal) modal.classList.add('open');

    const allProbed = Array.isArray(st.models) && st.models.length > 0 && st.models.every(m => m.probed);
    if (!allProbed) {
      const pr = await fetch('/api/voice/probe', { method: 'POST' });
      if (pr.ok) {
        const pst = await pr.json();
        _voiceLastState = pst;
        renderVoiceModelList(pst);
      }
    }
  } catch (_) {}
}

function cancelVoiceDownloadModal() {
  const modal = document.getElementById('voiceDownloadModal');
  if (modal) modal.classList.remove('open');
  const chk = document.getElementById('voiceAssistantToggle');
  if (chk) {
    chk.checked = false;
    syncSwitchStatusLabels(chk.closest('label'));
  }
}

async function confirmVoiceDownloadModal() {
  const modal = document.getElementById('voiceDownloadModal');
  if (modal) modal.classList.remove('open');
  const modelId = _selectedVoiceModelId || 'tinyasr-fa';
  try {
    const r = await fetch('/api/voice/download/start', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ model_id: modelId })
    });
    if (r.ok) {
      const st = await r.json();
      renderVoiceToast(st);
      if (st.enabled && !st.downloading) {
        if (st.error) {
          if (typeof showNativeNotify === 'function') showNativeNotify(st.error);
        } else if (typeof showNativeNotify === 'function') {
          showNativeNotify(tUi('Decia Voice Assistant enabled (listening for "Decia")'));
        }
      }
    }
  } catch (_) {}
}

async function togglePauseVoiceDownload() {
  try {
    const isDownloading = _voiceLastState && _voiceLastState.downloading;
    const url = isDownloading ? '/api/voice/download/pause' : '/api/voice/download/resume';
    const r = await fetch(url, { method: 'POST' });
    if (r.ok) renderVoiceToast(await r.json());
  } catch (_) {}
}

async function cancelVoiceDownload() {
  stopVoicePolling();
  try {
    const r = await fetch('/api/voice/download/cancel', { method: 'POST' });
    if (r.ok) renderVoiceToast(await r.json());
  } catch (_) {}
}

try { refreshVoiceStatus(); } catch(e){}

// ── Purge All Archived Sessions Modal & 5-Second Countdown ─────────────────
let _purgeArchTimer = null;

function openPurgeArchivedModal(count) {
  const modal = document.getElementById('purgeArchivedModal');
  const msgEl = document.getElementById('purgeArchivedMsg');
  const btn = document.getElementById('purgeArchivedConfirmBtn');
  if (!modal || !msgEl || !btn) return;

  if (_purgeArchTimer) {
    clearInterval(_purgeArchTimer);
    _purgeArchTimer = null;
  }

  msgEl.innerHTML = `<span lang-en><b>${count}</b> archived session(s) and all their data (messages, diffs, snapshots) will be permanently deleted. This action cannot be undone.</span>`
    + `<span lang-fa>تعداد <b>${count}</b> آرشیو به‌صورت دائم به همراه تمامی دیتاهایشان (پیام‌ها، diffها و اسنپ‌شات‌ها) حذف خواهند شد و این عملیات برگشت‌پذیر نیست.</span>`;

  let left = 3;
  const updateBtn = () => {
    if (left > 0) {
      btn.disabled = true;
      btn.style.opacity = '0.5';
      btn.style.cursor = 'not-allowed';
      btn.innerHTML = `<span lang-en>Confirm (${left}s)</span><span lang-fa>تایید (${left}s)</span>`;
    } else {
      btn.disabled = false;
      btn.style.opacity = '';
      btn.style.cursor = '';
      btn.innerHTML = `<span lang-en>Confirm Delete</span><span lang-fa>تایید حذف</span>`;
    }
  };
  updateBtn();
  modal.classList.add('open');

  _purgeArchTimer = setInterval(() => {
    left -= 1;
    updateBtn();
    if (left <= 0 && _purgeArchTimer) {
      clearInterval(_purgeArchTimer);
      _purgeArchTimer = null;
    }
  }, 1000);
}

function closePurgeArchivedModal() {
  if (_purgeArchTimer) {
    clearInterval(_purgeArchTimer);
    _purgeArchTimer = null;
  }
  const modal = document.getElementById('purgeArchivedModal');
  if (modal) modal.classList.remove('open');
}

async function confirmPurgeArchived() {
  const btn = document.getElementById('purgeArchivedConfirmBtn');
  if (btn && btn.disabled) return;
  closePurgeArchivedModal();
  try {
    const r = await fetch('/api/sessions/purge_archived', { method: 'POST' });
    if (!r.ok) return;
    const d = await r.json();
    const deletedIds = Array.isArray(d.deleted_ids) ? d.deleted_ids : [];
    if (typeof SESS !== 'undefined' && SESS && SESS.id && deletedIds.includes(SESS.id)) {
      if (typeof newSession === 'function') newSession();
    }
    if (typeof renderSessions === 'function') renderSessions();
    if (typeof notify === 'function') {
      notify(t(
        `Permanently deleted ${d.deleted_count || 0} archived session(s).`,
        `تعداد ${d.deleted_count || 0} سشن آرشیو شده به‌صورت دائم حذف شد.`
      ));
    }
  } catch (_) {}
}

// ── Project Mind Settings & In-Place Working Notes Editor ────────────────────
let _mindNotesEditMode = false;
let _mindEditPrefix = '';
let _mindEditSuffix = '';

function isBlankOrInvisible(str) {
  return !str || /^[\s\u200B-\u200D\uFEFF\u00A0]*$/.test(str);
}

function splitWorkingNotesBounds(content) {
  const raw = String(content || '');
  const marker = '## Working Notes & Preferences';
  const idx = raw.indexOf(marker);
  if (idx === -1) {
    const base = raw.trimEnd();
    return {
      prefix: (base ? base + '\n\n' : '') + marker + '\n',
      body: '',
      suffix: ''
    };
  }
  const afterMarkerStart = idx + marker.length;
  const nlIdx = raw.indexOf('\n', afterMarkerStart);
  const bodyStart = (nlIdx === -1) ? raw.length : nlIdx + 1;
  const prefix = raw.slice(0, bodyStart) + (nlIdx === -1 ? '\n' : '');
  const rest = (nlIdx === -1) ? '' : raw.slice(bodyStart);
  const nextSecIdx = rest.search(/\r?\n## /);
  if (nextSecIdx === -1) {
    return { prefix, body: rest, suffix: '' };
  }
  return {
    prefix,
    body: rest.slice(0, nextSecIdx),
    suffix: rest.slice(nextSecIdx)
  };
}

function extractWorkingNotesFromEditor() {
  const viewer = document.getElementById('mindDeciaViewer');
  if (!viewer) return [];
  const val = viewer.value || '';
  const body = val.startsWith(_mindEditPrefix)
    ? (_mindEditSuffix && val.endsWith(_mindEditSuffix)
        ? val.slice(_mindEditPrefix.length, val.length - _mindEditSuffix.length)
        : val.slice(_mindEditPrefix.length))
    : splitWorkingNotesBounds(val).body;
  return body
    .split(/\r?\n/)
    .map(ln => ln.trim().replace(/^-\s*/, '').trim())
    .filter(ln => !isBlankOrInvisible(ln));
}

function onMindViewerKeyDown(e) {
  if (!_mindNotesEditMode) return;
  const viewer = e.target;
  const minPos = _mindEditPrefix.length;
  const maxPos = viewer.value.length - _mindEditSuffix.length;
  const selStart = viewer.selectionStart;
  const selEnd = viewer.selectionEnd;

  // Prevent editing/deleting outside Working Notes & Preferences
  if (selStart < minPos || selEnd > maxPos) {
    if (!e.metaKey && !e.ctrlKey && e.key !== 'ArrowUp' && e.key !== 'ArrowDown' && e.key !== 'ArrowLeft' && e.key !== 'ArrowRight' && e.key !== 'Home' && e.key !== 'End') {
      e.preventDefault();
      const clamped = Math.max(minPos, Math.min(maxPos, selStart));
      viewer.setSelectionRange(clamped, clamped);
      return;
    }
  }
  if ((e.key === 'Backspace' && selStart <= minPos && selEnd <= minPos) ||
      (e.key === 'Delete' && selStart >= maxPos && selEnd >= maxPos)) {
    e.preventDefault();
    return;
  }

  // Protect leading "- " at the start of bullet lines
  if (e.key === 'Backspace' && selStart === selEnd && selStart > minPos) {
    const lineStart = viewer.value.lastIndexOf('\n', selStart - 1) + 1;
    const lineText = viewer.value.slice(lineStart, viewer.value.indexOf('\n', selStart) === -1 ? viewer.value.length : viewer.value.indexOf('\n', selStart));
    if (lineStart >= minPos && lineText.startsWith('- ') && selStart <= lineStart + 2) {
      // Allow deleting the whole empty bullet line cleanly if nothing after "- "
      if (isBlankOrInvisible(lineText.slice(2)) && lineStart > minPos) {
        e.preventDefault();
        const before = viewer.value.slice(0, lineStart - 1);
        const after = viewer.value.slice(lineStart + lineText.length);
        viewer.value = before + after;
        viewer.setSelectionRange(before.length, before.length);
      } else {
        e.preventDefault();
      }
      return;
    }
  }

  // Auto-insert "- " on Enter inside Working Notes & Preferences
  if (e.key === 'Enter' && selStart >= minPos && selEnd <= maxPos) {
    e.preventDefault();
    const before = viewer.value.slice(0, selStart);
    const after = viewer.value.slice(selEnd);
    const ins = '\n- ';
    viewer.value = before + ins + after;
    const pos = selStart + ins.length;
    viewer.setSelectionRange(pos, pos);
  }
}

function onMindViewerInput() {
  if (!_mindNotesEditMode) return;
  const viewer = document.getElementById('mindDeciaViewer');
  if (!viewer) return;
  if (!viewer.value.startsWith(_mindEditPrefix) || (_mindEditSuffix && !viewer.value.endsWith(_mindEditSuffix))) {
    const curNotes = extractWorkingNotesFromEditor();
    const rebuiltBody = curNotes.map(n => `- ${n}`).join('\n') + (curNotes.length ? '\n' : '');
    viewer.value = _mindEditPrefix + rebuiltBody + _mindEditSuffix;
    const endPos = _mindEditPrefix.length + rebuiltBody.trimEnd().length;
    viewer.setSelectionRange(endPos, endPos);
  }
}

function enterMindNotesEditMode() {
  _mindNotesEditMode = true;
  const viewer = document.getElementById('mindDeciaViewer');
  const edBtn = document.getElementById('mindNotesEditBtn');
  const svBtn = document.getElementById('mindNotesSaveBtn');
  const cnBtn = document.getElementById('mindNotesCancelBtn');
  if (edBtn) edBtn.style.display = 'none';
  if (svBtn) svBtn.style.display = 'inline-flex';
  if (cnBtn) cnBtn.style.display = 'inline-flex';
  if (viewer) {
    const parts = splitWorkingNotesBounds(MIND_STATE.content || viewer.value || '');
    _mindEditPrefix = parts.prefix;
    _mindEditSuffix = parts.suffix;
    viewer.value = parts.prefix + parts.body + parts.suffix;
    viewer.readOnly = false;
    const endPos = (parts.prefix + parts.body.replace(/\s+$/, '')).length;
    viewer.focus();
    viewer.setSelectionRange(endPos, endPos);
  }
}

function cancelMindNotesEdit() {
  _mindNotesEditMode = false;
  const viewer = document.getElementById('mindDeciaViewer');
  const edBtn = document.getElementById('mindNotesEditBtn');
  const svBtn = document.getElementById('mindNotesSaveBtn');
  const cnBtn = document.getElementById('mindNotesCancelBtn');
  if (viewer) {
    viewer.readOnly = true;
    viewer.value = MIND_STATE.content || '';
  }
  if (edBtn) edBtn.style.display = 'inline-flex';
  if (svBtn) svBtn.style.display = 'none';
  if (cnBtn) cnBtn.style.display = 'none';
}

async function saveMindNotesEdit() {
  const cleaned = extractWorkingNotesFromEditor();
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const proj = (typeof PROJ_STATE !== 'undefined' && PROJ_STATE && PROJ_STATE.current) ? PROJ_STATE.current : '';
  try {
    const r = await fetch('/api/projects/mind/notes', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project: proj, session_id: sid, notes: cleaned })
    });
    if (r.ok) {
      const d = await r.json();
      if (d && d.content !== undefined) MIND_STATE.content = d.content;
    }
  } catch (_) {}
  cancelMindNotesEdit();
  renderMindUI();
}

let _forceSemanticTimer = null;

function syncMindForceSemanticUI() {
  const fChk = document.getElementById('mindForceSemanticToggle');
  const card = document.getElementById('mindForceSemanticCard');
  const hint = document.getElementById('mindForceSemanticHint');
  const active = !!MIND_STATE.semantic_search_active;
  if (fChk) {
    fChk.disabled = !active;
    fChk.checked = active && !!MIND_STATE.force_semantic_search;
  }
  if (card) card.classList.toggle('is-disabled', !active);
  if (hint) hint.style.display = active ? 'none' : '';
}

function getMindProjectParams() {
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const proj = MIND_STATE.project || ((typeof PROJ_STATE !== 'undefined' && PROJ_STATE && PROJ_STATE.current) ? PROJ_STATE.current : '');
  return { session_id: sid, project: proj };
}

async function onMindForceSemanticChange(chk) {
  if (!chk) return;
  if (!MIND_STATE.semantic_search_active) {
    chk.checked = false;
    const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();
    return;
  }
  const want = !!chk.checked;
  const { session_id, project } = getMindProjectParams();
  if (!want) {
    MIND_STATE.force_semantic_search = false;
    try {
      await fetch('/api/projects/mind/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ project, session_id, force_semantic_search: false })
      });
    } catch (_) {}
    const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();
    return;
  }

  try {
    const r = await fetch('/api/projects/mind/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project, session_id, force_semantic_search: true, confirmed: false })
    });
    const data = await r.json();
    if (data && data.needs_confirmation) {
      chk.checked = false;
      MIND_STATE.force_semantic_search = false;
      const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();
      openForceSemanticWarn();
      return;
    }
    MIND_STATE.semantic_search_active = !!(data && data.semantic_search_active);
    MIND_STATE.force_semantic_search = !!(data && data.force_semantic_search);
  } catch (_) {
    MIND_STATE.force_semantic_search = false;
  }
  const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();
}

function openForceSemanticWarn() {
  const ov = document.getElementById('forceSemanticWarnOverlay');
  const confirmBtn = document.getElementById('forceSemanticConfirmBtn');
  if (!ov || !confirmBtn) return;
  if (_forceSemanticTimer) {
    clearInterval(_forceSemanticTimer);
    _forceSemanticTimer = null;
  }
  let secs = 5;
  const updateBtnLabel = () => {
    const base = tUi('Confirm');
    const txt = secs > 0 ? `${base} (${secs}s)` : base;
    confirmBtn.textContent = txt;
    confirmBtn.disabled = secs > 0;
  };
  updateBtnLabel();
  ov.classList.add('open');
  _forceSemanticTimer = setInterval(() => {
    secs -= 1;
    if (secs <= 0) {
      secs = 0;
      clearInterval(_forceSemanticTimer);
      _forceSemanticTimer = null;
    }
    updateBtnLabel();
  }, 1000);
}

async function closeForceSemanticWarn(confirmed) {
  if (_forceSemanticTimer) {
    clearInterval(_forceSemanticTimer);
    _forceSemanticTimer = null;
  }
  const ov = document.getElementById('forceSemanticWarnOverlay');
  if (ov) ov.classList.remove('open');
  if (!confirmed) {
    MIND_STATE.force_semantic_search = false;
    const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();
    return;
  }
  const { session_id, project } = getMindProjectParams();
  try {
    const r = await fetch('/api/projects/mind/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ project, session_id, force_semantic_search: true, confirmed: true })
    });
    const data = await r.json();
    MIND_STATE.semantic_search_active = !!(data && data.semantic_search_active);
    MIND_STATE.force_semantic_search = !!(data && data.force_semantic_search);
  } catch (_) {
    MIND_STATE.force_semantic_search = false;
  }
  const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();
}

async function saveMindModalSettings() {
  const dChk = document.getElementById('mindDreamingToggle');
  const aChk = document.getElementById('mindRequireApprovalToggle');
  const dreaming = dChk ? !!dChk.checked : false;
  const reqApp = aChk ? !!aChk.checked : true;
  MIND_STATE.dreaming_enabled = dreaming;
  if (!dreaming) MIND_STATE.dreaming_running = false;
  const dSpin = document.getElementById('mindDreamSpinner');
  if (dSpin) dSpin.style.display = (dreaming && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  MIND_STATE.require_approval = reqApp;
  const pendingSec = document.getElementById('mindPendingSection');
  if (pendingSec) pendingSec.style.display = reqApp ? '' : 'none';
  try {
    await fetch('/api/projects/mind/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ dreaming_enabled: dreaming, require_approval: reqApp })
    });
  } catch (_) {}
}

const SESSION_RETRY_BANNERS = {};

function syncConnRetryBanner() {
  const el = document.getElementById('connRetryToast');
  if (!el) return;
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const entry = sid ? SESSION_RETRY_BANNERS[sid] : null;
  if (entry) {
    el.style.display = 'flex';
  } else {
    el.style.display = 'none';
  }
}

function cancelConnRetryBanner() {
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const entry = sid ? SESSION_RETRY_BANNERS[sid] : null;
  if (sid && SESSION_RETRY_BANNERS[sid]) {
    delete SESSION_RETRY_BANNERS[sid];
  }
  syncConnRetryBanner();
  if (typeof interruptActive === 'function') {
    interruptActive();
  }
  let targetBubble = (entry && entry.bubble && document.body.contains(entry.bubble))
    ? entry.bubble
    : document.getElementById('activeWorkingBubble');
  if (targetBubble) {
    const frozenElapsed = (targetBubble.dataset && targetBubble.dataset.pausedAt && targetBubble.dataset.t0)
      ? Math.max(0, Number(targetBubble.dataset.pausedAt) - Number(targetBubble.dataset.t0))
      : null;
    if (targetBubble.dataset) delete targetBubble.dataset.pausedAt;
    delete targetBubble._connPaused;
    targetBubble.removeAttribute('id');
    if (typeof collapseAgentFlow === 'function') {
      collapseAgentFlow(targetBubble, frozenElapsed, 'Stopped.');
    }
    agentDots(targetBubble, false);
    targetBubble.querySelectorAll('.tcall.working').forEach(tc => {
      tc.classList.remove('working', 'open');
      const b = tc.querySelector('.tcall-head .tcall-badge');
      if (b && b.classList.contains('working')) {
        b.classList.remove('working');
        b.classList.add('bad');
        b.textContent = tUi('stopped');
      }
    });
    targetBubble.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
    const lbl = targetBubble.querySelector('.label');
    if (lbl) lbl.textContent = 'Decia • ' + tUi('stopped');
    if (!targetBubble.querySelector('.txt') && typeof agentAppendReply === 'function') {
      agentAppendReply(targetBubble, tUi('Stopped.'));
    }
  }
  if (typeof setSendWorking === 'function') setSendWorking(false);
  if (typeof updateSendWorkingUI === 'function') updateSendWorkingUI();
  if (typeof stopActiveSessionSync === 'function') stopActiveSessionSync();
}

async function triggerConnRetry() {
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const entry = sid ? SESSION_RETRY_BANNERS[sid] : null;
  if (!entry) {
    syncConnRetryBanner();
    return;
  }
  delete SESSION_RETRY_BANNERS[sid];
  syncConnRetryBanner();

  let targetBubble = (entry.bubble && document.body.contains(entry.bubble)) ? entry.bubble : null;
  if (!targetBubble) {
    const allAgents = document.querySelectorAll('#messages .bubble.agent');
    targetBubble = allAgents.length ? allAgents[allAgents.length - 1] : addBubble('agent', '');
  }
  if (targetBubble) {
    delete targetBubble._connPaused;
    agentDots(targetBubble, true);
  }
  if (typeof flushPendingSettingsSave === 'function') {
    await flushPendingSettingsSave();
  }
  const payloadMsg = entry.resumable ? '__DECIA_RESUME__' : (entry.lastPrompt || '__DECIA_RESUME__');
  sendStream(targetBubble, payloadMsg, sid, [], null, null);
}

const SESSION_LIMIT_BANNERS = {};
const SESSION_LIMIT_ATTEMPTS = {};
const SESSION_FALLBACK_TRIED = {}; // sid -> Set("provId::model") in RAM only

function _isMultiProviderFallbackOn() {
  const el = document.getElementById('multiProviderFallbackToggle');
  return el ? !!el.checked : false;
}

function _getLiveBackupModelsList() {
  const out = [];
  const seen = new Set();
  const provs = Array.isArray(PSTATE && PSTATE.providers) ? PSTATE.providers : [];
  // Active provider's backup_llm_models first, then other configured providers' backup_llm_models.
  const ordered = [
    ...provs.filter(p => p && p.active_llm),
    ...provs.filter(p => p && !p.active_llm),
  ];
  for (const p of ordered) {
    const backups = Array.isArray(p.backup_llm_models) ? p.backup_llm_models : [];
    for (const raw of backups) {
      const m = String(raw || '').trim();
      if (!m) continue;
      const key = p.id + '::' + m;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ provId: p.id, model: m, key });
    }
  }
  return out;
}

function _showBackupExhaustedBanner() {
  let bar = document.getElementById('backupExhaustedToast');
  if (!bar) {
    bar = document.createElement('div');
    bar.id = 'backupExhaustedToast';
    bar.className = 'rate-limit-toast';
    bar.style.cssText = 'position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:99999;display:flex;align-items:center;gap:12px;padding:10px 14px;border-radius:12px;background:rgba(28,16,18,0.96);border:1px solid rgba(239,68,68,0.45);color:#fecaca;box-shadow:0 12px 32px rgba(0,0,0,0.45);font-size:0.82rem;max-width:min(92vw,560px);';
    const msg = document.createElement('span');
    msg.id = 'backupExhaustedMsg';
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.id = 'backupExhaustedDismissBtn';
    btn.style.cssText = 'padding:5px 12px;border-radius:8px;border:1px solid rgba(239,68,68,0.5);background:rgba(239,68,68,0.2);color:#fff;font-size:0.76rem;font-weight:700;cursor:pointer;white-space:nowrap;';
    btn.onclick = () => { bar.style.display = 'none'; };
    bar.appendChild(msg);
    bar.appendChild(btn);
    document.body.appendChild(bar);
  }
  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  const msgEl = document.getElementById('backupExhaustedMsg');
  const btnEl = document.getElementById('backupExhaustedDismissBtn');
  if (msgEl) msgEl.textContent = isFa ? 'ارتباط با همه مدل‌های بکاپ ناموفق بود.' : 'All backup models failed to connect.';
  if (btnEl) btnEl.textContent = isFa ? 'بستن' : 'Dismiss';
  bar.style.display = 'flex';
}

function _switchToNextBackupModel(sid, bubble, userRow, resumable, lastPrompt) {
  if (!SESSION_FALLBACK_TRIED[sid]) SESSION_FALLBACK_TRIED[sid] = new Set();
  const tried = SESSION_FALLBACK_TRIED[sid];
  const curProv = (PSTATE.providers || []).find(p => p && p.active_llm);
  if (curProv && (curProv.llm_model || '').trim()) {
    tried.add(curProv.id + '::' + curProv.llm_model.trim());
  }
  const candidates = _getLiveBackupModelsList().filter(c => !tried.has(c.key));
  if (candidates.length === 0) {
    // Exhausted: stop working cleanly and show persistent bottom banner with Dismiss.
    clearRateLimitEntry(sid, true);
    if (bubble && document.body.contains(bubble)) {
      bubble.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
      if (typeof collapseAgentFlow === 'function') collapseAgentFlow(bubble, null, 'Stopped');
    }
    if (typeof updateSendWorkingUI === 'function') updateSendWorkingUI();
    _showBackupExhaustedBanner();
    return false;
  }
  const next = candidates[0];
  tried.add(next.key);
  const targetProv = PSTATE.providers.find(p => p && p.id === next.provId);
  if (!targetProv) return false;
  const prevPrimary = (targetProv.llm_model || '').trim();
  const bIdx = Array.isArray(targetProv.backup_llm_models) ? targetProv.backup_llm_models.indexOf(next.model) : -1;
  targetProv.llm_model = next.model;
  if (bIdx >= 0) {
    if (prevPrimary && prevPrimary !== next.model) targetProv.backup_llm_models[bIdx] = prevPrimary;
    else targetProv.backup_llm_models.splice(bIdx, 1);
  }
  PSTATE.providers.forEach(o => { o.active_llm = (o.id === targetProv.id); });
  if (typeof renderProviders === 'function') renderProviders();
  if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
  SESSION_LIMIT_ATTEMPTS[sid] = 0;

  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  if (typeof showToast === 'function') {
    showToast(isFa ? ('سوییچ به مدل بکاپ: ' + next.model) : ('Switched to backup model: ' + next.model));
  }
  // Prepare entry and trigger immediate resume on the new backup model.
  SESSION_LIMIT_BANNERS[sid] = {
    sid,
    bubble: bubble || null,
    userRow: userRow || null,
    resumable: !!resumable,
    lastPrompt: lastPrompt || '',
    remainingSecs: 0,
    timerId: null
  };
  triggerRateLimitRetry(sid);
  return true;
}

function showRateLimitBannerForSession(sid, bubble, userRow, resumable, lastPrompt) {
  if (!sid) return;
  if (SESSION_LIMIT_BANNERS[sid] && SESSION_LIMIT_BANNERS[sid].timerId) {
    clearInterval(SESSION_LIMIT_BANNERS[sid].timerId);
  }
  const hasBackups = _getLiveBackupModelsList().length > 0;
  const mpfActive = _isMultiProviderFallbackOn() && hasBackups;

  if (mpfActive && !autoRetryRateLimitEnabled) {
    // Auto-retry OFF: switch immediately to next untried backup LLM.
    _switchToNextBackupModel(sid, bubble, userRow, resumable, lastPrompt);
    return;
  }

  SESSION_LIMIT_ATTEMPTS[sid] = (SESSION_LIMIT_ATTEMPTS[sid] || 0) + 1;
  const hitCount = SESSION_LIMIT_ATTEMPTS[sid];

  if (mpfActive && autoRetryRateLimitEnabled && hitCount > 3) {
    // Auto-retry ON: after 3 consecutive failed retries, switch to next untried backup LLM.
    _switchToNextBackupModel(sid, bubble, userRow, resumable, lastPrompt);
    return;
  }

  const startSecs = hitCount >= 2 ? 90 : 60;

  const entry = {
    sid,
    bubble: bubble || null,
    userRow: userRow || null,
    resumable: !!resumable,
    lastPrompt: lastPrompt || '',
    remainingSecs: startSecs,
    timerId: null
  };
  SESSION_LIMIT_BANNERS[sid] = entry;

  if (autoRetryRateLimitEnabled) {
    entry.timerId = setInterval(() => {
      const cur = SESSION_LIMIT_BANNERS[sid];
      if (!cur) {
        clearInterval(entry.timerId);
        return;
      }
      if (!autoRetryRateLimitEnabled) {
        clearInterval(cur.timerId);
        cur.timerId = null;
        syncRateLimitBanner();
        return;
      }
      const isEditingSettings = Boolean(
        document.getElementById('modal')?.classList.contains('open') ||
        document.getElementById('provConfigOverlay')?.classList.contains('open')
      );
      if (isEditingSettings && cur.remainingSecs <= 1) {
        return;
      }
      cur.remainingSecs = Math.max(0, cur.remainingSecs - 1);
      if (cur.remainingSecs <= 0) {
        clearInterval(cur.timerId);
        cur.timerId = null;
        syncRateLimitBanner();
        Promise.resolve(triggerRateLimitRetry(sid)).catch(err => {
          console.error('Rate-limit auto-retry failed:', err);
        });
        return;
      }
      syncRateLimitBanner();
    }, 1000);
  }
  syncRateLimitBanner();
}

function syncRateLimitBanner() {
  const el = document.getElementById('rateLimitToast');
  if (!el) return;
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const entry = sid ? SESSION_LIMIT_BANNERS[sid] : null;
  if (!entry) {
    el.style.display = 'none';
    return;
  }
  const msgEl = document.getElementById('rateLimitMsg');
  const ignEl = document.getElementById('rateLimitIgnoreBtn');
  const swEl = document.getElementById('rateLimitSwitchBtn');
  const retEl = document.getElementById('rateLimitRetryBtn');
  if (msgEl) msgEl.textContent = tUi('Limit reached');
  if (ignEl) ignEl.textContent = tUi('Ignore');
  if (swEl) swEl.textContent = tUi('Switch Model');
  if (retEl) {
    const base = tUi('Retry');
    retEl.textContent = (autoRetryRateLimitEnabled && entry.timerId)
      ? `${base} (${entry.remainingSecs}s)`
      : base;
  }
  el.style.display = 'flex';
}

function clearRateLimitEntry(sid, resetAttempts) {
  const entry = sid ? SESSION_LIMIT_BANNERS[sid] : null;
  if (entry) {
    if (entry.timerId) clearInterval(entry.timerId);
    if (entry.bubble && document.body.contains(entry.bubble)) {
      delete entry.bubble._connPaused;
      delete entry.bubble._rateLimited;
      agentDots(entry.bubble, false);
    }
    if (entry.userRow && document.body.contains(entry.userRow)) {
      entry.userRow.classList.remove('working');
      const eb = entry.userRow.querySelector('.working-edit-btn');
      if (eb) eb.remove();
    }
    delete SESSION_LIMIT_BANNERS[sid];
  }
  if (resetAttempts && sid) {
    delete SESSION_LIMIT_ATTEMPTS[sid];
    delete SESSION_FALLBACK_TRIED[sid];
  }
  syncRateLimitBanner();
}

function ignoreRateLimitBanner() {
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  if (!sid) {
    syncRateLimitBanner();
    return;
  }
  const entry = SESSION_LIMIT_BANNERS[sid];
  const savedBubble = entry ? entry.bubble : null;
  clearRateLimitEntry(sid, true);
  fetch('/api/agent/cancel', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ session_id: sid })
  }).catch(() => {});
  if (savedBubble && document.body.contains(savedBubble)) {
    savedBubble.querySelectorAll('.subtask-spinner').forEach(sp => sp.remove());
    if (typeof collapseAgentFlow === 'function') {
      collapseAgentFlow(savedBubble, null, 'Stopped');
    }
  }
  if (typeof updateSendWorkingUI === 'function') updateSendWorkingUI();
}

function switchModelFromRateLimit() {
  if (typeof openModal === 'function') openModal();
  if (typeof switchTab === 'function') switchTab('providers');
}

// ── Unified Custom Dropdown (.decia-select) for <select class="auto-select"> ──
function closeDeciaSelectWrap(wrap) {
  if (!wrap) return;
  wrap.classList.remove('open');
  const menu = wrap._deciaMenu;
  if (menu) {
    menu.classList.remove('open');
    if (menu.parentNode !== wrap) {
      wrap.appendChild(menu);
    }
  }
}

function positionDeciaSelectMenu(wrap) {
  const btn = wrap && wrap.querySelector('.decia-select-btn');
  const menu = wrap && wrap._deciaMenu;
  if (!btn || !menu) return;
  const rect = btn.getBoundingClientRect();
  if (menu.parentNode !== document.body) {
    document.body.appendChild(menu);
  }
  menu.style.position = 'fixed';
  menu.style.left = rect.left + 'px';
  menu.style.width = rect.width + 'px';
  menu.style.minWidth = rect.width + 'px';
  menu.style.right = 'auto';
  menu.style.zIndex = '99999';
  menu.classList.add('open');

  const spaceBelow = window.innerHeight - rect.bottom - 10;
  const spaceAbove = rect.top - 10;
  const naturalH = Math.min(220, menu.scrollHeight || 180);
  if (spaceBelow >= naturalH || spaceBelow >= spaceAbove) {
    menu.style.top = (rect.bottom + 4) + 'px';
    menu.style.bottom = 'auto';
    menu.style.maxHeight = Math.max(90, Math.min(220, spaceBelow)) + 'px';
  } else {
    menu.style.top = 'auto';
    menu.style.bottom = (window.innerHeight - rect.top + 4) + 'px';
    menu.style.maxHeight = Math.max(90, Math.min(220, spaceAbove)) + 'px';
  }
}

function syncDeciaSelect(sel) {
  if (!sel || !sel._deciaWrap) return;
  const wrap = sel._deciaWrap;
  const lbl = wrap.querySelector('.decia-select-label');
  const menu = wrap._deciaMenu || wrap.querySelector('.decia-select-menu');
  if (!lbl || !menu) return;

  const opts = Array.from(sel.options || []);
  const activeOpt = opts.find(o => o.value === sel.value) || opts[sel.selectedIndex] || opts[0];
  lbl.textContent = activeOpt ? activeOpt.textContent : '';

  menu.innerHTML = '';
  opts.forEach(o => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'decia-select-opt' + (o.value === sel.value ? ' selected' : '');
    btn.innerHTML = `<span class="decia-select-check"><svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg></span><span class="decia-select-opt-text">${escapeHtml(o.textContent || '')}</span>`;
    btn.onclick = (ev) => {
      ev.stopPropagation();
      closeDeciaSelectWrap(wrap);
      if (sel.value !== o.value) {
        sel.value = o.value;
        sel.dispatchEvent(new Event('change', { bubbles: true }));
      }
      syncDeciaSelect(sel);
    };
    menu.appendChild(btn);
  });
}

function initDeciaSelect(sel) {
  if (!sel || sel._deciaWrap || sel.dataset.noCustom === '1' || sel.style.display === 'none') return;
  const wrap = document.createElement('div');
  wrap.className = 'decia-select-wrap';
  if (sel.style.width) wrap.style.width = sel.style.width;
  if (sel.style.maxWidth) wrap.style.maxWidth = sel.style.maxWidth;

  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'decia-select-btn';
  if (sel.style.height) btn.style.height = sel.style.height;
  btn.innerHTML = `<span class="decia-select-label"></span><svg class="decia-select-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"/></svg>`;

  const menu = document.createElement('div');
  menu.className = 'decia-select-menu';
  wrap._deciaMenu = menu;

  btn.onclick = (ev) => {
    ev.stopPropagation();
    const opening = !wrap.classList.contains('open');
    document.querySelectorAll('.decia-select-wrap.open').forEach(w => {
      if (w !== wrap) closeDeciaSelectWrap(w);
    });
    if (opening) {
      syncDeciaSelect(sel);
      wrap.classList.add('open');
      positionDeciaSelectMenu(wrap);
    } else {
      closeDeciaSelectWrap(wrap);
    }
  };

  wrap.appendChild(btn);
  wrap.appendChild(menu);

  sel.style.display = 'none';
  sel.parentNode.insertBefore(wrap, sel.nextSibling);
  sel._deciaWrap = wrap;

  sel.addEventListener('change', () => syncDeciaSelect(sel));
  if (typeof MutationObserver !== 'undefined') {
    const obs = new MutationObserver(() => syncDeciaSelect(sel));
    obs.observe(sel, { childList: true, subtree: true });
  }
  syncDeciaSelect(sel);
}

function initDeciaSelects() {
  document.querySelectorAll('select.auto-select').forEach(initDeciaSelect);
}

document.addEventListener('click', (e) => {
  document.querySelectorAll('.decia-select-wrap.open').forEach(w => {
    if (!w.contains(e.target) && !(w._deciaMenu && w._deciaMenu.contains(e.target))) {
      closeDeciaSelectWrap(w);
    }
  });
});

window.addEventListener('resize', () => {
  document.querySelectorAll('.decia-select-wrap.open').forEach(closeDeciaSelectWrap);
});

document.addEventListener('scroll', (e) => {
  if (e.target && e.target.classList && e.target.classList.contains('decia-select-menu')) return;
  document.querySelectorAll('.decia-select-wrap.open').forEach(closeDeciaSelectWrap);
}, true);

initDeciaSelects();

// ── App Updater & Release Notes Manager ─────────────────────────────────────
let _updatePollTimer = null;
let _updateLastState = null;

function renderUpdateToasts(st) {
  _updateLastState = st;
  const verEl = document.getElementById('updateCurrentVerText');
  if (verEl && st && st.current_version) {
    verEl.textContent = 'v' + st.current_version;
  }
  const auChk = document.getElementById('autoUpdateToggle');
  if (auChk && st && st.auto_update_enabled !== undefined) {
    auChk.checked = !!st.auto_update_enabled;
    syncSwitchStatusLabels(auChk.closest('label'));
  }

  const dlToast = document.getElementById('updateDownloadToast');
  const restartToast = document.getElementById('updateRestartToast');
  if (!st) return;

  if (dlToast) {
    if (st.downloading || st.paused) {
      dlToast.style.display = 'block';
      const pct = Math.min(100, Math.max(0, Math.round(st.progress_pct || 0)));
      const pctEl = document.getElementById('updateDlPct');
      const bytesEl = document.getElementById('updateDlBytes');
      const barEl = document.getElementById('updateDlBar');
      const lblEl = document.getElementById('updateDlLabel');
      const pauseIcon = document.getElementById('updateDlPauseIcon');
      const pauseText = document.getElementById('updateDlPauseText');

      if (pctEl) pctEl.textContent = pct + '%';
      if (bytesEl) bytesEl.textContent = formatBytesMB(st.downloaded_bytes) + (st.total_bytes ? (' / ' + formatBytesMB(st.total_bytes)) : '');
      if (barEl) barEl.style.width = pct + '%';
      if (lblEl) {
        lblEl.textContent = tUi(st.paused ? 'Update paused' : 'Downloading update');
      }
      if (pauseIcon && pauseText) {
        if (st.paused) {
          pauseIcon.innerHTML = '<polygon points="6 4 20 12 6 20 6 4"/>';
          pauseText.textContent = tUi('Resume');
        } else {
          pauseIcon.innerHTML = '<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>';
          pauseText.textContent = tUi('Pause');
        }
      }
    } else {
      dlToast.style.display = 'none';
    }
  }

  if (restartToast) {
    const showRestart = (st.ready_to_restart && !st.downloading);
    restartToast.style.display = showRestart ? 'flex' : 'none';
    const restartMsgEl = document.getElementById('updateRestartMsg');
    if (restartMsgEl && showRestart) {
      restartMsgEl.textContent = tUi(st.update_install_incomplete
        ? 'Update installation was not completed. Restart to install.'
        : 'Update downloaded. Restart to install.');
    }
  }

  if (st.downloading && !_updatePollTimer) {
    _updatePollTimer = setInterval(refreshUpdateStatus, 1000);
  } else if (!st.downloading && _updatePollTimer) {
    clearInterval(_updatePollTimer);
    _updatePollTimer = null;
  }

  if (st.whats_new && st.whats_new.version) {
    openWhatsNewModal(st.whats_new);
  }
}

async function refreshUpdateStatus() {
  try {
    const r = await fetch('/api/update/status', { cache: 'no-store' });
    if (!r.ok) return;
    const st = await r.json();
    renderUpdateToasts(st);
  } catch (_) {}
}

function onAutoUpdateToggleChange(chk) {
  if (!chk) return;
  syncSwitchStatusLabels(chk.closest('label'));
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
}

async function openUpdateCheckModal() {
  const modal = document.getElementById('updateCheckModal');
  const statusEl = document.getElementById('updateCheckStatusText');
  const metaEl = document.getElementById('updateCheckMetaText');
  const dlWrap = document.getElementById('updateCheckDownloadWrap');

  showNativeNotify(tUi('Checking for updates...'));

  try {
    const r = await fetch('/api/update/check', { method: 'POST' });
    const d = await r.json();
    if (d && d.status) renderUpdateToasts(d.status);
    if (!d || !d.ok) {
      showNativeNotify(tUi('Check failed. Please try again later.'));
      return;
    }
    const st = d.status || {};
    if (d.update_available && st.available_version) {
      if (statusEl) {
        statusEl.innerHTML = `<span style="color:var(--accent);font-weight:700;">${escapeHtml(tUi('New version available'))}: v${escapeHtml(st.available_version)}</span>`;
      }
      if (metaEl) {
        if (st.available_size_bytes > 0) {
          metaEl.textContent = formatBytesMB(st.available_size_bytes);
          metaEl.style.display = 'block';
        } else {
          metaEl.style.display = 'none';
        }
      }
      if (dlWrap) {
        dlWrap.style.display = (!st.ready_to_restart && !st.downloading) ? 'flex' : 'none';
      }
      if (modal) modal.classList.add('open');
    } else {
      showNativeNotify(`${tUi('Decia is up to date')} (v${st.current_version || ''})`);
    }
  } catch (_) {
    showNativeNotify(tUi('Check failed. Please try again later.'));
  }
}

function closeUpdateCheckModal() {
  const modal = document.getElementById('updateCheckModal');
  if (modal) modal.classList.remove('open');
}

async function startUpdateDownloadFromModal() {
  closeUpdateCheckModal();
  try {
    const r = await fetch('/api/update/download/start', { method: 'POST' });
    if (r.ok) renderUpdateToasts(await r.json());
  } catch (_) {}
}

async function togglePauseUpdateDownload() {
  if (!_updateLastState) return;
  const endpoint = _updateLastState.paused ? '/api/update/download/resume' : '/api/update/download/pause';
  try {
    const r = await fetch(endpoint, { method: 'POST' });
    if (r.ok) renderUpdateToasts(await r.json());
  } catch (_) {}
}

async function cancelUpdateDownload() {
  try {
    const r = await fetch('/api/update/download/cancel', { method: 'POST' });
    if (r.ok) renderUpdateToasts(await r.json());
  } catch (_) {}
}

async function restartToInstallUpdate() {
  try {
    await fetch('/api/update/restart', { method: 'POST' });
  } catch (_) {}
}

function openWhatsNewModal(info) {
  const modal = document.getElementById('whatsNewModal');
  const titleEl = document.getElementById('whatsNewTitle');
  const bodyEl = document.getElementById('whatsNewBody');
  if (!modal || !bodyEl) return;
  if (titleEl) {
    titleEl.textContent = `${tUi("What's New in Decia")} (v${info.version})`;
  }
  const notes = (info.notes || '').trim();
  bodyEl.textContent = notes ? notes : `${tUi('Updated to version')} v${info.version}`;
  modal.classList.add('open');
  fetch('/api/update/whats_new_ack', { method: 'POST' }).catch(() => {});
}

function closeWhatsNewModal() {
  const modal = document.getElementById('whatsNewModal');
  if (modal) modal.classList.remove('open');
}

setTimeout(refreshUpdateStatus, 1200);

async function triggerRateLimitRetry(optSid) {
  const sid = optSid || ((typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '');
  const entry = sid ? SESSION_LIMIT_BANNERS[sid] : null;
  if (!entry) {
    syncRateLimitBanner();
    return;
  }
  if (entry.timerId) {
    clearInterval(entry.timerId);
    entry.timerId = null;
  }
  const savedBubble = entry.bubble;
  const savedUserRow = entry.userRow;
  const savedResumable = entry.resumable;
  const savedPrompt = entry.lastPrompt;
  delete SESSION_LIMIT_BANNERS[sid];
  syncRateLimitBanner();

  let targetBubble = (savedBubble && document.body.contains(savedBubble)) ? savedBubble : null;
  if (!targetBubble && typeof SESS !== 'undefined' && SESS && SESS.id === sid) {
    const allAgents = document.querySelectorAll('#messages .bubble.agent');
    targetBubble = allAgents.length ? allAgents[allAgents.length - 1] : addBubble('agent', '');
  }
  if (targetBubble) {
    delete targetBubble._connPaused;
    delete targetBubble._rateLimited;
    agentDots(targetBubble, true);
  }
  if (typeof flushPendingSettingsSave === 'function') {
    await flushPendingSettingsSave();
  }
  const payloadMsg = savedResumable ? '__DECIA_RESUME__' : (savedPrompt || '__DECIA_RESUME__');
  sendStream(targetBubble, payloadMsg, sid, [], savedUserRow, null);
}

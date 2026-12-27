/* ========================================================
   ui-mcp.js — MCP servers management
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== MCP Servers Management ===== */
let MCP_SERVERS = [];

function parseMcpArgs(str) {
  str = (str || '').trim();
  if (!str) return [];
  if (str.startsWith('[') && str.endsWith(']')) {
    try {
      const arr = JSON.parse(str);
      if (Array.isArray(arr)) return arr.map(String);
    } catch(e) {}
  }
  const match = str.match(/(?:[^\s"']+|"[^"]*"|'[^']*')+/g);
  if (!match) return [];
  return match.map(s => s.replace(/^["']|["']$/g, ''));
}

function collectMcpFromDom(id) {
  const card = document.querySelector('.mcp-card[data-id="' + id + '"]');
  if (!card) return;
  const s = MCP_SERVERS.find(x => x.id === id);
  if (!s) return;
  const nameEl = card.querySelector('.mcp-name-input');
  if (nameEl) s.name = nameEl.value.trim();
  const transValEl = card.querySelector('.mcp-transport-val');
  if (transValEl) s.transport = transValEl.value;
  const enChk = card.querySelector('.mcp-enabled-chk');
  if (enChk) s.enabled = enChk.checked;
  const cmdEl = card.querySelector('.mcp-cmd-input');
  if (cmdEl) s.command = cmdEl.value.trim();
  const argsEl = card.querySelector('.mcp-args-input');
  if (argsEl) s.args = parseMcpArgs(argsEl.value);
  const urlEl = card.querySelector('.mcp-url-input');
  if (urlEl) s.url = urlEl.value.trim();
}

function collectAllMcpFromDom() {
  MCP_SERVERS.forEach(s => collectMcpFromDom(s.id));
}

function isMcpValid(s) {
  if (!s || !s.name || !s.name.trim()) return false;
  const isStdio = (s.transport !== 'sse');
  if (isStdio) {
    return !!(s.command && s.command.trim());
  } else {
    return !!(s.url && s.url.trim());
  }
}

function toggleMcpTransMenu(e, id) {
  if (e) e.stopPropagation();
  const pop = document.getElementById('mcpTransPop-' + id);
  const btn = document.getElementById('mcpTransBtn-' + id);
  if (!pop || !btn) return;
  const isOpen = pop.classList.contains('open');
  document.querySelectorAll('.mcp-trans-pop.open').forEach(p => p.classList.remove('open'));
  document.querySelectorAll('.mcp-trans-btn.open').forEach(b => b.classList.remove('open'));
  if (!isOpen) {
    pop.classList.add('open');
    btn.classList.add('open');
  }
}

function selectMcpTransport(e, id, transport) {
  if (e) e.stopPropagation();
  updateMcpTransport(id, transport);
  const pop = document.getElementById('mcpTransPop-' + id);
  const btn = document.getElementById('mcpTransBtn-' + id);
  if (pop) pop.classList.remove('open');
  if (btn) btn.classList.remove('open');
  const label = document.getElementById('mcpTransLabel-' + id);
  if (label) label.textContent = (transport === 'stdio' ? 'stdio (CLI)' : 'Streamable HTTP / SSE');
  const valEl = document.getElementById('mcpTransVal-' + id);
  if (valEl) valEl.value = transport;
  if (pop) {
    const items = pop.querySelectorAll('.proj-item');
    if (items.length >= 2) {
      items[0].classList.toggle('selected', transport === 'stdio');
      items[1].classList.toggle('selected', transport === 'sse');
    }
  }
}

function updateMcpTransport(id, transport) {
  const s = MCP_SERVERS.find(x => x.id === id);
  if (s) s.transport = transport;
  const stdioEl = document.getElementById('mcpStdio-' + id);
  const sseEl = document.getElementById('mcpSse-' + id);
  if (stdioEl) stdioEl.style.display = (transport === 'stdio' ? 'block' : 'none');
  if (sseEl) sseEl.style.display = (transport === 'sse' ? 'block' : 'none');
  const valEl = document.getElementById('mcpTransVal-' + id);
  if (valEl) valEl.value = transport;
}

function updateMcpServer(id) {
  collectMcpFromDom(id);
  const s = MCP_SERVERS.find(x => x.id === id);
  if (!s) return;
  const valid = isMcpValid(s);
  const card = document.querySelector(`.mcp-card[data-id="${id}"]`);
  if (card) {
    const titleEl = card.querySelector('.mcp-head-title');
    if (titleEl) {
      const isFa = document.body.getAttribute('data-lang') === 'fa';
      titleEl.textContent = s.name || tUi('New MCP Server');
    }
    const enChk = card.querySelector('.mcp-enabled-chk');
    const enLabel = card.querySelector('.mcp-enabled-label');
    if (enChk && enLabel) {
      enChk.disabled = !valid;
      if (!valid) {
        enChk.checked = false;
        s.enabled = false;
        enLabel.style.cursor = 'not-allowed';
        enLabel.style.opacity = '0.45';
        const isStdio = (s.transport !== 'sse');
        const isFa = document.body.getAttribute('data-lang') === 'fa';
        enLabel.title = tUi(isStdio ? 'Enter name and command first' : 'Enter name and URL first');
      } else {
        enLabel.style.cursor = 'pointer';
        enLabel.style.opacity = '1';
        enLabel.removeAttribute('title');
      }
    }
    const dot = card.querySelector('.prov-dot');
    if (dot) dot.classList.toggle('on', !!(s.enabled && valid));
  }
}

let MCP_OPEN = null;

function toggleMcpCard(id) {
  collectAllMcpFromDom();
  MCP_OPEN = (MCP_OPEN === id) ? null : id;
  renderMcpServers();
}

function toggleMcpEnabled(ev, id) {
  ev.stopPropagation();
  const chk = ev.target;
  collectMcpFromDom(id);
  const s = MCP_SERVERS.find(x => x.id === id);
  if (!s) return;
  const valid = isMcpValid(s);
  if (!valid) {
    chk.checked = false;
    s.enabled = false;
    const isStdio = (s.transport !== 'sse');
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    showNativeNotify(tUi(isStdio ? 'Please fill name and command first' : 'Please fill name and URL first'));
    return;
  }
  s.enabled = chk.checked;
  const card = document.querySelector(`.mcp-card[data-id="${id}"]`);
  if (card) {
    const dot = card.querySelector('.prov-dot');
    if (dot) dot.classList.toggle('on', !!s.enabled);
  }
  const linkedSkillId = (s.linked_skill) ? s.linked_skill : ((id === 'forma' || id === 'decia-kroma') ? id : null);
  if (linkedSkillId) {
    fetch('/api/skills/toggle', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: linkedSkillId, enabled: !!s.enabled })
    })
      .then(r => r.json())
      .then(d => {
        if (d && d.ok && Array.isArray(d.skills)) {
          SKILLS_CACHE = d.skills;
          if (typeof renderSkillsList === 'function') renderSkillsList();
        }
        const sCard = document.querySelector(`.skill-card[data-id="${linkedSkillId}"]`);
        if (sCard) {
          const sChk = sCard.querySelector('input[type="checkbox"]');
          if (sChk) sChk.checked = !!s.enabled;
          const sDot = sCard.querySelector('.prov-dot');
          if (sDot) sDot.classList.toggle('on', !!s.enabled);
        }
      })
      .catch(() => {});
  }
  persistCurrentSettingsSilently(() => {
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    showNativeNotify(tUi(s.enabled ? 'MCP server enabled & saved' : 'MCP server disabled & saved'));
  });
}

let _editingMcpId = null;

function addMcpServer() {
  openMcpModal(null);
}

let _recMcpItems = [];
let _recMcpUpdates = {};
let _recMcpChecking = false;
let _recMcpBusy = {};
let _recMcpDlState = null;
let _recMcpDlPollTimer = null;

function formatMcpBytes(b) {
  const n = Number(b || 0);
  if (n >= 1048576) return (n / 1048576).toFixed(1) + ' MB';
  if (n >= 1024) return Math.round(n / 1024) + ' KB';
  return n + ' B';
}

function switchMcpModalTab(tab) {
  const isRec = tab === 'recommended';
  const bRec = document.getElementById('mcpTabBtnRecommended');
  const bMan = document.getElementById('mcpTabBtnManual');
  const pRec = document.getElementById('mcpTabPaneRecommended');
  const pMan = document.getElementById('mcpTabPaneManual');
  if (bRec) bRec.classList.toggle('active', isRec);
  if (bMan) bMan.classList.toggle('active', !isRec);
  if (pRec) pRec.classList.toggle('active', isRec);
  if (pMan) pMan.classList.toggle('active', !isRec);
  if (!isRec) {
    setTimeout(() => {
      const inp = document.getElementById('mcpModalNameInput');
      if (inp) inp.focus();
    }, 30);
  }
}

function renderRecommendedMcpGrid() {
  const grid = document.getElementById('mcpRecommendedGrid');
  if (!grid) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if (!_recMcpItems || _recMcpItems.length === 0) {
    grid.innerHTML = `<div style="font-size:.8rem;color:var(--text-dim);">${escapeHtml(tUi('Loading...'))}</div>`;
    return;
  }
  grid.innerHTML = _recMcpItems.map(item => {
    const busy = !!_recMcpBusy[item.id] || (_recMcpDlState && _recMcpDlState.downloading && _recMcpDlState.id === item.id);
    const upd = _recMcpUpdates[item.id];
    const verBadge = item.installed_version ? `<span class="mcp-rec-ver">v${escapeHtml(item.installed_version)}</span>` : '';
    const desc = isFa ? (item.description_fa || item.description_en) : item.description_en;

    let actionsHtml = '';
    if (busy) {
      const st = (_recMcpDlState && _recMcpDlState.id === item.id) ? _recMcpDlState : null;
      const pct = st ? Math.min(100, Math.max(0, Math.round(st.progress_pct || 0))) : 0;
      const bytesTxt = st ? (formatMcpBytes(st.downloaded_bytes) + (st.total_bytes ? (' / ' + formatMcpBytes(st.total_bytes)) : '')) : '';
      actionsHtml = `<div class="mcp-dl-progress">
        <div class="mcp-dl-meta"><span>${escapeHtml(tUi('Downloading...'))} ${pct}%</span><span>${escapeHtml(bytesTxt)}</span></div>
        <div class="mcp-dl-track"><div class="mcp-dl-fill" style="width:${pct}%;"></div></div>
        <button type="button" class="mcp-dl-cancel-btn" onclick="cancelRecommendedMcp('${escapeHtml(item.id)}')">${escapeHtml(tUi('Cancel'))}</button>
      </div>`;
    } else if (item.installed && _recMcpChecking && item.repo_url) {
      actionsHtml = `<div class="mcp-rec-status-spin"><span class="subtask-spinner" style="width:14px;height:14px;flex-shrink:0;"></span><span>${escapeHtml(tUi('Checking for updates...'))}</span></div>`;
    } else if (item.installed) {
      const hasUpdate = Boolean(upd && upd.update_available);
      actionsHtml = hasUpdate
        ? `<button type="button" class="mcp-rec-btn primary" ${_recMcpChecking ? 'disabled' : ''} onclick="installRecommendedMcp('${escapeHtml(item.id)}', true)">${escapeHtml(tUi('Update'))}</button>`
        : `<button type="button" class="mcp-rec-btn primary" disabled>${escapeHtml(tUi('Installed'))}</button>`;
    } else {
      actionsHtml = `<button type="button" class="mcp-rec-btn primary" ${_recMcpChecking ? 'disabled' : ''} onclick="installRecommendedMcp('${escapeHtml(item.id)}', false)">${escapeHtml(tUi('Download'))}</button>`;
    }

    const iconSvg = item.id === 'decia-kroma'
      ? `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg>`
      : `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/></svg>`;
    const metaHtml = item.repo_url
      ? `<a href="${escapeHtml(item.repo_url)}" target="_blank" rel="noopener" style="color:var(--accent);text-decoration:none;">${escapeHtml(item.repo_url.replace(/^https?:\/\//, ''))}</a>`
      : `<span style="color:var(--text-dim);">${escapeHtml(isFa ? 'نسخه تست محلی (در انتظار گیت‌هاب)' : 'Local test build (GitHub pending)')}</span>`;

    return `<div class="mcp-rec-card">
      <div>
        <div class="mcp-rec-head">
          <div class="mcp-rec-title-wrap">
            <span class="mcp-rec-icon">${iconSvg}</span>
            <span class="mcp-rec-name">${escapeHtml(item.name)}</span>
          </div>
          ${verBadge}
        </div>
        <div class="mcp-rec-meta">${metaHtml}</div>
        <div class="mcp-rec-desc">${escapeHtml(desc)}</div>
      </div>
      <div class="mcp-rec-actions">${actionsHtml}</div>
    </div>`;
  }).join('');
}

async function loadRecommendedMcps() {
  if (_recMcpItems && _recMcpItems.length > 0) {
    renderRecommendedMcpGrid();
  }
  try {
    const res = await fetch('/api/mcp/recommended');
    const data = await res.json();
    if (data && data.ok && Array.isArray(data.items)) {
      _recMcpItems = data.items;
      const anyCheckableInstalled = _recMcpItems.some(i => i.installed && i.repo_url);
      _recMcpChecking = anyCheckableInstalled;
      _recMcpUpdates = {};
      renderRecommendedMcpGrid();

      if (anyCheckableInstalled) {
        try {
          const uRes = await fetch('/api/mcp/recommended/check_updates', { method: 'POST' });
          const uData = await uRes.json();
          if (uData && uData.updates) {
            _recMcpUpdates = uData.updates;
          }
        } catch (e) {}
        _recMcpChecking = false;
        renderRecommendedMcpGrid();
      }
    }
  } catch (e) {
    _recMcpChecking = false;
    renderRecommendedMcpGrid();
  }
}

function stopRecMcpDlPoll() {
  if (_recMcpDlPollTimer) {
    clearInterval(_recMcpDlPollTimer);
    _recMcpDlPollTimer = null;
  }
}

async function pollRecMcpDlStatus(id) {
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  try {
    const r = await fetch('/api/mcp/recommended/status', { cache: 'no-store' });
    const d = await r.json();
    const st = d && d.status ? d.status : null;
    if (!st) return;
    _recMcpDlState = st;
    renderRecommendedMcpGrid();

    if (!st.downloading) {
      stopRecMcpDlPoll();
      _recMcpBusy[id] = false;
      if (st.cancelled) {
        if (typeof showNativeNotify === 'function') {
          showNativeNotify(isFa ? 'دانلود لغو شد.' : 'Download cancelled.');
        }
      } else if (st.error) {
        if (typeof showNativeNotify === 'function') {
          showNativeNotify((isFa ? 'خطا در نصب: ' : 'Install error: ') + st.error);
        }
      } else if (st.done) {
        if (st.mcp_server) {
          MCP_SERVERS = (MCP_SERVERS || []).filter(x => x.id !== st.mcp_server.id);
          MCP_SERVERS.push(st.mcp_server);
          if (typeof renderMcpServers === 'function') renderMcpServers();
        }
        if (typeof loadSkillsList === 'function') loadSkillsList(true);
        if (typeof showNativeNotify === 'function') {
          const recItem = (_recMcpItems || []).find(x => x.id === id);
          const dispName = (recItem && recItem.name) ? recItem.name : id;
          let msg = isFa
            ? `${dispName} (v${st.version || ''}) نصب و اسکیل آن اضافه شد.`
            : `${dispName} (v${st.version || ''}) installed & skill added.`;
          if (st.node_missing) {
            msg += isFa ? ' (برای اجرا نیاز به Node.js است)' : ' (Node.js required to run)';
          }
          showNativeNotify(msg);
        }
      }
      _recMcpDlState = null;
      await loadRecommendedMcps();
    }
  } catch (e) {}
}

async function installRecommendedMcp(id, isUpdate) {
  if (_recMcpBusy[id]) return;
  _recMcpBusy[id] = true;
  _recMcpDlState = { downloading: true, id, downloaded_bytes: 0, total_bytes: 0, progress_pct: 0 };
  renderRecommendedMcpGrid();
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const recItem = (_recMcpItems || []).find(x => x.id === id);
  const dispName = (recItem && recItem.name) ? recItem.name : id;
  if (typeof showNativeNotify === 'function') {
    showNativeNotify(isFa ? (isUpdate ? `در حال آپدیت ${dispName}...` : `در حال دانلود و نصب ${dispName}...`) : (isUpdate ? `Updating ${dispName}...` : `Downloading & installing ${dispName}...`));
  }
  try {
    const res = await fetch('/api/mcp/recommended/install', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id })
    });
    const data = await res.json();
    if (!data || !data.ok) {
      _recMcpBusy[id] = false;
      _recMcpDlState = null;
      renderRecommendedMcpGrid();
      if (typeof showNativeNotify === 'function') showNativeNotify((isFa ? 'خطا در نصب: ' : 'Install error: ') + ((data && data.error) || 'Failed'));
      return;
    }
    stopRecMcpDlPoll();
    _recMcpDlPollTimer = setInterval(() => pollRecMcpDlStatus(id), 300);
    pollRecMcpDlStatus(id);
  } catch (e) {
    _recMcpBusy[id] = false;
    _recMcpDlState = null;
    renderRecommendedMcpGrid();
    if (typeof showNativeNotify === 'function') showNativeNotify((isFa ? 'خطا در دانلود: ' : 'Download failed: ') + String(e));
  }
}

async function cancelRecommendedMcp(id) {
  try {
    await fetch('/api/mcp/recommended/cancel', { method: 'POST' });
  } catch (e) {}
}

function openMcpModal(editId) {
  _editingMcpId = editId || null;
  const existing = _editingMcpId ? MCP_SERVERS.find(x => x.id === _editingMcpId) : null;
  const isEdit = !!existing;

  const box = document.getElementById('mcpModalBox');
  if (box) box.classList.toggle('is-edit', isEdit);

  const isReadOnlyRec = Boolean(existing && (existing.linked_skill || existing.id === 'forma'));

  document.getElementById('mcpModalTitle').textContent = tUi(isEdit ? 'Edit MCP Server' : 'Add MCP Server');
  const recLbl = document.getElementById('mcpTabLblRecommended');
  const manLbl = document.getElementById('mcpTabLblManual');
  if (recLbl) recLbl.textContent = tUi('Recommended');
  if (manLbl) manLbl.textContent = tUi('Manual Add');
  document.getElementById('mcpModalNameLbl').textContent = tUi('MCP Name');
  document.getElementById('mcpModalTransportLbl').textContent = tUi('Transport');
  document.getElementById('mcpModalCmdLbl').textContent = tUi('Command');
  document.getElementById('mcpModalArgsLbl').textContent = tUi('Arguments (optional)');
  document.getElementById('mcpModalUrlLbl').textContent = tUi('Server URL');
  document.getElementById('mcpModalCancelBtn').textContent = tUi(isReadOnlyRec ? 'Close' : 'Cancel');
  const saveBtn = document.getElementById('mcpModalSaveBtn');
  if (saveBtn) {
    saveBtn.textContent = tUi('Save MCP Server');
    saveBtn.style.display = isReadOnlyRec ? 'none' : '';
  }

  const nameInp = document.getElementById('mcpModalNameInput');
  const transBtn = document.getElementById('mcpModalTransBtn');
  const cmdInp = document.getElementById('mcpModalCmdInput');
  const argsInp = document.getElementById('mcpModalArgsInput');
  const urlInp = document.getElementById('mcpModalUrlInput');
  const errEl = document.getElementById('mcpModalErrMsg');
  const statusEl = document.getElementById('mcpModalProbeStatus');
  const toolsEl = document.getElementById('mcpModalToolsArea');

  if (existing) {
    nameInp.value = existing.name || '';
    const trans = existing.transport === 'sse' ? 'sse' : 'stdio';
    cmdInp.value = existing.command || '';
    argsInp.value = Array.isArray(existing.args) ? existing.args.join(' ') : (existing.args || '');
    urlInp.value = existing.url || '';
    onMcpModalTransportChange(trans);
  } else if (typeof _mcpAddDraft !== 'undefined' && _mcpAddDraft) {
    nameInp.value = _mcpAddDraft.name || '';
    cmdInp.value = _mcpAddDraft.command || '';
    argsInp.value = _mcpAddDraft.args || '';
    urlInp.value = _mcpAddDraft.url || '';
    onMcpModalTransportChange(_mcpAddDraft.transport === 'sse' ? 'sse' : 'stdio');
  } else {
    nameInp.value = '';
    cmdInp.value = '';
    argsInp.value = '';
    urlInp.value = '';
    onMcpModalTransportChange('stdio');
  }

  [nameInp, cmdInp, argsInp, urlInp].forEach(el => {
    if (!el) return;
    el.readOnly = isReadOnlyRec;
    el.disabled = isReadOnlyRec;
    el.style.opacity = isReadOnlyRec ? '0.68' : '';
    el.style.cursor = isReadOnlyRec ? 'not-allowed' : '';
  });
  if (transBtn) {
    transBtn.disabled = isReadOnlyRec;
    transBtn.style.opacity = isReadOnlyRec ? '0.68' : '';
    transBtn.style.cursor = isReadOnlyRec ? 'not-allowed' : '';
  }

  if (errEl) { errEl.style.display = 'none'; errEl.textContent = ''; }
  if (statusEl) statusEl.innerHTML = '';
  if (toolsEl) { toolsEl.style.display = 'none'; toolsEl.innerHTML = ''; }

  const ov = document.getElementById('mcpModalOverlay');
  if (ov) ov.classList.add('open');
  if (isEdit) {
    switchMcpModalTab('manual');
  } else {
    switchMcpModalTab('recommended');
    loadRecommendedMcps();
  }
}

let _mcpAddDraft = null;

function closeMcpModal() {
  if (!_editingMcpId) {
    const nEl = document.getElementById('mcpModalNameInput');
    const tEl = document.getElementById('mcpModalTransportVal');
    const cEl = document.getElementById('mcpModalCmdInput');
    const aEl = document.getElementById('mcpModalArgsInput');
    const uEl = document.getElementById('mcpModalUrlInput');
    if (nEl && cEl && aEl && uEl) {
      _mcpAddDraft = {
        name: nEl.value || '',
        transport: (tEl && tEl.value) || 'stdio',
        command: cEl.value || '',
        args: aEl.value || '',
        url: uEl.value || ''
      };
    }
  }
  const wrap = document.getElementById('mcpModalTransWrap');
  if (wrap) wrap.classList.remove('open');
  const ov = document.getElementById('mcpModalOverlay');
  if (ov) ov.classList.remove('open');
  _editingMcpId = null;
}

function cancelMcpModal() {
  if (!_editingMcpId) {
    _mcpAddDraft = null;
  }
  const wrap = document.getElementById('mcpModalTransWrap');
  if (wrap) wrap.classList.remove('open');
  const ov = document.getElementById('mcpModalOverlay');
  if (ov) ov.classList.remove('open');
  _editingMcpId = null;
}

function toggleMcpModalTransMenu(ev) {
  ev.stopPropagation();
  const btn = document.getElementById('mcpModalTransBtn');
  if (btn && btn.disabled) return;
  const wrap = document.getElementById('mcpModalTransWrap');
  if (!wrap) return;
  const opening = !wrap.classList.contains('open');
  document.querySelectorAll('.decia-select-wrap.open').forEach(w => {
    if (w !== wrap) w.classList.remove('open');
  });
  wrap.classList.toggle('open', opening);
}

function selectMcpModalTransport(ev, val) {
  if (ev) ev.stopPropagation();
  const wrap = document.getElementById('mcpModalTransWrap');
  if (wrap) wrap.classList.remove('open');
  onMcpModalTransportChange(val);
}

function onMcpModalTransportChange(val) {
  const isStdio = (val !== 'sse');
  const norm = isStdio ? 'stdio' : 'sse';
  const valEl = document.getElementById('mcpModalTransportVal');
  const lblEl = document.getElementById('mcpModalTransLabel');
  const pop = document.getElementById('mcpModalTransPop');
  if (valEl) valEl.value = norm;
  if (lblEl) lblEl.textContent = isStdio ? 'stdio (Local CLI command)' : 'Streamable HTTP / SSE (Remote endpoint)';
  if (pop) {
    pop.querySelectorAll('.decia-select-opt').forEach(btn => {
      btn.classList.toggle('selected', btn.dataset.val === norm);
    });
  }
  const stdioEl = document.getElementById('mcpModalStdioFields');
  const sseEl = document.getElementById('mcpModalSseFields');
  if (stdioEl) stdioEl.style.display = isStdio ? '' : 'none';
  if (sseEl) sseEl.style.display = isStdio ? 'none' : '';
}

function buildMcpPayloadFromModal() {
  const id = _editingMcpId || 'mcp-preview';
  const name = (document.getElementById('mcpModalNameInput').value || '').trim();
  const valEl = document.getElementById('mcpModalTransportVal');
  const transport = (valEl ? valEl.value : '') || 'stdio';
  const command = (document.getElementById('mcpModalCmdInput').value || '').trim();
  const args = parseMcpArgs(document.getElementById('mcpModalArgsInput').value || '');
  const url = (document.getElementById('mcpModalUrlInput').value || '').trim();
  return { id, name, transport, command, args, url };
}

function probeMcpInModal() {
  const cfg = buildMcpPayloadFromModal();
  const errEl = document.getElementById('mcpModalErrMsg');
  const isStdio = (cfg.transport !== 'sse');
  if ((isStdio && !cfg.command) || (!isStdio && !cfg.url)) {
    if (errEl) {
      errEl.textContent = tUi(isStdio ? 'Command is required for stdio' : 'Server URL is required for HTTP/SSE');
      errEl.style.display = 'block';
    }
    return;
  }
  if (errEl) errEl.style.display = 'none';

  const btn = document.getElementById('mcpModalProbeBtn');
  const statusEl = document.getElementById('mcpModalProbeStatus');
  const toolsEl = document.getElementById('mcpModalToolsArea');
  if (btn) btn.disabled = true;
  if (statusEl) statusEl.innerHTML = '<span style="color:var(--accent);">Testing connection…</span>';

  fetch('/api/mcp/probe', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(cfg)
  })
  .then(r => r.json())
  .then(res => {
    if (btn) btn.disabled = false;
    if (res.ok) {
      if (statusEl) statusEl.innerHTML = `<span style="color:#7ee787;font-weight:600;display:inline-flex;align-items:center;gap:4px;">${checkIconSvg(13)}<span>${escapeHtml(tUi('Connected'))}</span></span> (${res.tools_count} tools)`;
      if (toolsEl) {
        toolsEl.style.display = 'block';
        if (res.tools && res.tools.length) {
          toolsEl.innerHTML = '<div style="color:var(--text-dim);margin-bottom:.3rem;">Available Tools (' + res.tools.length + '):</div><div style="display:flex;flex-wrap:wrap;gap:.3rem;">' +
            res.tools.map(t => '<span style="background:rgba(255,255,255,0.08);padding:.15rem .45rem;border-radius:3px;font-family:monospace;font-size:.7rem;color:var(--text);">' + escapeHtml(t) + '</span>').join('') +
            '</div>';
        } else {
          toolsEl.innerHTML = '<span style="color:var(--text-dim);">Server connected, but 0 tools were advertised.</span>';
        }
      }
    } else {
      if (statusEl) statusEl.innerHTML = '<span style="color:#f85149;font-weight:600;">✗ Failed:</span> ' + escapeHtml(res.error || 'Connection error');
      if (toolsEl) toolsEl.style.display = 'none';
    }
  })
  .catch(err => {
    if (btn) btn.disabled = false;
    if (statusEl) statusEl.innerHTML = '<span style="color:#f85149;">Network error</span>';
  });
}

function saveMcpFromModal() {
  if (_editingMcpId) {
    const existing = (MCP_SERVERS || []).find(x => x.id === _editingMcpId);
    if (existing && (existing.linked_skill || existing.id === 'forma')) {
      return;
    }
  }
  const errEl = document.getElementById('mcpModalErrMsg');
  const payload = buildMcpPayloadFromModal();
  const isStdio = (payload.transport !== 'sse');

  if (!payload.name) {
    errEl.textContent = tUi('MCP name is required');
    errEl.style.display = 'block';
    document.getElementById('mcpModalNameInput').focus();
    return;
  }
  if (isStdio && !payload.command) {
    errEl.textContent = tUi('Command is required for stdio');
    errEl.style.display = 'block';
    document.getElementById('mcpModalCmdInput').focus();
    return;
  }
  if (!isStdio && !payload.url) {
    errEl.textContent = tUi('Server URL is required for HTTP/SSE');
    errEl.style.display = 'block';
    document.getElementById('mcpModalUrlInput').focus();
    return;
  }
  errEl.style.display = 'none';

  if (_editingMcpId) {
    const idx = MCP_SERVERS.findIndex(x => x.id === _editingMcpId);
    if (idx >= 0) {
      MCP_SERVERS[idx] = { ...MCP_SERVERS[idx], ...payload };
    }
  } else {
    MCP_SERVERS.push({
      id: 'mcp_' + Date.now().toString(36),
      ...payload,
      enabled: true
    });
  }

  if (!_editingMcpId) _mcpAddDraft = null;
  const wrap = document.getElementById('mcpModalTransWrap');
  if (wrap) wrap.classList.remove('open');
  const ov = document.getElementById('mcpModalOverlay');
  if (ov) ov.classList.remove('open');
  _editingMcpId = null;
  renderMcpServers();
  persistCurrentSettingsSilently(() => {
    showNativeNotify(tUi('MCP server saved'));
  });
}

let _depDeleteTimer = null;
let _depDeleteCallback = null;

function openDepDeleteModal(opts) {
  const modal = document.getElementById('depDeleteModal');
  const msgEl = document.getElementById('depDeleteMsg');
  const btn = document.getElementById('depDeleteConfirmBtn');
  if (!modal || !msgEl || !btn) return;

  if (_depDeleteTimer) {
    clearInterval(_depDeleteTimer);
    _depDeleteTimer = null;
  }
  _depDeleteCallback = opts && opts.onConfirm ? opts.onConfirm : null;

  msgEl.innerHTML = `<span lang-en><b>${escapeHtml(opts.itemName)}</b> has a linked dependency in <b>${escapeHtml(opts.depSectionEn)}</b>: <b>${escapeHtml(opts.depName)}</b>. Deleting this item will permanently remove both together.</span>`
    + `<span lang-fa>آیتم <b>${escapeHtml(opts.itemName)}</b> دارای یک وابستگی مرتبط در بخش <b>${escapeHtml(opts.depSectionFa)}</b> به نام <b>${escapeHtml(opts.depName)}</b> است. با حذف این مورد، هر دو به صورت هم‌زمان حذف خواهند شد.</span>`;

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

  _depDeleteTimer = setInterval(() => {
    left -= 1;
    updateBtn();
    if (left <= 0 && _depDeleteTimer) {
      clearInterval(_depDeleteTimer);
      _depDeleteTimer = null;
    }
  }, 1000);
}

function closeDepDeleteModal() {
  if (_depDeleteTimer) {
    clearInterval(_depDeleteTimer);
    _depDeleteTimer = null;
  }
  _depDeleteCallback = null;
  const modal = document.getElementById('depDeleteModal');
  if (modal) modal.classList.remove('open');
}

async function confirmDepDelete() {
  const btn = document.getElementById('depDeleteConfirmBtn');
  if (btn && btn.disabled) return;
  const cb = _depDeleteCallback;
  closeDepDeleteModal();
  if (typeof cb === 'function') await cb();
}

function removeMcpServer(ev, id) {
  const btn = ev.currentTarget;
  ev.stopPropagation();
  const srv = (MCP_SERVERS || []).find(x => x.id === id);
  const linkedSkillId = (srv && srv.linked_skill) ? srv.linked_skill : (id === 'forma' ? 'forma' : null);
  if (linkedSkillId) {
    const sk = (typeof SKILLS_CACHE !== 'undefined' && Array.isArray(SKILLS_CACHE))
      ? SKILLS_CACHE.find(s => s.id === linkedSkillId)
      : null;
    openDepDeleteModal({
      itemName: (srv && srv.name) || id,
      depName: (sk && sk.name) || linkedSkillId,
      depSectionEn: 'Skills',
      depSectionFa: 'اسکیل‌ها',
      onConfirm: async () => {
        try {
          const res = await fetch('/api/mcp/recommended/uninstall', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ id })
          });
          const data = await res.json();
          if (data && data.ok) {
            MCP_SERVERS = (MCP_SERVERS || []).filter(x => x.id !== id);
            if (MCP_OPEN === id) MCP_OPEN = null;
            renderMcpServers();
            if (typeof loadSkillsList === 'function') loadSkillsList(true);
            if (typeof loadRecommendedMcps === 'function') loadRecommendedMcps();
            showNativeNotify(tUi('MCP server removed'));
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
  collectAllMcpFromDom();
  MCP_SERVERS = MCP_SERVERS.filter(x => x.id !== id);
  if (MCP_OPEN === id) MCP_OPEN = null;
  renderMcpServers();
  persistCurrentSettingsSilently(() => {
    showNativeNotify(tUi('MCP server removed'));
  });
}

function renderMcpServers() {
  const list = document.getElementById('mcpServerList');
  if (!list) return;
  if (!MCP_SERVERS.length) {
    list.innerHTML = '<div class="card-box" style="text-align:center;color:var(--text-dim);font-size:.8rem;padding:1.4rem;grid-column:1/-1;"><span lang-en>No MCP servers configured — click “Add MCP Server” above to connect one.</span><span lang-fa>هیچ سرور MCP ثبت نشده است — برای اتصال، دکمه‌ی «افزودن سرور MCP» در بالا را بزنید.</span></div>';
    return;
  }

  list.innerHTML = MCP_SERVERS.map(s => {
    const isStdio = (s.transport !== 'sse');
    const argsStr = Array.isArray(s.args) ? s.args.join(' ') : (s.args || '');
    const valid = isMcpValid(s);
    const isLive = !!(s.enabled !== false && valid);
    const tipText = tUi(valid ? 'Enable / disable server' : (isStdio ? 'Enter name and command first' : 'Enter name and URL first'));

    const metaChips = isStdio
      ? `
        <div class="prov-meta-chip">
          <span class="chip-lbl">${escapeHtml(tUi('Command'))}</span>
          <span class="chip-val ${s.command ? 'active-role' : ''}" style="font-family:monospace;" title="${escapeHtml(s.command || '')}">${escapeHtml(s.command || '—')}</span>
        </div>
        <div class="prov-meta-chip">
          <span class="chip-lbl">${escapeHtml(tUi('Arguments (optional)'))}</span>
          <span class="chip-val" style="font-family:monospace;" title="${escapeHtml(argsStr)}">${escapeHtml(argsStr || '—')}</span>
        </div>
      `
      : `
        <div class="prov-meta-chip" style="grid-column:1/-1;">
          <span class="chip-lbl">${escapeHtml(tUi('Server URL'))}</span>
          <span class="chip-val ${s.url ? 'active-role' : ''}" style="font-family:monospace;" title="${escapeHtml(s.url || '')}">${escapeHtml(s.url || '—')}</span>
        </div>
      `;

    return `
      <div class="prov-card-compact card-box mcp-card" data-id="${escapeHtml(s.id)}">
        <div class="prov-card-header">
          <div style="display:flex;align-items:center;gap:.48rem;min-width:0;flex:1;">
            <span class="prov-dot ${isLive ? 'on' : ''}" title="${isLive ? 'Active' : 'Inactive'}"></span>
            <span class="prov-name" style="font-weight:700;font-size:.88rem;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${escapeHtml(s.name || '')}">${escapeHtml(s.name || tUi('New MCP Server'))}</span>
            <span style="font-size:.66rem;color:var(--text-dim);background:rgba(255,255,255,0.06);padding:.1rem .4rem;border-radius:4px;font-family:monospace;flex-shrink:0;">${escapeHtml(s.transport || 'stdio')}</span>
          </div>
          <label class="switch mcp-enabled-label" style="flex-shrink:0;cursor:${valid ? 'pointer' : 'not-allowed'};opacity:${valid ? '1' : '0.45'};" title="${escapeHtml(tipText)}">
            <input type="checkbox" class="mcp-enabled-chk" ${isLive ? 'checked' : ''} ${!valid ? 'disabled' : ''} onchange="toggleMcpEnabled(event, '${escapeHtml(s.id)}')">
            <span class="slider"></span>
          </label>
        </div>

        <div class="prov-card-badges-grid" style="margin-top:.65rem;">
          ${metaChips}
        </div>

        <div class="prov-card-footer">
          <button type="button" class="prov-remove" title="${escapeHtml(tUi('Delete'))}" onclick="removeMcpServer(event,'${escapeHtml(s.id)}')">${animDeleteIconSvg(14)}</button>
          <button type="button" class="prov-btn-config" onclick="openMcpModal('${escapeHtml(s.id)}')">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
            <span>${escapeHtml(tUi('Settings'))}</span>
          </button>
        </div>
      </div>`;
  }).join('');
}

function probeMcp(id) {
  collectMcpFromDom(id);
  const cfg = MCP_SERVERS.find(x => x.id === id);
  if (!cfg) return;

  const btn = document.getElementById('mcpProbeBtn-' + id);
  const statusEl = document.getElementById('mcpProbeStatus-' + id);
  const toolsEl = document.getElementById('mcpToolsArea-' + id);
  if (btn) btn.disabled = true;
  if (statusEl) {
    statusEl.innerHTML = '<span style="color:var(--accent);">Testing connection…</span>';
  }

  fetch('/api/mcp/probe', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(cfg)
  })
  .then(r => r.json())
  .then(res => {
    if (btn) btn.disabled = false;
    if (res.ok) {
      if (statusEl) {
        statusEl.innerHTML = `<span style="color:#7ee787;font-weight:600;display:inline-flex;align-items:center;gap:4px;">${checkIconSvg(13)}<span>${escapeHtml(tUi('Connected'))}</span></span> (${res.tools_count} tools)`;
      }
      if (toolsEl) {
        toolsEl.style.display = 'block';
        if (res.tools && res.tools.length) {
          toolsEl.innerHTML = '<div style="color:var(--text-dim);margin-bottom:.3rem;">Available Tools (' + res.tools.length + '):</div><div style="display:flex;flex-wrap:wrap;gap:.3rem;">' +
            res.tools.map(t => '<span style="background:rgba(255,255,255,0.08);padding:.15rem .45rem;border-radius:3px;font-family:monospace;font-size:.72rem;color:var(--text);">' + escapeHtml(t) + '</span>').join('') +
            '</div>';
        } else {
          toolsEl.innerHTML = '<span style="color:var(--text-dim);">Server connected, but 0 tools were advertised.</span>';
        }
      }
      persistCurrentSettingsSilently(() => {
        const isFa = document.body.getAttribute('data-lang') === 'fa';
        showNativeNotify(tUi('MCP connected & settings auto-saved'));
      });
    } else {
      if (statusEl) {
        statusEl.innerHTML = '<span style="color:#f85149;font-weight:600;">✗ Failed:</span> ' + escapeHtml(res.error || 'Connection error');
      }
      if (toolsEl) toolsEl.style.display = 'none';
    }
  })
  .catch(err => {
    if (btn) btn.disabled = false;
    if (statusEl) {
      statusEl.innerHTML = '<span style="color:#f85149;font-weight:600;">✗ Network error:</span> ' + escapeHtml(err.message);
    }
  });
}

/* Platform tab & info cache from /api/platform */
let platformCache=null;
function fetchPlatformInfo(cb){
  if(platformCache){
    updateOpenDirState(platformCache);
    if(cb) cb(platformCache);
    return;
  }
  fetch('/api/platform').then(r=>r.json()).then(p=>{
    platformCache=p;
    updateOpenDirState(p);
    if(cb) cb(p);
  }).catch(()=>{
    if(cb) cb(null);
  });
}

function updateOpenDirState(p){
  const btn=document.getElementById('btnOpenProjectsDir') || document.getElementById('btnOpenAgentDir');
  const btnChange=document.getElementById('btnChangeProjectsDir');
  const status=document.getElementById('openDirStatus');
  const desc=document.getElementById('projectsDirDesc') || document.getElementById('agentDirDesc');
  if(!btn||!p)return;
  const isFa=document.body.getAttribute('data-lang')==='fa';
  const curPath = p.projects_dir || p.data_dir || '';
  if(curPath&&desc){
    desc.title=curPath;
    const curPathShort = curPath.length > 50 ? '...' + curPath.slice(-47) : curPath;
    desc.innerHTML='<span lang-en>Root workspace where projects and files are stored:</span><span lang-fa>پوشه اصلی نگهداری پروژه‌ها و کدهای ایجنت:</span> <code style="font-size:0.73rem;padding:2px 6px;border-radius:4px;background:rgba(255,255,255,0.06);color:var(--accent);direction:ltr;display:inline-block;margin-top:3px;">'+escapeHtml(curPathShort)+'</code>';
  }
  if(p.can_open_dir===false){
    btn.disabled=true;
    if(btnChange) btnChange.disabled=true;
    btn.title=tUi('Disabled in headless terminal environment.');
    if(status){
      status.innerHTML='<span style="color:#d29922;font-size:0.75rem;">'+tUi('Disabled in headless')+'</span>';
    }
  }else{
    btn.disabled=false;
    if(btnChange) btnChange.disabled=false;
    btn.title=tUi('Open projects directory');
    if(status&&status.innerHTML.includes('Disabled'))status.innerHTML='';
  }
}

function openProjectsDirClick(){
  const btn=document.getElementById('btnOpenProjectsDir') || document.getElementById('btnOpenAgentDir');
  if(!btn||btn.disabled)return;
  const isFa=document.body.getAttribute('data-lang')==='fa';
  btn.disabled=true;
  fetch('/api/open_projects_dir',{method:'POST'})
    .then(r=>r.json())
    .then(d=>{
      btn.disabled=false;
      if(d&&d.ok){
        const os=(platformCache&&platformCache.os)?platformCache.os.toLowerCase():'';
        let msg='';
        if(os==='macos'){
          msg=tUi('Opened in Finder');
        }else if(os==='windows'){
          msg=tUi('Opened in Windows Explorer');
        }else{
          msg=tUi('Opened in File Manager');
        }
        showNativeNotify(msg);
      }else{
        const err=(d&&d.error)||'Failed';
        const msg=tUi('Failed to open directory: {err}',{err});
        showNativeNotify(msg);
      }
    })
    .catch(err=>{
      btn.disabled=false;
      const msg=tUi('Failed to open directory: {err}',{err:err.message||''});
      showNativeNotify(msg);
    });
}

function fillPlatform(){
  const rows=document.getElementById('platformRows');
  if(!rows)return;
  rows.innerHTML='';
  const fa=document.body.getAttribute('data-lang')==='fa';
  const t=(en,fax)=>fa?fax:en;
  const render=p=>{
    add(rows,t('Operating System','سیستم‌عامل'),p.os_label||p.os);
    if(p.os==='linux'&&p.distro){add(rows,t('Distro','توزیع'),(p.distro||'—')+(p.in_wsl?t(' (inside WSL)',' (داخل WSL)'):''));}
    if(p.os==='windows'&&p.wsl){add(rows,t('WSL','WSL'),p.wsl.installed?(p.wsl.distro?t('Installed — ','نصب‌شده — ')+p.wsl.distro:t('Installed — no distro','نصب‌شده — بدون توزیع')):t('Not installed','نصب نشده'));}
    add(rows,t('Runtime','بستر اجرا'),p.runtime==='web'?t('Web (HTTP server)','وب (سرویس HTTP)'):p.runtime);
    if(p.runtime==='web'){add(rows,t('Address','آدرس'),p.url||'');}
    if(p.data_dir){add(rows,t('Agent Directory','پوشه ایجنت'),p.data_dir);}
    if(p.projects_dir){add(rows,t('Projects Directory','پوشه پروژه‌ها'),p.projects_dir);}
  };
  const add=(rows,k,v)=>{rows.insertAdjacentHTML('beforeend','<div class="info-row"><span class="k">'+k+'</span><span class="v">'+v+'</span></div>');};
  if(platformCache){render(platformCache);return;}
  rows.innerHTML='<div class="info-row"><span class="v">'+t('Loading…','در حال بارگذاری…')+'</span></div>';
  fetchPlatformInfo(p=>{
    if(!p){rows.innerHTML='<div class="info-row"><span class="v" style="color:#f88;">'+t('Failed to fetch platform info','خطا در دریافت اطلاعات پلتفرم')+'</span></div>';return;}
    rows.innerHTML='';
    render(p);
  });
}

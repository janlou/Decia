/* ========================================================
   ui-terminal.js — Terminal drawer, process dropdown and terminal commands
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ========================================================
   TERMINAL & MONITORED PROCESSES MANAGER
   ======================================================== */
window.TERMINAL_STATE = {
  activeProcId: null,
  processes: {},
  logs: {},
  autoScroll: true
};

function toggleTerminalDrawer(){
  triggerBottomBtnAnim('.terminal-btn-fixed');
  const ov = document.getElementById('terminalModalOverlay');
  if(!ov) return;
  if(ov.classList.contains('open')){
    closeTerminalDrawer();
  } else {
    openTerminalDrawer();
  }
}

async function openTerminalDrawer(procId){
  const ov = document.getElementById('terminalModalOverlay');
  if(!ov) return;
  ov.classList.add('open');
  await refreshTerminalProcesses(procId);
  setTimeout(() => {
    const inp = document.getElementById('terminalCmdInput');
    if(inp) inp.focus();
  }, 100);
}

function closeTerminalDrawer(){
  const ov = document.getElementById('terminalModalOverlay');
  if(ov) ov.classList.remove('open');
  closeTerminalDropdown();
}

let termCmdHistory = [];
let termCmdHistoryIdx = -1;

function isProcessWaitingForInput(p){
  if(!p) return false;
  if(p.status !== 'running' && p.status !== 'background_running') return false;
  const logs = window.TERMINAL_STATE.logs[p.id] || [];
  if(logs.length === 0) return false;
  const lastLine = (logs[logs.length - 1].text || '').trim();
  const promptRegex = /(?:\[y\/n\]|\(y\/n\)|\[Y\/n\]|\(Y\/n\)|proceed\?|password:|enter.*:|choose.*:|selection:|\[sudo\]|press any key|\? )$/i;
  return promptRegex.test(lastLine);
}

function focusTerminalInlineInput(event){
  const sel = window.getSelection();
  if(sel && sel.toString().trim().length > 0) return;
  const inp = document.getElementById('termInlineInput');
  if(inp && !inp.disabled){
    inp.focus();
  }
}

async function onTerminalInlineKeydown(e){
  const inp = document.getElementById('termInlineInput');
  if(!inp) return;
  if(e.key === 'ArrowUp'){
    e.preventDefault();
    if(termCmdHistory.length > 0 && termCmdHistoryIdx > 0){
      termCmdHistoryIdx--;
      inp.value = termCmdHistory[termCmdHistoryIdx] || '';
    }
    return;
  }
  if(e.key === 'ArrowDown'){
    e.preventDefault();
    if(termCmdHistory.length > 0 && termCmdHistoryIdx < termCmdHistory.length - 1){
      termCmdHistoryIdx++;
      inp.value = termCmdHistory[termCmdHistoryIdx] || '';
    } else {
      termCmdHistoryIdx = termCmdHistory.length;
      inp.value = '';
    }
    return;
  }
  if(e.key === 'Enter'){
    e.preventDefault();
    const val = inp.value;
    const cmd = val.trim();
    if(!cmd && !val) return;

    const activeId = window.TERMINAL_STATE.activeProcId;
    const p = activeId ? window.TERMINAL_STATE.processes[activeId] : null;
    const isRunning = (p && (p.status === 'running' || p.status === 'background_running'));
    const waitingInput = isProcessWaitingForInput(p);

    if(isRunning && waitingInput){
      inp.value = '';
      if(!window.TERMINAL_STATE.logs[activeId]) window.TERMINAL_STATE.logs[activeId] = [];
      window.TERMINAL_STATE.logs[activeId].push({ type: 'prompt', text: '> ' + val });
      renderTerminalView(p);
      try {
        await fetch('/api/terminal/stdin', {
          method: 'POST',
          headers: {'Content-Type': 'application/json'},
          body: JSON.stringify({ id: activeId, input: val })
        });
      } catch(err){}
      return;
    }

    if(isRunning && !waitingInput){
      return;
    }

    if(typeof isSendWorking === 'function' && isSendWorking()){
      const isFa = document.body.getAttribute('data-lang') === 'fa';
      showNativeNotifytUi('Agent is executing; concurrent commands restricted.');
      return;
    }

    termCmdHistory.push(cmd);
    termCmdHistoryIdx = termCmdHistory.length;
    inp.value = '';
    executeTerminalCommandDirect(cmd);
  }
}

async function executeTerminalCommandDirect(cmd){
  if(!cmd || !cmd.trim()) return;
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  try {
    const res = await fetch('/api/terminal/exec', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ command: cmd, session_id: sid })
    });
    const d = await res.json();
    if(d.ok && d.proc_id){
      const procId = d.proc_id;
      window.TERMINAL_STATE.activeProcId = procId;
      window.TERMINAL_STATE.logs[procId] = [
        { type: 'prompt', text: '$ ' + cmd }
      ];
      await refreshTerminalProcesses(procId);

      let pollCount = 0;
      const pollTimer = setInterval(async () => {
        pollCount++;
        try {
          const lres = await fetch('/api/terminal/logs?id=' + encodeURIComponent(procId));
          const ldata = await lres.json();
          if(ldata.ok && ldata.info){
            const p = ldata.info;
            window.TERMINAL_STATE.processes[procId] = p;
            const updatedLogs = [
              { type: 'prompt', text: '$ ' + cmd }
            ];
            for(const ln of (ldata.logs || [])){
              updatedLogs.push({ type: 'stdout', text: ln });
            }
            if(p.status !== 'running' && p.status !== 'background_running'){
              clearInterval(pollTimer);
              updatedLogs.push({
                type: (p.exit_code === 0 ? 'success' : 'stderr'),
                text: '[Process finished with exit code ' + (p.exit_code !== undefined ? p.exit_code : 0) + ']'
              });
            }
            window.TERMINAL_STATE.logs[procId] = updatedLogs;
            if(window.TERMINAL_STATE.activeProcId === procId){
              renderTerminalView(p);
            }
          } else {
            clearInterval(pollTimer);
          }
        } catch(err){
          clearInterval(pollTimer);
        }
        if(pollCount > 1200){
          clearInterval(pollTimer);
        }
      }, 250);
    } else {
      alert(d.error || 'Execution failed');
    }
  } catch(err){
    alert('Error running command: ' + err.message);
  }
}

function toggleTerminalMax(){
  const win = document.getElementById('terminalWindow');
  if(win) win.classList.toggle('maximized');
}

function activateTerminalDot(active){
  const dot = document.getElementById('terminalDot');
  if(dot) dot.classList.toggle('active', Boolean(active));
}

function toggleTerminalDropdown(event){
  if(event) event.stopPropagation();
  const anchor = document.getElementById('terminalDropdownAnchor');
  if(anchor) anchor.classList.toggle('open');
}

function closeTerminalDropdown(){
  const anchor = document.getElementById('terminalDropdownAnchor');
  if(anchor) anchor.classList.remove('open');
}

document.addEventListener('click', function(e){
  const anchor = document.getElementById('terminalDropdownAnchor');
  if(anchor && anchor.classList.contains('open') && !anchor.contains(e.target)){
    anchor.classList.remove('open');
  }
});

async function selectTerminalProc(procId){
  closeTerminalDropdown();
  if(!procId) return;
  window.TERMINAL_STATE.activeProcId = procId;
  await switchTerminalProc(procId);
  highlightActiveMenuItem(procId);
}

async function removeTerminalLog(event, procId){
  if(event) event.stopPropagation();
  if(!procId) return;
  try {
    const res = await fetch('/api/terminal/remove', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id: procId })
    });
    const d = await res.json();
    if(d.ok){
      delete window.TERMINAL_STATE.processes[procId];
      delete window.TERMINAL_STATE.logs[procId];
      if(window.TERMINAL_STATE.activeProcId === procId){
        window.TERMINAL_STATE.activeProcId = null;
      }
      await refreshTerminalProcesses();
    }
  } catch(e){
    console.error('Failed to remove terminal log:', e);
  }
}

async function clearAllFinishedTerminals(event){
  if(event) event.stopPropagation();
  try {
    const res = await fetch('/api/terminal/clear_finished', {
      method: 'POST'
    });
    const d = await res.json();
    if(d.ok){
      for(const id in window.TERMINAL_STATE.processes){
        const st = window.TERMINAL_STATE.processes[id].status;
        if(st !== 'running' && st !== 'background_running'){
          delete window.TERMINAL_STATE.processes[id];
          delete window.TERMINAL_STATE.logs[id];
        }
      }
      if(window.TERMINAL_STATE.activeProcId && !window.TERMINAL_STATE.processes[window.TERMINAL_STATE.activeProcId]){
        window.TERMINAL_STATE.activeProcId = null;
      }
      await refreshTerminalProcesses();
    }
  } catch(e){
    console.error('Failed to clear finished terminals:', e);
  }
}

async function killProcessFromMenu(event, procId){
  if(event) event.stopPropagation();
  if(!procId) return;
  try {
    const res = await fetch('/api/terminal/kill', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id: procId })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify('Process terminated');
      if(window.TERMINAL_STATE.logs[procId]){
        window.TERMINAL_STATE.logs[procId].push({ type: 'meta', text: '[Process terminated by user]' });
      }
      setTimeout(() => refreshTerminalProcesses(procId), 300);
    } else {
      showNativeNotify(d.error || 'Failed to stop process');
    }
  } catch(e){
    showNativeNotify('Error stopping process: ' + e.message);
  }
}

function updateDropdownHeader(){
  const procId = window.TERMINAL_STATE.activeProcId;
  const p = procId ? window.TERMINAL_STATE.processes[procId] : null;
  const dot = document.getElementById('terminalProcDot');
  const label = document.getElementById('terminalProcLabel');
  const tag = document.getElementById('terminalStatusTag');

  if(!p){
    if(dot) dot.className = 'term-proc-dot idle';
    if(label){
      label.innerHTML = '<span lang-en>No active processes</span><span lang-fa>بدون فرآیند فعال</span>';
      label.title = '';
    }
    if(tag){
      tag.className = 'term-proc-tag completed';
      tag.textContent = 'IDLE';
    }
    return;
  }

  const isRunning = (p.status === 'running');
  const isBg = (p.status === 'background_running');
  const isOk = (p.status === 'completed' && (p.exit_code === 0 || p.exit_code === undefined));

  if(dot){
    dot.className = 'term-proc-dot ' + (isRunning ? 'running' : (isBg ? 'background_running' : (isOk ? 'completed' : 'failed')));
  }

  if(label){
    const pidStr = p.pid ? ('[' + p.pid + '] ') : '';
    const cmd = p.command || 'terminal';
    const shortCmd = (cmd.length > 24) ? cmd.slice(0, 24) + '…' : cmd;
    label.textContent = pidStr + shortCmd;
    label.title = (p.pid ? ('PID ' + p.pid + ': ') : '') + cmd;
  }

  if(tag){
    if(isBg){
      tag.className = 'term-proc-tag background_running';
      tag.textContent = 'BACKGROUND';
    } else if(isRunning){
      tag.className = 'term-proc-tag running';
      tag.textContent = 'RUNNING';
    } else if(isOk){
      tag.className = 'term-proc-tag completed';
      tag.textContent = 'COMPLETED';
    } else {
      tag.className = 'term-proc-tag failed';
      tag.textContent = (p.status === 'killed') ? 'KILLED' : 'FAILED';
    }
  }
}

function highlightActiveMenuItem(activeId){
  const items = document.querySelectorAll('.term-menu-item');
  items.forEach(el => {
    if(el.getAttribute('data-proc-id') === activeId){
      el.classList.add('current');
    } else {
      el.classList.remove('current');
    }
  });
}

async function refreshTerminalProcesses(selectProcId){
  try {
    const res = await fetch('/api/terminal/processes');
    const data = await res.json();
    const procs = (data && Array.isArray(data.processes)) ? data.processes : (Array.isArray(data) ? data : []);

    for(const p of procs){
      window.TERMINAL_STATE.processes[p.id] = p;
    }

    const activeProcs = procs.filter(p => p.status === 'running' || p.status === 'background_running');
    const historyProcs = procs.filter(p => p.status !== 'running' && p.status !== 'background_running');

    activeProcs.sort((a,b) => (b.start_time || 0) - (a.start_time || 0));
    historyProcs.sort((a,b) => (b.start_time || 0) - (a.start_time || 0));

    const activeCountEl = document.getElementById('termActiveCount');
    const historyCountEl = document.getElementById('termHistoryCount');
    if(activeCountEl) activeCountEl.textContent = activeProcs.length;
    if(historyCountEl) historyCountEl.textContent = historyProcs.length;

    activateTerminalDot(activeProcs.length > 0);

    const activeList = document.getElementById('termActiveList');
    const historyList = document.getElementById('termHistoryList');

    if(activeList){
      if(activeProcs.length === 0){
        activeList.innerHTML = '<div style="padding:.5rem;font-size:.72rem;color:var(--text-dim);text-align:center;"><span lang-en>No active running processes</span><span lang-fa>هیچ فرآیند فعالی در حال اجرا نیست</span></div>';
      } else {
        let html = '';
        for(const p of activeProcs){
          const isBg = (p.status === 'background_running');
          const dotCls = isBg ? 'background_running' : 'running';
          const shortCmd = (p.command && p.command.length > 24) ? escapeHtml(p.command.slice(0, 24)) + '…' : escapeHtml(p.command || 'bash');
          const pidText = p.pid ? `[${p.pid}]` : '';
          html += `
            <div class="term-menu-item" data-proc-id="${escapeHtml(p.id)}" onclick="selectTerminalProc('${escapeHtml(p.id)}')">
              <div class="tmi-left">
                <span class="tmi-dot ${dotCls}"></span>
                <span class="tmi-cmd" title="${escapeHtml(p.command || '')}">${shortCmd}</span>
                ${pidText ? `<span class="tmi-pid">${pidText}</span>` : ''}
              </div>
              <div class="tmi-right">
                <span class="tmi-status ${p.status}">${isBg ? 'BG' : 'RUN'}</span>
                <button type="button" class="tmi-stop-btn" onclick="killProcessFromMenu(event, '${escapeHtml(p.id)}')" title="Stop"><svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor"><rect x="5" y="5" width="14" height="14" rx="2"/></svg></button>
              </div>
            </div>`;
        }
        activeList.innerHTML = html;
      }
    }

    if(historyList){
      if(historyProcs.length === 0){
        historyList.innerHTML = '<div style="padding:.5rem;font-size:.72rem;color:var(--text-dim);text-align:center;"><span lang-en>No finished logs</span><span lang-fa>هیچ لاگ قبلی وجود ندارد</span></div>';
      } else {
        let html = '';
        for(const p of historyProcs){
          const isOk = (p.status === 'completed' && (p.exit_code === 0 || p.exit_code === undefined));
          const dotCls = isOk ? 'completed' : 'failed';
          const shortCmd = (p.command && p.command.length > 22) ? escapeHtml(p.command.slice(0, 22)) + '…' : escapeHtml(p.command || 'cmd');
          const pidText = p.pid ? `[${p.pid}]` : '';
          const statusLabel = isOk ? '0' : (p.status === 'killed' ? 'STOP' : `${p.exit_code !== undefined ? p.exit_code : 'ERR'}`);
          html += `
            <div class="term-menu-item" data-proc-id="${escapeHtml(p.id)}" onclick="selectTerminalProc('${escapeHtml(p.id)}')">
              <div class="tmi-left">
                <span class="tmi-dot ${dotCls}"></span>
                <span class="tmi-cmd" title="${escapeHtml(p.command || '')}">${shortCmd}</span>
                ${pidText ? `<span class="tmi-pid">${pidText}</span>` : ''}
              </div>
              <div class="tmi-right">
                <span class="tmi-status ${isOk ? 'completed' : 'failed'}">${statusLabel}</span>
                <button type="button" class="tmi-close-btn" onclick="removeTerminalLog(event, '${escapeHtml(p.id)}')" title="Remove log"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button>
              </div>
            </div>`;
        }
        historyList.innerHTML = html;
      }
    }

    let targetId = selectProcId || window.TERMINAL_STATE.activeProcId;
    if(!targetId || !window.TERMINAL_STATE.processes[targetId]){
      if(activeProcs.length > 0){
        targetId = activeProcs[0].id;
      } else if(historyProcs.length > 0){
        targetId = historyProcs[0].id;
      } else {
        targetId = null;
      }
    }

    window.TERMINAL_STATE.activeProcId = targetId;

    if(targetId && window.TERMINAL_STATE.processes[targetId]){
      await switchTerminalProc(targetId);
      highlightActiveMenuItem(targetId);
    } else {
      renderTerminalView(null);
    }
    updateDropdownHeader();

  } catch(e) {
    console.error('Failed to refresh terminal processes:', e);
  }
}

async function switchTerminalProc(procId){
  const p = window.TERMINAL_STATE.processes[procId];
  if(!p) return;

  if(!window.TERMINAL_STATE.logs[procId] || window.TERMINAL_STATE.logs[procId].length === 0){
    try {
      const res = await fetch('/api/terminal/logs?id=' + encodeURIComponent(procId));
      const data = await res.json();
      if(data.ok && Array.isArray(data.logs)){
        window.TERMINAL_STATE.logs[procId] = [
          { type: 'prompt', text: '$ ' + (p.command || '') }
        ];
        for(const ln of data.logs){
          window.TERMINAL_STATE.logs[procId].push({ type: 'stdout', text: ln });
        }
        if(p.status === 'completed' || p.status === 'failed'){
          window.TERMINAL_STATE.logs[procId].push({
            type: (p.exit_code === 0 ? 'success' : 'stderr'),
            text: '[Process finished with exit code ' + (p.exit_code !== undefined ? p.exit_code : 0) + ']'
          });
        }
      }
    } catch(e){}
  }

  renderTerminalView(p);
}

function renderTerminalView(p){
  const projBadge = document.getElementById('terminalProjBadge');
  const statusTag = document.getElementById('terminalStatusTag');
  const stopBtn = document.getElementById('terminalStopBtn');
  const infoCmd = document.getElementById('terminalInfoCmd');
  const infoPid = document.getElementById('terminalInfoPid');
  const infoCwd = document.getElementById('terminalInfoCwd');
  const body = document.getElementById('terminalBody');

  if(!p){
    if(projBadge) projBadge.textContent = '—';
    if(statusTag){ statusTag.className = 'term-proc-tag completed'; statusTag.textContent = 'IDLE'; }
    if(stopBtn) stopBtn.disabled = true;
    if(infoCmd) infoCmd.textContent = 'Ready';
    if(infoPid) infoPid.textContent = 'PID: —';
    if(infoCwd) infoCwd.textContent = 'CWD: —';
    if(body){
      body.innerHTML = `
        <div class="term-line meta">[Terminal ready]</div>
        <div class="term-line term-interactive-line" id="termInteractiveLine">
          <span class="term-prompt-sym">$</span>
          <input type="text" id="termInlineInput" class="term-inline-input" spellcheck="false" autocomplete="off" onkeydown="onTerminalInlineKeydown(event)" />
        </div>
      `;
      body.scrollTop = body.scrollHeight;
    }
    updateDropdownHeader();
    return;
  }

  if(projBadge) projBadge.textContent = p.project ? ('[' + p.project + ']') : '[project]';
  if(infoCmd) infoCmd.textContent = '$ ' + (p.command || '—');
  if(infoPid) infoPid.textContent = 'PID: ' + (p.pid || '—');
  if(infoCwd) infoCwd.textContent = 'STATUS: ' + p.status;

  const isRunning = (p.status === 'running' || p.status === 'background_running');
  if(stopBtn) stopBtn.disabled = !isRunning;

  if(statusTag){
    const isBg = (p.status === 'background_running');
    const isOk = (p.status === 'completed' && (p.exit_code === 0 || p.exit_code === undefined));
    statusTag.className = 'term-proc-tag ' + (
      isRunning ? (isBg ? 'background_running' : 'running') :
      (isOk ? 'completed' : 'failed')
    );
    statusTag.textContent = isBg ? 'BACKGROUND' : (isRunning ? 'RUNNING' : (isOk ? 'COMPLETED' : 'FAILED'));
  }

  if(body){
    const logs = window.TERMINAL_STATE.logs[p.id] || [{ type: 'prompt', text: '$ ' + (p.command || '') }];
    let html = '';
    for(const item of logs){
      const cls = (item.type === 'stderr') ? 'stderr' : (item.type === 'prompt') ? 'prompt' : (item.type === 'meta') ? 'meta' : (item.type === 'success') ? 'success' : '';
      html += '<div class="term-line ' + cls + '">' + escapeHtml(item.text) + '</div>';
    }

    const waitingInput = isProcessWaitingForInput(p);
    const agentActive = (typeof isSendWorking === 'function' && isSendWorking());

    if(isRunning && waitingInput){
      html += `
        <div class="term-line term-interactive-line" id="termInteractiveLine">
          <span class="term-prompt-sym">&gt;</span>
          <input type="text" id="termInlineInput" class="term-inline-input" spellcheck="false" autocomplete="off" placeholder="Enter input..." onkeydown="onTerminalInlineKeydown(event)" />
        </div>
      `;
    } else if(isRunning){
      html += `
        <div class="term-line term-interactive-line" id="termInteractiveLine">
          <span class="term-executing-hint" style="color:var(--accent);font-size:0.75rem;padding:2px 0;">(running...)</span>
        </div>
      `;
    } else {
      const promptDisabled = agentActive ? 'disabled' : '';
      const hint = agentActive ? '<span class="term-executing-hint">(agent active)</span>' : '';
      html += `
        <div class="term-line term-interactive-line" id="termInteractiveLine">
          <span class="term-prompt-sym">$</span>
          <input type="text" id="termInlineInput" class="term-inline-input" ${promptDisabled} spellcheck="false" autocomplete="off" onkeydown="onTerminalInlineKeydown(event)" />
          ${hint}
        </div>
      `;
    }

    body.innerHTML = html;
    body.scrollTop = body.scrollHeight;
  }
  updateDropdownHeader();
}

async function killSelectedTerminalProc(){
  const procId = window.TERMINAL_STATE.activeProcId;
  if(!procId) return;
  const stopBtn = document.getElementById('terminalStopBtn');
  if(stopBtn) stopBtn.disabled = true;

  try {
    const res = await fetch('/api/terminal/kill', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id: procId })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify('Process terminated');
      if(window.TERMINAL_STATE.logs[procId]){
        window.TERMINAL_STATE.logs[procId].push({ type: 'meta', text: '[Process terminated by user]' });
      }
      setTimeout(() => refreshTerminalProcesses(procId), 300);
    } else {
      showNativeNotify(d.error || 'Failed to stop process');
    }
  } catch(e){
    showNativeNotify('Error stopping process: ' + e.message);
  }
}

function clearTerminalLogs(){
  const procId = window.TERMINAL_STATE.activeProcId;
  if(procId && window.TERMINAL_STATE.logs[procId]){
    window.TERMINAL_STATE.logs[procId] = [];
  }
  window.TERMINAL_STATE.activeProcId = null;
  updateDropdownHeader();
  const infoCmd = document.getElementById('terminalInfoCmd');
  if(infoCmd) infoCmd.textContent = 'Ready';
  const infoPid = document.getElementById('terminalInfoPid');
  if(infoPid) infoPid.textContent = 'PID: —';
  const infoCwd = document.getElementById('terminalInfoCwd');
  if(infoCwd) infoCwd.textContent = 'CWD: —';
  const stopBtn = document.getElementById('terminalStopBtn');
  if(stopBtn) stopBtn.disabled = true;
  highlightActiveMenuItem(null);
  renderTerminalView(null);
}

function copyTerminalLogs(){
  const procId = window.TERMINAL_STATE.activeProcId;
  if(!procId) return;
  const logs = window.TERMINAL_STATE.logs[procId] || [];
  const text = logs.map(l => l.text).join('\n');
  if(!text){
    showNativeNotify('Nothing to copy');
    return;
  }
  navigator.clipboard.writeText(text).then(()=>{
    showNativeNotify('Terminal logs copied to clipboard');
  }).catch(()=>{
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      ta.remove();
      showNativeNotify('Terminal logs copied');
    } catch(e){}
  });
}

function recordTerminalStart(ev){
  const procId = ev.proc_id;
  window.TERMINAL_STATE.processes[procId] = {
    id: procId,
    pid: ev.pid,
    command: ev.command,
    project: ev.project,
    status: 'running',
    start_time: ev.ts || Date.now()
  };
  window.TERMINAL_STATE.logs[procId] = [
    { type: 'prompt', text: '$ ' + ev.command }
  ];
  window.TERMINAL_STATE.activeProcId = procId;

  const ov = document.getElementById('terminalModalOverlay');
  if(ov && ov.classList.contains('open')){
    refreshTerminalProcesses(procId);
  } else {
    activateTerminalDot(true);
  }
}

function recordTerminalOutput(procId, streamType, line, evId){
  if(!procId) return;
  if(!window.TERMINAL_STATE.logs[procId]){
    window.TERMINAL_STATE.logs[procId] = [];
  }
  const logs = window.TERMINAL_STATE.logs[procId];
  if(!logs._seenKeys) logs._seenKeys = new Set();
  const dedupKey = evId || (logs.length + ':' + streamType + ':' + line);
  if(evId && logs._seenKeys.has(dedupKey)){
    return;
  }
  if(evId) logs._seenKeys.add(dedupKey);

  const item = { type: (streamType === 'stderr' ? 'stderr' : 'stdout'), text: line };
  logs.push(item);

  if(window.TERMINAL_STATE.activeProcId === procId){
    const body = document.getElementById('terminalBody');
    const ov = document.getElementById('terminalModalOverlay');
    if(body && ov && ov.classList.contains('open')){
      const cls = (item.type === 'stderr') ? 'stderr' : '';
      const div = document.createElement('div');
      div.className = 'term-line ' + cls;
      div.textContent = item.text;
      const interactiveLine = document.getElementById('termInteractiveLine');
      if(interactiveLine && interactiveLine.parentNode === body){
        body.insertBefore(div, interactiveLine);
      } else {
        body.appendChild(div);
      }
      body.scrollTop = body.scrollHeight;
    }
  }
}

function recordTerminalBackgrounded(procId, message){
  if(!window.TERMINAL_STATE.logs[procId]){
    window.TERMINAL_STATE.logs[procId] = [];
  }
  window.TERMINAL_STATE.logs[procId].push({ type: 'meta', text: '[Background] ' + message });
  if(window.TERMINAL_STATE.processes[procId]){
    window.TERMINAL_STATE.processes[procId].status = 'background_running';
  }
  const ov = document.getElementById('terminalModalOverlay');
  if(ov && ov.classList.contains('open')){
    refreshTerminalProcesses(procId);
  }
}

function recordTerminalEnd(procId, status, exitCode){
  if(!window.TERMINAL_STATE.logs[procId]){
    window.TERMINAL_STATE.logs[procId] = [];
  }
  const ok = (status === 'completed' && exitCode === 0);
  window.TERMINAL_STATE.logs[procId].push({
    type: ok ? 'success' : 'stderr',
    text: '[Process finished with exit code ' + (exitCode !== undefined ? exitCode : (ok ? 0 : 1)) + ']'
  });
  if(window.TERMINAL_STATE.processes[procId]){
    window.TERMINAL_STATE.processes[procId].status = status || (ok ? 'completed' : 'failed');
    window.TERMINAL_STATE.processes[procId].exit_code = exitCode;
  }
  const ov = document.getElementById('terminalModalOverlay');
  if(ov && ov.classList.contains('open')){
    refreshTerminalProcesses(procId);
  }
  checkActiveProcessesAndUpdateDot();
}

async function checkActiveProcessesAndUpdateDot(){
  try {
    const res = await fetch('/api/terminal/processes');
    const data = await res.json();
    const procs = (data && Array.isArray(data.processes)) ? data.processes : (Array.isArray(data) ? data : []);
    const hasActive = procs && procs.some(p => p.status === 'running' || p.status === 'background_running');
    activateTerminalDot(hasActive);
  } catch(e){}
}
function escapeHtml(s){return String(s||'').replace(/[&<>"']/g, c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));}
let _nativeNotifyTimer = null;
let _nativeNotifyRemaining = 4400;
let _nativeNotifyDeadline = 0;
let _nativeNotifyHovering = false;

function scheduleNativeNotifyHide(ms){
  clearTimeout(_nativeNotifyTimer);
  _nativeNotifyRemaining = Math.max(800, ms);
  _nativeNotifyDeadline = Date.now() + _nativeNotifyRemaining;
  if(_nativeNotifyHovering) return;
  _nativeNotifyTimer = setTimeout(()=>{
    const n = document.getElementById('nativeNotify');
    if(n && !_nativeNotifyHovering) n.classList.remove('show');
  }, _nativeNotifyRemaining);
}

function showNativeNotify(msg){
  let n=document.getElementById('nativeNotify');
  if(!n){
    n=document.createElement('div');
    n.id='nativeNotify';
    n.className='notify';
    n.addEventListener('mouseenter', ()=>{
      _nativeNotifyHovering = true;
      if(_nativeNotifyDeadline > Date.now()){
        _nativeNotifyRemaining = Math.max(800, _nativeNotifyDeadline - Date.now());
      }
      clearTimeout(_nativeNotifyTimer);
    });
    n.addEventListener('mouseleave', ()=>{
      _nativeNotifyHovering = false;
      if(n.classList.contains('show')){
        scheduleNativeNotifyHide(_nativeNotifyRemaining);
      }
    });
    document.body.appendChild(n);
  }
  n.textContent=msg;
  n.classList.add('show');
  scheduleNativeNotifyHide(4400);
}

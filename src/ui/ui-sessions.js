/* ========================================================
   ui-sessions.js — Projects, sessions list/rendering, export, rename/fork/archive, chat scroll
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ===== Projects: Project management for sessions ===== */
let PROJ_STATE = { projects: ['global project'], current: 'global project', projectsDir: '', meta: {} };

function syncComposeProjBarVisibility() {
  const bar = document.getElementById('composeProjBar');
  if (bar) {
    bar.style.display = SESS.id ? 'none' : 'flex';
  }
}

function fetchProjects() {
  return fetch('/api/projects')
    .then(r => r.ok ? r.json() : null)
    .then(d => {
      if (!d) return;
      if (Array.isArray(d.projects) && d.projects.length) {
        PROJ_STATE.projects = d.projects;
      }
      if (d.projects_dir) {
        PROJ_STATE.projectsDir = d.projects_dir;
      }
      PROJ_STATE.meta = (d.project_meta && typeof d.project_meta === 'object') ? d.project_meta : {};
      renderProjectList();
      const psOv = document.getElementById('projSelectModalOverlay');
      if (psOv && psOv.classList.contains('open')) {
        renderProjSelectModalList();
      }
    })
    .catch(() => {});
}

function renderProjectListInto(listId, labelId) {
  const listEl = document.getElementById(listId);
  if (listEl) {
    listEl.innerHTML = '';
    PROJ_STATE.projects.forEach(p => {
      const m = (PROJ_STATE.meta && PROJ_STATE.meta[p]) ? PROJ_STATE.meta[p] : {};
      const item = document.createElement('button');
      item.type = 'button';
      item.className = 'proj-item' + (p === PROJ_STATE.current ? ' selected' : '');
      let badges = '';
      if (m.external || m.force_semantic) {
        badges += '<span class="proj-item-badges">';
        if (m.external) {
          badges += '<span class="proj-ext-tag">' + escapeHtml(tUi('External')) + '</span>';
        }
        if (m.force_semantic) {
          const semTitle = escapeHtml(tUi('Force Semantic Search is enabled for this project'));
          badges += '<span class="proj-sem-badge" title="' + semTitle + '"><svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.1"><path d="M12 2L2 7l10 5 10-5-10-5z"/><path d="M2 17l10 5 10-5"/><path d="M2 12l10 5 10-5"/></svg></span>';
        }
        badges += '</span>';
      }
      item.innerHTML = '<span class="proj-check"><svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg></span><span class="proj-item-name">' + escapeHtml(p) + '</span>' + badges;
      item.onclick = (e) => {
        e.stopPropagation();
        selectProject(p);
      };
      listEl.appendChild(item);
    });
  }
  const labelEl = document.getElementById(labelId);
  if (labelEl) labelEl.textContent = PROJ_STATE.current;
}

function renderProjectList() {
  renderProjectListInto('projList', 'projBtnLabel');
  renderProjectListInto('mindProjList', 'mindProjBtnLabel');
}

function setProjectUI(name) {
  PROJ_STATE.current = name || 'global project';
  if (!PROJ_STATE.projects.includes(PROJ_STATE.current)) {
    PROJ_STATE.projects.push(PROJ_STATE.current);
  }
  renderProjectList();
  syncComposeProjBarVisibility();
  if (typeof syncEmptyProjPickerLabel === 'function') syncEmptyProjPickerLabel();
  if (typeof updateGitStatusBadge === 'function') {
    setTimeout(updateGitStatusBadge, 50);
  }
  if (typeof refreshProjectMindState === 'function') {
    refreshProjectMindState();
  }
}

async function openCurrentProjectDirInExplorer(e) {
  if (e) e.stopPropagation();
  if (!PROJ_STATE.projectsDir) {
    await fetchProjects();
  }
  const cur = PROJ_STATE.current || 'global project';
  const customPath = PROJ_STATE.meta && PROJ_STATE.meta[cur] && PROJ_STATE.meta[cur].path;
  if (customPath) {
    revealPathInExplorer(customPath);
    return;
  }
  const base = PROJ_STATE.projectsDir || '';
  if (base) {
    const sep = base.includes('\\') ? '\\' : '/';
    const target = base.replace(/[\\/]+$/, '') + sep + cur;
    revealPathInExplorer(target);
  } else {
    openProjectsDirClick();
  }
}

function projIdsForScope(scope) {
  if (scope === 'mind') {
    return {
      popId: 'mindProjPop',
      btnId: 'mindProjBtn',
      boxId: 'mindProjInputBox',
      addId: 'mindProjAddToggleBtn',
      inputId: 'mindNewProjNameInput'
    };
  }
  return {
    popId: 'projPop',
    btnId: 'projBtn',
    boxId: 'projInputBox',
    addId: 'projAddToggleBtn',
    inputId: 'newProjNameInput'
  };
}

function toggleProjMenu(e, scope) {
  if (e) e.stopPropagation();
  const ids = projIdsForScope(scope);
  const pop = document.getElementById(ids.popId);
  const btn = document.getElementById(ids.btnId);
  if (!pop) return;
  const isOpen = pop.classList.contains('open');
  if (isOpen) {
    pop.classList.remove('open');
    if (btn) btn.classList.remove('open');
    cancelNewProject(scope);
  } else {
    fetchProjects().then(() => {
      pop.style.left = '';
      pop.style.right = '';
      pop.classList.add('open');
      if (btn) btn.classList.add('open');
      if (scope !== 'mind') {
        const rect = pop.getBoundingClientRect();
        if (rect.right > window.innerWidth - 10) {
          pop.style.left = 'auto';
          pop.style.right = '0';
          const r2 = pop.getBoundingClientRect();
          if (r2.left < 10) {
            pop.style.right = (r2.left - 10) + 'px';
          }
        } else if (rect.left < 10) {
          pop.style.right = 'auto';
          pop.style.left = '0';
        }
      }
    });
  }
}

function selectProject(name) {
  setProjectUI(name);
  if (SESS.id) {
    fetch('/api/sessions/update', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: SESS.id, project: name })
    }).catch(() => {});
  }
  ['compose', 'mind'].forEach(sc => {
    const ids = projIdsForScope(sc);
    const pop = document.getElementById(ids.popId);
    const btn = document.getElementById(ids.btnId);
    if (pop) pop.classList.remove('open');
    if (btn) btn.classList.remove('open');
    cancelNewProject(sc);
  });
  if (typeof closeProjSelectModal === 'function') closeProjSelectModal();
}

const PROJ_SELECT_STATE = { sortKey: null, filter: '' };

function syncEmptyProjPickerLabel() {
  const lbl = document.getElementById('emptyProjPickerLabel');
  const btn = document.getElementById('emptyProjPickerBtn');
  if (!lbl) return;
  const cur = PROJ_STATE.current || 'global project';
  if (cur && cur !== 'global project') {
    lbl.textContent = cur;
    if (btn) btn.classList.add('has-custom-proj');
  } else {
    lbl.innerHTML = '<span lang-en>Select your project folder</span><span lang-fa>پوشه پروژه خود را انتخاب کنید</span>';
    if (btn) btn.classList.remove('has-custom-proj');
  }
}

function openProjSelectModal() {
  const ov = document.getElementById('projSelectModalOverlay');
  if (!ov) return;
  PROJ_SELECT_STATE.filter = '';
  const inp = document.getElementById('projSelectFilterInput');
  if (inp) {
    inp.value = '';
    inp.placeholder = tUi(inp.dataset.phEn || 'Search projects...');
  }
  renderProjSelectModalList();
  ov.classList.add('open');
  fetchProjects();
}

function closeProjSelectModal() {
  const ov = document.getElementById('projSelectModalOverlay');
  if (ov) ov.classList.remove('open');
}

function onProjSelectFilterInput(val) {
  PROJ_SELECT_STATE.filter = String(val || '').trim().toLowerCase();
  renderProjSelectModalList();
}

function toggleProjSelectSort(key) {
  if (PROJ_SELECT_STATE.sortKey === key) {
    PROJ_SELECT_STATE.sortKey = null;
  } else {
    PROJ_SELECT_STATE.sortKey = key;
  }
  renderProjSelectModalList();
}

function formatProjCreatedDate(ts) {
  const n = Number(ts || 0);
  if (!n || isNaN(n)) return '—';
  try {
    const d = new Date(n);
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    return d.toLocaleDateString(isFa ? 'fa-IR' : 'en-US', {
      year: 'numeric',
      month: 'short',
      day: 'numeric'
    });
  } catch (e) {
    return '—';
  }
}

function formatProjCreatedTooltip(ts) {
  const n = Number(ts || 0);
  if (!n || isNaN(n)) return '';
  try {
    const d = new Date(n);
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    return d.toLocaleString(isFa ? 'fa-IR' : 'en-US');
  } catch (e) {
    return '';
  }
}

function renderProjSelectModalList() {
  const listEl = document.getElementById('projSelectModalList');
  if (!listEl) return;

  const nameBtn = document.getElementById('projSortNameBtn');
  const dateBtn = document.getElementById('projSortDateBtn');
  const nameInd = document.getElementById('projSortNameInd');
  const dateInd = document.getElementById('projSortDateInd');
  if (nameBtn) nameBtn.classList.toggle('active', PROJ_SELECT_STATE.sortKey === 'name');
  if (dateBtn) dateBtn.classList.toggle('active', PROJ_SELECT_STATE.sortKey === 'created');
  if (nameInd) nameInd.textContent = PROJ_SELECT_STATE.sortKey === 'name' ? '↑' : '';
  if (dateInd) dateInd.textContent = PROJ_SELECT_STATE.sortKey === 'created' ? '↓' : '';

  let items = PROJ_STATE.projects.slice();
  if (PROJ_SELECT_STATE.filter) {
    const q = PROJ_SELECT_STATE.filter;
    items = items.filter(p => p.toLowerCase().includes(q));
  }
  if (PROJ_SELECT_STATE.sortKey === 'name') {
    items.sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base' }));
  } else if (PROJ_SELECT_STATE.sortKey === 'created') {
    items.sort((a, b) => {
      const ta = (PROJ_STATE.meta && PROJ_STATE.meta[a] && PROJ_STATE.meta[a].created_at) ? Number(PROJ_STATE.meta[a].created_at) : 0;
      const tb = (PROJ_STATE.meta && PROJ_STATE.meta[b] && PROJ_STATE.meta[b].created_at) ? Number(PROJ_STATE.meta[b].created_at) : 0;
      return tb - ta;
    });
  }

  listEl.innerHTML = '';
  if (!items.length) {
    listEl.innerHTML = '<div class="proj-select-empty">' + escapeHtml(tUi('No matching projects found.')) + '</div>';
    return;
  }

  items.forEach(p => {
    const m = (PROJ_STATE.meta && PROJ_STATE.meta[p]) ? PROJ_STATE.meta[p] : {};
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'proj-select-row' + (p === PROJ_STATE.current ? ' selected' : '');

    let badges = '';
    if (m.external || m.force_semantic) {
      if (m.external) {
        badges += '<span class="proj-ext-tag">' + escapeHtml(tUi('External')) + '</span>';
      }
      if (m.force_semantic) {
        const semTitle = escapeHtml(tUi('Force Semantic Search is enabled for this project'));
        badges += '<span class="proj-sem-badge" title="' + semTitle + '"><svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.1"><path d="M12 2L2 7l10 5 10-5-10-5z"/><path d="M2 17l10 5 10-5"/><path d="M2 12l10 5 10-5"/></svg></span>';
      }
    }

    const folderIcon = p === 'global project'
      ? '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>'
      : '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>';

    const dateStr = formatProjCreatedDate(m.created_at);
    const dateTip = escapeHtml(formatProjCreatedTooltip(m.created_at));
    const openDirTip = escapeHtml(tUi('Open project folder in Explorer'));

    row.innerHTML =
      '<span class="proj-select-row-main">' +
        '<span class="proj-check"><svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg></span>' +
        '<span class="proj-select-row-icon" role="button" tabindex="0" title="' + openDirTip + '">' + folderIcon + '</span>' +
        '<span class="proj-select-row-name">' + escapeHtml(p) + '</span>' +
      '</span>' +
      '<span class="proj-select-row-badges">' + badges + '</span>' +
      '<span class="proj-select-row-date" title="' + dateTip + '">' + escapeHtml(dateStr) + '</span>';

    const iconEl = row.querySelector('.proj-select-row-icon');
    if (iconEl) {
      iconEl.onclick = (e) => {
        e.stopPropagation();
        openProjectDirInExplorer(p, e);
      };
    }
    row.onclick = () => selectProject(p);
    row.oncontextmenu = (e) => {
      e.preventDefault();
      e.stopPropagation();
      showProjSelectRowContextMenu(p, e.clientX, e.clientY, row);
    };
    listEl.appendChild(row);
  });
}

function getProjectFullPath(name) {
  const cur = name || 'global project';
  const customPath = PROJ_STATE.meta && PROJ_STATE.meta[cur] && PROJ_STATE.meta[cur].path;
  if (customPath) return customPath;
  const base = PROJ_STATE.projectsDir || '';
  if (!base) return '';
  const sep = base.includes('\\') ? '\\' : '/';
  return base.replace(/[\\/]+$/, '') + sep + cur;
}

async function openProjectDirInExplorer(name, e) {
  if (e) e.stopPropagation();
  if (!PROJ_STATE.projectsDir) {
    await fetchProjects();
  }
  const target = getProjectFullPath(name);
  if (target) {
    revealPathInExplorer(target);
  } else {
    openProjectsDirClick();
  }
}

function copyProjTextWithToast(text, msgEn) {
  if (!text) return;
  const done = () => {
    if (typeof showNativeNotify === 'function') showNativeNotify(tUi(msgEn));
  };
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(text).then(done).catch(() => {});
  } else {
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      document.execCommand('copy');
      document.body.removeChild(ta);
      done();
    } catch (_) {}
  }
}

function startInlineRenameProject(oldName, rowEl) {
  if (!oldName || oldName === 'global project' || !rowEl) return;
  const nameEl = rowEl.querySelector('.proj-select-row-name');
  if (!nameEl) return;
  const inp = document.createElement('input');
  inp.type = 'text';
  inp.className = 'proj-rename-inline-input';
  inp.value = oldName;
  inp.maxLength = 32;
  inp.style.cssText = 'flex:1;min-width:0;padding:2px 6px;border-radius:6px;border:1px solid var(--accent);background:var(--bg, rgba(0,0,0,0.25));color:var(--text);font-size:0.8rem;outline:none;';
  nameEl.replaceWith(inp);
  inp.focus();
  inp.select();

  let committed = false;
  const finish = async (save) => {
    if (committed) return;
    committed = true;
    const next = inp.value.trim();
    if (!save || !next || next === oldName) {
      renderProjSelectModalList();
      return;
    }
    try {
      const res = await fetch('/api/projects/rename', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ old_name: oldName, new_name: next })
      });
      const d = await res.json();
      if (d && d.ok && d.project) {
        if (PROJ_STATE.current === oldName) {
          PROJ_STATE.current = d.project;
        }
        await fetchProjects();
        setProjectUI(PROJ_STATE.current);
        renderProjSelectModalList();
      } else {
        if (typeof showNativeNotify === 'function') {
          showNativeNotify(tUi((d && d.error) || 'Failed to rename project'));
        }
        renderProjSelectModalList();
      }
    } catch (err) {
      renderProjSelectModalList();
    }
  };
  inp.onclick = (e) => e.stopPropagation();
  inp.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key === 'Enter') { e.preventDefault(); finish(true); }
    else if (e.key === 'Escape') { e.preventDefault(); finish(false); }
  };
  inp.onblur = () => finish(true);
}

function showProjSelectRowContextMenu(projName, x, y, rowEl) {
  if (typeof showDeciaContextMenu !== 'function') return;
  const items = [
    {
      label: tUi('Open in Explorer'),
      icon: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>',
      action: () => openProjectDirInExplorer(projName)
    },
    {
      label: tUi('Copy Path'),
      icon: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
      action: async () => {
        if (!PROJ_STATE.projectsDir) await fetchProjects();
        copyProjTextWithToast(getProjectFullPath(projName), 'Path copied');
      }
    },
    {
      label: tUi('Copy Project Name'),
      icon: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/></svg>',
      action: () => copyProjTextWithToast(projName, 'Project name copied')
    }
  ];
  if (projName !== 'global project') {
    items.push({ divider: true });
    items.push({
      label: tUi('Rename Project'),
      icon: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>',
      action: () => startInlineRenameProject(projName, rowEl)
    });
  }
  showDeciaContextMenu(items, x, y);
}

let CREATE_PROJ_CUSTOM_PATH = '';

function toggleNewProjInput(e, scope) {
  if (e) e.stopPropagation();
  ['compose', 'mind'].forEach(sc => {
    const ids = projIdsForScope(sc);
    const pop = document.getElementById(ids.popId);
    const btn = document.getElementById(ids.btnId);
    if (pop) pop.classList.remove('open');
    if (btn) btn.classList.remove('open');
  });
  openCreateProjModal();
}

function openCreateProjModal() {
  const ov = document.getElementById('createProjModalOverlay');
  if (!ov) return;
  CREATE_PROJ_CUSTOM_PATH = '';
  const inp = document.getElementById('createProjNameInput');
  const err = document.getElementById('createProjModalErr');
  if (inp) {
    inp.value = '';
    inp.placeholder = tUi(inp.dataset.phEn || 'Project name (max 32 chars)');
  }
  if (err) { err.style.display = 'none'; err.textContent = ''; }
  ov.classList.add('open');
  if (inp) setTimeout(() => inp.focus(), 60);
}

function closeCreateProjModal() {
  const ov = document.getElementById('createProjModalOverlay');
  if (ov) ov.classList.remove('open');
}

async function browseCreateProjFolder() {
  const btn = document.getElementById('createProjBrowseBtn');
  const err = document.getElementById('createProjModalErr');
  if (err) { err.style.display = 'none'; err.textContent = ''; }
  if (btn) btn.disabled = true;
  try {
    const res = await fetch('/api/browse_projects_dir', { method: 'POST' });
    const d = await res.json();
    if (d && d.ok && d.path) {
      const baseName = d.path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || '';
      const safe = baseName.replace(/[/\\:*?"<>|]/g, '').trim().slice(0, 32) || 'external-project';
      const createRes = await fetch('/api/projects', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: safe, custom_path: d.path })
      });
      const cd = await createRes.json();
      if (cd && cd.ok === false) {
        if (err) {
          err.textContent = tUi(cd.error || 'Selected folder does not exist or is not a directory');
          err.style.display = 'block';
        }
        return;
      }
      const pName = (cd && cd.project) ? cd.project : safe;
      closeCreateProjModal();
      await fetchProjects();
      selectProject(pName);
    }
  } catch (e) {} finally {
    if (btn) btn.disabled = false;
  }
}

function submitCreateProjModal() {
  const inp = document.getElementById('createProjNameInput');
  const err = document.getElementById('createProjModalErr');
  const submitBtn = document.getElementById('createProjSubmitBtn');
  const raw = inp ? inp.value.trim() : '';
  const safe = raw.replace(/[/\\:*?"<>|]/g, '').trim().slice(0, 32);
  if (!safe) {
    if (err) {
      err.textContent = tUi('Please enter a project name');
      err.style.display = 'block';
    }
    if (inp) inp.focus();
    return;
  }
  if (submitBtn) submitBtn.disabled = true;
  fetch('/api/projects', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name: safe })
  })
    .then(r => r.json())
    .then(d => {
      if (submitBtn) submitBtn.disabled = false;
      if (d && d.ok === false) {
        if (err) {
          err.textContent = tUi(d.error || 'Selected folder does not exist or is not a directory');
          err.style.display = 'block';
        }
        return;
      }
      const pName = (d && d.project) ? d.project : safe;
      closeCreateProjModal();
      fetchProjects().then(() => selectProject(pName));
    })
    .catch(() => {
      if (submitBtn) submitBtn.disabled = false;
      closeCreateProjModal();
      selectProject(safe);
    });
}

function cancelNewProject(scope) {
  const ids = projIdsForScope(scope);
  const box = document.getElementById(ids.boxId);
  const addBtn = document.getElementById(ids.addId);
  const input = document.getElementById(ids.inputId);
  if (box) box.style.display = 'none';
  if (addBtn) addBtn.style.display = 'flex';
  if (input) input.value = '';
}

function createNewProject(scope) {
  const ids = projIdsForScope(scope);
  const input = document.getElementById(ids.inputId);
  if (!input) return;
  const raw = input.value.trim();
  if (!raw) {
    cancelNewProject(scope);
    return;
  }
  const safe = raw.replace(/[/\\:*?"<>|]/g, '').trim().slice(0, 32);
  if (!safe) {
    cancelNewProject(scope);
    return;
  }
  fetch('/api/projects', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name: safe })
  })
    .then(r => r.json())
    .then(d => {
      const pName = (d && d.project) ? d.project : safe;
      if (!PROJ_STATE.projects.includes(pName)) {
        PROJ_STATE.projects.push(pName);
      }
      selectProject(pName);
    })
    .catch(() => {
      selectProject(safe);
    });
}

document.addEventListener('click', e => {
  [['projMenuWrap', 'compose'], ['mindProjMenuWrap', 'mind']].forEach(([wrapId, sc]) => {
    const wrap = document.getElementById(wrapId);
    const ids = projIdsForScope(sc);
    const pop = document.getElementById(ids.popId);
    const btn = document.getElementById(ids.btnId);
    if (pop && pop.classList.contains('open') && wrap && !wrap.contains(e.target)) {
      pop.classList.remove('open');
      if (btn) btn.classList.remove('open');
      cancelNewProject(sc);
    }
  });
  if (!e.target.closest('.mcp-trans-wrap')) {
    document.querySelectorAll('.mcp-trans-pop.open').forEach(p => p.classList.remove('open'));
    document.querySelectorAll('.mcp-trans-btn.open').forEach(b => b.classList.remove('open'));
  }
});
fetchProjects();
syncComposeProjBarVisibility();

/* returns the active session id, creating one ONLY when a message exists */
function activeSession(){
  if(SESS.id)return Promise.resolve(SESS.id);
  const proj = PROJ_STATE.current || 'global project';
  const initLlmModel = (typeof SESS !== 'undefined' && SESS && SESS.llm_model) ? SESS.llm_model : 'primary';
  return fetch('/api/sessions',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({project:proj,llm_model:initLlmModel})})
    .then(r=>r.json()).then(d=>{
      SESS.id=d.session.id;
      sessSave();
      syncComposeProjBarVisibility();
      if(SESSION_QUEUES['__draft__']){
        SESSION_QUEUES[SESS.id] = (SESSION_QUEUES[SESS.id] || []).concat(SESSION_QUEUES['__draft__']);
        delete SESSION_QUEUES['__draft__'];
        renderQueuedTray();
      }
      return SESS.id;
    });
}
function sessAppend(ev){
  if(!SESS.id)return Promise.resolve(null);
  return fetch('/api/sessions/append',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:SESS.id,ev:ev})})
    .then(r=>r.json()).catch(()=>null);
}
function sessTime(ms){
  if(!ms)return '';
  const d=new Date(Number(ms));
  const today=new Date();today.setHours(0,0,0,0);
  if(Number(ms)>=today.getTime()){const two=n=>String(n).padStart(2,'0');return two(d.getHours())+':'+two(d.getMinutes());}
  return d.toLocaleDateString(undefined,{month:'short',day:'numeric'});
}
function renderUserBubble(text,ts,isAuto,autoName,attachments,folders,isWorking,isEdited){
  const c=document.getElementById('messages');
  const b=document.createElement('div');b.className='bubble';
  const now=ts?new Date(Number(ts)):new Date();
  const two=n=>String(n).padStart(2,'0');
  const dateStr=now.toLocaleDateString(undefined,{month:'short',day:'numeric'}).replace(/[\u200e]/g,'');
  const autoTag=isAuto
    ? `<span class="auto-msg-pill" style="display:inline-flex;align-items:center;gap:4px;padding:1px 6px;border-radius:4px;background:rgba(88,166,255,0.18);color:#58a6ff;font-size:0.68rem;font-weight:700;margin-left:6px;"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 6 12 12 16 14"/></svg><span>${escapeHtml(autoName||'Automation')}</span></span>`
    : '';
  const editBtn = isWorking ? EDIT_WORKING_BTN_HTML : '';
  const editedTag = isEdited ? '<span class="edited-tag">(edited)</span>' : '';
  b.innerHTML='<div class="bhead">'+editBtn+'<span class="label">YOU'+autoTag+'</span>'+editedTag+'<span class="msg-time">'+two(now.getHours())+':'+two(now.getMinutes())+' · '+dateStr+'</span><div class="msg-actions"><button type="button" class="jump-msg-btn" data-tip-en="Jump to message" data-tip-fa="پرش به پیام" aria-label="Jump to message"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5"/><path d="m5 12 7-7 7 7"/></svg></button><button type="button" class="back-msg-btn" data-tip-en="Back to here" data-tip-fa="بازگشت به اینجا" aria-label="back to here"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5v0a5.5 5.5 0 0 1-5.5 5.5H11"/></svg></button><button type="button" class="copy-msg-btn" data-tip-en="Copy" data-tip-fa="کپی" aria-label="copy message"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg></button></div></div><div class="user-msg-body"></div>';
  if(text){
    b.querySelectorAll('.user-msg-body,span[lang-en],span[lang-fa]').forEach(s=>fillBidi(s,text,folders));
  }
  if(attachments && attachments.length > 0){
    const attWrap=document.createElement('div');
    attWrap.className='msg-attachments';
    attWrap.innerHTML=attachments.map(att => {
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
  const row=document.createElement('div');row.className=isWorking ? 'msg-row user working' : 'msg-row user';
  row.dataset.ts=String(ts||now.getTime());
  row.dataset.msg=text;
  row.appendChild(b);
  let railText=text;
  if(folders && folders.length > 0){
    const sorted=[...folders].filter(f=>f&&f.path).sort((a,b)=>b.path.length-a.path.length);
    for(const f of sorted){
      railText=railText.split(f.path).join(f.name);
    }
  }
  c.appendChild(row);if(railText || (attachments && attachments.length > 0)) railAdd(b, railText || '[Attachment]', ts||now.getTime());scrollChat();
  return { row, bubble: b };
}
let SESS_IS_ARCHIVED=false;
function setArchivedUI(isArchived){
  const wasArchived=SESS_IS_ARCHIVED;
  SESS_IS_ARCHIVED=Boolean(isArchived);
  document.body.classList.toggle('is-archived',SESS_IS_ARCHIVED);
  if(SESS_IS_ARCHIVED){
    document.body.setAttribute('data-archived','1');
  }else{
    document.body.removeAttribute('data-archived');
  }
  const bar=document.getElementById('chatUnarchiveBar');
  if(bar){
    bar.classList.toggle('show',SESS_IS_ARCHIVED);
  }
  const pill=document.getElementById('showChatPill');
  if(pill){
    if(SESS_IS_ARCHIVED){
      pill.classList.remove('active');
      pill.style.display='none';
    }else{
      pill.style.display='';
      const col=document.getElementById('composeCol');
      if(col && col.classList.contains('collapsed')){
        pill.classList.add('active');
      }else{
        pill.classList.remove('active');
      }
    }
  }
  const area=document.querySelector('.compose-area');
  if(area){
    area.classList.toggle('is-archived',SESS_IS_ARCHIVED);
  }
  const mindBtn=document.getElementById('mindBtnFixed');
  if(mindBtn){
    mindBtn.style.display=SESS_IS_ARCHIVED?'none':'';
  }
  if(SESS_IS_ARCHIVED){
    if(typeof closeMindDrawer==='function') closeMindDrawer();
    toggleComposeCollapse(true);
  }else if(wasArchived){
    toggleComposeCollapse(false);
  }
}
function unarchiveCurrentSession(){
  if(!SESS.id)return;
  sessArchive(SESS.id,false);
  setArchivedUI(false);
  toggleComposeCollapse(false);
}

const EMPTY_SESSION_NOTICE_HTML=`<div class="bubble system empty-notice">${CLASSIC_EMPTY_NOTICE_HTML}${GLASS_EMPTY_NOTICE_HTML}${typeof LIQUID_EMPTY_NOTICE_HTML!=='undefined'?LIQUID_EMPTY_NOTICE_HTML:''}<div class="empty-proj-picker-wrap"><button type="button" class="empty-proj-picker-btn" id="emptyProjPickerBtn" onclick="openProjSelectModal()"><svg class="empty-proj-picker-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg><span class="empty-proj-picker-label" id="emptyProjPickerLabel"><span lang-en>Select your project folder</span><span lang-fa>پوشه پروژه خود را انتخاب کنید</span></span></button></div></div>`;
function showEmptySessionNotice(){
  const m=document.getElementById('messages');
  if(m)m.innerHTML=EMPTY_SESSION_NOTICE_HTML;
  if(typeof syncEmptyProjPickerLabel==='function') syncEmptyProjPickerLabel();
}
function showNoMessagesNotice(){
  const m=document.getElementById('messages');
  if(!m)return;
  m.innerHTML='';
  const n=document.createElement('div');
  n.className='bubble system reverted-notice';
  n.innerHTML='<div class="label">System</div><span lang-en>No messages in this session yet.</span><span lang-fa>هنوز پیامی در این سشن وجود ندارد.</span>';
  m.appendChild(n);
}

/* Per-session independent compose text drafts (browser state remains shared).
   Uncreated/unsaved sessions (no SESS.id) are intentionally excluded. */
const SESS_DRAFTS_KEY = 'decia_compose_drafts_v1';
let SESS_COMPOSE_DRAFTS = {};
try { SESS_COMPOSE_DRAFTS = JSON.parse(localStorage.getItem(SESS_DRAFTS_KEY) || '{}') || {}; } catch(e) { SESS_COMPOSE_DRAFTS = {}; }
function persistComposeDrafts(){
  try { localStorage.setItem(SESS_DRAFTS_KEY, JSON.stringify(SESS_COMPOSE_DRAFTS)); } catch(e){}
}
function hasComposeDraft(sid){
  if(!sid) return false;
  if(typeof SESS !== 'undefined' && SESS && SESS.id === sid){
    return typeof composeValue === 'function' && composeValue().trim().length > 0;
  }
  return Boolean((SESS_COMPOSE_DRAFTS[sid] || '').trim());
}
function saveCurrentComposeDraft(){
  const curSid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
  if(!curSid || typeof composeValue !== 'function') return;
  const txt = composeValue();
  if(txt.trim()){
    SESS_COMPOSE_DRAFTS[curSid] = txt;
  } else {
    delete SESS_COMPOSE_DRAFTS[curSid];
  }
  persistComposeDrafts();
}
function loadComposeDraftForSession(sid){
  if(typeof setComposeTextSilent === 'function'){
    setComposeTextSilent(sid ? (SESS_COMPOSE_DRAFTS[sid] || '') : '');
  }
}
function clearComposeDraft(sid){
  if(!sid) return;
  if(SESS_COMPOSE_DRAFTS[sid] !== undefined){
    delete SESS_COMPOSE_DRAFTS[sid];
    persistComposeDrafts();
  }
}
const SESS_WORK_SVG = '<svg class="sess-ico-work" viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="8" cy="8" r="5.5" opacity="0.22"/><path d="M8 2.5a5.5 5.5 0 0 1 5.5 5.5"/></svg>';
const SESS_DRAFT_SVG = '<svg class="sess-ico-draft" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>';
function refreshSessRowIndicators(){
  document.querySelectorAll('#sessList .sess-row').forEach(r=>{
    const sid = r.dataset && r.dataset.sessId;
    if(!sid) return;
    const isWorking = Boolean(typeof SESS_RUNS !== 'undefined' && SESS_RUNS[sid]);
    const isDraft = hasComposeDraft(sid);
    const wSlot = r.querySelector('.sess-slot-work');
    const dSlot = r.querySelector('.sess-slot-draft');
    if(wSlot) wSlot.classList.toggle('visible', isWorking);
    if(dSlot) dSlot.classList.toggle('visible', isDraft);
  });
}

/* open a stored session: fresh page (messages + rail reset), then replay */
function openSession(id){
  if(typeof stopActiveSessionSync === 'function') stopActiveSessionSync();
  if(typeof switchRightTab === 'function') switchRightTab('compose');
  saveCurrentComposeDraft();
  if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.sid !== id){
    cancelEditingQueuedMsg();
  }
  const prevWasArchived = Boolean(SESS_IS_ARCHIVED);
  window._sessLazyState = null;
  if(typeof CCTX_SEQ !== 'undefined') CCTX_SEQ++;
  SESS.id=id; SESS.userRenamed=false; SESS.llm_model=null; sessSave();
  loadComposeDraftForSession(id);
  if (typeof loadSessionBookmarks === 'function') loadSessionBookmarks(id);
  window._openSessionSeq = (window._openSessionSeq || 0) + 1;
  const myOpenSeq = window._openSessionSeq;
  document.querySelectorAll('.sess-row').forEach(r => {
    const isCur = r.dataset && r.dataset.sessId === id;
    r.classList.toggle('current', isCur);
    r.style.cursor = isCur ? 'default' : 'pointer';
  });
  syncComposeProjBarVisibility();
  USER_CHAT_SCROLLED_UP = false;
  if(typeof stopJumpAnimation === 'function') stopJumpAnimation();
  const downBtn = document.getElementById('chatDownBtn');
  if(downBtn) downBtn.classList.remove('show');
  updateSendWorkingUI();
  if(typeof syncAccessBannerForCurrentSession==='function'){
    syncAccessBannerForCurrentSession();
  }else{
    hideAccessBanner();
  }
  syncConnRetryBanner();
  syncRateLimitBanner();
  document.getElementById('messages').innerHTML='';
  railReset();
  if(typeof clearSearchHighlights==='function') clearSearchHighlights();
  fetch('/api/sessions').then(r=>r.json()).then(d=>{
    if (SESS.id !== id) return;
    const s=(d.sessions||[]).find(x=>x.id===id);
    SESS.llm_model = (s && s.llm_model) ? s.llm_model : 'primary';
    if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
    if (typeof refreshCtx === 'function') refreshCtx();
    setProjectUI(s&&s.project?s.project:'global project');
    const isArch=Boolean(s&&s.archived);
    setArchivedUI(isArch);
    if(s && s.name){
      SESS.name = s.name;
      updateLiveSessionName(s.name);
    } else {
      SESS.name = null;
      updateLiveSessionName(null);
    }
    if(prevWasArchived && !isArch){
      toggleComposeCollapse(false);
    }
  }).catch(()=>{});
  try{fetch('/api/sessions/events?id='+encodeURIComponent(id)).then(r=>{
    if(!r.ok) throw new Error('HTTP '+r.status);
    return r.json();
  }).then(d=>{
    if(SESS.id!==id || window._openSessionSeq!==myOpenSeq)return;
    const evs=(d.events||[]).filter(Boolean);
    if(evs.length===0){
      showNoMessagesNotice();
    }else{
      const runningSession=SESS_RUNS[id];
      let lastUserMsgIdx=-1;
      let lastReplyIdx=-1;
      evs.forEach((ev,idx)=>{
        if(ev.ev==='user_msg'){lastUserMsgIdx=idx;}
        else if(!ev.ev&&ev.reply!==undefined){lastReplyIdx=idx;}
      });
      const isLastTurnPending=(lastUserMsgIdx!==-1&&lastReplyIdx<lastUserMsgIdx);
      const chunks = splitSessionEventsIntoChunks(evs);
      const INITIAL_CHUNKS = 4;
      const startChunkIdx = Math.max(0, chunks.length - INITIAL_CHUNKS);
      const tailEvs = chunks.slice(startChunkIdx).flatMap(ch => ch.evs);
      const tailOffset = startChunkIdx < chunks.length ? chunks[startChunkIdx].startIdx : 0;

      if(typeof railSeedFromEvents === 'function') railSeedFromEvents(evs);
      try {
        renderSessionChunkEvents(tailEvs, {
          id,
          evs,
          idxOffset: tailOffset,
          lastUserMsgIdx,
          isLastTurnPending,
          runningSession,
          isWorking: Boolean(d.working),
          isHistorical: false
        });
      } catch (renderErr) {
        console.error('[openSession] renderSessionChunkEvents error for', id, renderErr);
      }
      // Safety net: if events exist but container remained empty, render raw user/reply text
      const msgBoxCheck = document.getElementById('messages');
      if(msgBoxCheck && msgBoxCheck.children.length === 0 && evs.length > 0){
        evs.slice(-20).forEach(ev => {
          try {
            if(ev.ev === 'user_msg') renderUserBubble(ev.text||'', ev.ts, Boolean(ev.automation_id), ev.automation_name, ev.attachments, ev.folders, false, Boolean(ev.edited));
            else if(!ev.ev && ev.reply !== undefined){
              const b = document.createElement('div'); b.className = 'bubble agent';
              b.innerHTML = '<div class="label">Decia</div>';
              agentAppendReply(b, ev.reply || '—', false);
              msgBoxCheck.appendChild(b);
            }
          } catch (_) {}
        });
      }

      window._sessLazyState = {
        id,
        evs,
        chunks,
        startChunkIdx,
        lastUserMsgIdx,
        isLastTurnPending,
        runningSession,
        isWorking: Boolean(d.working),
        loading: false
      };
      bindSessionLazyScroll();

      if(isLastTurnPending){
        const c=document.getElementById('messages');
        const startTs = (lastUserMsgIdx !== -1 && evs[lastUserMsgIdx] && evs[lastUserMsgIdx].ts) ? Number(evs[lastUserMsgIdx].ts) : Date.now();
        if(runningSession&&runningSession.bubble){
          c.appendChild(runningSession.bubble);
          if(!runningSession.bubble.dataset.t0){
            runningSession.bubble.dataset.t0 = String(startTs);
          }
          if(!runningSession.bubble._seenEvents) runningSession.bubble._seenEvents = new Set();
          const interEvents=evs.slice(lastUserMsgIdx+1);
          interEvents.forEach((iev, ievIdx)=>{
            const k = getAgentEventKey(iev, ievIdx);
            if(iev.ev && k && !runningSession.bubble._seenEvents.has(k)){
              const isPromptEv = (iev.ev==='access_ask' || iev.ev==='access_reply' || iev.ev==='access_blocked' || iev.ev==='capability_ask' || iev.ev==='capability_reply');
              try { handleAgentEvent(runningSession.bubble, iev, !isPromptEv); } catch (_) {}
            }
          });
          agentDots(runningSession.bubble, true);
          startDotsTimer();
          startActiveSessionSync(id);
        }else if(d.working){
          const interEvents=evs.slice(lastUserMsgIdx+1);
          const a=document.createElement('div');
          a.className='bubble agent active-automation-run';
          a.id='activeWorkingBubble';
          a.dataset.sessionId=id;
          a.dataset.t0 = String(startTs);
          a.innerHTML='<div class="label">Decia • working...</div><div class="agent-flow"></div>';
          c.appendChild(a);
          if(!a._seenEvents) a._seenEvents = new Set();
          interEvents.forEach((iev, ievIdx)=>{
            const k = getAgentEventKey(iev, ievIdx);
            if(iev.ev && k && !a._seenEvents.has(k)){
              const isPromptEv = (iev.ev==='access_ask' || iev.ev==='access_reply' || iev.ev==='access_blocked' || iev.ev==='capability_ask' || iev.ev==='capability_reply');
              try { handleAgentEvent(a, iev, !isPromptEv); } catch (_) {}
            }
          });
          agentDots(a,true);
          startDotsTimer();
          startActiveSessionSync(id);
        }else{
          const interEvents=evs.slice(lastUserMsgIdx+1);
          const a=document.createElement('div');a.className='bubble agent';
          a.dataset.t0 = String(startTs);
          a.innerHTML='<div class="label">agent • stopped</div><div class="agent-flow"></div>';
          c.appendChild(a);
          interEvents.forEach(iev=>{if(iev.ev)handleAgentEvent(a,iev, false);});
          agentDots(a,false);
          const isFa=document.body.getAttribute('data-lang')==='fa';
          const rText=tUi('Command interrupted by user.');
          let durMs = 0;
          if(interEvents.length > 0){
            const lastEv = interEvents[interEvents.length - 1];
            const endTs = (lastEv && lastEv.ts) ? Number(lastEv.ts) : startTs;
            durMs = Math.max(0, endTs - Number(startTs));
          }
          collapseAgentFlow(a, durMs, rText);
          if(!a.querySelector('.txt')){
            agentAppendReply(a, rText);
          }
        }
      }else if(runningSession&&runningSession.bubble&&!document.getElementById('messages').contains(runningSession.bubble)){
        document.getElementById('messages').appendChild(runningSession.bubble);
        agentDots(runningSession.bubble, true);
        startDotsTimer();
      }
      const isActuallyWorking = Boolean((runningSession && runningSession.bubble) || d.working || (WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === id));
      setSendWorking(isActuallyWorking);
      if(typeof renderQueuedTray === 'function') renderQueuedTray();
      scrollChat(true);
      requestAnimationFrame(() => { maybeLoadOlderSessionChunks(); });
    }
  }).catch(err=>{
    if(SESS.id!==id || window._openSessionSeq!==myOpenSeq) return;
    console.error('[openSession] failed to load events for', id, err);
    const msgEl = document.getElementById('messages');
    if(msgEl && msgEl.children.length === 0){
      const n = document.createElement('div');
      n.className = 'bubble system';
      n.innerHTML = '<div class="label">System</div>' + escapeHtml(tUi('Failed to load session messages. Click the session again to retry.'));
      msgEl.appendChild(n);
    }
  });}catch(e){ console.error('[openSession] error', e); }
}

function splitSessionEventsIntoChunks(evs){
  const chunks = [];
  let cur = null;
  for(let i = 0; i < evs.length; i++){
    const ev = evs[i];
    if(ev.type === 'compact_divider' || ev.ev === 'compact_divider' || ev.is_compact_summary){
      if(cur){ chunks.push(cur); cur = null; }
      chunks.push({ startIdx: i, evs: [ev] });
    } else if(ev.ev === 'user_msg'){
      if(cur){ chunks.push(cur); }
      cur = { startIdx: i, evs: [ev] };
    } else {
      if(!cur){ cur = { startIdx: i, evs: [] }; }
      cur.evs.push(ev);
    }
  }
  if(cur) chunks.push(cur);
  return chunks;
}

function isShortSessionChunk(chunk){
  if(!chunk || !chunk.evs) return true;
  if(chunk.evs.length > 4) return false;
  let chars = 0;
  for(const ev of chunk.evs){
    if(typeof ev.text === 'string') chars += ev.text.length;
    if(typeof ev.reply === 'string') chars += ev.reply.length;
  }
  return chars < 600;
}

function renderSessionChunkEvents(chunkEvs, opts){
  const { id, evs, idxOffset, lastUserMsgIdx, isLastTurnPending, runningSession, isWorking, isHistorical } = opts;
  let turnDiffs = [];
  let turnIntermediateEvents = [];
  let turnStartTs = 0;

  chunkEvs.forEach((ev, localIdx)=>{
    const idx = idxOffset + localIdx;
    if(ev.type === 'compact_divider' || ev.ev === 'compact_divider'){
      turnIntermediateEvents = [];
      renderCompactDivider(ev.notes, { auto: !!ev.auto });
    }else if(ev.is_compact_summary){
      turnIntermediateEvents = [];
      renderCompactSummaryBubble(ev.reply || '', ev.notes, !!ev.auto);
    }else if(ev.ev==='user_msg'){
      if(turnStartTs !== 0){
        const c=document.getElementById('messages');
        const a=document.createElement('div');a.className='bubble agent';
        a.dataset.t0 = String(turnStartTs);
        a.innerHTML='<div class="label">agent • stopped</div><div class="agent-flow"></div>';
        c.appendChild(a);
        if(turnIntermediateEvents.length > 0){
          turnIntermediateEvents.forEach(iev=>{if(iev.ev)handleAgentEvent(a,iev, false);});
        }
        agentDots(a,false);
        const rText=tUi('Command interrupted by user.');
        let durMs = 0;
        if(turnIntermediateEvents.length > 0){
          const lastEv = turnIntermediateEvents[turnIntermediateEvents.length - 1];
          const endTs = (lastEv && lastEv.ts) ? Number(lastEv.ts) : Number(ev.ts || turnStartTs);
          durMs = Math.max(0, endTs - Number(turnStartTs));
        }
        collapseAgentFlow(a, durMs, rText);
        if(!a.querySelector('.txt')){
          agentAppendReply(a, rText);
        }
      }
      turnDiffs = [];
      turnIntermediateEvents = [];
      turnStartTs = ev.ts || Date.now();
      const isThisTurnWorking = !isHistorical && Boolean(isLastTurnPending && (idx === lastUserMsgIdx) && ((runningSession && runningSession.bubble) || isWorking));
      const userEls = renderUserBubble(ev.text||'',ev.ts,Boolean(ev.automation_id),ev.automation_name,ev.attachments,ev.folders,isThisTurnWorking,Boolean(ev.edited));
      if(isThisTurnWorking && runningSession){
        runningSession.userRow = userEls.row;
        runningSession.userBubble = userEls.bubble;
      }
    }else if(ev.ev==='file_diff' && ev.diff){
      window.DIFF_STORE = window.DIFF_STORE || {};
      window.DIFF_STORE[ev.diff.diff_id] = ev.diff;
      if(!turnDiffs.some(d => d.diff_id === ev.diff.diff_id)){
        turnDiffs.push(ev.diff);
      }
    }else if(ev.ev==='user_msg_edit'){
      const c=document.getElementById('messages');
      const lastUserRow = c ? c.querySelector('.msg-row.user:last-of-type') : null;
      const lastUserBubble = lastUserRow ? lastUserRow.querySelector('.bubble') : null;
      if(lastUserBubble){
        const spans = lastUserBubble.querySelectorAll('.user-msg-body,span[lang-en],span[lang-fa]');
        spans.forEach(s=>fillBidi(s, ev.text || '', ev.folders || []));
        lastUserRow.dataset.msg = ev.text || '';
        const bhead = lastUserBubble.querySelector('.bhead');
        if(bhead && !bhead.querySelector('.edited-tag')){
          const lbl = bhead.querySelector('.label');
          if(lbl){
            lbl.insertAdjacentHTML('afterend', '<span class="edited-tag">(edited)</span>');
          }
        }
      }
    }else if(!ev.ev&&ev.reply!==undefined){
      const isPausedEv = Boolean(ev.paused || ev.action === 'paused');
      if(ev.interrupted || isPausedEv){
        let hasResumedFinal = false;
        for(let m = idx + 1; m < evs.length; m++){
          if(evs[m].ev === 'user_msg') break;
          if(!evs[m].ev && evs[m].reply !== undefined){ hasResumedFinal = true; break; }
        }
        if(hasResumedFinal){
          if(ev.interrupted){
            turnDiffs = [];
            turnIntermediateEvents = [];
            turnStartTs = ev.ts || Date.now();
          }
          return;
        }
      }
      const c=document.getElementById('messages');
      const a=document.createElement('div');a.className='bubble agent';
      if(turnStartTs) a.dataset.t0 = String(turnStartTs);
      const autoTag=ev.automation_id
        ? `<span class="auto-msg-pill" style="display:inline-flex;align-items:center;gap:4px;padding:1px 6px;border-radius:4px;background:rgba(88,166,255,0.18);color:#58a6ff;font-size:0.68rem;font-weight:700;margin-left:6px;"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 6 12 12 16 14"/></svg><span>${escapeHtml(ev.automation_name||'Automation')}</span></span>`
        : '';
      a.innerHTML='<div class="label">'+formatEngineLabel(ev.engine)+' • '+(ev.action||'chat')+autoTag+'</div><div class="agent-flow"></div>';
      c.appendChild(a);

      if(turnIntermediateEvents.length > 0){
        turnIntermediateEvents.forEach(iev=>{
          if(iev.ev) handleAgentEvent(a, iev, false);
        });
        agentDots(a, false);
        let durMs = (ev.duration_ms !== undefined && ev.duration_ms !== null) ? Number(ev.duration_ms) : null;
        if((durMs === null || isNaN(durMs) || durMs <= 0) && turnStartTs && ev.ts){
          durMs = Math.max(0, Number(ev.ts) - Number(turnStartTs));
        }
        const isActLim0 = !isHistorical && Boolean(isPausedEv && SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[id]);
        if(!isActLim0){
          collapseAgentFlow(a, durMs, isPausedEv ? 'Stopped' : ev.reply, isPausedEv ? true : (ev.ok === false || ev.interrupted === true));
        } else {
          agentDots(a, true);
          SESSION_LIMIT_BANNERS[id].bubble = a;
        }
        const lblEl = a.querySelector('.label');
        if(lblEl) lblEl.innerHTML = formatEngineLabel(ev.engine)+' • '+(ev.action||'chat')+autoTag;
      }else if(ev.steps && Array.isArray(ev.steps) && ev.steps.length > 0){
        const flow = a.querySelector('.agent-flow');
        if(flow){
          ev.steps.forEach(st => {
            const action = st.action || 'tool';
            const args = (st.tool && st.tool.args) ? st.tool.args : [st.step || ''];
            const stStatus = st.ok ? 'ok' : 'err';
            flow.insertAdjacentHTML('beforeend', tcallHtml(action, args, stStatus));
            const tc = flow.lastElementChild;
            if(tc){
              tc.classList.add('has-children');
              const dd = tc.querySelector('.tcall-detail');
              if(dd) dd.textContent = 'args:\n' + args.map((x, i) => ('  [' + i + '] ' + x)).join('\n');
              const tr = tc.querySelector('.tcall-trail');
              if(tr && st.tool && st.tool.error){
                tr.insertAdjacentHTML('beforeend', '<div class="tl err">' + escapeHtml(st.tool.error).slice(0, 84) + '</div>');
              }
            }
          });
          let durMs = (ev.duration_ms !== undefined && ev.duration_ms !== null) ? Number(ev.duration_ms) : null;
          if((durMs === null || isNaN(durMs) || durMs <= 0) && turnStartTs && ev.ts){
            durMs = Math.max(0, Number(ev.ts) - Number(turnStartTs));
          }
          const isActLim1 = !isHistorical && Boolean(isPausedEv && SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[id]);
          if(!isActLim1){
            collapseAgentFlow(a, durMs, isPausedEv ? 'Stopped' : ev.reply, isPausedEv ? true : (ev.ok === false || ev.interrupted === true));
          } else {
            agentDots(a, true);
            SESSION_LIMIT_BANNERS[id].bubble = a;
          }
        }
      }else{
        let durMs = (ev.duration_ms !== undefined && ev.duration_ms !== null) ? Number(ev.duration_ms) : null;
        if((durMs === null || isNaN(durMs) || durMs <= 0) && turnStartTs && ev.ts){
          durMs = Math.max(0, Number(ev.ts) - Number(turnStartTs));
        }
        const isActLim2 = !isHistorical && Boolean(isPausedEv && SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[id]);
        if(!isActLim2){
          collapseAgentFlow(a, durMs, isPausedEv ? 'Stopped' : ev.reply, isPausedEv ? true : (ev.ok === false || ev.interrupted === true));
        } else {
          agentDots(a, true);
          SESSION_LIMIT_BANNERS[id].bubble = a;
        }
      }

      if(!isPausedEv){
        agentAppendReply(a,ev.reply||'—');
      }
      const dList = (ev.diffs && ev.diffs.length > 0) ? ev.diffs : (ev.diff ? [ev.diff] : turnDiffs);
      if(dList && dList.length > 0){
        renderDiffsComponent(a, dList);
      }
      if(ev.exported_files && ev.exported_files.length > 0){
        renderExportsComponent(a, ev.exported_files);
      }
      turnStartTs = 0;
      turnIntermediateEvents = [];
      turnDiffs = [];
    }else if(ev.ev){
      turnIntermediateEvents.push(ev);
    }
  });
}

/** Fast single-batch loader for jumping to an older message via Chat Minimap.
 *  Renders all needed chunks once with scrollChat & railRender suppressed so there is zero freeze. */
function loadSessionChunksUntilTs(targetTs){
  const st = window._sessLazyState;
  if(!st || st.startChunkIdx <= 0 || st.id !== SESS.id) return false;
  const c = document.getElementById('messages');
  if(!c) return false;

  let targetChunk = 0;
  if(targetTs && Number(targetTs) > 0){
    const tsNum = Number(targetTs);
    for(let ci = 0; ci < st.startChunkIdx; ci++){
      const ch = st.chunks[ci];
      if(ch && Array.isArray(ch.evs) && ch.evs.some(ev => ev && ev.ev === 'user_msg' && Math.abs(Number(ev.ts || 0) - tsNum) <= 5)){
        targetChunk = ci;
        break;
      }
    }
  }
  const batchChunks = st.chunks.slice(targetChunk, st.startChunkIdx);
  if(batchChunks.length === 0) return false;

  st.loading = true;
  const prevAnchor = c.firstChild;
  const prevTail = c.lastChild;
  const prevBehavior = c.style.scrollBehavior;
  c.style.overflowAnchor = 'none';
  c.style.scrollBehavior = 'auto';

  const prevSuppressScroll = window._suppressScrollChat;
  const prevSuppressRail = (typeof _railBatchSuppress !== 'undefined') ? _railBatchSuppress : false;
  window._suppressScrollChat = true;
  if(typeof _railBatchSuppress !== 'undefined') _railBatchSuppress = true;

  try {
    const batchEvs = batchChunks.flatMap(ch => ch.evs);
    renderSessionChunkEvents(batchEvs, {
      id: st.id,
      evs: st.evs,
      idxOffset: batchChunks[0].startIdx,
      lastUserMsgIdx: st.lastUserMsgIdx,
      isLastTurnPending: st.isLastTurnPending,
      runningSession: st.runningSession,
      isWorking: st.isWorking,
      isHistorical: true
    });
    const frag = document.createDocumentFragment();
    let cur = prevTail ? prevTail.nextSibling : c.firstChild;
    while(cur){
      const next = cur.nextSibling;
      frag.appendChild(cur);
      cur = next;
    }
    c.insertBefore(frag, prevAnchor);
    st.startChunkIdx = targetChunk;
  } finally {
    window._suppressScrollChat = prevSuppressScroll;
    if(typeof _railBatchSuppress !== 'undefined') _railBatchSuppress = prevSuppressRail;
    c.style.scrollBehavior = prevBehavior;
    st.loading = false;
  }
  if(typeof railRender === 'function') railRender();
  if(typeof updateStickyFollower === 'function') requestAnimationFrame(updateStickyFollower);
  return true;
}

function maybeLoadOlderSessionChunks(force){
  const st = window._sessLazyState;
  if(!st || st.loading || st.startChunkIdx <= 0 || st.id !== SESS.id) return;
  const c = document.getElementById('messages');
  if(!c) return;
  const canScroll = c.scrollHeight > c.clientHeight + 8;
  if(!force && canScroll && c.scrollTop > 420) return;

  st.loading = true;
  let take = 2;
  const probeStart = Math.max(0, st.startChunkIdx - 4);
  const probe = st.chunks.slice(probeStart, st.startChunkIdx);
  if(probe.length >= 3 && probe.slice(-3).every(isShortSessionChunk)){
    take = probe.length >= 4 && probe.every(isShortSessionChunk) ? 4 : 3;
  }
  const newStart = Math.max(0, st.startChunkIdx - take);
  const batchChunks = st.chunks.slice(newStart, st.startChunkIdx);
  if(batchChunks.length === 0){
    st.loading = false;
    return;
  }

  const prevAnchor = c.firstChild;
  const prevTail = c.lastChild;
  // Pick a non-sticky anchor element so sticky positioning never skews viewport offset compensation
  let refEl = null;
  for(const el of c.children){
    if(!el.classList.contains('is-sticky-follower') && el.offsetHeight > 0){
      refEl = el;
      break;
    }
  }
  const prevRefTop = refEl ? refEl.getBoundingClientRect().top : null;
  const prevScrollH = c.scrollHeight;
  const prevScrollT = c.scrollTop;
  const prevBehavior = c.style.scrollBehavior;
  c.style.overflowAnchor = 'none';
  c.style.scrollBehavior = 'auto';

  const batchEvs = batchChunks.flatMap(ch => ch.evs);
  renderSessionChunkEvents(batchEvs, {
    id: st.id,
    evs: st.evs,
    idxOffset: batchChunks[0].startIdx,
    lastUserMsgIdx: st.lastUserMsgIdx,
    isLastTurnPending: st.isLastTurnPending,
    runningSession: st.runningSession,
    isWorking: st.isWorking,
    isHistorical: true
  });

  // Move newly appended nodes before the previous first node to preserve chronological order
  const frag = document.createDocumentFragment();
  let cur = prevTail ? prevTail.nextSibling : c.firstChild;
  while(cur){
    const next = cur.nextSibling;
    frag.appendChild(cur);
    cur = next;
  }
  c.insertBefore(frag, prevAnchor);

  if(refEl && prevRefTop !== null){
    const drift = refEl.getBoundingClientRect().top - prevRefTop;
    if(Math.abs(drift) > 0.5){
      c.scrollTop += drift;
    }
  } else {
    const deltaH = c.scrollHeight - prevScrollH;
    if(deltaH > 0){
      c.scrollTop = prevScrollT + deltaH;
    }
  }
  c.style.scrollBehavior = prevBehavior;
  st.startChunkIdx = newStart;
  st.loading = false;
  if(typeof updateStickyFollower === 'function') requestAnimationFrame(updateStickyFollower);
  if(st.startChunkIdx > 0 && c.scrollHeight <= c.clientHeight + 8){
    requestAnimationFrame(() => { maybeLoadOlderSessionChunks(); });
  }
}

function bindSessionLazyScroll(){
  if(window._sessLazyScrollBound) return;
  const c = document.getElementById('messages');
  if(!c) return;
  window._sessLazyScrollBound = true;
  c.addEventListener('scroll', () => {
    if(window._sessLazyState && window._sessLazyState.startChunkIdx > 0 && c.scrollTop <= 420){
      maybeLoadOlderSessionChunks();
    }
  }, { passive: true });
}
/* "+ New" is only a reset — the thread registers itself lazily on first send */
function newSession(){
  if(typeof stopActiveSessionSync === 'function') stopActiveSessionSync();
  saveCurrentComposeDraft();
  window._sessLazyState = null;
  if(typeof CCTX_SEQ !== 'undefined') CCTX_SEQ++;
  SESS.id=null;
  SESS.llm_model='primary';
  syncConnRetryBanner();
  syncRateLimitBanner();
  SESS.name=null;
  SESS.userRenamed=false;
  sessSave();
  loadComposeDraftForSession(null);
  syncComposeProjBarVisibility();
  if(typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
  USER_CHAT_SCROLLED_UP = false;
  if(typeof stopJumpAnimation === 'function') stopJumpAnimation();
  const downBtn = document.getElementById('chatDownBtn');
  if(downBtn) downBtn.classList.remove('show');
  updateLiveSessionName(null);
  setProjectUI('global project');
  fetchProjects();
  setArchivedUI(false);
  toggleComposeCollapse(false);
  showEmptySessionNotice();
  railReset();
  if(typeof clearSearchHighlights==='function') clearSearchHighlights();
  refreshCtx(); /* drop the previous session's meter view immediately */
  setSendWorking(false);
  updateSendWorkingUI();
  closeSessions();scrollChat(true);
  chatScrollUpdate();
  if(typeof switchRightTab === 'function') switchRightTab('compose');
}
let SESS_TAB = 'active';
let SESS_SEARCH_Q = '';
function setSessTab(tab){
  SESS_TAB = (tab === 'archived') ? 'archived' : 'active';
  const aBtn = document.getElementById('sessTabActive');
  const rBtn = document.getElementById('sessTabArchived');
  if(aBtn) aBtn.classList.toggle('active', SESS_TAB === 'active');
  if(rBtn) rBtn.classList.toggle('active', SESS_TAB === 'archived');
  renderSessions();
}
function onSessSearchInput(val){
  SESS_SEARCH_Q = (val || '').trim().toLowerCase();
  renderSessions();
}
function SessionsToggle(){
  triggerBottomBtnAnim('.sessions-btn-fixed');
  const m=document.getElementById('sessMenu');
  if(m.classList.contains('open')){m.classList.remove('open');sessCloseMini();return;}
  const si = document.getElementById('sessSearchInput');
  if(si){
    si.placeholder = tUi(si.dataset.phEn || 'Search sessions…');
  }
  renderSessions();m.classList.add('open');sessCloseMini();
}
function openSessions(){SessionsToggle();}
function closeSessions(){document.getElementById('sessMenu').classList.remove('open');sessCloseMini();closeSessForkModal();}
function sessCloseMini(){const el=document.querySelector('.sess-mini');if(el)el.remove();}
function closeSessForkModal(){const el=document.getElementById('sessForkModal');if(el)el.remove();}
/* outside click / chat scroll close the pop-up (no close button wanted).
   Clicks inside the per-row ⋯ mini menu are NOT "outside": the mini menu
   lives on document.body outside the main pop-up element */
document.addEventListener('click',e=>{
  if(window._sessPanJustDragged)return;
  if(!document.getElementById('sessMenu').classList.contains('open') && !document.getElementById('sessForkModal'))return;
  if(e.target.closest&&(e.target.closest('#sessMenu')||e.target.closest('.sess-mini')||e.target.closest('.sessions-btn-fixed')||e.target.closest('#sessForkModal')))return;
  closeSessions();
},true);
document.addEventListener('scroll',e=>{
  const m=document.getElementById('sessMenu');
  if((!m||!m.classList.contains('open')) && !document.getElementById('sessForkModal'))return;
  if(e.target&&(e.target===m||m.contains(e.target)||document.getElementById('sessForkModal')?.contains(e.target)))return;
  closeSessions();
},true);
/* ---- list rendering ---- */
const FOLDER_LABELS={en:'Folders',fa:'فولدرها'};
let g_forkHighlightSessionId = null;
function renderSessions(highlightId){
  if(highlightId) g_forkHighlightSessionId = highlightId;
  fetch('/api/sessions').then(r=>r.json()).then(d=>{
    const all=(d.sessions||[]).slice();
    if(SESS && SESS.id){
      const cur = all.find(x => x.id === SESS.id);
      if(cur){
        SESS.name = cur.name || null;
        updateLiveSessionName(cur.name || null);
      }
    }
    const allAct=all.filter(s=>!s.archived);
    const allArch=all.filter(s=>s.archived).sort((a,b)=>(b.archived_ms||0)-(a.archived_ms||0));
    const aCnt = document.getElementById('sessTabActiveCount');
    const rCnt = document.getElementById('sessTabArchivedCount');
    if(aCnt) aCnt.textContent = String(allAct.length);
    if(rCnt) rCnt.textContent = String(allArch.length);

    const q = SESS_SEARCH_Q;
    const matchSess = s => !q || ((s.name || '').toLowerCase().includes(q) || (s.project || '').toLowerCase().includes(q));
    const act = allAct.filter(matchSess);
    const arch = allArch.filter(matchSess);
    const el=document.getElementById('sessList');el.innerHTML='';

    if(SESS_TAB === 'archived'){
      if(!arch.length){
        const em=document.createElement('div');em.className='sess-empty';
        em.textContent = q ? tUi('No matching sessions') : tUi('No archived sessions');
        el.appendChild(em);return;
      }
      const purgeBtn=document.createElement('button');
      purgeBtn.type='button';
      purgeBtn.className='sess-arch-purge-btn';
      purgeBtn.style.marginBottom='.45rem';
      purgeBtn.innerHTML='<span><span lang-en>Delete all archived permanently</span><span lang-fa>حذف دائم تمامی آرشیوها</span></span>'
        +animDeleteIconSvg(14);
      purgeBtn.onclick=(e2)=>{e2.stopPropagation();openPurgeArchivedModal(allArch.length);};
      el.appendChild(purgeBtn);
      arch.forEach(s=>el.appendChild(sessRow(s,true,false)));
      return;
    }

    if(!act.length){
      const em=document.createElement('div');em.className='sess-empty';
      if(q){
        em.textContent = tUi('No matching sessions');
      } else {
        em.innerHTML='<span lang-en>No sessions yet — start chatting and one appears here.</span><span lang-fa>هنوز سشنی نیست — گفتگو را شروع کنید تا همینجا ثبت شود.</span>';
      }
      el.appendChild(em);return;
    }

    // Pinned vs unpinned active sessions
    let pinned=act.filter(s=>!!s.pinned);
    const unpinnedAct=act.filter(s=>!s.pinned).sort((a,b)=>(b.updated_ms||0)-(a.updated_ms||0));

    // Sort pinned sessions:
    // 1. By decia_pinned_order in localStorage (supports manual drag-and-drop reordering)
    // 2. Fallback to pinned_ms descending (newer pin on top by default)
    let pinnedOrder=[];
    try{pinnedOrder=JSON.parse(localStorage.getItem('decia_pinned_order')||'[]');}catch(e){}
    if(!Array.isArray(pinnedOrder))pinnedOrder=[];

    pinned.sort((a,b)=>{
      const idxA=pinnedOrder.indexOf(a.id);
      const idxB=pinnedOrder.indexOf(b.id);
      if(idxA!==-1&&idxB!==-1) return idxA-idxB;
      if(idxA!==-1) return -1;
      if(idxB!==-1) return 1;
      return (b.pinned_ms||b.updated_ms||0)-(a.pinned_ms||a.updated_ms||0);
    });

    localStorage.setItem('decia_pinned_order',JSON.stringify(pinned.map(s=>s.id)));

    // Render pinned sessions at top
    if(pinned.length>0){
      pinned.forEach(s=>el.appendChild(sessRow(s,false,true)));
    }

    /* folder grouping: ungrouped sessions first, then folders ordered by
       their most recent member; inside every group: latest update on top */
    const folders=[];
    unpinnedAct.forEach(s=>{
      const f=(s.folder||'').trim();
      if(!f)return;
      let g=folders.find(x=>x.name===f);
      if(!g){g={name:f,items:[]};folders.push(g);}
      g.items.push(s);
    });
    const ungrouped=unpinnedAct.filter(s=>!(s.folder||'').trim());
    const showHeaders=ungrouped.length>0&&folders.length>0;
    const strip=document.createElement('div');
    strip.className='sess-strip';strip.dataset.folder='';
    let stripHeader=null;
    if(showHeaders){
      stripHeader=document.createElement('div');
      stripHeader.className='sess-folder';stripHeader.dataset.folder='';
      const nm=document.createElement('span');nm.className='fname';
      nm.innerHTML='<span lang-en>All chats</span><span lang-fa>بدون فولدر</span>';
      stripHeader.appendChild(nm);
      const ct=document.createElement('span');ct.className='fcount';ct.textContent=String(ungrouped.length);stripHeader.appendChild(ct);
      el.appendChild(stripHeader);
    }
    stripHeader=stripHeader||strip;
    ungrouped.forEach(s=>el.appendChild(sessRow(s,false,false)));
    folders.forEach(g=>{
      const h=document.createElement('div');h.className='sess-folder';h.dataset.folder=g.name;
      const nm=document.createElement('span');nm.className='fname';nm.textContent=g.name;nm.title=g.name;
      h.appendChild(nm);
      const ct=document.createElement('span');ct.className='fcount';ct.textContent=String(g.items.length);h.appendChild(ct);
      h.onclick=(ev)=>{if(ev.target.closest&&ev.target.closest('.sess-input'))return;sessStartFolderRename(h,g.name);};
      el.appendChild(h);
      g.items.forEach(s=>el.appendChild(sessRow(s,false,false)));
      h.addEventListener('dragover',(ev)=>{ev.preventDefault();h.classList.add('dropover');});
      h.addEventListener('dragleave',()=>h.classList.remove('dropover'));
      h.addEventListener('drop',(ev)=>sessDrop(ev,g.name));
    });
    /* the ungrouped strip is a drop target too (only when folders exist) */
    if(showHeaders){
      strip.textContent='';
      strip.innerHTML='<span lang-en>Unfold folder</span><span lang-fa>انتقال به «بدون فولدر»</span>';
      el.appendChild(strip);
      strip.addEventListener('dragover',(ev)=>{ev.preventDefault();strip.classList.add('dropover');});
      strip.addEventListener('dragleave',()=>strip.classList.remove('dropover'));
      strip.addEventListener('drop',(ev)=>sessDrop(ev,''));
    }

    if(g_forkHighlightSessionId){
      const target=el.querySelector(`.sess-row[data-sess-id="${g_forkHighlightSessionId}"]`);
      if(target){
        target.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
        setTimeout(()=>{
          if(g_forkHighlightSessionId === highlightId) g_forkHighlightSessionId = null;
        }, 3000);
      }
    }
  }).catch(()=>{});
}
function sessRow(s,isArch,isPinned){
  const row=document.createElement('div');
  row.className='sess-row'+(s.id===SESS.id?' current':'')+(isPinned?' pinned':'');
  row.dataset.sessId = s.id;
  if(g_forkHighlightSessionId && s.id === g_forkHighlightSessionId){
    row.classList.add('sess-row-fork-highlight');
    const targetRow = row;
    setTimeout(()=>{
      targetRow.classList.remove('sess-row-fork-highlight');
    }, 2800);
  }
  row.onclick=()=>{ if(s.id!==SESS.id){ openSession(s.id); closeSessions(); } };
  if(s.id===SESS.id){ row.style.cursor='default'; }
  row.draggable=!(typeof panEnabled!=='undefined' && panEnabled);

  if(isPinned){
    row.ondragstart=(ev)=>{
      if(typeof panEnabled!=='undefined' && panEnabled){ ev.preventDefault(); return; }
      window.isDraggingSession=true;
      ev.dataTransfer.setData('text/plain',s.id);
      ev.dataTransfer.setData('is-pinned','true');
      row.classList.add('dragging');
      const composeCol=document.getElementById('composeCol');
      if(composeCol)composeCol.classList.remove('drag-over');
    };
    row.ondragend=()=>{
      window.isDraggingSession=false;
      row.classList.remove('dragging');
      document.querySelectorAll('.sess-row').forEach(r=>r.classList.remove('pin-target-top','pin-target-bottom'));
      const composeCol=document.getElementById('composeCol');
      if(composeCol)composeCol.classList.remove('drag-over');
    };
    row.ondragover=(ev)=>{
      ev.preventDefault();
      const rect=row.getBoundingClientRect();
      const mid=rect.top+rect.height/2;
      if(ev.clientY<mid){
        row.classList.add('pin-target-top');
        row.classList.remove('pin-target-bottom');
      }else{
        row.classList.add('pin-target-bottom');
        row.classList.remove('pin-target-top');
      }
    };
    row.ondragleave=()=>{
      row.classList.remove('pin-target-top','pin-target-bottom');
    };
    row.ondrop=(ev)=>{
      ev.preventDefault();
      ev.stopPropagation();
      const isBefore=row.classList.contains('pin-target-top');
      row.classList.remove('pin-target-top','pin-target-bottom');
      const srcId=ev.dataTransfer.getData('text/plain');
      if(!srcId||srcId===s.id)return;

      let order=[];
      try{order=JSON.parse(localStorage.getItem('decia_pinned_order')||'[]');}catch(e){}
      if(!Array.isArray(order))order=[];
      order=order.filter(id=>id!==srcId);
      const targetIdx=order.indexOf(s.id);
      if(targetIdx!==-1){
        order.splice(isBefore?targetIdx:targetIdx+1,0,srcId);
      }else{
        order.push(srcId);
      }
      localStorage.setItem('decia_pinned_order',JSON.stringify(order));

      // Persist descending pinned_ms on the server so order remains after restart
      const now=Date.now();
      order.forEach((id,idx)=>{
        fetch('/api/sessions/update',{
          method:'POST',
          headers:{'Content-Type':'application/json'},
          body:JSON.stringify({id:id,pinned_ms:now-(idx*1000)})
        }).catch(()=>{});
      });
      renderSessions();
    };
  }else{
    row.ondragstart=(ev)=>{
      if(typeof panEnabled!=='undefined' && panEnabled){ ev.preventDefault(); return; }
      window.isDraggingSession=true;
      ev.dataTransfer.setData('text/plain',s.id);
      row.classList.add('dragging');
      const composeCol=document.getElementById('composeCol');
      if(composeCol)composeCol.classList.remove('drag-over');
    };
    row.ondragend=()=>{
      window.isDraggingSession=false;
      row.classList.remove('dragging');
      const composeCol=document.getElementById('composeCol');
      if(composeCol)composeCol.classList.remove('drag-over');
    };
  }

  if(isPinned){
    const pin=document.createElement('span');
    pin.className='pin-icon';
    pin.innerHTML='<svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor"><path d="M16 12V4H17V2H7V4H8V12L6 14V16H11V22H13V16H18V14L16 12Z"/></svg>';
    row.appendChild(pin);
  }

  const nm=document.createElement('div');nm.className='sname';nm.textContent=s.name||s.id;nm.title=s.name||s.id;
  row.appendChild(nm);
  const statusCol=document.createElement('span');statusCol.className='sess-status-icons';
  const wSlot=document.createElement('span');
  wSlot.className='sess-ico-slot sess-slot-work'+(typeof SESS_RUNS!=='undefined'&&SESS_RUNS[s.id]?' visible':'');
  wSlot.title=tUi('Working…');
  wSlot.innerHTML=SESS_WORK_SVG;
  const dSlot=document.createElement('span');
  dSlot.className='sess-ico-slot sess-slot-draft'+(hasComposeDraft(s.id)?' visible':'');
  dSlot.title=tUi('Draft saved');
  dSlot.innerHTML=SESS_DRAFT_SVG;
  statusCol.appendChild(wSlot);
  statusCol.appendChild(dSlot);
  row.appendChild(statusCol);
  const tag=document.createElement('span');
  tag.className=isArch?'sess-left':'stime';
  if(isArch){
    const left=Math.max(0,30-Math.floor((Date.now()-(s.archived_ms||Date.now()))/86400000));
    tag.innerHTML='<span lang-en>'+left+'d</span><span lang-fa>'+left+' روز</span>';tag.title=String(left);
  }else{tag.textContent=sessTime(s.updated_ms);}
  row.appendChild(tag);
  const dots=document.createElement('button');dots.className='sess-dots';dots.textContent='⋮';
  dots.onclick=(ev)=>{ev.stopPropagation();sessMiniMenu(ev,s);};
  row.appendChild(dots);
  row.oncontextmenu = (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    sessMiniMenu(ev, s);
  };
  return row;
}

async function sessTogglePin(sid,isPinned){
  let order=[];
  try{order=JSON.parse(localStorage.getItem('decia_pinned_order')||'[]');}catch(e){}
  if(!Array.isArray(order))order=[];
  if(isPinned){
    order=order.filter(id=>id!==sid);
    order.unshift(sid); // newer pin appears highest!
  }else{
    order=order.filter(id=>id!==sid);
  }
  localStorage.setItem('decia_pinned_order',JSON.stringify(order));
  try{
    await fetch('/api/sessions/update',{
      method:'POST',
      headers:{'Content-Type':'application/json'},
      body:JSON.stringify({id:sid,pinned:isPinned,pinned_ms:Date.now()})
    });
  }catch(e){}
  renderSessions();
}

/* per-row ⋯ action menu (temporary mini menu instead of fixed buttons) */
function sessMiniMenu(ev,s){
  const existing=document.querySelector('.sess-mini');
  if(existing){
    const prevSid=existing.dataset.sid;
    sessCloseMini();
    if(prevSid===s.id) return;
  }
  const menu=document.createElement('div');menu.className='sess-mini';
  menu.dataset.sid=s.id;

  const pinIco='<svg class="sess-mini-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/></svg>';
  const rnIco='<svg class="sess-mini-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>';
  const forkIco='<svg class="sess-mini-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9v2c0 .6-.4 1-1 1H7c-.6 0-1-.4-1-1V9"/><path d="M12 12v3"/></svg>';
  const expIco='<svg class="sess-mini-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>';
  const copyIco='<svg class="sess-mini-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
  const archIco='<svg class="sess-mini-ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="21 8 21 21 3 21 3 8"/><rect x="1" y="3" width="22" height="5"/><line x1="10" y1="12" x2="14" y2="12"/></svg>';

  const pinBtn=document.createElement('button');pinBtn.style.textAlign='start';
  pinBtn.innerHTML=pinIco+(s.pinned
    ? '<span lang-en>Unpin</span><span lang-fa>برداشتن پین</span>'
    : '<span lang-en>Pin</span><span lang-fa>پین کردن</span>');
  pinBtn.onclick=(e2)=>{e2.stopPropagation();sessCloseMini();sessTogglePin(s.id,!s.pinned);};

  const rn=document.createElement('button');rn.style.textAlign='start';
  rn.innerHTML=rnIco+'<span lang-en>Rename</span><span lang-fa>تغییر نام</span>';
  rn.onclick=(e2)=>{e2.stopPropagation();sessCloseMini();const row=(ev.target && ev.target.closest) ? ev.target.closest('.sess-row') : document.querySelector(`.sess-row[data-sess-id="${s.id}"]`);sessStartRename(row,s);};

  const forkBtn=document.createElement('button');forkBtn.style.textAlign='start';
  forkBtn.innerHTML=forkIco+'<span lang-en>Fork</span><span lang-fa>انشعاب (Fork)</span>';
  forkBtn.onclick=(e2)=>{e2.stopPropagation();sessCloseMini();promptSessionFork(s);};

  const expWrap=document.createElement('div');expWrap.className='sess-mini-subwrap';
  const expParent=document.createElement('button');expParent.className='sess-mini-parent';expParent.style.textAlign='start';
  expParent.innerHTML='<span style="display:inline-flex;align-items:center;gap:.45rem;">'+expIco+'<span><span lang-en>Export</span><span lang-fa>خروجی گرفتن</span></span></span><span class="sess-mini-arrow">▸</span>';
  expParent.onclick=(e2)=>{e2.stopPropagation();expWrap.classList.toggle('open');};

  const expSub=document.createElement('div');expSub.className='sess-mini-submenu';
  const expMd=document.createElement('button');expMd.style.textAlign='start';
  expMd.innerHTML='<span lang-en>Markdown (.md)</span><span lang-fa>Markdown (.md)</span>';
  expMd.onclick=(e2)=>{e2.stopPropagation();sessCloseMini();exportSessionAsMd(s);};

  const expPdf=document.createElement('button');expPdf.style.textAlign='start';
  expPdf.innerHTML='<span lang-en>PDF (.pdf)</span><span lang-fa>PDF (.pdf)</span>';
  expPdf.onclick=(e2)=>{e2.stopPropagation();sessCloseMini();exportSessionAsPdf(s);};
  expSub.appendChild(expMd);
  expSub.appendChild(expPdf);
  expWrap.appendChild(expParent);
  expWrap.appendChild(expSub);

  const copyIdBtn=document.createElement('button');copyIdBtn.style.textAlign='start';
  copyIdBtn.innerHTML=copyIco+'<span lang-en>Copy ID</span><span lang-fa>کپی شناسه</span>';
  copyIdBtn.onclick=(e2)=>{
    e2.stopPropagation();
    if(navigator.clipboard && navigator.clipboard.writeText){
      navigator.clipboard.writeText(s.id).catch(()=>{});
    }
    copyIdBtn.innerHTML=copyIco+'<span lang-en>Copied!</span><span lang-fa>کپی شد!</span>';
    setTimeout(()=>sessCloseMini(), 650);
  };

  const ar=document.createElement('button');ar.className='danger';ar.style.textAlign='start';
  ar.innerHTML=archIco+'<span lang-en>'+(s.archived?'Unarchive':'Archive')+'</span><span lang-fa>'+(s.archived?'بازگردانی':'آرشیو')+'</span>';
  ar.onclick=(e2)=>{e2.stopPropagation();
    /* archive needs the same two-click confirm pattern as provider delete */
    if(!s.archived&&ar.dataset.arm!=='1'){
      ar.dataset.arm='1';ar.innerHTML=archIco+'<span lang-en>Confirm archive?</span><span lang-fa>تأیید آرشیو؟</span>';
      setTimeout(()=>{if(document.body.contains(ar)&&ar.dataset.arm==='1'){ar.innerHTML=archIco+'<span lang-en>Archive</span><span lang-fa>آرشیو</span>';delete ar.dataset.arm;}},3800);
      return;
    }
    sessCloseMini();sessArchive(s.id,!s.archived);
  };
  menu.appendChild(pinBtn);
  menu.appendChild(rn);
  menu.appendChild(forkBtn);
  menu.appendChild(expWrap);
  menu.appendChild(copyIdBtn);
  menu.appendChild(ar);
  document.body.appendChild(menu);

  const mh=menu.offsetHeight||190;
  const mw=175;
  let x=0;
  let y=0;
  if(ev && ev.type === 'contextmenu' && typeof ev.clientX === 'number'){
    x = ev.clientX + 2;
    y = ev.clientY + 2;
    if(x + mw > window.innerWidth - 8) x = Math.max(8, window.innerWidth - mw - 8);
    if(y + mh > window.innerHeight - 8) y = Math.max(8, window.innerHeight - mh - 8);
  } else {
    const r = (ev && ev.target && ev.target.getBoundingClientRect) ? ev.target.getBoundingClientRect() : {bottom: 100, top: 80, left: 100};
    y = r.bottom + 2;
    if(y + mh > window.innerHeight - 8) y = r.top - mh - 2;
    x = Math.min(r.left, window.innerWidth - mw);
  }
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';

  const outsideHandler = (e3) => {
    if(e3.type === 'dragstart' || !e3.target.closest || !e3.target.closest('.sess-mini')){
      if(e3.type === 'pointerdown' && e3.button !== 0) return;
      sessCloseMini();
      document.removeEventListener('click', outsideHandler, true);
      document.removeEventListener('pointerdown', outsideHandler, true);
      document.removeEventListener('dragstart', outsideHandler, true);
      document.removeEventListener('contextmenu', outsideHandler, true);
    }
  };
  setTimeout(() => {
    document.addEventListener('click', outsideHandler, true);
    document.addEventListener('pointerdown', outsideHandler, true);
    document.addEventListener('dragstart', outsideHandler, true);
    document.addEventListener('contextmenu', outsideHandler, true);
  }, 10);
}

function promptSessionFork(s){
  if(!s || !s.id) return;
  closeSessForkModal();

  const modal = document.createElement('div');
  modal.id = 'sessForkModal';
  modal.className = 'sess-fork-dialog';
  modal.onclick = (e) => {
    if(e.target === modal) {
      closeSessForkModal();
    }
  };
  const defaultName = (s.name || s.id) + '_forked';

  modal.innerHTML = `
    <div class="sess-fork-box" onclick="event.stopPropagation()">
      <div class="sess-fork-head">
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="color:var(--accent2);"><circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7"/><line x1="6" y1="9" x2="6" y2="21"/></svg>
        <span lang-en>Fork Session</span>
        <span lang-fa>انشعاب سشن</span>
      </div>
      <div class="sess-fork-meta">
        <div class="sess-fork-src-line">
          <span class="sess-fork-label"><span lang-en>Source:</span><span lang-fa>سشن مبدأ:</span></span>
          <span class="sess-fork-src-name">${escapeHtml(s.name || s.id)}</span>
          <span class="sess-fork-src-id">(${escapeHtml(s.id)})</span>
        </div>
        <div class="sess-fork-turns-line" id="sessForkTurnsInfo">
          <span lang-en>Counting turns...</span>
          <span lang-fa>در حال شمارش نوبت‌ها...</span>
        </div>
      </div>
      <div class="sess-fork-body">
        <input type="text" id="sessForkNameInput" class="sess-input sess-fork-input" maxlength="25" value="${escapeHtml(defaultName)}" spellcheck="false" autocomplete="off" />
      </div>
      <div class="sess-fork-actions">
        <button type="button" class="term-btn" onclick="closeSessForkModal();"><span lang-en>Cancel</span><span lang-fa>انصراف</span></button>
        <button type="button" class="term-btn sess-fork-ok-btn" id="sessForkOkBtn"><span lang-en>OK</span><span lang-fa>تأیید</span></button>
      </div>
    </div>
  `;

  document.body.appendChild(modal);

  // Fetch turns count asynchronously
  fetch('/api/sessions/events?id=' + encodeURIComponent(s.id))
    .then(r => r.json())
    .then(data => {
      const turnsEl = document.getElementById('sessForkTurnsInfo');
      if (!turnsEl) return;
      const events = (data && data.events) || [];
      let cutIdx = -1;
      for (let i = 0; i < events.length; i++) {
        const ev = events[i];
        if (ev && ev.reply && !ev.interrupted && ev.ev !== 'cancelled') {
          cutIdx = i;
        }
      }
      const kept = cutIdx >= 0 ? events.slice(0, cutIdx + 1) : events;
      const turnCount = kept.filter(e => e && e.ev === 'user_msg').length;
      turnsEl.innerHTML = `
        <span lang-en>${turnCount} turn${turnCount === 1 ? '' : 's'} to be transferred</span>
        <span lang-fa>${turnCount} نوبت گفتگو منتقل خواهد شد</span>
      `;
    })
    .catch(() => {
      const turnsEl = document.getElementById('sessForkTurnsInfo');
      if (turnsEl) {
        turnsEl.innerHTML = `
          <span lang-en>All completed turns will be transferred</span>
          <span lang-fa>تمامی نوبت‌های تکمیل‌شده منتقل خواهند شد</span>
        `;
      }
    });

  const inp = document.getElementById('sessForkNameInput');
  const okBtn = document.getElementById('sessForkOkBtn');
  if(inp){
    inp.focus();
    inp.select();
    inp.onkeydown = (e) => {
      if(e.key === 'Enter'){
        e.preventDefault();
        doFork();
      } else if(e.key === 'Escape'){
        closeSessForkModal();
      }
    };
  }

  async function doFork(){
    const val = (inp ? inp.value.trim() : '') || defaultName;
    if(okBtn) okBtn.disabled = true;
    try {
      const res = await fetch('/api/sessions/fork', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({ id: s.id, name: val })
      });
      const d = await res.json();
      if(d.ok && d.session){
        closeSessForkModal();
        openSession(d.session.id);
        renderSessions(d.session.id);
      } else {
        alert(d.error || 'Failed to fork session');
        if(okBtn) okBtn.disabled = false;
      }
    } catch(err){
      alert('Error: ' + err.message);
      if(okBtn) okBtn.disabled = false;
    }
  }

  if(okBtn) okBtn.onclick = (e) => { e.stopPropagation(); doFork(); };
}

/* Export session events to clean Markdown (.md) and trigger direct download */
function buildExportBaseName(s){
  const raw = (s && (s.name || s.id)) ? String(s.name || s.id) : 'session';
  const safeTitle = raw.replace(/[\\/:*?"<>|\r\n]+/g, '_').replace(/\s+/g, ' ').trim() || 'session';
  const now = new Date();
  const pad = n => String(n).padStart(2, '0');
  const stamp = `${now.getFullYear()}-${pad(now.getMonth()+1)}-${pad(now.getDate())}_${pad(now.getHours())}-${pad(now.getMinutes())}-${pad(now.getSeconds())}`;
  return `${safeTitle}_${stamp}`;
}

async function exportSessionAsMd(s){
  if(!s || !s.id) return;
  try {
    const res = await fetch('/api/sessions/events?id=' + encodeURIComponent(s.id));
    const d = await res.json();
    const evs = (d && Array.isArray(d.events)) ? d.events.filter(Boolean) : [];
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    if(evs.length === 0){
      alert(tUi('This session has no messages to export.'));
      return;
    }
    const title = s.name || s.id;
    const dateStr = s.updated_ms ? new Date(s.updated_ms).toLocaleString() : new Date().toLocaleString();

    let md = `# ${title}\n\n`;
    md += `- **Session ID:** \`${s.id}\`\n`;
    md += `- **Project:** \`${s.project || 'global'}\`\n`;
    md += `- **Export Date:** ${dateStr}\n\n`;
    md += `---\n\n`;

    for(const ev of evs){
      if(ev.type === 'compact_divider' || ev.ev === 'compact_divider'){
        md += `\n---\n> 📦 **${tUi('Prior history compacted')}**${ev.notes ? ` (${ev.notes})` : ''}\n---\n\n`;
      } else if(ev.is_compact_summary){
        md += `### 📦 ${tUi('Compact Summary')}\n\n${(ev.reply || '').trim()}\n\n---\n\n`;
      } else if(ev.ev === 'user_msg'){
        md += `### 👤 ${tUi('User')}\n\n${(ev.text || '').trim()}\n\n`;
      } else if(!ev.ev && ev.reply !== undefined){
        md += `### 🤖 Decia\n\n${(ev.reply || '').trim()}\n\n---\n\n`;
      }
    }

    const fileName = `${buildExportBaseName(s)}.md`;
    const saveRes = await fetch('/api/sessions/export_file', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ format: 'md', filename: fileName, content: md })
    });
    const saveJson = await saveRes.json();
    if(saveJson && saveJson.cancelled) return;
    if(saveJson && saveJson.ok){
      if(typeof showNativeNotify === 'function'){
        showNativeNotify(tUi('Markdown file saved'));
      }
      return;
    }
    throw new Error((saveJson && saveJson.error) || 'Save failed');
  } catch(err){
    console.error('Failed to export session as Markdown:', err);
    alert('Failed to export session as Markdown: ' + err.message);
  }
}

/* Helper to convert Markdown / text to HTML for PDF print output */
function renderExportHtml(text){
  const div = document.createElement('div');
  const formatted = typeof fmtList === 'function' ? fmtList(String(text || '')) : String(text || '');
  if(typeof renderMd === 'function'){
    renderMd(div, formatted);
    div.querySelectorAll('.cb-copy').forEach(btn => btn.remove());
    return div.innerHTML;
  }
  return escapeHtml(formatted).replace(/\n/g, '<br>');
}

/* Export session events as PDF via printable HTML and browser print */
async function exportSessionAsPdf(s){
  if(!s || !s.id) return;
  try {
    const res = await fetch('/api/sessions/events?id=' + encodeURIComponent(s.id));
    const d = await res.json();
    const evs = (d && Array.isArray(d.events)) ? d.events.filter(Boolean) : [];
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    if(evs.length === 0){
      alert(tUi('This session has no messages to export.'));
      return;
    }
    const title = s.name || s.id;
    const dateStr = s.updated_ms ? new Date(s.updated_ms).toLocaleString() : new Date().toLocaleString();

    let itemsHtml = '';
    for(const ev of evs){
      if(ev.type === 'compact_divider' || ev.ev === 'compact_divider'){
        itemsHtml += `
          <div class="pdf-divider">
            <span class="pdf-divider-badge">📦 ${tUi('Prior history compacted')}${ev.notes ? ` (${escapeHtml(ev.notes)})` : ''}</span>
          </div>`;
      } else if(ev.is_compact_summary){
        const bodyHtml = renderExportHtml(ev.reply || '');
        itemsHtml += `
          <div class="pdf-card compact">
            <div class="pdf-card-header compact">📦 ${tUi('Compact Summary')}</div>
            <div class="pdf-card-body">${bodyHtml}</div>
          </div>`;
      } else if(ev.ev === 'user_msg'){
        const textVal = escapeHtml(ev.text || '').replace(/\n/g, '<br>');
        itemsHtml += `
          <div class="pdf-card user">
            <div class="pdf-card-header user">👤 ${tUi('User')}</div>
            <div class="pdf-card-body dir-auto">${textVal}</div>
          </div>`;
      } else if(!ev.ev && ev.reply !== undefined){
        const bodyHtml = renderExportHtml(ev.reply || '');
        itemsHtml += `
          <div class="pdf-card assistant">
            <div class="pdf-card-header assistant">🤖 Decia</div>
            <div class="pdf-card-body">${bodyHtml}</div>
          </div>`;
      }
    }

    const html = `<!DOCTYPE html>
<html lang="${currentLang || 'en'}" dir="${(currentLang === 'fa') ? 'rtl' : 'ltr'}">
<head>
<meta charset="utf-8">
<title>${escapeHtml(title)}</title>
<style>
  @page { margin: 16mm 18mm; size: A4 portrait; }
  * { box-sizing: border-box; }
  body {
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Vazirmatn", "Vazir", Tahoma, sans-serif;
    color: #1e293b;
    background: #ffffff;
    margin: 0;
    padding: 0;
    font-size: 13px;
    line-height: 1.6;
  }
  .pdf-header {
    border-bottom: 2px solid #0284c7;
    padding-bottom: 12px;
    margin-bottom: 22px;
  }
  .pdf-header h1 {
    margin: 0 0 8px 0;
    font-size: 22px;
    color: #0f172a;
    letter-spacing: -0.02em;
  }
  .pdf-meta {
    font-size: 11px;
    color: #64748b;
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
  .pdf-meta-item strong { color: #334155; }
  .pdf-card {
    margin-bottom: 16px;
    padding: 12px 14px;
    border-radius: 8px;
    page-break-inside: avoid;
    break-inside: avoid;
    border: 1px solid #e2e8f0;
  }
  .pdf-card.user {
    background: #f8fafc;
    border-inline-start: 4px solid #0284c7;
  }
  .pdf-card.assistant {
    background: #ffffff;
    border-inline-start: 4px solid #10b981;
    box-shadow: 0 1px 3px rgba(0,0,0,.03);
  }
  .pdf-card.compact {
    background: #faf5ff;
    border: 1px dashed #c084fc;
    border-inline-start: 4px solid #a855f7;
  }
  .pdf-card-header {
    font-size: 11.5px;
    font-weight: 700;
    margin-bottom: 8px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .pdf-card-header.user { color: #0284c7; }
  .pdf-card-header.assistant { color: #059669; }
  .pdf-card-header.compact { color: #7e22ce; }
  .pdf-card-body {
    font-size: 13px;
    word-break: break-word;
  }
  .dir-auto { direction: auto; text-align: start; }
  .flow-rtl { direction: rtl; text-align: right; }
  .flow-ltr { direction: ltr; text-align: left; }
  .pdf-divider {
    text-align: center;
    margin: 24px 0;
    position: relative;
    page-break-inside: avoid;
    break-inside: avoid;
  }
  .pdf-divider::before {
    content: '';
    position: absolute;
    top: 50%;
    left: 0;
    right: 0;
    border-top: 1px dashed #cbd5e1;
    z-index: 1;
  }
  .pdf-divider-badge {
    position: relative;
    z-index: 2;
    background: #f1f5f9;
    padding: 4px 12px;
    border-radius: 9999px;
    font-size: 11px;
    color: #64748b;
    border: 1px solid #e2e8f0;
    display: inline-block;
  }
  .codebox {
    background: #0f172a;
    color: #e2e8f0;
    border-radius: 6px;
    margin: 10px 0;
    overflow: hidden;
    direction: ltr;
    text-align: left;
  }
  .codebox-head {
    background: #1e293b;
    padding: 4px 10px;
    font-size: 10px;
    color: #94a3b8;
    display: flex;
    justify-content: space-between;
  }
  .cb-body {
    padding: 8px 12px;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 11.5px;
    margin: 0;
    white-space: pre-wrap;
    word-break: break-all;
  }
  .md-table-wrap {
    overflow-x: auto;
    margin: 12px 0;
  }
  .md-table {
    border-collapse: collapse;
    width: 100%;
    font-size: 12px;
  }
  .md-table th, .md-table td {
    border: 1px solid #cbd5e1;
    padding: 6px 10px;
  }
  .md-table th {
    background: #f1f5f9;
    font-weight: 700;
  }
  code.md-c {
    background: #f1f5f9;
    border: 1px solid #e2e8f0;
    padding: 2px 5px;
    border-radius: 4px;
    font-size: 11.5px;
    font-family: monospace;
    direction: ltr;
    display: inline-block;
  }
  .chat-file-chip, .chat-folder-chip, .chat-cmd-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    background: #f1f5f9;
    border: 1px solid #e2e8f0;
    padding: 1px 6px;
    border-radius: 4px;
    font-size: 11.5px;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    direction: ltr;
    vertical-align: middle;
  }
  .chat-file-chip .file-fmt-icon,
  .chat-folder-chip .folder-fmt-icon,
  .chat-cmd-chip .cmd-fmt-icon {
    width: 12px;
    height: 12px;
    display: inline-block;
    flex-shrink: 0;
    vertical-align: -1.5px;
  }
  .chat-cmd-chip .cmd-fmt-icon {
    color: #0284c7;
    stroke: #0284c7;
  }
  .chat-folder-chip .folder-fmt-icon {
    color: #d97706;
    stroke: #d97706;
  }
  .pdf-card-body svg {
    max-width: 16px;
    max-height: 16px;
  }
  .hljs-comment, .hljs-quote { color: #64748b; font-style: italic; }
  .hljs-keyword, .hljs-selector-tag, .hljs-subst { color: #7c3aed; font-weight: 600; }
  .hljs-number, .hljs-literal, .hljs-variable, .hljs-template-variable, .hljs-tag .hljs-attr { color: #0284c7; }
  .hljs-string, .hljs-doctag { color: #059669; }
  .hljs-title, .hljs-section, .hljs-selector-id { color: #b45309; font-weight: 600; }
  .hljs-type, .hljs-class .hljs-title, .hljs-built_in { color: #0f766e; }
  .hljs-tag, .hljs-name, .hljs-attribute { color: #2563eb; }
  .hljs-regexp, .hljs-link { color: #db2777; }
  .hljs-symbol, .hljs-bullet { color: #9333ea; }
  .hljs-meta { color: #475569; }
  .hljs-addition { color: #15803d; background: #dcfce7; }
  .hljs-deletion { color: #b91c1c; background: #fee2e2; }
</style>
</head>
<body>
  <div class="pdf-header">
    <h1>${escapeHtml(title)}</h1>
    <div class="pdf-meta">
      <span class="pdf-meta-item"><strong>Session ID:</strong> ${escapeHtml(s.id)}</span>
      <span class="pdf-meta-item"><strong>Project:</strong> ${escapeHtml(s.project || 'global')}</span>
      <span class="pdf-meta-item"><strong>Date:</strong> ${escapeHtml(dateStr)}</span>
    </div>
  </div>
  <div class="pdf-content">
    ${itemsHtml}
  </div>
</body>
</html>`;

    const baseName = buildExportBaseName(s);
    let saveJson = null;
    try {
      const saveRes = await fetch('/api/sessions/export_file', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ format: 'pdf', filename: `${baseName}.pdf`, content: html })
      });
      saveJson = await saveRes.json();
    } catch(fetchErr) {
      throw new Error('Export request failed: ' + fetchErr.message);
    }
    if(saveJson && saveJson.cancelled) return;
    if(saveJson && saveJson.ok){
      if(typeof showNativeNotify === 'function'){
        showNativeNotify(tUi('PDF file saved'));
      }
      return;
    }
    throw new Error((saveJson && saveJson.error) || 'PDF export failed');
  } catch(err){
    console.error('Failed to export session as PDF:', err);
    if(typeof showToast === 'function'){
      showToast(tUi('Failed to export session as PDF: ') + err.message);
    }
  }
}
/* inline rename of a session row */
function sessStartRename(row,s){
  if(!row)return;
  const old=row.querySelector('.sname');if(!old)return;
  const inp=document.createElement('input');inp.className='sess-input';inp.maxLength=25;inp.value=s.name||'';
  old.replaceWith(inp);inp.focus();inp.select();
  let closed=false;
  const done=(save)=>{
    if(closed)return;closed=true;
    if(save){
      const v=inp.value.trim();
      if(v&&v!==(s.name||'')){
        if(SESS.id === s.id){
          SESS.name = v;
          SESS.userRenamed = true;
          updateLiveSessionName(v);
        }
        try{fetch('/api/sessions/update',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:s.id,name:v})}).catch(()=>{});}catch(e){}
      }
    }
    renderSessions();
  };
  inp.onkeydown=(e2)=>{if(e2.key==='Enter')done(true);if(e2.key==='Escape')done(false);e2.stopPropagation();};
  inp.onclick=(e2)=>e2.stopPropagation();
  inp.onblur=()=>done(false);
}
/* inline rename of a folder header (folders live only on sessions) */
function sessStartFolderRename(head,folder){
  const nm=head.querySelector('.fname');if(!nm)return;
  const inp=document.createElement('input');inp.className='sess-input';inp.maxLength=25;inp.value=folder;
  nm.replaceWith(inp);inp.focus();inp.select();
  let closed=false;
  const done=(save)=>{
    if(closed)return;closed=true;
    let v=save?inp.value.trim():folder;
    if(!v)v=folder;
    if(v!==folder){
      fetch('/api/sessions').then(r=>r.json()).then(d=>{
        const members=(d.sessions||[]).filter(s=>(s.folder||'')===folder&&!s.archived);
        Promise.all(members.map(s=>fetch('/api/sessions/update',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:s.id,folder:v})}))).then(renderSessions);
      });
      return;
    }
    renderSessions();
  };
  inp.onkeydown=(e2)=>{if(e2.key==='Enter')done(true);if(e2.key==='Escape')done(false);e2.stopPropagation();};
  inp.onclick=(e2)=>e2.stopPropagation();
  inp.onblur=()=>done(false);
}
/* drag & drop a session row onto a folder header (or the ungrouped strip) */
function sessDrop(ev,folder){
  ev.preventDefault();
  ev.currentTarget.classList.remove('dropover');
  const id=ev.dataTransfer.getData('text/plain');
  if(!id)return;
  try{fetch('/api/sessions/update',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id,folder:folder})}).then(()=>renderSessions()).catch(()=>renderSessions());}catch(e){}
}
/* archive/unarchive with the backend clock + session switch-on-archive */
function sessArchive(id,arch){
  try{fetch('/api/sessions/update',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id,archived:arch})}).then(()=>{
    if(arch&&SESS.id===id){
      /* archiving the CURRENT chat steps to the next newest active one */
      fetch('/api/sessions').then(r=>r.json()).then(d=>{
        const next=((d.sessions||[]).filter(s=>!s.archived&&s.id!==id).sort((a,b)=>(b.updated_ms||0)-(a.updated_ms||0)))[0];
        if(next){openSession(next.id);}else{newSession();}
        closeSessions();
      }).catch(()=>closeSessions());
    }else{
      if(!arch&&SESS.id===id){
        setArchivedUI(false);
        toggleComposeCollapse(false);
      }
      renderSessions();
    }
  }).catch(()=>{});}catch(e){}
}
/* boot: NOTHING is activated by default — a fresh page is a fresh working
   area; the user explicitly opens a thread, or the first message lazily
   registers a brand-new session (never an empty one) */

/* ===== chat scroll: wheel anywhere over the chat column =====
   The message list keeps its own scroll; the compose box scrolls separately. */
document.getElementById('chatCol').addEventListener('wheel',function(e){
  const t=e.target;
  if(t.closest&&(t.closest('.compose-area')||t.closest('.compose-editor')||t.closest('.divider')))return;

  // If wheeling inside a codebox or any scrollable container in chat, scroll that container!
  let scrollableChild = null;
  const cbBox = t.closest && t.closest('.codebox');
  if (cbBox) {
    scrollableChild = cbBox.querySelector('.cb-body') || cbBox;
  } else if (t.closest) {
    scrollableChild = t.closest('.cb-body, pre, .md-table-wrap, .terminal-body, .mcp-result-box');
    if (!scrollableChild) {
      let el = t;
      const msgContainer = document.getElementById('messages');
      while (el && el !== msgContainer && el !== document.body) {
        if (el.scrollHeight > el.clientHeight || el.scrollWidth > el.clientWidth) {
          const s = window.getComputedStyle(el);
          const oy = s.overflowY;
          const ox = s.overflowX;
          if (oy === 'auto' || oy === 'scroll' || ox === 'auto' || ox === 'scroll') {
            scrollableChild = el;
            break;
          }
        }
        el = el.parentElement;
      }
    }
  }

  if (scrollableChild && (scrollableChild.scrollHeight > scrollableChild.clientHeight || scrollableChild.scrollWidth > scrollableChild.clientWidth)) {
    const deltaY = (e.deltaMode === 1 ? e.deltaY * 22 : e.deltaY);
    const deltaX = (e.deltaMode === 1 ? e.deltaX * 22 : e.deltaX);
    if (deltaY !== 0 && scrollableChild.scrollHeight > scrollableChild.clientHeight) {
      scrollableChild.scrollTop += deltaY;
    }
    if (deltaX !== 0 && scrollableChild.scrollWidth > scrollableChild.clientWidth) {
      scrollableChild.scrollLeft += deltaX;
    }
    e.preventDefault();
    return;
  }

  e.preventDefault();
  const m=document.getElementById('messages');
  if(e.deltaY < -1){
    USER_CHAT_SCROLLED_UP = true;
  } else if(e.deltaY > 1){
    const dist = m.scrollHeight - m.scrollTop - m.clientHeight;
    if(dist <= 60){
      USER_CHAT_SCROLLED_UP = false;
    }
  }
  m.scrollTop+=(e.deltaMode===1?e.deltaY*22:e.deltaY);
},{passive:false});

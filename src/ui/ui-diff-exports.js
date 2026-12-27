/* ========================================================
   ui-diff-exports.js — Diff modal, exported-file pills/previews, 3D viewer and confirm dialog
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
window.redirected = true;
window.DIFF_STORE = window.DIFF_STORE || {};

let CURRENT_ACTIVE_DIFF_ID = null;

async function openDiffModal(diffId){
  let diff = window.DIFF_STORE ? window.DIFF_STORE[diffId] : null;
  if(!diff || !Array.isArray(diff.lines)){
    try {
      const r = await fetch('/api/diff?id=' + encodeURIComponent(diffId));
      const d = await r.json();
      if(d.ok && d.diff){
        diff = diff ? { ...diff, ...d.diff } : d.diff;
        window.DIFF_STORE[diffId] = diff;
      }
    }catch(e){}
  }
  if(diff && Array.isArray(diff._merged_diff_ids) && diff._merged_diff_ids.length > 1 && !diff._merged_computed){
    const parts = [];
    for(const partId of diff._merged_diff_ids){
      let p = window.DIFF_STORE ? window.DIFF_STORE[partId] : null;
      if(!p || !Array.isArray(p.lines)){
        try {
          const r = await fetch('/api/diff?id=' + encodeURIComponent(partId));
          const d = await r.json();
          if(d.ok && d.diff){
            p = d.diff;
            window.DIFF_STORE[partId] = p;
          }
        }catch(e){}
      }
      if(p && Array.isArray(p.lines)) parts.push(p);
    }
    if(parts.length > 1){
      const merged = mergeFileDiffGroup(parts);
      diff = { ...diff, ...merged, diff_id: diff.diff_id, _merged_computed: true };
      window.DIFF_STORE[diffId] = diff;
    }
  }
  if(!diff){
    showNativeNotify('Could not load diff data');
    return;
  }
  renderDiffModal(diff);
}

let currentDiffChunkIndex = -1;
let isProgrammaticDiffScroll = false;
let diffScrollTimeout = null;

function closeDiffModal(){
  const ov = document.getElementById('diffModalOverlay');
  if(ov) ov.classList.remove('open');
  CURRENT_ACTIVE_DIFF_ID = null;
  currentDiffChunkIndex = -1;
  isProgrammaticDiffScroll = false;
  clearTimeout(diffScrollTimeout);
}

function _computeInlineDiffHtml(oldText, newText){
  const a = String(oldText || '');
  const b = String(newText || '');
  if(a === b){
    const esc = escapeHtml(a);
    return { oldHtml: esc, newHtml: esc };
  }
  const maxPrefix = Math.min(a.length, b.length);
  let prefix = 0;
  while(prefix < maxPrefix && a.charCodeAt(prefix) === b.charCodeAt(prefix)) prefix++;
  const maxSuffix = Math.min(a.length - prefix, b.length - prefix);
  let suffix = 0;
  while(suffix < maxSuffix && a.charCodeAt(a.length - 1 - suffix) === b.charCodeAt(b.length - 1 - suffix)) suffix++;
  const aPre = a.slice(0, prefix);
  const aMid = a.slice(prefix, a.length - suffix);
  const aSuf = a.slice(a.length - suffix);
  const bMid = b.slice(prefix, b.length - suffix);
  const oldHtml = escapeHtml(aPre) + (aMid ? `<span class="diff-inl-del">${escapeHtml(aMid)}</span>` : '') + escapeHtml(aSuf);
  const newHtml = escapeHtml(aPre) + (bMid ? `<span class="diff-inl-add">${escapeHtml(bMid)}</span>` : '') + escapeHtml(aSuf);
  return { oldHtml, newHtml };
}

function renderDiffModal(diff){
  const ov = document.getElementById('diffModalOverlay');
  const fEl = document.getElementById('diffModalFile');
  const aEl = document.getElementById('diffModalAdd');
  const rEl = document.getElementById('diffModalRem');
  const body = document.getElementById('diffModalBody');
  if(!ov || !body) return;

  CURRENT_ACTIVE_DIFF_ID = diff.diff_id;

  const actEl = document.getElementById('diffModalActions');
  if(actEl){
    actEl.style.display = (diff.applied === false) ? 'flex' : 'none';
  }

  if(fEl) {
    fEl.textContent = diff.file_path || diff.file_name || 'file';
    fEl.title = diff.file_path || '';
  }
  if(aEl) aEl.textContent = '+' + (diff.added || 0);
  if(rEl) rEl.textContent = '-' + (diff.removed || 0);

  const lines = diff.lines || [];
  const diffLang = mapHljsLang(diff.file_path || diff.file_name || '');

  // Precompute inline character/substring diffs for paired mod-old / mod-new blocks
  const inlineHtmlByIdx = new Array(lines.length).fill(null);
  let scan = 0;
  while(scan < lines.length){
    if(lines[scan].kind === 'mod-old'){
      const oldStart = scan;
      while(scan < lines.length && lines[scan].kind === 'mod-old') scan++;
      const oldEnd = scan;
      const newStart = scan;
      while(scan < lines.length && lines[scan].kind === 'mod-new') scan++;
      const newEnd = scan;
      const pairs = Math.min(oldEnd - oldStart, newEnd - newStart);
      for(let p = 0; p < pairs; p++){
        const res = _computeInlineDiffHtml(lines[oldStart + p].text, lines[newStart + p].text);
        inlineHtmlByIdx[oldStart + p] = res.oldHtml;
        inlineHtmlByIdx[newStart + p] = res.newHtml;
      }
    } else {
      scan++;
    }
  }

  let html = '';
  for(let i = 0; i < lines.length; i++){
    const ln = lines[i];
    if(ln.kind === 'hunk'){
      html += `<div class="diff-row hunk" id="diff-row-${i + 1}">` +
        `<div class="diff-hunk-sep">${escapeHtml(ln.text || '⋯')}</div>` +
      `</div>`;
      continue;
    }
    const oldNum = ln.old_num !== null && ln.old_num !== undefined ? ln.old_num : '';
    const newNum = ln.new_num !== null && ln.new_num !== undefined ? ln.new_num : '';
    let sign = ' ';
    if(ln.kind === 'mod-old') sign = '-';
    else if(ln.kind === 'del') sign = '-';
    else if(ln.kind === 'mod-new') sign = '+';
    else if(ln.kind === 'add') sign = '+';

    const hasInline = inlineHtmlByIdx[i] !== null;
    const codeHtml = hasInline
      ? inlineHtmlByIdx[i]
      : (diffLang ? highlightCodeHtml(ln.text, diffLang, false) : escapeHtml(ln.text));
    html += `<div class="diff-row ${ln.kind}${hasInline ? ' has-inline-diff' : ''}" id="diff-row-${i + 1}">` +
      `<div class="diff-gutter">` +
        `<span class="diff-num old-num">${oldNum}</span>` +
        `<span class="diff-num new-num">${newNum}</span>` +
        `<span class="diff-sign">${sign}</span>` +
      `</div>` +
      `<pre class="diff-code"><code class="hljs">${codeHtml}</code></pre>` +
    `</div>`;
  }
  body.innerHTML = html;
  body.scrollTop = 0;
  body.scrollLeft = 0;
  ov.classList.add('open');

  currentDiffChunkIndex = -1;
  isProgrammaticDiffScroll = false;
  clearTimeout(diffScrollTimeout);

  const targetLineIdx = diff.scroll_to_line || 1;
  setTimeout(() => {
    const target = document.getElementById('diff-row-' + targetLineIdx) || body.querySelector('.mod-old, .mod-new, .del, .add');
    if(target){
      target.scrollIntoView({ behavior: 'smooth', block: 'center' });
      target.classList.add('target-focus');
      setTimeout(() => target.classList.remove('target-focus'), 2000);
    }
    const chunks = getDiffChangeChunks();
    if(chunks.length && target) {
      for(let i = 0; i < chunks.length; i++) {
        if(chunks[i].includes(target)) {
          currentDiffChunkIndex = i;
          break;
        }
      }
    }
    updateDiffNavButtons();
    setTimeout(updateDiffNavButtons, 350);
  }, 80);

  body.onscroll = () => {
    if(!isProgrammaticDiffScroll) {
      updateDiffNavButtons();
    }
  };
}

function getDiffChangeChunks() {
  const body = document.getElementById('diffModalBody');
  if(!body) return [];
  const rows = Array.from(body.querySelectorAll('.diff-row.mod-old, .diff-row.mod-new, .diff-row.del, .diff-row.add'));
  if(!rows.length) return [];
  
  function getRowIdx(el) {
    if(!el || !el.id) return -1;
    const m = el.id.match(/^diff-row-(\d+)$/);
    return m ? parseInt(m[1], 10) : -1;
  }

  const chunks = [];
  let current = [rows[0]];
  for(let i = 1; i < rows.length; i++){
    const lastInChunk = current[current.length - 1];
    const curr = rows[i];
    const prevIdx = getRowIdx(lastInChunk);
    const currIdx = getRowIdx(curr);

    // If adjacent or separated by at most 2 unchanged lines (difference <= 3):
    if(prevIdx !== -1 && currIdx !== -1 && (currIdx - prevIdx <= 3)) {
      current.push(curr);
    } else {
      chunks.push(current);
      current = [curr];
    }
  }
  chunks.push(current);
  return chunks;
}

function getDiffNavState() {
  const body = document.getElementById('diffModalBody');
  if(!body) return { prevChunk: null, nextChunk: null, prevIdx: -1, nextIdx: -1, chunks: [] };
  
  const chunks = getDiffChangeChunks();
  if(!chunks.length) return { prevChunk: null, nextChunk: null, prevIdx: -1, nextIdx: -1, chunks: [] };

  const st = body.scrollTop;
  const vh = body.clientHeight;
  const sb = st + vh;
  const vc = st + (vh / 2);
  const isAtTop = st <= 20;
  const isAtBottom = sb >= body.scrollHeight - 20;

  // Determine which chunk the user is currently looking at
  let curIdx = currentDiffChunkIndex;

  if(!isProgrammaticDiffScroll) {
    const firstTop = chunks[0][0].offsetTop;
    // If user is at the very top of document and first chunk hasn't reached visible area:
    if(isAtTop && firstTop > st + vh * 0.4) {
      curIdx = -1;
    } else {
      const lastChunk = chunks[chunks.length - 1];
      const lastBottom = lastChunk[lastChunk.length - 1].offsetTop + lastChunk[lastChunk.length - 1].offsetHeight;
      // If user scrolled past the last chunk:
      if(isAtBottom && lastBottom < st + vh * 0.5) {
        curIdx = chunks.length;
      } else {
        // Find chunk overlapping view center or nearest in viewport
        let foundIdx = -1;
        let minCenterDist = Infinity;

        for(let i = 0; i < chunks.length; i++) {
          const ch = chunks[i];
          const cTop = ch[0].offsetTop;
          const cBottom = ch[ch.length - 1].offsetTop + ch[ch.length - 1].offsetHeight;

          if(vc >= cTop && vc <= cBottom) {
            foundIdx = i;
            break;
          }

          if(cBottom > st + 40 && cTop < sb - 40) {
            const cCenter = (cTop + cBottom) / 2;
            const dist = Math.abs(vc - cCenter);
            if(dist < minCenterDist) {
              minCenterDist = dist;
              foundIdx = i;
            }
          }
        }

        if(foundIdx !== -1) {
          curIdx = foundIdx;
        } else {
          // In a gap between chunks
          let lastAbove = -1;
          for(let i = 0; i < chunks.length; i++) {
            const ch = chunks[i];
            const cBottom = ch[ch.length - 1].offsetTop + ch[ch.length - 1].offsetHeight;
            if(cBottom <= vc) {
              lastAbove = i;
            } else {
              break;
            }
          }
          curIdx = lastAbove;
        }
      }
    }
    currentDiffChunkIndex = curIdx;
  }

  // Calculate target Next and Prev:
  let nextIdx = -1;
  let prevIdx = -1;

  if(curIdx < 0) {
    // Before chunk 0
    nextIdx = 0;
    prevIdx = -1;
  } else if(curIdx >= chunks.length) {
    // Past last chunk
    nextIdx = -1;
    prevIdx = chunks.length - 1;
  } else {
    nextIdx = curIdx + 1 < chunks.length ? curIdx + 1 : -1;
    prevIdx = curIdx - 1 >= 0 ? curIdx - 1 : -1;

    // If currently in a gap between chunks (curIdx was set to lastAbove) during manual scroll:
    if(!isProgrammaticDiffScroll){
      const curChunk = chunks[curIdx];
      const curBottom = curChunk[curChunk.length - 1].offsetTop + curChunk[curChunk.length - 1].offsetHeight;
      if(curBottom < st + 30) {
        prevIdx = curIdx;
        nextIdx = curIdx + 1 < chunks.length ? curIdx + 1 : -1;
      }
    }
  }

  const nextChunk = nextIdx !== -1 ? chunks[nextIdx] : null;
  const prevChunk = prevIdx !== -1 ? chunks[prevIdx] : null;

  return { prevChunk, nextChunk, prevIdx, nextIdx, chunks };
}

function updateDiffNavButtons() {
  const prevBtn = document.getElementById('diffNavPrevBtn');
  const nextBtn = document.getElementById('diffNavNextBtn');
  const navFloat = document.getElementById('diffNavFloat');
  if(!prevBtn || !nextBtn || !navFloat) return;

  const { prevChunk, nextChunk, chunks } = getDiffNavState();
  if(!chunks.length) {
    navFloat.style.display = 'none';
    return;
  }

  if(prevChunk) {
    prevBtn.classList.remove('is-hidden');
  } else {
    prevBtn.classList.add('is-hidden');
  }

  if(nextChunk) {
    nextBtn.classList.remove('is-hidden');
  } else {
    nextBtn.classList.add('is-hidden');
  }

  if(!prevChunk && !nextChunk) {
    navFloat.style.display = 'none';
  } else {
    navFloat.style.display = 'flex';
  }
}

function diffJumpNext() {
  const { nextChunk, nextIdx } = getDiffNavState();
  if(!nextChunk || nextIdx === -1) return;

  const body = document.getElementById('diffModalBody');
  if(!body) return;

  currentDiffChunkIndex = nextIdx;
  isProgrammaticDiffScroll = true;
  clearTimeout(diffScrollTimeout);

  const cTop = nextChunk[0].offsetTop;
  const cBottom = nextChunk[nextChunk.length - 1].offsetTop + nextChunk[nextChunk.length - 1].offsetHeight;
  const cHeight = cBottom - cTop;
  const vh = body.clientHeight;

  if(cHeight > vh * 0.6) {
    body.scrollTo({ top: Math.max(0, cTop - 40), behavior: 'smooth' });
  } else {
    nextChunk[0].scrollIntoView({ behavior: 'smooth', block: 'center' });
  }

  highlightDiffChunk(nextChunk);
  updateDiffNavButtons();

  diffScrollTimeout = setTimeout(() => {
    isProgrammaticDiffScroll = false;
  }, 650);
}

function diffJumpPrev() {
  const { prevChunk, prevIdx } = getDiffNavState();
  if(!prevChunk || prevIdx === -1) return;

  const body = document.getElementById('diffModalBody');
  if(!body) return;

  currentDiffChunkIndex = prevIdx;
  isProgrammaticDiffScroll = true;
  clearTimeout(diffScrollTimeout);

  const cTop = prevChunk[0].offsetTop;
  const cBottom = prevChunk[prevChunk.length - 1].offsetTop + prevChunk[prevChunk.length - 1].offsetHeight;
  const cHeight = cBottom - cTop;
  const vh = body.clientHeight;

  if(cHeight > vh * 0.6) {
    body.scrollTo({ top: Math.max(0, cTop - 40), behavior: 'smooth' });
  } else {
    prevChunk[0].scrollIntoView({ behavior: 'smooth', block: 'center' });
  }

  highlightDiffChunk(prevChunk);
  updateDiffNavButtons();

  diffScrollTimeout = setTimeout(() => {
    isProgrammaticDiffScroll = false;
  }, 650);
}

function highlightDiffChunk(chunk) {
  if(!chunk || !chunk.length) return;
  for(const row of chunk) {
    row.classList.add('target-focus');
    setTimeout(() => row.classList.remove('target-focus'), 1600);
  }
}

async function applyCurrentDiffModal(){
  if(!CURRENT_ACTIVE_DIFF_ID) return;
  const diffId = CURRENT_ACTIVE_DIFF_ID;
  const btn = document.getElementById('diffBtnApply');
  if(btn) btn.disabled = true;
  try {
    const res = await fetch('/api/diff/apply', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ diff_id: diffId })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify(d.message || 'Diff applied successfully');
      if(window.DIFF_STORE && window.DIFF_STORE[diffId]){
        window.DIFF_STORE[diffId].applied = true;
      }
      const actEl = document.getElementById('diffModalActions');
      if(actEl) actEl.style.display = 'none';
      document.querySelectorAll(`.diff-pill-btn[data-diff-id="${diffId}"]`).forEach(p => {
        const tag = p.querySelector('.dp-tag');
        if(tag){
          tag.style.background = '';
          tag.style.color = '';
          tag.innerHTML = '<span lang-en>Applied</span><span lang-fa>اعمال شد</span>';
        }
      });
    } else {
      showNativeNotify(d.error || 'Failed to apply diff');
    }
  } catch(e) {
    showNativeNotify('Error: ' + e);
  } finally {
    if(btn) btn.disabled = false;
  }
}

async function rejectCurrentDiffModal(){
  if(!CURRENT_ACTIVE_DIFF_ID) return;
  const diffId = CURRENT_ACTIVE_DIFF_ID;
  try {
    const res = await fetch('/api/diff/reject', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ diff_id: diffId })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify(d.message || 'Diff discarded');
      if(window.DIFF_STORE && window.DIFF_STORE[diffId]){
        window.DIFF_STORE[diffId].applied = false;
        window.DIFF_STORE[diffId].pending_content = null;
      }
      closeDiffModal();
      document.querySelectorAll(`.diff-pill-btn[data-diff-id="${diffId}"]`).forEach(p => {
        const tag = p.querySelector('.dp-tag');
        if(tag){
          tag.style.background = 'rgba(239,68,68,0.2)';
          tag.style.color = '#ef4444';
          tag.innerHTML = '<span lang-en>Discarded</span><span lang-fa>رد شد</span>';
        }
      });
    } else {
      showNativeNotify(d.error || 'Failed to discard diff');
    }
  } catch(e) {
    showNativeNotify('Error: ' + e);
  }
}

function createDiffPillBtn(filePath, added, removed, diffId){
  const btn = document.createElement('div');
  btn.className = 'diff-pill-btn';
  btn.setAttribute('role', 'button');
  btn.setAttribute('tabindex', '0');
  btn.setAttribute('data-diff-id', diffId);
  btn.setAttribute('data-file-path', filePath);
  const baseName = filePath.split(/[/\\]/).pop() || filePath;
  const isPending = (window.DIFF_STORE && window.DIFF_STORE[diffId] && window.DIFF_STORE[diffId].applied === false);

  function updatePillContent(pending){
    btn.innerHTML = `<span class="dp-icon"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="9" y1="15" x2="15" y2="15"/></svg></span>` +
      `<span class="dp-file" title="${escapeHtml(filePath)}">${escapeHtml(baseName)}</span>` +
      `<span class="dp-stats">` +
        `<span class="dp-add">+${added}</span>` +
        `<span class="dp-rem">-${removed}</span>` +
      `</span>` +
      (pending
        ? `<span class="dp-tag" style="background:rgba(234,179,8,0.2);color:#eab308;font-weight:700;"><span lang-en>Review & Apply</span><span lang-fa>بررسی و اعمال</span></span>`
        : `<span class="dp-tag"><span lang-en>View diff</span><span lang-fa>مشاهده تغییرات</span></span>`);
  }
  updatePillContent(isPending);

  if(!window.DIFF_STORE || !window.DIFF_STORE[diffId]){
    fetch('/api/diff?id=' + encodeURIComponent(diffId)).then(r=>r.ok?r.json():null).then(d=>{
      if(d && d.diff){
        window.DIFF_STORE = window.DIFF_STORE || {};
        window.DIFF_STORE[diffId] = d.diff;
        if(d.diff.applied === false){
          updatePillContent(true);
        }
      }
    }).catch(()=>{});
  }

  btn.onclick = () => openDiffModal(diffId);
  btn.onkeydown = (e) => { if(e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openDiffModal(diffId); } };
  return btn;
}

function computeCombinedDiffLines(oldLines, newLines){
  let prefix = 0;
  const minLen = Math.min(oldLines.length, newLines.length);
  while(prefix < minLen && oldLines[prefix] === newLines[prefix]) prefix++;

  let suffix = 0;
  while(
    suffix < (oldLines.length - prefix) &&
    suffix < (newLines.length - prefix) &&
    oldLines[oldLines.length - 1 - suffix] === newLines[newLines.length - 1 - suffix]
  ){
    suffix++;
  }

  const dlines = [];
  let curOld = 1, curNew = 1;
  let added = 0, removed = 0;

  for(let i = 0; i < prefix; i++){
    dlines.push({ kind: 'normal', old_num: curOld++, new_num: curNew++, text: oldLines[i] });
  }

  const midOld = oldLines.slice(prefix, oldLines.length - suffix);
  const midNew = newLines.slice(prefix, newLines.length - suffix);

  const pushChangeBlock = (dels, adds) => {
    removed += dels.length;
    added += adds.length;
    const pairs = Math.min(dels.length, adds.length);
    for(let i = 0; i < dels.length; i++){
      dlines.push({
        kind: i < pairs ? 'mod-old' : 'del',
        old_num: curOld++,
        new_num: null,
        text: dels[i]
      });
    }
    for(let i = 0; i < adds.length; i++){
      dlines.push({
        kind: i < pairs ? 'mod-new' : 'add',
        old_num: null,
        new_num: curNew++,
        text: adds[i]
      });
    }
  };

  if(midOld.length * midNew.length <= 2500000){
    const m = midOld.length, n = midNew.length;
    const dp = Array.from({ length: m + 1 }, () => new Int32Array(n + 1));
    for(let i = m - 1; i >= 0; i--){
      for(let j = n - 1; j >= 0; j--){
        if(midOld[i] === midNew[j]) dp[i][j] = 1 + dp[i + 1][j + 1];
        else dp[i][j] = Math.max(dp[i + 1][j], dp[i][j + 1]);
      }
    }
    const ops = [];
    let i = 0, j = 0;
    while(i < m && j < n){
      if(midOld[i] === midNew[j]){
        ops.push(['=', midOld[i]]);
        i++; j++;
      } else if(dp[i + 1][j] >= dp[i][j + 1]){
        ops.push(['-', midOld[i++]]);
      } else {
        ops.push(['+', midNew[j++]]);
      }
    }
    while(i < m) ops.push(['-', midOld[i++]]);
    while(j < n) ops.push(['+', midNew[j++]]);

    let idx = 0;
    while(idx < ops.length){
      if(ops[idx][0] === '='){
        dlines.push({ kind: 'normal', old_num: curOld++, new_num: curNew++, text: ops[idx][1] });
        idx++;
      } else {
        const dels = [], adds = [];
        while(idx < ops.length && (ops[idx][0] === '-' || ops[idx][0] === '+')){
          if(ops[idx][0] === '-') dels.push(ops[idx][1]);
          else adds.push(ops[idx][1]);
          idx++;
        }
        pushChangeBlock(dels, adds);
      }
    }
  } else {
    pushChangeBlock(midOld, midNew);
  }

  for(let i = oldLines.length - suffix; i < oldLines.length; i++){
    dlines.push({ kind: 'normal', old_num: curOld++, new_num: curNew++, text: oldLines[i] });
  }

  let scrollTo = 1;
  for(let i = 0; i < dlines.length; i++){
    if(dlines[i].kind !== 'normal'){ scrollTo = i + 1; break; }
  }
  return { lines: dlines, added, removed, scroll_to_line: scrollTo };
}

function mergeFileDiffGroup(group){
  const first = group[0];
  const last = group[group.length - 1];
  const ids = group.map(x => x.diff_id).filter(Boolean);
  const allHaveLines = group.every(x => Array.isArray(x.lines));
  if(allHaveLines){
    const oldLines = first.lines
      .filter(ln => ln.kind === 'normal' || ln.kind === 'del' || ln.kind === 'mod-old')
      .map(ln => ln.text);
    const newLines = last.lines
      .filter(ln => ln.kind === 'normal' || ln.kind === 'add' || ln.kind === 'mod-new')
      .map(ln => ln.text);
    const combined = computeCombinedDiffLines(oldLines, newLines);
    return {
      ...last,
      ...combined,
      diff_id: last.diff_id,
      _merged_diff_ids: ids,
      _merged_computed: true
    };
  }
  return {
    ...last,
    added: group.reduce((sum, x) => sum + (Number(x.added) || 0), 0),
    removed: group.reduce((sum, x) => sum + (Number(x.removed) || 0), 0),
    _merged_diff_ids: ids,
    _merged_computed: false
  };
}

function scrollOpenedCollapseIntoView(collapse){
  requestAnimationFrame(() => {
    const mc = document.getElementById('messages');
    if(!mc || !collapse) return;
    const cRect = mc.getBoundingClientRect();
    const elRect = collapse.getBoundingClientRect();
    if(elRect.bottom > cRect.bottom - 12){
      mc.scrollBy({ top: elRect.bottom - cRect.bottom + 18, behavior: 'smooth' });
    }
  });
}

function renderDiffsComponent(container, diffs){
  if(!container || !diffs) return;
  const list = Array.isArray(diffs) ? diffs : [diffs];
  if(list.length === 0) return;

  // Store individual diffs in window.DIFF_STORE before merging
  window.DIFF_STORE = window.DIFF_STORE || {};
  for(const d of list){
    if(d && d.diff_id) window.DIFF_STORE[d.diff_id] = d;
  }

  // Group by normalized file_path and merge sequential edits into a single cumulative diff
  const groupedMap = new Map();
  for(const d of list){
    if(!d) continue;
    const rawKey = (d.file_path || d.file_name || d.diff_id || '');
    const key = rawKey.replace(/\\/g, '/').toLowerCase();
    if(!key) continue;
    if(!groupedMap.has(key)) groupedMap.set(key, []);
    groupedMap.get(key).push(d);
  }
  const uniqueDiffs = Array.from(groupedMap.values()).map(group =>
    group.length === 1 ? { ...group[0] } : mergeFileDiffGroup(group)
  );
  if(uniqueDiffs.length === 0) return;

  // Store merged diffs in window.DIFF_STORE
  for(const d of uniqueDiffs){
    if(d.diff_id) window.DIFF_STORE[d.diff_id] = d;
  }

  // Prevent duplicate insertion if already rendered
  if(container.querySelector('.diffs-container')){
    return;
  }

  const txtEl = container.querySelector('.txt');

  if(uniqueDiffs.length === 1){
    const d = uniqueDiffs[0];
    const fp = d.file_path || d.file_name;
    let alreadyInTxt = false;
    if(txtEl){
      if(d.diff_id && txtEl.querySelector(`.diff-pill-btn[data-diff-id="${d.diff_id}"]`)){
        alreadyInTxt = true;
      } else if(fp){
        const escapedFp = fp.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
        if(txtEl.querySelector(`.diff-pill-btn[data-file-path="${escapedFp}"]`)){
          alreadyInTxt = true;
        }
      }
    }
    // If it's already rendered inline in .txt, do NOT append a duplicate pill at the bottom
    if(alreadyInTxt) return;

    const wrap = document.createElement('div');
    wrap.className = 'diffs-container';
    wrap.appendChild(createDiffPillBtn(fp || 'file', Number(d.added)||0, Number(d.removed)||0, d.diff_id));
    appendDiffsWrapper(container, wrap);
    return;
  }

  // Multiple diffs: render collapsible accordion containing all modified files
  // If txtEl has any stray inline diff pills, remove them so all diffs are in the accordion
  if(txtEl){
    txtEl.querySelectorAll('.diff-pill-btn').forEach(btn => btn.remove());
  }

  const wrap = document.createElement('div');
  wrap.className = 'diffs-container';

  // Multi-diff collapsible accordion (closed by default)
  const collapse = document.createElement('div');
  collapse.className = 'diff-multi-collapse'; // Closed by default

  let totalAdd = 0;
  let totalRem = 0;
  for(const d of uniqueDiffs){
    totalAdd += (Number(d.added) || 0);
    totalRem += (Number(d.removed) || 0);
  }

  const n = uniqueDiffs.length;
  const header = document.createElement('div');
  header.className = 'diff-collapse-header';
  header.setAttribute('role', 'button');
  header.setAttribute('tabindex', '0');
  header.innerHTML = `
    <span class="diff-collapse-arrow">▶</span>
    <span class="diff-collapse-icon"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15.5 2H8.6c-.4 0-.8.2-1.1.5-.3.3-.5.7-.5 1.1v12.8c0 .4.2.8.5 1.1.3.3.7.5 1.1.5h9.8c.4 0 .8-.2 1.1-.5.3-.3.5-.7.5-1.1V6.5L15.5 2z"/><path d="M3 7.6v12.8c0 .4.2.8.5 1.1.3.3.7.5 1.1.5h9.8"/><polyline points="15 2 15 7 20 7"/></svg></span>
    <span class="diff-collapse-title">
      <span lang-en>Changes in ${n} files</span>
      <span lang-fa>تغییرات در ${n} فایل</span>
    </span>
    <span class="diff-collapse-stats">
      <span class="dp-add">+${totalAdd}</span>
      <span class="dp-rem">-${totalRem}</span>
    </span>
  `;

  const toggle = (e) => {
    e.stopPropagation();
    const isOpen = collapse.classList.toggle('open');
    if(isOpen) scrollOpenedCollapseIntoView(collapse);
  };
  header.onclick = toggle;
  header.onkeydown = (e) => {
    if(e.key === 'Enter' || e.key === ' '){
      e.preventDefault();
      toggle(e);
    }
  };

  const body = document.createElement('div');
  body.className = 'diff-collapse-body';
  for(const d of uniqueDiffs){
    const fp = d.file_path || d.file_name || 'file';
    body.appendChild(createDiffPillBtn(fp, Number(d.added)||0, Number(d.removed)||0, d.diff_id));
  }

  collapse.appendChild(header);
  collapse.appendChild(body);
  wrap.appendChild(collapse);
  appendDiffsWrapper(container, wrap);
}

function ensurePostReplyAttachmentsRow(container){
  let row = container.querySelector(':scope > .post-reply-attachments-row');
  const footer = container.querySelector(':scope > .agent-reply-footer');
  if(!row){
    row = document.createElement('div');
    row.className = 'post-reply-attachments-row';
    if (footer) container.insertBefore(row, footer);
    else container.appendChild(row);
  } else if (footer && row.compareDocumentPosition(footer) & Node.DOCUMENT_POSITION_PRECEDING) {
    container.insertBefore(row, footer);
  }
  return row;
}

function appendDiffsWrapper(container, wrap){
  const row = ensurePostReplyAttachmentsRow(container);
  const exportsEl = row.querySelector(':scope > .exports-container');
  if(exportsEl){
    row.insertBefore(wrap, exportsEl);
  } else {
    row.appendChild(wrap);
  }
}

function appendExportsWrapper(container, wrap){
  const row = ensurePostReplyAttachmentsRow(container);
  row.appendChild(wrap);
}

function truncateExportName(name, maxLen){
  const s = String(name || 'file');
  const limit = maxLen || 26;
  if(s.length <= limit) return s;
  const dotIdx = s.lastIndexOf('.');
  if(dotIdx > 0 && s.length - dotIdx <= 8){
    const ext = s.slice(dotIdx);
    const keep = Math.max(6, limit - ext.length - 1);
    return s.slice(0, keep) + '…' + ext;
  }
  return s.slice(0, limit - 1) + '…';
}

function getExportSingleIconSvg(kind){
  if(kind === 'model3d'){
    return `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/></svg>`;
  }
  if(kind === 'image'){
    return `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg>`;
  }
  if(kind === 'pdf'){
    return `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="#ef4444" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="9" y1="15" x2="15" y2="15"/></svg>`;
  }
  if(kind === 'document'){
    return `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="#3b82f6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="14" y2="17"/></svg>`;
  }
  return `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 17 12 22 22 17"/><polyline points="2 12 12 17 22 12"/></svg>`;
}

function createExportPillBtn(item){
  const btn = document.createElement('div');
  btn.className = 'export-pill-btn';
  btn.setAttribute('role', 'button');
  btn.setAttribute('tabindex', '0');
  const fullPath = item.file_path || item.file_name || 'file';
  const baseName = item.file_name || fullPath.split(/[/\\]/).pop() || fullPath;
  const shortName = truncateExportName(baseName, 26);
  const ext = (item.ext || '').toUpperCase();
  btn.innerHTML =
    `<span class="dp-icon">${getExportSingleIconSvg(item.kind)}</span>` +
    `<span class="dp-file" title="${escapeHtml(fullPath)}">${escapeHtml(shortName)}</span>` +
    (ext ? `<span class="dp-tag" style="font-family:ui-monospace,monospace;">.${escapeHtml(ext.toLowerCase())}</span>` : '') +
    `<span class="dp-tag"><span lang-en>View</span><span lang-fa>مشاهده</span></span>`;
  btn.onclick = () => openExportedFilePreview(item);
  btn.onkeydown = (e) => {
    if(e.key === 'Enter' || e.key === ' '){
      e.preventDefault();
      openExportedFilePreview(item);
    }
  };
  return btn;
}

function renderExportsComponent(container, exportedFiles){
  if(!container || !Array.isArray(exportedFiles) || exportedFiles.length === 0) return;
  if(container.querySelector('.exports-container')) return;

  const seen = new Set();
  const unique = [];
  for(const item of exportedFiles){
    if(!item || !item.file_path) continue;
    const key = String(item.file_path).replace(/\\/g, '/').toLowerCase();
    if(seen.has(key)) continue;
    seen.add(key);
    unique.push(item);
  }
  if(unique.length === 0) return;

  const wrap = document.createElement('div');
  wrap.className = 'exports-container';

  if(unique.length === 1){
    wrap.appendChild(createExportPillBtn(unique[0]));
    appendExportsWrapper(container, wrap);
    return;
  }

  const collapse = document.createElement('div');
  collapse.className = 'diff-multi-collapse export-multi-collapse';
  const n = unique.length;
  const header = document.createElement('div');
  header.className = 'diff-collapse-header';
  header.setAttribute('role', 'button');
  header.setAttribute('tabindex', '0');
  header.innerHTML = `
    <span class="diff-collapse-arrow">▶</span>
    <span class="diff-collapse-icon"><svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M15.5 2H8.6c-.4 0-.8.2-1.1.5-.3.3-.5.7-.5 1.1v12.8c0 .4.2.8.5 1.1.3.3.7.5 1.1.5h9.8c.4 0 .8-.2 1.1-.5.3-.3.5-.7.5-1.1V6.5L15.5 2z"/><path d="M3 7.6v12.8c0 .4.2.8.5 1.1.3.3.7.5 1.1.5h9.8"/><polyline points="15 2 15 7 20 7"/></svg></span>
    <span class="diff-collapse-title">
      <span lang-en>${n} exported files</span>
      <span lang-fa>${n} فایل خروجی</span>
    </span>
  `;
  const toggle = (e) => {
    e.stopPropagation();
    const isOpen = collapse.classList.toggle('open');
    if(isOpen) scrollOpenedCollapseIntoView(collapse);
  };
  header.onclick = toggle;
  header.onkeydown = (e) => {
    if(e.key === 'Enter' || e.key === ' '){
      e.preventDefault();
      toggle(e);
    }
  };

  const body = document.createElement('div');
  body.className = 'diff-collapse-body';
  for(const item of unique){
    body.appendChild(createExportPillBtn(item));
  }

  collapse.appendChild(header);
  collapse.appendChild(body);
  wrap.appendChild(collapse);
  appendExportsWrapper(container, wrap);
}

let CURRENT_EXPORTED_MODAL_ITEM = null;
let ACTIVE_3D_CLEANUP = null;

async function revealPathInExplorer(filePath){
  if(!filePath) return;
  try{
    const r = await fetch('/api/open_file_in_explorer', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path: filePath })
    });
    const d = await r.json().catch(() => ({}));
    if(!d.ok){
      showNativeNotify(d.error || 'Could not open Explorer');
    }
  }catch(e){
    showNativeNotify('Error opening Explorer');
  }
}

function revealCurrentExportedFile(){
  if(CURRENT_EXPORTED_MODAL_ITEM && CURRENT_EXPORTED_MODAL_ITEM.file_path){
    revealPathInExplorer(CURRENT_EXPORTED_MODAL_ITEM.file_path);
  }
}

document.addEventListener('keydown', (e) => {
  if((e.ctrlKey || e.metaKey) && (e.key === 's' || e.key === 'S' || e.key === 'p' || e.key === 'P')){
    const ov = document.getElementById('exportedFileModalOverlay');
    if(ov && ov.classList.contains('open') && CURRENT_EXPORTED_MODAL_ITEM && (CURRENT_EXPORTED_MODAL_ITEM.kind === 'pdf' || (CURRENT_EXPORTED_MODAL_ITEM.ext || '').toLowerCase() === 'pdf')){
      e.preventDefault();
      e.stopPropagation();
    }
  }
}, true);

function closeExportedFileModal(){
  if(typeof ACTIVE_3D_CLEANUP === 'function'){
    try{ ACTIVE_3D_CLEANUP(); }catch(_){}
    ACTIVE_3D_CLEANUP = null;
  }
  const ov = document.getElementById('exportedFileModalOverlay');
  if(ov) ov.classList.remove('open');
  const body = document.getElementById('exportedFileModalBody');
  if(body) body.innerHTML = '';
  CURRENT_EXPORTED_MODAL_ITEM = null;
}

function renderUnpreviewableExportCard(body, item, customEn, customFa){
  const msgEn = customEn || 'This file type cannot be opened';
  const msgFa = customFa || 'این نوع فایل قابل باز شدن نیست';
  body.innerHTML = `
    <div class="exported-unpreviewable">
      <div class="exported-unpreviewable-icon">${getExportSingleIconSvg(item.kind)}</div>
      <div class="exported-unpreviewable-title">
        <span lang-en>${escapeHtml(msgEn)}</span>
        <span lang-fa>${escapeHtml(msgFa)}</span>
      </div>
      <div class="exported-unpreviewable-path">${escapeHtml(item.file_path || item.file_name || '')}</div>
    </div>
  `;
}

function showMissingExportToast(){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  showToast(isFa ? 'این فایل حذف یا جابه‌جا شده است' : 'This file has been deleted or moved');
}

async function openExportedFilePreview(item){
  if(!item) return;
  if(item.missing){
    showMissingExportToast();
    return;
  }
  if(item.kind === 'image'){
    const rawUrl = '/api/exported_file/raw?id=' + encodeURIComponent(item.id || '') + '&path=' + encodeURIComponent(item.file_path || '');
    const title = item.file_name || (item.file_path || '').split(/[/\\]/).pop() || 'Image';
    openImageLightbox(encodeURIComponent(rawUrl), encodeURIComponent(title), item.file_path || '');
    const imgEl = document.getElementById('imageLightboxImg');
    if(imgEl){
      imgEl.onload = () => {
        imgEl.onload = null;
        imgEl.onerror = null;
      };
      imgEl.onerror = () => {
        imgEl.onload = null;
        imgEl.onerror = null;
        item.missing = true;
        closeImageLightbox();
        showMissingExportToast();
      };
    }
    return;
  }

  if(typeof ACTIVE_3D_CLEANUP === 'function'){
    try{ ACTIVE_3D_CLEANUP(); }catch(_){}
    ACTIVE_3D_CLEANUP = null;
  }

  CURRENT_EXPORTED_MODAL_ITEM = item;
  const ov = document.getElementById('exportedFileModalOverlay');
  const iconEl = document.getElementById('exportedFileModalIcon');
  const titleEl = document.getElementById('exportedFileModalTitle');
  const badgeEl = document.getElementById('exportedFileModalBadge');
  const body = document.getElementById('exportedFileModalBody');
  if(!ov || !body) return;

  const fileName = item.file_name || (item.file_path || '').split(/[/\\]/).pop() || 'File';
  const ext = (item.ext || '').toLowerCase();
  if(iconEl) iconEl.innerHTML = getExportSingleIconSvg(item.kind);
  if(titleEl){
    titleEl.textContent = fileName;
    titleEl.title = item.file_path || fileName;
  }
  if(badgeEl) badgeEl.textContent = ext ? ('.' + ext) : '';

  if(item.kind === 'pdf' || ext === 'pdf'){
    const rawUrl = '/api/exported_file/raw?id=' + encodeURIComponent(item.id || '') + '&path=' + encodeURIComponent(item.file_path || '') + '#toolbar=0&navpanes=0&scrollbar=1';
    body.innerHTML = `<iframe src="${escapeHtml(rawUrl)}" title="${escapeHtml(fileName)}" style="width:100%;height:72vh;display:block;border:none;border-radius:0;background:#fff;"></iframe>`;
    ov.classList.add('open');
    return;
  }

  const previewable3d = item.kind === 'model3d' && ['glb', 'gltf', 'obj', 'stl', 'ply'].includes(ext);
  if(!previewable3d){
    renderUnpreviewableExportCard(body, item);
    ov.classList.add('open');
    return;
  }

  body.innerHTML = `<div class="exported-unpreviewable"><div class="exported-unpreviewable-title"><span lang-en>Loading 3D model…</span><span lang-fa>در حال بارگذاری مدل سه‌بعدی…</span></div></div>`;
  ov.classList.add('open');

  try{
    const url = '/api/exported_file/mesh?id=' + encodeURIComponent(item.id || '') + '&path=' + encodeURIComponent(item.file_path || '');
    const r = await fetch(url);
    const data = await r.json();
    if(!CURRENT_EXPORTED_MODAL_ITEM || CURRENT_EXPORTED_MODAL_ITEM.file_path !== item.file_path) return;
    if(data && !data.ok && data.error === 'File not found'){
      item.missing = true;
      closeExportedFileModal();
      showMissingExportToast();
      return;
    }
    if(!data || !data.ok || !Array.isArray(data.positions) || data.positions.length === 0){
      renderUnpreviewableExportCard(body, item, data && data.error ? data.error : undefined);
      return;
    }
    mountWebGL3DViewer(body, data);
  }catch(e){
    if(CURRENT_EXPORTED_MODAL_ITEM && CURRENT_EXPORTED_MODAL_ITEM.file_path === item.file_path){
      renderUnpreviewableExportCard(body, item);
    }
  }
}

function mountWebGL3DViewer(body, mesh){
  const triCount = mesh.triangles || Math.floor(mesh.positions.length / 9);
  body.innerHTML = `
    <div class="exported-3d-stage">
      <canvas id="exported3dCanvas"></canvas>
      <div class="exported-3d-hud">
        <span class="exported-3d-hud-pill">
          <span lang-en>Drag to orbit • Scroll to zoom (${triCount.toLocaleString()} tris)</span>
          <span lang-fa>با ماوس بچرخانید • اسکرول برای زوم (${triCount.toLocaleString()} مثلث)</span>
        </span>
        <button type="button" class="exported-3d-reset-btn" id="exported3dResetBtn">
          <span lang-en>Reset View</span><span lang-fa>بازنشانی زاویه</span>
        </button>
      </div>
    </div>
  `;
  const canvas = document.getElementById('exported3dCanvas');
  const stage = body.querySelector('.exported-3d-stage');
  if(!canvas || !stage) return;

  const gl = canvas.getContext('webgl', { antialias: true, alpha: true });
  if(!gl){
    renderUnpreviewableExportCard(body, CURRENT_EXPORTED_MODAL_ITEM || {}, 'WebGL is unavailable in this view');
    return;
  }

  const vsSrc = `
    attribute vec3 aPos;
    attribute vec3 aNorm;
    uniform mat4 uMvp;
    varying vec3 vNorm;
    varying vec3 vPos;
    void main(){
      gl_Position = uMvp * vec4(aPos, 1.0);
      vNorm = aNorm;
      vPos = aPos;
    }
  `;
  const fsSrc = `
    precision mediump float;
    varying vec3 vNorm;
    varying vec3 vPos;
    uniform float uIsGrid;
    void main(){
      if(uIsGrid > 0.5){
        gl_FragColor = vec4(0.45, 0.55, 0.68, 0.28);
        return;
      }
      vec3 n = normalize(vNorm);
      vec3 l1 = normalize(vec3(0.6, 0.9, 0.7));
      vec3 l2 = normalize(vec3(-0.7, -0.3, -0.5));
      float d1 = max(dot(n, l1), 0.0);
      float d2 = max(dot(n, l2), 0.0);
      float hemi = 0.5 + 0.5 * n.y;
      vec3 base = vec3(0.74, 0.80, 0.88);
      vec3 col = base * (0.28 + 0.22 * hemi + 0.68 * d1 + 0.24 * d2);
      gl_FragColor = vec4(col, 1.0);
    }
  `;

  function compileShader(type, src){
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    return s;
  }
  const prog = gl.createProgram();
  gl.attachShader(prog, compileShader(gl.VERTEX_SHADER, vsSrc));
  gl.attachShader(prog, compileShader(gl.FRAGMENT_SHADER, fsSrc));
  gl.linkProgram(prog);
  gl.useProgram(prog);

  const posBuf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, posBuf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(mesh.positions), gl.STATIC_DRAW);

  const normBuf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, normBuf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(mesh.normals), gl.STATIC_DRAW);

  // Build simple studio floor grid at y = -1.1
  const gridVerts = [];
  const gStep = 0.4;
  const gHalf = 2.0;
  const gy = -1.1;
  for(let i = -5; i <= 5; i++){
    const c = i * gStep;
    gridVerts.push(-gHalf, gy, c, gHalf, gy, c);
    gridVerts.push(c, gy, -gHalf, c, gy, gHalf);
  }
  const gridBuf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, gridBuf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(gridVerts), gl.STATIC_DRAW);

  const aPos = gl.getAttribLocation(prog, 'aPos');
  const aNorm = gl.getAttribLocation(prog, 'aNorm');
  const uMvp = gl.getUniformLocation(prog, 'uMvp');
  const uIsGrid = gl.getUniformLocation(prog, 'uIsGrid');

  let yaw = 0.65;
  let pitch = 0.42;
  let dist = 3.2;
  let dragging = false;
  let lastX = 0;
  let lastY = 0;
  let rafId = 0;

  function mat4Persp(fov, aspect, near, far){
    const f = 1.0 / Math.tan(fov * 0.5);
    const nf = 1.0 / (near - far);
    return [
      f / aspect, 0, 0, 0,
      0, f, 0, 0,
      0, 0, (far + near) * nf, -1,
      0, 0, (2 * far * near) * nf, 0
    ];
  }
  function mat4LookAt(eye, center, up){
    let zx = eye[0] - center[0], zy = eye[1] - center[1], zz = eye[2] - center[2];
    let len = Math.hypot(zx, zy, zz) || 1;
    zx /= len; zy /= len; zz /= len;
    let xx = up[1] * zz - up[2] * zy;
    let xy = up[2] * zx - up[0] * zz;
    let xz = up[0] * zy - up[1] * zx;
    len = Math.hypot(xx, xy, xz) || 1;
    xx /= len; xy /= len; xz /= len;
    const yx = zy * xz - zz * xy;
    const yy = zz * xx - zx * xz;
    const yz = zx * xy - zy * xx;
    return [
      xx, yx, zx, 0,
      xy, yy, zy, 0,
      xz, yz, zz, 0,
      -(xx * eye[0] + xy * eye[1] + xz * eye[2]),
      -(yx * eye[0] + yy * eye[1] + yz * eye[2]),
      -(zx * eye[0] + zy * eye[1] + zz * eye[2]),
      1
    ];
  }
  function mat4Mul(a, b){
    const out = new Float32Array(16);
    for(let c = 0; c < 4; c++){
      for(let r = 0; r < 4; r++){
        out[c * 4 + r] =
          a[r] * b[c * 4] +
          a[4 + r] * b[c * 4 + 1] +
          a[8 + r] * b[c * 4 + 2] +
          a[12 + r] * b[c * 4 + 3];
      }
    }
    return out;
  }

  function render(){
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(1, Math.floor(stage.clientWidth * dpr));
    const h = Math.max(1, Math.floor(stage.clientHeight * dpr));
    if(canvas.width !== w || canvas.height !== h){
      canvas.width = w;
      canvas.height = h;
    }
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);

    const cp = Math.cos(pitch);
    const eye = [
      dist * cp * Math.sin(yaw),
      dist * Math.sin(pitch),
      dist * cp * Math.cos(yaw)
    ];
    const proj = mat4Persp(Math.PI / 4, w / h, 0.05, 50.0);
    const view = mat4LookAt(eye, [0, 0, 0], [0, 1, 0]);
    const mvp = mat4Mul(proj, view);
    gl.uniformMatrix4fv(uMvp, false, mvp);

    // Draw floor grid
    gl.uniform1f(uIsGrid, 1.0);
    gl.bindBuffer(gl.ARRAY_BUFFER, gridBuf);
    gl.enableVertexAttribArray(aPos);
    gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 0, 0);
    if(aNorm >= 0) gl.disableVertexAttribArray(aNorm);
    gl.drawArrays(gl.LINES, 0, gridVerts.length / 3);

    // Draw model
    gl.uniform1f(uIsGrid, 0.0);
    gl.bindBuffer(gl.ARRAY_BUFFER, posBuf);
    gl.enableVertexAttribArray(aPos);
    gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 0, 0);
    if(aNorm >= 0){
      gl.bindBuffer(gl.ARRAY_BUFFER, normBuf);
      gl.enableVertexAttribArray(aNorm);
      gl.vertexAttribPointer(aNorm, 3, gl.FLOAT, false, 0, 0);
    }
    gl.drawArrays(gl.TRIANGLES, 0, mesh.positions.length / 3);
  }

  function scheduleRender(){
    if(!rafId){
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        render();
      });
    }
  }

  const onDown = (e) => { dragging = true; lastX = e.clientX; lastY = e.clientY; };
  const onMove = (e) => {
    if(!dragging) return;
    const dx = e.clientX - lastX;
    const dy = e.clientY - lastY;
    lastX = e.clientX;
    lastY = e.clientY;
    yaw -= dx * 0.01;
    pitch = Math.max(-1.48, Math.min(1.48, pitch + dy * 0.01));
    scheduleRender();
  };
  const onUp = () => { dragging = false; };
  const onWheel = (e) => {
    e.preventDefault();
    dist = Math.max(1.2, Math.min(12.0, dist * (e.deltaY > 0 ? 1.08 : 0.92)));
    scheduleRender();
  };
  const onReset = () => { yaw = 0.65; pitch = 0.42; dist = 3.2; scheduleRender(); };

  stage.addEventListener('mousedown', onDown);
  window.addEventListener('mousemove', onMove);
  window.addEventListener('mouseup', onUp);
  stage.addEventListener('wheel', onWheel, { passive: false });
  const resetBtn = document.getElementById('exported3dResetBtn');
  if(resetBtn) resetBtn.addEventListener('click', onReset);

  ACTIVE_3D_CLEANUP = () => {
    if(rafId) cancelAnimationFrame(rafId);
    stage.removeEventListener('mousedown', onDown);
    window.removeEventListener('mousemove', onMove);
    window.removeEventListener('mouseup', onUp);
    stage.removeEventListener('wheel', onWheel);
  };

  render();
}

let confirmResolver=null;
function showConfirmDialog(msgEn,msgFa,showRevert){
  return new Promise(resolve=>{
    confirmResolver=resolve;
    const ov=document.getElementById('confirmOverlay');
    const msgEl=document.getElementById('confirmMsg');
    if(!ov||!msgEl){resolve({confirmed:true, revertFiles:Boolean(showRevert)});return;}
    msgEl.innerHTML='<span lang-en>'+escapeHtml(msgEn)+'</span><span lang-fa>'+escapeHtml(msgFa)+'</span>';
    const optRow=document.getElementById('confirmOptionRevertFiles');
    const chk=document.getElementById('confirmRevertFilesChk');
    const canRevert=Boolean(showRevert);
    if(optRow){
      optRow.style.display=canRevert?'flex':'none';
    }
    if(chk)chk.checked=canRevert;
    ov.classList.add('open');
  });
}
function confirmClose(result){
  const ov=document.getElementById('confirmOverlay');
  if(ov)ov.classList.remove('open');
  if(confirmResolver){
    const optRow=document.getElementById('confirmOptionRevertFiles');
    const isVisible=optRow?(optRow.style.display!=='none'):false;
    const chk=document.getElementById('confirmRevertFilesChk');
    const revertFiles=isVisible?(chk?chk.checked:true):false;
    if(result){
      confirmResolver({confirmed:true, revertFiles:revertFiles});
    }else{
      confirmResolver(null);
    }
    confirmResolver=null;
  }
}
document.addEventListener('keydown',function(e){
  const termOv=document.getElementById('terminalModalOverlay');
  if(termOv&&termOv.classList.contains('open')){
    if(e.key==='Escape'){e.preventDefault();closeTerminalDrawer();return;}
  }
  const fsWarnOv=document.getElementById('forceSemanticWarnOverlay');
  if(fsWarnOv&&fsWarnOv.classList.contains('open')){
    if(e.key==='Escape'){e.preventDefault();closeForceSemanticWarn(false);return;}
  }
  const mindOv=document.getElementById('mindModalOverlay');
  if(mindOv&&mindOv.classList.contains('open')){
    if(e.key==='Escape'){e.preventDefault();closeMindDrawer();return;}
  }
  const diffOv=document.getElementById('diffModalOverlay');
  if(diffOv&&diffOv.classList.contains('open')){
    if(e.key==='Escape'){e.preventDefault();closeDiffModal();return;}
  }
  const ov=document.getElementById('confirmOverlay');
  if(ov&&ov.classList.contains('open')){
    if(e.key==='Escape'){e.preventDefault();confirmClose(false);}
    else if(e.key==='Enter'){e.preventDefault();confirmClose(true);}
  }
});

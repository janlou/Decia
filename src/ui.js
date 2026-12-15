window.redirected = true;
window.DIFF_STORE = window.DIFF_STORE || {};

let CURRENT_ACTIVE_DIFF_ID = null;

async function openDiffModal(diffId){
  let diff = window.DIFF_STORE ? window.DIFF_STORE[diffId] : null;
  if(!diff){
    try {
      const r = await fetch('/api/diff?id=' + encodeURIComponent(diffId));
      const d = await r.json();
      if(d.ok && d.diff){
        diff = d.diff;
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
  let html = '';
  for(let i = 0; i < lines.length; i++){
    const ln = lines[i];
    const oldNum = ln.old_num !== null && ln.old_num !== undefined ? ln.old_num : '';
    const newNum = ln.new_num !== null && ln.new_num !== undefined ? ln.new_num : '';
    let sign = ' ';
    if(ln.kind === 'mod-old') sign = '-';
    else if(ln.kind === 'del') sign = '-';
    else if(ln.kind === 'mod-new') sign = '+';
    else if(ln.kind === 'add') sign = '+';

    const codeHtml = diffLang ? highlightCodeHtml(ln.text, diffLang, false) : escapeHtml(ln.text);
    html += `<div class="diff-row ${ln.kind}" id="diff-row-${i + 1}">` +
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
    collapse.classList.toggle('open');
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
  if(!row){
    row = document.createElement('div');
    row.className = 'post-reply-attachments-row';
    container.appendChild(row);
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
    collapse.classList.toggle('open');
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

/* ========================================================
   FILE & IMAGE ATTACHMENTS & LIGHTBOX SYSTEM
   ======================================================== */
let PENDING_ATTACHMENTS = [];
let CURRENT_LIGHTBOX_URL = '';

function formatFileSize(bytes){
  if(!bytes || bytes <= 0) return '0 B';
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return (bytes / Math.pow(k, i)).toFixed(i ? 1 : 0) + ' ' + sizes[i];
}

function triggerFileAttach(){
  if(SESS_IS_ARCHIVED){ showArchiveToast(); return; }
  const fi = document.getElementById('fileAttachInput');
  if(fi){
    fi.value = '';
    fi.click();
  }
}

const ATTACHMENT_BLACKLIST_EXTS = new Set([
  'lnk', 'ink', 'url',
  'exe', 'dll', 'sys', 'msi', 'com', 'scr', 'bin',
  'iso', 'img', 'vhd', 'vhdx', 'cab',
  'tmp', 'swp', 'crdownload', 'part'
]);

function isBlacklistedAttachment(filename){
  if(!filename || typeof filename !== 'string') return false;
  const parts = filename.trim().split('.');
  if(parts.length < 2) return false;
  const ext = parts.pop().toLowerCase();
  return ATTACHMENT_BLACKLIST_EXTS.has(ext);
}

function handleFileAttach(e){
  const files = e.target.files;
  if(files && files.length > 0){
    addFilesToAttachments(Array.from(files));
  }
  try {
    e.target.value = '';
  } catch(err) {}
}

const MAX_PENDING_ATTACHMENTS = 10;

async function compressImageDataUrlIfNeeded(dataUrl, mimeType, rawSize){
  if(!dataUrl || (mimeType && (mimeType.includes('svg') || mimeType.includes('gif')))) return dataUrl;
  return new Promise(resolve => {
    const img = new Image();
    img.onload = () => {
      try {
        const maxDim = 1568;
        let w = img.naturalWidth || img.width;
        let h = img.naturalHeight || img.height;
        const needsResize = w > maxDim || h > maxDim;
        const needsShrink = (rawSize || 0) > 1200 * 1024;
        if(!needsResize && !needsShrink){
          resolve(dataUrl);
          return;
        }
        if(needsResize){
          if(w >= h){ h = Math.round(h * (maxDim / w)); w = maxDim; }
          else { w = Math.round(w * (maxDim / h)); h = maxDim; }
        }
        const cvs = document.createElement('canvas');
        cvs.width = Math.max(1, w);
        cvs.height = Math.max(1, h);
        const ctx = cvs.getContext('2d');
        if(!ctx){ resolve(dataUrl); return; }
        ctx.drawImage(img, 0, 0, cvs.width, cvs.height);
        const out = cvs.toDataURL('image/jpeg', 0.85);
        resolve((out && out.length < dataUrl.length) ? out : dataUrl);
      } catch(_) {
        resolve(dataUrl);
      }
    };
    img.onerror = () => resolve(dataUrl);
    img.src = dataUrl;
  });
}

async function addFilesToAttachments(fileList){
  if(!fileList || !fileList.length) return;

  const validFiles = [];
  const rejectedFiles = [];

  for(const file of fileList){
    const fname = (file && file.name) ? file.name : '';
    if(isBlacklistedAttachment(fname)){
      rejectedFiles.push(fname);
    } else {
      validFiles.push(file);
    }
  }

  if(rejectedFiles.length > 0){
    const msg = tUi('Shortcut or restricted file formats cannot be attached: {files}', { files: rejectedFiles.join(', ') });
    showNativeNotify(msg);
  }

  if(!validFiles.length) return;

  const remainingSlots = Math.max(0, MAX_PENDING_ATTACHMENTS - PENDING_ATTACHMENTS.length);
  if(remainingSlots === 0){
    showNativeNotify(tUi('Maximum 10 attachments allowed per message'));
    return;
  }
  const filesToAdd = validFiles.slice(0, remainingSlots);
  if(validFiles.length > remainingSlots){
    showNativeNotify(tUi('Maximum 10 attachments allowed per message'));
  }

  for(const file of filesToAdd){
    const isImg = (file.type && file.type.startsWith('image/')) || /\.(png|jpe?g|webp|gif|bmp|svg)$/i.test(file.name);
    if(isImg){
      const rawDataUrl = await new Promise(resolve => {
        const reader = new FileReader();
        reader.onload = e => resolve(e.target.result);
        reader.onerror = () => resolve(null);
        reader.readAsDataURL(file);
      });
      if(rawDataUrl){
        const dataUrl = await compressImageDataUrlIfNeeded(rawDataUrl, file.type || 'image/png', file.size);
        PENDING_ATTACHMENTS.push({
          name: file.name,
          mime_type: file.type || 'image/png',
          size: file.size,
          lines: null,
          data_url: dataUrl,
          content: null
        });
      }
    } else {
      const text = await new Promise(resolve => {
        const reader = new FileReader();
        reader.onload = e => resolve(e.target.result);
        reader.onerror = () => resolve(null);
        reader.readAsText(file);
      });
      if(text !== null){
        const lines = text.split('\n').length;
        PENDING_ATTACHMENTS.push({
          name: file.name,
          mime_type: file.type || 'text/plain',
          size: file.size,
          lines: lines,
          data_url: null,
          content: text
        });
      }
    }
  }
  renderAttachmentsTray();
}

function removeAttachment(idx){
  if(idx >= 0 && idx < PENDING_ATTACHMENTS.length){
    if(typeof railTipHide === 'function') railTipHide();
    PENDING_ATTACHMENTS.splice(idx, 1);
    renderAttachmentsTray();
  }
}

function attRefTipShow(idx, e){
  const att = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS[idx];
  if(!att || !att.reference) return;
  const tip = document.getElementById('railTip');
  if(!tip) return;
  tip.textContent = att.reference;
  tip.classList.add('show');
  if(typeof railTipMove === 'function') railTipMove(e);
}

let CURRENT_ATT_REF_IDX = -1;

function openAttRefModal(idx){
  const att = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS[idx];
  if(!att) return;
  CURRENT_ATT_REF_IDX = idx;
  const ov = document.getElementById('attRefModalOverlay');
  const prev = document.getElementById('attRefPreview');
  const inp = document.getElementById('attRefInput');
  const btn = document.getElementById('attRefConfirmBtn');
  const cancelBtn = document.getElementById('attRefCancelBtn');
  if(!ov || !prev || !inp) return;

  const isImg = (att.mime_type && att.mime_type.startsWith('image/')) || Boolean(att.data_url);
  const ext = (att.name && att.name.includes('.')) ? att.name.split('.').pop().toUpperCase() : (isImg ? 'IMG' : 'FILE');
  const fileInfo = getFileTypeInfo(att.name || '');
  const thumbHtml = (isImg && att.data_url)
    ? `<img src="${att.data_url}" class="att-ref-thumb" alt="${escapeHtml(att.name)}" />`
    : `<div class="att-ref-ico">${fileInfo.iconSvg || escapeHtml(ext)}</div>`;

  prev.innerHTML = `${thumbHtml}<div class="att-ref-meta"><span class="att-ref-name" title="${escapeHtml(att.name)}">${escapeHtml(att.name)}</span><span class="att-ref-fmt">${escapeHtml(ext)}</span></div>`;
  inp.value = att.reference || '';
  inp.placeholder = tUi('Short reference label (optional)…');
  if(cancelBtn){
    cancelBtn.textContent = tUi('Cancel');
  }
  if(btn){
    const isEdit = Boolean(att.reference);
    btn.textContent = isEdit ? tUi('Save') : tUi('Add');
  }
  ov.classList.add('open');
  setTimeout(() => { inp.focus(); inp.select(); }, 40);
}

function closeAttRefModal(){
  const ov = document.getElementById('attRefModalOverlay');
  if(ov) ov.classList.remove('open');
  CURRENT_ATT_REF_IDX = -1;
}

function saveAttRefModal(){
  const idx = CURRENT_ATT_REF_IDX;
  const att = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS[idx];
  const inp = document.getElementById('attRefInput');
  if(att && inp){
    const val = inp.value.trim().slice(0, 32);
    if(val){
      att.reference = val;
    } else {
      delete att.reference;
    }
    renderAttachmentsTray();
  }
  closeAttRefModal();
}

function onAttachmentContextMenu(e, idx){
  e.preventDefault();
  e.stopPropagation();
  const att = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS[idx];
  if(!att || typeof showDeciaContextMenu !== 'function') return;
  const hasRef = Boolean(att.reference && att.reference.trim());
  const items = [];
  if(!hasRef){
    items.push({
      label: tUi('Add reference'),
      icon: '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z"/><line x1="7" y1="7" x2="7.01" y2="7"/></svg>',
      action: () => openAttRefModal(idx)
    });
  } else {
    items.push({
      label: tUi('Edit reference'),
      icon: '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>',
      action: () => openAttRefModal(idx)
    });
    items.push({
      label: tUi('Remove reference'),
      icon: animDeleteIconSvg(14),
      action: () => {
        delete att.reference;
        renderAttachmentsTray();
      }
    });
  }
  showDeciaContextMenu(items, e.clientX, e.clientY);
}

let _attTrayPrevRects = new Map();
let _attTrayResizeInit = false;

function captureAttChipRects(tray){
  const m = new Map();
  if(!tray) return m;
  tray.querySelectorAll('.attach-chip').forEach(el => {
    m.set(el.dataset.idx, el.getBoundingClientRect());
  });
  return m;
}

function animateAttChipReflow(tray, oldRects){
  if(!tray || !oldRects || oldRects.size === 0) return;
  if((typeof reducedMotionEnabled !== 'undefined' && reducedMotionEnabled) || document.documentElement.hasAttribute('data-reduced-motion')){
    return;
  }
  const chips = tray.querySelectorAll('.attach-chip');
  chips.forEach(el => {
    const prev = oldRects.get(el.dataset.idx);
    if(!prev) return;
    const next = el.getBoundingClientRect();
    const dx = prev.left - next.left;
    const dy = prev.top - next.top;
    if(Math.abs(dx) > 1 || Math.abs(dy) > 1){
      el.style.transition = 'none';
      el.style.transform = `translate(${dx}px, ${dy}px)`;
      el.getBoundingClientRect();
      el.style.transition = 'transform .22s cubic-bezier(0.22,1,0.36,1), border-color .15s ease, background .15s ease';
      el.style.transform = '';
    }
  });
}

function initAttTrayResizeObserver(tray){
  if(_attTrayResizeInit || !tray || typeof ResizeObserver === 'undefined') return;
  _attTrayResizeInit = true;
  const ro = new ResizeObserver(() => {
    if(tray.style.display === 'none') return;
    animateAttChipReflow(tray, _attTrayPrevRects);
    _attTrayPrevRects = captureAttChipRects(tray);
  });
  ro.observe(tray);
}

function renderAttachmentsTray(){
  const tray = document.getElementById('attachPreviewTray');
  if(!tray) return;
  initAttTrayResizeObserver(tray);
  if(!PENDING_ATTACHMENTS || PENDING_ATTACHMENTS.length === 0){
    tray.style.display = 'none';
    tray.innerHTML = '';
    _attTrayPrevRects.clear();
    return;
  }
  const prevRects = captureAttChipRects(tray);
  tray.style.display = 'flex';
  tray.innerHTML = PENDING_ATTACHMENTS.slice(0, MAX_PENDING_ATTACHMENTS).map((att, idx) => {
    const isImg = (att.mime_type && att.mime_type.startsWith('image/')) || Boolean(att.data_url);
    const hasRef = Boolean(att.reference && att.reference.trim());
    const refDot = hasRef ? '<span class="attach-chip-ref-dot"></span>' : '';
    const hoverAttrs = hasRef
      ? `onmouseenter="attRefTipShow(${idx},event)" onmousemove="railTipMove(event)" onmouseleave="railTipHide()"`
      : '';
    const innerHtml = (isImg && att.data_url)
      ? `<img src="${att.data_url}" draggable="false" class="attach-chip-thumb" onclick="openImageLightbox('${encodeURIComponent(att.data_url)}', '${encodeURIComponent(att.name)}')" alt="${escapeHtml(att.name)}" />`
      : `<div class="attach-chip-icon" draggable="false" title="${escapeHtml(att.name)}">${(getFileTypeInfo(att.name).iconSvg) || escapeHtml((att.name.split('.').pop().slice(0, 4) || 'FILE').toUpperCase())}<span class="attach-chip-file-name">${escapeHtml(att.name)}</span></div>`;
    return `<div class="attach-chip${hasRef ? ' has-ref' : ''}" draggable="false" data-idx="${idx}" oncontextmenu="onAttachmentContextMenu(event,${idx})" ${hoverAttrs}>
      ${innerHtml}
      ${refDot}
      <button type="button" class="attach-chip-remove" onclick="event.stopPropagation();removeAttachment(${idx})" title="${escapeHtml(tUi('Remove'))}">✕</button>
    </div>`;
  }).join('');
  animateAttChipReflow(tray, prevRects);
  _attTrayPrevRects = captureAttChipRects(tray);
}

let CURRENT_LIGHTBOX_EXPLORER_PATH = '';
function openImageLightbox(dataUrl, title, explorerPath){
  const decodedUrl = decodeURIComponent(dataUrl);
  const decodedTitle = title ? decodeURIComponent(title) : 'Image Preview';
  CURRENT_LIGHTBOX_URL = decodedUrl;
  CURRENT_LIGHTBOX_EXPLORER_PATH = explorerPath || '';
  const overlay = document.getElementById('imageLightboxOverlay');
  const img = document.getElementById('imageLightboxImg');
  const t = document.getElementById('imageLightboxTitle');
  const expBtn = document.getElementById('imageLightboxExplorerBtn');
  if(img){
    img.onload = null;
    img.onerror = null;
    img.src = decodedUrl;
  }
  if(t) t.textContent = decodedTitle;
  if(expBtn) expBtn.style.display = CURRENT_LIGHTBOX_EXPLORER_PATH ? 'inline-flex' : 'none';
  if(overlay) overlay.classList.add('open');
}

function revealCurrentLightboxFile(){
  if(CURRENT_LIGHTBOX_EXPLORER_PATH){
    revealPathInExplorer(CURRENT_LIGHTBOX_EXPLORER_PATH);
  }
}

function closeImageLightbox(){
  const overlay = document.getElementById('imageLightboxOverlay');
  if(overlay) overlay.classList.remove('open');
  const img = document.getElementById('imageLightboxImg');
  if(img){
    img.onload = null;
    img.onerror = null;
    img.removeAttribute('src');
  }
  const expBtn = document.getElementById('imageLightboxExplorerBtn');
  if(expBtn) expBtn.style.display = 'none';
  CURRENT_LIGHTBOX_URL = '';
  CURRENT_LIGHTBOX_EXPLORER_PATH = '';
}

function downloadLightboxImage(){
  if(!CURRENT_LIGHTBOX_URL) return;
  const filename = (document.getElementById('imageLightboxTitle')?.textContent || 'image').trim();
  const a = document.createElement('a');
  a.href = CURRENT_LIGHTBOX_URL;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  showToast(isFa ? `فایل در پوشه Downloads ذخیره شد: ${filename}` : `Saved to Downloads folder: ${filename}`);
}

document.addEventListener('keydown', e => {
  if(e.key === 'Escape'){
    const lb = document.getElementById('imageLightboxOverlay');
    if(lb && lb.classList.contains('open')){
      closeImageLightbox();
      e.stopPropagation();
    }
  }
});

/* ========================================================
   AUTOMATIONS & RECURRING LOOPS MANAGER
   ======================================================== */
window.AUTOMATION_STATE = {
  automations: [],
  lastSeenEventTs: 0
};

function toggleAutomationDrawer(){
  triggerBottomBtnAnim('.automation-btn-fixed');
  const ov = document.getElementById('automationModalOverlay');
  if(!ov) return;
  if(ov.classList.contains('open')){
    closeAutomationDrawer();
  } else {
    openAutomationDrawer();
  }
}

async function openAutomationDrawer(){
  const ov = document.getElementById('automationModalOverlay');
  if(!ov) return;
  ov.classList.add('open');
  cancelAutomationForm();
  await refreshAutomationsList();
}

function closeAutomationDrawer(){
  const ov = document.getElementById('automationModalOverlay');
  if(ov) ov.classList.remove('open');
}

function syncIntervalUnitLabels(){
  const sel = document.getElementById('autoFormIntervalUnit');
  if(!sel) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const cur = sel.value || 'm';
  sel.innerHTML = `
    <option value="m">${tUi('Minutes')}</option>
    <option value="h">${tUi('Hours')}</option>
    <option value="d">${tUi('Days')}</option>
  `;
  sel.value = cur;
  if(typeof initDeciaSelect === 'function') initDeciaSelect(sel);
  if(typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
}

function openNewAutomationForm(){
  const pane = document.getElementById('autoFormPane');
  if(pane) pane.style.display = 'flex';
  const title = document.getElementById('autoFormTitle');
  if(title) title.innerHTML = '<span lang-en>Create Automation</span><span lang-fa>ایجاد اتوماسیون جدید</span>';
  document.getElementById('autoFormId').value = '';
  document.getElementById('autoFormName').value = '';
  document.getElementById('autoFormIntervalNum').value = '30';
  document.getElementById('autoFormPrompt').value = '';
  document.getElementById('autoFormMaxRuns').value = '';
  syncIntervalUnitLabels();
  const unitSel = document.getElementById('autoFormIntervalUnit');
  if(unitSel){
    unitSel.value = 'm';
    if(typeof initDeciaSelect === 'function') initDeciaSelect(unitSel);
    if(typeof syncDeciaSelect === 'function') syncDeciaSelect(unitSel);
  }
  populateSessionDropdown('autoFormSession', (typeof SESS!=='undefined'&&SESS)?SESS.id:null);
}

function openEditAutomationForm(id){
  const auto = (window.AUTOMATION_STATE.automations || []).find(a => a.id === id);
  if(!auto) return;
  const pane = document.getElementById('autoFormPane');
  if(pane) pane.style.display = 'flex';
  const title = document.getElementById('autoFormTitle');
  if(title) title.innerHTML = '<span lang-en>Edit Automation</span><span lang-fa>ویرایش اتوماسیون</span>';
  document.getElementById('autoFormId').value = auto.id;
  document.getElementById('autoFormName').value = auto.name || '';
  document.getElementById('autoFormMaxRuns').value = auto.max_runs || '';

  syncIntervalUnitLabels();
  const unitSel = document.getElementById('autoFormIntervalUnit');
  let secs = auto.interval_secs || 1800;
  if(secs >= 86400 && secs % 86400 === 0){
    document.getElementById('autoFormIntervalNum').value = secs / 86400;
    if(unitSel) unitSel.value = 'd';
  } else if(secs >= 3600 && secs % 3600 === 0){
    document.getElementById('autoFormIntervalNum').value = secs / 3600;
    if(unitSel) unitSel.value = 'h';
  } else {
    document.getElementById('autoFormIntervalNum').value = Math.max(5, Math.round(secs / 60));
    if(unitSel) unitSel.value = 'm';
  }
  if(unitSel){
    if(typeof initDeciaSelect === 'function') initDeciaSelect(unitSel);
    if(typeof syncDeciaSelect === 'function') syncDeciaSelect(unitSel);
  }

  document.getElementById('autoFormPrompt').value = auto.prompt || '';
  populateSessionDropdown('autoFormSession', auto.session_id);
}

function cancelAutomationForm(){
  const pane = document.getElementById('autoFormPane');
  if(pane) pane.style.display = 'none';
}

function populateSessionDropdown(selectId, defaultSessionId){
  const sel = document.getElementById(selectId);
  if(!sel) return;
  sel.innerHTML = '';

  fetch('/api/sessions').then(r => r.json()).then(data => {
    const allSessions = (data && Array.isArray(data.sessions)) ? data.sessions : [];
    const sessions = allSessions.filter(s => !s.archived);
    let currentFound = false;
    for(const s of sessions){
      const opt = document.createElement('option');
      opt.value = s.id;
      const isCur = (typeof SESS!=='undefined' && SESS && s.id === SESS.id);
      opt.textContent = (s.name || s.id) + (isCur ? ' (Current)' : '');
      if(s.id === defaultSessionId || (!defaultSessionId && isCur)){
        opt.selected = true;
        currentFound = true;
      }
      sel.appendChild(opt);
    }
    const isCurArchived = (typeof SESS !== 'undefined' && SESS && SESS.id)
      ? allSessions.some(s => s.id === SESS.id && s.archived)
      : false;
    if(!currentFound && typeof SESS!=='undefined' && SESS && SESS.id && !isCurArchived && !SESS.archived){
      const opt = document.createElement('option');
      opt.value = SESS.id;
      opt.textContent = (SESS.name || SESS.id) + ' (Current)';
      opt.selected = true;
      sel.appendChild(opt);
    } else if(sel.options.length === 0){
      const opt = document.createElement('option');
      opt.value = '';
      opt.disabled = true;
      opt.selected = true;
      const isFa = document.body.getAttribute('data-lang') === 'fa';
      opt.textContent = tUi('No active sessions');
      sel.appendChild(opt);
    }
    if(typeof initDeciaSelect === 'function') initDeciaSelect(sel);
    if(typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
  }).catch(()=>{});
  if(typeof initDeciaSelect === 'function') initDeciaSelect(sel);
  if(typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
}

async function submitAutomationForm(){
  const id = document.getElementById('autoFormId').value;
  const name = document.getElementById('autoFormName').value.trim();
  const sessionId = document.getElementById('autoFormSession').value;
  const intVal = parseInt(document.getElementById('autoFormIntervalNum').value) || 30;
  const intUnit = document.getElementById('autoFormIntervalUnit').value;
  const prompt = document.getElementById('autoFormPrompt').value.trim();
  const maxRunsRaw = document.getElementById('autoFormMaxRuns').value.trim();
  const max_runs = maxRunsRaw ? (parseInt(maxRunsRaw) || null) : null;

  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(!name){
    showNativeNotify(tUi('Automation name cannot be empty'));
    return;
  }
  if(!sessionId){
    showNativeNotify(tUi('Please select a session'));
    return;
  }

  let multiplier = 60;
  if(intUnit === 'h') multiplier = 3600;
  else if(intUnit === 'd') multiplier = 86400;

  let interval_secs = intVal * multiplier;
  if(interval_secs < 300) interval_secs = 300;

  try {
    const res = await fetch('/api/automations', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({
        id: id || undefined,
        name,
        session_id: sessionId,
        interval_secs,
        prompt: prompt || null,
        max_runs,
        enabled: true
      })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify(tUi('Automation saved successfully'));
      cancelAutomationForm();
      await refreshAutomationsList();
    } else {
      showNativeNotify(d.error || 'Failed to save automation');
    }
  } catch(e){
    showNativeNotify('Error: ' + e.message);
  }
}

async function toggleAutomationEnabled(id){
  try {
    const res = await fetch('/api/automations/toggle', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id })
    });
    const d = await res.json();
    if(d.ok){
      await refreshAutomationsList();
    } else if(d.error) {
      showNativeNotify(d.error);
    }
  } catch(e){}
}

async function runAutomationNow(id){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const auto = (window.AUTOMATION_STATE.automations || []).find(a => a.id === id);
  const targetSession = auto ? auto.session_id : null;
  try {
    const res = await fetch('/api/automations/run_now', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({ id })
    });
    const d = await res.json();
    if(d.ok){
      showNativeNotify(tUi('Automation triggered'));
      setTimeout(refreshAutomationsList, 600);
      // Strictly sync ONLY if the user is CURRENTLY looking at this exact target session!
      if(targetSession && typeof SESS !== 'undefined' && SESS && SESS.id === targetSession){
        syncActiveSessionEvents(targetSession);
        startActiveSessionSync(targetSession);
      }
    } else if(d.error) {
      showNativeNotify(d.error);
      await refreshAutomationsList();
    }
  } catch(e){}
}

let _pendingDeleteAutoId = null;
let _pendingDeleteTimer = null;

function resetAllDeleteButtonsUI(){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  document.querySelectorAll('.auto-act-btn.delete-pending').forEach(b => {
    b.classList.remove('delete-pending');
    b.innerHTML = animDeleteIconSvg(12);
    b.title = tUi('Delete');
  });
}

function cancelDeleteConfirmation(){
  if(_pendingDeleteTimer){
    clearTimeout(_pendingDeleteTimer);
    _pendingDeleteTimer = null;
  }
  _pendingDeleteAutoId = null;
  resetAllDeleteButtonsUI();
}

async function deleteAutomationItem(btn, id){
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(_pendingDeleteAutoId === id){
    // Second click within window: perform deletion!
    cancelDeleteConfirmation();
    try {
      const res = await fetch('/api/automations/delete', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({ id })
      });
      const d = await res.json();
      if(d.ok){
        showNativeNotify(tUi('Automation deleted'));
        await refreshAutomationsList();
      }
    } catch(e){}
    return;
  }

  // First click: prompt inline on button (no browser modal/confirm)
  cancelDeleteConfirmation();
  _pendingDeleteAutoId = id;

  if(btn){
    btn.classList.add('delete-pending');
    btn.innerHTML = `<span style="font-size:0.68rem;font-weight:700;color:#fff;">${tUi('Confirm?')}</span>`;
    btn.title = tUi('Click again to confirm delete');

    btn.onmouseleave = () => {
      if(_pendingDeleteAutoId !== id) return;
      if(_pendingDeleteTimer) clearTimeout(_pendingDeleteTimer);
      _pendingDeleteTimer = setTimeout(() => {
        if(_pendingDeleteAutoId === id){
          cancelDeleteConfirmation();
        }
      }, 3000);
    };

    btn.onmouseenter = () => {
      if(_pendingDeleteAutoId === id && _pendingDeleteTimer){
        clearTimeout(_pendingDeleteTimer);
        _pendingDeleteTimer = null;
      }
    };
  }
}

async function refreshAutomationsList(){
  try {
    const res = await fetch('/api/automations');
    const d = await res.json();
    const list = (d && Array.isArray(d.automations)) ? d.automations : [];
    window.AUTOMATION_STATE.automations = list;

    const countEl = document.getElementById('automationTotalCount');
    if(countEl) countEl.textContent = list.length;

    const hasEnabled = list.some(a => a.enabled);
    const dot = document.getElementById('automationDot');
    if(dot) dot.classList.toggle('active', hasEnabled);

    const emptyEl = document.getElementById('autoEmptyState');
    const cardsEl = document.getElementById('autoCardsList');
    if(!cardsEl) return;

    if(list.length === 0){
      if(emptyEl) emptyEl.style.display = 'flex';
      cardsEl.innerHTML = '';
      return;
    }

    if(emptyEl) emptyEl.style.display = 'none';

    const now = Date.now();
    const isFa = document.body.getAttribute('data-lang') === 'fa';
    let html = '';
    for(const a of list){
      let intervalLabel = (a.interval_secs >= 86400) ? (Math.round(a.interval_secs/86400) + 'd') :
                          (a.interval_secs >= 3600) ? (Math.round(a.interval_secs/3600) + 'h') :
                          (Math.round(a.interval_secs/60) + 'm');

      let statusClass = !a.enabled ? 'status-paused' :
                        (a.last_status === 'running') ? 'status-running' :
                        (a.last_status === 'waiting') ? 'status-waiting' :
                        (a.last_status === 'failed') ? 'status-failed' : 'status-success';

      let statusText = !a.enabled ? tUi('PAUSED') :
                       (a.last_status === 'running') ? tUi('RUNNING') :
                       (a.last_status === 'waiting') ? tUi('WAITING') :
                       (a.last_status === 'failed') ? tUi('FAILED') : tUi('ACTIVE');

      let nextStr = '—';
      if(a.enabled && a.next_run_at){
        const diffMs = a.next_run_at - now;
        if(diffMs <= 0){
          nextStr = tUi('Due now');
        } else {
          const diffMins = Math.ceil(diffMs / 60000);
          nextStr = diffMins > 60 ? (Math.floor(diffMins/60) + 'h ' + (diffMins%60) + 'm') : (diffMins + 'm');
        }
      }

      let lastRunStr = tUi('Never');
      if(a.last_run_at){
        const agoMins = Math.floor((now - a.last_run_at) / 60000);
        lastRunStr = agoMins < 1 ? tUi('Just now') : (agoMins < 60 ? (agoMins + 'm') : (Math.floor(agoMins/60) + 'h'));
      }

      const promptBadge = a.prompt
        ? `<span class="auto-badge interval" style="display:inline-flex;align-items:center;gap:4px;"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg> <span>${tUi('Prompt')}</span></span>`
        : `<span class="auto-badge interval" style="display:inline-flex;align-items:center;gap:4px;"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><path d="M21.5 2v6h-6M21.34 15.57a10 10 0 1 1-.57-8.38l5.67-5.67"/></svg> <span>${tUi('Sync')}</span></span>`;

      const runsInfo = a.max_runs
        ? `<span>${tUi('Runs: ')}<b>${a.run_count || 0}/${a.max_runs}</b></span>`
        : (a.run_count ? `<span>${tUi('Runs: ')}<b>${a.run_count}</b></span>` : '');

      const isSessArch = !!a.session_archived;
      const disAttr = isSessArch ? 'disabled style="opacity:0.45;cursor:not-allowed;"' : '';
      html += `
        <div class="auto-card">
          <div class="auto-card-left">
            <div class="auto-card-head">
              <span class="auto-card-name">${escapeHtml(a.name)}</span>
              <span class="auto-badge sess">[${escapeHtml(a.session_id)}]</span>
              ${isSessArch ? `<span class="auto-badge" style="color:#f87171;border-color:rgba(239,68,68,0.35);background:rgba(239,68,68,0.1);">${tUi('Archived')}</span>` : ''}
              <span class="auto-badge interval">${intervalLabel}</span>
              ${promptBadge}
              <span class="auto-badge ${statusClass}">${statusText}</span>
            </div>
            <div class="auto-card-details">
              <span>${tUi('Next: ')}<b>${nextStr}</b></span>
              <span>${tUi('Last: ')}${lastRunStr}</span>
              ${runsInfo}
              ${a.last_error ? `<span style="color:#ef4444;display:inline-flex;align-items:center;gap:3px;" title="${escapeHtml(a.last_error)}"><svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/></svg> ${escapeHtml(a.last_error.slice(0, 32))}</span>` : ''}
            </div>
          </div>
          <div class="auto-card-right">
            <button type="button" class="auto-act-btn" ${disAttr} onclick="toggleAutomationEnabled('${escapeHtml(a.id)}')" title="${isSessArch ? tUi('Cannot enable for archived session') : (a.enabled ? tUi('Pause') : tUi('Enable'))}">
              ${a.enabled
                ? `<svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg> <span>${tUi('Pause')}</span>`
                : `<svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg> <span>${tUi('Enable')}</span>`}
            </button>
            <button type="button" class="auto-act-btn" ${disAttr} onclick="runAutomationNow('${escapeHtml(a.id)}')" title="${tUi('Run Now')}" style="color:var(--accent);">
              <svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
              <span>${tUi('Run')}</span>
            </button>
            <button type="button" class="auto-act-btn" onclick="openEditAutomationForm('${escapeHtml(a.id)}')" title="${tUi('Edit')}">
              <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/></svg>
            </button>
            ${(() => {
              const isPendingDel = (_pendingDeleteAutoId === a.id);
              const delBtnClass = isPendingDel ? 'auto-act-btn auto-del-btn delete-pending' : 'auto-act-btn auto-del-btn';
              const delBtnContent = isPendingDel
                ? `<span style="font-size:0.68rem;font-weight:700;color:#fff;">${tUi('Confirm?')}</span>`
                : animDeleteIconSvg(12);
              const delBtnTitle = isPendingDel
                ? tUi('Click again to confirm delete')
                : tUi('Delete');
              const delEvents = isPendingDel
                ? `onmouseleave="if(_pendingDeleteAutoId==='${escapeHtml(a.id)}'){if(_pendingDeleteTimer)clearTimeout(_pendingDeleteTimer);_pendingDeleteTimer=setTimeout(cancelDeleteConfirmation,3000);}" onmouseenter="if(_pendingDeleteTimer){clearTimeout(_pendingDeleteTimer);_pendingDeleteTimer=null;}"`
                : '';
              return `<button type="button" class="${delBtnClass}" onclick="deleteAutomationItem(this, '${escapeHtml(a.id)}')" title="${delBtnTitle}" ${delEvents}>${delBtnContent}</button>`;
            })()}
          </div>
        </div>
      `;
    }
    cardsEl.innerHTML = html;
  } catch(e){}
}

let _syncingActiveSession = false;
let _activeSyncInterval = null;

function startActiveSessionSync(sessionId){
  if(_activeSyncInterval) clearInterval(_activeSyncInterval);
  _activeSyncInterval = setInterval(() => {
    if(typeof SESS === 'undefined' || !SESS || SESS.id !== sessionId){
      clearInterval(_activeSyncInterval);
      _activeSyncInterval = null;
      return;
    }
    syncActiveSessionEvents(sessionId);
  }, 1200);
}

function stopActiveSessionSync(){
  if(_activeSyncInterval){
    clearInterval(_activeSyncInterval);
    _activeSyncInterval = null;
  }
}

async function syncActiveSessionEvents(sessionId){
  if(typeof SESS === 'undefined' || !SESS || !SESS.id || SESS.id !== sessionId || _syncingActiveSession) return;
  _syncingActiveSession = true;
  try {
    const res = await fetch('/api/sessions/events?id=' + encodeURIComponent(SESS.id));
    const d = await res.json();
    if(d && Array.isArray(d.events)){
      const evs = d.events.filter(Boolean);
      const msgContainer = document.getElementById('messages');
      if(!msgContainer || SESS.id !== sessionId) return;

      const emptyNotice = msgContainer.querySelector('.empty-notice');
      if(emptyNotice && evs.length > 0){
        emptyNotice.remove();
      }

      // Check rendered user message timestamps
      const renderedUserTs = new Set();
      msgContainer.querySelectorAll('.msg-row.user').forEach(r => {
        if(r.dataset.ts) renderedUserTs.add(r.dataset.ts);
      });

      // Render any missing user messages
      for(const ev of evs){
        if(ev.ev === 'user_msg'){
          const tsKey = String(ev.ts || '');
          if(!renderedUserTs.has(tsKey)){
            renderedUserTs.add(tsKey);
            renderUserBubble(ev.text || '', ev.ts, Boolean(ev.automation_id), ev.automation_name, ev.attachments, ev.folders, false, Boolean(ev.edited));
          }
        }
      }

      // Check turn completion state
      let lastUserMsgIdx = -1;
      let lastReplyIdx = -1;
      evs.forEach((ev, idx) => {
        if(ev.ev === 'user_msg') lastUserMsgIdx = idx;
        else if(!ev.ev && ev.reply !== undefined) lastReplyIdx = idx;
      });

      const isPending = (lastUserMsgIdx !== -1 && lastReplyIdx < lastUserMsgIdx);
      const runningSession = SESS_RUNS[sessionId];
      let workingBubble = document.getElementById('activeWorkingBubble') || (runningSession && runningSession.bubble);

      if(isPending && d.working){
        const startTs = (lastUserMsgIdx !== -1 && evs[lastUserMsgIdx] && evs[lastUserMsgIdx].ts) ? Number(evs[lastUserMsgIdx].ts) : Date.now();
        if(!workingBubble){
          if(!runningSession || !runningSession.bubble){
            workingBubble = document.createElement('div');
            workingBubble.className = 'bubble agent active-automation-run';
            workingBubble.id = 'activeWorkingBubble';
            workingBubble.dataset.t0 = String(startTs);
            workingBubble.innerHTML = '<div class="label">Decia • working...</div><div class="agent-flow"></div>';
            msgContainer.appendChild(workingBubble);
            agentDots(workingBubble, true);
            startDotsTimer();
            scrollChat();
          } else {
            workingBubble = runningSession.bubble;
            if(!msgContainer.contains(workingBubble)){
              msgContainer.appendChild(workingBubble);
            }
          }
        }
        if(workingBubble){
          if(!workingBubble.dataset.t0){
            workingBubble.dataset.t0 = String(startTs);
          }
          if(!workingBubble._seenEvents) workingBubble._seenEvents = new Set();
          const interEvents = evs.slice(lastUserMsgIdx + 1);
          interEvents.forEach((iev, ievIdx) => {
            const k = getAgentEventKey(iev, ievIdx);
            if(iev.ev && k && !workingBubble._seenEvents.has(k)){
              handleAgentEvent(workingBubble, iev, true);
            }
          });
          agentDots(workingBubble, true);
          startDotsTimer();
        }
      }

      // Final turn completion: reply has landed after last user message
      if(!isPending && lastReplyIdx > lastUserMsgIdx){
        const finalEv = evs[lastReplyIdx];
        if(!workingBubble && runningSession && runningSession.bubble){
          workingBubble = runningSession.bubble;
        }
        if(workingBubble){
          agentDots(workingBubble, false);
          workingBubble.removeAttribute('id');
          workingBubble.classList.remove('active-automation-run');
          
          const finalEvCopy = Object.assign({}, finalEv, {ev: 'final'});
          if(finalEvCopy.duration_ms === undefined || finalEvCopy.duration_ms === null){
            if(finalEv.ts && lastUserMsgIdx !== -1 && evs[lastUserMsgIdx] && evs[lastUserMsgIdx].ts){
              const diff = Number(finalEv.ts) - Number(evs[lastUserMsgIdx].ts);
              if(diff > 0) finalEvCopy.duration_ms = diff;
            } else if(workingBubble.dataset.t0){
              const diff = Date.now() - Number(workingBubble.dataset.t0);
              if(diff > 0) finalEvCopy.duration_ms = diff;
            }
          }

          handleAgentEvent(workingBubble, finalEvCopy);

          const autoTag = finalEv.automation_id
            ? `<span class="auto-msg-pill" style="display:inline-flex;align-items:center;gap:4px;padding:1px 6px;border-radius:4px;background:rgba(88,166,255,0.18);color:#58a6ff;font-size:0.68rem;font-weight:700;margin-left:6px;"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 6 12 12 16 14"/></svg><span>${escapeHtml(finalEv.automation_name || 'Automation')}</span></span>`
            : '';
          const lbl = (finalEv.engine && finalEv.engine !== 'none' ? finalEv.engine : 'agent') + ' • ' + (finalEv.action || 'chat') + autoTag;
          const lblEl = workingBubble.querySelector('.label');
          if(lblEl) lblEl.innerHTML = lbl;

          workingBubble.querySelectorAll('.tcall.working').forEach(t => t.classList.remove('working'));
          workingBubble.querySelectorAll('.live').forEach(l => l.classList.remove('live'));
          scrollChat();
        } else {
          const renderedRepliesCount = msgContainer.querySelectorAll('.bubble.agent:not(.active-automation-run)').length;
          let replyCount = 0;
          for(let k = 0; k < evs.length; k++){
            const ev = evs[k];
            if(!ev.ev && ev.reply !== undefined){
              if(ev.interrupted){
                let superseded = false;
                for(let m = k + 1; m < evs.length; m++){
                  if(evs[m].ev === 'user_msg') break;
                  if(!evs[m].ev && ev.reply !== undefined){ superseded = true; break; }
                }
                if(superseded) continue;
              }
              replyCount++;
            }
          }
          if(replyCount > renderedRepliesCount){
            const a = document.createElement('div');
            a.className = 'bubble agent';
            const autoTag = finalEv.automation_id
              ? `<span class="auto-msg-pill" style="display:inline-flex;align-items:center;gap:4px;padding:1px 6px;border-radius:4px;background:rgba(88,166,255,0.18);color:#58a6ff;font-size:0.68rem;font-weight:700;margin-left:6px;"><svg viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><polyline points="12 6 12 12 16 14"/></svg><span>${escapeHtml(finalEv.automation_name || 'Automation')}</span></span>`
              : '';
            a.innerHTML = '<div class="label">' + (finalEv.engine && finalEv.engine !== 'none' ? finalEv.engine : 'agent') + ' • ' + (finalEv.action || 'chat') + autoTag + '</div>';
            msgContainer.appendChild(a);
            agentAppendReply(a, finalEv.reply || '—');
            const dList = (finalEv.diffs && finalEv.diffs.length > 0) ? finalEv.diffs : (finalEv.diff ? [finalEv.diff] : []);
            if(dList && dList.length > 0){
              renderDiffsComponent(a, dList);
            }
            if(finalEv.exported_files && finalEv.exported_files.length > 0){
              renderExportsComponent(a, finalEv.exported_files);
            }
            scrollChat();
          }
        }
        setSendWorking(false);
        updateSendWorkingUI();
        stopActiveSessionSync();
      }

      // If backend reports session is NOT working, ensure working spinner and sync state are completely stopped!
      if(!d.working){
        if(workingBubble){
          agentDots(workingBubble, false);
          workingBubble.removeAttribute('id');
          workingBubble.classList.remove('active-automation-run');
          const isFa = document.body.getAttribute('data-lang') === 'fa';
          const lbl = workingBubble.querySelector('.label');
          if(lbl && lbl.textContent.includes('working')){
            lbl.textContent = 'Decia • ' + tUi('incomplete');
          }
          if(!workingBubble.querySelector('.txt') && !workingBubble.querySelector('.agent-flow > *')){
            agentAppendReply(workingBubble, tUi('Execution was interrupted or completed before replay.'));
          }
        }
        setSendWorking(false);
        updateSendWorkingUI();
        stopActiveSessionSync();
      }
    }
  } catch(e){} finally {
    _syncingActiveSession = false;
  }
}

async function pollAutomationsStatus(){
  try {
    const res = await fetch('/api/automations/status');
    const d = await res.json();
    if(d.ok){
      if(d.automations && Array.isArray(d.automations)){
        const hasEnabled = d.automations.some(a => a.enabled);
        const dot = document.getElementById('automationDot');
        if(dot && !dot.classList.contains('pulsing')){
          dot.classList.toggle('active', hasEnabled);
        }
      }
      if(d.latest_event){
        const evt = d.latest_event;
        const isCurrentSession = (typeof SESS!=='undefined' && SESS && SESS.id === evt.session_id);

        if(evt.ev === 'trigger' && evt.ts > (window.AUTOMATION_STATE.lastSeenEventTs || 0)){
          window.AUTOMATION_STATE.lastSeenEventTs = evt.ts;
          
          const dot = document.getElementById('automationDot');
          if(dot){
            dot.classList.add('pulsing');
            setTimeout(() => dot.classList.remove('pulsing'), 5000);
          }

          const autoName = evt.automation_name || 'Automation';
          const msg = isCurrentSession
            ? tUi('Automation "{name}" is running in current session…', { name: autoName })
            : tUi('Automation "{name}" is running in session [{id}]…', { name: autoName, id: evt.session_id });

          showNativeNotify(msg);

          if(isCurrentSession){
            syncActiveSessionEvents(evt.session_id);
            startActiveSessionSync(evt.session_id);
          }
        } else if(evt.ev === 'completed' && isCurrentSession){
          syncActiveSessionEvents(evt.session_id);
        }
      }
    }

    const ov = document.getElementById('automationModalOverlay');
    if(ov && ov.classList.contains('open')){
      refreshAutomationsList();
    }
  } catch(e){}
  try {
    _mindPollCounter = (_mindPollCounter || 0) + 1;
    if(_mindPollCounter % 2 === 0){
      refreshProjectMindState();
    }
  } catch(e){}
}
setInterval(pollAutomationsStatus, 2000);

function animDeleteIconSvg(size = 14) {
  return `<svg class="anim-del-icon" viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><g class="anim-del-lid"><path d="M3 6h18"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></g><path class="anim-del-body" d="M19 8v12c0 1-1 2-2 2H7c-1 0-2-1-2-2V8"/><line class="anim-del-line" x1="10" y1="11" x2="10" y2="17"/><line class="anim-del-line" x1="14" y1="11" x2="14" y2="17"/></svg>`;
}

/* ===== Project Management: Project Memory & Pending Rules Management ===== */
let MIND_STATE = {
  project: '',
  content: '',
  pending: [],
  dreaming_running: false,
  semantic_search_active: false,
  force_semantic_search: false
};
let _editingMindRuleId = null;
let _mindToastTimer = null;
let _mindPollCounter = 0;

function toggleMindDrawer(){
  triggerBottomBtnAnim('#mindBtnFixed');
  const ov = document.getElementById('mindModalOverlay');
  if(!ov) return;
  if(ov.classList.contains('open')){
    closeMindDrawer();
  } else {
    openMindDrawer();
  }
}

async function openMindDrawer(){
  if(typeof SESS_IS_ARCHIVED !== 'undefined' && SESS_IS_ARCHIVED) return;
  const ov = document.getElementById('mindModalOverlay');
  if(!ov) return;
  ov.classList.add('open');
  _editingMindRuleId = null;
  if (typeof fetchProjects === 'function') fetchProjects();
  await refreshProjectMindState();
}

function closeMindDrawer(){
  const ov = document.getElementById('mindModalOverlay');
  if(ov) ov.classList.remove('open');
  _editingMindRuleId = null;
}

async function refreshProjectMindState(){
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = (typeof PROJ_STATE !== 'undefined' && PROJ_STATE && PROJ_STATE.current) ? PROJ_STATE.current : '';
    const url = '/api/projects/mind?session_id=' + encodeURIComponent(sid) + '&project=' + encodeURIComponent(proj);
    const res = await fetch(url);
    const data = await res.json();
    if(data && data.ok){
      MIND_STATE.project = data.project || proj || 'global project';
      MIND_STATE.content = data.content || '';
      MIND_STATE.pending = Array.isArray(data.pending) ? data.pending : [];
      MIND_STATE.dreaming_enabled = !!data.dreaming_enabled;
      MIND_STATE.dreaming_running = !!(data.dreaming_enabled && data.dreaming_running);
      MIND_STATE.require_approval = (data.require_approval === undefined) ? true : !!data.require_approval;
      MIND_STATE.semantic_search_active = !!data.semantic_search_active;
      MIND_STATE.force_semantic_search = !!(data.semantic_search_active && data.force_semantic_search);
      const dChk = document.getElementById('mindDreamingToggle');
      if(dChk) dChk.checked = MIND_STATE.dreaming_enabled;
      const dSpin = document.getElementById('mindDreamSpinner');
      if(dSpin) dSpin.style.display = MIND_STATE.dreaming_running ? 'inline-block' : 'none';
      const aChk = document.getElementById('mindRequireApprovalToggle');
      if(aChk) aChk.checked = MIND_STATE.require_approval;
      syncMindForceSemanticUI();
      if(_editingMindRuleId || _mindNotesEditMode){
        const headerBadge = document.getElementById('mindHeaderBadge');
        if(headerBadge) headerBadge.textContent = String(MIND_STATE.pending.length);
        const viewer = document.getElementById('mindDeciaViewer');
        if(viewer && viewer.value !== MIND_STATE.content) viewer.value = MIND_STATE.content;
        return;
      }
      renderMindUI();
    }
  } catch(err){
    console.error('Failed to fetch project mind state:', err);
  }
}

function renderMindUI(){
  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  const pending = Array.isArray(MIND_STATE.pending) ? MIND_STATE.pending : [];
  const count = pending.length;

  // Button glow and badge counter
  const mindBtn = document.getElementById('mindBtnFixed');
  const badgeCount = document.getElementById('mindBadgeCount');
  if(mindBtn){
    mindBtn.classList.toggle('has-pending', count > 0);
  }
  if(badgeCount){
    badgeCount.textContent = count > 99 ? '99+' : String(count);
    badgeCount.style.display = count > 0 ? 'inline-flex' : 'none';
  }

  // Header badge & project label
  const headerBadge = document.getElementById('mindHeaderBadge');
  if(headerBadge){
    headerBadge.textContent = String(count);
  }
  const mindProjLabel = document.getElementById('mindProjBtnLabel');
  if(mindProjLabel && PROJ_STATE && PROJ_STATE.current){
    mindProjLabel.textContent = PROJ_STATE.current;
  }

  // DECIA.md viewer (read-only)
  const viewer = document.getElementById('mindDeciaViewer');
  if(viewer){
    viewer.value = MIND_STATE.content || '';
    viewer.placeholder = tUi('(DECIA.md is empty)');
  }

  // Pending section visibility (hidden when require_approval is disabled)
  const pendingSec = document.getElementById('mindPendingSection');
  if(pendingSec){
    pendingSec.style.display = (MIND_STATE.require_approval === false) ? 'none' : '';
  }
  const dSpin = document.getElementById('mindDreamSpinner');
  if(dSpin) dSpin.style.display = (MIND_STATE.dreaming_enabled && MIND_STATE.dreaming_running) ? 'inline-block' : 'none';
  syncMindForceSemanticUI();

  // Pending list
  const list = document.getElementById('mindPendingList');
  if(!list) return;

  if(count === 0){
    list.innerHTML = `<div class="mind-empty-pending">${tUi('No pending rule suggestions.')}</div>`;
    return;
  }

  list.innerHTML = '';
  pending.forEach(item => {
    const isEditing = (_editingMindRuleId === item.id);
    const row = document.createElement('div');
    row.className = 'mind-pending-row';
    row.id = 'mindRow_' + item.id;

    if(isEditing){
      row.innerHTML = `
        <div style="flex:1;display:flex;align-items:flex-start;min-width:0;">
          <textarea id="mindEditInp_${item.id}" class="mind-edit-input" rows="3" onkeydown="if(event.key==='Enter'&&!event.shiftKey){event.preventDefault();saveEditMindRule('${item.id}');}if(event.key==='Escape')cancelEditMindRule();">${escapeHtml(item.rule)}</textarea>
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-shrink:0;">
          <button type="button" class="mind-btn-action approve" onclick="saveEditMindRule('${item.id}')" title="${tUi('Save')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>
            <span>${tUi('Save')}</span>
          </button>
          <button type="button" class="mind-btn-action edit" onclick="cancelEditMindRule()" title="${tUi('Cancel')}">
            <span>${tUi('Cancel')}</span>
          </button>
        </div>
      `;
    } else {
      row.innerHTML = `
        <div class="mind-rule-text" style="flex:1;min-width:0;line-height:1.45;word-break:break-word;">
          <span style="display:inline-block;margin-right:6px;color:var(--accent);font-weight:700;">•</span>
          <span>${escapeHtml(item.rule)}</span>
        </div>
        <div style="display:flex;align-items:center;gap:6px;flex-shrink:0;">
          <button type="button" class="mind-btn-action approve" onclick="approveMindRule('${item.id}')" title="${tUi('Approve & Add to DECIA.md')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>
            <span>${tUi('Approve')}</span>
          </button>
          <button type="button" class="mind-btn-action edit" onclick="startEditMindRule('${item.id}')" title="${tUi('Edit Rule')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>
            <span>${tUi('Edit')}</span>
          </button>
          <button type="button" class="mind-btn-action reject" onclick="rejectMindRule('${item.id}')" title="${tUi('Dismiss')}">
            <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
            <span>${tUi('Dismiss')}</span>
          </button>
        </div>
      `;
    }
    list.appendChild(row);
  });
}

async function approveMindRule(id){
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = MIND_STATE.project || (typeof PROJ_STATE !== 'undefined' && PROJ_STATE.current ? PROJ_STATE.current : '');
    const res = await fetch('/api/projects/mind/approve', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, project: proj, id: id })
    });
    const d = await res.json();
    if(d && d.ok){
      MIND_STATE.content = d.content || '';
      MIND_STATE.pending = Array.isArray(d.pending) ? d.pending : [];
      renderMindUI();
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      showToast(tUi('Rule added to project memory (DECIA.md)'));
    }
  } catch(e){
    console.error('Failed to approve rule:', e);
  }
}

async function rejectMindRule(id){
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = MIND_STATE.project || (typeof PROJ_STATE !== 'undefined' && PROJ_STATE.current ? PROJ_STATE.current : '');
    const res = await fetch('/api/projects/mind/reject', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, project: proj, id: id })
    });
    const d = await res.json();
    if(d && d.ok){
      MIND_STATE.content = d.content || '';
      MIND_STATE.pending = Array.isArray(d.pending) ? d.pending : [];
      renderMindUI();
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      showToast(tUi('Suggestion dismissed'));
    }
  } catch(e){
    console.error('Failed to reject rule:', e);
  }
}

function startEditMindRule(id){
  _editingMindRuleId = id;
  renderMindUI();
  const inp = document.getElementById('mindEditInp_' + id);
  if(inp){
    inp.focus();
    inp.select();
  }
}

function cancelEditMindRule(){
  _editingMindRuleId = null;
  renderMindUI();
}

async function saveEditMindRule(id){
  const inp = document.getElementById('mindEditInp_' + id);
  if(!inp) return;
  const newRule = inp.value.trim();
  if(!newRule) return;
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const proj = MIND_STATE.project || (typeof PROJ_STATE !== 'undefined' && PROJ_STATE.current ? PROJ_STATE.current : '');
    const res = await fetch('/api/projects/mind/edit', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ session_id: sid, project: proj, id: id, rule: newRule })
    });
    const d = await res.json();
    if(d && d.ok){
      _editingMindRuleId = null;
      MIND_STATE.content = d.content || '';
      MIND_STATE.pending = Array.isArray(d.pending) ? d.pending : [];
      renderMindUI();
      const isFa = (document.body.getAttribute('data-lang') === 'fa');
      showToast(tUi('Rule suggestion updated'));
    }
  } catch(e){
    console.error('Failed to edit rule:', e);
  }
}

function showMindSuggestionToast(ruleText){
  let el = document.getElementById('mindToast');
  if(!el){
    el = document.createElement('div');
    el.id = 'mindToast';
    el.className = 'mind-toast-pill';
    el.onclick = (e) => {
      if(!e.target.closest('.mind-toast-close')){
        openMindDrawer();
      }
      el.classList.remove('show');
    };
    document.body.appendChild(el);
  }
  const isFa = (document.body.getAttribute('data-lang') === 'fa');
  const cleanRule = (ruleText || '').trim();
  const preview = cleanRule.length > 55 ? cleanRule.slice(0, 52) + '…' : cleanRule;
  el.innerHTML = `
    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="flex-shrink:0;">
      <path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"/>
      <line x1="12" y1="7" x2="12" y2="13"/>
      <line x1="15" y1="10" x2="9" y2="10"/>
    </svg>
    <div style="display:flex;flex-direction:column;gap:1px;min-width:0;max-width:320px;">
      <span style="font-weight:700;font-size:0.75rem;color:var(--accent);">${tUi('Project\'s Memory: New Rule')}</span>
      <span style="font-size:0.74rem;color:var(--text-dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${escapeHtml(cleanRule)}">${escapeHtml(preview)}</span>
    </div>
    <button type="button" class="mind-toast-btn" onclick="openMindDrawer();event.stopPropagation();document.getElementById('mindToast').classList.remove('show');">${tUi('View')}</button>
    <span class="mind-toast-close" style="cursor:pointer;opacity:0.6;font-size:0.85rem;padding:0 2px;margin-left:4px;" onclick="event.stopPropagation();document.getElementById('mindToast').classList.remove('show');">✕</span>
  `;
  el.classList.add('show');
  clearTimeout(_mindToastTimer);
  _mindToastTimer = setTimeout(() => {
    el.classList.remove('show');
  }, 6500);
}

function triggerBottomBtnAnim(btnSelector){
  const btn = document.querySelector(btnSelector);
  if(!btn) return;
  btn.classList.add('kb-anim');
  setTimeout(() => {
    btn.classList.remove('kb-anim');
  }, 650);
}

function openModal(){triggerBottomBtnAnim('.settings-btn-fixed');if(typeof initSettingsAutoSave==='function'){initSettingsAutoSave();}if(typeof LAST_SAVED_SETTINGS!=='undefined'&&LAST_SAVED_SETTINGS){applySettingsData(LAST_SAVED_SETTINGS);}document.getElementById('modal').classList.add('open');if(typeof syncGlassEffects==='function')syncGlassEffects();const targetTab=PROXY_ERROR_ACTIVE?'network':'general';switchTab(targetTab);syncPendingLang();if(typeof fetchPlatformInfo==='function'){fetchPlatformInfo();}if(typeof initDesktopNotifications==='function'){initDesktopNotifications();}if(typeof reloadSettingsFromBackend==='function'){reloadSettingsFromBackend();}}
function closeModal(){
  if(document.activeElement) document.activeElement.blur();
  document.getElementById('modal').classList.remove('open');
  if(typeof syncGlassEffects==='function')syncGlassEffects();
  if(typeof closeProviderConfigModal==='function') closeProviderConfigModal();
  if(typeof _autoSaveTimer!=='undefined' && _autoSaveTimer){
    clearTimeout(_autoSaveTimer);
    _autoSaveTimer=null;
  }
  if(typeof syncActiveModelNameFromState==='function') syncActiveModelNameFromState();
  persistCurrentSettingsSilently(() => {
    if(typeof refreshCtx==='function') refreshCtx();
  });
  if(typeof refreshCtx==='function'){
    setTimeout(refreshCtx, 50);
  }
}
const SUPPORTED_LANGS=['en','fa','zh','es','de','fr','ru'];
function checkIconSvg(sz = 13) {
  return `<svg viewBox="0 0 24 24" width="${sz}" height="${sz}" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" style="display:inline-block;vertical-align:-2px;flex-shrink:0;"><polyline points="20 6 9 17 4 12"/></svg>`;
}

function tUi(enText,vars){
  const lang=(typeof currentLang!=='undefined'&&currentLang)?currentLang:(document.body.getAttribute('data-lang')||'en');
  const dicts=(typeof window!=='undefined'&&window.DECIA_I18N)?window.DECIA_I18N:null;
  const dict=(lang&&lang!=='en'&&dicts)?(dicts[lang]||null):null;
  let out=(dict&&Object.prototype.hasOwnProperty.call(dict,enText))?dict[enText]:enText;
  if(vars){
    for(const k of Object.keys(vars)){
      out=out.split('{'+k+'}').join(String(vars[k]));
    }
  }
  return out;
}
function applyUiTranslations(lang){
  const dicts=(typeof window!=='undefined'&&window.DECIA_I18N)?window.DECIA_I18N:null;
  const dict=(lang&&lang!=='en'&&dicts)?(dicts[lang]||null):null;
  document.querySelectorAll('[lang-en], .t-en').forEach(el=>{
    if(el.dataset.enOrig===undefined){el.dataset.enOrig=el.textContent;}
    const orig=el.dataset.enOrig;
    const key=orig.trim();
    el.textContent=(dict&&dict[key])?dict[key]:orig;
  });
  document.querySelectorAll('[data-tip-en]').forEach(el=>{
    const key=el.dataset.tipEn;
    if(key){el.title=(dict&&dict[key])?dict[key]:key;}
  });
}
function setLang(l){applyLang(l);if(typeof autoSaveSettings==='function')autoSaveSettings(true);}

/* Language: applied only after Save; preview inside modal is reverted on close */
let currentLang='en',pendingLang='en';
function applyLang(l){
  const norm=(l||'en').toString().trim().toLowerCase();
  currentLang=SUPPORTED_LANGS.includes(norm)?norm:'en';
  pendingLang=currentLang;
  document.body.setAttribute('data-lang',currentLang);
  const sel=document.getElementById('langSelect');
  if(sel){
    sel.value=currentLang;
    if(typeof initDeciaSelect==='function')initDeciaSelect(sel);
    if(typeof syncDeciaSelect==='function')syncDeciaSelect(sel);
  }
  try{if(typeof renderProviders==='function')renderProviders();}catch(e){}
  try{if(typeof renderSkillsList==='function')renderSkillsList();}catch(e){}
  try{if(typeof renderMcpServers==='function')renderMcpServers();}catch(e){}
  try{if(typeof renderRecommendedMcpGrid==='function')renderRecommendedMcpGrid();}catch(e){}
  try{if(typeof syncSwitchStatusLabels==='function')syncSwitchStatusLabels();}catch(e){}
  applyUiTranslations(currentLang);
  const phMap={
    zh:{pv:'搜索…',pi:'项目名称（最多32个字符）',si:'搜索消息...'},
    es:{pv:'Buscar…',pi:'Nombre del proyecto (máx. 32 caracteres)',si:'Buscar mensajes...'},
    de:{pv:'Suchen…',pi:'Projektname (max. 32 Zeichen)',si:'Nachrichten suchen...'},
    fr:{pv:'Rechercher…',pi:'Nom du projet (32 car. max)',si:'Rechercher des messages...'},
    ru:{pv:'Поиск…',pi:'Название проекта (макс. 32 симв.)',si:'Поиск сообщений...'},
    fa:{pv:'جستجو…',pi:'نام پروژه (حداکثر ۳۲ کاراکتر)',si:'جستجو در پیام‌ها...'},
    en:{pv:'Search…',pi:'Project name (max 32 chars)',si:'Search messages...'}
  };
  const ph=phMap[currentLang]||phMap.en;
  const pv=document.getElementById('pvSearch');if(pv)pv.placeholder=ph.pv;
  const pi=document.getElementById('newProjNameInput');if(pi)pi.placeholder=ph.pi;
  const si=document.getElementById('chatSearchInput');if(si)si.placeholder=ph.si;
  try{if(typeof updateSearchShortcutsUI==='function')updateSearchShortcutsUI();}catch(e){}
  try{if(typeof syncIntervalUnitLabels==='function')syncIntervalUnitLabels();}catch(e){}
  try{if(typeof updateChatModelBar==='function')updateChatModelBar(CCTX);}catch(e){}
  try{if(typeof updateOpenDirState==='function'&&platformCache)updateOpenDirState(platformCache);}catch(e){}
  try{if(typeof updateNotifPermissionUI==='function')updateNotifPermissionUI();}catch(e){}
  try{document.querySelectorAll('.feature-exclusive-badge').forEach(b=>{b.title=b.dataset.tipEn?tUi(b.dataset.tipEn):(b.dataset.tipFa||'');});}catch(e){}
  try{if(typeof renderMindUI==='function')renderMindUI();}catch(e){}
}
function syncPendingLang(){pendingLang=currentLang;const sel=document.getElementById('langSelect');if(sel){sel.value=currentLang;if(typeof syncDeciaSelect==='function')syncDeciaSelect(sel);}}

/* Tabs */
function switchTab(tab){
document.getElementById('tabGeneral').classList.toggle('active',tab==='general');
document.getElementById('tabAppearance').classList.toggle('active',tab==='appearance');
document.getElementById('tabNotifications').classList.toggle('active',tab==='notifications');
document.getElementById('tabProviders').classList.toggle('active',tab==='providers');
if(document.getElementById('tabFeatures')) document.getElementById('tabFeatures').classList.toggle('active',tab==='features');
if(document.getElementById('tabSkills')) document.getElementById('tabSkills').classList.toggle('active',tab==='skills');
document.getElementById('tabMcp').classList.toggle('active',tab==='mcp');
if(document.getElementById('tabNetwork')) document.getElementById('tabNetwork').classList.toggle('active',tab==='network');
document.getElementById('tabPlatform').classList.toggle('active',tab==='platform');
if(document.getElementById('tabUpdates')) document.getElementById('tabUpdates').classList.toggle('active',tab==='updates');
document.getElementById('paneGeneral').classList.toggle('active',tab==='general');
document.getElementById('paneAppearance').classList.toggle('active',tab==='appearance');
document.getElementById('paneNotifications').classList.toggle('active',tab==='notifications');
document.getElementById('paneProviders').classList.toggle('active',tab==='providers');
if(document.getElementById('paneFeatures')) document.getElementById('paneFeatures').classList.toggle('active',tab==='features');
if(document.getElementById('paneSkills')) document.getElementById('paneSkills').classList.toggle('active',tab==='skills');
document.getElementById('paneMcp').classList.toggle('active',tab==='mcp');
if(document.getElementById('paneNetwork')) document.getElementById('paneNetwork').classList.toggle('active',tab==='network');
document.getElementById('panePlatform').classList.toggle('active',tab==='platform');
if(document.getElementById('paneUpdates')) document.getElementById('paneUpdates').classList.toggle('active',tab==='updates');
if(tab==='skills'){loadSkillsList(false);}
if(tab==='platform'){fillPlatform();}
if(tab==='updates'){refreshUpdateStatus();}
}

/* ===== Agent Skills Management ===== */
let SKILLS_CACHE = [];
let SKILL_ATTACHED_FILES = [];
let SKILL_PENDING_ZIP = null; // { filename, data_base64 }
let SKILL_SCHEMA_TIMER = null;
let SKILL_DROP_BOUND = false;

function syncSkillsI18n() {
  const map = {
    skillsTabTitle: 'Agent Skills',
    skillsTabDesc: 'Skills teach Decia reusable workflows via SKILL.md folders. Only enabled skill titles and short descriptions are sent in the system prompt; full instructions load on demand.',
    skillsDirLabel: 'Skills Folder:',
    skillsOpenFolderBtn: 'Open Folder',
    skillsAddBtnText: 'Add Skill',
    skillTabLblAdd: 'Add Skill',
    skillTabLblCreate: 'Create Skill',
    skillsRefreshText: 'Refresh',
    addSkillModalTitle: 'Add Skill',
    addSkillIntroText: 'Import an existing skill package (.zip archive or folder containing SKILL.md). Encrypted ZIP archives are also supported.',
    addSkillDropHint: 'Drop .zip file or folder here',
    addSkillPickZipBtn: 'Select .zip File',
    addSkillPwHint: 'This ZIP archive is password-protected. Enter the password to extract it.',
    addSkillPwLabel: 'Archive Password',
    addSkillPwCancelBtn: 'Cancel',
    addSkillPwUnlockBtn: 'Unlock & Import',
    skillNameLbl: 'Skill Name',
    skillDescLbl: 'Short Description (used to decide when to load this skill)',
    skillBodyLbl: 'Instructions (SKILL.md Markdown body)',
    skillAttachLbl: 'Attached Files (references / scripts)',
    skillAttachHint: 'Drop text files here or click to attach',
    skillCancelBtn: 'Cancel',
    skillSaveBtn: 'Save Skill',
  };
  for (const [id, key] of Object.entries(map)) {
    const el = document.getElementById(id);
    if (el) el.textContent = tUi(key);
  }
}

function bindSkillDropzonesOnce() {
  if (SKILL_DROP_BOUND) return;
  SKILL_DROP_BOUND = true;

  const addDz = document.getElementById('addSkillDropzone');
  if (addDz) {
    addDz.addEventListener('dragover', e => { e.preventDefault(); e.stopPropagation(); addDz.classList.add('drag-over'); });
    addDz.addEventListener('dragleave', e => { e.stopPropagation(); addDz.classList.remove('drag-over'); });
    addDz.addEventListener('drop', async e => {
      e.preventDefault();
      e.stopPropagation();
      addDz.classList.remove('drag-over');
      await handleAddSkillDrop(e.dataTransfer);
    });
  }

  const attDz = document.getElementById('skillAttachDropzone');
  if (attDz) {
    attDz.addEventListener('dragover', e => { e.preventDefault(); e.stopPropagation(); attDz.classList.add('drag-over'); });
    attDz.addEventListener('dragleave', e => { e.stopPropagation(); attDz.classList.remove('drag-over'); });
    attDz.addEventListener('drop', async e => {
      e.preventDefault();
      e.stopPropagation();
      attDz.classList.remove('drag-over');
      if (e.dataTransfer && e.dataTransfer.files) {
        await appendSkillAttachedFiles(Array.from(e.dataTransfer.files));
      }
    });
  }

  ['addSkillModalOverlay', 'createSkillModalOverlay'].forEach(mid => {
    const ov = document.getElementById(mid);
    if (ov) {
      ov.addEventListener('dragover', e => { e.preventDefault(); e.stopPropagation(); });
      ov.addEventListener('drop', e => { e.preventDefault(); e.stopPropagation(); });
    }
  });
}

function arrayBufferToBase64(buf) {
  const bytes = new Uint8Array(buf);
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

function togglePwVisibility(btn) {
  const wrap = btn && btn.closest('.pw-wrap');
  const inp = wrap ? wrap.querySelector('input') : null;
  if (!inp) return;
  const show = inp.type === 'password';
  inp.type = show ? 'text' : 'password';
  btn.innerHTML = show
    ? '<svg viewBox="0 0 24 24"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"/><line x1="1" y1="1" x2="23" y2="23"/></svg>'
    : '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
}

function resetPwEye(inputId) {
  const inp = document.getElementById(inputId);
  if (!inp) return;
  inp.type = 'password';
  const btn = inp.closest('.pw-wrap') ? inp.closest('.pw-wrap').querySelector('.pw-eye-btn') : null;
  if (btn) btn.innerHTML = '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
}

function switchSkillModalTab(tab) {
  const isAdd = tab === 'add';
  const bAdd = document.getElementById('skillTabBtnAdd');
  const bCreate = document.getElementById('skillTabBtnCreate');
  const pAdd = document.getElementById('skillTabPaneAdd');
  const pCreate = document.getElementById('skillTabPaneCreate');
  if (bAdd) bAdd.classList.toggle('active', isAdd);
  if (bCreate) bCreate.classList.toggle('active', !isAdd);
  if (pAdd) pAdd.classList.toggle('active', isAdd);
  if (pCreate) pCreate.classList.toggle('active', !isAdd);
  const titleEl = document.getElementById('addSkillModalTitle');
  if (titleEl && !(document.getElementById('skillModalBox') && document.getElementById('skillModalBox').classList.contains('is-edit'))) {
    titleEl.textContent = tUi(isAdd ? 'Add Skill' : 'Create Skill');
  }
  if (!isAdd) {
    setTimeout(() => {
      const inp = document.getElementById('skillEditName');
      if (inp) inp.focus();
    }, 30);
  }
}

let _skillCreateDraft = null;

function saveSkillCreateDraftIfNeeded() {
  const editIdEl = document.getElementById('skillEditId');
  if (editIdEl && editIdEl.value.trim()) return;
  const nEl = document.getElementById('skillEditName');
  const dEl = document.getElementById('skillEditDesc');
  const bEl = document.getElementById('skillEditBody');
  if (!nEl || !dEl || !bEl) return;
  _skillCreateDraft = {
    name: nEl.value || '',
    description: dEl.value || '',
    body: bEl.value || '',
    files: Array.isArray(SKILL_ATTACHED_FILES) ? SKILL_ATTACHED_FILES.map(f => ({ ...f })) : []
  };
}

function resetSkillCreateFields() {
  const errEl = document.getElementById('createSkillErrMsg');
  if (errEl) { errEl.style.display = 'none'; errEl.textContent = ''; }
  const idEl = document.getElementById('skillEditId');
  if (idEl) idEl.value = '';
  const nEl = document.getElementById('skillEditName');
  const dEl = document.getElementById('skillEditDesc');
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  if (_skillCreateDraft) {
    if (nEl) nEl.value = _skillCreateDraft.name || '';
    if (dEl) dEl.value = _skillCreateDraft.description || '';
    if (bEl) bEl.value = _skillCreateDraft.body || '';
    SKILL_ATTACHED_FILES = Array.isArray(_skillCreateDraft.files) ? _skillCreateDraft.files.map(f => ({ ...f })) : [];
  } else {
    SKILL_ATTACHED_FILES = [];
    if (nEl) nEl.value = '';
    if (dEl) dEl.value = '';
    if (bEl) {
      bEl.value = '## Purpose\nDescribe what this skill accomplishes.\n\n## Workflow\n1. Step one\n2. Step two\n\n## Rules & Constraints\n- Key constraints or edge cases';
    }
  }
  renderSkillAttachedFiles();
}

function openAddSkillModal() {
  syncSkillsI18n();
  bindSkillDropzonesOnce();
  SKILL_PENDING_ZIP = null;
  document.getElementById('addSkillPwBox').style.display = 'none';
  document.getElementById('addSkillPwInput').value = '';
  resetPwEye('addSkillPwInput');
  const st = document.getElementById('addSkillStatusMsg');
  st.style.display = 'none';
  st.textContent = '';
  document.getElementById('addSkillZipInput').value = '';
  resetSkillCreateFields();
  const box = document.getElementById('skillModalBox');
  if (box) box.classList.remove('is-edit');
  switchSkillModalTab('add');
  document.getElementById('addSkillModalOverlay').classList.add('open');
}

function closeAddSkillModal() {
  saveSkillCreateDraftIfNeeded();
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  document.getElementById('addSkillModalOverlay').classList.remove('open');
  SKILL_PENDING_ZIP = null;
}

function cancelSkillEditor() {
  const editIdEl = document.getElementById('skillEditId');
  if (!editIdEl || !editIdEl.value.trim()) {
    _skillCreateDraft = null;
  }
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  const modal = document.getElementById('addSkillModalOverlay');
  if (modal) modal.classList.remove('open');
}

function setAddSkillError(msg) {
  const st = document.getElementById('addSkillStatusMsg');
  if (!st) return;
  st.textContent = msg || '';
  st.style.display = msg ? 'block' : 'none';
}

async function handleAddSkillZipPicked(input) {
  const file = input && input.files && input.files[0];
  if (!file) return;
  await importSkillZipFile(file, null);
  input.value = '';
}

async function readEntryFilesRecursive(entry, prefix, out) {
  if (entry.isFile) {
    await new Promise(resolve => {
      entry.file(async file => {
        const buf = await file.arrayBuffer();
        out.push({ path: prefix + file.name, content_base64: arrayBufferToBase64(buf) });
        resolve();
      }, () => resolve());
    });
  } else if (entry.isDirectory) {
    const reader = entry.createReader();
    const entries = await new Promise(resolve => {
      const all = [];
      const readBatch = () => {
        reader.readEntries(batch => {
          if (!batch.length) resolve(all);
          else { all.push(...batch); readBatch(); }
        }, () => resolve(all));
      };
      readBatch();
    });
    for (const child of entries) {
      await readEntryFilesRecursive(child, prefix + entry.name + '/', out);
    }
  }
}

async function handleAddSkillDrop(dt) {
  setAddSkillError('');
  if (!dt) return;
  const items = dt.items ? Array.from(dt.items) : [];
  const entries = items.map(it => (it.webkitGetAsEntry ? it.webkitGetAsEntry() : null)).filter(Boolean);
  const dirEntry = entries.find(e => e.isDirectory);
  if (dirEntry) {
    const files = [];
    await readEntryFilesRecursive(dirEntry, '', files);
    const hasSkillMd = files.some(f => /(^|\/)skill\.md$/i.test(f.path));
    if (!hasSkillMd) {
      setAddSkillError(tUi('No SKILL.md found in the dropped folder'));
      return;
    }
    try {
      const r = await fetch('/api/skills/import_folder', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ folder_name: dirEntry.name, files })
      });
      const d = await r.json();
      if (d && d.ok) {
        SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
        renderSkillsList();
        closeAddSkillModal();
        showNativeNotify(tUi('Skill imported'));
      } else {
        setAddSkillError(tUi((d && d.error) || 'No SKILL.md found inside the imported archive or folder'));
      }
    } catch (err) {
      setAddSkillError(String(err));
    }
    return;
  }

  const file = dt.files && dt.files[0];
  if (file && /\.zip$/i.test(file.name)) {
    await importSkillZipFile(file, null);
  } else {
    setAddSkillError(tUi('Drop a .zip archive or skill folder containing SKILL.md here'));
  }
}

async function importSkillZipFile(file, password) {
  setAddSkillError('');
  const buf = await file.arrayBuffer();
  SKILL_PENDING_ZIP = { filename: file.name, data_base64: arrayBufferToBase64(buf) };
  await submitPendingSkillZip(password);
}

async function retryAddSkillWithPassword() {
  const pw = document.getElementById('addSkillPwInput').value || '';
  await submitPendingSkillZip(pw);
}

async function submitPendingSkillZip(password) {
  if (!SKILL_PENDING_ZIP) return;
  try {
    const r = await fetch('/api/skills/import_zip', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        filename: SKILL_PENDING_ZIP.filename,
        data_base64: SKILL_PENDING_ZIP.data_base64,
        password: password || null
      })
    });
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      renderSkillsList();
      closeAddSkillModal();
      showNativeNotify(tUi('Skill imported'));
    } else if (d && d.needs_password) {
      document.getElementById('addSkillPwBox').style.display = 'block';
      document.getElementById('addSkillPwInput').focus();
      if (d.invalid_password) setAddSkillError(tUi('Incorrect ZIP password'));
    } else {
      setAddSkillError(tUi((d && d.error) || 'No SKILL.md found inside the imported archive or folder'));
    }
  } catch (err) {
    setAddSkillError(String(err));
  }
}

async function loadSkillsList(forceSpin) {
  syncSkillsI18n();
  bindSkillDropzonesOnce();
  const refBtn = document.getElementById('skillsRefreshBtn');
  if (forceSpin && refBtn) refBtn.classList.add('is-spinning');
  try {
    const r = await fetch('/api/skills');
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      const dirEl = document.getElementById('skillsDirPath');
      if (dirEl && d.skills_dir) {
        dirEl.textContent = d.skills_dir;
        dirEl.title = d.skills_dir;
      }
      renderSkillsList();
    }
  } catch (e) {} finally {
    if (refBtn) {
      setTimeout(() => refBtn.classList.remove('is-spinning'), 250);
    }
  }
}

function renderSkillsList() {
  const list = document.getElementById('skillsList');
  if (!list) return;
  if (!SKILLS_CACHE.length) {
    list.innerHTML = `<div class="card-box" style="text-align:center;color:var(--text-dim);font-size:.8rem;padding:1.4rem;grid-column:1/-1;">${escapeHtml(tUi('No skills found in the skills folder yet. Drop a skill folder containing SKILL.md here or click Create Skill.'))}</div>`;
    return;
  }
  list.innerHTML = SKILLS_CACHE.map(s => {
    const badges = [
      s.is_builtin ? `<span class="badge" style="font-size:.64rem;background:color-mix(in srgb, var(--accent2) 15%, transparent);color:var(--accent2);border-color:color-mix(in srgb, var(--accent2) 30%, transparent);">${escapeHtml(tUi('Built-in'))}</span>` : '',
      (!s.is_builtin && s.has_scripts) ? '<span class="badge" style="font-size:.64rem;opacity:.85;">scripts/</span>' : '',
      (!s.is_builtin && s.has_references) ? '<span class="badge" style="font-size:.64rem;opacity:.85;">references/</span>' : ''
    ].filter(Boolean).join('');
    const delBtn = !s.is_builtin
      ? `<button type="button" class="prov-remove" title="${escapeHtml(tUi('Delete'))}" onclick="deleteSkillItem(event, '${escapeHtml(s.id)}')">${animDeleteIconSvg(14)}</button>`
      : '<span></span>';
    const editBtn = (!s.is_builtin && s.is_decia_created)
      ? `<button type="button" class="prov-btn-config" onclick="openSkillEditor('${escapeHtml(s.id)}')"><svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg><span>${escapeHtml(tUi('Edit'))}</span></button>`
      : '';
    return `
      <div class="prov-card-compact card-box skill-card" data-id="${escapeHtml(s.id)}">
        <div class="prov-card-header">
          <div style="display:flex;align-items:center;gap:.48rem;min-width:0;flex:1;">
            <span class="prov-dot ${s.enabled ? 'on' : ''}"></span>
            <span class="prov-name" style="font-weight:700;font-size:.86rem;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${escapeHtml(s.name)}">${escapeHtml(s.name)}</span>
          </div>
          <label class="switch" style="flex-shrink:0;" title="${escapeHtml(s.name)}">
            <input type="checkbox" ${s.enabled ? 'checked' : ''} onchange="toggleSkillEnabled('${escapeHtml(s.id)}', this.checked)">
            <span class="slider"></span>
          </label>
        </div>
        <div style="display:flex;align-items:center;gap:.35rem;flex-wrap:wrap;margin-top:.32rem;">
          <code style="font-size:.67rem;opacity:.68;background:rgba(255,255,255,0.05);padding:.1rem .38rem;border-radius:4px;">${escapeHtml(s.id)}${s.is_builtin ? '' : '/'}</code>
          ${badges}
        </div>
        <p class="skill-card-desc" title="${escapeHtml(s.description || '')}">${escapeHtml(s.description || '')}</p>
        <div class="prov-card-footer">
          ${delBtn}
          ${editBtn}
        </div>
      </div>`;
  }).join('');
}

async function toggleSkillEnabled(id, enabled) {
  const card = document.querySelector(`.skill-card[data-id="${id}"]`);
  if (card) {
    const dot = card.querySelector('.prov-dot');
    if (dot) dot.classList.toggle('on', !!enabled);
  }
  try {
    const r = await fetch('/api/skills/toggle', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, enabled })
    });
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : SKILLS_CACHE;
      showNativeNotify(tUi(enabled ? 'Skill enabled' : 'Skill disabled'));
    }
  } catch (e) {}
  if (Array.isArray(MCP_SERVERS)) {
    let changedMcp = false;
    MCP_SERVERS.forEach(m => {
      const isLinked = (m.linked_skill === id) || ((id === 'forma' || id === 'decia-kroma') && m.id === id);
      if (isLinked && Boolean(m.enabled) !== Boolean(enabled)) {
        m.enabled = !!enabled;
        changedMcp = true;
        const mCard = document.querySelector(`.mcp-card[data-id="${m.id}"]`);
        if (mCard) {
          const mChk = mCard.querySelector('.mcp-enabled-chk');
          if (mChk) mChk.checked = !!enabled;
          const mDot = mCard.querySelector('.prov-dot');
          if (mDot) mDot.classList.toggle('on', !!enabled);
        }
      }
    });
    if (changedMcp && typeof persistCurrentSettingsSilently === 'function') {
      persistCurrentSettingsSilently();
    }
  }
}

function classifySkillFileSubdir(filename) {
  return /\.(py|sh|js|ts|ps1|bat|cmd|rb|pl)$/i.test(filename) ? 'scripts' : 'references';
}

async function handleSkillFilesPicked(input) {
  if (input && input.files && input.files.length) {
    await appendSkillAttachedFiles(Array.from(input.files));
    input.value = '';
  }
}

async function appendSkillAttachedFiles(files) {
  for (const f of files) {
    if (f.size > 2 * 1024 * 1024) continue;
    const content = await f.text();
    const subdir = classifySkillFileSubdir(f.name);
    const idx = SKILL_ATTACHED_FILES.findIndex(x => x.name === f.name && x.subdir === subdir);
    if (idx >= 0) {
      SKILL_ATTACHED_FILES[idx].content = content;
    } else {
      SKILL_ATTACHED_FILES.push({ name: f.name, subdir, description: '', content });
    }
  }
  renderSkillAttachedFiles();
  scheduleSyncSkillSchema();
}

function renderSkillAttachedFiles() {
  const wrap = document.getElementById('skillAttachedFilesList');
  if (!wrap) return;
  if (!SKILL_ATTACHED_FILES.length) {
    wrap.innerHTML = '';
    return;
  }
  wrap.innerHTML = SKILL_ATTACHED_FILES.map((f, idx) => `
    <div class="skill-file-row" data-idx="${idx}">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:.5rem;">
        <div style="display:flex;align-items:center;gap:.3rem;min-width:0;">
          <code style="font-size:.73rem;font-weight:600;">${escapeHtml(f.subdir)}/${escapeHtml(f.name)}</code>
          <span class="req-star" title="Required">*</span>
        </div>
        <button type="button" class="dir-btn" style="padding:.12rem .42rem;font-size:.7rem;color:#ef4444;" onclick="removeSkillAttachedFile(${idx})">✕</button>
      </div>
      <textarea rows="2" maxlength="240" placeholder="${escapeHtml(tUi('Required description for this file...'))}" oninput="updateSkillFileDesc(${idx}, this.value, this)">${escapeHtml(f.description || '')}</textarea>
    </div>
  `).join('');
}

function updateSkillFileDesc(idx, val, inpEl) {
  if (!SKILL_ATTACHED_FILES[idx]) return;
  SKILL_ATTACHED_FILES[idx].description = val;
  if (inpEl && inpEl.closest('.skill-file-row')) {
    inpEl.closest('.skill-file-row').classList.toggle('missing-desc', !val.trim());
  }
  scheduleSyncSkillSchema();
}

function removeSkillAttachedFile(idx) {
  SKILL_ATTACHED_FILES.splice(idx, 1);
  renderSkillAttachedFiles();
  scheduleSyncSkillSchema();
}

function scheduleSyncSkillSchema() {
  clearTimeout(SKILL_SCHEMA_TIMER);
  SKILL_SCHEMA_TIMER = setTimeout(async () => {
    const bodyEl = document.getElementById('skillEditBody');
    if (!bodyEl) return;
    try {
      const r = await fetch('/api/skills/sync_schema', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ body: bodyEl.value || '', files: SKILL_ATTACHED_FILES })
      });
      const d = await r.json();
      if (d && d.ok && typeof d.body === 'string') {
        bodyEl.value = d.body;
      }
    } catch (e) {}
  }, 260);
}

async function openSkillEditor(id) {
  syncSkillsI18n();
  bindSkillDropzonesOnce();
  const modal = document.getElementById('addSkillModalOverlay');
  if (!modal) return;
  const box = document.getElementById('skillModalBox');
  if (box) box.classList.toggle('is-edit', !!id);
  const errEl = document.getElementById('createSkillErrMsg');
  errEl.style.display = 'none';
  errEl.textContent = '';
  const titleEl = document.getElementById('addSkillModalTitle');
  if (titleEl) titleEl.textContent = tUi(id ? 'Edit Skill' : 'Create Skill');
  document.getElementById('skillEditId').value = id || '';
  SKILL_ATTACHED_FILES = [];

  if (!id) {
    resetSkillCreateFields();
    switchSkillModalTab('create');
    modal.classList.add('open');
    return;
  }

  switchSkillModalTab('create');
  try {
    const r = await fetch('/api/skills/get', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id })
    });
    const d = await r.json();
    if (d && d.ok) {
      document.getElementById('skillEditName').value = d.name || '';
      document.getElementById('skillEditDesc').value = d.description || '';
      document.getElementById('skillEditBody').value = d.body || '';
      SKILL_ATTACHED_FILES = Array.isArray(d.files) ? d.files : [];
      renderSkillAttachedFiles();
      modal.classList.add('open');
    }
  } catch (e) {}
}

function closeSkillEditor() {
  saveSkillCreateDraftIfNeeded();
  const bEl = document.getElementById('skillEditBody');
  if (bEl) bEl.style.height = '';
  const modal = document.getElementById('addSkillModalOverlay');
  if (modal) modal.classList.remove('open');
}

async function saveSkillFromEditor() {
  const errEl = document.getElementById('createSkillErrMsg');
  errEl.style.display = 'none';
  const id = (document.getElementById('skillEditId').value || '').trim();
  const name = (document.getElementById('skillEditName').value || '').trim();
  const description = (document.getElementById('skillEditDesc').value || '').trim();
  const body = document.getElementById('skillEditBody').value || '';

  if (!name) {
    errEl.textContent = tUi('Skill name is required');
    errEl.style.display = 'block';
    return;
  }
  let missingIdx = -1;
  SKILL_ATTACHED_FILES.forEach((f, idx) => {
    const row = document.querySelector(`#skillAttachedFilesList .skill-file-row[data-idx="${idx}"]`);
    const empty = !(f.description || '').trim();
    if (row) row.classList.toggle('missing-desc', empty);
    if (empty && missingIdx < 0) missingIdx = idx;
  });
  if (missingIdx >= 0) {
    errEl.textContent = tUi('Please enter a description for every attached file');
    errEl.style.display = 'block';
    return;
  }

  try {
    const r = await fetch('/api/skills/save', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        id: id || null,
        name,
        description,
        body,
        files: SKILL_ATTACHED_FILES
      })
    });
    const d = await r.json();
    if (d && d.ok) {
      if (!id) _skillCreateDraft = null;
      const bEl = document.getElementById('skillEditBody');
      if (bEl) bEl.style.height = '';
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      const modal = document.getElementById('addSkillModalOverlay');
      if (modal) modal.classList.remove('open');
      renderSkillsList();
      showNativeNotify(tUi('Skill saved'));
    } else {
      errEl.textContent = (d && d.error) || 'Save failed';
      errEl.style.display = 'block';
    }
  } catch (e) {
    errEl.textContent = String(e);
    errEl.style.display = 'block';
  }
}

async function deleteSkillItem(ev, id) {
  const btn = ev.currentTarget;
  ev.stopPropagation();
  const skillObj = (SKILLS_CACHE || []).find(s => s.id === id);
  if (skillObj && skillObj.linked_mcp_id) {
    openDepDeleteModal({
      itemName: skillObj.name || id,
      depName: skillObj.linked_mcp_name || skillObj.linked_mcp_id,
      depSectionEn: 'MCP Servers',
      depSectionFa: 'سرورهای MCP',
      onConfirm: async () => {
        try {
          const r = await fetch('/api/skills/delete', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ id })
          });
          const d = await r.json();
          if (d && d.ok) {
            SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
            renderSkillsList();
            if (d.deleted_mcp_id) {
              MCP_SERVERS = (MCP_SERVERS || []).filter(x => x.id !== d.deleted_mcp_id);
              renderMcpServers();
              if (typeof loadRecommendedMcps === 'function') loadRecommendedMcps();
            }
            showNativeNotify(tUi('Skill deleted'));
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
  try {
    const r = await fetch('/api/skills/delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id })
    });
    const d = await r.json();
    if (d && d.ok) {
      SKILLS_CACHE = Array.isArray(d.skills) ? d.skills : [];
      renderSkillsList();
      if (d.deleted_mcp_id) {
        MCP_SERVERS = (MCP_SERVERS || []).filter(x => x.id !== d.deleted_mcp_id);
        renderMcpServers();
        if (typeof loadRecommendedMcps === 'function') loadRecommendedMcps();
      }
      showNativeNotify(tUi('Skill deleted'));
    }
  } catch (e) {}
}

async function openSkillsFolder() {
  try {
    await fetch('/api/skills/open_dir', { method: 'POST' });
  } catch (e) {}
}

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

function getNotifVolume(){
  const modal = document.getElementById('modal');
  if(modal && modal.classList.contains('open')){
    return pendingNotifVolume;
  }
  return savedNotifVolume;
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

function playTestChime(){
  playNotificationChime(pendingNotifVolume);
}

function notifVolumeLive(val){
  pendingNotifVolume = Math.max(0, Math.min(100, parseInt(val, 10) || 0));
  savedNotifVolume = pendingNotifVolume;
  try{ localStorage.setItem('decia_notif_volume', String(savedNotifVolume)); }catch(e){}
  const valEl = document.getElementById('notifVolumeVal');
  if(valEl) valEl.textContent = pendingNotifVolume + '%';
  if(typeof autoSaveSettings==='function') autoSaveSettings(false);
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

  updateNotifPermissionUI();
}

function initDesktopNotifications(){
  try{
    const saved = localStorage.getItem('decia_notifications');
    savedNotifEnabled = saved === null ? true : (saved === '1');
    const savedSound = localStorage.getItem('decia_notif_sound');
    savedNotifSound = savedSound === '1';
    const savedVol = localStorage.getItem('decia_notif_volume');
    savedNotifVolume = savedVol !== null ? Math.max(0, Math.min(100, parseInt(savedVol, 10) || 70)) : 70;
  }catch(e){}

  if(typeof LAST_SAVED_SETTINGS !== 'undefined' && LAST_SAVED_SETTINGS){
    if(LAST_SAVED_SETTINGS.desktop_notifications !== undefined && LAST_SAVED_SETTINGS.desktop_notifications !== null){
      savedNotifEnabled = !!LAST_SAVED_SETTINGS.desktop_notifications;
    }
    if(LAST_SAVED_SETTINGS.notification_sound !== undefined && LAST_SAVED_SETTINGS.notification_sound !== null){
      savedNotifSound = !!LAST_SAVED_SETTINGS.notification_sound;
    }
    if(LAST_SAVED_SETTINGS.notification_volume !== undefined && LAST_SAVED_SETTINGS.notification_volume !== null){
      savedNotifVolume = Math.max(0, Math.min(100, parseInt(LAST_SAVED_SETTINGS.notification_volume, 10) || 70));
    }
  }

  pendingNotifEnabled = savedNotifEnabled;
  pendingNotifSound = savedNotifSound;
  pendingNotifVolume = savedNotifVolume;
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
      const nameEl = activeRow.querySelector('.sess-name, .sess-title, span');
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

async function sendDesktopNotification(replyText, force, sessionTitle, durationMs){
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

  const sTitle = (sessionTitle || (!force ? await getActiveSessionTitle() : '') || '').trim();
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

function runChatSearch() {
  const input = document.getElementById('chatSearchInput');
  const counter = document.getElementById('chatSearchCounter');
  if (!input) return;

  const query = input.value.trim();
  clearSearchHighlights();
  CHAT_SEARCH_STATE.query = query;
  CHAT_SEARCH_STATE.matches = [];
  CHAT_SEARCH_STATE.currentIndex = -1;

  if (!query) {
    if (counter) counter.textContent = '';
    return;
  }

  const bubbles = Array.from(document.querySelectorAll('#messages .bubble:not(.empty-notice)'));
  const matches = [];

  bubbles.forEach(b => {
    const text = b.innerText || b.textContent || '';
    if (text.toLowerCase().includes(query.toLowerCase())) {
      const marks = highlightTextNodesInElement(b, query);
      b.classList.add('search-match-bubble');
      matches.push({ bubble: b, marks: marks });
    }
  });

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
  if (!input || !input.value.trim()) return;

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

    // Tab: Open / Toggle Sessions List (when not editing text in inputs)
    if (e.key === 'Tab') {
      const activeTag = (document.activeElement && document.activeElement.tagName) ? document.activeElement.tagName.toLowerCase() : '';
      const isEditable = activeTag === 'input' || activeTag === 'textarea' || (document.activeElement && document.activeElement.isContentEditable);
      if (!isEditable && (typeof isSlashCmdPopVisible !== 'function' || !isSlashCmdPopVisible())) {
        e.preventDefault();
        e.stopPropagation();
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

    if (e.key === 'Escape') {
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

/* ===== Uniform provider structure (current & future providers) =====
   PSTATE.providers mirrors the Rust ProviderCfg list; each card holds a
   decision section and an LLM section — every switch is EXCLUSIVE:
   activating one deactivates every other provider's same-role switch */
const PROVIDER_REGISTRY={
 'openrouter':{name:'OpenRouter',desc:'One key — decision endpoint + free LLMs',hasEndpoint:false,models:true},
 'opencode':{name:'OpenCode (Zen)',desc:'OpenCode Console personal API key (opencode.ai/console)',hasEndpoint:true,defaultEndpoint:'https://opencode.ai/zen/v1',models:true},
 'gemini':{name:'Google Gemini',desc:'Google AI Studio API Key (Free Tier + Gemini 2.5)',hasEndpoint:false,models:true},
 'groq':{name:'Groq',desc:'Ultra-fast inference API Key (Free Tier available)',hasEndpoint:false,models:true},
 'cerebras':{name:'Cerebras',desc:'High-speed Wafer-Scale API Key (Free Tier available)',hasEndpoint:false,models:true},
 'deepseek':{name:'DeepSeek',desc:'DeepSeek Chat & Reasoner API Key',hasEndpoint:false,models:true},
 'mistral':{name:'Mistral AI',desc:'Mistral & Codestral API Key',hasEndpoint:false,models:true},
 'openai':{name:'OpenAI',desc:'Official OpenAI API Key (GPT-4.1, o4-mini)',hasEndpoint:false,models:true},
 'xai':{name:'xAI (Grok)',desc:'Official xAI Grok API Key',hasEndpoint:false,models:true},
 'alibaba-qwen':{name:'Alibaba (Qwen)',desc:'DashScope-compatible decision + LLM endpoint',hasEndpoint:true,defaultEndpoint:'https://dashscope-intl.aliyuncs.com/compatible-mode/v1',models:true},
 'ollama':{name:'Ollama (Local)',desc:'Local Ollama OpenAI-compatible server',hasEndpoint:true,noKey:true,defaultEndpoint:'http://127.0.0.1:11434/v1',models:true},
 'lmstudio':{name:'LM Studio',desc:'Local LLM & Decision (OpenAI-compatible)',hasEndpoint:true,noKey:true,defaultEndpoint:'http://127.0.0.1:1234',models:true},
 'custom-openai':{name:'Custom OpenAI-Compatible',desc:'Any custom Base URL + optional API key',hasEndpoint:true,optionalKey:true,defaultEndpoint:'https://api.example.com/v1',models:true},
};
let PSTATE={providers:[]};
let PROV_MODELS_CACHE={};
let PROV_LAST_FOCUSED={};

function syncActiveModelNameFromState(){
  if (!PSTATE || !Array.isArray(PSTATE.providers)) return;
  const activeP = PSTATE.providers.find(p => p.active_llm && (p.llm_model || '').trim())
    || PSTATE.providers.find(p => p.active_llm)
    || PSTATE.providers.find(p => p.active_decision);
  const nameEl = document.getElementById('chatActiveModelName');
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const noModelText = tUi('No model configured');

  if (nameEl) {
    const otherLlms = PSTATE.providers.filter(p => !p.active_llm && (p.llm_model || '').trim());
    nameEl.style.cursor = otherLlms.length > 0 ? 'pointer' : '';
  }

  if (activeP) {
    const cleanModel = ((activeP.active_llm ? activeP.llm_model : activeP.decision_model) || '').trim();
    if (cleanModel) {
      if (nameEl) {
        nameEl.textContent = cleanModel;
        nameEl.title = cleanModel;
        nameEl.classList.remove('no-model');
      }
      if (typeof CCTX === 'object' && CCTX) {
        CCTX.active_model_name = cleanModel;
        CCTX.model = cleanModel;
        CCTX.has_model = true;
      }
      return;
    }
  }

  if (nameEl) {
    nameEl.textContent = noModelText;
    nameEl.title = noModelText;
    nameEl.classList.add('no-model');
  }
  if (typeof CCTX === 'object' && CCTX) {
    CCTX.active_model_name = '';
    CCTX.model = '';
    CCTX.has_model = false;
  }
}

function onChatModelNameClick(e){
  if (e) { e.preventDefault(); e.stopPropagation(); }
  if (!PSTATE || !Array.isArray(PSTATE.providers)) return;
  const items = [];
  let totalCount = 0;
  PSTATE.providers.forEach(p => {
    const pName = typeof provName === 'function' ? provName(p.id) : p.id;
    const primary = (p.llm_model || '').trim();
    const backups = Array.isArray(p.backup_llm_models) ? p.backup_llm_models.map(x => String(x || '').trim()).filter(Boolean) : [];
    const seenProv = new Set();
    if (primary) {
      seenProv.add(primary);
      totalCount++;
      const isCur = !!p.active_llm;
      items.push({
        label: primary + (pName ? (' · ' + pName) : ''),
        icon: isCur ? '<svg viewBox="0 0 24 24"><polyline points="20 6 9 17 4 12"/></svg>' : '',
        active: isCur,
        action: () => {
          if (isCur) return;
          PSTATE.providers.forEach(o => { o.active_llm = (o.id === p.id); });
          if (typeof renderProviders === 'function') renderProviders();
          syncActiveModelNameFromState();
          if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
        }
      });
    }
    backups.forEach((bMdl, bIdx) => {
      if (!bMdl || seenProv.has(bMdl)) return;
      seenProv.add(bMdl);
      totalCount++;
      items.push({
        label: bMdl + (pName ? (' · ' + pName) : ''),
        icon: '',
        active: false,
        action: () => {
          const prevPrimary = (p.llm_model || '').trim();
          p.llm_model = bMdl;
          if (!Array.isArray(p.backup_llm_models)) p.backup_llm_models = [];
          if (prevPrimary) {
            p.backup_llm_models[bIdx] = prevPrimary;
          } else {
            p.backup_llm_models.splice(bIdx, 1);
          }
          PSTATE.providers.forEach(o => { o.active_llm = (o.id === p.id); });
          if (typeof renderProviders === 'function') renderProviders();
          syncActiveModelNameFromState();
          if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
        }
      });
    });
  });
  if (totalCount < 2 || typeof showDeciaContextMenu !== 'function') return;

  const el = document.getElementById('chatActiveModelName');
  const rect = el ? el.getBoundingClientRect() : { left: e.clientX, top: e.clientY, width: 0 };
  const clickX = (e && typeof e.clientX === 'number' && e.clientX > 0)
    ? e.clientX
    : (rect.left + (rect.width || 0) / 2);
  showDeciaContextMenu(items, clickX, rect.top, { alignAbove: true, centerX: true });
}

function onModelInputFocus(id, role){
  PROV_LAST_FOCUSED[id] = role;
}

function provName(id){return (PROVIDER_REGISTRY[id]||{}).name||id;}

function providerIconSvg(id){
  const icons = {
    "openrouter": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" fill-rule=\"evenodd\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M18.654 3.87a5.087 5.087 0 110 10.174L23.7 19.09c.64.641.187 1.737-.72 1.737H8.48a8.479 8.479 0 010-16.958h10.175zM8.479 7.26a5.087 5.087 0 100 10.176 5.087 5.087 0 000-10.175z\"></path></svg>",
    "gemini": "<svg width=\"16\" height=\"16\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"#3186FF\"></path><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"url(#lobe_gemini_lobe-icons-gemini-0-_R_0_)\"></path><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"url(#lobe_gemini_lobe-icons-gemini-1-_R_0_)\"></path><path d=\"M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z\" fill=\"url(#lobe_gemini_lobe-icons-gemini-2-_R_0_)\"></path><defs><linearGradient gradientUnits=\"userSpaceOnUse\" id=\"lobe_gemini_lobe-icons-gemini-0-_R_0_\" x1=\"7\" x2=\"11\" y1=\"15.5\" y2=\"12\"><stop stop-color=\"#08B962\"></stop><stop offset=\"1\" stop-color=\"#08B962\" stop-opacity=\"0\"></stop></linearGradient><linearGradient gradientUnits=\"userSpaceOnUse\" id=\"lobe_gemini_lobe-icons-gemini-1-_R_0_\" x1=\"8\" x2=\"11.5\" y1=\"5.5\" y2=\"11\"><stop stop-color=\"#F94543\"></stop><stop offset=\"1\" stop-color=\"#F94543\" stop-opacity=\"0\"></stop></linearGradient><linearGradient gradientUnits=\"userSpaceOnUse\" id=\"lobe_gemini_lobe-icons-gemini-2-_R_0_\" x1=\"3.5\" x2=\"17.5\" y1=\"13.5\" y2=\"12\"><stop stop-color=\"#FABC12\"></stop><stop offset=\".46\" stop-color=\"#FABC12\" stop-opacity=\"0\"></stop></linearGradient></defs></svg>",
    "groq": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" fill-rule=\"evenodd\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M12.036 2c-3.853-.035-7 3-7.036 6.781-.035 3.782 3.055 6.872 6.908 6.907h2.42v-2.566h-2.292c-2.407.028-4.38-1.866-4.408-4.23-.029-2.362 1.901-4.298 4.308-4.326h.1c2.407 0 4.358 1.915 4.365 4.278v6.305c0 2.342-1.944 4.25-4.323 4.279a4.375 4.375 0 01-3.033-1.252l-1.851 1.818A7 7 0 0012.029 22h.092c3.803-.056 6.858-3.083 6.879-6.816v-6.5C18.907 4.963 15.817 2 12.036 2z\"></path></svg>",
    "cerebras": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path clip-rule=\"evenodd\" d=\"M14.121 2.701a9.299 9.299 0 000 18.598V22.7c-5.91 0-10.7-4.791-10.7-10.701S8.21 1.299 14.12 1.299V2.7zm4.752 3.677A7.353 7.353 0 109.42 17.643l-.901 1.074a8.754 8.754 0 01-1.08-12.334 8.755 8.755 0 0112.335-1.08l-.901 1.075zm-2.255.844a5.407 5.407 0 00-5.048 9.563l-.656 1.24a6.81 6.81 0 016.358-12.043l-.654 1.24zM14.12 8.539a3.46 3.46 0 100 6.922v1.402a4.863 4.863 0 010-9.726v1.402z\" fill=\"#F15A29\" fill-rule=\"evenodd\"></path><path d=\"M15.407 10.836a2.24 2.24 0 00-.51-.409 1.084 1.084 0 00-.544-.152c-.255 0-.483.047-.684.14a1.58 1.58 0 00-.84.912c-.074.203-.11.416-.11.631 0 .218.036.43.11.631a1.594 1.594 0 00.84.913c.2.093.43.14.684.14.216 0 .417-.046.602-.135.188-.09.35-.225.475-.392l.928 1.006c-.14.14-.3.261-.482.363a3.367 3.367 0 01-1.083.38c-.17.026-.317.04-.44.04a3.315 3.315 0 01-1.182-.21 2.825 2.825 0 01-.961-.597 2.816 2.816 0 01-.644-.929 2.987 2.987 0 01-.238-1.21c0-.444.08-.847.238-1.21.15-.35.368-.666.643-.929.278-.261.605-.464.962-.596a3.315 3.315 0 011.182-.21c.355 0 .712.068 1.072.204.361.138.685.36.944.649l-.962.97z\"></path></svg>",
    "deepseek": "<svg width=\"16\" height=\"16\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M23.748 4.482c-.254-.124-.364.113-.512.234-.051.039-.094.09-.137.136-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.156-.708-.311-.955-.65-.172-.241-.219-.51-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.093.172.187.129.323-.082.28-.18.552-.266.833-.055.179-.137.217-.329.14a5.526 5.526 0 01-1.736-1.18c-.857-.828-1.631-1.742-2.597-2.458a11.365 11.365 0 00-.689-.471c-.985-.957.13-1.743.388-1.836.27-.098.093-.432-.779-.428-.872.004-1.67.295-2.687.684a3.055 3.055 0 01-.465.137 9.597 9.597 0 00-2.883-.102c-1.885.21-3.39 1.102-4.497 2.623C.082 8.606-.231 10.684.152 12.85c.403 2.284 1.569 4.175 3.36 5.653 1.858 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.133-.284 4.994-1.86.47.234.962.327 1.78.397.63.059 1.236-.03 1.705-.128.735-.156.684-.837.419-.961-2.155-1.004-1.682-.595-2.113-.926 1.096-1.296 2.746-2.642 3.392-7.003.05-.347.007-.565 0-.845-.004-.17.035-.237.23-.256a4.173 4.173 0 001.545-.475c1.396-.763 1.96-2.015 2.093-3.517.02-.23-.004-.467-.247-.588zM11.581 18c-2.089-1.642-3.102-2.183-3.52-2.16-.392.024-.321.471-.235.763.09.288.207.486.371.739.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.167-1.361-.802-2.5-1.86-3.301-3.307-.774-1.393-1.224-2.887-1.298-4.482-.02-.386.093-.522.477-.592a4.696 4.696 0 011.529-.039c2.132.312 3.946 1.265 5.468 2.774.868.86 1.525 1.887 2.202 2.891.72 1.066 1.494 2.082 2.48 2.914.348.292.625.514.891.677-.802.09-2.14.11-3.054-.614zm1-6.44a.306.306 0 01.415-.287.302.302 0 01.2.288.306.306 0 01-.31.307.303.303 0 01-.304-.308zm3.11 1.596c-.2.081-.399.151-.59.16a1.245 1.245 0 01-.798-.254c-.274-.23-.47-.358-.552-.758a1.73 1.73 0 01.016-.588c.07-.327-.008-.537-.239-.727-.187-.156-.426-.199-.688-.199a.559.559 0 01-.254-.078c-.11-.054-.2-.19-.114-.358.028-.054.16-.186.192-.21.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.391.451.462.576.685.914.176.265.336.537.445.848.067.195-.019.354-.25.452z\" fill=\"#4D6BFE\"></path></svg>",
    "mistral": "<svg width=\"16\" height=\"16\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M3.428 3.4h3.429v3.428H3.428V3.4zm13.714 0h3.43v3.428h-3.43V3.4z\" fill=\"gold\"></path><path d=\"M3.428 6.828h6.857v3.429H3.429V6.828zm10.286 0h6.857v3.429h-6.857V6.828z\" fill=\"#FFAF00\"></path><path d=\"M3.428 10.258h17.144v3.428H3.428v-3.428z\" fill=\"#FF8205\"></path><path d=\"M3.428 13.686h3.429v3.428H3.428v-3.428zm6.858 0h3.429v3.428h-3.429v-3.428zm6.856 0h3.43v3.428h-3.43v-3.428z\" fill=\"#FA500F\"></path><path d=\"M0 17.114h10.286v3.429H0v-3.429zm13.714 0H24v3.429H13.714v-3.429z\" fill=\"#E10500\"></path></svg>",
    "openai": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" fill-rule=\"evenodd\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z\"></path></svg>",
    "xai": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" fill-rule=\"evenodd\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M6.469 8.776L16.512 23h-4.464L2.005 8.776H6.47zm-.004 7.9l2.233 3.164L6.467 23H2l4.465-6.324zM22 2.582V23h-3.659V7.764L22 2.582zM22 1l-9.952 14.095-2.233-3.163L17.533 1H22z\"></path></svg>",
    "alibaba-qwen": "<svg width=\"16\" height=\"16\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M19.713 2.825h-5.907c0-.251-.066-.503-.196-.728L12.819.728A1.46 1.46 0 0 0 11.559 0h-1.58c-.52 0-1 .275-1.26.728l-2.42 4.19a1.45 1.45 0 0 0 0 1.453l.791 1.37c.26.448.74.727 1.26.727h11.36c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-.79-1.37a1.46 1.46 0 0 0-1.26-.728zM.195 9.905l2.951 5.115a1.46 1.46 0 0 0-.531.531l-.791 1.37a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h4.84c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451L5.086 7.083a1.46 1.46 0 0 0-1.26-.728h-1.58c-.52 0-1 .276-1.26.728l-.79 1.37a1.45 1.45 0 0 0 0 1.452m15.888 13.367 2.951-5.115c.217.125.469.196.728.196h1.582c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-2.42-4.191a1.46 1.46 0 0 0-1.259-.728h-1.582c-.52 0-1 .276-1.259.728l-5.678 9.838a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h1.582c.52 0 1-.275 1.26-.728z\" fill=\"#082dff\"></path></svg>",
    "ollama": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" fill-rule=\"evenodd\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M7.905 1.09c.216.085.411.225.588.41.295.306.544.744.734 1.263.191.522.315 1.1.362 1.68a5.054 5.054 0 012.049-.636l.051-.004c.87-.07 1.73.087 2.48.474.101.053.2.11.297.17.05-.569.172-1.134.36-1.644.19-.52.439-.957.733-1.264a1.67 1.67 0 01.589-.41c.257-.1.53-.118.796-.042.401.114.745.368 1.016.737.248.337.434.769.561 1.287.23.934.27 2.163.115 3.645l.053.04.026.019c.757.576 1.284 1.397 1.563 2.35.435 1.487.216 3.155-.534 4.088l-.018.021.002.003c.417.762.67 1.567.724 2.4l.002.03c.064 1.065-.2 2.137-.814 3.19l-.007.01.01.024c.472 1.157.62 2.322.438 3.486l-.006.039a.651.651 0 01-.747.536.648.648 0 01-.54-.742c.167-1.033.01-2.069-.48-3.123a.643.643 0 01.04-.617l.004-.006c.604-.924.854-1.83.8-2.72-.046-.779-.325-1.544-.8-2.273a.644.644 0 01.18-.886l.009-.006c.243-.159.467-.565.58-1.12a4.229 4.229 0 00-.095-1.974c-.205-.7-.58-1.284-1.105-1.683-.595-.454-1.383-.673-2.38-.61a.653.653 0 01-.632-.371c-.314-.665-.772-1.141-1.343-1.436a3.288 3.288 0 00-1.772-.332c-1.245.099-2.343.801-2.67 1.686a.652.652 0 01-.61.425c-1.067.002-1.893.252-2.497.703-.522.39-.878.935-1.066 1.588a4.07 4.07 0 00-.068 1.886c.112.558.331 1.02.582 1.269l.008.007c.212.207.257.53.109.785-.36.622-.629 1.549-.673 2.44-.05 1.018.186 1.902.719 2.536l.016.019a.643.643 0 01.095.69c-.576 1.236-.753 2.252-.562 3.052a.652.652 0 01-1.269.298c-.243-1.018-.078-2.184.473-3.498l.014-.035-.008-.012a4.339 4.339 0 01-.598-1.309l-.005-.019a5.764 5.764 0 01-.177-1.785c.044-.91.278-1.842.622-2.59l.012-.026-.002-.002c-.293-.418-.51-.953-.63-1.545l-.005-.024a5.352 5.352 0 01.093-2.49c.262-.915.777-1.701 1.536-2.269.06-.045.123-.09.186-.132-.159-1.493-.119-2.73.112-3.67.127-.518.314-.95.562-1.287.27-.368.614-.622 1.015-.737.266-.076.54-.059.797.042zm4.116 9.09c.936 0 1.8.313 2.446.855.63.527 1.005 1.235 1.005 1.94 0 .888-.406 1.58-1.133 2.022-.62.375-1.451.557-2.403.557-1.009 0-1.871-.259-2.493-.734-.617-.47-.963-1.13-.963-1.845 0-.707.398-1.417 1.056-1.946.668-.537 1.55-.849 2.485-.849zm0 .896a3.07 3.07 0 00-1.916.65c-.461.37-.722.835-.722 1.25 0 .428.21.829.61 1.134.455.347 1.124.548 1.943.548.799 0 1.473-.147 1.932-.426.463-.28.7-.686.7-1.257 0-.423-.246-.89-.683-1.256-.484-.405-1.14-.643-1.864-.643zm.662 1.21l.004.004c.12.151.095.37-.056.49l-.292.23v.446a.375.375 0 01-.376.373.375.375 0 01-.376-.373v-.46l-.271-.218a.347.347 0 01-.052-.49.353.353 0 01.494-.051l.215.172.22-.174a.353.353 0 01.49.051zm-5.04-1.919c.478 0 .867.39.867.871a.87.87 0 01-.868.871.87.87 0 01-.867-.87.87.87 0 01.867-.872zm8.706 0c.48 0 .868.39.868.871a.87.87 0 01-.868.871.87.87 0 01-.867-.87.87.87 0 01.867-.872zM7.44 2.3l-.003.002a.659.659 0 00-.285.238l-.005.006c-.138.189-.258.467-.348.832-.17.692-.216 1.631-.124 2.782.43-.128.899-.208 1.404-.237l.01-.001.019-.034c.046-.082.095-.161.148-.239.123-.771.022-1.692-.253-2.444-.134-.364-.297-.65-.453-.813a.628.628 0 00-.107-.09L7.44 2.3zm9.174.04l-.002.001a.628.628 0 00-.107.09c-.156.163-.32.45-.453.814-.29.794-.387 1.776-.23 2.572l.058.097.008.014h.03a5.184 5.184 0 011.466.212c.086-1.124.038-2.043-.128-2.722-.09-.365-.21-.643-.349-.832l-.004-.006a.659.659 0 00-.285-.239h-.004z\"></path></svg>",
    "lmstudio": "<svg width=\"16\" height=\"16\" fill=\"currentColor\" fill-rule=\"evenodd\" style=\"flex:none;line-height:1\" viewBox=\"0 0 24 24\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M2.84 2a1.273 1.273 0 100 2.547h14.107a1.273 1.273 0 100-2.547H2.84zM7.935 5.33a1.273 1.273 0 000 2.548H22.04a1.274 1.274 0 000-2.547H7.935zM3.624 9.935c0-.704.57-1.274 1.274-1.274h14.106a1.274 1.274 0 010 2.547H4.898c-.703 0-1.274-.57-1.274-1.273zM1.273 12.188a1.273 1.273 0 100 2.547H15.38a1.274 1.274 0 000-2.547H1.273zM3.624 16.792c0-.704.57-1.274 1.274-1.274h14.106a1.273 1.273 0 110 2.547H4.898c-.703 0-1.274-.57-1.274-1.273zM13.029 18.849a1.273 1.273 0 100 2.547h9.698a1.273 1.273 0 100-2.547h-9.698z\" fill-opacity=\".3\"></path><path d=\"M2.84 2a1.273 1.273 0 100 2.547h10.287a1.274 1.274 0 000-2.547H2.84zM7.935 5.33a1.273 1.273 0 000 2.548H18.22a1.274 1.274 0 000-2.547H7.935zM3.624 9.935c0-.704.57-1.274 1.274-1.274h10.286a1.273 1.273 0 010 2.547H4.898c-.703 0-1.274-.57-1.274-1.273zM1.273 12.188a1.273 1.273 0 100 2.547H11.56a1.274 1.274 0 000-2.547H1.273zM3.624 16.792c0-.704.57-1.274 1.274-1.274h10.286a1.273 1.273 0 110 2.547H4.898c-.703 0-1.274-.57-1.274-1.273zM13.029 18.849a1.273 1.273 0 100 2.547h5.78a1.273 1.273 0 100-2.547h-5.78z\"></path></svg>",
    "opencode": "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"#38bdf8\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polyline points=\"7 8 3 12 7 16\"/><polyline points=\"17 8 21 12 17 16\"/><line x1=\"14\" y1=\"5\" x2=\"10\" y2=\"19\"/></svg>",
    "custom-openai": "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"#2dd4bf\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M12 22v-5\"/><path d=\"M9 8V2\"/><path d=\"M15 8V2\"/><path d=\"M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z\"/></svg>",
  };
  const svg = icons[id] || '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/></svg>';
  return '<span class="prov-icon-wrap" style="display:inline-flex;align-items:center;justify-content:center;flex-shrink:0;">' + svg + '</span>';
}
function escAttr(s){return String(s==null?'':s).replace(/&/g,'&amp;').replace(/"/g,'&quot;').replace(/</g,'&lt;');}function gv(id){const e=document.getElementById(id);return e?e.value:'';}
function pvGet(id,key){const p=PSTATE.providers.find(x=>x.id===id);return p?(p[key]!==undefined?p[key]:''):undefined;}
function newProvider(id){return {id:id,host:'',decision_model:'',llm_model:'',backup_llm_models:[],advisor_model:'',active_decision:false,active_llm:false,active_advisor:false,key_set:false};}

function pvSet(id,key,val){
const p=PSTATE.providers.find(x=>x.id===id);if(!p)return;
p[key]=val;
/* lmstudio unlocks its controls as soon as a host is typed */
if(id==='lmstudio'&&(key==='host'||key==='decision_host'))refreshProvGates(id);
}

function toggleRole(id,role,on){
PSTATE.providers.forEach(p=>{
if(p.id===id){if(role==='d')p.active_decision=on;else p.active_llm=on;}
else if(on){/* exclusive: only ONE active model per role across the list */
if(role==='d')p.active_decision=false;else p.active_llm=false;}
});
renderProviders();
syncActiveModelNameFromState();
if(typeof autoSaveSettings==='function') autoSaveSettings(true);
if(typeof refreshCtx==='function') setTimeout(refreshCtx, 80);
}
/* faint-red Remove with inline two-click confirm — NO browser confirm popup */
function removeProvider(ev,id){
  const btn=ev.currentTarget;
  ev.stopPropagation();
  if(btn.dataset.arm!=='1'){
    btn.dataset.arm='1';btn.classList.add('armed');
    btn.textContent = tUi('Confirm delete?');
    setTimeout(()=>{if(btn.dataset.arm==='1'){delete btn.dataset.arm;btn.classList.remove('armed');btn.innerHTML=animDeleteIconSvg(14);}},3800);
    return;
  }
  PSTATE.providers=PSTATE.providers.filter(x=>x.id!==id);
  renderProviders();
  syncActiveModelNameFromState();
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
  if(typeof refreshCtx==='function') setTimeout(refreshCtx, 80);
  fetch('/api/provider_delete',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id})}).catch(()=>{});
}

/* ---- compact provider card rendering ---- */
function renderProviders(){
  const host=document.getElementById('providerList');if(!host)return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if(!PSTATE.providers.length){
    host.innerHTML='<div class="card-box" style="text-align:center;color:var(--text-dim);font-size:.82rem;padding:2rem 1.4rem;grid-column:1/-1;">'
      + '<svg viewBox="0 0 24 24" width="32" height="32" stroke="var(--text-dim)" fill="none" stroke-width="1.6" style="margin-bottom:.5rem;opacity:.5;"><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 1v3M15 1v3M9 20v3M15 20v3M20 9h3M20 14h3M1 9h3M1 14h3"/></svg>'
      + '<div><span lang-en>No providers added yet — click “Add provider” above.</span><span lang-fa>هنوز ارائه‌دهنده‌ای اضافه نشده است — روی دکمه «افزودن ارائه‌دهنده» کلیک کنید.</span></div>'
      + '</div>';
    return;
  }
  host.innerHTML=PSTATE.providers.map(p=>provCard(p.id)).join('');
  updateAutoNamingDropdown();
}

function updateAutoNamingDropdown(savedVal){
  const sel = document.getElementById('autoNamingModelSelect');
  if(!sel) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const curVal = (savedVal !== undefined) ? (savedVal || '') : (sel.value || '');
  
  sel.innerHTML = '<option value="">' + tUi('Disable') + '</option>';
  
  const seen = new Set();
  (PSTATE.providers || []).forEach(p => {
    if(!p.active_llm) return;
    const pName = provName(p.id);

    const allMdls = [p.llm_model, ...(Array.isArray(p.backup_llm_models) ? p.backup_llm_models : [])];
    allMdls.forEach(rawM => {
      const m = (rawM || '').trim();
      if(m){
        const val = p.id ? (p.id + ':' + m) : m;
        if(!seen.has(val)){
          seen.add(val);
          const opt = document.createElement('option');
          opt.value = val;
          opt.textContent = m + (pName ? (' (' + pName + ')') : '');
          sel.appendChild(opt);
        }
      }
    });
  });

  if(curVal && curVal !== 'disable' && curVal !== 'disabled'){
    let matched = false;
    for(let i = 0; i < sel.options.length; i++){
      const optVal = sel.options[i].value;
      if(optVal === curVal || optVal.endsWith(':' + curVal) || curVal.endsWith(':' + optVal)){
        sel.selectedIndex = i;
        matched = true;
        break;
      }
    }
    if(!matched){
      const sepIdx = curVal.indexOf(':');
      const pid = sepIdx > 0 ? curVal.slice(0, sepIdx) : '';
      const mdl = sepIdx > 0 ? curVal.slice(sepIdx + 1) : curVal;
      const pObj = pid ? (PSTATE.providers || []).find(x => x.id === pid) : null;
      if(pObj && mdl){
        const pName = provName(pObj.id);
        const opt = document.createElement('option');
        opt.value = curVal;
        opt.textContent = mdl + (pName ? (' (' + pName + ')') : '');
        sel.appendChild(opt);
        sel.value = curVal;
        matched = true;
      }
    }
    if(!matched){
      sel.value = '';
      if(typeof autoSaveSettings === 'function'){
        autoSaveSettings(true);
      }
    }
  } else {
    sel.value = '';
  }
  if (typeof syncDeciaSelect === 'function') syncDeciaSelect(sel);
}

function onAutoNamingModelChange(val){
  if(typeof autoSaveSettings === 'function'){
    autoSaveSettings(true);
  }
}

function provCard(id){
  const r=PROVIDER_REGISTRY[id]||{name:id,desc:''};
  const p=PSTATE.providers.find(x=>x.id===id)||newProvider(id);
  const on=!!(p.active_decision||p.active_llm||p.active_advisor);
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  let roleBadges='';
  if(p.active_decision){
    roleBadges+='<span class="prov-role-badge" title="Active Decision Model" data-tip-en="Active Decision Model" data-tip-fa="مدل تصمیم‌گیر فعال"><svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2.2;"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg></span>';
  }
  if(p.active_llm){
    roleBadges+='<span class="prov-role-badge" title="Active LLM Model" data-tip-en="Active LLM Model" data-tip-fa="مدل LLM فعال"><svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2.2;"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg></span>';
  }
  if(p.active_advisor){
    roleBadges+='<span class="prov-role-badge" title="Active Advisor Model" data-tip-en="Active Advisor Model" data-tip-fa="مدل Advisor فعال"><svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2.2;"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/></svg></span>';
  }
  const badgesWrap=roleBadges?'<span class="prov-badges-wrap">'+roleBadges+'</span>':'';
  const keyText = r.noKey ? (p.host || r.defaultEndpoint || 'Local') : (r.optionalKey ? (p.host || (p.key_set ? tUi('Key Set') : 'Custom URL')) : (p.key_set ? tUi('Key Set') : tUi('No Key')));
  const keyGood = (r.noKey || r.optionalKey) ? Boolean((p.host || '').trim() || p.key_set || r.noKey) : !!p.key_set;

  let h='<div class="prov-card-compact card-box" data-id="'+id+'">';
  h+='<div class="prov-card-header">';
  h+='  <div style="display:flex;align-items:center;gap:.5rem;min-width:0;flex:1;">';
  h+='    <span class="prov-dot '+(on?'on':'')+'" title="'+(on?'Active':'Inactive')+'"></span>';
  h+='    '+providerIconSvg(id);
  h+='    <span class="prov-name" style="font-weight:700;font-size:0.9rem;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">'+r.name+'</span>';
  h+='  </div>';
  if(badgesWrap){
    h+=badgesWrap;
  }
  h+='</div>';
  h+='<p class="prov-card-desc" style="font-size:0.73rem;color:var(--text-dim);margin:0.42rem 0 0.65rem 0;line-height:1.4;flex:1;">'+r.desc+'</p>';
  h+='<div class="prov-card-badges-grid">';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">'+tUi('Auth Key')+'</span>';
  h+='    <span class="chip-val '+(keyGood?'good':'warn')+'" title="'+escAttr(keyText)+'">'+escapeHtml(keyText)+'</span>';
  h+='  </div>';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">'+tUi('Decision')+'</span>';
  h+='    <span class="chip-val '+(p.active_decision?'active-role':'')+'" title="'+escAttr(p.active_decision?(p.decision_model||'Active'):tUi('Off'))+'">'+(p.active_decision?escapeHtml(p.decision_model||'Active'):tUi('Off'))+'</span>';
  h+='  </div>';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">Advisor</span>';
  h+='    <span class="chip-val '+(p.active_advisor?'active-role':'')+'" title="'+escAttr(p.active_advisor?(p.advisor_model||'Active'):tUi('Off'))+'">'+(p.active_advisor?escapeHtml(p.advisor_model||'Active'):tUi('Off'))+'</span>';
  h+='  </div>';
  h+='  <div class="prov-meta-chip">';
  h+='    <span class="chip-lbl">'+tUi('LLM Model')+'</span>';
  h+='    <span class="chip-val '+(p.active_llm?'active-role':'')+'" title="'+escAttr(p.active_llm?(p.llm_model||'Active'):tUi('Off'))+'">'+(p.active_llm?escapeHtml(p.llm_model||'Active'):tUi('Off'))+'</span>';
  h+='  </div>';
  h+='</div>';
  h+='<div class="prov-card-footer">';
  h+='  <button type="button" class="prov-remove" title="'+escAttr(tUi('Delete'))+'" onclick="removeProvider(event,\''+id+'\')">'+animDeleteIconSvg(14)+'</button>';
  h+='  <button type="button" class="prov-btn-config" onclick="openProviderConfigModal(\''+id+'\', false)">';
  h+='    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>';
  h+='    <span>'+tUi('Settings')+'</span>';
  h+='  </button>';
  h+='</div>';
  h+='</div>';
  return h;
}

/* ---- Dedicated Provider Config Modal (Unified Add / Edit) ---- */
let CUR_CONFIG_PROV_ID = null;
let CUR_CONFIG_IS_NEW = false;

function openProviderConfigModal(id, isNew){
  CUR_CONFIG_PROV_ID = id;
  CUR_CONFIG_IS_NEW = !!isNew;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const r = PROVIDER_REGISTRY[id] || { name: id, desc: '' };
  const p = isNew ? newProvider(id) : (PSTATE.providers.find(x => x.id === id) || newProvider(id));

  const ov = document.getElementById('provConfigOverlay');
  const titleEl = document.getElementById('provConfigTitle');
  const bodyEl = document.getElementById('provConfigBody');
  const saveBtnText = document.getElementById('provConfigSaveBtnText');
  if(!ov || !bodyEl) return;

  titleEl.textContent = isNew 
    ? tUi('Add Provider: {name}', { name: r.name })
    : tUi('Configure: {name}', { name: r.name });

  saveBtnText.textContent = isNew
    ? tUi('Add Provider')
    : tUi('Save Settings');

  let h = '';

  // API Key / Host section
  if (r.noKey) {
    const defUrl = r.defaultEndpoint || 'http://127.0.0.1:1234';
    h += '<div class="field"><label class="opt-title" style="font-size:.82rem;font-weight:700;">'
      + '<svg class="opt-icon" style="width:14px;height:14px;" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>'
      + '<span>' + tUi('Base Server URL (Required)') + '</span>'
      + '</label><input id="pcm-host" name="pcm_host_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" value="' + escAttr(p.host || defUrl) + '" placeholder="' + escAttr(defUrl) + '" />'
      + '<p class="field-tip hint" style="font-size:0.72rem;color:var(--text-dim);opacity:0.75;margin-top:0.35rem;margin-bottom:0;line-height:1.45;font-weight:400;">' + tUi('Local server URL (default: {url}).', { url: defUrl }) + '</p></div>';
  } else {
    if (r.hasEndpoint) {
      const defEp = r.defaultEndpoint || '';
      const epReq = !!r.optionalKey;
      h += '<div class="field" style="margin-bottom:.5rem;"><label class="opt-title" style="font-size:.82rem;font-weight:700;">'
        + '<svg class="opt-icon" style="width:14px;height:14px;" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>'
        + '<span>' + tUi(epReq ? 'Base URL (Required)' : 'Custom Base URL (Optional)') + '</span>'
        + '</label><input id="pcm-host" name="pcm_host_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" value="' + escAttr(p.host || '') + '" placeholder="' + escAttr(defEp) + '" />'
        + '<p class="field-tip hint" style="font-size:0.72rem;color:var(--text-dim);opacity:0.75;margin-top:0.35rem;margin-bottom:0;line-height:1.45;font-weight:400;">' + tUi(epReq ? 'Enter your OpenAI-compatible Base URL.' : 'Leave empty to use the official provider endpoint.') + '</p></div>';
    }
    const keyReq = isNew && !r.optionalKey;
    h += '<div class="field"><label class="opt-title" style="font-size:.82rem;font-weight:700;">'
      + '<svg class="opt-icon" style="width:14px;height:14px;" viewBox="0 0 24 24"><circle cx="7.5" cy="15.5" r="5.5"/><path d="m21 2-9.6 9.6M15.5 7.5l3 3M18.5 4.5l3 3"/></svg>'
      + '<span>' + tUi(keyReq ? 'API Key (Required)' : (r.optionalKey ? 'API Key (Optional)' : 'API Key')) + '</span>'
      + (p.key_set ? (' <span style="font-size:.72rem;color:#10b981;font-weight:600;margin-inline-start:.4rem;display:inline-flex;align-items:center;gap:3px;">' + checkIconSvg(12) + '<span>' + tUi('Configured') + '</span></span>') : '')
      + '</label><div class="pw-wrap"><input id="pcm-key" name="pcm_key_' + id + '" type="password" placeholder="' + (p.key_set ? tUi('Enter new key to replace…') : tUi('Enter provider API key…')) + '" autocomplete="new-password" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" /><button type="button" class="pw-eye-btn" onclick="togglePwVisibility(this)" aria-label="Toggle password"><svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg></button></div>'
      + '<p class="field-tip hint" style="font-size:0.72rem;color:var(--text-dim);opacity:0.75;margin-top:0.35rem;margin-bottom:0;line-height:1.45;font-weight:400;">' + tUi('Key is stored encrypted locally and never transmitted elsewhere.') + '</p></div>';
  }

  // Decision model section
  if (!r.noDecision) {
    const isDecActive = !!p.active_decision;
    h += '<div class="prov-role ' + (isDecActive ? 'active' : 'inactive') + '" id="pcm-role-d" style="margin-top:.8rem;">'
      + '<div class="prov-role-head">'
      + '  <span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg><span>' + tUi('Decision Model') + '</span></span>'
      + '  <label class="switch" title="Activate Decision"><input type="checkbox" id="pcm-swd" ' + (isDecActive ? 'checked' : '') + ' onchange="document.getElementById(\'pcm-role-d\').className=\'prov-role \' + (this.checked?\'active\':\'inactive\')"><span class="slider"></span></label>'
      + '</div>'
      + '<div class="field"><label>' + tUi('Model Name') + '</label>'
      + '<div style="display:flex;gap:.5rem;">'
      + '  <input id="pcm-dm" name="pcm_dm_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" class="prov-drop-target" style="flex:1;" value="' + escAttr(p.decision_model || '') + '" placeholder="' + tUi('Enter decision model or drag from list…') + '" onfocus="PROV_LAST_FOCUSED[\'modal\']=\'dm\'" ondragover="event.preventDefault();this.classList.add(\'model-drop-hover\');event.dataTransfer.dropEffect=\'copy\';" ondragleave="this.classList.remove(\'model-drop-hover\');" ondrop="event.preventDefault();this.classList.remove(\'model-drop-hover\');const m=event.dataTransfer.getData(\'text/plain\')||event.dataTransfer.getData(\'decia/model-name\');if(m){this.value=m;PROV_LAST_FOCUSED[\'modal\']=\'dm\';this.classList.add(\'flash-applied\');setTimeout(()=>this.classList.remove(\'flash-applied\'),400);}" />'
      + '  <button type="button" class="link-btn prov-test" onclick="testProviderInModal(\'decision\', this)">' + tUi('Test') + '</button>'
      + '</div></div></div>';
  }

  // LLM model section (with embedded Use Advisor subsection at the bottom)
  const isLlmActive = !!p.active_llm;
  const isAdvActive = !!p.active_advisor;
  h += '<div class="prov-role ' + (isLlmActive ? 'active' : 'inactive') + '" id="pcm-role-l" style="margin-top:.8rem;">'
    + '<div class="prov-role-head">'
    + '  <span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg><span>' + tUi('LLM Model') + '</span></span>'
    + '  <label class="switch" title="Activate LLM"><input type="checkbox" id="pcm-swl" ' + (isLlmActive ? 'checked' : '') + ' onchange="document.getElementById(\'pcm-role-l\').className=\'prov-role \' + (this.checked?\'active\':\'inactive\')"><span class="slider"></span></label>'
    + '</div>'
    + '<div class="field"><label>' + tUi('Model Name') + '</label>'
    + '<div id="pcm-backup-list" class="pcm-backup-list" style="margin-top:0;"></div>'
    + '<div class="pcm-backup-divider prov-drop-target" id="pcm-backup-divider">'
    + '  <button type="button" id="pcm-backup-add-btn" class="pcm-backup-add-btn" onclick="addPcmBackupRow(\'\')" title="' + tUi('Add spare LLM model') + '">+</button>'
    + '</div>'
    + '</div>'
    + '<div id="pcm-role-a" style="margin-top:.85rem;padding-top:.75rem;border-top:1px solid rgba(255,255,255,0.08);">'
    + '  <div class="prov-role-head">'
    + '    <span class="opt-title"><svg class="opt-icon" viewBox="0 0 24 24"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/></svg><span>' + tUi('Use Advisor') + '</span></span>'
    + '    <label class="switch" title="Use Advisor"><input type="checkbox" id="pcm-swa" ' + (isAdvActive ? 'checked' : '') + ' onchange="const f=document.getElementById(\'pcm-advisor-fields\');if(f)f.style.display=this.checked?\'block\':\'none\';"><span class="slider"></span></label>'
    + '  </div>'
    + '  <p style="font-size:0.71rem;color:var(--text-dim);margin:0.25rem 0 0.45rem 0;line-height:1.4;">' + tUi('Stronger frontier model for on-demand strategic consultation (requires at least one active LLM Model).') + '</p>'
    + '  <div id="pcm-advisor-fields" class="field" style="display:' + (isAdvActive ? 'block' : 'none') + ';"><label>' + tUi('Advisor Model Name') + '</label>'
    + '  <div style="display:flex;gap:.5rem;">'
    + '    <input id="pcm-am" name="pcm_am_' + id + '" autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" data-form-type="other" aria-autocomplete="none" class="prov-drop-target" style="flex:1;" value="' + escAttr(p.advisor_model || '') + '" placeholder="' + tUi('Enter advisor model or drag from list…') + '" onfocus="PROV_LAST_FOCUSED[\'modal\']=\'am\'" ondragover="event.preventDefault();this.classList.add(\'model-drop-hover\');event.dataTransfer.dropEffect=\'copy\';" ondragleave="this.classList.remove(\'model-drop-hover\');" ondrop="event.preventDefault();this.classList.remove(\'model-drop-hover\');const m=event.dataTransfer.getData(\'text/plain\')||event.dataTransfer.getData(\'decia/model-name\');if(m){this.value=m;PROV_LAST_FOCUSED[\'modal\']=\'am\';this.classList.add(\'flash-applied\');setTimeout(()=>this.classList.remove(\'flash-applied\'),400);}" />'
    + '    <button type="button" class="link-btn prov-test" onclick="testProviderInModal(\'advisor\', this)">' + tUi('Test') + '</button>'
    + '  </div></div>'
    + '</div>'
    + '</div>';

  // Available models list box
  if (r.models) {
    h += '<div class="models-box show" style="margin-top:.8rem;">'
      + '<div class="m-head"><span class="m-title">' + tUi('Available Models') + '</span>'
      + '<div class="m-head-actions">'
      + '<div class="m-search-wrap" id="pcm-ms-wrap">'
      + '<div class="m-search-bar" onclick="if(!document.getElementById(\'pcm-ms-wrap\').classList.contains(\'open\'))toggleModalModelSearch(\'' + id + '\')">'
      + '<button type="button" id="pcm-ms-btn" class="m-search-btn" onclick="event.stopPropagation();toggleModalModelSearch(\'' + id + '\')" title="' + tUi('Search models') + '" aria-label="' + tUi('Search models') + '"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg></button>'
      + '<input id="pcm-ms-in" class="m-search-input" type="text" autocomplete="off" spellcheck="false" placeholder="' + tUi('Search loaded models…') + '" oninput="onModalModelSearchInput(\'' + id + '\', this.value)" onkeydown="if(event.key===\'Escape\'){event.stopPropagation();clearModalModelSearch(\'' + id + '\', true);}" />'
      + '<button type="button" class="m-search-close-btn" onclick="event.stopPropagation();clearModalModelSearch(\'' + id + '\', true)" title="×">✕</button>'
      + '</div></div>'
      + '<button type="button" class="link-btn prov-loadbtn" onclick="loadModelsForModal()"><svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/></svg><span>' + tUi('Load list') + '</span></button>'
      + '</div></div>'
      + '<div id="pcm-ml" class="m-list" style="margin-top:.4rem;"></div>'
      + '<div id="pcm-mf" class="m-foot" style="margin-top:.4rem;display:none;"></div></div>';
  }

  bodyEl.innerHTML = h;
  addPcmBackupRow(p.llm_model || '', true);
  if (Array.isArray(p.backup_llm_models)) {
    p.backup_llm_models.slice(0, 20).forEach(m => addPcmBackupRow(m, true));
  }
  syncPcmLlmRoles();
  const bDiv = document.getElementById('pcm-backup-divider');
  const bBtn = document.getElementById('pcm-backup-add-btn');
  if (bDiv) {
    bDiv.addEventListener('dragenter', ev => {
      ev.preventDefault();
      if (bBtn) bBtn.classList.add('drop-hover');
    });
    bDiv.addEventListener('dragover', ev => {
      ev.preventDefault();
      if (ev.dataTransfer) ev.dataTransfer.dropEffect = 'copy';
      if (bBtn) bBtn.classList.add('drop-hover');
    });
    bDiv.addEventListener('dragleave', ev => {
      if (!bDiv.contains(ev.relatedTarget)) {
        if (bBtn) bBtn.classList.remove('drop-hover');
      }
    });
    bDiv.addEventListener('drop', ev => {
      ev.preventDefault();
      ev.stopPropagation();
      document.body.classList.remove('is-dragging-model');
      if (bBtn) bBtn.classList.remove('drop-hover');
      const m = (ev.dataTransfer && (ev.dataTransfer.getData('text/plain') || ev.dataTransfer.getData('decia/model-name'))) || '';
      const trimmed = m.trim();
      if (trimmed) {
        addPcmBackupRow(trimmed, true);
        const list = document.getElementById('pcm-backup-list');
        const lastInp = list && list.lastElementChild ? list.lastElementChild.querySelector('.pcm-backup-input') : null;
        if (lastInp) {
          lastInp.classList.add('flash-applied');
          setTimeout(() => lastInp.classList.remove('flash-applied'), 400);
        }
      }
    });
  }
  ov.classList.add('open');

  if (PROV_MODELS_CACHE[id]) {
    renderProviderModelsForModal(id);
  }
}

function closeProviderConfigModal(){
  const ov = document.getElementById('provConfigOverlay');
  if (ov) ov.classList.remove('open');
  CUR_CONFIG_PROV_ID = null;
  CUR_CONFIG_IS_NEW = false;
}

function submitProviderConfigModal(){
  const id = CUR_CONFIG_PROV_ID;
  if (!id) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const r = PROVIDER_REGISTRY[id] || { name: id };
  const keyInput = document.getElementById('pcm-key');
  const hostInput = document.getElementById('pcm-host');
  const dmInput = document.getElementById('pcm-dm');
  const lmInput = document.getElementById('pcm-lm');
  const amInput = document.getElementById('pcm-am');
  const swdInput = document.getElementById('pcm-swd');
  const swlInput = document.getElementById('pcm-swl');
  const swaInput = document.getElementById('pcm-swa');

  const typedKey = keyInput ? keyInput.value.trim() : '';
  const typedHost = hostInput ? hostInput.value.trim() : '';

  if (CUR_CONFIG_IS_NEW) {
    if (r.noKey || r.optionalKey) {
      if (!typedHost) {
        showNativeNotify(tUi('Base URL is required'));
        if (hostInput) hostInput.focus();
        return;
      }
    } else {
      if (!typedKey) {
        showNativeNotify(tUi('API Key is required'));
        if (keyInput) keyInput.focus();
        return;
      }
    }

    const p = newProvider(id);
    p.host = typedHost || p.host;
    if (dmInput) p.decision_model = dmInput.value.trim();
    if (lmInput) p.llm_model = lmInput.value.trim();
    p.backup_llm_models = collectPcmBackupModels();
    if (amInput) p.advisor_model = amInput.value.trim();
    p.active_decision = swdInput ? swdInput.checked : false;
    p.active_llm = swlInput ? swlInput.checked : false;
    p.active_advisor = swaInput ? swaInput.checked : false;

    const hasAnyLlm = p.active_llm || PSTATE.providers.some(other => other.id !== id && !!other.active_llm);
    if (p.active_advisor && !hasAnyLlm) {
      showNativeNotify(tUi('At least one active LLM Model is required to enable Advisor'));
      return;
    }

    if (p.active_decision) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_decision = false; });
    }
    if (p.active_llm) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_llm = false; });
    }
    if (p.active_advisor) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_advisor = false; });
    }

    if (typedKey) {
      p.key_set = true;
      fetch('/api/provider_key', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id: id, key: typedKey })
      }).catch(() => {});
    }

    PSTATE.providers.push(p);
    closeProviderConfigModal();
    renderProviders();
    syncActiveModelNameFromState();
    if(typeof autoSaveSettings==='function') autoSaveSettings(true);
    showNativeNotify(tUi('{name} provider added successfully', { name: r.name }));
  } else {
    const p = PSTATE.providers.find(x => x.id === id);
    if (!p) return;
    if (hostInput) p.host = typedHost;
    if (dmInput) p.decision_model = dmInput.value.trim();
    if (lmInput) p.llm_model = lmInput.value.trim();
    p.backup_llm_models = collectPcmBackupModels();
    if (amInput) p.advisor_model = amInput.value.trim();

    const newDec = swdInput ? swdInput.checked : false;
    const newLlm = swlInput ? swlInput.checked : false;
    const newAdv = swaInput ? swaInput.checked : false;

    const hasAnyLlm = newLlm || PSTATE.providers.some(other => other.id !== id && !!other.active_llm);
    if (newAdv && !hasAnyLlm) {
      showNativeNotify(tUi('At least one active LLM Model is required to enable Advisor'));
      return;
    }

    if (newDec) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_decision = false; });
      p.active_decision = true;
    } else {
      p.active_decision = false;
    }

    if (newLlm) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_llm = false; });
      p.active_llm = true;
    } else {
      p.active_llm = false;
    }

    if (newAdv) {
      PSTATE.providers.forEach(other => { if (other.id !== id) other.active_advisor = false; });
      p.active_advisor = true;
    } else {
      p.active_advisor = false;
    }

    if (typedKey) {
      p.key_set = true;
      fetch('/api/provider_key', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id: id, key: typedKey })
      }).catch(() => {});
    }

    closeProviderConfigModal();
    renderProviders();
    syncActiveModelNameFromState();
    if(typeof autoSaveSettings==='function') autoSaveSettings(true);
    showNativeNotify(tUi('{name} settings updated', { name: r.name }));
  }
}

function updatePcmBackupAddBtn(){
  const list = document.getElementById('pcm-backup-list');
  const btn = document.getElementById('pcm-backup-add-btn');
  if (!list || !btn) return;
  const rows = list.querySelectorAll('.pcm-backup-row').length;
  btn.disabled = Math.max(0, rows - 1) >= 20;
}

function syncPcmLlmRoles(){
  const list = document.getElementById('pcm-backup-list');
  if (!list) return;
  const rows = Array.from(list.querySelectorAll('.pcm-backup-row'));
  const hasBackups = rows.length > 1;
  rows.forEach((row, idx) => {
    const isPrimary = idx === 0;
    const grip = row.querySelector('.pcm-backup-grip');
    const inp = row.querySelector('.pcm-backup-input');
    const remBtn = row.querySelector('.pcm-backup-remove');
    row.classList.toggle('is-primary', isPrimary);
    if (grip) grip.style.display = hasBackups ? 'inline-flex' : 'none';
    if (remBtn) remBtn.style.display = isPrimary ? 'none' : '';
    if (inp) {
      if (isPrimary) {
        inp.id = 'pcm-lm';
        inp.placeholder = tUi('Enter LLM model or drag from list…');
      } else {
        if (inp.id === 'pcm-lm') inp.removeAttribute('id');
        inp.placeholder = tUi('Enter spare LLM model or drag from list…');
      }
    }
  });
  updatePcmBackupAddBtn();
}

function collectPcmBackupModels(){
  const list = document.getElementById('pcm-backup-list');
  if (!list) return [];
  const out = [];
  const rows = Array.from(list.querySelectorAll('.pcm-backup-row'));
  rows.slice(1).forEach(row => {
    const inp = row.querySelector('.pcm-backup-input');
    const v = inp ? (inp.value || '').trim() : '';
    if (v) out.push(v);
  });
  return out.slice(0, 20);
}

function removePcmBackupRow(btn){
  const row = btn && btn.closest ? btn.closest('.pcm-backup-row') : null;
  if (row && !row.classList.contains('is-primary')) row.remove();
  syncPcmLlmRoles();
}

function addPcmBackupRow(val, skipFocus){
  const list = document.getElementById('pcm-backup-list');
  if (!list) return;
  if (list.querySelectorAll('.pcm-backup-row').length >= 21) {
    updatePcmBackupAddBtn();
    return;
  }
  const row = document.createElement('div');
  row.className = 'pcm-backup-row';

  const grip = document.createElement('span');
  grip.className = 'pcm-backup-grip';
  grip.title = tUi('Drag to reorder');
  grip.innerHTML = '<svg width="12" height="14" viewBox="0 0 12 16" fill="currentColor" aria-hidden="true"><circle cx="3.5" cy="3" r="1.3"/><circle cx="8.5" cy="3" r="1.3"/><circle cx="3.5" cy="8" r="1.3"/><circle cx="8.5" cy="8" r="1.3"/><circle cx="3.5" cy="13" r="1.3"/><circle cx="8.5" cy="13" r="1.3"/></svg>';
  grip.addEventListener('pointerdown', e => startPcmBackupDrag(e, row, list));

  const inp = document.createElement('input');
  inp.type = 'text';
  inp.className = 'prov-drop-target pcm-backup-input';
  inp.autocomplete = 'off';
  inp.setAttribute('autocorrect', 'off');
  inp.setAttribute('autocapitalize', 'off');
  inp.spellcheck = false;
  inp.setAttribute('data-form-type', 'other');
  inp.setAttribute('aria-autocomplete', 'none');
  inp.value = val || '';
  inp.placeholder = tUi('Enter spare LLM model or drag from list…');
  inp.addEventListener('focus', () => {
    PROV_LAST_FOCUSED['modal'] = row.classList.contains('is-primary') ? 'lm' : 'backup';
    PROV_LAST_FOCUSED['modalEl'] = inp;
  });
  inp.addEventListener('dragover', ev => {
    ev.preventDefault();
    inp.classList.add('model-drop-hover');
    ev.dataTransfer.dropEffect = 'copy';
  });
  inp.addEventListener('dragleave', () => inp.classList.remove('model-drop-hover'));
  inp.addEventListener('drop', ev => {
    ev.preventDefault();
    inp.classList.remove('model-drop-hover');
    const m = ev.dataTransfer.getData('text/plain') || ev.dataTransfer.getData('decia/model-name');
    if (m) {
      inp.value = m;
      PROV_LAST_FOCUSED['modal'] = row.classList.contains('is-primary') ? 'lm' : 'backup';
      PROV_LAST_FOCUSED['modalEl'] = inp;
      inp.classList.add('flash-applied');
      setTimeout(() => inp.classList.remove('flash-applied'), 400);
    }
  });

  const testBtn = document.createElement('button');
  testBtn.type = 'button';
  testBtn.className = 'link-btn prov-test';
  testBtn.textContent = tUi('Test');
  testBtn.onclick = () => testBackupLlmInModal(testBtn);

  const remBtn = document.createElement('button');
  remBtn.type = 'button';
  remBtn.className = 'pcm-backup-remove';
  remBtn.title = tUi('Remove');
  remBtn.textContent = '×';
  remBtn.onclick = () => removePcmBackupRow(remBtn);

  row.appendChild(grip);
  row.appendChild(inp);
  row.appendChild(testBtn);
  row.appendChild(remBtn);
  list.appendChild(row);
  syncPcmLlmRoles();
  if (!skipFocus) inp.focus();
}

function startPcmBackupDrag(e, row, list){
  if (e.button !== 0 && e.pointerType === 'mouse') return;
  e.preventDefault();
  row.classList.add('is-dragging');
  const reducedMotion = () => document.documentElement.getAttribute('data-reduced-motion') === '1';

  const onMove = ev => {
    const siblings = Array.from(list.querySelectorAll('.pcm-backup-row'));
    if (siblings.length < 2) return;
    const beforeTops = new Map();
    if (!reducedMotion()) {
      siblings.forEach(r => beforeTops.set(r, r.getBoundingClientRect().top));
    }
    let moved = false;
    for (const sib of siblings) {
      if (sib === row) continue;
      const rect = sib.getBoundingClientRect();
      const mid = rect.top + rect.height / 2;
      const rowIdx = siblings.indexOf(row);
      const sibIdx = siblings.indexOf(sib);
      if (rowIdx < sibIdx && ev.clientY > mid) {
        list.insertBefore(row, sib.nextSibling);
        moved = true;
        break;
      } else if (rowIdx > sibIdx && ev.clientY < mid) {
        list.insertBefore(row, sib);
        moved = true;
        break;
      }
    }
    if (moved && !reducedMotion()) {
      const afterRows = Array.from(list.querySelectorAll('.pcm-backup-row'));
      afterRows.forEach(r => {
        if (r === row) return;
        const prev = beforeTops.get(r);
        if (prev == null) return;
        const dy = prev - r.getBoundingClientRect().top;
        if (Math.abs(dy) > 0.5) {
          r.style.transition = 'none';
          r.style.transform = 'translateY(' + dy + 'px)';
          r.offsetHeight;
          r.style.transition = '';
          r.style.transform = '';
        }
      });
    }
  };

  const onUp = () => {
    row.classList.remove('is-dragging');
    syncPcmLlmRoles();
    document.removeEventListener('pointermove', onMove);
    document.removeEventListener('pointerup', onUp);
    document.removeEventListener('pointercancel', onUp);
  };

  document.addEventListener('pointermove', onMove);
  document.addEventListener('pointerup', onUp);
  document.addEventListener('pointercancel', onUp);
}

function testBackupLlmInModal(btn){
  const row = btn && btn.closest ? btn.closest('.pcm-backup-row') : null;
  const inp = row ? row.querySelector('.pcm-backup-input') : null;
  const typedModel = inp ? inp.value.trim() : '';
  runProviderTestInModal('llm', typedModel, btn);
}

function testProviderInModal(role, btn){
  const modelInput = document.getElementById(role === 'decision' ? 'pcm-dm' : (role === 'advisor' ? 'pcm-am' : 'pcm-lm'));
  const typedModel = modelInput ? modelInput.value.trim() : '';
  runProviderTestInModal(role, typedModel, btn);
}

function runProviderTestInModal(role, typedModel, btn){
  const id = CUR_CONFIG_PROV_ID;
  if (!id) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const r = PROVIDER_REGISTRY[id] || { name: id };
  const p = PSTATE.providers.find(x => x.id === id);
  const keyInput = document.getElementById('pcm-key');
  const typedKey = keyInput ? keyInput.value.trim() : '';
  const hostInput = document.getElementById('pcm-host');
  const typedHost = hostInput ? hostInput.value.trim() : '';

  if (r.noKey || r.optionalKey) {
    if (!typedHost) {
      showNativeNotify(tUi('Set the Base URL first'));
      return;
    }
  } else {
    if (!typedKey && !(p && p.key_set)) {
      showNativeNotify(tUi('Set the API key first'));
      return;
    }
  }

  const doTest = () => {
    if (!lockTestUI(btn)) { notifyTestBusy(); return; }
    fetch('/api/provider_test', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: id, role: role, model: typedModel, host: typedHost })
    })
    .then(r2 => r2.json())
    .then(j => connNotify(r.name, role.toUpperCase(), !!j.ok, Number(j.status||0), String(j.msg||'')))
    .catch(() => connNotifyNet(r.name, role.toUpperCase()))
    .finally(() => unlockTestUI(btn));
  };

  if (typedKey) {
    fetch('/api/provider_key', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: id, key: typedKey })
    })
    .then(() => {
      if (p) p.key_set = true;
      doTest();
    })
    .catch(doTest);
  } else {
    doTest();
  }
}

function loadModelsForModal(){
  const id = CUR_CONFIG_PROV_ID;
  if (!id) return;
  const list = document.getElementById('pcm-ml');
  const foot = document.getElementById('pcm-mf');
  const hostInput = document.getElementById('pcm-host');
  const typedHost = hostInput ? hostInput.value.trim() : '';
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  if (!list) return;

  list.innerHTML = '<span style="font-size:.75rem;color:var(--text-dim);">' + tUi('Loading…') + '</span>';
  if (foot) foot.style.display = 'none';

  fetch('/api/provider_models', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ id: id, host: typedHost })
  })
  .then(r => r.json())
  .then(d => {
    const models = d.models || [];
    const meta = d.model_meta || {};
    PROV_MODELS_CACHE[id] = { models: models, meta: meta, limit: 20, searchLimit: 20, searchOpen: false, searchQuery: '' };
    renderProviderModelsForModal(id);
  })
  .catch(e => {
    list.innerHTML = '<span style="font-size:.75rem;color:#f88;">' + tUi('Load failed: ') + e + '</span>';
  });
}

function buildModelChip(id, mid, meta, onPick){
  const c = document.createElement('button');
  c.type = 'button';
  c.className = 'mchip';
  c.title = tUi('Click or drag to use this model');
  c.draggable = true;

  const nameSpan = document.createElement('span');
  nameSpan.className = 'mchip-name';
  nameSpan.textContent = mid;
  c.appendChild(nameSpan);

  const hasVis = !!(meta && meta.vision);
  if (hasVis) {
    const badges = document.createElement('span');
    badges.className = 'mchip-badges';
    const visSpan = document.createElement('span');
    visSpan.className = 'mchip-badge-icon';
    visSpan.title = tUi('Vision (Image input)');
    visSpan.innerHTML = '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
    badges.appendChild(visSpan);
    c.appendChild(badges);
  }

  c.ondragstart = (e) => {
    e.dataTransfer.setData('text/plain', mid);
    e.dataTransfer.setData('decia/model-name', mid);
    e.dataTransfer.setData('decia/provider-id', id);
    c.classList.add('dragging');
    document.body.classList.add('is-dragging-model');
  };
  c.ondragend = () => {
    c.classList.remove('dragging');
    document.body.classList.remove('is-dragging-model');
    document.querySelectorAll('.model-drop-hover, .drop-hover').forEach(el => el.classList.remove('model-drop-hover', 'drop-hover'));
  };
  c.onclick = () => onPick(c);
  c.oncontextmenu = (e) => {
    e.preventDefault();
    e.stopPropagation();
    showModelChipContextMenu(id, mid, e.clientX, e.clientY);
  };
  return c;
}

function applyModelRoleFromMenu(provId, modelId, role){
  const inModal = CUR_CONFIG_PROV_ID === provId;
  const flashEl = (el) => {
    if (!el) return;
    el.classList.add('flash-applied');
    setTimeout(() => el.classList.remove('flash-applied'), 400);
  };

  if (role === 'title') {
    const sel = document.getElementById('autoNamingModelSelect');
    const val = provId ? (provId + ':' + modelId) : modelId;
    if (sel) {
      const exists = Array.from(sel.options).some(o => o.value === val);
      if (!exists) {
        const pName = typeof provName === 'function' ? provName(provId) : provId;
        const opt = document.createElement('option');
        opt.value = val;
        opt.textContent = modelId + (pName ? (' (' + pName + ')') : '');
        sel.appendChild(opt);
      }
      sel.value = val;
      if (typeof onAutoNamingModelChange === 'function') onAutoNamingModelChange(val);
    }
    if (typeof showToast === 'function') showToast(tUi('Title Generator model updated'));
    return;
  }

  if (inModal) {
    if (role === 'llm') {
      const el = document.getElementById('pcm-lm');
      if (el) { el.value = modelId; PROV_LAST_FOCUSED['modal'] = 'lm'; flashEl(el); }
    } else if (role === 'decision') {
      const el = document.getElementById('pcm-dm');
      if (el) { el.value = modelId; PROV_LAST_FOCUSED['modal'] = 'dm'; flashEl(el); }
    } else if (role === 'advisor') {
      const sw = document.getElementById('pcm-swa');
      const box = document.getElementById('pcm-advisor-fields');
      if (sw && !sw.checked) { sw.checked = true; }
      if (box) { box.style.display = 'block'; }
      const el = document.getElementById('pcm-am');
      if (el) { el.value = modelId; PROV_LAST_FOCUSED['modal'] = 'am'; flashEl(el); }
    }
    return;
  }

  if (role === 'llm' || role === 'decision') {
    const inputEl = document.getElementById((role === 'decision' ? 'dm-' : 'lm-') + provId);
    if (inputEl) {
      inputEl.value = modelId;
      pvSet(provId, role === 'decision' ? 'decision_model' : 'llm_model', modelId);
      flashEl(inputEl);
    }
  } else if (role === 'advisor') {
    pvSet(provId, 'advisor_model', modelId);
    pvSet(provId, 'active_advisor', true);
  }
}

function showModelChipContextMenu(provId, modelId, x, y){
  if (typeof showDeciaContextMenu !== 'function') return;
  const reg = (typeof PROVIDER_REGISTRY !== 'undefined' && PROVIDER_REGISTRY[provId]) ? PROVIDER_REGISTRY[provId] : {};
  const items = [
    {
      label: tUi('Copy model name'),
      icon: '<svg viewBox="0 0 24 24"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
      action: () => {
        if (typeof copyText === 'function') copyText(modelId);
        else if (navigator.clipboard) navigator.clipboard.writeText(modelId).catch(() => {});
        if (typeof showToast === 'function') showToast(tUi('Model name copied'));
      }
    },
    { divider: true },
    {
      label: tUi('Use as LLM'),
      icon: '<svg viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'llm')
    },
    {
      label: tUi('Add to spare'),
      icon: '<svg viewBox="0 0 24 24"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>',
      action: () => addSpareModelFromMenu(provId, modelId)
    }
  ];
  if (!reg.noDecision) {
    items.push({
      label: tUi('Use as Decision'),
      icon: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'decision')
    });
  }
  items.push(
    {
      label: tUi('Use as Advisor'),
      icon: '<svg viewBox="0 0 24 24"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><line x1="9" y1="21" x2="15" y2="21"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'advisor')
    },
    {
      label: tUi('Use as Title Generator'),
      icon: '<svg viewBox="0 0 24 24"><path d="M4 7V4h16v3"/><path d="M9 20h6"/><path d="M12 4v16"/></svg>',
      action: () => applyModelRoleFromMenu(provId, modelId, 'title')
    }
  );
  showDeciaContextMenu(items, x, y);
}

function addSpareModelFromMenu(provId, modelId){
  if (!modelId) return;
  const ov = document.getElementById('provConfigOverlay');
  if (ov && ov.classList.contains('open') && CUR_CONFIG_PROV_ID === provId) {
    addPcmBackupRow(modelId, true);
    const list = document.getElementById('pcm-backup-list');
    const last = list ? list.lastElementChild?.querySelector('.pcm-backup-input') : null;
    if (last) {
      last.classList.add('flash-applied');
      setTimeout(() => last.classList.remove('flash-applied'), 400);
    }
    if (typeof showToast === 'function') showToast(tUi('Spare model added'));
    return;
  }
  const p = PSTATE.providers.find(x => x.id === provId);
  if (p) {
    if (!Array.isArray(p.backup_llm_models)) p.backup_llm_models = [];
    if (p.backup_llm_models.length < 20) {
      p.backup_llm_models.push(modelId);
      if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
      if (typeof showToast === 'function') showToast(tUi('Spare model added'));
    }
  }
}

function toggleModalModelSearch(id){
  const cache = PROV_MODELS_CACHE[id];
  const wrap = document.getElementById('pcm-ms-wrap');
  const inp = document.getElementById('pcm-ms-in');
  if (!wrap) return;
  const open = !wrap.classList.contains('open');
  if (open) {
    wrap.classList.add('open');
    if (cache) cache.searchOpen = true;
    if (inp) setTimeout(() => inp.focus(), 60);
  } else {
    clearModalModelSearch(id, true);
  }
}

function onModalModelSearchInput(id, val){
  const cache = PROV_MODELS_CACHE[id];
  if (!cache) return;
  cache.searchQuery = (val || '').trim();
  cache.searchLimit = 20;
  renderProviderModelsForModal(id);
}

function clearModalModelSearch(id, closeBar){
  const cache = PROV_MODELS_CACHE[id];
  const wrap = document.getElementById('pcm-ms-wrap');
  const inp = document.getElementById('pcm-ms-in');
  if (inp) inp.value = '';
  if (cache) {
    cache.searchQuery = '';
    cache.searchLimit = 20;
    if (closeBar) cache.searchOpen = false;
  }
  if (closeBar && wrap) {
    wrap.classList.remove('open');
  }
  renderProviderModelsForModal(id);
}

function showMoreSearchModelsForModal(id){
  if (PROV_MODELS_CACHE[id]) {
    PROV_MODELS_CACHE[id].searchLimit = (PROV_MODELS_CACHE[id].searchLimit || 20) + 20;
    renderProviderModelsForModal(id);
  }
}

function renderProviderModelsForModal(id){
  const cache = PROV_MODELS_CACHE[id];
  if (!cache) return;
  const list = document.getElementById('pcm-ml');
  const foot = document.getElementById('pcm-mf');
  if (!list) return;
  list.innerHTML = '';
  const total = cache.models.length;
  if (!total) {
    list.innerHTML = '<span style="font-size:.75rem;color:var(--text-dim);">' + tUi('No models found.') + '</span>';
    if (foot) foot.style.display = 'none';
    return;
  }
  const q = (cache.searchQuery || '').trim().toLowerCase();
  const isSearching = q.length > 0;
  const pool = isSearching ? cache.models.filter(mid => mid.toLowerCase().includes(q)) : cache.models;
  const activeLimit = isSearching ? (cache.searchLimit || 20) : cache.limit;
  const items = pool.slice(0, activeLimit);
  if (!items.length) {
    list.innerHTML = '<span style="font-size:.75rem;color:var(--text-dim);">' + tUi('No matching models') + '</span>';
    if (foot) foot.style.display = 'none';
    return;
  }
  const metaMap = cache.meta || {};
  items.forEach(mid => {
    const c = buildModelChip(id, mid, metaMap[mid], (chipEl) => {
      const targetRole = PROV_LAST_FOCUSED['modal'] || 'lm';
      const targetInput = ((targetRole === 'lm' || targetRole === 'backup') && PROV_LAST_FOCUSED['modalEl'] && document.body.contains(PROV_LAST_FOCUSED['modalEl']))
        ? PROV_LAST_FOCUSED['modalEl']
        : document.getElementById(targetRole === 'dm' ? 'pcm-dm' : (targetRole === 'am' ? 'pcm-am' : 'pcm-lm'));
      if (targetInput) {
        targetInput.value = mid;
        targetInput.classList.add('flash-applied');
        setTimeout(() => targetInput.classList.remove('flash-applied'), 400);
      }
      markPicked(chipEl);
    });
    list.appendChild(c);
  });
  if (foot) {
    const poolTotal = pool.length;
    if (activeLimit < poolTotal) {
      foot.style.display = 'flex';
      const label = tUi('Show more ({shown} of {total})', { shown: items.length, total: poolTotal });
      const fnName = isSearching ? 'showMoreSearchModelsForModal' : 'showMoreModelsForModal';
      foot.innerHTML = '<button type="button" class="m-loadmore-btn" onclick="' + fnName + '(\'' + id + '\')">'
        + '<svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2;"><polyline points="6 9 12 15 18 9"/></svg>'
        + '<span>' + label + '</span>'
        + '</button>';
    } else {
      foot.style.display = 'none';
      foot.innerHTML = '';
    }
  }
}

function showMoreModelsForModal(id){
  if (PROV_MODELS_CACHE[id]) {
    PROV_MODELS_CACHE[id].limit += 20;
    renderProviderModelsForModal(id);
  }
}

/* ---- picker modal ("Add another") ---- */
function pvSearchPh(){return document.body.getAttribute('data-lang')==='fa'?'جستجو…':'Search…';}
function openProviderPicker(){document.getElementById('pvOverlay').classList.add('open');const si=document.getElementById('pvSearch');si.value='';si.placeholder=pvSearchPh();renderPickList();}
function closeProviderPicker(){document.getElementById('pvOverlay').classList.remove('open');}
function renderPickList(){
  const q=(gv('pvSearch')||'').toLowerCase();
  const list=document.getElementById('pvList');list.innerHTML='';
  const ids = Object.keys(PROVIDER_REGISTRY).filter(id=>{
    const r=PROVIDER_REGISTRY[id];
    return !q || ((r.name+' '+id+' '+r.desc).toLowerCase().indexOf(q)>=0);
  });
  ids.sort((a,b)=>{
    const aAdded = PSTATE.providers.some(p=>p.id===a) ? 1 : 0;
    const bAdded = PSTATE.providers.some(p=>p.id===b) ? 1 : 0;
    return aAdded - bAdded;
  });
  ids.forEach(id=>{
    const r=PROVIDER_REGISTRY[id];
    const added=PSTATE.providers.some(p=>p.id===id);
    const b=document.createElement('button');b.className='pv-item'+(added?' added-ap':'');b.disabled=added;
    b.innerHTML='<b style="display:inline-flex;align-items:center;gap:.45rem;">'+providerIconSvg(id)+'<span>'+r.name+'</span></b><div class="pv-item-desc">'+r.desc+'</div>'+(added?'<span class="pv-tag"><span lang-en>Already added</span><span lang-fa>قبلاً اضافه شده</span></span>':'');
    if(!added)b.onclick=()=>{closeProviderPicker();openProviderConfigModal(id, true);};
    list.appendChild(b);
  });
  if(!list.children.length)list.innerHTML='<div style="font-size:.78rem;color:var(--text-dim);text-align:center;padding:.8rem 0;"><span lang-en>No match.</span><span lang-fa>چیزی یافت نشد.</span></div>';
}

/* Load model list — targets the uniform card fields (per provider) */
function loadModels(id){
const list=document.getElementById('ml-'+id);const box=document.getElementById('mb-'+id);const foot=document.getElementById('mf-'+id);
if(!list||!box)return;
box.classList.add('show');
list.innerHTML='<span style="font-size:.75rem;color:var(--text-dim);"><span lang-en>Loading…</span><span lang-fa>در حال بارگذاری…</span></span>';
if(foot)foot.style.display='none';

fetch('/api/provider_models', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ id: id, host: gv('ph-'+id) })
})
.then(r=>r.json())
.then(d=>{
  const models=d.models||[];
  const meta=d.model_meta||{};
  PROV_MODELS_CACHE[id]={ models: models, meta: meta, limit: 20 };
  renderProviderModels(id);
})
.catch(e=>{
  list.innerHTML='<span style="font-size:.75rem;color:#f88;"><span lang-en>Load failed:</span><span lang-fa>خطا در بارگذاری:</span> '+e+'</span>';
});
}

function renderProviderModels(id){
  const cache=PROV_MODELS_CACHE[id];
  if(!cache)return;
  const list=document.getElementById('ml-'+id);
  const foot=document.getElementById('mf-'+id);
  if(!list)return;
  list.innerHTML='';
  const total=cache.models.length;
  if(!total){
    list.innerHTML='<span style="font-size:.75rem;color:var(--text-dim);"><span lang-en>No models found.</span><span lang-fa>مدلی یافت نشد.</span></span>';
    if(foot)foot.style.display='none';
    return;
  }
  const slice=cache.models.slice(0, cache.limit);
  const metaMap=cache.meta||{};
  slice.forEach(mid=>{
    const c=buildModelChip(id, mid, metaMap[mid], (chipEl)=>{
      applyModelToTarget(id, mid);
      markPicked(chipEl);
    });
    list.appendChild(c);
  });
  if(foot){
    if(cache.limit < total){
      foot.style.display='flex';
      const isFa=document.body.getAttribute('data-lang')==='fa';
      const label=tUi('Show more ({shown} of {total})',{shown:slice.length,total});
      foot.innerHTML='<button type="button" class="m-loadmore-btn" onclick="showMoreModels(\''+id+'\')">'
        +'<svg viewBox="0 0 24 24" style="width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:2;"><polyline points="6 9 12 15 18 9"/></svg>'
        +'<span>'+label+'</span>'
        +'</button>';
    } else {
      foot.style.display='none';
      foot.innerHTML='';
    }
  }
}

function showMoreModels(id){
  if(PROV_MODELS_CACHE[id]){
    PROV_MODELS_CACHE[id].limit += 20;
    renderProviderModels(id);
  }
}

function applyModelToTarget(id, mid){
  const targetRole=PROV_LAST_FOCUSED[id]||'lm';
  const targetInputId=(targetRole==='dm'?'dm-':'lm-')+id;
  const inputEl=document.getElementById(targetInputId);
  if(inputEl){
    inputEl.value=mid;
    pvSet(id, targetRole==='dm'?'decision_model':'llm_model', mid);
    inputEl.classList.add('flash-applied');
    setTimeout(()=>inputEl.classList.remove('flash-applied'), 400);
  }
}
function markPicked(el){el.parentElement.querySelectorAll('.mchip').forEach(c=>c.classList.remove('picked'));el.classList.add('picked');}

/* Panel-level Test Connection: tests the DECISION role of whichever
   provider currently owns the active decision switch (else the first card) */
function panelTestConnection(){
const btn=document.getElementById('btnPanelTest');
if(btn&&btn.dataset.busy)return;
const pd=PSTATE.providers.find(p=>p.active_decision&&!((PROVIDER_REGISTRY[p.id]||{}).noDecision))
||PSTATE.providers.find(p=>!((PROVIDER_REGISTRY[p.id]||{}).noDecision));
if(!pd){showNativeNotify('No decision-capable provider added');return;}
testProvider(pd.id,'decision',btn);
}
/* ---- per-card connection test (uniform: one implementation, any provider) ---- */
const OR_ATTR={'HTTP-Referer':'https://github.com/janlou/Decia','X-OpenRouter-Title':'Decia','X-Title':'Decia'};
/* ---- per-card connection test — probe runs IN THE BACKEND because the
   browser never holds a key; only the card's host/model inputs are sent ---- */
function testProvider(id,role,btn){
const r=PROVIDER_REGISTRY[id]||{name:id};
const p=PSTATE.providers.find(x=>x.id===id);
const locked=(id==='lmstudio')?(gv('ph-'+id).trim()===''):!(p&&p.key_set);
if(locked){showNativeNotify((id==='lmstudio')?'Set the Host URL first':'Set the API key first');return null;}
if(!lockTestUI(btn)){notifyTestBusy();return null;}
const pr=fetch('/api/provider_test',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id,role:role,model:gv((role==='decision'?'dm-':'lm-')+id),host:gv('ph-'+id)})})
.then(r2=>r2.json())
.then(j=>connNotify(r.name,role.toUpperCase(),!!j.ok,Number(j.status||0),String(j.msg||'')))
.catch(e=>connNotifyNet(r.name,role.toUpperCase()));
pr.finally(()=>unlockTestUI(btn));
return pr;}

/* ---- set-key modal (masked entry; save uploads ONCE, encrypted at rest) ---- */
function openKeyModal(id){
const ov=document.getElementById('kvOverlay');
ov.classList.add('open');ov.dataset.pid=id;
ov.querySelector('#kvTitle').textContent=provName(id);
const inp=document.getElementById('kvInput');
inp.value='';inp.type='password';
setTimeout(()=>{try{inp.focus();}catch(e){}},30);
}
function closeKeyModal(){const ov=document.getElementById('kvOverlay');ov.classList.remove('open');delete ov.dataset.pid;const inp=document.getElementById('kvInput');if(inp)inp.value='';}
function saveProviderKey(){
const ov=document.getElementById('kvOverlay');const id=ov.dataset.pid;
const key=document.getElementById('kvInput').value.trim();
if(!key){showNativeNotify('API key is empty');return;}
fetch('/api/provider_key',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:id,key:key})})
.then(r=>r.json()).then(j=>{
if(j.ok){const p=PSTATE.providers.find(x=>x.id===id);if(p)p.key_set=true;closeKeyModal();renderProviders();showNativeNotify(provName(id)+' API key set');}
else{showNativeNotify('Set failed: '+(j.error||'unknown error'));}})
.catch(e=>showNativeNotify('Set error: '+e.message));}

/* Panel-level Test Connection: tests the DECISION role of whichever provider
   currently owns the active decision switch (else the first decision-capable card) */
function panelTestConnection(){
const btn=document.getElementById('btnPanelTest');
if(btn&&btn.dataset.busy)return;
const pd=PSTATE.providers.find(p=>p.active_decision&&!((PROVIDER_REGISTRY[p.id]||{}).noDecision))
||PSTATE.providers.find(p=>!((PROVIDER_REGISTRY[p.id]||{}).noDecision));
if(!pd){showNativeNotify('No decision-capable provider added');return;}
testProvider(pd.id,'decision',btn);
}

async function runActiveConnectionTest(btn){
  if(testBusy){
    if(typeof notifyTestBusy==='function') notifyTestBusy();
    return;
  }
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const decProv = PSTATE.providers.find(p => p.active_decision);
  const llmProv = PSTATE.providers.find(p => p.active_llm);
  const advProv = PSTATE.providers.find(p => p.active_advisor);

  if(!decProv && !llmProv && !advProv){
    showNativeNotify(tUi('No active model (LLM, Decision, or Advisor) is enabled'));
    return;
  }

  const statusEl = document.getElementById('activeConnStatus');
  if(!statusEl) return;

  if(typeof lockTestUI === 'function'){
    if(!lockTestUI(btn)){
      if(typeof notifyTestBusy==='function') notifyTestBusy();
      return;
    }
  } else {
    btnLoadStart(btn);
    testBusy = true;
  }

  const targets = [];
  if(decProv) targets.push({ key: 'Decision', role: 'decision', prov: decProv, model: decProv.decision_model || '', state: 'waiting' });
  if(llmProv) targets.push({ key: 'LLM', role: 'llm', prov: llmProv, model: llmProv.llm_model || '', state: 'waiting' });
  if(advProv) targets.push({ key: 'Advisor', role: 'advisor', prov: advProv, model: advProv.advisor_model || '', state: 'waiting' });

  const renderStatusBadges = () => {
    statusEl.innerHTML = targets.map(t => {
      const cls = t.state === 'ok' ? 'stat-ok' : (t.state === 'fail' ? 'stat-fail' : 'stat-waiting');
      return '<span class="conn-stat-badge ' + cls + '">' + t.key + ' ' + t.state + '</span>';
    }).join('<span class="conn-stat-sep">-</span>');
  };
  renderStatusBadges();

  try {
    for(const t of targets){
      try {
        const res = await fetch('/api/provider_test', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            id: t.prov.id,
            role: t.role,
            model: t.model,
            host: t.prov.host || ''
          })
        });
        const j = await res.json();
        t.state = (j && j.ok) ? 'ok' : 'fail';
      } catch(e) {
        t.state = 'fail';
      }
      renderStatusBadges();
    }
  } finally {
    if(typeof unlockTestUI === 'function'){
      unlockTestUI(btn);
    } else {
      btnLoadEnd(btn);
      testBusy = false;
    }

    const modal = document.getElementById('modal');
    const isModalOpen = modal && modal.classList.contains('open');
    if(!isModalOpen){
      const summary = targets.map(t => t.key + ' ' + t.state).join(' - ');
      if(summary){
        showNativeNotify(tUi('Connection test: ') + summary);
      }
    }
  }
}

/* ---- per-card connection test (uniform: one implementation, any provider) ---- */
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
  const isGlass=document.documentElement.getAttribute('data-ui-template')==='glass';
  if(_composeAnimTimer){ clearTimeout(_composeAnimTimer); _composeAnimTimer=null; }
  if(collapse){
    if(col.style.flex&&col.style.flex!=='0 0 0px'){
      COMPOSE_SAVED_FLEX=col.style.flex;
    }
    if(isGlass){
      const curW=Math.max(320, Math.round(col.getBoundingClientRect().width)||340);
      COMPOSE_SAVED_PX=curW;
      col.style.setProperty('--gl-ci-w', curW+'px');
      col.style.flex='0 0 '+curW+'px';
      col.style.width=curW+'px';
      col.style.minWidth='0px';
      col.style.maxWidth=curW+'px';
      void col.offsetWidth;
      col.style.flex='';
      col.style.width='';
      col.style.minWidth='';
      col.style.maxWidth='';
    }else{
      col.style.flex='';
    }
    col.classList.add('collapsed');
    document.body.classList.add('compose-collapsed');
    if(div)div.classList.add('collapsed');
    if(pill)pill.classList.remove('active');
    setTimeout(()=>{
      if(pill&&col.classList.contains('collapsed')&&!SESS_IS_ARCHIVED){
        pill.classList.add('active');
      }
    }, isGlass ? 340 : 180);
    if(isGlass){
      _composeAnimTimer=setTimeout(()=>{
        _composeAnimTimer=null;
        if(col.classList.contains('collapsed')){
          col.style.removeProperty('--gl-ci-w');
        }
      }, 680);
    }
    // When compose/input is hidden, search bar stays open by default
    try{
      if(typeof toggleChatSearch==='function') toggleChatSearch(true, false);
    }catch(e){}
  }else{
    if(pill)pill.classList.remove('active');
    if(isGlass){
      const appEl=document.querySelector('.app');
      const totalW=(appEl&&appEl.clientWidth)||window.innerWidth;
      let targetW=COMPOSE_SAVED_PX;
      if(!targetW||targetW<320){
        const m=COMPOSE_SAVED_FLEX&&COMPOSE_SAVED_FLEX.match(/([\d.]+)%/);
        targetW=m?Math.round((parseFloat(m[1])/100)*totalW):Math.round(totalW*0.24);
      }
      targetW=Math.max(320, Math.min(Math.round(totalW*0.5)-4, targetW));
      COMPOSE_SAVED_PX=targetW;
      col.style.setProperty('--gl-ci-w', targetW+'px');
      void col.offsetWidth;
      col.classList.remove('collapsed');
      document.body.classList.remove('compose-collapsed');
      if(div)div.classList.remove('collapsed');
      col.style.minWidth='0px';
      col.style.flex='0 0 '+targetW+'px';
      col.style.width=targetW+'px';
      col.style.maxWidth=targetW+'px';
      _composeAnimTimer=setTimeout(()=>{
        _composeAnimTimer=null;
        if(!col.classList.contains('collapsed')){
          col.style.minWidth='';
          col.style.width='';
          col.style.maxWidth='';
          col.style.removeProperty('--gl-ci-w');
          col.style.flex=COMPOSE_SAVED_FLEX||'';
        }
      }, 670);
    }else{
      col.classList.remove('collapsed');
      document.body.classList.remove('compose-collapsed');
      if(div)div.classList.remove('collapsed');
      if(COMPOSE_SAVED_FLEX){
        col.style.flex=COMPOSE_SAVED_FLEX;
      }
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
    }, isGlass ? 420 : 100);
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

/* ---- Left message rail: minimap of user messages (max 5 lines visible) ---- */
/* visible rail lines — user-configurable 5..15 (Settings → Appearance), default 10 */
let RAIL_MAX=10;
function setRailMax(n){
const v=Math.max(5,Math.min(15,isNaN(n)?10:Math.round(n)));
RAIL_MAX=v;
const r=document.getElementById('railRange'),lv=document.getElementById('railRangeVal');
if(r){r.value=v;} if(lv){lv.textContent=v;}
railStart=Math.max(0,Math.min(railMsgs.length-RAIL_MAX,railStart));
railRender();
}
function railRangeLive(){
const v=parseInt(document.getElementById('railRange').value,10);
setRailMax(v);
}
function retryRangeLive(){document.getElementById('retryRangeVal').textContent=document.getElementById('retryRange').value;}
function gateRangeLive(){document.getElementById('gateRangeVal').textContent=document.getElementById('gateRange').value+'%';}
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
let railMsgs=[];   /* each: {el: user bubble, text} */
let railStart=0;   /* first index shown in the visible window */
function railAdd(el,text){
const follow=railMsgs.length<=RAIL_MAX||railStart>=railMsgs.length-RAIL_MAX;
railMsgs.push({el:el,text:text});
if(follow){railStart=Math.max(0,railMsgs.length-RAIL_MAX);}
railRender();
}
/* a hard reset for session switches: the JS-side rail record must clear too,
   otherwise every switched-in session APPENDS its lines to the old ones */
function railReset(){
railMsgs=[];railStart=0;
const rail=document.getElementById('msgRail');
if(rail)rail.innerHTML='';
const wrap=document.getElementById('stickyFollowerWrap');
if(wrap){wrap.classList.remove('visible');wrap.style.display='none';}
_currentStickyRow=null;
}
function getTopmostVisibleRailIndex(){
  const count=railMsgs.length;
  if(!count)return -1;
  const container=document.getElementById('messages')||document.getElementById('chatCol');
  if(!container)return 0;
  const cRect=container.getBoundingClientRect();
  const topThreshold=Math.max(0,cRect.top);
  const bottomThreshold=Math.min(window.innerHeight,cRect.bottom);

  // 1. If any user message is currently visible in viewport, pick topmost
  for(let i=0;i<count;i++){
    const item=railMsgs[i];
    if(!item||!item.el)continue;
    const targetEl=item.el.closest('.msg-row')||item.el;
    const r=targetEl.getBoundingClientRect();
    if(r.bottom>topThreshold+12&&r.top<bottomThreshold){
      return i;
    }
  }

  // 2. If no user message is currently in view (e.g. user reading a long agent response):
  // Preserve the last user message that the user has scrolled past (above current viewport)!
  let lastPassedIdx = -1;
  for(let i=0;i<count;i++){
    const item=railMsgs[i];
    if(!item||!item.el)continue;
    const targetEl=item.el.closest('.msg-row')||item.el;
    const r=targetEl.getBoundingClientRect();
    if(r.top <= topThreshold + 30){
      lastPassedIdx = i;
    } else {
      break;
    }
  }
  if(lastPassedIdx >= 0){
    return lastPassedIdx;
  }
  return 0;
}
function railHighlightActive(){
  const activeIdx=getTopmostVisibleRailIndex();
  const lines=document.querySelectorAll('#msgRail .rail-line');
  lines.forEach(l=>{
    const idx=parseInt(l.dataset.idx,10);
    l.classList.toggle('active',idx===activeIdx);
  });
}
function railRender(){
  const rail=document.getElementById('msgRail');
  if(!rail)return;
  rail.innerHTML='';
  const end=Math.min(railMsgs.length,railStart+RAIL_MAX);
  const activeIdx=getTopmostVisibleRailIndex();
  for(let i=railStart;i<end;i++){
    const line=document.createElement('div');
    line.className='rail-line'+(i===activeIdx?' active':'');
    line.dataset.idx=String(i);
    /* line length hints at the message size (10..25px) */
    line.style.width=Math.max(10,Math.min(25,10+railMsgs[i].text.length/8))+'px';
    line.addEventListener('mouseenter',e=>railTipShow(i,e));
    line.addEventListener('mousemove',railTipMove);
    line.addEventListener('mouseleave',railTipHide);
    line.addEventListener('click',()=>{
      const target=railMsgs[i].el.closest('.msg-row')||railMsgs[i].el;
      target.scrollIntoView({behavior:'smooth',block:'start'});
      railMsgs[i].el.style.transition='box-shadow .3s';
      railMsgs[i].el.style.boxShadow='0 0 0 2px color-mix(in srgb, var(--accent) 75%, transparent), 0 0 10px color-mix(in srgb, var(--accent) 30%, transparent)';
      setTimeout(()=>{railMsgs[i].el.style.boxShadow='';},900);
      setTimeout(railFollowScroll,350);
    });
    rail.appendChild(line);
  }
}
function railTipShow(i,e){
const tip=document.getElementById('railTip');
let t=railMsgs[i].text.replace(/\s+/g,' ').trim();
if(t.length>64){t=t.slice(0,64)+'…';}
tip.textContent=t;
tip.style.top=(e.clientY-10)+'px';
tip.style.left=(e.clientX+14)+'px';
tip.classList.add('show');
}
function railTipMove(e){
const tip=document.getElementById('railTip');
if(!tip) return;
const pad = 10;
const w = tip.offsetWidth || 160;
const h = tip.offsetHeight || 28;
let left = e.clientX + 14;
let top = e.clientY - 10;
if(left + w + pad > window.innerWidth){
  left = Math.max(pad, e.clientX - w - 12);
}
if(top + h + pad > window.innerHeight){
  top = Math.max(pad, window.innerHeight - h - pad);
}
if(top < pad) top = pad;
tip.style.left = left + 'px';
tip.style.top = top + 'px';
}
function railTipHide(){document.getElementById('railTip').classList.remove('show');}
/* mouse wheel over the rail slides the lines — proportional to wheel distance, gentle speed */
let railWheelAcc=0;
document.getElementById('msgRail').addEventListener('wheel',function(e){
e.preventDefault();
const count=railMsgs.length;
if(count<=RAIL_MAX){return;}
/* every ~80px of wheel movement = one line step (slow, deliberate) */
railWheelAcc+=e.deltaY;
const steps=Math.trunc(railWheelAcc/80);
if(!steps){return;}
railWheelAcc-=steps*80;
railStart=Math.max(0,Math.min(count-RAIL_MAX,railStart+steps));
railRender();
},{passive:false});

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
  _currentStickyRow = activeRow;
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

/* ==== Chat Link & File Badges with Context Menu ==== */
const CHAT_EXTS = 'py|pyw|js|jsx|mjs|cjs|ts|tsx|rs|go|cpp|c|h|hpp|cs|java|kt|kts|rb|php|sh|bash|zsh|bat|cmd|ps1|html|htm|css|scss|sass|less|json|yaml|yml|toml|xml|sql|md|markdown|txt|log|csv|tsv|ini|cfg|env|svg|png|jpg|jpeg|gif|webp|ico|pdf|zip|tar|gz|7z|rar|exe|dll|so|wasm|lock|vue|svelte|swift|dart|lua|r|zig|ipynb|db|sqlite|sqlite3|graphql|gql|proto|prisma';

const COMMAND_VERBS = new Set([
  // Python
  'python', 'python2', 'python3', 'py', 'pip', 'pip2', 'pip3', 'pipx', 'pytest', 'uv',
  'poetry', 'pdm', 'conda', 'mamba', 'micromamba', 'venv', 'virtualenv', 'pipenv', 'mypy',
  'pyright', 'flake8', 'black', 'isort', 'ruff', 'autopep8', 'pylint', 'tox', 'nox',
  'invoke', 'fabric', 'fastapi', 'uvicorn', 'gunicorn', 'flask', 'django-admin', 'celery',
  'streamlit', 'gradio', 'jupyter', 'ipython', 'wheel', 'twine',
  // JavaScript / TypeScript / Node / Web
  'node', 'nodejs', 'npm', 'npx', 'yarn', 'pnpm', 'bun', 'bunx', 'deno', 'vite', 'next',
  'nuxt', 'astro', 'svelte', 'vue', 'angular', 'ng', 'tsc', 'ts-node', 'tsx', 'eslint',
  'prettier', 'webpack', 'rollup', 'turbopack', 'esbuild', 'swc', 'babel', 'jest', 'vitest',
  'mocha', 'chai', 'cypress', 'playwright', 'puppeteer', 'electron', 'tauri', 'parcel',
  'grunt', 'gulp', 'lerna', 'nx', 'turbo', 'nodemon', 'pm2', 'serve', 'http-server',
  // Rust
  'cargo', 'rustc', 'rustup', 'rustfmt', 'clippy', 'cargo-clippy', 'cargo-fmt', 'cargo-check',
  'cargo-build', 'cargo-run', 'cargo-test', 'wasm-pack', 'trunk', 'diesel', 'sqlx',
  // Go
  'go', 'gofmt', 'godoc', 'golangci-lint', 'air', 'cobra', 'hugo',
  // C / C++
  'gcc', 'g++', 'clang', 'clang++', 'clang-format', 'clang-tidy', 'make', 'cmake', 'ctest',
  'cpack', 'ninja', 'meson', 'conan', 'vcpkg', 'gdb', 'lldb', 'valgrind',
  // Java / Kotlin / Scala / Clojure
  'java', 'javac', 'javap', 'jar', 'gradle', './gradlew', 'gradlew', 'gradlew.bat', 'mvn',
  './mvnw', 'mvnw', 'mvnw.cmd', 'kotlinc', 'kotlin', 'scala', 'scalac', 'sbt', 'lein',
  'clojure', 'clj', 'ant',
  // C# / .NET / F#
  'dotnet', 'nuget', 'msbuild', 'csc', 'fsc', 'fsi',
  // PHP
  'php', 'composer', 'artisan', 'phpunit', 'pecl',
  // Ruby
  'ruby', 'gem', 'bundle', 'bundler', 'rails', 'rake', 'rspec', 'irb',
  // Other Languages
  'swift', 'swiftc', 'xcodebuild', 'dart', 'flutter', 'r', 'rscript', 'julia', 'lua',
  'luajit', 'perl', 'cpan', 'elixir', 'mix', 'erl', 'erlc', 'ghc', 'ghci', 'cabal', 'stack', 'zig',
  // Databases
  'psql', 'mysql', 'sqlite3', 'mongosh', 'mongo', 'redis-cli', 'prisma', 'drizzle-kit', 'alembic',
  // VCS & Git
  'git', 'gh', 'glab', 'svn', 'hg',
  // Containers & Cloud
  'docker', 'docker-compose', 'podman', 'podman-compose', 'kubectl', 'helm', 'minikube',
  'k9s', 'terraform', 'vagrant', 'ansible', 'aws', 'az', 'gcloud', 'firebase', 'vercel',
  'netlify', 'flyctl', 'railway', 'heroku',
  // Package Managers
  'apt', 'apt-get', 'dpkg', 'yum', 'dnf', 'pacman', 'zypper', 'apk', 'brew', 'choco',
  'winget', 'scoop',
  // Shell & Terminal utilities
  'bash', 'sh', 'zsh', 'fish', 'powershell', 'pwsh', 'cmd', 'wsl', 'source', 'sudo',
  'su', 'chmod', 'chown', 'chgrp', 'echo', 'cat', 'less', 'more', 'head', 'tail', 'grep',
  'egrep', 'fgrep', 'rg', 'sed', 'awk', 'find', 'fd', 'ls', 'dir', 'tree', 'pwd', 'cd',
  'mkdir', 'rmdir', 'cp', 'copy', 'mv', 'move', 'rm', 'del', 'touch', 'clear', 'cls',
  'tar', 'zip', 'unzip', 'gzip', 'gunzip', 'curl', 'wget', 'ssh', 'scp', 'sftp', 'rsync',
  'ping', 'traceroute', 'tracert', 'netstat', 'ss', 'ipconfig', 'ifconfig', 'nslookup',
  'dig', 'ps', 'top', 'htop', 'kill', 'pkill', 'killall', 'taskkill', 'systemctl',
  'service', 'journalctl', 'env', 'export', 'set', 'alias', 'which', 'where', 'history',
  'whoami', 'id', 'uname', 'df', 'du', 'free', 'mount', 'umount', 'crontab',
  // Editors
  'code', 'vim', 'vi', 'nano', 'emacs', 'subl'
]);

function isCommandToken(str) {
  const s = String(str || '').trim();
  if (!s || s.length > 300 || s.includes('\n') || s.includes('\r')) return false;

  if ((s.startsWith('./') || s.startsWith('.\\')) &&
      (/\.(sh|bat|cmd|ps1|py|js|ts)$/i.test(s) || s.includes(' '))) {
    return true;
  }

  const parts = s.split(/\s+/);
  const first = parts[0].toLowerCase().replace(/^(\.\/|\.\\)/, '');
  if (COMMAND_VERBS.has(first)) {
    return true;
  }

  if (parts.length >= 2 && parts[1].startsWith('-') && !isDriveOrRootPath(s)) {
    return true;
  }

  return false;
}

function isDriveOrRootPath(str) {
  const s = String(str || '').trim();
  if (/^[A-Za-z]:[\\/]/.test(s) || /^\\\\[^\\]+/.test(s) || /^\/\/[^/]+/.test(s)) return true;
  if (/^\/(?:home|etc|usr|var|tmp|opt|mnt|root|srv|bin|sbin|dev|proc|sys)\b/i.test(s) || /^~\//.test(s)) return true;
  return false;
}

const INSPECT_CACHE = new Map();

const CHAT_INLINE_RE = new RegExp(
  '(\\[([^\\]]+)\\]\\((https?:\\/\\/[^\\s\\)]+)\\))|' +
  '((?:https?:\\/\\/|www\\.)[^\\s`\'"<>()]+)|' +
  '(\\b[A-Za-z]:[\\\\/][^\\s`\'"<>()]+?\\.(?:' + CHAT_EXTS + ')\\b)|' +
  '(?<=^|[\\s`\'"([{<])(\\/(?:[a-zA-Z0-9_.-]+[\\\\/])*[a-zA-Z0-9_.-]+\\.(?:' + CHAT_EXTS + ')\\b)|' +
  '((?:~|\\.\\.|\\.)[\\\\/](?:[a-zA-Z0-9_.-]+[\\\\/])*[a-zA-Z0-9_.-]+\\.(?:' + CHAT_EXTS + ')\\b)|' +
  '((?:[a-zA-Z0-9_.-]+[\\\\/])+[a-zA-Z0-9_.-]+\\.(?:' + CHAT_EXTS + ')\\b)|' +
  '(\\b[a-zA-Z0-9_\\u0600-\\u06FF-]+\\.(?:' + CHAT_EXTS + ')\\b)|' +
  '(?<=^|[\\s`\'"([{<])((?:[a-zA-Z0-9_.-]+[\\\\/])*(?:Dockerfile|Makefile|\\.gitignore|LICENSE|LICENCE))(?=$|[\\s`\'")}\\]>,;:!?])|' +
  '(\\b[A-Za-z]:[\\\\/][^\\s`\'"<>()]+)|' +
  '(?<=^|[\\s`\'"([{<])((?:~|\\/)(?:[a-zA-Z0-9_.-]+[\\\\/])+[a-zA-Z0-9_.-]+[\\\\/]?)',
  'gi'
);

const FILE_ICONS = {
  python: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><linearGradient id="di-python-python-original-a" gradientUnits="userSpaceOnUse" x1="70.252" y1="1237.476" x2="170.659" y2="1151.089" gradientTransform="matrix(.563 0 0 -.568 -29.215 707.817)"><stop offset="0" stop-color="#5A9FD4"/><stop offset="1" stop-color="#306998"/></linearGradient><linearGradient id="di-python-python-original-b" gradientUnits="userSpaceOnUse" x1="209.474" y1="1098.811" x2="173.62" y2="1149.537" gradientTransform="matrix(.563 0 0 -.568 -29.215 707.817)"><stop offset="0" stop-color="#FFD43B"/><stop offset="1" stop-color="#FFE873"/></linearGradient><path fill="url(#di-python-python-original-a)" d="M63.391 1.988c-4.222.02-8.252.379-11.8 1.007-10.45 1.846-12.346 5.71-12.346 12.837v9.411h24.693v3.137H29.977c-7.176 0-13.46 4.313-15.426 12.521-2.268 9.405-2.368 15.275 0 25.096 1.755 7.311 5.947 12.519 13.124 12.519h8.491V67.234c0-8.151 7.051-15.34 15.426-15.34h24.665c6.866 0 12.346-5.654 12.346-12.548V15.833c0-6.693-5.646-11.72-12.346-12.837-4.244-.706-8.645-1.027-12.866-1.008zM50.037 9.557c2.55 0 4.634 2.117 4.634 4.721 0 2.593-2.083 4.69-4.634 4.69-2.56 0-4.633-2.097-4.633-4.69-.001-2.604 2.073-4.721 4.633-4.721z" transform="translate(0 10.26)"/><path fill="url(#di-python-python-original-b)" d="M91.682 28.38v10.966c0 8.5-7.208 15.655-15.426 15.655H51.591c-6.756 0-12.346 5.783-12.346 12.549v23.515c0 6.691 5.818 10.628 12.346 12.547 7.816 2.297 15.312 2.713 24.665 0 6.216-1.801 12.346-5.423 12.346-12.547v-9.412H63.938v-3.138h37.012c7.176 0 9.852-5.005 12.348-12.519 2.578-7.735 2.467-15.174 0-25.096-1.774-7.145-5.161-12.521-12.348-12.521h-9.268zM77.809 87.927c2.561 0 4.634 2.097 4.634 4.692 0 2.602-2.074 4.719-4.634 4.719-2.55 0-4.633-2.117-4.633-4.719 0-2.595 2.083-4.692 4.633-4.692z" transform="translate(0 10.26)"/><radialGradient id="di-python-python-original-c" cx="1825.678" cy="444.45" r="26.743" gradientTransform="matrix(0 -.24 -1.055 0 532.979 557.576)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#B8B8B8" stop-opacity=".498"/><stop offset="1" stop-color="#7F7F7F" stop-opacity="0"/></radialGradient><path opacity=".444" fill="url(#di-python-python-original-c)" d="M97.309 119.597c0 3.543-14.816 6.416-33.091 6.416-18.276 0-33.092-2.873-33.092-6.416 0-3.544 14.815-6.417 33.092-6.417 18.275 0 33.091 2.872 33.091 6.417z"/></svg>`,
  javascript: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#F0DB4F" d="M1.408 1.408h125.184v125.185H1.408z"/><path fill="#323330" d="M116.347 96.736c-.917-5.711-4.641-10.508-15.672-14.981-3.832-1.761-8.104-3.022-9.377-5.926-.452-1.69-.512-2.642-.226-3.665.821-3.32 4.784-4.355 7.925-3.403 2.023.678 3.938 2.237 5.093 4.724 5.402-3.498 5.391-3.475 9.163-5.879-1.381-2.141-2.118-3.129-3.022-4.045-3.249-3.629-7.676-5.498-14.756-5.355l-3.688.477c-3.534.893-6.902 2.748-8.877 5.235-5.926 6.724-4.236 18.492 2.975 23.335 7.104 5.332 17.54 6.545 18.873 11.531 1.297 6.104-4.486 8.08-10.234 7.378-4.236-.881-6.592-3.034-9.139-6.949-4.688 2.713-4.688 2.713-9.508 5.485 1.143 2.499 2.344 3.63 4.26 5.795 9.068 9.198 31.76 8.746 35.83-5.176.165-.478 1.261-3.666.38-8.581zM69.462 58.943H57.753l-.048 30.272c0 6.438.333 12.34-.714 14.149-1.713 3.558-6.152 3.117-8.175 2.427-2.059-1.012-3.106-2.451-4.319-4.485-.333-.584-.583-1.036-.667-1.071l-9.52 5.83c1.583 3.249 3.915 6.069 6.902 7.901 4.462 2.678 10.459 3.499 16.731 2.059 4.082-1.189 7.604-3.652 9.448-7.401 2.666-4.915 2.094-10.864 2.07-17.444.06-10.735.001-21.468.001-32.237z"/></svg>`,
  typescript: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#fff" d="M22.67 47h99.67v73.67H22.67z"/><path data-name="original" fill="#007acc" d="M1.5 63.91v62.5h125v-125H1.5zm100.73-5a15.56 15.56 0 017.82 4.5 20.58 20.58 0 013 4c0 .16-5.4 3.81-8.69 5.85-.12.08-.6-.44-1.13-1.23a7.09 7.09 0 00-5.87-3.53c-3.79-.26-6.23 1.73-6.21 5a4.58 4.58 0 00.54 2.34c.83 1.73 2.38 2.76 7.24 4.86 8.95 3.85 12.78 6.39 15.16 10 2.66 4 3.25 10.46 1.45 15.24-2 5.2-6.9 8.73-13.83 9.9a38.32 38.32 0 01-9.52-.1 23 23 0 01-12.72-6.63c-1.15-1.27-3.39-4.58-3.25-4.82a9.34 9.34 0 011.15-.73L82 101l3.59-2.08.75 1.11a16.78 16.78 0 004.74 4.54c4 2.1 9.46 1.81 12.16-.62a5.43 5.43 0 00.69-6.92c-1-1.39-3-2.56-8.59-5-6.45-2.78-9.23-4.5-11.77-7.24a16.48 16.48 0 01-3.43-6.25 25 25 0 01-.22-8c1.33-6.23 6-10.58 12.82-11.87a31.66 31.66 0 019.49.26zm-29.34 5.24v5.12H56.66v46.23H45.15V69.26H28.88v-5a49.19 49.19 0 01.12-5.17C29.08 59 39 59 51 59h21.83z"/></svg>`,
  react: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><g fill="#61DAFB"><circle cx="64" cy="64" r="11.4"/><path d="M107.3 45.2c-2.2-.8-4.5-1.6-6.9-2.3.6-2.4 1.1-4.8 1.5-7.1 2.1-13.2-.2-22.5-6.6-26.1-1.9-1.1-4-1.6-6.4-1.6-7 0-15.9 5.2-24.9 13.9-9-8.7-17.9-13.9-24.9-13.9-2.4 0-4.5.5-6.4 1.6-6.4 3.7-8.7 13-6.6 26.1.4 2.3.9 4.7 1.5 7.1-2.4.7-4.7 1.4-6.9 2.3C8.2 50 1.4 56.6 1.4 64s6.9 14 19.3 18.8c2.2.8 4.5 1.6 6.9 2.3-.6 2.4-1.1 4.8-1.5 7.1-2.1 13.2.2 22.5 6.6 26.1 1.9 1.1 4 1.6 6.4 1.6 7.1 0 16-5.2 24.9-13.9 9 8.7 17.9 13.9 24.9 13.9 2.4 0 4.5-.5 6.4-1.6 6.4-3.7 8.7-13 6.6-26.1-.4-2.3-.9-4.7-1.5-7.1 2.4-.7 4.7-1.4 6.9-2.3 12.5-4.8 19.3-11.4 19.3-18.8s-6.8-14-19.3-18.8zM92.5 14.7c4.1 2.4 5.5 9.8 3.8 20.3-.3 2.1-.8 4.3-1.4 6.6-5.2-1.2-10.7-2-16.5-2.5-3.4-4.8-6.9-9.1-10.4-13 7.4-7.3 14.9-12.3 21-12.3 1.3 0 2.5.3 3.5.9zM81.3 74c-1.8 3.2-3.9 6.4-6.1 9.6-3.7.3-7.4.4-11.2.4-3.9 0-7.6-.1-11.2-.4-2.2-3.2-4.2-6.4-6-9.6-1.9-3.3-3.7-6.7-5.3-10 1.6-3.3 3.4-6.7 5.3-10 1.8-3.2 3.9-6.4 6.1-9.6 3.7-.3 7.4-.4 11.2-.4 3.9 0 7.6.1 11.2.4 2.2 3.2 4.2 6.4 6 9.6 1.9 3.3 3.7 6.7 5.3 10-1.7 3.3-3.4 6.6-5.3 10zm8.3-3.3c1.5 3.5 2.7 6.9 3.8 10.3-3.4.8-7 1.4-10.8 1.9 1.2-1.9 2.5-3.9 3.6-6 1.2-2.1 2.3-4.2 3.4-6.2zM64 97.8c-2.4-2.6-4.7-5.4-6.9-8.3 2.3.1 4.6.2 6.9.2 2.3 0 4.6-.1 6.9-.2-2.2 2.9-4.5 5.7-6.9 8.3zm-18.6-15c-3.8-.5-7.4-1.1-10.8-1.9 1.1-3.3 2.3-6.8 3.8-10.3 1.1 2 2.2 4.1 3.4 6.1 1.2 2.2 2.4 4.1 3.6 6.1zm-7-25.5c-1.5-3.5-2.7-6.9-3.8-10.3 3.4-.8 7-1.4 10.8-1.9-1.2 1.9-2.5 3.9-3.6 6-1.2 2.1-2.3 4.2-3.4 6.2zM64 30.2c2.4 2.6 4.7 5.4 6.9 8.3-2.3-.1-4.6-.2-6.9-.2-2.3 0-4.6.1-6.9.2 2.2-2.9 4.5-5.7 6.9-8.3zm22.2 21l-3.6-6c3.8.5 7.4 1.1 10.8 1.9-1.1 3.3-2.3 6.8-3.8 10.3-1.1-2.1-2.2-4.2-3.4-6.2zM31.7 35c-1.7-10.5-.3-17.9 3.8-20.3 1-.6 2.2-.9 3.5-.9 6 0 13.5 4.9 21 12.3-3.5 3.8-7 8.2-10.4 13-5.8.5-11.3 1.4-16.5 2.5-.6-2.3-1-4.5-1.4-6.6zM7 64c0-4.7 5.7-9.7 15.7-13.4 2-.8 4.2-1.5 6.4-2.1 1.6 5 3.6 10.3 6 15.6-2.4 5.3-4.5 10.5-6 15.5C15.3 75.6 7 69.6 7 64zm28.5 49.3c-4.1-2.4-5.5-9.8-3.8-20.3.3-2.1.8-4.3 1.4-6.6 5.2 1.2 10.7 2 16.5 2.5 3.4 4.8 6.9 9.1 10.4 13-7.4 7.3-14.9 12.3-21 12.3-1.3 0-2.5-.3-3.5-.9zM96.3 93c1.7 10.5.3 17.9-3.8 20.3-1 .6-2.2.9-3.5.9-6 0-13.5-4.9-21-12.3 3.5-3.8 7-8.2 10.4-13 5.8-.5 11.3-1.4 16.5-2.5.6 2.3 1 4.5 1.4 6.6zm9-15.6c-2 .8-4.2 1.5-6.4 2.1-1.6-5-3.6-10.3-6-15.6 2.4-5.3 4.5-10.5 6-15.5 13.8 4 22.1 10 22.1 15.6 0 4.7-5.8 9.7-15.7 13.4z"/></g></svg>`,
  rust: `<svg fill="#dea584" class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path d="M62.96.242c-.232.135-1.203 1.528-2.16 3.097-2.4 3.94-2.426 3.942-5.65.55-2.098-2.208-2.605-2.612-3.28-2.607-.44.002-.995.152-1.235.332-.24.18-.916 1.612-1.504 3.183-1.346 3.6-1.41 3.715-2.156 3.86-.46.086-1.343-.407-3.463-1.929-1.565-1.125-3.1-2.045-3.411-2.045-1.291 0-1.655.706-2.27 4.4-.78 4.697-.754 4.681-4.988 2.758-1.71-.776-3.33-1.41-3.603-1.41-.274 0-.792.293-1.15.652-.652.652-.653.655-.475 4.246l.178 3.595-.68.364c-.602.322-1.017.283-3.684-.348-3.48-.822-4.216-.8-4.92.15l-.516.693.692 2.964c.38 1.63.745 3.2.814 3.487.067.287-.05.746-.26 1.02-.348.448-.717.49-3.94.44-5.452-.086-5.761.382-3.51 5.3.718 1.56 1.305 2.98 1.305 3.15 0 .898-.717 1.224-3.794 1.727-1.722.28-3.218.51-3.326.51-.107 0-.43.235-.717.522-.937.936-.671 1.816 1.453 4.814 2.646 3.735 2.642 3.75-1.73 5.421-4.971 1.902-5.072 2.37-1.287 5.96 3.525 3.344 3.53 3.295-.461 5.804C.208 62.8.162 62.846.085 63.876c-.093 1.253-.071 1.275 3.538 3.48 3.57 2.18 3.57 2.246.067 5.56C-.078 76.48.038 77 5.013 78.877c4.347 1.64 4.353 1.66 1.702 5.394-1.502 2.117-1.981 3-1.981 3.653 0 1.223.637 1.535 4.44 2.174 3.206.54 3.92.857 3.92 1.741 0 .182-.588 1.612-1.307 3.177-2.236 4.87-1.981 5.275 3.31 5.275 4.93 0 4.799-.15 3.737 4.294-.8 3.35-.813 3.992-.088 4.715.554.556 1.6.494 4.87-.289 2.499-.596 2.937-.637 3.516-.328l.66.354-.177 3.594c-.178 3.593-.177 3.595.475 4.248.358.36.884.652 1.165.652.282 0 1.903-.63 3.604-1.404 4.22-1.916 4.194-1.932 4.973 2.75.617 3.711.977 4.4 2.294 4.4.327 0 1.83-.88 3.34-1.958 2.654-1.893 3.342-2.19 4.049-1.74.182.115.89 1.67 1.572 3.455 1.003 2.625 1.37 3.31 1.929 3.576 1.062.51 1.72.1 4.218-2.62 3.016-3.286 3.14-3.27 5.602.72 2.72 4.406 3.424 4.396 6.212-.089 2.402-3.864 2.374-3.862 5.621-.47 2.157 2.25 2.616 2.61 3.343 2.61.464 0 1.019-.175 1.23-.388.214-.213.92-1.786 1.568-3.496.649-1.71 1.321-3.2 1.495-3.31.687-.436 1.398-.13 4.048 1.752 1.56 1.108 3.028 1.96 3.377 1.96 1.296 0 1.764-.92 2.302-4.535.46-3.082.554-3.378 1.16-3.685.596-.302.954-.2 3.75 1.07 1.701.77 3.323 1.402 3.604 1.402.282 0 .816-.302 1.184-.672l.672-.67-.184-3.448c-.177-3.29-.16-3.468.364-3.943.54-.488.596-.486 3.615.204 3.656.835 4.338.857 5.025.17.671-.67.664-.818-.254-4.69-1.03-4.346-1.168-4.19 3.78-4.19 3.374 0 3.75-.049 4.18-.523.718-.793.547-1.702-.896-4.779-.729-1.55-1.32-2.96-1.315-3.135.024-.914.743-1.227 4.065-1.767 2.033-.329 3.553-.71 3.829-.96.923-.833.584-1.918-1.523-4.873-2.642-3.703-2.63-3.738 1.599-5.297 5.064-1.866 5.209-2.488 1.419-6.09-3.51-3.335-3.512-3.317.333-5.677 4.648-2.853 4.655-3.496.082-6.335-3.933-2.44-3.93-2.406-.405-5.753 3.78-3.593 3.678-4.063-1.295-5.965-4.388-1.679-4.402-1.72-1.735-5.38 1.588-2.18 1.982-2.903 1.982-3.65 0-1.306-.586-1.598-4.436-2.22-3.216-.52-3.924-.835-3.924-1.75 0-.174.588-1.574 1.307-3.113 1.406-3.013 1.604-4.22.808-4.94-.428-.387-1-.443-4.067-.392-3.208.054-3.618.008-4.063-.439-.486-.488-.48-.557.278-3.725.931-3.88.935-3.975.17-4.694-.777-.73-1.262-.718-4.826.121-2.597.612-3.027.653-3.617.337l-.67-.36.185-3.582.186-3.58-.67-.67c-.369-.37-.891-.67-1.163-.67-.27 0-1.884.64-3.583 1.421-2.838 1.306-3.143 1.393-3.757 1.072-.612-.32-.714-.637-1.237-3.829-.603-3.693-.977-4.412-2.288-4.412-.311 0-1.853.925-3.426 2.055-2.584 1.856-2.93 2.032-3.574 1.807-.533-.186-.843-.59-1.221-1.599-.28-.742-.817-2.172-1.194-3.177-.762-2.028-1.187-2.482-2.328-2.482-.637 0-1.213.458-3.28 2.604-3.25 3.375-3.261 3.374-5.65-.545C66.073 1.78 65.075.382 64.81.24c-.597-.32-1.3-.32-1.85.002m2.96 11.798c2.83 2.014 1.326 6.75-2.144 6.75-3.368 0-5.064-4.057-2.66-6.36 1.358-1.3 3.304-1.459 4.805-.39m-3.558 12.507c1.855.705 2.616.282 6.852-3.8l3.182-3.07 1.347.18c4.225.56 12.627 4.25 17.455 7.666 4.436 3.14 10.332 9.534 12.845 13.93l.537.942-2.38 5.364c-1.31 2.95-2.382 5.673-2.382 6.053 0 .878.576 2.267 1.13 2.726.234.195 2.457 1.265 4.939 2.378l4.51 2.025.178 1.148c.23 1.495.26 5.167.052 6.21l-.163.816h-2.575c-2.987 0-2.756-.267-2.918 3.396-.118 2.656-.76 4.124-2.22 5.075-2.377 1.551-6.304 1.27-7.97-.57-.255-.284-.752-1.705-1.105-3.16-1.03-4.254-2.413-6.64-5.193-8.965-.878-.733-1.595-1.418-1.595-1.522 0-.102.965-.915 2.145-1.803 4.298-3.24 6.77-7.012 7.04-10.747.519-7.126-5.158-13.767-13.602-15.92-2.002-.51-2.857-.526-27.624-.526-14.057 0-25.56-.092-25.56-.204 0-.263 3.125-3.295 4.965-4.816 5.054-4.178 11.618-7.465 18.417-9.22l2.35-.61 3.34 3.387c1.839 1.863 3.64 3.5 4.003 3.637M20.3 46.34c1.539 1.008 2.17 3.54 1.26 5.062-1.405 2.356-4.966 2.455-6.373.178-2.046-3.309 1.895-7.349 5.113-5.24m90.672.13c4.026 2.454.906 8.493-3.404 6.586-2.877-1.273-2.97-5.206-.155-6.64 1.174-.6 2.523-.579 3.56.053M32.163 61.5v15.02h-13.28l-.526-2.285c-1.036-4.5-1.472-9.156-1.211-12.969l.182-2.679 4.565-2.047c2.864-1.283 4.706-2.262 4.943-2.625 1.038-1.584.94-2.715-.518-5.933l-.68-1.502h6.523V61.5M70.39 47.132c2.843.74 4.345 2.245 4.349 4.355.002 1.55-.765 2.52-2.67 3.38-1.348.61-1.562.625-10.063.708l-8.686.084v-8.92h7.782c6.078 0 8.112.086 9.288.393m-2.934 21.554c1.41.392 3.076 1.616 3.93 2.888.898 1.337 1.423 3.076 2.667 8.836 1.05 4.87 1.727 6.46 3.62 8.532 2.345 2.566 1.8 2.466 13.514 2.466 5.61 0 10.198.09 10.198.2 0 .197-3.863 4.764-4.03 4.764-.048 0-2.066-.422-4.484-.939-6.829-1.458-7.075-1.287-8.642 6.032l-1.008 4.702-.91.448c-1.518.75-6.453 2.292-9.01 2.82-4.228.87-8.828 1.162-12.871.821-6.893-.585-16.02-3.259-16.377-4.8-.075-.327-.535-2.443-1.018-4.704-.485-2.26-1.074-4.404-1.31-4.764-1.13-1.724-2.318-1.83-7.547-.674-1.98.44-3.708.796-3.84.796-.248 0-3.923-4.249-3.923-4.535 0-.09 8.728-.194 19.396-.23l19.395-.066.07-6.89c.05-4.865-.018-6.997-.23-7.25-.234-.284-1.485-.358-6.011-.358H53.32v-8.36l6.597.001c3.626.002 7.02.12 7.539.264M37.57 100.02c3.084 1.88 1.605 6.804-2.043 6.8-3.74 0-5.127-4.88-1.94-6.826 1.055-.643 2.908-.63 3.983.026m56.48.206c1.512 1.108 2.015 3.413 1.079 4.95-2.46 4.034-8.612.827-6.557-3.419 1.01-2.085 3.695-2.837 5.478-1.53"/></svg>`,
  go: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><g fill="#00acd7" fill-rule="evenodd"><path d="M11.156 54.829c-.243 0-.303-.122-.182-.303l1.273-1.637c.12-.182.424-.303.666-.303H34.55c.243 0 .303.182.182.364l-1.03 1.576c-.121.181-.424.363-.606.363zM2.004 60.404c-.242 0-.303-.12-.182-.303l1.273-1.636c.121-.182.424-.303.667-.303h27.636c.242 0 .364.182.303.364l-.485 1.454c-.06.243-.303.364-.545.364zM16.67 65.98c-.242 0-.302-.182-.181-.364l.848-1.515c.122-.182.364-.363.607-.363h12.12c.243 0 .364.181.364.424l-.12 1.454c0 .243-.243.425-.425.425zM79.58 53.738c-3.819.97-6.425 1.697-10.182 2.666-.91.243-.97.303-1.758-.606-.909-1.03-1.576-1.697-2.848-2.303-3.819-1.878-7.516-1.333-10.97.91-4.121 2.666-6.242 6.605-6.182 11.514.06 4.849 3.394 8.849 8.182 9.516 4.121.545 7.576-.91 10.303-4 .545-.667 1.03-1.394 1.636-2.243H56.064c-1.272 0-1.575-.788-1.151-1.818.788-1.879 2.242-5.03 3.09-6.606.183-.364.607-.97 1.516-.97h22.06c-.12 1.637-.12 3.273-.363 4.91-.667 4.363-2.303 8.363-4.97 11.878-4.364 5.758-10.06 9.333-17.273 10.303-5.939.788-11.454-.364-16.302-4-4.485-3.394-7.03-7.879-7.697-13.454-.788-6.606 1.151-12.546 5.151-17.758 4.303-5.636 10-9.212 16.97-10.485 5.697-1.03 11.151-.363 16.06 2.97 3.212 2.121 5.515 5.03 7.03 8.545.364.546.122.849-.606 1.03z"/><path d="M99.64 87.253c-5.515-.122-10.546-1.697-14.788-5.334-3.576-3.09-5.818-7.03-6.545-11.697-1.091-6.848.787-12.909 4.909-18.302 4.424-5.819 9.757-8.849 16.97-10.122 6.181-1.09 12-.484 17.272 3.091 4.788 3.273 7.757 7.697 8.545 13.515 1.03 8.182-1.333 14.849-6.97 20.546-4 4.06-8.909 6.606-14.545 7.757-1.636.303-3.273.364-4.848.546zm14.424-24.485c-.06-.788-.06-1.394-.182-2-1.09-6-6.606-9.394-12.363-8.06-5.637 1.272-9.273 4.848-10.606 10.545-1.091 4.727 1.212 9.515 5.575 11.454 3.334 1.455 6.667 1.273 9.879-.363 4.788-2.485 7.394-6.364 7.697-11.576z" fill-rule="nonzero"/></g></svg>`,
  cpp: `<svg class="file-fmt-icon" width="13" height="13" viewBox="0 0 128 128" xmlns="http://www.w3.org/2000/svg"> <path fill="#00599c" d="M118.766 95.82c.89-1.543 1.441-3.28 1.441-4.843V36.78c0-1.558-.55-3.297-1.441-4.84l-55.32 31.94Zm0 0"/> <path fill="#004482" d="m68.36 126.586 46.933-27.094c1.352-.781 2.582-2.129 3.473-3.672l-55.32-31.94L8.12 95.82c.89 1.543 2.121 2.89 3.473 3.672l46.933 27.094c2.703 1.562 7.13 1.562 9.832 0Zm0 0"/> <path fill="#659ad2" d="M118.766 31.941c-.891-1.546-2.121-2.894-3.473-3.671L68.359 1.172c-2.703-1.563-7.129-1.563-9.832 0L11.594 28.27C8.89 29.828 6.68 33.66 6.68 36.78v54.196c0 1.562.55 3.3 1.441 4.843L63.445 63.88Zm0 0"/> <path fill="#fff" d="M63.445 26.035c-20.867 0-37.843 16.977-37.843 37.844s16.976 37.844 37.843 37.844c13.465 0 26.024-7.247 32.77-18.91L79.84 73.335c-3.38 5.84-9.66 9.465-16.395 9.465-10.433 0-18.922-8.488-18.922-18.922 0-10.434 8.49-18.922 18.922-18.922 6.73 0 13.017 3.629 16.39 9.465l16.38-9.477c-6.75-11.664-19.305-18.91-32.77-18.91zM92.88 57.57v4.207h-4.207v4.203h4.207v4.207h4.203V65.98h4.203v-4.203h-4.203V57.57H92.88zm15.766 0v4.207h-4.204v4.203h4.204v4.207h4.207V65.98h4.203v-4.203h-4.203V57.57h-4.207z"/> </svg>`,
  c: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#a9bacd" d="M125 50c-4-32-24-50-62-50C29 0 3 24 3 64c0 39 24 64 64 64 32 0 55-19 58-50H87c-2 11-8 20-20 20-21 0-24-16-24-33 0-23 8-35 22-35 13 0 20 7 22 20z" /></svg>`,
  csharp: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#9B4F96" d="M115.4 30.7L67.1 2.9c-.8-.5-1.9-.7-3.1-.7-1.2 0-2.3.3-3.1.7l-48 27.9c-1.7 1-2.9 3.5-2.9 5.4v55.7c0 1.1.2 2.4 1 3.5l106.8-62c-.6-1.2-1.5-2.1-2.4-2.7z"/><path fill="#68217A" d="M10.7 95.3c.5.8 1.2 1.5 1.9 1.9l48.2 27.9c.8.5 1.9.7 3.1.7 1.2 0 2.3-.3 3.1-.7l48-27.9c1.7-1 2.9-3.5 2.9-5.4V36.1c0-.9-.1-1.9-.6-2.8l-106.6 62z"/><path fill="#fff" d="M85.3 76.1C81.1 83.5 73.1 88.5 64 88.5c-13.5 0-24.5-11-24.5-24.5s11-24.5 24.5-24.5c9.1 0 17.1 5 21.3 12.5l13-7.5c-6.8-11.9-19.6-20-34.3-20-21.8 0-39.5 17.7-39.5 39.5s17.7 39.5 39.5 39.5c14.6 0 27.4-8 34.2-19.8l-12.9-7.6zM97 66.2l.9-4.3h-4.2v-4.7h5.1L100 51h4.9l-1.2 6.1h3.8l1.2-6.1h4.8l-1.2 6.1h2.4v4.7h-3.3l-.9 4.3h4.2v4.7h-5.1l-1.2 6h-4.9l1.2-6h-3.8l-1.2 6h-4.8l1.2-6h-2.4v-4.7H97zm4.8 0h3.8l.9-4.3h-3.8l-.9 4.3z"/></svg>`,
  java: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#0074BD" d="M47.617 98.12s-4.767 2.774 3.397 3.71c9.892 1.13 14.947.968 25.845-1.092 0 0 2.871 1.795 6.873 3.351-24.439 10.47-55.308-.607-36.115-5.969zm-2.988-13.665s-5.348 3.959 2.823 4.805c10.567 1.091 18.91 1.18 33.354-1.6 0 0 1.993 2.025 5.132 3.131-29.542 8.64-62.446.68-41.309-6.336z"/><path fill="#EA2D2E" d="M69.802 61.271c6.025 6.935-1.58 13.17-1.58 13.17s15.289-7.891 8.269-17.777c-6.559-9.215-11.587-13.792 15.635-29.58 0 .001-42.731 10.67-22.324 34.187z"/><path fill="#0074BD" d="M102.123 108.229s3.529 2.91-3.888 5.159c-14.102 4.272-58.706 5.56-71.094.171-4.451-1.938 3.899-4.625 6.526-5.192 2.739-.593 4.303-.485 4.303-.485-4.953-3.487-32.013 6.85-13.743 9.815 49.821 8.076 90.817-3.637 77.896-9.468zM49.912 70.294s-22.686 5.389-8.033 7.348c6.188.828 18.518.638 30.011-.326 9.39-.789 18.813-2.474 18.813-2.474s-3.308 1.419-5.704 3.053c-23.042 6.061-67.544 3.238-54.731-2.958 10.832-5.239 19.644-4.643 19.644-4.643zm40.697 22.747c23.421-12.167 12.591-23.86 5.032-22.285-1.848.385-2.677.72-2.677.72s.688-1.079 2-1.543c14.953-5.255 26.451 15.503-4.823 23.725 0-.002.359-.327.468-.617z"/><path fill="#EA2D2E" d="M76.491 1.587S89.459 14.563 64.188 34.51c-20.266 16.006-4.621 25.13-.007 35.559-11.831-10.673-20.509-20.07-14.688-28.815C58.041 28.42 81.722 22.195 76.491 1.587z"/><path fill="#0074BD" d="M52.214 126.021c22.476 1.437 57-.8 57.817-11.436 0 0-1.571 4.032-18.577 7.231-19.186 3.612-42.854 3.191-56.887.874 0 .001 2.875 2.381 17.647 3.331z"/></svg>`,
  kotlin: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"> <defs> <linearGradient id="di-kotlin-a" x1="500.003" x2="-.097" y1="579.106" y2="1079.206" gradientTransform="translate(15.534 -96.774) scale(.1939)" gradientUnits="userSpaceOnUse"> <stop offset=".003" stop-color="#e44857"/> <stop offset=".469" stop-color="#c711e1"/> <stop offset="1" stop-color="#7f52ff"/> </linearGradient> </defs> <path fill="url(#di-kotlin-a)" d="M112.484 112.484H15.516V15.516h96.968L64 64Zm0 0"/> </svg>`,
  ruby: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><linearGradient id="di-ruby-ruby-original-a" gradientUnits="userSpaceOnUse" x1="157.08" y1="2382.05" x2="131.682" y2="2426.892" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#FB7655"/><stop offset="0" stop-color="#FB7655"/><stop offset=".41" stop-color="#E42B1E"/><stop offset=".99" stop-color="#900"/><stop offset="1" stop-color="#900"/></linearGradient><path fill="url(#di-ruby-ruby-original-a)" d="M97.078 83.214L28.34 124.031l89.003-6.04 6.855-89.745z"/><linearGradient id="di-ruby-ruby-original-b" gradientUnits="userSpaceOnUse" x1="169.731" y1="2419.72" x2="136.998" y2="2441.685" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#871101"/><stop offset="0" stop-color="#871101"/><stop offset=".99" stop-color="#911209"/><stop offset="1" stop-color="#911209"/></linearGradient><path fill="url(#di-ruby-ruby-original-b)" d="M117.488 117.93l-7.649-52.799-20.837 27.514z"/><linearGradient id="di-ruby-ruby-original-c" gradientUnits="userSpaceOnUse" x1="143.542" y1="2380.69" x2="110.81" y2="2402.655" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#871101"/><stop offset="0" stop-color="#871101"/><stop offset=".99" stop-color="#911209"/><stop offset="1" stop-color="#911209"/></linearGradient><path fill="url(#di-ruby-ruby-original-c)" d="M117.592 117.93l-56.044-4.399-32.91 10.385z"/><linearGradient id="di-ruby-ruby-original-d" gradientUnits="userSpaceOnUse" x1="74.817" y1="2435.622" x2="79.891" y2="2402.644" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#fff"/><stop offset="0" stop-color="#fff"/><stop offset=".23" stop-color="#E57252"/><stop offset=".46" stop-color="#DE3B20"/><stop offset=".99" stop-color="#A60003"/><stop offset="1" stop-color="#A60003"/></linearGradient><path fill="url(#di-ruby-ruby-original-d)" d="M28.717 123.928l14.001-45.867-30.81 6.588z"/><linearGradient id="di-ruby-ruby-original-e" gradientUnits="userSpaceOnUse" x1="109.719" y1="2466.413" x2="111.589" y2="2432.757" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#fff"/><stop offset="0" stop-color="#fff"/><stop offset=".23" stop-color="#E4714E"/><stop offset=".56" stop-color="#BE1A0D"/><stop offset=".99" stop-color="#A80D00"/><stop offset="1" stop-color="#A80D00"/></linearGradient><path fill="url(#di-ruby-ruby-original-e)" d="M88.996 92.797l-12.882-50.46-36.866 34.558z"/><linearGradient id="di-ruby-ruby-original-f" gradientUnits="userSpaceOnUse" x1="140.691" y1="2497.523" x2="146.289" y2="2473.401" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#fff"/><stop offset="0" stop-color="#fff"/><stop offset=".18" stop-color="#E46342"/><stop offset=".4" stop-color="#C82410"/><stop offset=".99" stop-color="#A80D00"/><stop offset="1" stop-color="#A80D00"/></linearGradient><path fill="url(#di-ruby-ruby-original-f)" d="M121.275 43.047L86.426 14.585l-9.704 31.373z"/><linearGradient id="di-ruby-ruby-original-g" gradientUnits="userSpaceOnUse" x1="123.6" y1="2506.018" x2="147.719" y2="2518.077" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#fff"/><stop offset="0" stop-color="#fff"/><stop offset=".54" stop-color="#C81F11"/><stop offset=".99" stop-color="#BF0905"/><stop offset="1" stop-color="#BF0905"/></linearGradient><path fill="url(#di-ruby-ruby-original-g)" d="M104.978 4.437L84.481 15.764 71.551 4.285z"/><linearGradient id="di-ruby-ruby-original-h" gradientUnits="userSpaceOnUse" x1="53.674" y1="2444.028" x2="55.66" y2="2424.153" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#fff"/><stop offset="0" stop-color="#fff"/><stop offset=".31" stop-color="#DE4024"/><stop offset=".99" stop-color="#BF190B"/><stop offset="1" stop-color="#BF190B"/></linearGradient><path fill="url(#di-ruby-ruby-original-h)" d="M3.802 100.034l8.586-15.659L5.442 65.72z"/><path fill="#fff" d="M4.981 65.131l6.987 19.821 30.365-6.812L77 45.922l9.783-31.075L71.38 3.969l-26.19 9.802c-8.252 7.675-24.263 22.86-24.84 23.146-.573.291-10.575 19.195-15.369 28.214z"/><linearGradient id="di-ruby-ruby-original-i" gradientUnits="userSpaceOnUse" x1="40.026" y1="2418.781" x2="133.345" y2="2514.739" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#BD0012"/><stop offset="0" stop-color="#BD0012"/><stop offset=".07" stop-color="#fff"/><stop offset=".17" stop-color="#fff"/><stop offset=".27" stop-color="#C82F1C"/><stop offset=".33" stop-color="#820C01"/><stop offset=".46" stop-color="#A31601"/><stop offset=".72" stop-color="#B31301"/><stop offset=".99" stop-color="#E82609"/><stop offset="1" stop-color="#E82609"/></linearGradient><path fill="url(#di-ruby-ruby-original-i)" d="M29.519 29.521c17.882-17.73 40.937-28.207 49.785-19.28 8.843 8.926-.534 30.62-18.418 48.345-17.884 17.725-40.653 28.779-49.493 19.852-8.849-8.92.242-31.191 18.126-48.917z"/><linearGradient id="di-ruby-ruby-original-j" gradientUnits="userSpaceOnUse" x1="111.507" y1="2409.102" x2="83.398" y2="2416.039" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#8C0C01"/><stop offset="0" stop-color="#8C0C01"/><stop offset=".54" stop-color="#990C00"/><stop offset=".99" stop-color="#A80D0E"/><stop offset="1" stop-color="#A80D0E"/></linearGradient><path fill="url(#di-ruby-ruby-original-j)" d="M28.717 123.909l13.89-46.012 46.135 14.82c-16.68 15.642-35.233 28.865-60.025 31.192z"/><linearGradient id="di-ruby-ruby-original-k" gradientUnits="userSpaceOnUse" x1="159.785" y1="2442.837" x2="134.814" y2="2465.217" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#7E110B"/><stop offset="0" stop-color="#7E110B"/><stop offset=".99" stop-color="#9E0C00"/><stop offset="1" stop-color="#9E0C00"/></linearGradient><path fill="url(#di-ruby-ruby-original-k)" d="M77.062 45.831l11.844 46.911c13.934-14.65 26.439-30.401 32.563-49.883l-44.407 2.972z"/><linearGradient id="di-ruby-ruby-original-l" gradientUnits="userSpaceOnUse" x1="168.959" y1="2483.901" x2="156.521" y2="2497.199" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#79130D"/><stop offset="0" stop-color="#79130D"/><stop offset=".99" stop-color="#9E120B"/><stop offset="1" stop-color="#9E120B"/></linearGradient><path fill="url(#di-ruby-ruby-original-l)" d="M121.348 43.097c4.74-14.305 5.833-34.825-16.517-38.635l-18.339 10.13 34.856 28.505z"/><path fill="#9E1209" d="M3.802 99.828c.656 23.608 17.689 23.959 24.945 24.167l-16.759-39.14-8.186 14.973z"/><radialGradient id="di-ruby-ruby-original-m" cx="138.703" cy="2464.789" r="30.601" gradientTransform="matrix(1 0 0 -1 -47.5 2517)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#A80D00"/><stop offset="0" stop-color="#A80D00"/><stop offset=".99" stop-color="#7E0E08"/><stop offset="1" stop-color="#7E0E08"/></radialGradient><path fill="url(#di-ruby-ruby-original-m)" d="M77.128 45.904c10.708 6.581 32.286 19.798 32.723 20.041.68.383 9.304-14.542 11.261-22.976l-43.984 2.935z"/><radialGradient id="di-ruby-ruby-original-n" cx="96.325" cy="2424.465" r="40.679" gradientTransform="matrix(1 0 0 -1 -47.5 2517)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#A30C00"/><stop offset="0" stop-color="#A30C00"/><stop offset=".99" stop-color="#800E08"/><stop offset="1" stop-color="#800E08"/></radialGradient><path fill="url(#di-ruby-ruby-original-n)" d="M42.589 77.897l18.57 35.828c10.98-5.955 19.579-13.211 27.454-20.983L42.589 77.897z"/><linearGradient id="di-ruby-ruby-original-o" gradientUnits="userSpaceOnUse" x1="67.509" y1="2393.115" x2="57.373" y2="2427.506" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#8B2114"/><stop offset="0" stop-color="#8B2114"/><stop offset=".43" stop-color="#9E100A"/><stop offset=".99" stop-color="#B3100C"/><stop offset="1" stop-color="#B3100C"/></linearGradient><path fill="url(#di-ruby-ruby-original-o)" d="M11.914 84.904l-2.631 31.331c4.964 6.781 11.794 7.371 18.96 6.842-5.184-12.9-15.538-38.696-16.329-38.173z"/><linearGradient id="di-ruby-ruby-original-p" gradientUnits="userSpaceOnUse" x1="145.272" y1="2507.076" x2="167.996" y2="2497.045" gradientTransform="matrix(1 0 0 -1 -47.5 2517)"><stop offset="0" stop-color="#B31000"/><stop offset="0" stop-color="#B31000"/><stop offset=".44" stop-color="#910F08"/><stop offset=".99" stop-color="#791C12"/><stop offset="1" stop-color="#791C12"/></linearGradient><path fill="url(#di-ruby-ruby-original-p)" d="M86.384 14.67l36.891 5.177c-1.969-8.343-8.015-13.727-18.32-15.41L86.384 14.67z"/></svg>`,
  php: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="1" y="4.5" width="22" height="15" rx="7.5" fill="#777bb4" stroke="#a5b4fc" stroke-width="0.9"/><path fill="#ffffff" d="M4.2 15.2l1.2-6.2h2.6c1.4 0 2.1.7 1.9 2-.2 1.4-1.1 2.2-2.6 2.2H6.1l-.4 2H4.2zm2.1-3.2h.9c.7 0 1.1-.3 1.2-1 .1-.5-.2-.8-.9-.8h-.8l-.4 1.8zm3.8 3.2l1.2-6.2h1.5l-.4 2h1.4c1.2 0 1.8.6 1.6 1.8l-.5 2.4h-1.5l.4-2.1c.1-.5-.1-.8-.7-.8h-1l-.5 2.9h-1.5zm5.7 0l1.2-6.2h2.6c1.4 0 2.1.7 1.9 2-.2 1.4-1.1 2.2-2.6 2.2h-1.2l-.4 2h-1.5zm2.1-3.2h.9c.7 0 1.1-.3 1.2-1 .1-.5-.2-.8-.9-.8h-.8l-.4 1.8z"/></svg>`,
  swift: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#f05138" d="M126.33 34.06a39.32 39.32 0 00-.79-7.83 28.78 28.78 0 00-2.65-7.58 28.84 28.84 0 00-4.76-6.32 23.42 23.42 0 00-6.62-4.55 27.27 27.27 0 00-7.68-2.53c-2.65-.51-5.56-.51-8.21-.76H30.25a45.46 45.46 0 00-6.09.51 21.82 21.82 0 00-5.82 1.52c-.53.25-1.32.51-1.85.76a33.82 33.82 0 00-5 3.28c-.53.51-1.06.76-1.59 1.26a22.41 22.41 0 00-4.76 6.32 23.61 23.61 0 00-2.65 7.58 78.5 78.5 0 00-.79 7.83v60.39a39.32 39.32 0 00.79 7.83 28.78 28.78 0 002.65 7.58 28.84 28.84 0 004.76 6.32 23.42 23.42 0 006.62 4.55 27.27 27.27 0 007.68 2.53c2.65.51 5.56.51 8.21.76h63.22a45.08 45.08 0 008.21-.76 27.27 27.27 0 007.68-2.53 30.13 30.13 0 006.62-4.55 22.41 22.41 0 004.76-6.32 23.61 23.61 0 002.65-7.58 78.49 78.49 0 00.79-7.83V34.06z"/><path fill="#fefefe" d="M85 96.5c-11.11 6.13-26.38 6.76-41.75.47A64.53 64.53 0 0113.84 73a50 50 0 0010.85 6.32c15.87 7.1 31.73 6.61 42.9 0-15.9-11.66-29.4-26.82-39.46-39.2a43.47 43.47 0 01-5.29-6.82c12.16 10.61 31.5 24 38.38 27.79a271.77 271.77 0 01-27-32.34 266.8 266.8 0 0044.47 34.87c.71.38 1.26.7 1.7 1a32.7 32.7 0 001.21-3.51c3.71-12.89-.53-27.54-9.79-39.67C93.25 33.81 106 57.05 100.66 76.51c-.14.53-.29 1-.45 1.55l.19.22c10.59 12.63 7.68 26 6.35 23.5C101 91 90.37 94.33 85 96.5z"/></svg>`,
  dart: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#00c4b3" d="M35.2 34.9l-8.3-8.3v59.7l.1 2.8c0 1.3.2 2.8.7 4.3l65.6 23.1 16.3-7.2-74.4-74.4z"/><path d="M27.7 93.4zm81.9 15.9l-16.3 7.2-65.4-23.1c1.3 4.8 4 10.1 7 13.2l21.3 21.2 47.6.1 5.8-18.6z" fill="#22d3c5"/><path fill="#0075c9" d="M1.7 65.1C-.4 67.3.7 72 4 75.5l14.7 14.8 9.2 3.3c-.3-1.5-.7-3-.7-4.3l-.1-2.8-.2-59.8m82.7 82.6l7.2-16.4-23-65.6c-1.5-.3-3-.6-4.3-.7l-2.9-.1-59.6.1"/><path d="M93.6 27.3c.2 0 .2 0 0 0 .2 0 .2 0 0 0zm16 82l17.7-5.8V54.8l-20.4-20.5c-3-3-8.3-5.8-13.2-7l23.1 65.6" fill="#00a8e1"/><path fill="#00c4b3" d="M90.5 18.2L75.7 3.5c-3.4-3.4-8-4.4-10.4-2.3L26.9 26.6h59.5l2.9.1c1.3 0 2.8.2 4.3.7l-3.1-9.2z"/></svg>`,
  html: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#E44D26" d="M19.037 113.876L9.032 1.661h109.936l-10.016 112.198-45.019 12.48z"/><path fill="#F16529" d="M64 116.8l36.378-10.086 8.559-95.878H64z"/><path fill="#EBEBEB" d="M64 52.455H45.788L44.53 38.361H64V24.599H29.489l.33 3.692 3.382 37.927H64zm0 35.743l-.061.017-15.327-4.14-.979-10.975H33.816l1.928 21.609 28.193 7.826.063-.017z"/><path fill="#fff" d="M63.952 52.455v13.763h16.947l-1.597 17.849-15.35 4.143v14.319l28.215-7.82.207-2.325 3.234-36.233.335-3.696h-3.708zm0-27.856v13.762h33.244l.276-3.092.628-6.978.329-3.692z"/></svg>`,
  css: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#1572B6" d="M18.814 114.123L8.76 1.352h110.48l-10.064 112.754-45.243 12.543-45.119-12.526z"/><path fill="#33A9DC" d="M64.001 117.062l36.559-10.136 8.601-96.354h-45.16v106.49z"/><path fill="#fff" d="M64.001 51.429h18.302l1.264-14.163H64.001V23.435h34.682l-.332 3.711-3.4 38.114h-30.95V51.429z"/><path fill="#EBEBEB" d="M64.083 87.349l-.061.018-15.403-4.159-.985-11.031H33.752l1.937 21.717 28.331 7.863.063-.018v-14.39z"/><path fill="#fff" d="M81.127 64.675l-1.666 18.522-15.426 4.164v14.39l28.354-7.858.208-2.337 2.406-26.881H81.127z"/><path fill="#EBEBEB" d="M64.048 23.435v13.831H30.64l-.277-3.108-.63-7.012-.331-3.711h34.646zm-.047 27.996v13.831H48.792l-.277-3.108-.631-7.012-.33-3.711h16.447z"/></svg>`,
  sass: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill-rule="evenodd" clip-rule="evenodd" fill="#CB6699" d="M1.219 56.156c0 .703.207 1.167.323 1.618.756 2.933 2.381 5.45 4.309 7.746 2.746 3.272 6.109 5.906 9.554 8.383 2.988 2.148 6.037 4.248 9.037 6.38.515.366 1.002.787 1.561 1.236-.481.26-.881.489-1.297.7-3.959 2.008-7.768 4.259-11.279 6.986-2.116 1.644-4.162 3.391-5.607 5.674-2.325 3.672-3.148 7.584-1.415 11.761.506 1.22 1.278 2.274 2.367 3.053.353.252.749.502 1.162.6 1.058.249 2.136.412 3.207.609l3.033-.002c3.354-.299 6.407-1.448 9.166-3.352 4.312-2.976 7.217-6.966 8.466-12.087.908-3.722.945-7.448-.125-11.153a11.696 11.696 0 00-.354-1.014c-.13-.333-.283-.657-.463-1.072l6.876-3.954.103.088c-.125.409-.258.817-.371 1.23-.817 2.984-1.36 6.02-1.165 9.117.208 3.3 1.129 6.389 3.061 9.146 1.562 2.23 5.284 2.313 6.944.075.589-.795 1.16-1.626 1.589-2.513 1.121-2.315 2.159-4.671 3.23-7.011l.187-.428c-.077 1.108-.167 2.081-.208 3.055-.064 1.521.025 3.033.545 4.48.445 1.238 1.202 2.163 2.62 2.326.97.111 1.743-.333 2.456-.896a10.384 10.384 0 002.691-3.199c1.901-3.491 3.853-6.961 5.576-10.54 1.864-3.871 3.494-7.855 5.225-11.792l.286-.698c.409 1.607.694 3.181 1.219 4.671.61 1.729 1.365 3.417 2.187 5.058.389.775.344 1.278-.195 1.928-2.256 2.72-4.473 5.473-6.692 8.223-.491.607-.98 1.225-1.389 1.888a3.701 3.701 0 00-.48 1.364 1.737 1.737 0 001.383 1.971 9.661 9.661 0 002.708.193c3.097-.228 5.909-1.315 8.395-3.157 3.221-2.386 4.255-5.642 3.475-9.501-.211-1.047-.584-2.065-.947-3.074-.163-.455-.174-.774.123-1.198 2.575-3.677 4.775-7.578 6.821-11.569.081-.157.164-.314.306-.482.663 3.45 1.661 6.775 3.449 9.792-.912.879-1.815 1.676-2.632 2.554-1.799 1.934-3.359 4.034-4.173 6.595-.35 1.104-.619 2.226-.463 3.405.242 1.831 1.742 3.021 3.543 2.604 3.854-.892 7.181-2.708 9.612-5.925 1.636-2.166 1.785-4.582 1.1-7.113-.188-.688-.411-1.365-.651-2.154.951-.295 1.878-.649 2.837-.868 4.979-1.136 9.904-.938 14.702.86 2.801 1.05 5.064 2.807 6.406 5.571 1.639 3.379.733 6.585-2.452 8.721-.297.199-.637.356-.883.605a.869.869 0 00-.205.67c.021.123.346.277.533.275 1.047-.008 1.896-.557 2.711-1.121 2.042-1.413 3.532-3.314 3.853-5.817l.063-.188-.077-1.63c-.031-.094.023-.187.016-.258-.434-3.645-2.381-6.472-5.213-8.688-3.28-2.565-7.153-3.621-11.249-3.788a25.401 25.401 0 00-9.765 1.503c-.897.325-1.786.71-2.688 1.073-.121-.219-.251-.429-.358-.646-.926-1.896-2.048-3.708-2.296-5.882-.176-1.544-.392-3.086-.025-4.613.353-1.469.813-2.913 1.246-4.362.223-.746.066-1.164-.646-1.5a2.854 2.854 0 00-.786-.258c-1.75-.254-3.476-.109-5.171.384-.6.175-1.036.511-1.169 1.175-.076.381-.231.746-.339 1.122-.443 1.563-.757 3.156-1.473 4.645-1.794 3.735-3.842 7.329-5.938 10.897-.227.385-.466.763-.752 1.23-.736-1.54-1.521-2.922-1.759-4.542-.269-1.832-.481-3.661-.025-5.479.339-1.356.782-2.687 1.19-4.025.193-.636.104-.97-.472-1.305-.291-.169-.62-.319-.948-.368a11.643 11.643 0 00-5.354.438c-.543.176-.828.527-.994 1.087-.488 1.652-.904 3.344-1.589 4.915-2.774 6.36-5.628 12.687-8.479 19.013-.595 1.321-1.292 2.596-1.963 3.882-.17.326-.418.613-.63.919-.17-.201-.236-.339-.235-.477.005-.813-.092-1.65.063-2.436a172.189 172.189 0 011.578-7.099c.47-1.946 1.017-3.874 1.538-5.807.175-.647.178-1.252-.287-1.796-.781-.911-2.413-1.111-3.381-.409l-.428.242.083-.69c.204-1.479.245-2.953-.161-4.41-.506-1.816-1.802-2.861-3.686-2.803-.878.027-1.8.177-2.613.497-3.419 1.34-6.048 3.713-8.286 6.568a2.592 2.592 0 01-.757.654c-2.893 1.604-5.795 3.188-8.696 4.778l-3.229 1.769c-.866-.826-1.653-1.683-2.546-2.41-2.727-2.224-5.498-4.393-8.244-6.592-2.434-1.949-4.792-3.979-6.596-6.56-1.342-1.92-2.207-4.021-2.29-6.395-.105-3.025.753-5.789 2.293-8.362 1.97-3.292 4.657-5.934 7.611-8.327 3.125-2.53 6.505-4.678 10.008-6.639 4.901-2.743 9.942-5.171 15.347-6.774 5.542-1.644 11.165-2.585 16.965-1.929 2.28.258 4.494.78 6.527 1.895 1.557.853 2.834 1.97 3.428 3.716.586 1.718.568 3.459.162 5.204-.825 3.534-2.76 6.447-5.195 9.05-3.994 4.267-8.866 7.172-14.351 9.091a39.478 39.478 0 01-9.765 2.083c-2.729.229-5.401-.013-7.985-.962-1.711-.629-3.201-1.591-4.399-2.987-.214-.25-.488-.521-.887-.287-.391.23-.46.602-.329.979.219.626.421 1.278.762 1.838.857 1.405 2.107 2.424 3.483 3.298 2.643 1.681 5.597 2.246 8.66 2.377 4.648.201 9.183-.493 13.654-1.74 6.383-1.78 11.933-4.924 16.384-9.884 3.706-4.13 6.353-8.791 6.92-14.419.277-2.747-.018-5.438-1.304-7.944-1.395-2.715-3.613-4.734-6.265-6.125C68.756 18.179 64.588 17 60.286 17h-4.31c-5.21 0-10.247 1.493-15.143 3.274-3.706 1.349-7.34 2.941-10.868 4.703-7.683 3.839-14.838 8.468-20.715 14.833-2.928 3.171-5.407 6.67-6.833 10.79a40.494 40.494 0 00-1.111 3.746m27.839 36.013c-.333 4.459-2.354 8.074-5.657 11.002-1.858 1.646-3.989 2.818-6.471 3.23-.9.149-1.821.185-2.694-.188-1.245-.532-1.524-1.637-1.548-2.814-.037-1.876.62-3.572 1.521-5.186 1.176-2.104 2.9-3.708 4.741-5.206 2.9-2.361 6.046-4.359 9.268-6.245l.243-.1c.498 1.84.735 3.657.597 5.507zM54.303 70.98c-.235 1.424-.529 2.849-.945 4.229-1.438 4.777-3.285 9.406-5.282 13.973-.369.845-.906 1.616-1.373 2.417a1.689 1.689 0 01-.283.334c-.578.571-1.126.541-1.418-.206-.34-.868-.549-1.797-.729-2.716-.121-.617-.092-1.265-.13-1.897.039-4.494 1.41-8.578 3.736-12.38.959-1.568 2.003-3.062 3.598-4.054a6.27 6.27 0 011.595-.706c.85-.239 1.372.154 1.231 1.006zm17.164 21.868l6.169-7.203c.257 2.675-4.29 8.015-6.169 7.203zm19.703-4.847c-.436.25-.911.43-1.358.661-.409.212-.544-.002-.556-.354a2.385 2.385 0 01.093-.721c.833-2.938 2.366-5.446 4.647-7.486l.16-.082c1.085 3.035-.169 6.368-2.986 7.982z"/></svg>`,
  less: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill-rule="evenodd" clip-rule="evenodd" fill="#2A4D80" d="M122.301 58.635c-.6-1.299-.89-2.836-.952-4.283-.154-3.561-.023-7.135-.184-10.696-.144-3.189-1.282-6.063-4.344-7.707-2.696-1.447-5.821-1.591-8.821-1.625v5.691c1 .034.754.065.998.078 4.029.198 5.379 1.476 5.43 5.473.038 2.972.012 5.946.06 8.917.059 3.605.597 7.046 3.894 9.322.056.039.051.182.083.348-1.678 1.192-3.006 2.727-3.392 4.822a34.53 34.53 0 00-.54 5.153c-.096 3.118.003 6.243-.086 9.361-.07 2.442-1.227 3.588-3.604 4.132-.895.206-1.843.279-2.843.406v5.677c2-.12 3.017-.199 4.387-.347 5.156-.558 8.059-3.241 8.654-8.243.186-1.568.165-3.166.2-4.75.066-2.969.032-5.952.298-8.903.271-3.011 2.461-4.675 5.461-4.509v-5.951c-2 .358-3.843-.507-4.699-2.366zM28.314 70.768C28.313 59.219 28 47.67 28 36.122v-1.817c-3 0-6.226-.029-9.391.014-1.285.017-2.418.127-3.692.301-4.877.664-7.228 2.953-8.092 7.812-.25 1.402-.2 2.859-.221 4.293-.039 2.726.039 5.453-.005 8.178-.055 3.432-1.672 6.092-5.172 6.294-.124.007.573.15-.427.236v5.305c4 .628 5.273 2.243 5.539 5.959.042.592.053 1.189.059 1.784.034 3.32-.004 6.645.146 9.959.141 3.093.828 5.857 3.751 7.48C13.225 93.436 17 93.559 19 93.638v-5.664c0-.048-.21-.092-.405-.104-4.339-.265-5.317-1.443-5.343-5.785-.017-2.875.106-5.75.06-8.625-.058-3.612-.586-7.038-3.856-9.324-.05-.035-.001-.183-.017-.383 2.199-1.39 3.368-3.516 3.686-6.094.176-1.422.235-2.864.26-4.299.05-2.973-.003-5.949.078-8.92.057-2.088 1.39-3.61 3.091-3.952 1.612-.325 2.446-.315 5.446-.466v2.056c0 10.31-.367 20.619-.313 30.929.019 3.531.41 7.012 4.195 8.537 2.058.829 4.263 1.084 6.627 1.642.395-2.312.524-4.23.847-6.128-4.357-1.25-5.042-1.898-5.042-6.29zm26.674-19.893c-7.34-3.51-16.248-.441-19.666 6.921-2.574 5.544-2.482 11.25-.216 16.872 1.229 3.048 3.45 5.33 6.473 6.672 5.904 2.621 11.879 1.984 17.832.144.321-.1.731-.718.692-1.046-.203-1.661-.54-3.306-.841-5.021-1.417.357-2.601.722-3.811.949-3.197.601-6.401.6-9.512-.637-3.072-1.22-5.135-4.73-4.622-7.73h20.872c.255-3 .154-7.125-1.123-10.536-1.14-3.049-3.108-5.167-6.078-6.588zM54.944 63H41.228c.007-4 3.264-7.59 7.537-7.508 3.753.072 6.349 3.508 6.179 7.508zm56.108 12.279c.492-5.054-1.034-7.898-5.534-10.094-1.596-.779-3.29-1.356-4.916-2.078-1.217-.54-2.442-1.087-3.58-1.771-1.108-.665-1.572-1.769-1.408-3.062.161-1.277.982-2.119 2.168-2.359 1.437-.292 2.943-.542 4.388-.424 2.042.167 4.056.69 6.163 1.075l1.332-5.818c-2.851-.434-5.509-.995-8.195-1.207-2.987-.235-5.896.261-8.63 1.67-5.777 2.977-5.883 12.116-.574 15.116 1.586.896 3.283 1.596 4.933 2.38 1.737.827 3.537 1.546 5.199 2.504 1.262.727 1.713 1.996 1.375 3.475-.313 1.375-1.354 1.988-2.577 2.105-1.86.177-3.768.347-5.609.128-2.217-.264-4.387-.937-6.658-1.451l-1.158 5.79c5.333 2.002 10.61 2.33 15.938 1.149 4.459-.988 6.999-3.596 7.343-7.128zm-28.415-9.452c-1.959-1.039-4.066-1.797-6.088-2.723-1.255-.575-2.584-1.074-3.69-1.871-2.127-1.533-1.731-4.472.746-5.258 1.421-.452 3.028-.592 4.521-.48 2.034.153 4.041.679 6.162 1.063l1.258-5.546c-1.077-.293-2.052-.612-3.051-.822-3.971-.836-7.963-1.16-11.874.215-3.36 1.182-5.691 3.392-6.152 7.11-.516 4.152.861 7.43 4.696 9.402 1.535.79 3.18 1.363 4.747 2.095 1.564.73 3.161 1.427 4.614 2.343 1.111.7 1.549 1.885 1.236 3.255-.311 1.358-1.301 2.042-2.533 2.169-1.86.191-3.769.368-5.611.153-2.226-.26-4.403-.935-6.714-1.455-.341 1.613-.741 3.238-.99 4.885-.054.358.345 1.046.681 1.163 5.384 1.866 10.864 2.134 16.34.521 3.27-.962 5.557-3.051 6.018-6.623.523-4.055-.444-7.544-4.316-9.596z"/></svg>`,
  json: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><linearGradient id="di-json-a" x1="-670.564" x2="-583.105" y1="-280.831" y2="-368.306" gradientTransform="matrix(.9988 0 0 -.9987 689.011 -259.008)" gradientUnits="userSpaceOnUse"><stop offset="0"/><stop offset="1" stop-color="#fff"/></linearGradient><path fill="url(#di-json-a)" fill-rule="evenodd" d="M63.895 94.303c27.433 37.398 54.281-10.438 54.241-39.205-.046-34.012-34.518-53.021-54.263-53.021C32.182 2.077 2 28.269 2 64.105 2 103.937 36.596 126 63.873 126c-6.172-.889-26.742-5.296-27.019-52.674-.186-32.044 10.453-44.846 26.974-39.214.37.137 18.223 7.18 18.223 30.187 0 22.908-18.156 30.004-18.156 30.004z" clip-rule="evenodd"/><linearGradient id="di-json-b" x1="-579.148" x2="-666.607" y1="-364.34" y2="-276.873" gradientTransform="matrix(.9988 0 0 -.9987 689.011 -259.008)" gradientUnits="userSpaceOnUse"><stop offset="0"/><stop offset="1" stop-color="#fff"/></linearGradient><path fill="url(#di-json-b)" fill-rule="evenodd" d="M63.863 34.086C45.736 27.838 23.53 42.778 23.53 72.703 23.53 121.565 59.739 126 64.128 126 95.818 126 126 99.808 126 63.972 126 24.14 91.404 2.077 64.127 2.077c7.555-1.046 40.719 8.176 40.719 53.504 0 29.559-24.764 45.651-40.87 38.776-.37-.137-18.223-7.18-18.223-30.187 0-22.91 18.11-30.085 18.11-30.084z" clip-rule="evenodd"/></svg>`,
  config: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#eab308" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="13" y2="17"/></svg>`,
  markdown: `<svg fill="#38bdf8" class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path style="line-height:normal;font-variant-ligatures:normal;font-variant-position:normal;font-variant-caps:normal;font-variant-numeric:normal;font-variant-alternates:normal;font-variant-east-asian:normal;font-feature-settings:normal;font-variation-settings:normal;text-indent:0;text-align:start;text-decoration-line:none;text-decoration-style:solid;text-decoration-color:#000;text-transform:none;text-orientation:mixed;white-space:normal;shape-padding:0;shape-margin:0;inline-size:0;isolation:auto;mix-blend-mode:normal;solid-color:#000;solid-opacity:1" d="M11.95 24.348c-5.836 0-10.618 4.867-10.618 10.681v57.942c0 5.814 4.782 10.681 10.617 10.681h104.102c5.835 0 10.617-4.867 10.617-10.681V35.03c0-5.814-4.783-10.681-10.617-10.681H14.898l-.002-.002H11.95zm-.007 9.543h104.108c.625 0 1.076.423 1.076 1.14v57.94c0 .717-.453 1.14-1.076 1.14H11.949c-.623 0-1.076-.423-1.076-1.14V35.029c0-.715.451-1.135 1.07-1.138z" color="#000" font-weight="400" font-family="sans-serif" overflow="visible"/><path d="M20.721 84.1V43.9H32.42l11.697 14.78L55.81 43.9h11.696v40.2H55.81V61.044l-11.694 14.78-11.698-14.78V84.1H20.722zm73.104 0L76.28 64.591h11.697V43.9h11.698v20.69h11.698zm0 0"/></svg>`,
  shell: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#293138" d="M112.205 26.129 71.8 2.142A15.326 15.326 0 0 0 64.005 0c-2.688 0-5.386.717-7.796 2.152L15.795 26.14C10.976 28.999 8 34.289 8 40.018v47.975c0 5.729 2.967 11.019 7.796 13.878L56.2 125.858A15.193 15.193 0 0 0 63.995 128a15.32 15.32 0 0 0 7.796-2.142l40.414-23.987c4.819-2.86 7.796-8.16 7.796-13.878V40.007c0-5.718-2.967-11.019-7.796-13.878zm-31.29 74.907.063 3.448c0 .418-.267.889-.588 1.06l-2.046 1.178c-.321.16-.6-.032-.6-.45l-.032-3.394c-1.745.728-3.523.9-4.647.45-.214-.086-.31-.397-.225-.76l.739-3.117c.064-.246.193-.493.364-.643a.726.726 0 0 1 .193-.139c.117-.064.235-.075.332-.032 1.22.407 2.773.214 4.272-.535 1.907-.964 3.18-2.913 3.16-4.84-.022-1.757-.964-2.474-3.267-2.496-2.934.01-5.675-.567-5.718-4.894-.032-3.555 1.81-7.26 4.744-9.595l-.032-3.48c0-.428.257-.9.589-1.07l1.98-1.264c.322-.161.6.042.6.46l.033 3.48c1.456-.578 2.72-.738 3.865-.47.247.063.364.406.257.802l-.77 3.084a1.372 1.372 0 0 1-.354.622.825.825 0 0 1-.203.15c-.108.053-.204.064-.3.053-.525-.118-1.767-.385-3.727.6-2.056 1.038-2.773 2.827-2.763 4.155.022 1.585.825 2.066 3.63 2.11 3.738.063 5.344 1.691 5.387 5.45.053 3.684-1.917 7.657-4.937 10.077zm28.206-64.787L70.89 59.86c-4.765 2.784-8.278 5.911-8.288 11.662v47.107c0 3.437 1.392 5.665 3.523 6.318a12.81 12.81 0 0 1-2.12.204c-2.239 0-4.445-.61-6.383-1.757L17.219 99.408c-3.951-2.345-6.403-6.725-6.403-11.426V40.007c0-4.7 2.452-9.08 6.403-11.426L57.634 4.594a12.555 12.555 0 0 1 6.382-1.756c2.238 0 4.444.61 6.382 1.756l40.415 23.987c3.33 1.981 5.579 5.397 6.21 9.242-1.36-2.86-4.38-3.63-7.902-1.574z"/><path fill="#4fa847" d="m101.614 92.619-10.066 6.018c-.268.16-.46.332-.46.653v2.635c0 .32.214.46.481.3l10.216-6.212c.268-.16.31-.45.31-.77v-2.324c0-.322-.213-.45-.481-.3z"/></svg>`,
  powershell: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" xml:space="preserve" viewBox="0 0 128 128"><linearGradient id="di-powershell-a" x1="96.306" x2="25.454" y1="35.144" y2="98.431" gradientTransform="matrix(1 0 0 -1 0 128)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#a9c8ff"/><stop offset="1" stop-color="#c7e6ff"/></linearGradient><path fill="url(#di-powershell-a)" fill-rule="evenodd" d="M7.2 110.5c-1.7 0-3.1-.7-4.1-1.9-1-1.2-1.3-2.9-.9-4.6l18.6-80.5c.8-3.4 4-6 7.4-6h92.6c1.7 0 3.1.7 4.1 1.9 1 1.2 1.3 2.9.9 4.6l-18.6 80.5c-.8 3.4-4 6-7.4 6H7.2z" clip-rule="evenodd" opacity=".8"/><linearGradient id="di-powershell-b" x1="25.336" x2="94.569" y1="98.33" y2="36.847" gradientTransform="matrix(1 0 0 -1 0 128)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#2d4664"/><stop offset=".169" stop-color="#29405b"/><stop offset=".445" stop-color="#1e2f43"/><stop offset=".79" stop-color="#0c131b"/><stop offset="1"/></linearGradient><path fill="url(#di-powershell-b)" fill-rule="evenodd" d="M120.3 18.5H28.5c-2.9 0-5.7 2.3-6.4 5.2L3.7 104.3c-.7 2.9 1.1 5.2 4 5.2h91.8c2.9 0 5.7-2.3 6.4-5.2l18.4-80.5c.7-2.9-1.1-5.3-4-5.3z" clip-rule="evenodd"/><path fill="#2C5591" fill-rule="evenodd" d="M64.2 88.3h22.3c2.6 0 4.7 2.2 4.7 4.9s-2.1 4.9-4.7 4.9H64.2c-2.6 0-4.7-2.2-4.7-4.9s2.1-4.9 4.7-4.9zM78.7 66.5c-.4.8-1.2 1.6-2.6 2.6L34.6 98.9c-2.3 1.6-5.5 1-7.3-1.4-1.7-2.4-1.3-5.7.9-7.3l37.4-27.1v-.6l-23.5-25c-1.9-2-1.7-5.3.4-7.4 2.2-2 5.5-2 7.4 0l28.2 30c1.7 1.9 1.8 4.5.6 6.4z" clip-rule="evenodd"/><path fill="#FFF" fill-rule="evenodd" d="M77.6 65.5c-.4.8-1.2 1.6-2.6 2.6L33.6 97.9c-2.3 1.6-5.5 1-7.3-1.4-1.7-2.4-1.3-5.7.9-7.3l37.4-27.1v-.6l-23.5-25c-1.9-2-1.7-5.3.4-7.4 2.2-2 5.5-2 7.4 0l28.2 30c1.7 1.8 1.8 4.4.5 6.4zM63.5 87.8h22.3c2.6 0 4.7 2.1 4.7 4.6 0 2.6-2.1 4.6-4.7 4.6H63.5c-2.6 0-4.7-2.1-4.7-4.6 0-2.6 2.1-4.6 4.7-4.6z" clip-rule="evenodd"/></svg>`,
  batch: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13"><rect x="2" y="3" width="20" height="18" rx="3" fill="#1e293b" stroke="#94a3b8" stroke-width="1.5"/><polyline points="6 8 10 12 6 16" fill="none" stroke="#f59e0b" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><line x1="12" y1="16" x2="18" y2="16" stroke="#f59e0b" stroke-width="2" stroke-linecap="round"/></svg>`,
  docker: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill-rule="evenodd" clip-rule="evenodd" fill="#3A4D54" d="M73.8 50.8h11.3v11.5h5.7c2.6 0 5.3-.5 7.8-1.3 1.2-.4 2.6-1 3.8-1.7-1.6-2.1-2.4-4.7-2.6-7.3-.3-3.5.4-8.1 2.8-10.8l1.2-1.4 1.4 1.1c3.6 2.9 6.5 6.8 7.1 11.4 4.3-1.3 9.3-1 13.1 1.2l1.5.9-.8 1.6c-3.2 6.2-9.9 8.2-16.4 7.8-9.8 24.3-31 35.8-56.8 35.8-13.3 0-25.5-5-32.5-16.8l-.1-.2-1-2.1c-2.4-5.2-3.1-10.9-2.6-16.6l.2-1.7h9.6V50.8h11.3V39.6h22.5V28.3h13.5v22.5z"/><path fill="#00AADA" d="M110.4 55.1c.8-5.9-3.6-10.5-6.4-12.7-3.1 3.6-3.6 13.2 1.3 17.2-2.8 2.4-8.5 4.7-14.5 4.7H18.6c-.6 6.2.5 11.9 3 16.8l.8 1.5c.5.9 1.1 1.7 1.7 2.6 3 .2 5.7.3 8.2.2 4.9-.1 8.9-.7 12-1.7.5-.2.9.1 1.1.5.2.5-.1.9-.5 1.1-.4.1-.8.3-1.3.4-2.4.7-5 1.1-8.3 1.3h-.6c-1.3.1-2.7.1-4.2.1-1.6 0-3.1 0-4.9-.1 6 6.8 15.4 10.8 27.2 10.8 25 0 46.2-11.1 55.5-35.9 6.7.7 13.1-1 16-6.7-4.5-2.7-10.5-1.8-13.9-.1z"/><path fill="#28B8EB" d="M110.4 55.1c.8-5.9-3.6-10.5-6.4-12.7-3.1 3.6-3.6 13.2 1.3 17.2-2.8 2.4-8.5 4.7-14.5 4.7h-68c-.3 9.5 3.2 16.7 9.5 21 4.9-.1 8.9-.7 12-1.7.5-.2.9.1 1.1.5.2.5-.1.9-.5 1.1-.4.1-.8.3-1.3.4-2.4.7-5.2 1.2-8.5 1.4l-.1-.1c8.5 4.4 20.8 4.3 35-1.1 15.8-6.1 30.6-17.7 40.9-30.9-.2.1-.4.1-.5.2z"/><path fill="#028BB8" d="M18.7 71.8c.4 3.3 1.4 6.4 2.9 9.3l.8 1.5c.5.9 1.1 1.7 1.7 2.6 3 .2 5.7.3 8.2.2 4.9-.1 8.9-.7 12-1.7.5-.2.9.1 1.1.5.2.5-.1.9-.5 1.1-.4.1-.8.3-1.3.4-2.4.7-5.2 1.2-8.5 1.4h-.4c-1.3.1-2.7.1-4.1.1-1.6 0-3.2 0-4.9-.1 6 6.8 15.5 10.8 27.3 10.8 21.4 0 40-8.1 50.8-26H18.7v-.1z"/><path fill="#019BC6" d="M23.5 71.8c1.3 5.8 4.3 10.4 8.8 13.5 4.9-.1 8.9-.7 12-1.7.5-.2.9.1 1.1.5.2.5-.1.9-.5 1.1-.4.1-.8.3-1.3.4-2.4.7-5.2 1.2-8.6 1.4 8.5 4.4 20.8 4.3 34.9-1.1 8.5-3.3 16.8-8.2 24.2-14.1H23.5z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#00ACD3" d="M28.4 52.7h9.8v9.8h-9.8v-9.8zm.8.8h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm3-12h9.8v9.8h-9.8v-9.8zm.9.8h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#23C2EE" d="M39.6 52.7h9.8v9.8h-9.8v-9.8zm.9.8h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#00ACD3" d="M50.9 52.7h9.8v9.8h-9.8v-9.8zm.8.8h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#23C2EE" d="M50.9 41.5h9.8v9.8h-9.8v-9.8zm.8.8h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm3.1 10.4H72v9.8h-9.8v-9.8zm.8.8h.8v8.1H63v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#00ACD3" d="M62.2 41.5H72v9.8h-9.8v-9.8zm.8.8h.8v8.1H63v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#23C2EE" d="M62.2 30.2H72V40h-9.8v-9.8zm.8.8h.8v8.1H63V31zm1.5 0h.8v8.1h-.8V31zm1.4 0h.8v8.1h-.8V31zm1.5 0h.8v8.1h-.8V31zm1.5 0h.8v8.1h-.8V31zm1.5 0h.8v8.1h-.8V31z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#00ACD3" d="M73.5 52.7h9.8v9.8h-9.8v-9.8zm.8.8h.8v8.1h-.8v-8.1zm1.4 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1zm1.5 0h.8v8.1h-.8v-8.1z"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#D4EEF1" d="M48.8 78.3c1.5 0 2.7 1.2 2.7 2.7 0 1.5-1.2 2.7-2.7 2.7-1.5 0-2.7-1.2-2.7-2.7 0-1.5 1.2-2.7 2.7-2.7"/><path fill-rule="evenodd" clip-rule="evenodd" fill="#3A4D54" d="M48.8 79.1c.2 0 .5 0 .7.1-.2.1-.4.4-.4.7 0 .4.4.8.8.8.3 0 .6-.2.7-.4.1.2.1.5.1.7 0 1.1-.9 1.9-1.9 1.9-1.1 0-1.9-.9-1.9-1.9 0-1 .8-1.9 1.9-1.9M1.1 72.8h125.4c-2.7-.7-8.6-1.6-7.7-5.2-5 5.7-16.9 4-20 1.2-3.4 4.9-23 3-24.3-.8-4.2 5-17.3 5-21.5 0-1.4 3.8-21 5.7-24.3.8-3 2.8-15 4.5-20-1.2 1.1 3.5-4.9 4.5-7.6 5.2"/><path fill="#BFDBE0" d="M56 97.8c-6.7-3.2-10.3-7.5-12.4-12.2-2.5.7-5.5 1.2-8.9 1.4-1.3.1-2.7.1-4.1.1-1.7 0-3.4 0-5.2-.1 6 6 13.6 10.7 27.5 10.8H56z"/><path fill="#D4EEF1" d="M46.1 89.9c-.9-1.3-1.8-2.8-2.5-4.3-2.5.7-5.5 1.2-8.9 1.4 2.3 1.2 5.7 2.4 11.4 2.9z"/></svg>`,
  git: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#F34F29" d="M124.737 58.378L69.621 3.264c-3.172-3.174-8.32-3.174-11.497 0L46.68 14.71l14.518 14.518c3.375-1.139 7.243-.375 9.932 2.314 2.703 2.706 3.461 6.607 2.294 9.993l13.992 13.993c3.385-1.167 7.292-.413 9.994 2.295 3.78 3.777 3.78 9.9 0 13.679a9.673 9.673 0 01-13.683 0 9.677 9.677 0 01-2.105-10.521L68.574 47.933l-.002 34.341a9.708 9.708 0 012.559 1.828c3.778 3.777 3.778 9.898 0 13.683-3.779 3.777-9.904 3.777-13.679 0-3.778-3.784-3.778-9.905 0-13.683a9.65 9.65 0 013.167-2.11V47.333a9.581 9.581 0 01-3.167-2.111c-2.862-2.86-3.551-7.06-2.083-10.576L41.056 20.333 3.264 58.123a8.133 8.133 0 000 11.5l55.117 55.114c3.174 3.174 8.32 3.174 11.499 0l54.858-54.858a8.135 8.135 0 00-.001-11.501z"/></svg>`,
  database: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#0ea5e9" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M21 12c0 1.66-4 3-9 3s-9-1.34-9-3"/><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5"/></svg>`,
  vue: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path d="M0 8.934l49.854.158 14.167 24.47 14.432-24.47L128 8.935l-63.834 110.14zm126.98.637l-24.36.02-38.476 66.053L25.691 9.592.942 9.572l63.211 107.89zm-25.149-.008l-22.745.168-15.053 24.647L49.216 9.73l-22.794-.168 37.731 64.476zm-75.834-.17l23.002.009m-23.002-.01l23.002.01" fill="none"/><path d="M25.997 9.393l23.002.009L64.035 34.36 79.018 9.404 102 9.398 64.15 75.053z" fill="#35495e"/><path d="M.91 9.569l25.067-.172 38.15 65.659L101.98 9.401l25.11.026-62.966 108.06z" fill="#41b883"/></svg>`,
  svelte: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path d="M 110.43093,16.935847 C 98.552474,-0.076153 75.089104,-5.118154 58.130818,5.695846 l -29.793,19.000001 c -4.030441,2.529 -7.488786,5.871 -10.15468,9.814 -2.665895,3.943 -4.479469,8.399 -5.325138,13.083 a 25.478172,30.64 0 0 0 -0.572094,6.396 c 0.0183,5.831 1.446866,11.571 4.163485,16.729995 -2.546986,3.87201 -4.285721,8.22 -5.110602,12.78201 a 25.347621,30.483 0 0 0 0.345086,14.41199 c 1.072679,4.732998 3.078336,9.203998 5.900559,13.151998 11.877618,17.011 35.393374,22.053 52.299272,11.24 l 29.762238,-19.001 c 4.027946,-2.532 7.482126,-5.877998 10.141386,-9.824998 2.65841,-3.947 4.46282,-8.40699 5.29686,-13.093 0.3825,-2.107 0.57458,-4.244 0.5721,-6.386 -0.007,-5.81999 -1.41778,-11.550995 -4.11194,-16.708995 2.54616,-3.869 4.28489,-8.213 5.11143,-12.771 0.36921,-2.109 0.55713,-4.245 0.56212,-6.386 0.002,-7.595 -2.37152,-15 -6.78697,-21.178 z" fill="#ff3e00" id="di-svelte-path598" style="stroke-width:0.911885" /><path d="m 55.218941,112.66204 a 28.463375,34.23 0 0 1 -5.953776,0.76 c -3.820895,0.001 -7.585244,-0.925 -10.970416,-2.7 -3.384341,-1.774 -6.288887,-4.343 -8.464177,-7.487 -2.655917,-3.716 -4.082827,-8.171 -4.080332,-12.74 a 15.657767,18.83 0 0 1 0.332613,-3.833 15.424937,18.55 0 0 1 0.719276,-2.782 l 0.562116,-1.708 1.51921,1.156 c 3.528195,2.591 7.470493,4.564 11.658097,5.834 l 1.104275,0.333 -0.103941,1.104 v 0.573 c -0.0025,1.381 0.427408,2.73 1.228174,3.854 0.646933,0.958 1.51838,1.744 2.537839,2.288 a 8.2621121,9.936 0 0 0 3.311997,0.837 8.2513022,9.923 0 0 0 1.79029,-0.229 7.2717563,8.745 0 0 0 1.832699,-0.802 l 29.760566,-19.094 c 0.892236,-0.566 1.627311,-1.349 2.135377,-2.276 0.507236,-0.927 0.771662,-1.968 0.768337,-3.026 -0.0084,-1.381 -0.449027,-2.725 -1.259773,-3.844 -0.656912,-0.946 -1.533347,-1.718 -2.553637,-2.252 a 8.3128357,9.997 0 0 0 -3.307008,-0.81 8.246313,9.917 0 0 0 -1.79029,0.23 6.9383115,8.344 0 0 0 -1.821058,0.801 l -11.346268,7.25 a 24.375558,29.314 0 0 1 -6.04774,2.656 c -1.945787,0.502 -3.945624,0.758 -5.954608,0.76 -3.820063,0 -7.582749,-0.926 -10.967089,-2.698 -3.384341,-1.772 -6.289718,-4.338 -8.467502,-7.478 -2.652591,-3.718 -4.079502,-8.172 -4.080334,-12.74 0.0016,-1.285 0.113089,-2.567 0.332615,-3.833 0.509728,-2.816 1.597374,-5.495 3.196411,-7.867 1.598207,-2.373 3.67205,-4.387 6.089317,-5.914 l 29.792168,-18.99 c 1.869286,-1.19 3.908205,-2.09 6.04774,-2.667 1.945787,-0.499 3.945625,-0.75 5.953776,-0.75 3.82921,-0.01 7.603538,0.91 10.999519,2.681 3.395981,1.77 6.311338,4.34 8.497439,7.486 2.636787,3.727 4.045417,8.184 4.028777,12.75 a 15.748404,18.939 0 0 1 -0.33344,3.844 15.407475,18.529 0 0 1 -0.71845,2.781 l -0.56211,1.708 -1.519216,-1.114 c -3.525699,-2.595 -7.468833,-4.568 -11.658096,-5.834 l -1.104275,-0.343 0.103941,-1.105 v -0.572 c 0,-1.385 -0.429072,-2.735 -1.228174,-3.865 -0.65608,-0.945 -1.530022,-1.716 -2.549481,-2.25 a 8.3086779,9.992 0 0 0 -3.301186,-0.813 8.2213671,9.887 0 0 0 -1.768671,0.271 6.8185708,8.2 0 0 0 -1.831867,0.802 l -29.792165,18.99 a 5.8797701,7.071 0 0 0 -1.836857,1.79 4.7505482,5.713 0 0 0 -0.962914,2.377 5.0365955,6.057 0 0 0 -0.135541,1.104 c -8.31e-4,1.378 0.42824,2.722 1.228174,3.844 0.655248,0.945 1.530021,1.717 2.548649,2.25 a 8.2986996,9.98 0 0 0 3.301186,0.812 8.2471446,9.918 0 0 0 1.79029,-0.23 6.9433007,8.35 0 0 0 1.832699,-0.801 l 11.367057,-7.292 a 24.218399,29.125 0 0 1 6.04774,-2.656 28.52574,34.305 0 0 1 5.953776,-0.76 c 3.821727,0 7.586076,0.925 10.972078,2.697 3.386003,1.772 6.293877,4.339 8.473325,7.48 2.652591,3.717 4.079498,8.171 4.080338,12.74 0.003,1.299 -0.11226,2.596 -0.34343,3.874 -0.506403,2.817 -1.594046,5.497 -3.192254,7.87 -1.599037,2.372 -3.673715,4.385 -6.093476,5.911 l -29.739779,18.99 a 24.308205,29.233 0 0 1 -6.057719,2.667 z" fill="#ffffff" id="di-svelte-path600" style="stroke-width:0.911885" /></svg>`,
  lua: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><path fill="#000080" d="M112.956.708c-7.912 0-14.335 6.424-14.335 14.336s6.424 14.335 14.335 14.335 14.335-6.41 14.335-14.335c0-7.912-6.424-14.336-14.335-14.336zM64 15.058c-27.02 0-48.956 21.935-48.956 48.955S36.979 112.97 64 112.97c27.02 0 48.956-21.935 48.956-48.956 0-27.02-21.936-48.956-48.956-48.956z"/><path fill="#fff" d="M84.285 29.392c-7.91 0-14.335 6.424-14.335 14.335s6.424 14.336 14.335 14.336 14.336-6.424 14.336-14.336-6.424-14.335-14.335-14.335zM30.773 56.36v32.119h19.961v-3.611H34.87V56.359Zm57.584 8.37c-3.354 0-6.126.975-7.668 2.692-1.055 1.19-1.488 2.516-1.582 4.801h3.705c.311-2.826 1.988-4.098 5.423-4.098 3.3 0 5.153 1.231 5.153 3.435v.974c0 1.542-.92 2.205-3.827 2.556-5.193.663-5.991.839-7.398 1.407-2.69 1.095-4.057 3.164-4.057 6.166 0 4.193 2.908 6.83 7.574 6.83 2.907 0 5.247-1.014 7.843-3.395.257 2.34 1.407 3.395 3.787 3.395.757 0 1.325-.081 2.515-.392v-2.773a2.917 2.917 0 0 1-.798.095c-1.284 0-1.988-.663-1.988-1.812V71.032c0-4.098-3.002-6.302-8.682-6.302zm-33.742.664V83.19c0 3.84 2.867 6.302 7.357 6.302 3.395 0 5.545-1.19 7.709-4.233v3.219h3.3V65.393h-3.652v13.09c0 4.72-2.475 7.804-6.302 7.804-2.907 0-4.76-1.772-4.76-4.544v-16.35Zm38.773 11.67v4.139c0 1.244-.365 1.988-1.46 3.002-1.502 1.366-3.3 2.07-5.464 2.07-2.867 0-4.544-1.367-4.544-3.706 0-2.42 1.636-3.665 5.558-4.233 3.881-.528 4.68-.703 5.91-1.271z"/><path fill="#808080" d="M61.733 0a64.06 64.06 0 0 0-5.57.436l.179 1.458a62.596 62.596 0 0 1 5.442-.426zm5.585.046-.075 1.468a62.432 62.432 0 0 1 5.433.52L72.88.578a63.91 63.91 0 0 0-5.561-.532Zm-16.665 1.31a63.301 63.301 0 0 0-5.409 1.398l.43 1.405a61.835 61.835 0 0 1 5.284-1.367Zm27.72.237-.33 1.431a62.536 62.536 0 0 1 5.262 1.455l.452-1.397a63.998 63.998 0 0 0-5.384-1.489ZM39.98 4.623a63.447 63.447 0 0 0-5.081 2.323l.668 1.308a61.98 61.98 0 0 1 4.964-2.27zm49.012.41-.573 1.353a62.539 62.539 0 0 1 4.929 2.346l.688-1.298a64.012 64.012 0 0 0-5.044-2.4ZM30.04 9.706a63.95 63.95 0 0 0-4.6 3.17l.886 1.173a62.484 62.484 0 0 1 4.494-3.098zm-8.906 6.728a64.247 64.247 0 0 0-3.983 3.918l1.075 1.001a62.774 62.774 0 0 1 3.891-3.827zm-7.61 8.165a64.04 64.04 0 0 0-3.247 4.546l1.231.8a62.571 62.571 0 0 1 3.172-4.44zm-6.086 9.357a63.459 63.459 0 0 0-2.408 5.042l1.352.574a61.99 61.99 0 0 1 2.352-4.925zm113.623.973-1.31.667a62.616 62.616 0 0 1 2.263 4.967l1.362-.55a64.073 64.073 0 0 0-2.315-5.083zM3.075 44.23a63.382 63.382 0 0 0-1.49 5.385l1.432.328a61.91 61.91 0 0 1 1.455-5.26Zm122.166 1.049-1.404.429a62.513 62.513 0 0 1 1.366 5.285l1.437-.306a63.983 63.983 0 0 0-1.399-5.409zM.574 55.108a64.093 64.093 0 0 0-.528 5.561l1.467.075a62.622 62.622 0 0 1 .516-5.434Zm126.988 1.088-1.458.179a62.465 62.465 0 0 1 .428 5.441l1.468-.05a63.916 63.916 0 0 0-.438-5.57zM1.468 66.205 0 66.255a64.082 64.082 0 0 0 .435 5.57l1.458-.179a62.61 62.61 0 0 1-.425-5.441Zm125.018 1.071a62.63 62.63 0 0 1-.518 5.434l1.455.203a64.16 64.16 0 0 0 .53-5.561zM2.79 77.031l-1.437.304a63.332 63.332 0 0 0 1.398 5.41l1.405-.43A61.864 61.864 0 0 1 2.79 77.03Zm122.188 1.046a61.966 61.966 0 0 1-1.457 5.26l1.397.454a63.43 63.43 0 0 0 1.492-5.384zM5.981 87.459l-1.362.551a63.434 63.434 0 0 0 2.323 5.082l1.307-.669a61.968 61.968 0 0 1-2.268-4.964Zm115.627.99a61.98 61.98 0 0 1-2.354 4.925l1.296.69a63.447 63.447 0 0 0 2.41-5.04zM10.944 97.17l-1.245.78a63.949 63.949 0 0 0 3.17 4.6l1.172-.885a62.481 62.481 0 0 1-3.097-4.495zm105.534.904a62.546 62.546 0 0 1-3.173 4.44l1.156.906a64.024 64.024 0 0 0 3.249-4.545zm-98.96 7.8-1.092.983a64.235 64.235 0 0 0 3.917 3.983l1.002-1.074a62.77 62.77 0 0 1-3.827-3.892zm92.24.79a62.76 62.76 0 0 1-3.893 3.826l.983 1.092a64.221 64.221 0 0 0 3.984-3.916zm-84.263 6.648-.906 1.157a64.026 64.026 0 0 0 4.546 3.248l.8-1.232a62.554 62.554 0 0 1-4.44-3.173zm76.16.654a62.475 62.475 0 0 1-4.495 3.096l.78 1.245a63.945 63.945 0 0 0 4.6-3.17zm-67.018 5.294-.691 1.296a63.45 63.45 0 0 0 5.04 2.409l.575-1.352a61.984 61.984 0 0 1-4.924-2.353zm57.775.496a61.956 61.956 0 0 1-4.964 2.268l.551 1.362a63.425 63.425 0 0 0 5.082-2.322zm-47.74 3.77-.453 1.396a63.419 63.419 0 0 0 5.385 1.49l.329-1.43a61.949 61.949 0 0 1-5.26-1.456zm37.632.322a62.05 62.05 0 0 1-5.284 1.365l.304 1.437a63.361 63.361 0 0 0 5.41-1.398zm-27.003 2.122-.203 1.455a64.093 64.093 0 0 0 5.561.529l.075-1.467a62.605 62.605 0 0 1-5.433-.517zm16.335.139a62.635 62.635 0 0 1-5.442.424l.05 1.468a64.114 64.114 0 0 0 5.57-.434z"/></svg>`,
  r: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><defs><linearGradient id="di-r-a" x1=".741" x2="590.86" y1="3.666" y2="593.79" gradientTransform="matrix(.2169 0 0 .14527 -.16 14.112)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#cbced0"/><stop offset="1" stop-color="#84838b"/></linearGradient><linearGradient id="di-r-b" x1="301.03" x2="703.07" y1="151.4" y2="553.44" gradientTransform="matrix(.17572 0 0 .17931 -.16 14.112)" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#276dc3"/><stop offset="1" stop-color="#165caa"/></linearGradient></defs><path fill="url(#di-r-a)" fill-rule="evenodd" d="M64 100.38c-35.346 0-64-19.19-64-42.863 0-23.672 28.654-42.863 64-42.863s64 19.19 64 42.863c0 23.672-28.654 42.863-64 42.863zm9.796-68.967c-26.866 0-48.646 13.119-48.646 29.303 0 16.183 21.78 29.303 48.646 29.303s46.693-8.97 46.693-29.303c0-20.327-19.827-29.303-46.693-29.303z"/><path fill="url(#di-r-b)" fill-rule="evenodd" d="M97.469 81.033s3.874 1.169 6.124 2.308c.78.395 2.132 1.183 3.106 2.219a8.388 8.388 0 0 1 1.42 2.04l15.266 25.74-24.674.01-11.537-21.666s-2.363-4.06-3.817-5.237c-1.213-.982-1.73-1.331-2.929-1.331h-5.862l.004 28.219-21.833.009V41.26h43.844s19.97.36 19.97 19.359c0 18.999-19.082 20.413-19.082 20.413zm-9.497-24.137-13.218-.009-.006 12.258 13.224-.005s6.124-.019 6.124-6.235c0-6.34-6.124-6.009-6.124-6.009z"/></svg>`,
  zig: `<svg class="file-fmt-icon" width="13" height="13" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><g fill="#f7a41d"><path d="M38.484 23.843l-15.06 18.405-7.529-11.712z"/><path shape-rendering="crispEdges" d="M38.484 23.843l-10.876 9.203-4.183 9.202h-5.02v42.667h7.53l-9.203 4.183-6.693 14.222H0V23.843z"/><path d="M25.935 84.915L10.039 103.32l-6.693-9.202zM46.85 23.843l5.02 11.713-20.916 6.692z"/><path shape-rendering="crispEdges" d="M46.85 23.843h46.013v18.405H30.954L46.85 32.21z"/><path d="M97.046 84.915L81.15 103.32l-5.856-10.875z"/><path shape-rendering="crispEdges" d="M97.046 84.915l-13.386 7.53-2.51 10.875H35.137V84.915z"/><path d="M125.49 5.438L43.503 103.32 2.51 122.562l81.987-98.719zM117.96 23.843l-.836 15.06-15.059 4.182z"/><path shape-rendering="crispEdges" d="M128 23.843v79.477H88.68l11.712-10.039 4.183-8.366h5.02v-41.83h-7.53l8.366-7.53 7.53-11.712z"/><path d="M104.575 84.915l4.183 12.55-20.078 5.855z"/></g></svg>`,
  pdf: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13"><path fill="#ef4444" d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8l-6-6z"/><path fill="#ffffff" d="M14 2v6h6L14 2zM9 13.5c0-.8.6-1.5 1.5-1.5H12v4.5h-1.5V15h-.5v1.5H9v-3zm1.5 0h.5v-1h-.5v1zM13 12h2c.8 0 1.5.7 1.5 1.5v1.5c0 .8-.7 1.5-1.5 1.5h-2V12zm1.5 3h.5c.3 0 .5-.2.5-.5v-1c0-.3-.2-.5-.5-.5h-.5v2z"/></svg>`,
  image: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#c084fc" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="8.5" cy="8.5" r="1.5" fill="#c084fc"/><polyline points="21 15 16 10 5 21"/></svg>`,
  video: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#a855f7" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="3"/><polygon points="10 8 16 12 10 16" fill="#a855f7"/></svg>`,
  audio: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#ec4899" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3" fill="#ec4899"/><circle cx="18" cy="16" r="3" fill="#ec4899"/></svg>`,
  archive: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#eab308" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 8v13H3V8"/><path d="M1 3h22v5H1z"/><line x1="10" y1="12" x2="14" y2="12"/></svg>`,
  binary: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#f43f5e" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 1v3M15 1v3M9 20v3M15 20v3M20 9h3M20 14h3M1 9h3M1 14h3"/></svg>`,
  document: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#94a3b8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="14" y2="17"/></svg>`,
  license: `<svg class="file-fmt-icon" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#eab308" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 2l-2 2m-1-1l-3 3m2-2l-4 4a5 5 0 1 0 3 3l5-5-2-2z"/></svg>`
};

function getFileTypeInfo(filePath){
  const clean = String(filePath || '').trim();
  const parts = clean.split(/[/\\]/);
  const baseName = parts[parts.length - 1] || clean;
  const lowerName = baseName.toLowerCase();
  const extMatch = baseName.match(/\.([a-zA-Z0-9_-]+)$/);
  let ext = extMatch ? extMatch[1].toLowerCase() : lowerName;

  if(ext === 'rust') ext = 'rs';
  if(ext === 'golang') ext = 'go';
  if(ext === 'c++') ext = 'cpp';
  if(ext === 'c#' || ext === 'cs') ext = 'csharp';
  if(ext === 'python') ext = 'py';
  if(ext === 'javascript') ext = 'js';
  if(ext === 'typescript') ext = 'ts';

  if(lowerName === 'dockerfile' || lowerName.startsWith('dockerfile.') || ext === 'dockerfile' || ext === 'docker'){
    return { baseName, ext: 'dockerfile', iconSvg: FILE_ICONS.docker, color: '#38bdf8', fullPath: clean };
  }
  if(lowerName === 'makefile' || lowerName.startsWith('makefile.') || ext === 'makefile' || ext === 'make'){
    return { baseName, ext: 'makefile', iconSvg: FILE_ICONS.document, color: '#94a3b8', fullPath: clean };
  }
  if(lowerName.startsWith('.git') || lowerName === 'gitignore' || lowerName === 'gitattributes' || lowerName === 'gitmodules'){
    return { baseName, ext: 'git', iconSvg: FILE_ICONS.git, color: '#f05032', fullPath: clean };
  }
  if(lowerName === 'package.json' || lowerName === 'package-lock.json'){
    return { baseName, ext: 'json', iconSvg: FILE_ICONS.javascript, color: '#f7df1e', fullPath: clean };
  }
  if(lowerName === 'cargo.toml' || lowerName === 'cargo.lock'){
    return { baseName, ext: 'toml', iconSvg: FILE_ICONS.rust, color: '#dea584', fullPath: clean };
  }
  if(lowerName === 'go.mod' || lowerName === 'go.sum'){
    return { baseName, ext: 'mod', iconSvg: FILE_ICONS.go, color: '#00add8', fullPath: clean };
  }
  if(lowerName === 'requirements.txt' || lowerName === 'pipfile' || lowerName === 'pyproject.toml'){
    return { baseName, ext: 'py', iconSvg: FILE_ICONS.python, color: '#38bdf8', fullPath: clean };
  }
  if(lowerName.startsWith('license') || lowerName.startsWith('licence')){
    return { baseName, ext: 'license', iconSvg: FILE_ICONS.license, color: '#eab308', fullPath: clean };
  }

  let iconSvg = FILE_ICONS.document;
  let color = '#94a3b8';

  if(/^(py|pyw|ipynb)$/.test(ext)){
    iconSvg = FILE_ICONS.python; color = '#38bdf8';
  } else if(/^(js|mjs|cjs)$/.test(ext)){
    iconSvg = FILE_ICONS.javascript; color = '#f7df1e';
  } else if(/^(jsx)$/.test(ext)){
    iconSvg = FILE_ICONS.react; color = '#61dafb';
  } else if(/^(ts|mts|cts)$/.test(ext)){
    iconSvg = FILE_ICONS.typescript; color = '#3178c6';
  } else if(/^(tsx)$/.test(ext)){
    iconSvg = FILE_ICONS.react; color = '#61dafb';
  } else if(/^(rs)$/.test(ext)){
    iconSvg = FILE_ICONS.rust; color = '#dea584';
  } else if(/^(go)$/.test(ext)){
    iconSvg = FILE_ICONS.go; color = '#00add8';
  } else if(/^(cpp|cc|cxx|hpp|hxx)$/.test(ext)){
    iconSvg = FILE_ICONS.cpp; color = '#00599c';
  } else if(/^(c|h)$/.test(ext)){
    iconSvg = FILE_ICONS.c; color = '#659ad2';
  } else if(/^(csharp)$/.test(ext)){
    iconSvg = FILE_ICONS.csharp; color = '#9b4993';
  } else if(/^(java|jar|class)$/.test(ext)){
    iconSvg = FILE_ICONS.java; color = '#ea580c';
  } else if(/^(kt|kts|kotlin)$/.test(ext)){
    iconSvg = FILE_ICONS.kotlin; color = '#7f52ff';
  } else if(/^(rb|erb|gemfile|ruby)$/.test(ext)){
    iconSvg = FILE_ICONS.ruby; color = '#e11d48';
  } else if(/^(php|phtml)$/.test(ext)){
    iconSvg = FILE_ICONS.php; color = '#777bb4';
  } else if(/^(swift)$/.test(ext)){
    iconSvg = FILE_ICONS.swift; color = '#f05138';
  } else if(/^(dart)$/.test(ext)){
    iconSvg = FILE_ICONS.dart; color = '#0175c2';
  } else if(/^(html|htm)$/.test(ext)){
    iconSvg = FILE_ICONS.html; color = '#e34f26';
  } else if(/^(css)$/.test(ext)){
    iconSvg = FILE_ICONS.css; color = '#1572b6';
  } else if(/^(scss|sass)$/.test(ext)){
    iconSvg = FILE_ICONS.sass; color = '#ec4899';
  } else if(/^(less)$/.test(ext)){
    iconSvg = FILE_ICONS.less; color = '#1d365d';
  } else if(/^(json)$/.test(ext)){
    iconSvg = FILE_ICONS.json; color = '#f59e0b';
  } else if(/^(yaml|yml|toml|xml|ini|cfg|env|conf)$/.test(ext)){
    iconSvg = FILE_ICONS.config; color = '#eab308';
  } else if(/^(md|markdown|mdx)$/.test(ext)){
    iconSvg = FILE_ICONS.markdown; color = '#38bdf8';
  } else if(/^(sql|sqlite|sqlite3|db|prisma)$/.test(ext)){
    iconSvg = FILE_ICONS.database; color = '#0ea5e9';
  } else if(/^(sh|bash|zsh|shell)$/.test(ext)){
    iconSvg = FILE_ICONS.shell; color = '#4ade80';
  } else if(/^(ps1|psm1|powershell)$/.test(ext)){
    iconSvg = FILE_ICONS.powershell; color = '#38bdf8';
  } else if(/^(bat|cmd|batch)$/.test(ext)){
    iconSvg = FILE_ICONS.batch; color = '#f59e0b';
  } else if(/^(vue)$/.test(ext)){
    iconSvg = FILE_ICONS.vue; color = '#42b883';
  } else if(/^(svelte)$/.test(ext)){
    iconSvg = FILE_ICONS.svelte; color = '#ff3e00';
  } else if(/^(lua)$/.test(ext)){
    iconSvg = FILE_ICONS.lua; color = '#000080';
  } else if(/^(r)$/.test(ext)){
    iconSvg = FILE_ICONS.r; color = '#276dc3';
  } else if(/^(zig)$/.test(ext)){
    iconSvg = FILE_ICONS.zig; color = '#f7a41d';
  } else if(/^(pdf)$/.test(ext)){
    iconSvg = FILE_ICONS.pdf; color = '#ef4444';
  } else if(/^(png|jpg|jpeg|gif|svg|webp|ico|bmp|tiff)$/.test(ext)){
    iconSvg = FILE_ICONS.image; color = '#c084fc';
  } else if(/^(mp4|webm|mkv|avi|mov)$/.test(ext)){
    iconSvg = FILE_ICONS.video; color = '#a855f7';
  } else if(/^(mp3|wav|ogg|flac|m4a|aac)$/.test(ext)){
    iconSvg = FILE_ICONS.audio; color = '#ec4899';
  } else if(/^(zip|tar|gz|7z|rar|bz2|xz)$/.test(ext)){
    iconSvg = FILE_ICONS.archive; color = '#eab308';
  } else if(/^(exe|msi|dll|so|wasm|dylib)$/.test(ext)){
    iconSvg = FILE_ICONS.binary; color = '#f43f5e';
  } else if(/^(txt|log|csv|tsv)$/.test(ext)){
    iconSvg = FILE_ICONS.document; color = '#94a3b8';
  }

  return { baseName, ext, iconSvg, color, fullPath: clean };
}

function formatFileDisplayName(fullPath) {
  const clean = String(fullPath || '').trim();
  const sep = clean.includes('\\') ? '\\' : '/';
  const parts = clean.split(/[/\\]/).filter(Boolean);
  if (parts.length <= 1) return clean;
  if (parts.length === 2 && parts[0].endsWith(':')) {
    return parts[0] + sep + parts[1];
  }
  const fileName = parts[parts.length - 1];
  const parentDir = parts[parts.length - 2];
  return parentDir + sep + fileName;
}

function checkIsFilePathOrName(str){
  if(!str) return null;
  const s = String(str).trim();
  if(!s || s.length < 3 || s.length > 260) return null;
  if(/[\n\r`'"<>|?*]/.test(s)) return null;

  const exts = CHAT_EXTS;
  const isWin = new RegExp('^[A-Za-z]:[\\\\/][^\\n\\r`\'"<>|?*]+?\\.(?:' + exts + ')$', 'i').test(s);
  const isUnixAbs = new RegExp('^\\/(?:[^\\n\\r`\'"<>|?*\\\\/]+[\\\\/])*[^\\n\\r`\'"<>|?*\\\\/]+\\.(?:' + exts + ')$', 'i').test(s);
  const isUnixHomeRel = new RegExp('^(?:~|\\.\\.|\\.)[\\\\/](?:[^\\n\\r`\'"<>|?*\\\\/]+[\\\\/])*[^\\n\\r`\'"<>|?*\\\\/]+\\.(?:' + exts + ')$', 'i').test(s);
  const isRel = new RegExp('^(?:[^\\n\\r`\'"<>|?*\\\\/]+[\\\\/])+[^\\n\\r`\'"<>|?*\\\\/]+\\.(?:' + exts + ')$', 'i').test(s);
  const isFile = new RegExp('^[a-zA-Z0-9_\\u0600-\\u06FF. -]+\\.(?:' + exts + ')$', 'i').test(s);
  const isSpecialFile = /^(?:.*[\\/])?(?:dockerfile|makefile|\.gitignore|\.gitmodules|\.gitattributes|license|licence)$/i.test(s);

  if(isWin || isUnixAbs || isUnixHomeRel || isRel || isFile || isSpecialFile){
    const parts = s.split(/[/\\]/);
    const baseName = parts[parts.length - 1] || s;
    const hasPath = /[/\\]/.test(s);
    return { cleanPath: s, baseName: baseName, hasPath: hasPath };
  }
  return null;
}

function checkIsFolderPath(str){
  if(!str) return null;
  const s = String(str).trim();
  if(!s || s.length < 3 || s.length > 260) return null;
  if(/[\n\r`'"<>|?*]/.test(s)) return null;
  if(checkIsFilePathOrName(s)) return null;

  const isWinFolder = /^[A-Za-z]:[\\/][^\n\r`'"<>|?*]+$/i.test(s);
  const isUnixFolder = /^(?:~|\/)(?:[^\n\r`'"<>|?*\\/]+[\\/])*[^\n\r`'"<>|?*\\/]+[\\/]?$/i.test(s);
  if(isWinFolder || isUnixFolder){
    const clean = s.replace(/[/\\]+$/, '');
    const parts = clean.split(/[/\\]/);
    const folderName = parts[parts.length - 1] || s;
    return { cleanPath: s, folderName: folderName };
  }
  return null;
}

function parseInlineTokens(text, isAgentFinal = false){
  const tokens = [];
  if(!text) return tokens;
  let lastIndex = 0;
  let match;
  CHAT_INLINE_RE.lastIndex = 0;

  while((match = CHAT_INLINE_RE.exec(text)) !== null){
    if(match.index > lastIndex){
      tokens.push({ type: 'text', val: text.slice(lastIndex, match.index) });
    }
    lastIndex = CHAT_INLINE_RE.lastIndex;

    const [full, mdAll, mdLabel, mdUrl, rawUrl, winFile, unixAbsFile, unixRelFile, relFile, fileName, specialFile, winFolder, unixFolder] = match;

    if(mdUrl){
      tokens.push({ type: 'link', url: mdUrl, label: mdLabel || mdUrl });
    } else if(rawUrl){
      let cleanUrl = rawUrl;
      let trailing = '';
      const puncMatch = cleanUrl.match(/[.,;:!?،؛)]+$/);
      if(puncMatch){
        trailing = puncMatch[0];
        cleanUrl = cleanUrl.slice(0, -trailing.length);
      }
      tokens.push({ type: 'link', url: cleanUrl, label: cleanUrl });
      if(trailing) tokens.push({ type: 'text', val: trailing });
    } else if(winFile || unixAbsFile || unixRelFile || relFile || fileName || specialFile){
      const rawFilePath = winFile || unixAbsFile || unixRelFile || relFile || fileName || specialFile;
      let cleanPath = rawFilePath;
      let trailing = '';
      const puncMatch = cleanPath.match(/[.,;:!?،؛)]+$/);
      if(puncMatch){
        trailing = puncMatch[0];
        cleanPath = cleanPath.slice(0, -trailing.length);
      }

      if(isCommandToken(cleanPath)){
        tokens.push({ type: 'text', val: rawFilePath });
        continue;
      }

      const hasPath = /[/\\]/.test(cleanPath);
      if(hasPath && !isDriveOrRootPath(cleanPath)){
        const cached = INSPECT_CACHE.get(cleanPath);
        if(!cached || !cached.exists){
          tokens.push({ type: 'text', val: rawFilePath });
          continue;
        }
      }

      const parts = cleanPath.split(/[/\\]/);
      const baseName = parts[parts.length - 1] || cleanPath;
      const displayName = hasPath ? cleanPath : baseName;

      tokens.push({
        type: 'file',
        fullPath: cleanPath,
        baseName: baseName,
        displayName: displayName,
        hasPath: hasPath
      });
      if(trailing) tokens.push({ type: 'text', val: trailing });
    } else if(winFolder || unixFolder){
      const rawFolder = winFolder || unixFolder;
      let cleanPath = rawFolder;
      let trailing = '';
      const puncMatch = cleanPath.match(/[.,;:!?،؛)]+$/);
      if(puncMatch){
        trailing = puncMatch[0];
        cleanPath = cleanPath.slice(0, -trailing.length);
      }

      if(!isDriveOrRootPath(cleanPath)){
        const cached = INSPECT_CACHE.get(cleanPath);
        if(!cached || !cached.exists){
          tokens.push({ type: 'text', val: rawFolder });
          continue;
        }
      }

      const parts = cleanPath.replace(/[/\\]+$/, '').split(/[/\\]/);
      const folderName = parts[parts.length - 1] || cleanPath;

      tokens.push({
        type: 'folder',
        fullPath: cleanPath,
        folderName: folderName,
        displayName: cleanPath
      });
      if(trailing) tokens.push({ type: 'text', val: trailing });
    }
  }

  if(lastIndex < text.length){
    tokens.push({ type: 'text', val: text.slice(lastIndex) });
  }

  return tokens;
}

let deciaMenuTimer = null;
function hideDeciaContextMenu(){
  let menu = document.getElementById('deciaContextMenu');
  if(!menu) return;
  menu.classList.remove('open');
  clearTimeout(deciaMenuTimer);
  deciaMenuTimer = setTimeout(()=>{
    if(!menu.classList.contains('open')) menu.style.display='none';
  }, 110);
}

function showDeciaContextMenu(items, x, y, opts){
  let menu = document.getElementById('deciaContextMenu');
  if(!menu){
    menu = document.createElement('div');
    menu.id = 'deciaContextMenu';
    menu.className = 'decia-ctx-menu';
    menu.style.display = 'none';
    menu.setAttribute('role', 'menu');
    document.body.appendChild(menu);
  } else if (menu.parentElement !== document.body) {
    document.body.appendChild(menu);
  }
  clearTimeout(deciaMenuTimer);
  menu.innerHTML = '';
  items.forEach(it => {
    if (it && it.divider) {
      const sep = document.createElement('div');
      sep.className = 'decia-ctx-divider';
      menu.appendChild(sep);
      return;
    }
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'decia-ctx-item' + (it.active ? ' selected' : '');
    btn.innerHTML = (it.icon || '') + '<span>' + escapeHtml(it.label) + '</span>';
    btn.addEventListener('click', e => {
      e.stopPropagation();
      hideDeciaContextMenu();
      try { it.action(); } catch(err){ console.error(err); }
    });
    menu.appendChild(btn);
  });

  menu.style.display = 'flex';
  menu.style.visibility = 'hidden';
  menu.classList.remove('open');

  const menuW = menu.offsetWidth || 185;
  const menuH = menu.offsetHeight || 120;
  if(opts && opts.centerX){
    x = Math.round(x - menuW / 2);
  }
  if(x + menuW > window.innerWidth - 10){
    x = Math.max(10, window.innerWidth - menuW - 10);
  }
  if(x < 10) x = 10;
  if(opts && opts.alignAbove){
    y = Math.max(10, y - menuH - 8);
  } else if(y + menuH > window.innerHeight - 10){
    y = Math.max(10, window.innerHeight - menuH - 10);
  }

  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
  menu.style.visibility = 'visible';
  requestAnimationFrame(() => {
    menu.classList.add('open');
  });
}

async function openSystemUrl(url){
  if(!url) return;
  let cleanUrl = String(url).trim();
  if(!cleanUrl.startsWith('http://') && !cleanUrl.startsWith('https://')){
    cleanUrl = 'https://' + cleanUrl;
  }
  try {
    const res = await fetch('/api/open_url', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ url: cleanUrl })
    });
    const d = await res.json();
    if(!d || !d.ok){
      window.open(cleanUrl, '_blank');
    }
  } catch(e) {
    window.open(cleanUrl, '_blank');
  }
}

async function openFileInExplorer(filePath){
  if(!filePath) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
    const res = await fetch('/api/open_file_in_explorer', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path: filePath, session_id: sid })
    });
    const d = await res.json();
    if(d && !d.ok){
      showToast(d.error || tUi('Failed to open file in Explorer'));
    }
  } catch(e) {
    showToast(tUi('Error connecting to server'));
  }
}

function extractDomainInfo(rawUrl){
  if(!rawUrl) return null;
  let s = String(rawUrl).trim();
  if(!/^https?:\/\//i.test(s)){
    s = 'https://' + s;
  }
  try {
    const u = new URL(s);
    let host = (u.hostname || '').toLowerCase().replace(/^www\./i, '');
    if(!host) return null;

    const hasPath = Boolean(u.pathname && u.pathname !== '/' && u.pathname.trim() !== '');
    const hasSearch = Boolean(u.search && u.search.length > 1);
    const hasHash = Boolean(u.hash && u.hash.length > 1);
    const hasExtraParts = hasPath || hasSearch || hasHash;

    return {
      host: host,
      hasExtraParts: hasExtraParts
    };
  } catch(e) {
    return null;
  }
}

function openLinkMenu(url, event){
  if(event){
    event.preventDefault();
    event.stopPropagation();
  }
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const t = (en, _fa) => tUi(en);

  const autoEnabled = typeof isBrowserAutomationEnabled === 'function' && isBrowserAutomationEnabled();
  const items = [];

  if(autoEnabled){
    items.push({
      label: t('Internal Browser', 'مرورگر داخلی'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="3" width="20" height="18" rx="2"/><line x1="2" y1="8" x2="22" y2="8"/><circle cx="5" cy="5.5" r="1" fill="currentColor"/><circle cx="8" cy="5.5" r="1" fill="currentColor"/></svg>',
      action: () => {
        if(document.body.classList.contains('compose-collapsed') && typeof toggleComposeCollapse === 'function'){
          toggleComposeCollapse(false);
        }
        if(typeof switchRightTab === 'function') switchRightTab('browser');
        if(typeof browserNavigate === 'function') browserNavigate(url);
      }
    });
    items.push({
      label: t('External Browser', 'مرورگر خارجی'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/></svg>',
      action: () => {
        openSystemUrl(url);
      }
    });
  } else {
    items.push({
      label: t('Open Link', 'باز کردن پیوند'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/></svg>',
      action: () => {
        openSystemUrl(url);
      }
    });
  }

  items.push({
    label: t('Copy Link', 'کپی پیوند'),
    icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/></svg>',
    action: () => {
      if(navigator.clipboard && navigator.clipboard.writeText){
        navigator.clipboard.writeText(url);
        showToast(t('Link copied to clipboard', 'پیوند کپی شد'));
      }
    }
  });

  const domInfo = extractDomainInfo(url);
  if(domInfo && domInfo.hasExtraParts && domInfo.host){
    items.push({
      label: t('Copy Domain', 'کپی دامنه'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>',
      action: () => {
        if(navigator.clipboard && navigator.clipboard.writeText){
          navigator.clipboard.writeText(domInfo.host);
          showToast(t('Domain copied to clipboard', 'دامنه کپی شد'));
        }
      }
    });
  }

  let x = event ? event.clientX : 100;
  let y = event ? event.clientY : 100;
  if(event && event.currentTarget && (!event.clientX || event.clientX === 0)){
    const rect = event.currentTarget.getBoundingClientRect();
    x = rect.left;
    y = rect.bottom + 4;
  }
  showDeciaContextMenu(items, x, y);
}

function openFileMenuForChip(chipEl, event){
  if(event){
    event.preventDefault();
    event.stopPropagation();
  }
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const t = (en, _fa) => tUi(en);
  const baseName = chipEl.dataset.baseName || (chipEl.dataset.fullPath || chipEl.textContent.trim()).split(/[/\\]/).pop() || chipEl.textContent.trim();
  const cachedInfo = INSPECT_CACHE.get(chipEl.dataset.fullPath || baseName) || INSPECT_CACHE.get(baseName);
  const resolvedPath = chipEl.dataset.resolvedPath || (cachedInfo && cachedInfo.resolved_path) || '';
  const rawFullPath = chipEl.dataset.fullPath || chipEl.dataset.baseName || chipEl.textContent.trim();
  const fullPath = resolvedPath || rawFullPath;
  const hasPath = Boolean(resolvedPath) || chipEl.dataset.hasPath === 'true' || (chipEl.dataset.hasPath !== 'false' && /[/\\]/.test(fullPath));

  const items = [];
  if(hasPath){
    items.push({
      label: t('Open in Explorer', 'نمایش در پوشه'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>',
      action: () => {
        openFileInExplorer(fullPath);
      }
    });
    items.push({
      label: t('Copy Path', 'کپی مسیر فایل'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
      action: () => {
        if(navigator.clipboard && navigator.clipboard.writeText){
          navigator.clipboard.writeText(fullPath);
          showToast(t('Path copied to clipboard', 'مسیر فایل کپی شد'));
        }
      }
    });
  }

  items.push({
    label: t('Copy Name', 'کپی نام فایل'),
    icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>',
    action: () => {
      if(navigator.clipboard && navigator.clipboard.writeText){
        navigator.clipboard.writeText(baseName);
        showToast(t('File name copied to clipboard', 'نام فایل کپی شد'));
      }
    }
  });

  let x = event ? event.clientX : 100;
  let y = event ? event.clientY : 100;
  if(event && event.currentTarget && (!event.clientX || event.clientX === 0)){
    const rect = event.currentTarget.getBoundingClientRect();
    x = rect.left;
    y = rect.bottom + 4;
  }
  showDeciaContextMenu(items, x, y);
}

async function openProjectTextFilePreview(filePath, fileName, ext){
  if(typeof ACTIVE_3D_CLEANUP === 'function'){
    try{ ACTIVE_3D_CLEANUP(); }catch(_){}
    ACTIVE_3D_CLEANUP = null;
  }
  const item = { id: '', file_path: filePath, file_name: fileName, ext: ext || '', kind: 'text' };
  CURRENT_EXPORTED_MODAL_ITEM = item;
  const ov = document.getElementById('exportedFileModalOverlay');
  const iconEl = document.getElementById('exportedFileModalIcon');
  const titleEl = document.getElementById('exportedFileModalTitle');
  const badgeEl = document.getElementById('exportedFileModalBadge');
  const body = document.getElementById('exportedFileModalBody');
  if(!ov || !body) return;

  const displayTitle = fileName || (filePath || '').split(/[/\\]/).pop() || 'File';
  const info = getFileTypeInfo(displayTitle);
  if(iconEl) iconEl.innerHTML = info ? info.iconSvg : '';
  if(titleEl){
    titleEl.textContent = displayTitle;
    titleEl.title = filePath || displayTitle;
  }
  if(badgeEl) badgeEl.textContent = ext ? ('.' + ext) : '';

  body.innerHTML = `<div class="exported-unpreviewable"><div class="exported-unpreviewable-title"><span lang-en>Loading file…</span><span lang-fa>در حال بارگذاری فایل…</span></div></div>`;
  ov.classList.add('open');

  try{
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
    const r = await fetch('/api/project/file_text?session_id=' + encodeURIComponent(sid) + '&path=' + encodeURIComponent(filePath || '') + '&name=' + encodeURIComponent(displayTitle));
    const d = await r.json();
    if(!CURRENT_EXPORTED_MODAL_ITEM || CURRENT_EXPORTED_MODAL_ITEM.file_path !== filePath) return;
    if(!d || !d.ok){
      closeExportedFileModal();
      return;
    }
    body.innerHTML = '<div class="exported-text-preview-wrap"><pre class="exported-text-preview-pre"><code></code></pre></div>';
    const codeEl = body.querySelector('code');
    if(codeEl){
      codeEl.textContent = d.content || '';
      if(typeof hljs !== 'undefined' && hljs && typeof hljs.highlightElement === 'function'){
        try{ hljs.highlightElement(codeEl); }catch(_){}
      }
    }
  }catch(_){
    closeExportedFileModal();
  }
}

async function handleFileChipClick(chipEl, event){
  if(event){
    event.preventDefault();
    event.stopPropagation();
  }
  const clickX = event ? event.clientX : 100;
  const clickY = event ? event.clientY : 100;
  const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : '';
  const baseName = chipEl.dataset.baseName || '';
  const rawFullPath = chipEl.dataset.fullPath || baseName || chipEl.textContent.trim();
  const qPath = chipEl.dataset.resolvedPath || rawFullPath;
  try{
    const url = '/api/project/resolve_file?session_id=' + encodeURIComponent(sid)
      + '&name=' + encodeURIComponent(baseName)
      + '&path=' + encodeURIComponent(qPath);
    const res = await fetch(url);
    const d = await res.json();
    if(d && d.ok && d.found && d.path){
      chipEl.dataset.resolvedPath = d.path;
      chipEl.dataset.hasPath = 'true';
      chipEl.dataset.canOpen = 'true';
      chipEl.title = d.path;
      if(d.preview_kind === 'image'){
        const rawUrl = '/api/exported_file/raw?path=' + encodeURIComponent(d.path);
        openImageLightbox(encodeURIComponent(rawUrl), encodeURIComponent(d.name || baseName), d.path);
        return;
      }
      if(d.preview_kind === 'model3d'){
        openExportedFilePreview({ id: '', file_path: d.path, file_name: d.name || baseName, ext: d.ext || '', kind: 'model3d' });
        return;
      }
      if(d.preview_kind === 'text'){
        openProjectTextFilePreview(d.path, d.name || baseName, d.ext || '');
        return;
      }
    }
  }catch(_){}
  openFileMenuForChip(chipEl, {
    preventDefault(){},
    stopPropagation(){},
    clientX: clickX,
    clientY: clickY,
    currentTarget: chipEl
  });
}

function openFolderMenu(folderPath, folderName, event, canOpenArg){
  if(event){
    event.preventDefault();
    event.stopPropagation();
  }
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const t = (en, _fa) => tUi(en);
  const cleanPath = String(folderPath || '').trim();
  const name = String(folderName || cleanPath.replace(/[/\\]+$/, '').split(/[/\\]/).pop() || cleanPath).trim();

  let canOpen = canOpenArg !== false && canOpenArg !== 'false';
  if(event && event.currentTarget && event.currentTarget.dataset && event.currentTarget.dataset.canOpen === 'false'){
    canOpen = false;
  }

  const items = [];
  if(canOpen){
    items.push({
      label: t('Open in Explorer', 'نمایش در پوشه'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>',
      action: () => {
        openFileInExplorer(cleanPath);
      }
    });
  }
  items.push({
    label: t('Copy Path', 'کپی مسیر پوشه'),
    icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
    action: () => {
      if(navigator.clipboard && navigator.clipboard.writeText){
        navigator.clipboard.writeText(cleanPath);
        showToast(t('Folder path copied to clipboard', 'مسیر پوشه کپی شد'));
      }
    }
  });
  items.push({
    label: t('Copy Name', 'کپی نام پوشه'),
    icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 8 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>',
    action: () => {
      if(navigator.clipboard && navigator.clipboard.writeText){
        navigator.clipboard.writeText(name);
        showToast(t('Folder name copied to clipboard', 'نام پوشه کپی شد'));
      }
    }
  });

  let x = event ? event.clientX : 100;
  let y = event ? event.clientY : 100;
  if(event && event.currentTarget && (!event.clientX || event.clientX === 0)){
    const rect = event.currentTarget.getBoundingClientRect();
    x = rect.left;
    y = rect.bottom + 4;
  }
  showDeciaContextMenu(items, x, y);
}

function openCmdMenu(commandText, event){
  if(event){
    event.preventDefault();
    event.stopPropagation();
  }
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const t = (en, _fa) => tUi(en);
  const items = [
    {
      label: t('Copy Command', 'کپی دستور'),
      icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>',
      action: () => {
        if(navigator.clipboard && navigator.clipboard.writeText){
          navigator.clipboard.writeText(commandText);
          showToast(t('Command copied to clipboard', 'دستور کپی شد'));
        }
      }
    }
  ];

  let x = event ? event.clientX : 100;
  let y = event ? event.clientY : 100;
  if(event && event.currentTarget && (!event.clientX || event.clientX === 0)){
    const rect = event.currentTarget.getBoundingClientRect();
    x = rect.left;
    y = rect.bottom + 4;
  }
  showDeciaContextMenu(items, x, y);
}

function createChatCmdElement(commandText, isCode = true){
  const el = document.createElement(isCode ? 'code' : 'span');
  el.className = isCode ? 'md-c chat-cmd-chip' : 'chat-cmd-chip';
  el.dataset.command = commandText;
  el.title = commandText;

  const iconSvg = `<svg class="cmd-fmt-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`;
  el.innerHTML = `${iconSvg}<span class="cmd-chip-text">${escapeHtml(commandText)}</span>`;

  el.addEventListener('click', (e) => {
    openCmdMenu(commandText, e);
  });
  el.addEventListener('contextmenu', (e) => {
    openCmdMenu(commandText, e);
  });
  return el;
}

function createChatLinkElement(url, label){
  let targetUrl = String(url || '').trim();
  if(!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://')){
    targetUrl = 'https://' + targetUrl;
  }
  const a = document.createElement('a');
  a.className = 'chat-link';
  a.href = targetUrl;
  a.textContent = label || url;
  a.dataset.url = targetUrl;
  a.setAttribute('rel', 'noopener noreferrer');

  a.addEventListener('click', (e) => {
    openLinkMenu(targetUrl, e);
  });
  a.addEventListener('contextmenu', (e) => {
    openLinkMenu(targetUrl, e);
  });
  return a;
}

function createChatFileElement(fullPath, displayName, baseName, hasPath, isCode = false, canOpen = null){
  const el = document.createElement(isCode ? 'code' : 'span');
  el.className = isCode ? 'md-c chat-file-chip' : 'chat-file-chip';
  el.dataset.fullPath = fullPath;
  el.dataset.baseName = baseName || fullPath;
  el.dataset.displayName = displayName || baseName || fullPath;
  el.dataset.hasPath = (hasPath !== undefined ? Boolean(hasPath) : /[/\\]/.test(fullPath)) ? 'true' : 'false';
  if(canOpen !== null && canOpen !== undefined){
    el.dataset.canOpen = (canOpen === true || canOpen === 'true') ? 'true' : 'false';
  } else if(!el.dataset.hasPath || el.dataset.hasPath === 'false'){
    el.dataset.canOpen = 'false';
  }
  if(fullPath){
    el.title = fullPath;
  }

  const info = getFileTypeInfo(baseName || fullPath);
  el.innerHTML = `${info.iconSvg}<span class="file-chip-name">${escapeHtml(displayName)}</span>`;

  el.addEventListener('click', (e) => {
    handleFileChipClick(el, e);
  });
  el.addEventListener('contextmenu', (e) => {
    openFileMenuForChip(el, e);
  });
  return el;
}

function createChatFolderElement(fullPath, displayName, folderName, isCode = false, canOpen = null){
  const el = document.createElement(isCode ? 'code' : 'span');
  el.className = isCode ? 'md-c chat-folder-chip' : 'chat-folder-chip';
  el.dataset.fullPath = fullPath;
  el.dataset.folderName = folderName || fullPath;
  el.dataset.displayName = displayName || folderName || fullPath;
  if(canOpen !== null && canOpen !== undefined){
    el.dataset.canOpen = (canOpen === true || canOpen === 'true') ? 'true' : 'false';
  }
  if(fullPath){
    el.title = fullPath;
  }

  const iconSvg = `<svg class="folder-fmt-icon" viewBox="0 0 24 24" width="12.5" height="12.5" fill="none" stroke="#e3b341" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 8 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>`;
  el.innerHTML = `${iconSvg}<span class="folder-chip-name">${escapeHtml(displayName)}</span>`;

  el.addEventListener('click', (e) => {
    openFolderMenu(fullPath, folderName, e);
  });
  el.addEventListener('contextmenu', (e) => {
    openFolderMenu(fullPath, folderName, e);
  });
  return el;
}

let inspectionQueue = [];
let inspectionTimer = null;

function scheduleTokensInspection(items){
  if(!items || !items.length) return;
  items.forEach(it => {
    if(it.token && !INSPECT_CACHE.has(it.token)){
      inspectionQueue.push(it);
    }
  });
  if(inspectionTimer) return;
  inspectionTimer = setTimeout(flushInspectionQueue, 50);
}

async function flushInspectionQueue(){
  inspectionTimer = null;
  const currentBatch = inspectionQueue;
  inspectionQueue = [];
  if(!currentBatch.length) return;

  const tokenSet = new Set();
  currentBatch.forEach(it => tokenSet.add(it.token));
  const tokens = Array.from(tokenSet);

  try {
    const sid = (typeof SESS !== 'undefined' && SESS && SESS.id) ? SESS.id : null;
    const res = await fetch('/api/inspect_tokens', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ tokens: tokens, session_id: sid })
    });
    const d = await res.json();
    if(d && d.ok && d.results){
      Object.keys(d.results).forEach(k => {
        INSPECT_CACHE.set(k, d.results[k]);
      });
      currentBatch.forEach(it => {
        const info = d.results[it.token];
        if(!info) return;
        if(it.type === 'pending_code'){
          if(info.exists){
            const isDir = info.is_dir;
            const parts = it.token.split(/[/\\]/);
            const base = parts[parts.length - 1] || it.token;
            const newEl = isDir
              ? createChatFolderElement(it.token, it.token, base, true, true)
              : createChatFileElement(it.token, it.token, base, true, true, true);
            if(it.el && it.el.parentNode){
              it.el.parentNode.replaceChild(newEl, it.el);
            }
          }
        } else if(it.el){
          it.el.dataset.canOpen = info.can_open ? 'true' : 'false';
          if(info.resolved_path){
            it.el.dataset.resolvedPath = info.resolved_path;
            it.el.dataset.hasPath = 'true';
            it.el.title = info.resolved_path;
          }
          if(info.preview_kind){
            it.el.dataset.previewKind = info.preview_kind;
          }
        }
      });
    }
  } catch(e){
    console.warn('Inspect tokens failed:', e);
  }
}

function renderInlineFormattedContent(into, str, isAgentFinal = false){
  const tokensToInspect = [];
  String(str).split('`').forEach((sub, j) => {
    if(!sub) return;
    if(j % 2 === 1){
      const trimmed = sub.trim();
      const lower = trimmed.toLowerCase();

      if(lower === 'decia'){
        const c = document.createElement('span');
        c.className = 'app-brand-name';
        c.textContent = sub;
        into.appendChild(c);
        return;
      }

      if(/^(?:https?:\/\/|www\.)[^\s`'"<>()]+$/i.test(trimmed)){
        into.appendChild(createChatLinkElement(trimmed, trimmed));
        return;
      }

      if(isCommandToken(trimmed)){
        into.appendChild(createChatCmdElement(trimmed, true));
        return;
      }

      const hasSlashes = /[/\\]/.test(trimmed);
      if(hasSlashes){
        const isDrive = isDriveOrRootPath(trimmed);
        const cached = INSPECT_CACHE.get(trimmed);

        if(isDrive || (cached && cached.exists)){
          const folderInfo = checkIsFolderPath(trimmed);
          if(folderInfo){
            const canOpen = cached ? cached.can_open : null;
            const el = createChatFolderElement(folderInfo.cleanPath, folderInfo.cleanPath, folderInfo.folderName, true, canOpen);
            into.appendChild(el);
            if(cached === undefined) tokensToInspect.push({ el, token: trimmed, type: 'folder' });
            return;
          }
          const fileInfo = checkIsFilePathOrName(trimmed);
          if(fileInfo){
            const displayName = fileInfo.hasPath ? fileInfo.cleanPath : fileInfo.baseName;
            const canOpen = cached ? cached.can_open : null;
            const el = createChatFileElement(fileInfo.cleanPath, displayName, fileInfo.baseName, fileInfo.hasPath, true, canOpen);
            into.appendChild(el);
            if(cached === undefined) tokensToInspect.push({ el, token: trimmed, type: 'file' });
            return;
          }
          const parts = trimmed.split(/[/\\]/);
          const base = parts[parts.length - 1] || trimmed;
          const canOpen = cached ? cached.can_open : null;
          const el = createChatFolderElement(trimmed, trimmed, base, true, canOpen);
          into.appendChild(el);
          if(cached === undefined) tokensToInspect.push({ el, token: trimmed, type: 'folder' });
          return;
        } else {
          // Non-standard drive and not cached as existing
          // Plain code: no icon, no chip, no right-click menu!
          const c = document.createElement('code');
          c.className = 'md-c';
          c.textContent = sub;
          into.appendChild(c);
          if(/^[a-zA-Z0-9_.-]+[\\/][a-zA-Z0-9_./\\-]+$/i.test(trimmed) && cached === undefined){
            tokensToInspect.push({ el: c, token: trimmed, type: 'pending_code', sub: sub });
          }
          return;
        }
      } else {
        const fileInfo = checkIsFilePathOrName(trimmed);
        if(fileInfo){
          const cached = INSPECT_CACHE.get(fileInfo.baseName);
          const canOpen = cached ? cached.can_open : false;
          const el = createChatFileElement(fileInfo.cleanPath, fileInfo.baseName, fileInfo.baseName, false, true, canOpen);
          if(cached && cached.resolved_path){
            el.dataset.resolvedPath = cached.resolved_path;
            el.dataset.hasPath = 'true';
            el.title = cached.resolved_path;
          }
          if(cached && cached.preview_kind) el.dataset.previewKind = cached.preview_kind;
          into.appendChild(el);
          if(cached === undefined) tokensToInspect.push({ el, token: fileInfo.baseName, type: 'file' });
          return;
        }
      }

      const c = document.createElement('code');
      c.className = 'md-c';
      c.textContent = sub;
      into.appendChild(c);
      return;
    }

    const tokens = parseInlineTokens(sub, isAgentFinal);
    tokens.forEach(tok => {
      if(tok.type === 'link'){
        into.appendChild(createChatLinkElement(tok.url, tok.label));
      } else if(tok.type === 'file'){
        const inspectKey = tok.hasPath ? tok.fullPath : tok.baseName;
        const cached = INSPECT_CACHE.get(inspectKey);
        const canOpen = cached ? cached.can_open : (tok.hasPath ? null : false);
        const el = createChatFileElement(tok.fullPath, tok.displayName, tok.baseName, tok.hasPath, false, canOpen);
        if(cached && cached.resolved_path){
          el.dataset.resolvedPath = cached.resolved_path;
          el.dataset.hasPath = 'true';
          el.title = cached.resolved_path;
        }
        if(cached && cached.preview_kind) el.dataset.previewKind = cached.preview_kind;
        into.appendChild(el);
        if(cached === undefined){
          tokensToInspect.push({ el, token: inspectKey, type: 'file' });
        }
      } else if(tok.type === 'folder'){
        const cached = INSPECT_CACHE.get(tok.fullPath);
        const canOpen = cached ? cached.can_open : null;
        const el = createChatFolderElement(tok.fullPath, tok.displayName, tok.folderName, false, canOpen);
        into.appendChild(el);
        if(cached === undefined){
          tokensToInspect.push({ el, token: tok.fullPath, type: 'folder' });
        }
      } else {
        into.appendChild(document.createTextNode(tok.val));
      }
    });
  });

  if(tokensToInspect.length > 0){
    scheduleTokensInspection(tokensToInspect);
  }
}

function renderLineWithChips(d, line, folders){
  if(!line){
    d.textContent='\u200b';
    return;
  }
  const inCompose = Boolean(d.closest && d.closest('#composeText'));
  if(!folders||!folders.length){
    if(inCompose){
      d.textContent=line;
    } else {
      renderInlineFormattedContent(d, line, false);
    }
    return;
  }
  const sorted=[...folders].filter(f=>f&&f.path);
  if(!sorted.length){
    if(inCompose){
      d.textContent=line;
    } else {
      renderInlineFormattedContent(d, line, false);
    }
    return;
  }
  const allVariants = [];
  sorted.forEach(f => {
    allVariants.push({ name: f.name, path: f.path });
    if (/^[A-Za-z]:[\\/]/.test(f.path)) {
      const drive = f.path[0].toLowerCase();
      const rest = f.path.slice(2).replace(/\\/g, '/').replace(/^\/+/, '');
      allVariants.push({ name: f.name, path: '/mnt/' + drive + '/' + rest });
    } else if (f.path.startsWith('/mnt/') && f.path.length >= 7) {
      const drive = f.path[5].toUpperCase();
      const rest = f.path.slice(6).replace(/\//g, '\\');
      allVariants.push({ name: f.name, path: drive + ':' + rest });
    }
  });
  const uniqueVariants = allVariants.sort((a,b) => b.path.length - a.path.length);
  const escapedPaths = uniqueVariants.map(f => f.path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  const re = new RegExp('(' + escapedPaths.join('|') + ')', 'g');
  const parts = line.split(re);
  if (parts.length <= 1) {
    if(inCompose){
      d.textContent = line;
    } else {
      renderInlineFormattedContent(d, line, false);
    }
    return;
  }
  parts.forEach(part => {
    if (!part) return;
    const match = uniqueVariants.find(f => f.path === part);
    if (match) {
      d.appendChild(createFolderChipElement(match.name, match.path));
    } else {
      if(inCompose){
        d.appendChild(document.createTextNode(part));
      } else {
        renderInlineFormattedContent(d, part, false);
      }
    }
  });
}

/* fill a message element with per-paragraph flow divs (one dir per paragraph) */
function fillBidi(el,text,folders){
el.innerHTML='';
(text||'').split(/\r?\n/).forEach(line=>{
const d=document.createElement('div');
const isRtl=paraIsRtl(line);
d.className='msg-p '+(isRtl?'flow-rtl':'flow-ltr');
d.setAttribute('dir',isRtl?'rtl':'ltr');
renderLineWithChips(d,line,folders);
el.appendChild(d);
});
}
/* the compose box is a contenteditable with one ELEMENT per paragraph:
   each paragraph keeps its OWN direction (like the bubbles), so a newly
   started line inherits the previous paragraph's side, then re-decides
   the moment real text is typed — the whole box never flips anymore. */
const composeEl=document.getElementById('composeText');
function editorParas(){
return Array.from(composeEl.children).filter(el=>el.nodeType===1&&(el.tagName==='DIV'||el.tagName==='P'));
}
/* put a dangling caret (sitting at the compose root) into a paragraph carrier
   so typing never lands as root-level text — every keystroke stays inside a
   paragraph div and the normalizer never has to move live nodes behind your back */
function ensureCaret(){
const sel=window.getSelection();
if(!sel||!sel.rangeCount)return;
const r=sel.getRangeAt(0);
let node=r.startContainer,inside=false;
while(node&&node!==composeEl){
if(node.nodeType===1&&(node.tagName==='DIV'||node.tagName==='P')){inside=true;break;}
node=node.parentElement;
}
if(inside)return;
let first=Array.from(composeEl.children).find(el=>el.tagName==='DIV'||el.tagName==='P');
if(!first){first=document.createElement('div');first.className='msg-p flow-ltr';first.innerHTML='<br>';composeEl.appendChild(first);}
const nr=document.createRange();nr.setStart(first,0);nr.collapse(true);
sel.removeAllRanges();sel.addRange(nr);
}
/* normalize: when everything was deleted (select-all-delete or Backspace to
   nothing) collapse to ONE fresh empty carrier paragraph — the placeholder
   returns, Backspace cannot spawn endless empty lines and typing resumes on
   line 1. Otherwise keep every paragraph's direction fresh. */
function normalizeEditorLines(retainFocus = true){
const hasChips=composeEl.querySelector('.inline-folder-chip')!==null;
const t=composeEl.textContent.replace(/\u200b/g,'');
if(t.trim()==='' && !hasChips){
composeEl.innerHTML='';
const d=document.createElement('div');d.className='msg-p flow-ltr';d.innerHTML='<br>';composeEl.appendChild(d);
const sel=window.getSelection();
if(retainFocus && sel && sel.rangeCount){sel.removeAllRanges();const nr=document.createRange();nr.setStart(d,0);nr.collapse(true);sel.addRange(nr);}
else if(!retainFocus && sel){try{sel.removeAllRanges();}catch(e){}}
composeEl.classList.add('is-empty');
return;
}
composeEl.classList.remove('is-empty');
for(const n of Array.from(composeEl.childNodes)){
if(n.nodeType===3){
if(n.textContent.replace(/\u200b/g,'')!==''){
/* wrap the bare node AND re-anchor the caret: typing directly over a
   select-all lands the first char at the root — without re-anchoring,
   Chrome loses the caret and every next char spawns a new line */
const sel=window.getSelection();
let off=null;
if(sel&&sel.rangeCount&&sel.getRangeAt(0).startContainer===n){off=sel.getRangeAt(0).startOffset;}
const d=document.createElement('div');composeEl.replaceChild(d,n);d.appendChild(n);
if(off!==null){sel.removeAllRanges();const nr=document.createRange();nr.setStart(n,off);nr.collapse(true);sel.addRange(nr);}
}else{n.remove();}
}else if(n.nodeType===1&&n.tagName==='BR'){
const d=document.createElement('div');d.innerHTML='<br>';composeEl.replaceChild(d,n);
}else if(n.nodeType===1&&n.tagName!=='DIV'&&n.tagName!=='P'){
  if(n.classList.contains('inline-folder-chip')){
    const d=document.createElement('div');composeEl.replaceChild(d,n);d.appendChild(n);
  }else{
    const cleanText=(n.innerText||n.textContent||'').trim();
    const d=document.createElement('div');
    if(cleanText){d.textContent=cleanText;}else{d.innerHTML='<br>';}
    composeEl.replaceChild(d,n);
  }
}
}
const paras=editorParas();
paras.forEach((p,i)=>{
p.querySelectorAll('button:not(.inline-folder-chip), svg, path, .bhead, .msg-actions, .copy-msg-btn, .back-msg-btn, .jump-msg-btn').forEach(el=>el.remove());
if(p.hasAttribute('style')) p.removeAttribute('style');
p.classList.add('msg-p');
const t=p.textContent.replace(/\u200b/g,'');
if(t.trim()===''){
/* empty line: inherit the previous non-empty paragraph's side */
let inherit=null;
for(let j=i-1;j>=0;j--){if(paras[j].textContent.replace(/\u200b/g,'').trim()){inherit=paras[j];break;}}
const rtl=!!(inherit&&inherit.classList.contains('flow-rtl'));
p.classList.toggle('flow-rtl',rtl);p.classList.toggle('flow-ltr',!rtl);
}else{
const rtl=paraIsRtl(t);
p.classList.toggle('flow-rtl',rtl);p.classList.toggle('flow-ltr',!rtl);
}
});
}
/* Shift+Enter: split the current paragraph at the caret — the part after the
   caret moves to a fresh paragraph div that inherits the same side. */
function newPara(){
normalizeEditorLines();
const sel=window.getSelection();
const r=sel&&sel.rangeCount?sel.getRangeAt(0):null;
let paraEl=null;
if(r){
let node=r.startContainer;
if(node===composeEl){
const c=composeEl.childNodes[Math.max(0,r.startOffset-1)];
paraEl=(c&&c.nodeType===1)?c:null;
}else{
while(node&&node.parentElement!==composeEl){node=node.parentElement;}
paraEl=(node&&node!==composeEl)?node:null;
}
}
if(!paraEl){
/* no caret context: append a fresh paragraph at the end */
const d=document.createElement('div');d.className='msg-p flow-ltr';d.innerHTML='<br>';composeEl.appendChild(d);
if(sel){sel.removeAllRanges();const nr=document.createRange();nr.setStart(d,0);nr.collapse(true);sel.addRange(nr);}
normalizeEditorLines();return;
}
/* extract everything after the caret into a new sibling paragraph */
const r2=document.createRange();
r2.setStart(r.startContainer,r.startOffset);
r2.setEnd(paraEl,paraEl.childNodes.length);
const frag=r2.extractContents();
const d=document.createElement('div');
d.appendChild(frag);
if(d.textContent.replace(/\u200b/g,'')===''){d.innerHTML='<br>';}
else{d.className='msg-p';}
composeEl.insertBefore(d,paraEl.nextSibling);
/* caret goes to the start of the new paragraph */
if(sel){sel.removeAllRanges();
const first=(d.firstChild&&d.firstChild.nodeType===3&&d.firstChild.textContent!=='')?d.firstChild:d;
const nr=document.createRange();nr.setStart(first,0);nr.collapse(true);sel.addRange(nr);}
normalizeEditorLines();
}
function extractResolvedText(el){
  let out='';
  for(const child of el.childNodes){
    if(child.nodeType===Node.TEXT_NODE){
      out+=child.textContent;
    }else if(child.nodeType===Node.ELEMENT_NODE){
      if(child.classList.contains('inline-folder-chip')){
        out+=(child.dataset.path||child.dataset.folderName||'');
      }else if(child.tagName==='BR'){
        out+='\n';
      }else{
        out+=extractResolvedText(child);
      }
    }
  }
  return out;
}

function composeResolvedValue(){
  normalizeEditorLines();
  return editorParas().map(p=>extractResolvedText(p).replace(/\u200b/g,'')).join('\n');
}

/* read the box as plain text (with folder paths substituted) */
function composeValue(){
  return composeResolvedValue();
}
function setComposeText(text){
fillBidi(composeEl, text);
normalizeEditorLines();
composeEl.focus();
try{
  const sel=window.getSelection();
  if(sel){
    const range=document.createRange();
    range.selectNodeContents(composeEl);
    range.collapse(false);
    sel.removeAllRanges();
    sel.addRange(range);
  }
}catch(e){}
}
composeEl.addEventListener('input',()=>{
  normalizeEditorLines();
  if(typeof handleSlashCmdInput==='function') handleSlashCmdInput();
});
composeEl.addEventListener('keyup',(e)=>{
  if(e.key!=='ArrowDown'&&e.key!=='ArrowUp'&&e.key!=='Enter'&&e.key!=='Tab'&&e.key!=='Escape'){
    if(typeof handleSlashCmdInput==='function') handleSlashCmdInput();
  }
});
document.addEventListener('click', e => {
  const pop = document.getElementById('slashCmdPop');
  const ed = document.getElementById('composeText');
  if(pop && pop.style.display !== 'none'){
    if(!pop.contains(e.target) && !ed.contains(e.target)){
      if(typeof hideSlashCmdPop === 'function') hideSlashCmdPop();
    }
  }
});
['focus','click'].forEach(ev=>composeEl.addEventListener(ev,ensureCaret));
normalizeEditorLines(); /* initial placeholder state */

function insertPlainTextAtDropOrCaret(e, text){
  if(!text) return;

  let range = null;
  if(e && typeof e.clientX === 'number' && typeof e.clientY === 'number'){
    if(document.caretRangeFromPoint){
      range = document.caretRangeFromPoint(e.clientX, e.clientY);
    } else if(e.rangeParent){
      range = document.createRange();
      range.setStart(e.rangeParent, e.rangeOffset);
      range.collapse(true);
    }
  }

  const sel = window.getSelection();
  if(range && composeEl.contains(range.startContainer)){
    sel.removeAllRanges();
    sel.addRange(range);
  } else {
    ensureCaret();
  }

  let inserted = false;
  try {
    inserted = document.execCommand('insertText', false, text);
  } catch(err){}

  if(!inserted){
    const curRange = (sel && sel.rangeCount > 0) ? sel.getRangeAt(0) : null;
    if(curRange && composeEl.contains(curRange.startContainer)){
      curRange.deleteContents();
      const lines = text.split(/\r?\n/);
      for(let i = 0; i < lines.length; i++){
        if(i > 0) newPara();
        if(lines[i]){
          const tn = document.createTextNode(lines[i]);
          const freshRange = sel.getRangeAt(0);
          freshRange.insertNode(tn);
          freshRange.setStartAfter(tn);
          freshRange.collapse(true);
          sel.removeAllRanges();
          sel.addRange(freshRange);
        }
      }
    } else {
      setComposeText(composeValue() + text);
    }
  }

  normalizeEditorLines();
  composeEl.focus();
}

composeEl.addEventListener('dragover', e => {
  if (isFileDrag(e)) return;
  e.preventDefault();
  if (e.dataTransfer) {
    try { e.dataTransfer.dropEffect = 'copy'; } catch(err) {}
  }
});

composeEl.addEventListener('drop', e => {
  if (isFileDrag(e)) return;
  e.preventDefault();
  e.stopPropagation();
  const text = e.dataTransfer ? e.dataTransfer.getData('text/plain') : '';
  if (text) {
    insertPlainTextAtDropOrCaret(e, text);
  }
});

const composeBodyEl = document.getElementById('composeBody');
if(composeBodyEl){
  composeBodyEl.addEventListener('dragover', e => {
    if (isFileDrag(e)) return;
    e.preventDefault();
  });
  composeBodyEl.addEventListener('drop', e => {
    if (isFileDrag(e)) return;
    if (e.target === composeEl || composeEl.contains(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    const text = e.dataTransfer ? e.dataTransfer.getData('text/plain') : '';
    if(text){
      insertPlainTextAtDropOrCaret(null, text);
    }
  });
}

composeEl.addEventListener('paste', e => {
  if(e.clipboardData && e.clipboardData.files && e.clipboardData.files.length > 0){
    e.preventDefault();
    addFilesToAttachments(Array.from(e.clipboardData.files));
    return;
  }
  if(e.clipboardData){
    const text = e.clipboardData.getData('text/plain');
    if(text !== undefined && text !== ''){
      e.preventDefault();
      insertPlainTextAtDropOrCaret(null, text);
    }
  }
});

function insertFolderChipAtRange(name, path, range){
  if(!range){
    ensureCaret();
    const sel=window.getSelection();
    if(sel&&sel.rangeCount>0){
      range=sel.getRangeAt(0);
    }
  }
  if(!range)return null;

  composeEl.classList.remove('is-empty');

  let container=range.startContainer;
  if(container.nodeType===Node.ELEMENT_NODE&&container.innerHTML==='<br>'){
    container.innerHTML='';
    range=document.createRange();
    range.setStart(container,0);
    range.collapse(true);
  }

  range.deleteContents();
  const chip=createFolderChipElement(name, path);
  range.insertNode(chip);

  const spaceNode=document.createTextNode(' ');
  if(chip.nextSibling){
    chip.parentNode.insertBefore(spaceNode,chip.nextSibling);
  }else{
    chip.parentNode.appendChild(spaceNode);
  }

  const nextRange=document.createRange();
  nextRange.setStart(spaceNode,1);
  nextRange.collapse(true);

  const sel=window.getSelection();
  if(sel){
    sel.removeAllRanges();
    sel.addRange(nextRange);
  }

  composeEl.focus();
  normalizeEditorLines();
  return nextRange;
}

async function handleChatDrop(e){
  e.preventDefault();
  const composeCol=document.getElementById('composeCol');
  if(composeCol)composeCol.classList.remove('drag-over');

  if(SESS_IS_ARCHIVED){
    showArchiveToast();
    return;
  }

  if(document.body.classList.contains('compose-collapsed')){
    toggleComposeCollapse(false);
  }

  const items=e.dataTransfer?e.dataTransfer.items:null;
  const folderEntries=[];
  const regularFiles=[];

  const uriList = e.dataTransfer ? (e.dataTransfer.getData('text/uri-list') || e.dataTransfer.getData('text/plain') || '') : '';
  let dropPathFromUri = '';
  if(uriList){
    const lines = uriList.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
    for(const l of lines){
      if(l.startsWith('file:///')){
        try{
          dropPathFromUri = decodeURIComponent(l.replace(/^file:\/\/\/?/, ''));
          if(/^[A-Za-z]:\//.test(dropPathFromUri)){
            dropPathFromUri = dropPathFromUri.replace(/\//g, '\\');
          }
          break;
        }catch(e){}
      }else if(/^[A-Za-z]:[\\/]/.test(l)){
        dropPathFromUri = l;
        break;
      }
    }
  }

  if(items&&items.length>0){
    for(let i=0;i<items.length;i++){
      const item=items[i];
      if(item.kind==='file'){
        const entry=item.webkitGetAsEntry?item.webkitGetAsEntry():(item.getAsEntry?item.getAsEntry():null);
        if(entry&&entry.isDirectory){
          const directFile=item.getAsFile?item.getAsFile():null;
          folderEntries.push({
            name:entry.name,
            path:(directFile&&directFile.path)?directFile.path:(dropPathFromUri||'')
          });
        }else{
          const f=item.getAsFile?item.getAsFile():null;
          if(f)regularFiles.push(f);
        }
      }
    }
  }

  if(folderEntries.length>0){
    let targetRange=null;
    if(document.caretRangeFromPoint){
      const ptRange=document.caretRangeFromPoint(e.clientX,e.clientY);
      if(ptRange&&composeEl.contains(ptRange.startContainer)){
        targetRange=ptRange;
      }
    }else if(document.caretPositionFromPoint){
      const pos=document.caretPositionFromPoint(e.clientX,e.clientY);
      if(pos&&composeEl.contains(pos.offsetNode)){
        targetRange=document.createRange();
        targetRange.setStart(pos.offsetNode,pos.offset);
        targetRange.collapse(true);
      }
    }

    if(!targetRange){
      const sel=window.getSelection();
      if(sel&&sel.rangeCount>0){
        const curRange=sel.getRangeAt(0);
        if(composeEl.contains(curRange.startContainer)){
          targetRange=curRange;
        }
      }
    }

    if(!targetRange){
      ensureCaret();
      const sel=window.getSelection();
      if(sel&&sel.rangeCount>0){
        targetRange=sel.getRangeAt(0);
      }
    }

    for(const fItem of folderEntries){
      let folderPath=fItem.path;
      if(!folderPath){
        try{
          const res=await fetch('/api/resolve_folder_path',{
            method:'POST',
            headers:{'Content-Type':'application/json'},
            body:JSON.stringify({name:fItem.name,session_id:SESS.id||''})
          });
          if(res.ok){
            const data=await res.json();
            if(data&&data.path){
              folderPath=data.path;
            }
          }
        }catch(err){
          console.warn('Failed to resolve folder path:',err);
        }
      }
      if(!folderPath)folderPath=fItem.name;

      targetRange=insertFolderChipAtRange(fItem.name,folderPath,targetRange);
    }
  }

  if(regularFiles.length === 0 && e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0){
    const dtFiles = Array.from(e.dataTransfer.files);
    for(const f of dtFiles){
      if(!folderEntries.some(fe => fe.name === f.name)){
        regularFiles.push(f);
      }
    }
  }

  if(regularFiles.length > 0){
    addFilesToAttachments(regularFiles);
  }
}

// Window-wide drag and drop support so drops work seamlessly anywhere in the app
function isBrowserActiveOrTarget(e) {
  const browserArea = document.getElementById('browserArea');
  if (browserArea && browserArea.style.display !== 'none') return true;
  if (e && e.target && e.target.closest && (e.target.closest('.browser-area') || e.target.closest('#browserArea'))) return true;
  return false;
}

function isFileDrag(e) {
  if (window.isDraggingSession) return false;
  if (!e || !e.dataTransfer) return false;
  const types = e.dataTransfer.types;
  if (!types || types.length === 0) return false;
  for (let i = 0; i < types.length; i++) {
    if (types[i] === 'Files') return true;
  }
  return false;
}

function isSettingsOrSkillModalOpen() {
  const m = document.getElementById('modal');
  if (m && m.classList.contains('open')) return true;
  return !!document.querySelector('.skill-modal-overlay.open');
}

window.addEventListener('dragenter', e => {
  if (isSettingsOrSkillModalOpen()) {
    const composeCol = document.getElementById('composeCol');
    if (composeCol) composeCol.classList.remove('drag-over');
    return;
  }
  if (isBrowserActiveOrTarget(e) || !isFileDrag(e)) return;
  e.preventDefault();
  const composeCol = document.getElementById('composeCol');
  if(composeCol) composeCol.classList.add('drag-over');
});

window.addEventListener('dragover', e => {
  if (isSettingsOrSkillModalOpen()) {
    const composeCol = document.getElementById('composeCol');
    if (composeCol) composeCol.classList.remove('drag-over');
    if (!e.target || !e.target.closest || (!e.target.closest('.skill-dropzone') && !e.target.closest('.prov-drop-target') && !e.target.closest('.pcm-backup-divider'))) {
      e.preventDefault();
      if (e.dataTransfer) { try { e.dataTransfer.dropEffect = 'none'; } catch(err) {} }
    }
    return;
  }
  if (isBrowserActiveOrTarget(e) || !isFileDrag(e)) {
    if(e.dataTransfer && isBrowserActiveOrTarget(e)){
      e.preventDefault();
      try { e.dataTransfer.dropEffect = 'none'; } catch(err) {}
    }
    const composeCol = document.getElementById('composeCol');
    if(composeCol) composeCol.classList.remove('drag-over');
    return;
  }
  e.preventDefault();
  if(e.dataTransfer){
    try { e.dataTransfer.dropEffect = 'copy'; } catch(err) {}
  }
  const composeCol = document.getElementById('composeCol');
  if(composeCol && !composeCol.classList.contains('drag-over')){
    composeCol.classList.add('drag-over');
  }
});

window.addEventListener('dragleave', e => {
  if(!e.relatedTarget || e.relatedTarget === document.documentElement || !isFileDrag(e)){
    const composeCol = document.getElementById('composeCol');
    if(composeCol) composeCol.classList.remove('drag-over');
  }
});

window.addEventListener('drop', e => {
  const composeCol = document.getElementById('composeCol');
  if(composeCol) composeCol.classList.remove('drag-over');
  if (isSettingsOrSkillModalOpen()) {
    if (!e.target || !e.target.closest || !e.target.closest('.skill-dropzone')) {
      e.preventDefault();
    }
    return;
  }
  if (isBrowserActiveOrTarget(e) || !isFileDrag(e)) {
    return;
  }
  if(e.target && e.target.closest && (e.target.closest('#attachPreviewTray') || e.target.closest('.attach-chip') || e.target.closest('.sess-folder') || e.target.closest('.sess-strip') || e.target.closest('.sess-row') || e.target.closest('.sess-drawer'))){
    return;
  }
  e.preventDefault();
  handleChatDrop(e);
});

/* ---- Live agent stream: tool trace, retries and dots — step by step ---- */
let USER_CHAT_SCROLLED_UP = false;
let _lastChatScrollTop = 0;
let _isChatProgrammaticScroll = false;

function scrollChat(force = false){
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
    const rawName = (d.active_model_name || d.model || '').trim();
    if (d.has_model && rawName.length > 0) {
      nameEl.textContent = rawName;
      nameEl.title = rawName;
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
        ...(d.provider?[[fa?'پرووایدر:':'Provider:', d.provider]]:[])
      ]:(known?[
        [fa?'مدل:':'Model:', d.model],
        [fa?'پرووایدر:':'Provider:', d.provider],
        [fa?'مصرف:':'Used:', num],
        ...(d.next_turn_est>0?[[fa?'مصرف نوبت بعدی:':'Next turn use:', '\u200e~'+fmtTok(d.next_turn_est)]]:[]),
        ...(d.cached_tokens>0?[[fa?'کش (Cache Hit):':'Cached:', '\u200e'+fmtTok(d.cached_tokens)+' ('+cachePct+'%)']]:[]),
        ...(d.tools_tokens>0?[[fa?'اسکیمای ابزارها:':'Tool schemas:', '\u200e'+fmtTok(d.tools_tokens)]]:[]),
        [fa?'پیام‌های سشن:':'Session turns:', fmtTok(d.turns||0)]
      ]:[
        [fa?'مدل:':'Model:', d.model||'-'],
        [fa?'پرووایدر:':'Provider:', d.provider||'-'],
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
/* one collapse PER ATTEMPT: head = tool + args summary; open while running */
function tcallHtml(tool,args,status){
const displayTool = (tool === 'run_command' || tool === 'exec_command') ? 'run_terminal_command' : tool;
const short=(args||[]).map(s=>formatToolArgShort(displayTool, s)).filter(Boolean).join(' · ');
let nameClass='tcall-name';
let badge='';
if(status==='ok'){
  nameClass+=' done';
}else if(status==='err'||status==='fail'){
  nameClass+=' bad';
}else if(status==='working'||!status){
  badge='<span class="tcall-badge working"><span class="tcall-dot"></span><span class="tcall-dot"></span><span class="tcall-dot"></span></span>';
}
return '<div class="tcall"><div class="tcall-head"><span class="tcall-arrow">▶</span>'+badge+'<span class="'+nameClass+'">'+escapeHtml(displayTool)+'</span><span class="tcall-args">'+escapeHtml(short||'…')+'</span></div><div class="tcall-detail"></div><div class="tcall-trail"></div></div>';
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
    const isOpen = wrap.classList.toggle('open');
    if(!isOpen){ wrap.querySelectorAll('.open').forEach(el => el.classList.remove('open')); }
    else if(typeof updateFlowWrapScrollCue === 'function'){ requestAnimationFrame(() => updateFlowWrapScrollCue(fwb)); }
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

function collapseAgentFlow(a, durMs, replyText){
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
  const r0 = String(replyText || '');
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const isStopped = r0.toLowerCase().includes('failed') || r0.toLowerCase().includes('error') || r0.startsWith('Notice:') || r0.startsWith('Stopped') || r0.includes('متوقف شد') || r0.toLowerCase().includes('interrupted');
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
  if (autoCollapseDetailsEnabled) {
    wrap.classList.remove('open');
  }
  const fwb = wrap.querySelector('.flow-wrap-body');
  const planScope = wrap || fwb;
  const hasPlans = !!(planScope && planScope.querySelectorAll('.plan-item').length > 0);
  if((fwb && fwb.children.length > 0) || hasPlans){
    wrap.classList.add('has-children');
    if (autoCollapseDetailsEnabled && fwb) {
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
  return (flow.querySelector('.step-wrap.open .tcall.working') ||
          flow.querySelector('.step-wrap.open .tcall') ||
          flow.querySelector('.tcall.working') ||
          flow.querySelector('.tcall:last-of-type'));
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
    const curRun = (typeof SESS_RUNS !== 'undefined' && SESS_RUNS[sid]) || ACTIVE_RUN;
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
    const curRun = (typeof SESS_RUNS !== 'undefined' && SESS_RUNS[sid]) || ACTIVE_RUN;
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

  if(a._isDualMode){
    if(fwb){
      let activeGroup = fwb.querySelector('.subtask-group.active');
      if(activeGroup){
        let body = activeGroup.querySelector('.subtask-group-body');
        if(body){
          let msgEl = body.querySelector('.subtask-msg');
          if(!msgEl){
            msgEl = document.createElement('div');
            msgEl.className = 'subtask-msg';
            body.insertBefore(msgEl, body.firstChild);
          }
          msgEl.setAttribute('dir', isRtl ? 'rtl' : 'ltr');
          msgEl.style.cssText = dirStyle;
          msgEl.innerHTML = (typeof mdToHtml === 'function') ? mdToHtml(msgText) : escapeHtml(msgText);
        }
      }
    }
  } else {
    if(fwb){
      const noteEl = document.createElement('div');
      noteEl.className = 'step-wrap tl agent-msg-note';
      noteEl.setAttribute('dir', isRtl ? 'rtl' : 'ltr');
      noteEl.style.cssText = 'margin:2px 0;padding:2px 0;color:var(--text-muted);opacity:0.75;font-size:0.75rem;line-height:1.4;' + dirStyle;
      noteEl.textContent = msgText;
      fwb.appendChild(noteEl);
      if(wrap) wrap.classList.add('has-children');
    }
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
    scrollChat();
  }
  return;
}
if(ev.ev==='agent_message_clear'){
  const pre = a.querySelector('.agent-pre-msg');
  if(pre) pre.remove();
  scrollChat();
  return;
}
if(ev.ev==='access_ask'){if(isLive) showAccessAsk(ev);return;}
if(ev.ev==='access_reply'){if(isLive) hideAccessBanner();return;}
if(ev.ev==='access_blocked'){if(isLive) hideAccessBanner();return;}
if(ev.ev==='capability_ask'){if(isLive) showCapabilityAsk(ev);return;}
if(ev.ev==='capability_reply'){
  if(isLive) hideCapabilityBanner();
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
if(isLive) setSendWorking(true);
return;
}
if(ev.ev==='planning_start'){
a._isDualMode = (ev.mode === 'dual_orchestrator');
const isFa=document.body.getAttribute('data-lang')==='fa';
const lbl=a.querySelector('.label');
if(lbl)lbl.textContent=(ev.engine||'AI')+' • '+tUi('Working');
setDotsStatus(a, tUi('Working…'));
agentDots(a, true);
if(isLive) setSendWorking(true);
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
}else{
  if(lbl)lbl.textContent=eng+' • '+tUi('Working');
  setDotsStatus(a, tUi('Working…'));
}
agentDots(a, true);
return;
}
if(ev.ev==='route'){
let lbl=(ev.engine&&ev.engine!=='none')?ev.engine:'agent';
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
scrollChat();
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
      const curRun=(SESS.id&&SESS_RUNS[SESS.id])||ACTIVE_RUN;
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
if(isLive) setSendWorking(true);
return;
}
if(ev.ev==='expert_chunk'){
if(isLive) setSendWorking(true);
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
scrollChat();return;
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
scrollChat();return;
}
if(ev.ev==='expert_start'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const initStatus = STATUS_SVG_BRAIN + tUi('Analyzing architecture & reasoning code structure…');
setDotsStatus(a,initStatus);
if(isLive) setSendWorking(true);
const tc=getActiveTcall();
if(tc){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl expert live"><span class="tl-badge fix">Expert</span> <span class="exp-status">'+initStatus+'</span><div class="exp-preview"></div></div>');
}
scrollChat();return;
}
if(ev.ev==='expert_thinking'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const thinkStatus = STATUS_SVG_BRAIN + tUi('Reasoning & designing code logic…');
setDotsStatus(a, thinkStatus);
if(isLive) setSendWorking(true);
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
if(isLive) setSendWorking(true);
const tc=getActiveTcall();
if(tc){
let el=tc.querySelector('.tl.expert');
if(!el){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl expert"><span class="tl-badge fix">Expert</span> step '+stepLabel+'…</div>');
}else{
el.innerHTML='<span class="tl-badge fix">Expert</span> step '+stepLabel+'…';
}
}
scrollChat();return;
}
if(ev.ev==='expert_loop_detected'){
const isFa=document.body.getAttribute('data-lang')==='fa';
const msg=tUi('Loop detector: stalled cycle halted to preserve tokens');
setDotsStatus(a,msg);
const tc=getActiveTcall();
if(tc){
tc.querySelector('.tcall-trail').insertAdjacentHTML('beforeend','<div class="tl" style="color:var(--text-muted);font-size:11px"><span class="tl-badge fix" style="background:#f59e0b;color:#000">LoopGuard</span> '+msg+'</div>');
}
scrollChat();return;
}
if(ev.ev==='cmd_start'){
dimAgentMsg();
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a,tUi('Running: ')+ev.command);
if(isLive) setSendWorking(true);
activateTerminalDot(true);
recordTerminalStart(ev);
const tc = getActiveTcall();
if(tc){
  const thead = tc.querySelector('.tcall-head');
  if(thead && !thead.querySelector('.term-open-pill-btn')){
    thead.insertAdjacentHTML('beforeend',
      '<button type="button" class="term-open-pill-btn" style="flex:0 0 auto;margin-inline-start:auto;font-size:0.68rem;padding:1px 6px;cursor:pointer;" onclick="event.stopPropagation();openTerminalDrawer(\''+escapeHtml(ev.proc_id)+'\')">'+
      '<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg> '+
      tUi('Terminal')+
      '</button>'
    );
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
scrollChat();return;
}
if(ev.ev==='cmd_stdout'){
const evKey = ev.ts ? (ev.proc_id + '_' + ev.ts + '_' + (ev.text || '')) : (ev.proc_id + '_' + (ev.stream || '') + '_' + (ev.text || ''));
recordTerminalOutput(ev.proc_id, ev.stream, ev.text, evKey);
scrollChat();return;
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
scrollChat();return;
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
scrollChat();return;
}
if(ev.ev==='tool_start'){
const isFa=document.body.getAttribute('data-lang')==='fa';
setDotsStatus(a, getActionHumanTitle(ev.tool));
const dots=a.querySelector('.dots');
if(dots){const sb=dots.querySelector('.skip-btn');if(sb)sb.style.display='none';}
if(isLive) setSendWorking(true);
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
scrollChat();return;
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
if(isLive) setSendWorking(true);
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
if(stepTool === 'run_command' || stepTool === 'exec_command'){
  stepTool = 'run_terminal_command';
}
const toolHtml = stepTool ? '<span class="step-tool-name">'+escapeHtml(stepTool)+'</span>' : '';
const restHtml = stepRest ? '<span class="step-text">'+escapeHtml(stepRest)+'</span>' : '';
const stepTarget = getStepTarget();
stepTarget.insertAdjacentHTML('beforeend',
'<div class="step-wrap"'+(ev.step_index ? ' data-step="'+ev.step_index+'"' : '')+'>'+
'<div class="step-wrap-head"><span class="step-wrap-arrow">▶</span>'+toolHtml+restHtml+'</div>'+
'<div class="step-wrap-body"></div>'+
'</div>');
if(wrap) wrap.classList.add('has-children');
scrollChat();return;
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
pv.querySelector('.tcall-args').textContent=(ev.args||[]).map(s=>formatToolArgShort(ev.tool, s)).filter(Boolean).join(' · ')||'…';
const dd=pv.querySelector('.tcall-detail');
if(dd){dd.textContent='args:\n'+(ev.args||[]).map((x,i)=>('  ['+i+'] '+(x===''?'(empty)':x))).join('\n');}
scrollChat();return;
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
scrollChat();return;
}
if(ev.ev==='result'){
if(isLive && typeof fetchBrowserState === 'function') fetchBrowserState(true);
const tc = getActiveTcall();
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
if(dm){
  if(dd){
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
if(dd){
  const box = document.createElement('div');
  box.className = 'tc-io tc-out';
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
}else if(dd){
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
const nm=tc.querySelector('.tcall-name');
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
      const isFa=document.body.getAttribute('data-lang')==='fa';
      const num=ev.use_num||1;
      const maxU=ev.max_uses||3;
      const mdl=escapeHtml(ev.model||'Advisor');
      setDotsStatus(a, tUi('Consulting Advisor ({num}/{max})…', { num, max: maxU }));
      if(isLive) setSendWorking(true);
      const tgt = getToolTargetContainer();
      tgt.insertAdjacentHTML('beforeend',
        '<details class="tl tl-advisor live" style="margin-top:3px;"><summary style="cursor:pointer;list-style:none;display:flex;align-items:center;gap:6px;"><span class="tl-badge opinion">Advisor</span> <span class="step-spin" style="width:16px;height:16px;display:inline-flex;align-items:center;justify-content:center;"></span><span>' +
        tUi('Consulting {mdl} ({num}/{max})…', { mdl: '<code>'+mdl+'</code>', num, max: maxU }) +
        '</span></summary><div style="padding:4px 8px;font-size:0.75rem;color:var(--text-dim);">'+escapeHtml(ev.question||'')+'</div></details>'
      );
      scrollChat();
      return;
    }
    if(ev.ev==='advisor_done'){
      const isFa=document.body.getAttribute('data-lang')==='fa';
      const num=ev.use_num||1;
      const maxU=ev.max_uses||3;
      const mdl=escapeHtml(ev.model||'Advisor');
      const ok=ev.ok!==false;
      setDotsStatus(a, ok ? tUi('Advisor guidance received ✓') : tUi('Advisor consultation failed'));
      const tgt = getToolTargetContainer();
      const tc=tgt.querySelector('.tl.tl-advisor.live')||tgt.querySelector('.tl.tl-advisor:last-of-type');
      if(tc){
        tc.classList.remove('live');
        tc.classList.add(ok?'ok':'err');
        const sumEl=tc.querySelector('summary');
        const bodyEl=tc.querySelector('div');
        if(sumEl){
          sumEl.innerHTML='<span class="tl-badge '+(ok?'ok':'err')+'">Advisor</span> '+(ok?STATUS_SVG_CHECK:'')+'<span>'+tUi('Consulted {mdl} ({num}/{max})', { mdl: '<code>'+mdl+'</code>', num, max: maxU })+'</span>';
        }
        if(bodyEl && ev.summary){
          bodyEl.textContent=ev.summary;
        }
      }
      scrollChat();
      return;
    }
if(ev.ev==='auto_heal_start'){
  const isFa=document.body.getAttribute('data-lang')==='fa';
  setDotsStatus(a, tUi('Auto-healing: verifying build ({cmd})…', { cmd: ev.command }));
  if(isLive) setSendWorking(true);
  flow.insertAdjacentHTML('beforeend',
    '<div class="tl tl-autoheal live" style="margin-top:3px;"><span class="tl-badge fix">Auto-Heal</span> ' +
    tUi('Verifying project build: {cmd}', { cmd: '<code>'+escapeHtml(ev.command||'')+'</code>' }) +
    '</div>'
  );
  scrollChat();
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
  scrollChat();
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
  scrollChat();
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
  scrollChat();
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
  scrollChat();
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
  scrollChat();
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
collapseAgentFlow(a, ev.duration_ms, ev.reply);
a.querySelectorAll('.tcall.working').forEach(tc=>{
  tc.classList.remove('working','open');
  const b = tc.querySelector('.tcall-head .tcall-badge');
  if(b && b.classList.contains('working')){ b.classList.remove('working'); b.classList.add('done'); }
});
a.querySelectorAll('.subtask-spinner').forEach(sp=>sp.remove());
a.querySelector('.label').textContent=(ev.engine&&ev.engine!=='none'?ev.engine:'agent')+' • '+(ev.action||'chat');
agentAppendReply(a,ev.reply||'—', true);
const turnDiffs = (ev.diffs && ev.diffs.length > 0) ? ev.diffs : (ev.diff ? [ev.diff] : (a._turn_diffs || []));
if(turnDiffs && turnDiffs.length > 0){
  renderDiffsComponent(a, turnDiffs);
}
if(ev.exported_files && ev.exported_files.length > 0){
  renderExportsComponent(a, ev.exported_files);
}
setSendWorking(false);
updateSendWorkingUI();
sendDesktopNotification(ev.reply, false, ev.session_title, ev.duration_ms);
}
}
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

function renderQueuedTray(){
  const tray = document.getElementById('queuedMessagesTray');
  if(!tray) return;
  const sid = getCurrentQueueId();
  const q = SESSION_QUEUES[sid] || [];
  if(q.length === 0){
    tray.style.display = 'none';
    tray.innerHTML = '';
    return;
  }
  tray.style.display = 'flex';

  const isFa = document.body.getAttribute('data-lang') === 'fa';

  // Render in reverse so the oldest message (FIFO index 0) appears at the bottom!
  const rendered = [...q].reverse().map(item => {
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

  tray.innerHTML = rendered;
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
  const { sid, msgId, origText, origFolders, origAttachments, origRailText } = EDITING_QUEUED_MSG;
  EDITING_QUEUED_MSG = null;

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

  composeEl.innerHTML = '';
  PENDING_ATTACHMENTS = [];
  renderAttachmentsTray();
  normalizeEditorLines();
  renderQueuedTray();

  const sb = document.getElementById('sendBtn');
  const isWorking = (sb && sb.classList.contains('working')) || Boolean(SESS.id && SESS_RUNS[SESS.id]) || Boolean(ACTIVE_RUN);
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
    const en = c.querySelector('.empty-notice');
    if(en) en.remove();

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
  if(SESS_RUNS[sid] || (SESS.id === sid && ACTIVE_RUN)) return;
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
  const isWorking = Boolean((SESS.id && SESS_RUNS[SESS.id]) || (WAITING_FOR_EDIT && WAITING_FOR_EDIT.sid === SESS.id));
  setSendWorking(isWorking);
  renderQueuedTray();
}

/* streams the new NDJSON endpoint; falls back to the classic JSON endpoint */
function sendStream(a,v,sid,attachments,userRow,userBubble){
const targetSid=sid||SESS.id||'';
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
if(targetSid&&SESS_RUNS[targetSid]===runObj){delete SESS_RUNS[targetSid];}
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
  const v = composeValue().trim();
  const hasAtts = PENDING_ATTACHMENTS && PENDING_ATTACHMENTS.length > 0;
  if(v || hasAtts){
    sendMsg();
    return;
  }
  interruptActive();
  return;
}
sendMsg();
}

function interruptActive(){
const sid=SESS.id;
const run=(sid&&SESS_RUNS[sid])||ACTIVE_RUN;
const activeBubble=(run&&run.bubble)?run.bubble:null;
const userRow=(run&&run.userRow&&document.body.contains(run.userRow))?run.userRow:null;
const hasAnyStep=activeBubble?Boolean(activeBubble.querySelector('.tcall, .subtask-hdr, .subagent-card, .txt, .diff-pill-btn')):true;
const shouldAutoRevert=Boolean(run && !run.isEditing && userRow && !hasAnyStep);

if(sid&&SESS_RUNS[sid]){delete SESS_RUNS[sid];}
ACTIVE_RUN=null;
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
    railMsgs=railMsgs.filter(item=>document.body.contains(item.el));
    railStart=Math.max(0,Math.min(railMsgs.length-(typeof RAIL_MAX!=='undefined'?RAIL_MAX:10),railStart));
    railRender();
  }
  const msgContainer=document.getElementById('messages');
  if(msgContainer && msgContainer.children.length===0 && typeof showEmptySessionNotice==='function'){
    showEmptySessionNotice();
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
  const run = (sid && SESS_RUNS[sid]) || ACTIVE_RUN;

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
function renderCompactDivider(notes){
  const c = document.getElementById('messages');
  if(!c) return;
  const div = document.createElement('div');
  div.className = 'compact-divider';
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  div.innerHTML = `
    <div class="compact-divider-line"></div>
    <span class="compact-divider-text">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" style="width:12px;height:12px;"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
      <span>${tUi('Prior history compacted')}</span>
    </span>
    <div class="compact-divider-line"></div>
  `;
  c.appendChild(div);
  c.scrollTop = c.scrollHeight;
}

/* Render temporary loading bubble */
function renderCompactLoading(id, text){
  const c = document.getElementById('messages');
  if(!c) return;
  const b = document.createElement('div');
  b.id = id;
  b.className = 'bubble agent compact-loading-bubble';
  b.style.display = 'flex';
  b.style.alignItems = 'center';
  b.style.gap = '0.6rem';
  b.style.color = 'var(--text-dim)';
  b.style.fontSize = '0.84rem';
  b.innerHTML = `
    <svg class="spin-icon" viewBox="0 0 24 24" fill="none" stroke="var(--accent)" stroke-width="2.5" style="width:16px;height:16px;animation:spin 1s linear infinite;"><line x1="12" y1="2" x2="12" y2="6"/><line x1="12" y1="18" x2="12" y2="22"/><line x1="4.93" y1="4.93" x2="7.76" y2="7.76"/><line x1="16.24" y1="16.24" x2="19.07" y2="19.07"/><line x1="2" y1="12" x2="6" y2="12"/><line x1="18" y1="12" x2="22" y2="12"/><line x1="4.93" y1="19.07" x2="7.76" y2="16.24"/><line x1="16.24" y1="7.76" x2="19.07" y2="4.93"/></svg>
    <span>${text}</span>
  `;
  c.appendChild(b);
  c.scrollTop = c.scrollHeight;
}

function removeCompactLoading(id){
  const el = document.getElementById(id);
  if(el) el.remove();
}

/* Mark all user messages prior to the latest compact divider as compacted (read-only) */
function markPreCompactMessages(){
  const c = document.getElementById('messages');
  if(!c) return;
  const dividers = c.querySelectorAll('.compact-divider');
  if(!dividers || dividers.length === 0) return;
  const lastDivider = dividers[dividers.length - 1];
  const children = Array.from(c.children);
  const divIdx = children.indexOf(lastDivider);
  if(divIdx < 0) return;
  for(let i = 0; i < divIdx; i++){
    const el = children[i];
    if(el && el.classList && el.classList.contains('msg-row') && el.classList.contains('user')){
      el.classList.add('is-compacted');
      el.classList.remove('is-sticky-follower');
    }
  }
}

/* Render the Compact Summary bubble from Agent */
function renderCompactSummaryBubble(summary, notes){
  const c = document.getElementById('messages');
  if(!c) return;
  markPreCompactMessages();
  const b = document.createElement('div');
  b.className = 'bubble agent';
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  let badgeHtml = `
    <div class="compact-badge">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="width:12px;height:12px;"><polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" y1="10" x2="21" y2="3"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
      <span>${tUi('COMPACT SUMMARY')}</span>
    </div>
  `;
  if(notes && notes.trim()){
    badgeHtml += `<div style="font-size:0.75rem;color:var(--text-dim);margin-bottom:0.6rem;"><i>${tUi('User notes:')} ${escapeHtml(notes)}</i></div>`;
  }

  renderBubbleMd(b, badgeHtml, summary);
  c.appendChild(b);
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
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  renderCompactDivider(notes);
  const loadingId = 'compactLoading_' + Date.now();
  renderCompactLoading(loadingId, tUi('Compacting session context & generating summary...'));

  try {
    const res = await fetch('/api/session/compact', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: sid, notes: notes || '' })
    });
    const data = await res.json();
    removeCompactLoading(loadingId);

    if(data.ok && data.summary){
      renderCompactSummaryBubble(data.summary, notes);
      showToast(tUi('Conversation context compacted successfully'));
      setTimeout(refreshCtx, 300);
    } else {
      showToast(data.error || tUi('Compaction failed'));
    }
  } catch(e) {
    removeCompactLoading(loadingId);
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
      showEmptySessionNotice();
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

/* while an agent run is being worked on, sendMsg adds the message to the queue */
const sb=document.getElementById('sendBtn');
const curQid = getCurrentQueueId();
const curQueue = getQueue(curQid);
const isWorking = (sb && sb.classList.contains('working'))
  || Boolean(SESS.id && SESS_RUNS[SESS.id])
  || Boolean(ACTIVE_RUN)
  || Boolean(SESS_QUEUE_DISPATCHING[curQid])
  || curQueue.some(m => !m._editing);

if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.sid === getCurrentQueueId()){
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
const en=c.querySelector('.empty-notice');
if(en)en.remove();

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
if(railText||v) railAdd(b,railText||v);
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

/* ---- Test-run plumbing: fetch timeout + button loading state ---- */
const TEST_TIMEOUT_MS=15000;
function fetchWithTimeout(url,opts){opts=opts||{};const ctrl=('AbortController'in window)?new AbortController():null;let timer=null;
if(ctrl){opts.signal=ctrl.signal;timer=setTimeout(()=>ctrl.abort('timeout'),TEST_TIMEOUT_MS);}
return fetch(url,opts).finally(()=>{if(timer)clearTimeout(timer);});}
function withTimeout(promise){return Promise.race([promise,new Promise((_,rej)=>setTimeout(()=>rej(new Error('timeout')),TEST_TIMEOUT_MS))]);}
function btnLoadStart(btn){btn.dataset.busy='1';btn.dataset.orig=btn.innerHTML;btn.disabled=true;btn.style.opacity='.75';btn.innerHTML='<svg viewBox="0 0 24 24" class="btn-spin" style="width:13px;height:13px;stroke:currentColor;fill:none;stroke-width:2.4;stroke-linecap:round;"><circle cx="12" cy="12" r="9" stroke-dasharray="42" stroke-dashoffset="20"/></svg><span lang-en>Testing…</span><span lang-fa>در حال اتصال…</span>';}
function btnLoadEnd(btn){btn.disabled=false;btn.style.opacity='';btn.innerHTML=btn.dataset.orig;delete btn.dataset.busy;}

/* Global test lock: only ONE connection test at a time */
let testBusy=false;
/* test lock works on the DYNAMIC uniform cards: every .prov-test button + panel test */
function allTestBtns(){return Array.from(document.querySelectorAll('.prov-test'));}
function lockTestUI(starter){
if(testBusy)return false;
testBusy=true;
if(starter)btnLoadStart(starter);
allTestBtns().forEach(b=>{if(b!==starter){b.dataset.other='1';b.disabled=true;b.style.opacity='.55';}});
return true;}
function unlockTestUI(starter){
testBusy=false;
if(starter)btnLoadEnd(starter);
allTestBtns().forEach(b=>{if(b!==starter&&b.dataset.other){delete b.dataset.other;b.disabled=false;b.style.opacity='';}});}
function notifyTestBusy(){const fa=document.body.getAttribute('data-lang')==='fa';showNativeNotify(fa?'یک تست اتصال در حال اجراست':'A connection test is already running');}
function connFail(provider,role,e){if(e&&(e.name==='AbortError'||(e instanceof Error&&e.message==='timeout'))){showNativeNotify(provider+' ('+role+') FAIL (408): Request timeout');}else{connNotifyNet(provider,role);}}

function collectCurrentSettingsObject() {
  if (CUR_CONFIG_PROV_ID && document.getElementById('provConfigOverlay')?.classList.contains('open')) {
    const curP = PSTATE.providers.find(x => x.id === CUR_CONFIG_PROV_ID);
    if (curP) {
      const dmInput = document.getElementById('pcm-dm');
      const lmInput = document.getElementById('pcm-lm');
      const hostInput = document.getElementById('pcm-host');
      const swdInput = document.getElementById('pcm-swd');
      const swlInput = document.getElementById('pcm-swl');
      const amInput = document.getElementById('pcm-am');
      const swaInput = document.getElementById('pcm-swa');
      if (dmInput) curP.decision_model = dmInput.value.trim();
      if (lmInput) curP.llm_model = lmInput.value.trim();
      if (amInput) curP.advisor_model = amInput.value.trim();
      if (hostInput) curP.host = hostInput.value.trim();
      if (swdInput) {
        if (swdInput.checked) {
          PSTATE.providers.forEach(o => { if (o.id !== curP.id) o.active_decision = false; });
          curP.active_decision = true;
        } else {
          curP.active_decision = false;
        }
      }
      if (swlInput) {
        if (swlInput.checked) {
          PSTATE.providers.forEach(o => { if (o.id !== curP.id) o.active_llm = false; });
          curP.active_llm = true;
        } else {
          curP.active_llm = false;
        }
      }
      if (swaInput) {
        if (swaInput.checked) {
          PSTATE.providers.forEach(o => { if (o.id !== curP.id) o.active_advisor = false; });
          curP.active_advisor = true;
        } else {
          curP.active_advisor = false;
        }
      }
    }
  }
  PSTATE.providers.forEach(p => {
    if (document.getElementById('ph-' + p.id)) p.host = gv('ph-' + p.id);
    if (document.getElementById('dm-' + p.id)) p.decision_model = gv('dm-' + p.id);
    if (document.getElementById('lm-' + p.id)) p.llm_model = gv('lm-' + p.id);
    p.key = '';
  });
  collectAllMcpFromDom();
  const railEl = document.getElementById('railRange');
  const retryEl = document.getElementById('retryRange');
  const gateEl = document.getElementById('gateRange');
  const expertSubEl = document.getElementById('expertSubstepsInput');
  const expertNetEl = document.getElementById('expertNetworkRetriesInput');
  const expertDelayEl = document.getElementById('expertNetworkDelayInput');
  const advMaxEl = document.getElementById('advisorMaxUsesInput');
  const preclearEl = document.getElementById('preclearSkipToggle');
  const diffAutoEl = document.getElementById('diffAutoApplyToggle');
  const panEl = document.getElementById('panToggle');
  const proxyToggleEl = document.getElementById('proxyToggle');
  const proxyProtocolEl = document.getElementById('proxyProtocol');
  const proxyHostEl = document.getElementById('proxyHost');
  const proxyPortEl = document.getElementById('proxyPort');

  return {
    providers: PSTATE.providers,
    mcp_servers: MCP_SERVERS,
    proxy: {
      enabled: proxyToggleEl ? proxyToggleEl.checked : false,
      protocol: proxyProtocolEl ? proxyProtocolEl.value : 'http',
      host: proxyHostEl ? proxyHostEl.value.trim() : '',
      port: proxyPortEl && proxyPortEl.value ? parseInt(proxyPortEl.value, 10) : null
    },
    rail_lines: parseInt(railEl ? railEl.value : 10, 10) || 10,
    agent_retries: parseInt(retryEl ? retryEl.value : 2, 10),
    agent_gate: parseInt(gateEl ? gateEl.value : 75, 10),
    expert_substeps: expertSubEl ? (parseInt(expertSubEl.value, 10) || 35) : 35,
    expert_network_retries: Math.max(3, parseInt(expertNetEl ? expertNetEl.value : 10, 10) || 10),
    expert_network_delay: Math.max(1, parseInt(expertDelayEl ? expertDelayEl.value : 2, 10) || 2),
    advisor_max_uses: Math.min(10, Math.max(1, parseInt(advMaxEl ? advMaxEl.value : 3, 10) || 3)),
    subagents_enabled: (document.getElementById('subagentsToggle') ? document.getElementById('subagentsToggle').checked : false),
    agent_preclear_skip: preclearEl ? preclearEl.checked : true,
    diff_auto_apply: diffAutoEl ? diffAutoEl.checked : true,
    multi_provider_fallback: (document.getElementById('multiProviderFallbackToggle') ? document.getElementById('multiProviderFallbackToggle').checked : false),
    web_search_enabled: (document.getElementById('webSearchToggle') ? document.getElementById('webSearchToggle').checked : true),
    web_fetch_enabled: (document.getElementById('webFetchToggle') ? document.getElementById('webFetchToggle').checked : true),
    semantic_indexing_enabled: (document.getElementById('semanticIndexingToggle') ? document.getElementById('semanticIndexingToggle').checked : true),
    semantic_search_enabled: (document.getElementById('vectorSemanticToggle') ? document.getElementById('vectorSemanticToggle').checked : false),
    structural_symbol_search_enabled: (document.getElementById('structuralSearchToggle') ? document.getElementById('structuralSearchToggle').checked : true),
    auto_healing_enabled: (document.getElementById('autoHealingToggle') ? document.getElementById('autoHealingToggle').checked : true),
    browser_automation_enabled: (document.getElementById('browserAutomationToggle') ? document.getElementById('browserAutomationToggle').checked : false),
    prevent_sleep: (document.getElementById('preventSleepToggle') ? document.getElementById('preventSleepToggle').checked : false),
    keep_in_tray: (document.getElementById('keepInTrayToggle') ? document.getElementById('keepInTrayToggle').checked : false),
    auto_update_enabled: (document.getElementById('autoUpdateToggle') ? document.getElementById('autoUpdateToggle').checked : false),
    touch_pan: panEl ? panEl.checked : true,
    thinking_effort: (document.getElementById('chatEffortSelect') ? document.getElementById('chatEffortSelect').value : 'medium'),
    auto_naming_model: (document.getElementById('autoNamingModelSelect') ? document.getElementById('autoNamingModelSelect').value : ''),
    desktop_notifications: pendingNotifEnabled,
    notification_sound: pendingNotifSound,
    notification_volume: pendingNotifVolume,
    lang: pendingLang,
    accent: pendingAccent,
    theme: pendingTheme,
    font_size: pendingFontSize,
    ui_template: pendingUiTemplate,
    reduced_motion: reducedMotionEnabled,
    auto_collapse_details: autoCollapseDetailsEnabled,
    auto_retry_rate_limit: autoRetryRateLimitEnabled
  };
}

let _autoSaveTimer = null;
function autoSaveSettings(immediate = false) {
  if (_autoSaveTimer) {
    clearTimeout(_autoSaveTimer);
    _autoSaveTimer = null;
  }
  if (immediate) {
    persistCurrentSettingsSilently();
  } else {
    _autoSaveTimer = setTimeout(() => {
      _autoSaveTimer = null;
      persistCurrentSettingsSilently();
    }, 300);
  }
}

function initSettingsAutoSave() {
  const modalEl = document.getElementById('modal');
  if (!modalEl || modalEl.dataset.autoSaveInit === '1') return;
  modalEl.dataset.autoSaveInit = '1';
  modalEl.addEventListener('change', () => {
    autoSaveSettings(true);
  });
  modalEl.addEventListener('input', () => {
    autoSaveSettings(false);
  });
}

function persistCurrentSettingsSilently(onSuccess) {
  const s = collectCurrentSettingsObject();
  fetch('/api/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(s)
  })
  .then(r => {
    if (r.ok) {
      LAST_SAVED_SETTINGS = JSON.parse(JSON.stringify(s));
      savedAccent = pendingAccent;
      savedTheme = pendingTheme;
      savedNotifEnabled = pendingNotifEnabled;
      savedNotifSound = pendingNotifSound;
      savedNotifVolume = pendingNotifVolume;
      try{
        localStorage.setItem('decia_notifications', savedNotifEnabled ? '1' : '0');
        localStorage.setItem('decia_notif_sound', savedNotifSound ? '1' : '0');
        localStorage.setItem('decia_notif_volume', String(savedNotifVolume));
      }catch(e){}
      if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
      if (typeof refreshCtx === 'function') refreshCtx();
      if (typeof onSuccess === 'function') onSuccess();
    }
  })
  .catch(() => {});
}

function saveSettings(){
  const s = collectCurrentSettingsObject();
  fetch('/api/settings', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(s)
  }).then(r => {
    if (r.ok) {
      applyLang(pendingLang);
      showNativeNotify('Settings saved');
      savedAccent = pendingAccent;
      savedTheme = pendingTheme;
      savedNotifEnabled = pendingNotifEnabled;
      savedNotifSound = pendingNotifSound;
      savedNotifVolume = pendingNotifVolume;
      try{
        localStorage.setItem('decia_notifications', savedNotifEnabled ? '1' : '0');
        localStorage.setItem('decia_notif_sound', savedNotifSound ? '1' : '0');
        localStorage.setItem('decia_notif_volume', String(savedNotifVolume));
      }catch(e){}
      LAST_SAVED_SETTINGS = JSON.parse(JSON.stringify(s));
      if (s.proxy && !s.proxy.enabled) {
        PROXY_ERROR_ACTIVE = false;
        const alertEl = document.getElementById('proxyErrorAlert');
        if (alertEl) alertEl.style.display = 'none';
      }
      if (typeof syncActiveModelNameFromState === 'function') syncActiveModelNameFromState();
      if (typeof refreshCtx === 'function') refreshCtx();
      setTimeout(refreshCtx, 300);
      setTimeout(checkProxyStatus, 400);
      closeModal();
    } else {
      showNativeNotify('Save failed (' + r.status + ')');
    }
  }).catch(e => showNativeNotify('Save error: ' + e.message));
}

/* Restore persisted settings + language on page load / refresh */
/* ---- Theme Mode (Dark / Light / System auto-detect) ---- */
let savedTheme = 'system', pendingTheme = 'system';
try {
  const sysThemeMedia = window.matchMedia('(prefers-color-scheme: dark)');
  sysThemeMedia.addEventListener('change', () => {
    if (pendingTheme === 'system') {
      applyTheme('system');
    }
  });
} catch(e) {}

function resolveTheme(th) {
  if (th === 'system') {
    return (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches) ? 'dark' : 'light';
  }
  return (th === 'light') ? 'light' : 'dark';
}

function applyTheme(th) {
  const norm = (th === 'light' || th === 'dark') ? th : 'system';
  const resolved = resolveTheme(norm);
  document.documentElement.setAttribute('data-theme', resolved);
  try { localStorage.setItem('decia_theme', norm); } catch (_) {}
  if (typeof applyAccent === 'function') applyAccent(pendingAccent || savedAccent || 'green');
  if (typeof renderSwatches === 'function') renderSwatches();
  try {
    fetch('/api/window/theme', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ theme: resolved })
    }).catch(() => {});
  } catch(e) {}
}

function setTheme(th) {
  pendingTheme = th;
  savedTheme = th;
  applyTheme(th);
  updateThemePickerUI(th);
  if(typeof autoSaveSettings==='function') autoSaveSettings(true);
}

function updateThemePickerUI(th) {
  const darkBtn = document.getElementById('btnThemeDark');
  const lightBtn = document.getElementById('btnThemeLight');
  const sysBtn = document.getElementById('btnThemeSystem');
  if (darkBtn) darkBtn.classList.toggle('active', th === 'dark');
  if (lightBtn) lightBtn.classList.toggle('active', th === 'light');
  if (sysBtn) sysBtn.classList.toggle('active', th === 'system');
}

let savedFontSize = 'default', pendingFontSize = 'default';
let savedUiTemplate = 'glass', pendingUiTemplate = 'glass';
let reducedMotionEnabled = false;
let autoCollapseDetailsEnabled = true;
let autoRetryRateLimitEnabled = true;

let _glassMoveBound = false;
function syncGlassEffects() {
  const isGlass = document.documentElement.getAttribute('data-ui-template') === 'glass';
  const modalOpen = Boolean(document.getElementById('modal')?.classList.contains('open'));
  document.documentElement.classList.toggle('glass-modal-open', isGlass && modalOpen);
  if (isGlass && !_glassMoveBound) {
    _glassMoveBound = true;
    document.addEventListener('pointermove', e => {
      if (document.documentElement.getAttribute('data-ui-template') !== 'glass') return;
      const g = e.target.closest?.('.chat-search-bar, .ctx-wrap, .chat-down, .glass-hero-chip');
      if (g) {
        const b = g.getBoundingClientRect();
        g.style.setProperty('--mx', (e.clientX - b.left) + 'px');
        g.style.setProperty('--my', (e.clientY - b.top) + 'px');
      }
    }, { passive: true });
  }
}

function useGlassHeroPrompt(btn) {
  if (!btn) return;
  const isFa = document.body.getAttribute('data-lang') === 'fa';
  const span = btn.querySelector(isFa ? '[lang-fa]' : '[lang-en]') || btn;
  const txt = (span.textContent || '').trim();
  if (!txt) return;
  if (typeof toggleComposeCollapse === 'function' && document.body.classList.contains('compose-collapsed')) {
    toggleComposeCollapse(false);
  }
  if (typeof setComposeText === 'function') {
    setComposeText(txt + ' ');
  }
  const ce = document.getElementById('composeText');
  if (ce) ce.focus();
}

function applyUiTemplate(tpl) {
  const v = (tpl === 'classic') ? 'classic' : 'glass';
  if (v === 'glass') {
    document.documentElement.setAttribute('data-ui-template', 'glass');
  } else {
    document.documentElement.removeAttribute('data-ui-template');
  }
  try { localStorage.setItem('decia_ui_template', v); } catch (_) {}
  syncGlassEffects();
}

function updateTemplatePickerUI(tpl) {
  const v = (tpl === 'classic') ? 'classic' : 'glass';
  const cBtn = document.getElementById('btnTemplateClassic');
  const gBtn = document.getElementById('btnTemplateGlass');
  if (cBtn) cBtn.classList.toggle('active', v === 'classic');
  if (gBtn) gBtn.classList.toggle('active', v === 'glass');
}

function setUiTemplate(tpl) {
  const v = (tpl === 'classic') ? 'classic' : 'glass';
  pendingUiTemplate = v;
  savedUiTemplate = v;
  applyUiTemplate(v);
  updateTemplatePickerUI(v);
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
}

try {
  const _initTpl = localStorage.getItem('decia_ui_template');
  if (_initTpl === 'classic') {
    savedUiTemplate = pendingUiTemplate = 'classic';
    applyUiTemplate('classic');
    updateTemplatePickerUI('classic');
  } else {
    savedUiTemplate = pendingUiTemplate = 'glass';
    applyUiTemplate('glass');
    updateTemplatePickerUI('glass');
  }
} catch (_) {
  applyUiTemplate('glass');
}

function applyFontSize(sz) {
  const v = (sz === 'small' || sz === 'large') ? sz : 'default';
  if (v === 'default') {
    document.documentElement.removeAttribute('data-font-size');
  } else {
    document.documentElement.setAttribute('data-font-size', v);
  }
}

function updateFontSizePickerUI(sz) {
  const v = (sz === 'small' || sz === 'large') ? sz : 'default';
  const sBtn = document.getElementById('btnFontSmall');
  const dBtn = document.getElementById('btnFontDefault');
  const lBtn = document.getElementById('btnFontLarge');
  if (sBtn) sBtn.classList.toggle('active', v === 'small');
  if (dBtn) dBtn.classList.toggle('active', v === 'default');
  if (lBtn) lBtn.classList.toggle('active', v === 'large');
}

function setFontSize(sz) {
  const v = (sz === 'small' || sz === 'large') ? sz : 'default';
  pendingFontSize = v;
  savedFontSize = v;
  applyFontSize(v);
  updateFontSizePickerUI(v);
  if (typeof autoSaveSettings === 'function') autoSaveSettings(true);
}

function applyReducedMotion(on) {
  reducedMotionEnabled = !!on;
  if (reducedMotionEnabled) {
    document.documentElement.setAttribute('data-reduced-motion', '1');
  } else {
    document.documentElement.removeAttribute('data-reduced-motion');
  }
  if (typeof syncGlassEffects === 'function') syncGlassEffects();
}

/* ---- accent theme presets: each swatch LIVE-recolors every accent-driven
   surface (Decia title, divider, send button, switches, hovers, rings, tips).
   The preview sticks ONLY after Save; Close snaps back to the saved one ---- */
const ACCENTS={
 green:{a:'#7ee787',b:'#58a6ff',p:'#eaffef',la:'#15803d',lb:'#0284c7',lp:'#dcfce7',en:'Green',fa:'سبز'},
 teal:{a:'#5eead4',b:'#38bdf8',p:'#e6fffb',la:'#0f766e',lb:'#0369a1',lp:'#ccfbf1',en:'Teal',fa:'فیروزه‌ای'},
 amber:{a:'#fbbf24',b:'#fb923c',p:'#fff1d9',la:'#b45309',lb:'#d97706',lp:'#fef3c7',en:'Amber',fa:'کهربایی'},
 gold:{a:'#ffd166',b:'#ef476f',p:'#ffeccb',la:'#b45309',lb:'#be123c',lp:'#fef3c7',en:'Gold-Red',fa:'طلایی-سرخ'},
 coral:{a:'#f87171',b:'#fb923c',p:'#ffe9e6',la:'#dc2626',lb:'#c2410c',lp:'#fee2e2',en:'Coral',fa:'مرجانی'},
 red:{a:'#ef4444',b:'#ff9d7a',p:'#ffe2e2',la:'#b91c1c',lb:'#dc2626',lp:'#fee2e2',en:'Red',fa:'سرخ'},
 violet:{a:'#c084fc',b:'#f0abfc',p:'#f3e8ff',la:'#7e22ce',lb:'#9333ea',lp:'#f3e8ff',en:'Violet',fa:'بنفش'},
 pink:{a:'#f472b6',b:'#c084fc',p:'#ffe4f1',la:'#be185d',lb:'#7e22ce',lp:'#fce7f3',en:'Pink',fa:'صورتی'}
};
let savedAccent='green',pendingAccent='green';
function applyAccent(id){
 const A=ACCENTS[id]||ACCENTS.green;
 const isLight=document.documentElement.getAttribute('data-theme')==='light';
 const st=document.documentElement.style;
 st.setProperty('--accent',isLight?A.la:A.a);
 st.setProperty('--accent2',isLight?A.lb:A.b);
 st.setProperty('--accent-peak',isLight?A.lp:A.p);
}
function renderSwatches(){
 const w=document.getElementById('accentSwatches');if(!w)return;
 const isLight=document.documentElement.getAttribute('data-theme')==='light';
 w.innerHTML='';
 Object.keys(ACCENTS).forEach(id=>{
 const A=ACCENTS[id];
 const b=document.createElement('button');
 b.className='accent-sw'+(id===pendingAccent?' sel':'');
 const c1=isLight?A.la:A.a, c2=isLight?A.lb:A.b;
 b.style.background='radial-gradient(circle at 30% 30%,'+c1+' 0%,'+c2+' 135%)';
 b.dataset.tipEn=A.en;b.dataset.tipFa=A.fa;
 b.setAttribute('data-tip-en',A.en);
 b.setAttribute('data-tip-fa',A.fa);
 b.setAttribute('aria-label',A.en);
 b.onclick=()=>{pendingAccent=id;savedAccent=id;applyAccent(id);renderSwatches();if(typeof autoSaveSettings==='function')autoSaveSettings(true);};
 w.appendChild(b);
 });
}
renderSwatches();

let LAST_SAVED_SETTINGS=null;

function applySettingsData(s){
if(!s)return;
{
  const sel=document.getElementById('chatEffortSelect');
  if(sel){
    sel.value = s.thinking_effort || 'medium';
    adjustEffortSelectWidth(sel);
  }
}
LAST_SAVED_SETTINGS=s;
savedTheme = pendingTheme = (s.theme === 'light' || s.theme === 'dark') ? s.theme : 'system';
applyTheme(savedTheme);
updateThemePickerUI(savedTheme);
savedUiTemplate = pendingUiTemplate = (s.ui_template === 'classic') ? 'classic' : 'glass';
applyUiTemplate(savedUiTemplate);
updateTemplatePickerUI(savedUiTemplate);
/* providers: prefer the uniform list; fall back to a legacy migration */
if(Array.isArray(s.providers)&&s.providers.length){
PSTATE.providers=s.providers.map(p=>({id:p.id,key:'',host:p.host||p.decision_host||'',decision_model:p.decision_model||'',llm_model:p.llm_model||'',backup_llm_models:Array.isArray(p.backup_llm_models)?p.backup_llm_models.map(x=>String(x||'').trim()).filter(Boolean).slice(0,20):[],advisor_model:p.advisor_model||'',active_decision:!!p.active_decision,active_llm:!!p.active_llm,active_advisor:!!p.active_advisor,key_set:!!p.key_set}));
}else{
PSTATE.providers=[];
if((s.qwen_api_key||'')||(s.qwen_host||''))PSTATE.providers.push({id:'alibaba-qwen',key:'',host:s.qwen_host||'',decision_model:'',llm_model:'',active_decision:!!(s.qwen_api_key||''),active_llm:false,key_set:false});
if(s.openrouter_api_key||'')PSTATE.providers.push({id:'openrouter',key:'',host:'',decision_model:s.openrouter_jev_model||'',llm_model:s.openrouter_llm_model||'',active_decision:!PSTATE.providers.some(p=>p.active_decision),active_llm:true,key_set:false});
if(s.lmstudio_host||'')PSTATE.providers.push({id:'lmstudio',key:'',host:s.lmstudio_host,decision_model:'',llm_model:'',active_decision:false,active_llm:!PSTATE.providers.some(p=>p.active_llm),key_set:false});
}
renderProviders();
updateAutoNamingDropdown(s.auto_naming_model);
const rl=parseInt(s.rail_lines,10);
setRailMax((rl>=5&&rl<=15)?rl:10);
const ar=parseInt(s.agent_retries,10);
const arv=(!isNaN(ar)&&ar>=0&&ar<=5)?ar:2;
const rr=document.getElementById('retryRange');if(rr)rr.value=arv;
const rrv=document.getElementById('retryRangeVal');if(rrv)rrv.textContent=arv;
const gr=parseInt(s.agent_gate,10);
const grv=(!isNaN(gr)&&gr>=50&&gr<=95)?gr:75;
const grEl=document.getElementById('gateRange');if(grEl)grEl.value=grv;
const grvEl=document.getElementById('gateRangeVal');if(grvEl)grvEl.textContent=grv+'%';
const es=parseInt(s.expert_substeps,10);
const esv=(!isNaN(es)&&es>=1&&es<=30)?es:10;
const esEl=document.getElementById('expertSubstepsInput');
if(esEl)esEl.value=esv;
const enr=parseInt(s.expert_network_retries,10);
const enrv=(!isNaN(enr)&&enr>=3&&enr<=50)?enr:10;
const enrEl=document.getElementById('expertNetworkRetriesInput');
if(enrEl)enrEl.value=enrv;
const end=parseInt(s.expert_network_delay,10);
const endv=(!isNaN(end)&&end>=1&&end<=60)?end:2;
const endEl=document.getElementById('expertNetworkDelayInput');
if(endEl)endEl.value=endv;
const amu=parseInt(s.advisor_max_uses,10);
const amuv=(!isNaN(amu)&&amu>=1&&amu<=10)?amu:3;
const amuEl=document.getElementById('advisorMaxUsesInput');
if(amuEl)amuEl.value=amuv;
const subChk=document.getElementById('subagentsToggle');
if(subChk)subChk.checked=!!s.subagents_enabled;
const skChk=document.getElementById('preclearSkipToggle');
if(skChk)skChk.checked=(s.agent_preclear_skip==null)?true:!!s.agent_preclear_skip;
const daChk=document.getElementById('diffAutoApplyToggle');
if(daChk)daChk.checked=(s.diff_auto_apply==null)?true:!!s.diff_auto_apply;
const mpfChk=document.getElementById('multiProviderFallbackToggle');
if(mpfChk)mpfChk.checked=(s.multi_provider_fallback==null)?false:!!s.multi_provider_fallback;
const wsChk=document.getElementById('webSearchToggle');
const wfChk=document.getElementById('webFetchToggle');
if(wfChk)wfChk.checked=(s.web_fetch_enabled==null)?true:!!s.web_fetch_enabled;
const siChk=document.getElementById('semanticIndexingToggle');
if(siChk)siChk.checked=(s.semantic_indexing_enabled==null)?true:!!s.semantic_indexing_enabled;
const vsChk=document.getElementById('vectorSemanticToggle');
if(vsChk)vsChk.checked=!!s.semantic_search_enabled;
const ssChk=document.getElementById('structuralSearchToggle');
if(ssChk)ssChk.checked=(s.structural_symbol_search_enabled==null)?true:!!s.structural_symbol_search_enabled;
const ahChk=document.getElementById('autoHealingToggle');
if(ahChk)ahChk.checked=(s.auto_healing_enabled==null)?true:!!s.auto_healing_enabled;
const baChk=document.getElementById('browserAutomationToggle');
let baVal = (s.browser_automation_enabled==null) ? false : !!s.browser_automation_enabled;
let wsVal = (s.web_search_enabled==null) ? true : !!s.web_search_enabled;
if(baChk) baChk.checked = baVal;
if(wsChk) wsChk.checked = wsVal;
updateBrowserTabVisibility(baVal);
const psChk=document.getElementById('preventSleepToggle');
const auChk=document.getElementById('autoUpdateToggle');
if(auChk){auChk.checked=!!s.auto_update_enabled;syncSwitchStatusLabels(auChk.closest('label'));}
if(psChk) psChk.checked = (s.prevent_sleep==null)?false:!!s.prevent_sleep;
const kitChk=document.getElementById('keepInTrayToggle');
const isDesk = isDesktopApp();
if(kitChk){
  kitChk.checked = (s.keep_in_tray==null)?false:!!s.keep_in_tray;
  if(!isDesk){
    kitChk.disabled = true;
    const kitLbl = document.getElementById('keepInTrayLabel');
    if(kitLbl){ kitLbl.style.opacity = '0.5'; kitLbl.style.cursor = 'not-allowed'; }
    const note = document.getElementById('trayDesktopOnlyNote');
    if(note) note.style.display = 'block';
  }
}
if(s.lang){applyLang(s.lang);}
panEnabled=(s.touch_pan==null)?true:!!s.touch_pan;
const pt=document.getElementById('panToggle');if(pt)pt.checked=panEnabled;
savedFontSize=pendingFontSize=(s.font_size==='small'||s.font_size==='large')?s.font_size:'default';
applyFontSize(savedFontSize);
updateFontSizePickerUI(savedFontSize);
applyReducedMotion(s.reduced_motion===true);
const rmt=document.getElementById('reducedMotionToggle');if(rmt)rmt.checked=reducedMotionEnabled;
autoCollapseDetailsEnabled=(s.auto_collapse_details==null)?true:!!s.auto_collapse_details;
const act=document.getElementById('autoCollapseToggle');if(act)act.checked=autoCollapseDetailsEnabled;
autoRetryRateLimitEnabled=(s.auto_retry_rate_limit==null)?true:!!s.auto_retry_rate_limit;
const arlt=document.getElementById('autoRetryRateLimitToggle');if(arlt)arlt.checked=autoRetryRateLimitEnabled;
savedAccent=pendingAccent=(s.accent&&ACCENTS[s.accent])?s.accent:'green';
applyAccent(savedAccent);
renderSwatches();
if(s.desktop_notifications !== undefined && s.desktop_notifications !== null){
  savedNotifEnabled = pendingNotifEnabled = !!s.desktop_notifications;
}
if(s.notification_sound !== undefined && s.notification_sound !== null){
  savedNotifSound = pendingNotifSound = !!s.notification_sound;
}
if(s.notification_volume !== undefined && s.notification_volume !== null){
  savedNotifVolume = pendingNotifVolume = Math.max(0, Math.min(100, parseInt(s.notification_volume, 10) || 70));
}
if (typeof syncSwitchStatusLabels === 'function') syncSwitchStatusLabels();
if(typeof syncNotifUI==='function') syncNotifUI();
setAccessLevel(s.access_level || 'ask', false);
if(Array.isArray(s.mcp_servers)){
  MCP_SERVERS=s.mcp_servers;
}else{
  MCP_SERVERS=[];
}
renderMcpServers();
const proxyConf = s.proxy || {
  enabled: s.proxy_enabled,
  protocol: s.proxy_protocol,
  host: s.proxy_host,
  port: s.proxy_port
};
const pToggle = document.getElementById('proxyToggle');
if(pToggle){
  pToggle.checked = !!proxyConf.enabled;
  toggleProxyUI(pToggle.checked);
}
const pProto = document.getElementById('proxyProtocol');
if(pProto) pProto.value = proxyConf.protocol || 'http';
const pHost = document.getElementById('proxyHost');
if(pHost) pHost.value = proxyConf.host || '';
const pPort = document.getElementById('proxyPort');
if(pPort) pPort.value = (proxyConf.port !== undefined && proxyConf.port !== null) ? proxyConf.port : '';
try { checkProxyStatus(); } catch(e){}
}

/* ===== Network Proxy Management & Health Checking ===== */
let PROXY_ERROR_ACTIVE = false;
let proxyCheckInFlight = false;

function toggleProxyUI(checked) {
  const box = document.getElementById('proxyConfigBox');
  if(box) {
    box.style.opacity = checked ? '1' : '0.45';
    box.style.pointerEvents = checked ? 'auto' : 'none';
  }
  const proto = document.getElementById('proxyProtocol');
  const host = document.getElementById('proxyHost');
  const port = document.getElementById('proxyPort');
  const testBtn = document.getElementById('btnTestProxy');
  if(proto) proto.disabled = !checked;
  if(host) host.disabled = !checked;
  if(port) port.disabled = !checked;
  if(testBtn) testBtn.disabled = !checked;
}

function testProxyConnection() {
  const btn = document.getElementById('btnTestProxy');
  const stText = document.getElementById('proxyTestStatusText');
  const proto = document.getElementById('proxyProtocol').value;
  const host = document.getElementById('proxyHost').value.trim();
  const port = parseInt(document.getElementById('proxyPort').value, 10);
  const isFa = document.body.getAttribute('data-lang') === 'fa';

  if(!host || !port) {
    if(stText) stText.innerHTML = '<span style="color:#ef4444;">' + tUi('Host and port required') + '</span>';
    return;
  }

  if(btn) btn.disabled = true;
  if(stText) stText.innerHTML = '<span style="color:var(--text-dim);">' + tUi('Testing connection…') + '</span>';

  fetch('/api/proxy/test', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ protocol: proto, host: host, port: port })
  })
  .then(r => r.json())
  .then(j => {
    if(j.ok) {
      if(stText) stText.innerHTML = '<span style="color:#10b981;font-weight:600;display:inline-flex;align-items:center;gap:4px;">' + checkIconSvg(13) + '<span>' + tUi('Connection successful') + '</span></span>';
    } else {
      if(stText) stText.innerHTML = '<span style="color:#ef4444;font-weight:600;">✗ ' + tUi('Failed: ') + escapeHtml(j.error || 'Connection failed') + '</span>';
    }
  })
  .catch(err => {
    if(stText) stText.innerHTML = '<span style="color:#ef4444;font-weight:600;">✗ ' + escapeHtml(err.message) + '</span>';
  })
  .finally(() => {
    if(btn) btn.disabled = false;
  });
}

function checkProxyStatus() {
  if (proxyCheckInFlight) return;
  proxyCheckInFlight = true;
  fetch('/api/proxy/status', { cache: 'no-store' })
    .then(r => r.ok ? r.json() : null)
    .then(data => {
      const alertEl = document.getElementById('proxyErrorAlert');
      if (!data) return;

      if (data.enabled && !data.connected) {
        PROXY_ERROR_ACTIVE = true;
        if (alertEl) alertEl.style.display = 'flex';
      } else {
        PROXY_ERROR_ACTIVE = false;
        if (alertEl) alertEl.style.display = 'none';
      }
    })
    .catch(() => {})
    .finally(() => {
      proxyCheckInFlight = false;
    });
}

function handleProxyAlertClick(e) {
  if (e) e.stopPropagation();
  openModal();
}

setInterval(checkProxyStatus, 4000);
setTimeout(checkProxyStatus, 300);
setTimeout(checkProxyStatus, 1500);

function reloadSettingsFromBackend(){
fetch('/api/settings',{cache:'no-store'}).then(r=>r.ok?r.json():null).then(s=>{if(s)applySettingsData(s);}).catch(()=>{});
}
reloadSettingsFromBackend();

/* ===== Sessions: local persistent conversation threads =====
   A session is BORN WITH ITS FIRST MESSAGE (lazy): "+ New" only resets the
   page — nothing is registered until the user actually sends something.
   The ⋯ menu on each row carries rename/archive; active sessions can be
   grouped into folders by drag & drop; archived threads live collapsed
   below and are purged by the backend after 30 days. */
let SESS={id:null};
let SESS_BUSY=false;
function sessSave(){try{localStorage.setItem('decia_session',SESS.id||'');}catch(e){}}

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
  return fetch('/api/sessions',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({project:proj})})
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
  c.appendChild(row);if(railText) railAdd(b,railText);scrollChat();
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

const EMPTY_SESSION_NOTICE_HTML=`<div class="bubble system empty-notice"><div class="classic-empty-content"><div class="label">System</div><span lang-en>This session has not received any messages yet and is empty. You can send a question to start the conversation.</span><span lang-fa>این سشن هنوز پیامی دریافت نکرده و خالی است. برای شروع گفتگو می‌توانید یک سوال ارسال کنید.</span></div><div class="glass-hero-wrap"><div class="glass-empty-orb" aria-hidden="true"><i></i><i></i><i></i><b></b><svg class="glass-orb-logo" viewBox="0 0 100 100" aria-hidden="true"><path d="M 78.1 38.5 L 69.6 46.8 L 69.6 50.5 L 68.8 54.6 L 68.0 57.1 L 65.4 61.4 L 63.1 64.0 L 61.0 65.6 L 57.9 67.4 L 55.7 68.3 L 50.3 69.2 L 32.8 69.2 L 32.6 69.0 L 35.2 59.0 L 30.6 56.3 L 26.1 54.8 L 20.4 77.1 L 48.5 77.1 L 53.9 76.8 L 57.3 76.2 L 60.8 75.1 L 64.6 73.4 L 68.2 71.2 L 70.3 69.4 L 73.9 65.5 L 76.5 61.4 L 78.3 56.9 L 79.5 51.1 L 79.6 45.3 L 79.0 41.4 Z"/><path d="M 72.4 30.5 L 68.9 27.9 L 66.5 26.7 L 63.2 25.5 L 58.5 24.6 L 50.6 24.5 L 9.1 25.0 L 32.8 27.6 L 33.1 27.9 L 31.9 31.3 L 18.8 32.5 L 37.4 34.3 L 38.5 34.6 L 31.2 35.4 L 28.6 45.1 L 39.2 43.6 L 41.9 33.4 L 56.7 33.4 L 60.4 34.3 L 64.0 36.1 Z"/><path d="M 94.8 22.9 L 89.0 24.7 L 83.3 27.1 L 78.3 29.5 L 72.4 32.9 L 66.7 36.7 L 60.0 41.9 L 54.4 46.8 L 48.1 52.7 L 40.7 45.4 L 13.1 49.4 L 5.2 50.8 L 10.1 50.7 L 18.5 51.2 L 25.2 52.3 L 29.7 53.7 L 33.8 55.6 L 37.7 58.1 L 42.6 62.2 L 48.1 67.8 L 64.5 49.3 L 75.5 37.9 L 81.2 32.8 L 85.8 29.0 Z"/></svg></div><h2 class="glass-hero-hl"><span lang-en>Pour a <em>thought</em>.</span><span lang-fa>ایده‌ات را <em>بنویس</em>.</span></h2><p class="glass-hero-sub"><span lang-en>This session is empty. Send a question to start the conversation.</span><span lang-fa>این سشن هنوز پیامی دریافت نکرده و خالی است. برای شروع گفتگو می‌توانید یک سوال ارسال کنید.</span></p><div class="glass-hero-chips"><button type="button" class="glass-hero-chip" style="--i:0" onclick="useGlassHeroPrompt(this)"><span lang-en>Explain this codebase</span><span lang-fa>توضیح ساختار کد پروژه</span></button><button type="button" class="glass-hero-chip" style="--i:1" onclick="useGlassHeroPrompt(this)"><span lang-en>Find and fix a bug</span><span lang-fa>بررسی و رفع یک خطا</span></button><button type="button" class="glass-hero-chip" style="--i:2" onclick="useGlassHeroPrompt(this)"><span lang-en>Plan a new feature</span><span lang-fa>طراحی یک قابلیت جدید</span></button></div></div></div>`;
function showEmptySessionNotice(){
  const m=document.getElementById('messages');
  if(m)m.innerHTML=EMPTY_SESSION_NOTICE_HTML;
}

/* open a stored session: fresh page (messages + rail reset), then replay */
function openSession(id){
  if(typeof stopActiveSessionSync === 'function') stopActiveSessionSync();
  if(typeof switchRightTab === 'function') switchRightTab('compose');
  if(EDITING_QUEUED_MSG && EDITING_QUEUED_MSG.sid !== id){
    cancelEditingQueuedMsg();
  }
  const prevWasArchived = Boolean(SESS_IS_ARCHIVED);
  SESS.id=id; SESS.userRenamed=false; sessSave();
  syncComposeProjBarVisibility();
  USER_CHAT_SCROLLED_UP = false;
  if(typeof stopJumpAnimation === 'function') stopJumpAnimation();
  const downBtn = document.getElementById('chatDownBtn');
  if(downBtn) downBtn.classList.remove('show');
  updateSendWorkingUI();
  hideAccessBanner();
  syncConnRetryBanner();
  syncRateLimitBanner();
  document.getElementById('messages').innerHTML='';
  railReset();
  if(typeof clearSearchHighlights==='function') clearSearchHighlights();
  setTimeout(refreshCtx,700);
  fetch('/api/sessions').then(r=>r.json()).then(d=>{
    const s=(d.sessions||[]).find(x=>x.id===id);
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
  try{fetch('/api/sessions/events?id='+encodeURIComponent(id)).then(r=>r.json()).then(d=>{
    if(SESS.id!==id)return;
    const evs=(d.events||[]).filter(Boolean);
    if(evs.length===0){
      showEmptySessionNotice();
    }else{
      const runningSession=SESS_RUNS[id];
      let lastUserMsgIdx=-1;
      let lastReplyIdx=-1;
      evs.forEach((ev,idx)=>{
        if(ev.ev==='user_msg'){lastUserMsgIdx=idx;}
        else if(!ev.ev&&ev.reply!==undefined){lastReplyIdx=idx;}
      });
      const isLastTurnPending=(lastUserMsgIdx!==-1&&lastReplyIdx<lastUserMsgIdx);
      let turnDiffs = [];
      let turnIntermediateEvents = [];
      let turnStartTs = 0;

      evs.forEach((ev, idx)=>{
        if(ev.type === 'compact_divider' || ev.ev === 'compact_divider'){
          turnIntermediateEvents = [];
          renderCompactDivider(ev.notes);
        }else if(ev.is_compact_summary){
          turnIntermediateEvents = [];
          renderCompactSummaryBubble(ev.reply || '', ev.notes);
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
            const isFa=document.body.getAttribute('data-lang')==='fa';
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
          const isThisTurnWorking = Boolean(isLastTurnPending && (idx === lastUserMsgIdx) && ((runningSession && runningSession.bubble) || d.working));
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
          a.innerHTML='<div class="label">'+(ev.engine&&ev.engine!=='none'?ev.engine:'agent')+' • '+(ev.action||'chat')+autoTag+'</div><div class="agent-flow"></div>';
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
            const isActLim0 = Boolean(isPausedEv && SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[id]);
            if(!isActLim0){
              collapseAgentFlow(a, durMs, isPausedEv ? 'Stopped' : ev.reply);
            } else {
              agentDots(a, true);
              SESSION_LIMIT_BANNERS[id].bubble = a;
            }
            const lblEl = a.querySelector('.label');
            if(lblEl) lblEl.innerHTML = (ev.engine&&ev.engine!=='none'?ev.engine:'agent')+' • '+(ev.action||'chat')+autoTag;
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
              const isActLim1 = Boolean(isPausedEv && SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[id]);
              if(!isActLim1){
                collapseAgentFlow(a, durMs, isPausedEv ? 'Stopped' : ev.reply);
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
            const isActLim2 = Boolean(isPausedEv && SESSION_LIMIT_BANNERS && SESSION_LIMIT_BANNERS[id]);
            if(!isActLim2){
              collapseAgentFlow(a, durMs, isPausedEv ? 'Stopped' : ev.reply);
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
              handleAgentEvent(runningSession.bubble, iev, true);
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
          a.dataset.t0 = String(startTs);
          a.innerHTML='<div class="label">Decia • working...</div><div class="agent-flow"></div>';
          c.appendChild(a);
          if(!a._seenEvents) a._seenEvents = new Set();
          interEvents.forEach((iev, ievIdx)=>{
            const k = getAgentEventKey(iev, ievIdx);
            if(iev.ev && k && !a._seenEvents.has(k)){
              handleAgentEvent(a,iev, true);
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
      if(!isActuallyWorking){
        setSendWorking(false);
        updateSendWorkingUI();
      }else{
        setSendWorking(true);
        updateSendWorkingUI();
      }
      scrollChat(true);
    }
  }).catch(()=>{});}catch(e){}
}
/* "+ New" is only a reset — the thread registers itself lazily on first send */
function newSession(){
  if(typeof stopActiveSessionSync === 'function') stopActiveSessionSync();
  SESS.id=null;
  syncConnRetryBanner();
  syncRateLimitBanner();
  SESS.name=null;
  SESS.userRenamed=false;
  sessSave();
  syncComposeProjBarVisibility();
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
function openSessions(){SessionsToggle();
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
  if(s.id!==SESS.id){row.onclick=()=>{openSession(s.id);closeSessions();};}
  else{row.style.cursor='default';}
  row.draggable=true;

  if(isPinned){
    row.ondragstart=(ev)=>{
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
    if(!e3.target.closest || !e3.target.closest('.sess-mini')){
      sessCloseMini();
      document.removeEventListener('click', outsideHandler);
      document.removeEventListener('contextmenu', outsideHandler);
    }
  };
  setTimeout(() => {
    document.addEventListener('click', outsideHandler);
    document.addEventListener('contextmenu', outsideHandler);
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
    if(!saveJson || !saveJson.fallback_print){
      throw new Error((saveJson && saveJson.error) || 'PDF export failed');
    }

    const iframe = document.createElement('iframe');
    iframe.style.position = 'fixed';
    iframe.style.right = '0';
    iframe.style.bottom = '0';
    iframe.style.width = '0';
    iframe.style.height = '0';
    iframe.style.border = '0';
    document.body.appendChild(iframe);

    const doc = iframe.contentDocument || iframe.contentWindow.document;
    doc.open();
    doc.write(html);
    doc.close();

    setTimeout(() => {
      const prevTitle = document.title;
      document.title = baseName;
      try {
        iframe.contentWindow.focus();
        iframe.contentWindow.print();
      } catch(e) {
        console.error('Print trigger failed:', e);
      } finally {
        setTimeout(() => { document.title = prevTitle; }, 1000);
      }
      setTimeout(() => {
        if(iframe && iframe.parentNode) iframe.parentNode.removeChild(iframe);
      }, 3000);
    }, 300);
  } catch(err){
    console.error('Failed to export session as PDF:', err);
    alert('Failed to export session as PDF: ' + err.message);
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
  if(e.target.id==='panToggle')panEnabled=e.target.checked;
  if(e.target.id==='reducedMotionToggle')applyReducedMotion(e.target.checked);
  if(e.target.id==='autoCollapseToggle')autoCollapseDetailsEnabled=!!e.target.checked;
  if(e.target.id==='autoRetryRateLimitToggle')autoRetryRateLimitEnabled=!!e.target.checked;
});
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
        railMsgs=railMsgs.filter(item=>document.body.contains(item.el));
        railStart=Math.max(0,Math.min(railMsgs.length-(typeof RAIL_MAX!=='undefined'?RAIL_MAX:10),railStart));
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
function hideAccessBanner(){
  const b=document.getElementById('accessBanner');
  if(b)b.classList.remove('show');
  accessPending=null;
}
function showAccessAsk(ev){
  accessPending=ev.ask_id;
  const t=document.getElementById('accessBannerText');
  if(t){
    const kind=(ev.kind==='write')
      ?'<span lang-en>write access</span><span lang-fa>دسترسی نوشتن</span>'
      :'<span lang-en>read access</span><span lang-fa>دسترسی خواندن</span>';
    t.innerHTML='<span lang-en>Decia requests</span><span lang-fa>دشیا درخواست</span> '+kind+' <span lang-en>to</span><span lang-fa>به</span> <span class="access-dir">'+escAccess(ev.dir||'')+'</span>';
  }
  const b=document.getElementById('accessBanner');
  if(b)b.classList.add('show');
}
function answerAccess(d){
  const ask=accessPending;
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
    const res = await fetch('/api/clipboard');
    const data = await res.json();
    if(data && data.ok && typeof data.text === 'string'){
      return data.text;
    }
  }catch(e){}
  try {
    if(navigator.clipboard && navigator.clipboard.readText){
      return await navigator.clipboard.readText();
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
  window.addEventListener('scroll', hideMenu, true);
  document.addEventListener('keydown', e=>{
    if(e.key === 'Escape') hideMenu();
  });

  window.addEventListener('contextmenu', function(e){
    e.preventDefault();

    const isFa = document.body.getAttribute('data-lang') === 'fa';
    const t = (en, _fa) => tUi(en);

    const target = e.target;
    if(target.closest('#sessionsModal, .sess-row, .sess-mini, .sess-drawer, .sess-folder, .sess-list, #sessMenu')){
      hideDeciaContextMenu();
      return;
    }
    if(target.closest('#liveSessionNameWrap')){
      hideDeciaContextMenu();
      return;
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

      // Always show Paste in compose box
      items.push({
        label: t('Paste', 'جای‌گذاری'),
        icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><rect x="8" y="2" width="8" height="4" rx="1" ry="1"/></svg>',
        action: async () => {
          composeText.focus();
          const text = await getSystemClipboardText();
          if(text){
            document.execCommand('insertText', false, text);
            composeText.dispatchEvent(new Event('input', { bubbles: true }));
          }else{
            document.execCommand('paste');
          }
        }
      });

      if((composeText.innerText || '').trim().length > 0){
        items.push({
          label: t('Select All', 'انتخاب همه'),
          icon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 11 12 14 22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/></svg>',
          action: () => {
            const range = document.createRange();
            range.selectNodeContents(composeText);
            winSel.removeAllRanges();
            winSel.addRange(range);
          }
        });
        items.push({
          label: t('Clear', 'پاک کردن'),
          icon: animDeleteIconSvg(14),
          action: () => {
            composeText.innerHTML = '';
            composeText.dispatchEvent(new Event('input', { bubbles: true }));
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
            }else{
              document.execCommand('paste');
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
              inputEl.value = '';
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
            }else{
              document.execCommand('paste');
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
      fetchBrowserState();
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

    scrollThrottleTimer = setTimeout(() => {
      const dir = accumulatedWheelDelta > 0 ? 'down' : 'up';
      accumulatedWheelDelta = 0;
      scrollThrottleTimer = null;
      browserScroll(dir);
    }, 140);
  }, { passive: false });
}

function startBrowserPolling() {
  stopBrowserPolling();
  browserPollInterval = setInterval(() => {
    const browserArea = document.getElementById('browserArea');
    if (browserArea && browserArea.style.display !== 'none') {
      fetchBrowserState(true);
    } else {
      stopBrowserPolling();
    }
  }, 2500);
}

function stopBrowserPolling() {
  if (browserPollInterval) {
    clearInterval(browserPollInterval);
    browserPollInterval = null;
  }
}

async function fetchBrowserState(isPoll = false) {
  try {
    const res = await fetch('/api/browser/state');
    if (!res.ok) return;
    const state = await res.json();
    renderBrowserState(state, isPoll);
  } catch (err) {
    if (!isPoll) console.error('Fetch browser state error:', err);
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
    if (liveImg && liveImg.src !== state.screenshot) {
      liveImg.src = state.screenshot;
      liveImg.title = state.title || 'Live Browser View';
    }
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
  if (!target.startsWith('http://') && !target.startsWith('https://')) {
    target = 'https://' + target;
  }
  const statusDot = document.getElementById('browserStatusDot');
  const statusText = document.getElementById('browserStatusText');
  if (statusDot) statusDot.className = 'browser-status-dot busy';
  if (statusText) statusText.textContent = 'Navigating...';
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
    fetchBrowserState();
    setTimeout(() => fetchBrowserState(true), 800);
    setTimeout(() => fetchBrowserState(true), 2200);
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
    fetchBrowserState();
    setTimeout(() => fetchBrowserState(true), 800);
    setTimeout(() => fetchBrowserState(true), 2200);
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

async function browserCloseSession() {
  try {
    await fetch('/api/browser/close', { method: 'POST' });
    fetchBrowserState();
  } catch (err) {
    console.error('Close error:', err);
  }
}

function handleBrowserCanvasClick(e) {
  const img = document.getElementById('browserLiveImg');
  if (!img || !currentBrowserState) return;
  const rect = img.getBoundingClientRect();
  const natW = img.naturalWidth || 1080;
  const natH = img.naturalHeight || 1350;
  const scaleX = natW / rect.width;
  const scaleY = natH / rect.height;
  const clickX = Math.round((e.clientX - rect.left) * scaleX);
  const clickY = Math.round((e.clientY - rect.top) * scaleY);

  const cursor = document.getElementById('browserCursorOverlay');
  if (cursor) {
    cursor.style.left = (e.clientX - rect.left) + 'px';
    cursor.style.top = (e.clientY - rect.top) + 'px';
    cursor.style.display = 'block';
    setTimeout(() => { cursor.style.display = 'none'; }, 600);
  }

  let nearest = null;
  let minDist = 75;
  if (currentBrowserState.elements && currentBrowserState.elements.length) {
    for (const el of currentBrowserState.elements) {
      const dist = Math.hypot(el.x - clickX, el.y - clickY);
      if (dist < minDist) {
        minDist = dist;
        nearest = el;
      }
    }
  }
  if (nearest) {
    browserClick(nearest.index);
  } else {
    browserClick(null, clickX, clickY);
  }
}

function toggleBrowserDrawer() {
  const drawer = document.getElementById('browserDrawer');
  if (drawer) {
    drawer.classList.toggle('collapsed');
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
    resizer.classList.remove('dragging');
    document.removeEventListener('mousemove', onMouseMove);
    document.removeEventListener('mouseup', onMouseUp);
  }

  resizer.addEventListener('mousedown', (e) => {
    e.preventDefault();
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

  if (st.downloading || (st.paused && !st.installed)) {
    toast.style.display = 'block';
    const pct = Math.min(100, Math.max(0, Math.round(st.progress_pct || 0)));
    const pctEl = document.getElementById('semanticDlPct');
    const bytesEl = document.getElementById('semanticDlBytes');
    const barEl = document.getElementById('semanticDlBar');
    const lblEl = document.getElementById('semanticDlLabel');
    const pauseIcon = document.getElementById('semanticDlPauseIcon');
    const pauseText = document.getElementById('semanticDlPauseText');

    if (pctEl) pctEl.textContent = pct + '%';
    if (bytesEl) bytesEl.textContent = formatBytesMB(st.downloaded_bytes) + ' / ' + formatBytesMB(st.total_bytes);
    if (barEl) barEl.style.width = pct + '%';

    if (st.downloading) {
      if (lblEl) lblEl.innerHTML = '<span lang-en>Downloading model</span><span lang-fa>در حال دانلود مدل</span>';
      if (pauseIcon) pauseIcon.innerHTML = '<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>';
      if (pauseText) pauseText.innerHTML = '<span lang-en>Pause</span><span lang-fa>توقف</span>';
    } else {
      if (lblEl) lblEl.innerHTML = '<span lang-en>Download paused</span><span lang-fa>دانلود متوقف شد</span>';
      if (pauseIcon) pauseIcon.innerHTML = '<polygon points="6 4 20 12 6 20 6 4"/>';
      if (pauseText) pauseText.innerHTML = '<span lang-en>Resume</span><span lang-fa>ادامه</span>';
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
    if (st.downloading) {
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
    delete targetBubble._connPaused;
    targetBubble.removeAttribute('id');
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

function triggerConnRetry() {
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
  const payloadMsg = entry.resumable ? '__DECIA_RESUME__' : (entry.lastPrompt || '__DECIA_RESUME__');
  sendStream(targetBubble, payloadMsg, sid, [], null, null);
}

const SESSION_LIMIT_BANNERS = {};
const SESSION_LIMIT_ATTEMPTS = {};

function showRateLimitBannerForSession(sid, bubble, userRow, resumable, lastPrompt) {
  if (!sid) return;
  if (SESSION_LIMIT_BANNERS[sid] && SESSION_LIMIT_BANNERS[sid].timerId) {
    clearInterval(SESSION_LIMIT_BANNERS[sid].timerId);
  }
  SESSION_LIMIT_ATTEMPTS[sid] = (SESSION_LIMIT_ATTEMPTS[sid] || 0) + 1;
  const hitCount = SESSION_LIMIT_ATTEMPTS[sid];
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
      cur.remainingSecs = Math.max(0, cur.remainingSecs - 1);
      syncRateLimitBanner();
      if (cur.remainingSecs <= 0) {
        clearInterval(cur.timerId);
        cur.timerId = null;
        triggerRateLimitRetry(sid);
      }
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
  if (!sel || sel._deciaWrap) return;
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

function triggerRateLimitRetry(optSid) {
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
  const payloadMsg = savedResumable ? '__DECIA_RESUME__' : (savedPrompt || '__DECIA_RESUME__');
  sendStream(targetBubble, payloadMsg, sid, [], savedUserRow, null);
}


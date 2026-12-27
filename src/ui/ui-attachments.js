/* ========================================================
   ui-attachments.js — Compose attachments tray, file picker, lightbox
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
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

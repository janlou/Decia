/* ========================================================
   ui-chat.js — Chat links/file badges/chips/menus, compose editor, drag&drop, tooltips
   (part of the UI script; loaded in order from ui.html)
   ======================================================== */
/* ==== Chat Link & File Badges with Context Menu ==== */
const CHAT_EXTS = 'py|pyw|js|jsx|mjs|cjs|ts|tsx|rs|go|cpp|c|h|hpp|cs|java|kt|kts|rb|php|sh|bash|zsh|bat|cmd|ps1|html|htm|css|scss|sass|less|json|yaml|yml|toml|xml|sql|md|markdown|txt|log|csv|tsv|ini|cfg|env|svg|png|jpg|jpeg|gif|webp|ico|pdf|docx|doc|odt|rtf|zip|tar|gz|7z|rar|exe|dll|so|wasm|lock|vue|svelte|swift|dart|lua|r|zig|ipynb|db|sqlite|sqlite3|graphql|gql|proto|prisma';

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
  } else if(/^(docx?|odt|rtf)$/.test(ext)){
    iconSvg = FILE_ICONS.word; color = '#3b82f6';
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

  menu.style.maxHeight = '';
  menu.style.overflowY = '';
  menu.style.display = 'flex';
  menu.style.visibility = 'hidden';
  menu.classList.remove('open');

  if(opts && opts.maxVisibleItems && menu.children.length > opts.maxVisibleItems){
    const maxItems = opts.maxVisibleItems;
    let totalH = 8; // top+bottom menu padding
    for(let i = 0; i < maxItems; i++){
      const child = menu.children[i];
      if(child) totalH += child.offsetHeight || 34;
    }
    menu.style.maxHeight = totalH + 'px';
    menu.style.overflowY = 'auto';
  }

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
    if (opts && opts.scrollToActive) {
      const selEl = menu.querySelector('.decia-ctx-item.selected');
      if (selEl && typeof selEl.scrollIntoView === 'function') {
        selEl.scrollIntoView({ block: 'center' });
      }
    }
  });
}

async function openSystemUrl(url){
  if(!url) return;
  let cleanUrl = String(url).trim();
  if(!cleanUrl.startsWith('http://') && !cleanUrl.startsWith('https://') && !cleanUrl.startsWith('file://')){
    if(/^[a-zA-Z]:[\\/]/.test(cleanUrl)){
      cleanUrl = 'file:///' + cleanUrl.replace(/\\/g, '/');
    } else {
      cleanUrl = 'https://' + cleanUrl;
    }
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
  if(!targetUrl.startsWith('http://') && !targetUrl.startsWith('https://') && !targetUrl.startsWith('file://')){
    if(/^[a-zA-Z]:[\\/]/.test(targetUrl)){
      targetUrl = 'file:///' + targetUrl.replace(/\\/g, '/');
    } else {
      targetUrl = 'https://' + targetUrl;
    }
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
function setComposeTextSilent(text){
  if(text && text.length){
    fillBidi(composeEl, text);
    normalizeEditorLines();
  } else {
    composeEl.innerHTML = '';
    if(typeof normalizeEditorLines === 'function') normalizeEditorLines();
  }
}
composeEl.addEventListener('input',()=>{
  normalizeEditorLines();
  if(typeof saveCurrentComposeDraft==='function') saveCurrentComposeDraft();
  if(typeof refreshSessRowIndicators==='function') refreshSessRowIndicators();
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

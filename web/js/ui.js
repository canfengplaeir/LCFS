// 通用 UI 工具：状态展示、视图切换、Toast、格式化
// 不依赖任何业务模块，供其他模块按需导入

export function showStatus(elementId, type, message) {
  const el = document.getElementById(elementId);
  if (!el) return;
  el.className = `status ${type}`;
  el.textContent = message;
  el.classList.remove('hidden');
  setTimeout(() => {
    if (type === 'success') el.classList.add('hidden');
  }, 3000);
}

// 切换右侧内容视图，并同步侧栏高亮；切到日志视图时广播事件由 logs 模块响应
export function switchView(view) {
  document.querySelectorAll('.view').forEach(v => v.classList.add('hidden'));
  const target = document.getElementById('view-' + view);
  if (target) target.classList.remove('hidden');

  document.querySelectorAll('.nav-item').forEach(n => {
    n.classList.toggle('active', n.dataset.view === view);
  });

  document.dispatchEvent(new CustomEvent('viewchange', { detail: { view } }));
}

export function initNav() {
  document.querySelectorAll('.nav-item').forEach(item => {
    item.addEventListener('click', () => switchView(item.dataset.view));
  });
}

// 轻量 Toast 通知（不影响当前视图片内状态区）
export function showToast(message, type = 'info') {
  let host = document.getElementById('toast-host');
  if (!host) {
    host = document.createElement('div');
    host.id = 'toast-host';
    host.className = 'toast-host';
    document.body.appendChild(host);
  }
  const el = document.createElement('div');
  el.className = `toast ${type}`;
  el.textContent = message;
  host.appendChild(el);
  requestAnimationFrame(() => el.classList.add('show'));
  setTimeout(() => {
    el.classList.remove('show');
    setTimeout(() => el.remove(), 300);
  }, 2600);
}

export function formatSize(bytes) {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(2) + ' KB';
  if (bytes < 1024 * 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(2) + ' MB';
  return (bytes / (1024 * 1024 * 1024)).toFixed(2) + ' GB';
}

// 用第三方皮肤贴图渲染「头像」：若有 skin_url 则裁出头部，否则用首字母占位
export function fillAvatar(el, user, size) {
  if (!el) return;
  const hasSkin = !!(user && user.skin_url);
  el.className = 'avatar-box' + (hasSkin ? ' skin' : ' letter');
  el.style.setProperty('--s', size + 'px');
  if (hasSkin) {
    el.innerHTML = `<img src="${user.skin_url}" alt="${user.name}">`;
  } else {
    el.textContent = (user && user.name ? user.name : '?').charAt(0).toUpperCase();
  }
}

export function avatarHTML(user, size) {
  if (user && user.skin_url) {
    return `<div class="avatar-box skin" style="--s:${size}px"><img src="${user.skin_url}" alt="${user.name}"></div>`;
  }
  const letter = (user && user.name ? user.name : '?').charAt(0).toUpperCase();
  return `<div class="avatar-box letter" style="--s:${size}px">${letter}</div>`;
}

// ── 模态框 ──

let _modalResolve = null;

/// 显示模态对话框，返回 Promise<true|false>（确认/取消）
export function showModal(title, bodyHTML, { confirmText = '确认', cancelText = '取消', danger = false } = {}) {
  return new Promise((resolve) => {
    _modalResolve = resolve;
    document.getElementById('modal-title').textContent = title;
    document.getElementById('modal-body').innerHTML = bodyHTML;
    const confirmBtn = document.getElementById('modal-confirm');
    confirmBtn.textContent = confirmText;
    confirmBtn.className = 'btn btn-sm ' + (danger ? 'btn-danger' : 'btn-primary');
    document.getElementById('modal-cancel').textContent = cancelText;
    document.getElementById('modal-overlay').classList.remove('hidden');
    confirmBtn.focus();
  });
}

function hideModal(confirmed) {
  document.getElementById('modal-overlay').classList.add('hidden');
  if (_modalResolve) {
    _modalResolve(confirmed);
    _modalResolve = null;
  }
}

export function initModal() {
  document.getElementById('modal-overlay').addEventListener('click', (e) => {
    if (e.target === e.currentTarget) hideModal(false);
  });
  document.getElementById('modal-close').addEventListener('click', () => hideModal(false));
  document.getElementById('modal-cancel').addEventListener('click', () => hideModal(false));
  document.getElementById('modal-confirm').addEventListener('click', () => hideModal(true));
}


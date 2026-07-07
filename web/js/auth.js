// 账户模块：登录 / 登出 / 切换 / 删除 / 已保存列表
import { state, loginTypes } from './state.js';
import { apiCall } from './api.js';
import { showStatus, showToast, avatarHTML, showModal } from './ui.js';

export function setLoginType(type) {
  state.loginType = type;
  const passwordGroup = document.getElementById('password-group');
  const authServerGroup = document.getElementById('auth-server-group');
  document.getElementById('tab-offline').classList.toggle('active', type === 'offline');
  document.getElementById('tab-thirdparty').classList.toggle('active', type === 'thirdparty');

  if (type === 'offline') {
    passwordGroup.classList.add('hidden');
    authServerGroup.classList.add('hidden');
  } else {
    passwordGroup.classList.remove('hidden');
    authServerGroup.classList.remove('hidden');
  }
}

export async function doLogin() {
  const username = document.getElementById('username').value.trim();
  if (!username) {
    showStatus('login-status', 'error', '请输入用户名');
    return;
  }

  const loginBtn = document.getElementById('login-btn');
  loginBtn.disabled = true;
  loginBtn.textContent = '登录中...';

  try {
    let result;
    if (state.loginType === 'offline') {
      result = await apiCall('/api/auth/offline', 'POST', { username });
    } else {
      const password = document.getElementById('password').value.trim();
      const authServer = document.getElementById('auth-server').value.trim();
      if (!password) { showStatus('login-status', 'error', '请输入密码'); return; }
      if (!authServer) { showStatus('login-status', 'error', '请输入认证服务器 URL'); return; }
      result = await apiCall('/api/auth/thirdparty', 'POST', {
        username, password, auth_server: authServer,
      });
    }

    if (result.success) {
      state.currentUser = result.user;
      saveSession(result.user);
      showStatus('login-status', 'success', result.message);
      setTimeout(() => document.getElementById('login-status').classList.add('hidden'), 2000);
      document.dispatchEvent(new CustomEvent('authenticated'));
    } else {
      showStatus('login-status', 'error', result.message);
    }
  } finally {
    loginBtn.disabled = false;
    loginBtn.textContent = '登录';
  }
}

export async function logout() {
  if (state.currentUser) {
    await apiCall('/api/auth/logout', 'POST', { token: state.currentUser.access_token });
  }
  state.currentUser = null;
  clearSession();
  document.getElementById('login-section').classList.remove('hidden');
  document.getElementById('main-section').classList.add('hidden');
  await loadLoginSavedUsers();  // 刷新登录页已保存账户列表
  if (state.progressSource) {
    state.progressSource.close();
    state.progressSource = null;
  }
}

export async function loadSavedUsers() {
  try {
    const result = await apiCall('/api/auth/users');
    const container = document.getElementById('saved-users-list');
    if (!container) return;
    if (result && result.length > 0) {
      let html = '<div class="saved-head">已保存的账户：</div>';
      result.forEach(user => {
        const isActive = state.currentUser && user.id === state.currentUser.id;
        const typeLabel = loginTypes[user.login_type] || '未知';
        html += `
          <div class="user-row ${isActive ? 'active' : ''}">
            <div class="left">
              ${avatarHTML(user, 32)}
              <div>
                <div class="nm">${user.name}</div>
                <div class="tp">${typeLabel}</div>
              </div>
            </div>
            <div class="right">
              ${isActive
                ? '<span class="tag-current">当前使用</span>'
                : `<button class="btn btn-secondary btn-sm" data-action="switch" data-id="${user.id}">切换</button>`}
              <button class="btn btn-danger btn-sm" data-action="delete" data-id="${user.id}" data-name="${esc(user.name)}">删除</button>
            </div>
          </div>
        `;
      });
      container.innerHTML = html;
    } else {
      container.innerHTML = '';
    }
  } catch (e) { console.error('loadSavedUsers:', e); }
}

export async function switchUser(userId) {
  const result = await apiCall('/api/auth/switch', 'POST', { user_id: userId });
  if (result.success) {
    state.currentUser = result.user;
    saveSession(result.user);
    document.dispatchEvent(new CustomEvent('authenticated'));
    showToast('已切换账户', 'success');
  } else {
    showToast(result.message, 'error');
  }
}

export async function deleteUser(userId, userName) {
  const ok = await showModal('确认删除',
    `<p>确定要删除用户 <b>"${userName}"</b> 吗？</p>`,
    { confirmText: '删除', danger: true, cancelText: '取消' });
  if (!ok) return;

  try {
    const response = await fetch(`/api/auth/users/${userId}`, { method: 'DELETE' });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const result = await response.json();
    if (result.success) {
      if (state.currentUser && userId === state.currentUser.id) {
        state.currentUser = null;
        document.getElementById('main-section').classList.add('hidden');
        document.getElementById('login-section').classList.remove('hidden');
      }
      await loadSavedUsers();
      showToast('用户已删除', 'success');
    } else {
      showToast(result.message, 'error');
    }
  } catch (e) {
    showToast(`删除失败: ${e.message}`, 'error');
  }
}

// 登录页的已保存账户（自定义下拉 + 头像 + 快捷登录，× 删除）
let loginSavedUsers = [];

export async function loadLoginSavedUsers() {
  try {
    const result = await apiCall('/api/auth/users');
    loginSavedUsers = result || [];
    const section = document.getElementById('login-saved-section');
    const menu = document.getElementById('login-saved-menu');
    if (!section || !menu) return;

    if (!loginSavedUsers.length) {
      section.style.display = 'none';
      return;
    }

    section.style.display = 'block';
    const btn = document.getElementById('login-saved-btn');
    const txt = btn ? btn.querySelector('.login-drop-txt') : null;
    if (txt) { txt.textContent = '请选择账户'; txt.classList.add('placeholder'); }

    menu.innerHTML = loginSavedUsers.map(user => `
      <div class="login-drop-opt" data-id="${user.id}">
        ${dropAvatar(user)}
        <div class="meta">
          <b>${esc(user.name)}</b>
          <span>${loginTypes[user.login_type] || '未知'}</span>
        </div>
        <button class="login-drop-del" data-action="drop-delete" data-id="${user.id}" data-name="${esc(user.name)}" title="删除此账户">&times;</button>
      </div>
    `).join('');

    menu.querySelectorAll('.login-drop-opt').forEach(opt => {
      opt.addEventListener('click', (e) => {
        if (e.target.closest('.login-drop-del')) return;
        const id = opt.dataset.id;
        const user = loginSavedUsers.find(u => u.id === id);
        if (txt && user) { txt.textContent = user.name; txt.classList.remove('placeholder'); }
        closeLoginDrop();
        switchUser(id);
      });
    });

    menu.querySelectorAll('.login-drop-del').forEach(btn => {
      btn.addEventListener('click', (e) => {
        e.stopPropagation();
        dropDeleteUser(btn.dataset.id, btn.dataset.name);
      });
    });
  } catch (e) { console.error('loadLoginSavedUsers:', e); }
}

// 小头像 HTML
function dropAvatar(user) {
  if (user && user.skin_url) {
    return `<div class="av skin"><img src="${user.skin_url}" alt=""></div>`;
  }
  const letter = (user && user.name ? user.name : '?').charAt(0).toUpperCase();
  return `<div class="av">${letter}</div>`;
}

// 打开/关闭下拉
function toggleLoginDrop() {
  const drop = document.getElementById('login-saved-drop');
  const open = drop.classList.contains('open');
  if (open) { drop.classList.remove('open'); }
  else { drop.classList.add('open'); }
}

function closeLoginDrop() {
  document.getElementById('login-saved-drop').classList.remove('open');
}

/// 下拉菜单中直接删除指定账户
async function dropDeleteUser(id, name) {
  const ok = await showModal('确认删除',
    `<p>确定要删除用户 <b>"${esc(name)}"</b> 吗？</p>`,
    { confirmText: '删除', danger: true, cancelText: '取消' });
  if (!ok) return;
  try {
    const resp = await fetch(`/api/auth/users/${id}`, { method: 'DELETE' });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const result = await resp.json();
    if (result.success) {
      showToast('已删除', 'success');
      await loadLoginSavedUsers();
    } else {
      showToast(result.message, 'error');
    }
  } catch (e) {
    showToast(`删除失败: ${e.message}`, 'error');
  }
}

function esc(s) {
  const d = document.createElement('div');
  d.textContent = s;
  return d.innerHTML;
}

// ── 会话持久化（避免刷新回退到登录页）──

function saveSession(user) {
  localStorage.setItem('lcfs_session', JSON.stringify({
    token: user.access_token,
    userId: user.id,
  }));
}

function clearSession() {
  localStorage.removeItem('lcfs_session');
}

/// 页面加载时尝试恢复登录态
export async function tryAutoLogin() {
  const raw = localStorage.getItem('lcfs_session');
  if (!raw) return false;
  let session;
  try { session = JSON.parse(raw); }
  catch { clearSession(); return false; }
  if (!session || !session.token) { clearSession(); return false; }

  const result = await apiCall('/api/auth/validate', 'POST', { token: session.token });
  if (result.success && result.user) {
    // 如果用户已经手动登录，不要覆盖当前登录态
    if (state.currentUser) return false;
    state.currentUser = result.user;
    saveSession(result.user);
    document.dispatchEvent(new CustomEvent('authenticated'));
    return true;
  }
  clearSession();
  return false;
}

export function init() {
  document.getElementById('tab-offline').addEventListener('click', () => setLoginType('offline'));
  document.getElementById('tab-thirdparty').addEventListener('click', () => setLoginType('thirdparty'));
  document.getElementById('login-btn').addEventListener('click', doLogin);
  document.getElementById('sidebar-logout').addEventListener('click', logout);

  // 登录页自定义下拉开关（防御性检查）
  const loginBtn = document.getElementById('login-saved-btn');
  if (loginBtn) {
    loginBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      toggleLoginDrop();
    });
    // 点击页面其他地方关闭下拉
    document.addEventListener('click', (e) => {
      const drop = document.getElementById('login-saved-drop');
      if (drop && drop.classList.contains('open') && !drop.contains(e.target)) {
        closeLoginDrop();
      }
    });
  }

  // 已保存账户列表为动态渲染，使用事件委托解耦
  const savedList = document.getElementById('saved-users-list');
  if (savedList) {
    savedList.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-action]');
      if (!btn) return;
      if (btn.dataset.action === 'switch') await switchUser(btn.dataset.id);
      else if (btn.dataset.action === 'delete') await deleteUser(btn.dataset.id, btn.dataset.name);
    });
  }
}

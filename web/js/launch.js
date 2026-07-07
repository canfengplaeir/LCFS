// 启动模块：组装参数并请求启动，自动加入对应服务器
import { state } from './state.js';
import { apiCall } from './api.js';
import { showStatus } from './ui.js';
import { refreshLogs } from './logs.js';

/// 填充启动页的服务器下拉列表
export async function loadLaunchServers() {
  const select = document.getElementById('launch-server');
  if (!select) return;
  const servers = await apiCall('/api/servers');
  if (!servers || servers.length === 0) {
    select.innerHTML = '<option value="">-- 请先添加服务器 --</option>';
    return;
  }
  select.innerHTML = '<option value="">-- 选择服务器 --</option>' +
    servers.map(s => `<option value="${s.id}">${esc(s.name)} (${esc(s.server_address)})</option>`).join('');
}

/// 选中服务器时显示预览信息（地址、Git 状态等）
export async function showServerPreview(serverId) {
  const panel = document.getElementById('launch-preview');
  if (!serverId) { panel.classList.add('hidden'); return; }

  const servers = await apiCall('/api/servers');
  const s = servers.find(x => x.id === serverId);
  if (!s) { panel.classList.add('hidden'); return; }

  let git = null;
  try { git = await apiCall(`/api/servers/${serverId}/git-status`); } catch (e) {}

  const cloned = git && git.cloned;
  const gitLabel = cloned
    ? `已克隆 · ${git.branch || '?'} · ${(git.commit || '').substring(0, 7)}`
    : '未克隆（请先在服务器管理中克隆文件）';

  panel.innerHTML = `
    <div class="launch-preview-row"><span class="lb">地址</span><span class="lv">${esc(s.server_address)}</span></div>
    <div class="launch-preview-row"><span class="lb">文件状态</span><span class="lv">${gitLabel}</span></div>
    <div class="launch-preview-row"><span class="lb">Git 仓库</span><span class="lv">${esc(s.git_url)}</span></div>
    ${s.qq_group ? `<div class="launch-preview-row"><span class="lb">QQ 群</span><span class="lv">${qqText(s.qq_group)}</span></div>` : ''}
    ${s.description ? `<div class="launch-preview-row"><span class="lb">备注</span><span class="lv">${esc(s.description)}</span></div>` : ''}
  `;
  panel.classList.remove('hidden');
}

function qqText(qq) {
  if (/^\d+$/.test(qq)) return `QQ 群 ${esc(qq)}`;
  return esc(qq);
}

export async function launchGame() {
  if (!state.currentUser) {
    showStatus('launch-status', 'error', '请先登录');
    return;
  }

  const serverId = document.getElementById('launch-server').value;
  if (!serverId) {
    showStatus('launch-status', 'error', '请选择要加入的服务器');
    return;
  }

  const launchBtn = document.getElementById('launch-btn');
  launchBtn.disabled = true;
  launchBtn.textContent = '启动中...';

  try {
    const maxMemory = document.getElementById('max-memory').value;
    const minMemory = document.getElementById('min-memory').value;
    const fullscreen = document.getElementById('fullscreen').checked;

    const result = await apiCall('/api/launch', 'POST', {
      token: state.currentUser.access_token,
      max_memory: maxMemory,
      min_memory: minMemory,
      fullscreen,
      server_id: serverId,
    });

    if (result.success) {
      showStatus('launch-status', 'success', result.message);
      setTimeout(refreshLogs, 1000);
    } else {
      showStatus('launch-status', 'error', result.message);
    }
  } finally {
    launchBtn.disabled = false;
    launchBtn.textContent = '启动游戏';
  }
}

function esc(s) {
  const d = document.createElement('div');
  d.textContent = s;
  return d.innerHTML;
}

export function init() {
  document.getElementById('launch-btn').addEventListener('click', launchGame);
  // 服务器下拉变化时显示预览
  document.getElementById('launch-server').addEventListener('change', (e) => {
    showServerPreview(e.target.value);
  });
  // 进入启动页时刷新服务器列表
  document.addEventListener('viewchange', (e) => {
    if (e.detail.view === 'launch') {
      loadLaunchServers();
    }
  });
}

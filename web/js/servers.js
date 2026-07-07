// 服务器管理模块：列表（可折叠）、添加、编辑、删除、克隆、更新、导入、导出（多选）、状态检测
import { state } from './state.js';
import { apiCall } from './api.js';
import { showStatus, showToast, showModal } from './ui.js';

let currentServerId = null;
let cachedServers = [];

// ── 渲染 ──

export async function loadServers() {
  const servers = await apiCall('/api/servers');
  cachedServers = servers || [];
  if (!cachedServers.length) {
    document.getElementById('servers-empty').style.display = 'block';
    document.getElementById('servers-list').innerHTML = '';
    document.getElementById('svr-select-all-row').style.display = 'none';
    return;
  }
  document.getElementById('servers-empty').style.display = 'none';
  document.getElementById('svr-select-all-row').style.display = 'flex';
  renderList();
}

function renderList() {
  const list = document.getElementById('servers-list');
  let html = '';
  cachedServers.forEach(s => {
    html += `
      <div class="svr-card" data-id="${s.id}">
        <div class="svr-card-bar">
          <div class="svr-bar-left">
            <label class="svr-check" onclick="event.stopPropagation()">
              <input type="checkbox" class="svr-cb" data-id="${s.id}">
            </label>
            <span class="svr-expando" data-action="toggle" data-id="${s.id}">▸</span>
            <span class="svr-bar-name">${esc(s.name)}</span>
            <span class="svr-bar-addr">${esc(s.server_address)}</span>
          </div>
          <div class="svr-bar-right" id="svr-bar-status-${s.id}">
            <span class="svr-dot-mini"></span>
            <span class="svr-dot-text">检测中</span>
          </div>
        </div>
        <div class="svr-card-detail" id="svr-detail-${s.id}" style="display:none">
          <div class="svr-detail-grid">
            <div class="svr-info-row">
              <span class="svr-label">Git 仓库</span>
              <span class="svr-value mono">${esc(s.git_url)}</span>
            </div>
            ${s.qq_group ? `<div class="svr-info-row">
              <span class="svr-label">QQ 群</span>
              <span class="svr-value">${qqLink(s.qq_group)}</span>
            </div>` : ''}
            ${s.description ? `<div class="svr-info-row">
              <span class="svr-label">备注</span>
              <span class="svr-value">${esc(s.description)}</span>
            </div>` : ''}
          </div>
          <div class="svr-detail-actions">
            <button class="btn btn-sm btn-secondary" data-action="clone" data-id="${s.id}">克隆文件</button>
            <button class="btn btn-sm btn-secondary" data-action="pull" data-id="${s.id}">更新文件</button>
            <button class="btn btn-sm btn-secondary" data-action="edit" data-id="${s.id}">编辑</button>
            <button class="btn btn-sm btn-danger" data-action="delete" data-id="${s.id}" data-name="${esc(s.name)}">删除</button>
          </div>
        </div>
      </div>
    `;
  });
  list.innerHTML = html;
  document.getElementById('svr-select-all').checked = false;
  cachedServers.forEach(s => checkStatus(s.id, s.server_address));
}

// ── 折叠 ──

function toggleServer(id) {
  const detail = document.getElementById('svr-detail-' + id);
  const arrow = document.querySelector(`.svr-expando[data-id="${id}"]`);
  if (!detail || !arrow) return;
  const open = detail.style.display !== 'none';
  detail.style.display = open ? 'none' : 'block';
  arrow.textContent = open ? '▸' : '▾';
}

// ── 勾选 ──

function getSelectedIds() {
  return [...document.querySelectorAll('.svr-cb:checked')].map(cb => cb.dataset.id);
}

function toggleAll(checked) {
  document.querySelectorAll('.svr-cb').forEach(cb => cb.checked = checked);
}

// ── 工具 ──

function qqLink(qq) {
  if (!qq) return '';
  if (/^\d+$/.test(qq)) {
    const url = `https://qm.qq.com/cgi-bin/qm/qr?k=${qq}`;
    return `<a href="${url}" target="_blank" rel="noopener" class="svr-link">QQ 群 ${esc(qq)}</a>`;
  }
  if (qq.startsWith('http')) {
    return `<a href="${esc(qq)}" target="_blank" rel="noopener" class="svr-link">加入群聊</a>`;
  }
  return esc(qq);
}

function esc(s) {
  const d = document.createElement('div');
  d.textContent = s;
  return d.innerHTML;
}

// ── 状态检测 ──

async function checkStatus(id, address) {
  try {
    const status = await apiCall(`/api/servers/${id}/status`);
    const barEl = document.getElementById(`svr-bar-status-${id}`);
    if (!barEl) return;

    if (!status || !status.online) {
      barEl.innerHTML = '<span class="svr-dot-mini off"></span><span class="svr-dot-text">离线</span>';
      return;
    }

    let detail = '';
    if (status.version) detail += ` ${esc(status.version)}`;
    if (status.players !== null) detail += ` · ${status.players}/${status.max_players}人`;
    if (status.ping_ms !== null) detail += ` · ${status.ping_ms}ms`;

    barEl.innerHTML = `<span class="svr-dot-mini on"></span><span class="svr-dot-text">在线${detail}</span>`;
  } catch (e) { /* 静默 */ }
}

// ── 表单 ──

export function showAddForm() {
  currentServerId = null;
  document.getElementById('svr-form-title').textContent = '添加服务器';
  clearForm();
  document.getElementById('svr-form').style.display = 'block';
  document.getElementById('svr-form').scrollIntoView({ behavior: 'smooth' });
}

function showEditForm(server) {
  currentServerId = server.id;
  document.getElementById('svr-form-title').textContent = '编辑服务器';
  document.getElementById('svr-name').value = server.name;
  document.getElementById('svr-address').value = server.server_address;
  document.getElementById('svr-git-url').value = server.git_url;
  document.getElementById('svr-qq').value = server.qq_group || '';
  document.getElementById('svr-desc').value = server.description || '';
  document.getElementById('svr-form').style.display = 'block';
  document.getElementById('svr-form').scrollIntoView({ behavior: 'smooth' });
}

export function cancelForm() {
  document.getElementById('svr-form').style.display = 'none';
  clearForm();
}

function clearForm() {
  document.getElementById('svr-name').value = '';
  document.getElementById('svr-address').value = '';
  document.getElementById('svr-git-url').value = '';
  document.getElementById('svr-qq').value = '';
  document.getElementById('svr-desc').value = '';
  document.getElementById('svr-form-status').classList.add('hidden');
}

export async function submitForm() {
  const name = document.getElementById('svr-name').value.trim();
  const server_address = document.getElementById('svr-address').value.trim();
  const git_url = document.getElementById('svr-git-url').value.trim();
  const qq_group = document.getElementById('svr-qq').value.trim() || null;
  const description = document.getElementById('svr-desc').value.trim() || null;

  if (!name || !server_address || !git_url) {
    showStatus('svr-form-status', 'error', '名称、服务器地址和 Git 地址为必填项');
    return;
  }

  const payload = { name, server_address, git_url, qq_group, description };
  let result;
  if (currentServerId) {
    result = await apiCall(`/api/servers/${currentServerId}`, 'PUT', payload);
  } else {
    result = await apiCall('/api/servers', 'POST', payload);
  }
  if (result.success) {
    cancelForm();
    showToast(result.message, 'success');
    await loadServers();
  } else {
    showStatus('svr-form-status', 'error', result.message);
  }
}

// ── 克隆 / 更新 ──

async function cloneServer(id) {
  showToast('正在克隆服务器文件...', 'info');
  const result = await apiCall(`/api/servers/${id}/clone`, 'POST');
  if (result.success) { showToast('克隆完成', 'success'); }
  else { showToast(result.message, 'error'); }
}

async function pullServer(id) {
  showToast('正在更新服务器文件...', 'info');
  const result = await apiCall(`/api/servers/${id}/pull`, 'POST');
  if (result.success) { showToast('更新完成', 'success'); }
  else { showToast(result.message, 'error'); }
}

// ── 删除 ──

async function deleteServer_(id, name) {
  const ok = await showModal('确认删除',
    `<p>确定要删除服务器 <b>"${esc(name)}"</b> 吗？</p>
     <p class="hint">此操作将同时删除该服务器的所有游戏文件。</p>`,
    { confirmText: '删除', danger: true, cancelText: '取消' });
  if (!ok) return;
  try {
    const response = await fetch(`/api/servers/${id}`, { method: 'DELETE' });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const result = await response.json();
    if (result.success) { showToast('已删除', 'success'); await loadServers(); }
    else { showToast(result.message, 'error'); }
  } catch (e) { showToast(`删除失败: ${e.message}`, 'error'); }
}

// ── 批量删除 ──

async function batchDeleteServers() {
  const ids = getSelectedIds();
  if (ids.length === 0) {
    showToast('请先勾选要删除的服务器', 'info');
    return;
  }
  const names = ids.map(id => cachedServers.find(s => s.id === id)?.name || id).join('、');
  const ok = await showModal('批量删除',
    `<p>确定要删除以下 ${ids.length} 个服务器吗？</p>
     <p style="color:var(--text-dim);font-size:13px;margin-top:6px">${names}</p>
     <p class="hint" style="margin-top:8px">此操作将同时删除所有游戏文件。</p>`,
    { confirmText: `删除 ${ids.length} 个`, danger: true, cancelText: '取消' });
  if (!ok) return;

  let failed = 0;
  for (const id of ids) {
    try {
      const resp = await fetch(`/api/servers/${id}`, { method: 'DELETE' });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    } catch (e) { failed++; }
  }
  showToast(failed ? `已删除 ${ids.length - failed} 个，${failed} 个失败` : `已删除 ${ids.length} 个`, failed ? 'error' : 'success');
  await loadServers();
}

// ── 导入 / 导出 ──

export async function importServers() {
  const input = document.createElement('input');
  input.type = 'file'; input.accept = '.json';
  input.onchange = async () => {
    const file = input.files[0]; if (!file) return;
    const text = await file.text();
    const result = await apiCall('/api/servers/import', 'POST', { data: text });
    if (result.success) { showToast(result.message, 'success'); await loadServers(); }
    else { showToast(result.message, 'error'); }
  };
  input.click();
}

export async function exportServers() {
  const selected = getSelectedIds();
  if (selected.length === 0) {
    const ok = await showModal('导出全部？',
      '<p>未选中任何服务器。</p><p>是否导出全部服务器？</p>',
      { confirmText: '导出全部' });
    if (!ok) return;
  }
  const servers = selected.length > 0
    ? cachedServers.filter(s => selected.includes(s.id))
    : cachedServers;
  const json = JSON.stringify(servers, null, 2);
  const blob = new Blob([json], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url; a.download = 'lcfs_servers.json'; a.click();
  URL.revokeObjectURL(url);
  showToast(`已导出 ${servers.length} 个服务器`, 'success');
}

// ── 事件委托 ──

export function init() {
  document.getElementById('svr-add-btn').addEventListener('click', showAddForm);
  document.getElementById('svr-form-cancel').addEventListener('click', cancelForm);
  document.getElementById('svr-form-submit').addEventListener('click', submitForm);
  document.getElementById('svr-select-all').addEventListener('change', e => toggleAll(e.target.checked));
  document.getElementById('svr-batch-delete').addEventListener('click', batchDeleteServers);

  const list = document.getElementById('servers-list');
  list.addEventListener('click', async (e) => {
    // 折叠/展开
    const toggle = e.target.closest('[data-action="toggle"]');
    if (toggle) { toggleServer(toggle.dataset.id); return; }

    // 操作按钮
    const btn = e.target.closest('button[data-action]');
    if (!btn) return;
    const id = btn.dataset.id;
    if (btn.dataset.action === 'edit') {
      const s = cachedServers.find(x => x.id === id);
      if (s) showEditForm(s);
    } else if (btn.dataset.action === 'delete') {
      await deleteServer_(id, btn.dataset.name);
    } else if (btn.dataset.action === 'clone') {
      await cloneServer(id);
    } else if (btn.dataset.action === 'pull') {
      await pullServer(id);
    }
  });
}

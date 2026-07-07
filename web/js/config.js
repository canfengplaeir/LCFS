// 配置模块：读取/保存配置 + 系统信息展示
import { apiCall } from './api.js';
import { showStatus, formatSize } from './ui.js';

export async function loadConfig() {
  const result = await apiCall('/api/config');
  document.getElementById('max-memory').value = result.max_memory;
  document.getElementById('min-memory').value = result.min_memory;
  document.getElementById('repo-url').value = result.git_repo_url;
  document.getElementById('config-java-path').value = result.java_path ? result.java_path.replace(/\\/g, '/') : '';
}

export async function loadSystemInfo() {
  const result = await apiCall('/api/launch/system');
  document.getElementById('java-version').textContent = result.java_version || '未找到';
  document.getElementById('java-path').textContent = result.java_path || '未找到';
  document.getElementById('os-name').textContent = `${result.os_name} ${result.os_version}`;
  document.getElementById('available-memory').textContent = formatSize(result.available_memory);
}

export async function saveConfig() {
  const result = await apiCall('/api/config', 'POST', {
    max_memory: document.getElementById('max-memory').value,
    min_memory: document.getElementById('min-memory').value,
    git_repo_url: document.getElementById('repo-url').value,
    java_path: document.getElementById('config-java-path').value || null,
  });

  if (result.success) showStatus('config-status', 'success', '配置已保存');
  else showStatus('config-status', 'error', result.message);
}

export function init() {
  document.getElementById('save-config-btn').addEventListener('click', saveConfig);
}

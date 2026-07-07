// 下载模块：下载 / 取消 / 进度监听 / 状态检查
import { state } from './state.js';
import { apiCall } from './api.js';
import { showStatus } from './ui.js';

export async function downloadGame() {
  const repoUrl = document.getElementById('repo-url').value.trim();
  const downloadBtn = document.getElementById('download-btn');
  const cancelBtn = document.getElementById('cancel-download-btn');
  const progressBar = document.getElementById('download-progress');
  const statusText = document.getElementById('download-status-text');

  downloadBtn.disabled = true;
  downloadBtn.textContent = '下载中...';
  cancelBtn.classList.remove('hidden');
  progressBar.style.width = '0%';
  progressBar.classList.add('animate');
  statusText.textContent = '';

  startProgressListener();

  const result = await apiCall('/api/download', 'POST', { repo_url: repoUrl || null });

  downloadBtn.disabled = false;
  downloadBtn.textContent = '下载 / 更新';
  cancelBtn.classList.add('hidden');
  progressBar.classList.remove('animate');

  if (result.success) {
    showStatus('download-status', 'success', result.message);
    if (result.repo_info) {
      showStatus('download-status', 'success',
        `${result.message} - ${result.repo_info.branch} @ ${result.repo_info.commit.substring(0, 7)}`);
    }
    progressBar.style.width = '100%';
  } else {
    showStatus('download-status', 'error', result.message);
    progressBar.style.width = '0%';
  }

  if (state.progressSource) {
    state.progressSource.close();
    state.progressSource = null;
  }
}

export async function cancelDownload() {
  await apiCall('/api/download/cancel', 'POST');
  const cancelBtn = document.getElementById('cancel-download-btn');
  const downloadBtn = document.getElementById('download-btn');
  cancelBtn.classList.add('hidden');
  downloadBtn.disabled = false;
  downloadBtn.textContent = '下载 / 更新';
  showStatus('download-status', 'info', '下载已取消');
}

export function startProgressListener() {
  if (state.progressSource) state.progressSource.close();
  state.progressSource = new EventSource('/api/download/progress');

  state.progressSource.onmessage = function (event) {
    try {
      const progress = JSON.parse(event.data);
      const progressBar = document.getElementById('download-progress');
      const statusText = document.getElementById('download-status-text');
      if (progress.total > 0) {
        const percent = (progress.downloaded / progress.total) * 100;
        progressBar.style.width = percent + '%';
      }
      if (progress.status) statusText.textContent = progress.status;
    } catch (e) {
      console.error('Progress parse error:', e);
    }
  };

  state.progressSource.onerror = function () {
    if (state.progressSource) {
      state.progressSource.close();
      state.progressSource = null;
    }
  };
}

export async function checkStatus() {
  const result = await apiCall('/api/download/status');
  if (result.success) {
    showStatus('download-status', 'success',
      `${result.message} - ${result.repo_info.branch} @ ${result.repo_info.commit.substring(0, 7)}`);
  } else {
    showStatus('download-status', 'error', result.message);
  }
}

export function init() {
  document.getElementById('download-btn').addEventListener('click', downloadGame);
  document.getElementById('cancel-download-btn').addEventListener('click', cancelDownload);
  document.getElementById('check-status-btn').addEventListener('click', checkStatus);
  window.addEventListener('beforeunload', () => {
    if (state.progressSource) state.progressSource.close();
  });
}

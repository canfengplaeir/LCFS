// 日志模块：拉取并渲染游戏日志；监听视图切换事件自动刷新
import { apiCall } from './api.js';

export async function refreshLogs() {
  const result = await apiCall('/api/launch/logs');
  const logDiv = document.getElementById('game-log');
  logDiv.innerHTML = '';

  if (result && result.length > 0) {
    result.forEach(line => {
      const div = document.createElement('div');
      div.className = 'log-line';
      if (line.includes('[ERR]') || line.includes('ERROR') || line.includes('error')) {
        div.classList.add('error');
      } else if (line.includes('WARN') || line.includes('warn')) {
        div.classList.add('warn');
      } else if (line.includes('INFO') || line.includes('info')) {
        div.classList.add('info');
      } else if (line.includes('SUCCESS') || line.includes('success')) {
        div.classList.add('success');
      }
      div.textContent = line;
      logDiv.appendChild(div);
    });
    logDiv.scrollTop = logDiv.scrollHeight;
  } else {
    logDiv.innerHTML = '<div class="log-line" style="color: #6b7280;">暂无日志</div>';
  }
}

export function init() {
  document.getElementById('refresh-logs-btn').addEventListener('click', refreshLogs);
  document.addEventListener('viewchange', (e) => {
    if (e.detail.view === 'logs') refreshLogs();
  });
}

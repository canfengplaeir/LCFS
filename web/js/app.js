// 应用入口：装配各模块、初始化、编排登录后主界面
import { state, loginTypes } from './state.js';
import { switchView, initNav, fillAvatar, initModal } from './ui.js';
import * as auth from './auth.js';
import * as servers from './servers.js';
import * as launch from './launch.js';
import * as logs from './logs.js';
import * as config from './config.js';

async function showMain() {
  const u = state.currentUser;
  if (!u) return;

  document.getElementById('login-section').classList.add('hidden');
  document.getElementById('main-section').classList.remove('hidden');

  document.getElementById('user-name').textContent = u.name;
  document.getElementById('user-type').textContent = loginTypes[u.login_type] || '未知';
  document.getElementById('side-name').textContent = u.name;
  document.getElementById('side-type').textContent = loginTypes[u.login_type] || '未知';

  fillAvatar(document.getElementById('avatar'), u, 58);
  fillAvatar(document.getElementById('side-avatar'), u, 34);

  switchView('account');
  config.loadConfig();
  config.loadSystemInfo();
  logs.refreshLogs();
  await auth.loadSavedUsers();   // 等待加载完成，确保列表渲染完毕
}

function init() {
  auth.init();
  servers.init();
  launch.init();
  logs.init();
  config.init();
  initNav();

  auth.setLoginType(state.loginType);
  auth.loadLoginSavedUsers();
  initModal();
  document.addEventListener('authenticated', showMain);

  // 尝试恢复登录态（刷新页面时跳过登录界面）
  auth.tryAutoLogin();

  // 进入服务器视图时刷新列表
  document.addEventListener('viewchange', (e) => {
    if (e.detail.view === 'servers') {
      servers.loadServers();
    }
  });

  // 导入 / 导出
  document.getElementById('svr-import-trigger').addEventListener('click', () => {
    document.getElementById('server-import-file').click();
  });
  document.getElementById('server-import-file').addEventListener('change', (e) => {
    const file = e.target.files[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = async () => {
      const result = await (await fetch('/api/servers/import', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ data: reader.result }),
      })).json();
      if (result.success) {
        import('./ui.js').then(ui => ui.showToast(result.message, 'success'));
        servers.loadServers();
      } else {
        import('./ui.js').then(ui => ui.showToast(result.message, 'error'));
      }
      e.target.value = '';
    };
    reader.readAsText(file);
  });
  document.getElementById('svr-export-btn').addEventListener('click', servers.exportServers);
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', init);
} else {
  init();
}

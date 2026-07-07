// 全局共享状态（单一数据源，避免各模块互相直接依赖）
export const state = {
  currentUser: null,
  loginType: 'offline',
  progressSource: null,
};

export const loginTypes = {
  Offline: '离线登录',
  ThirdParty: '第三方登录',
};

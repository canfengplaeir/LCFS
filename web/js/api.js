// 统一的 API 客户端：所有模块共用，屏蔽请求细节
export async function apiCall(url, method = 'GET', data = null) {
  const options = {
    method,
    headers: { 'Content-Type': 'application/json' },
  };
  if (data) options.body = JSON.stringify(data);

  const resp = await fetch(url, options);
  return resp.json();
}

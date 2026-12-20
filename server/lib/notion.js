// Notion OAuth 토큰 교환/갱신 공통 코드. 시크릿은 환경변수에서만 읽고, 아무것도 저장하거나 기록하지 않는다.
const TOKEN_URL = 'https://api.notion.com/v1/oauth/token';
const VERSION = '2025-09-03';

// 앱이 받아도 되는 필드만 돌려준다.
const KEEP = ['access_token', 'refresh_token', 'bot_id', 'workspace_id', 'workspace_name', 'expires_in'];

function env() {
  const { NOTION_CLIENT_ID: id, NOTION_CLIENT_SECRET: secret, NOTION_REDIRECT_URI: redirect } = process.env;
  if (!id || !secret || !redirect) return null;
  return { id, secret, redirect };
}

function send(res, status, body) {
  res.status(status).setHeader('Cache-Control', 'no-store');
  res.json(body);
}

function bodyOf(req) {
  const b = req.body;
  if (b && typeof b === 'object') return b;
  try { const o = JSON.parse(b || '{}'); return o && typeof o === 'object' ? o : {}; } catch { return {}; }
}

// Notion 토큰 엔드포인트를 부르고, 결과를 정리해 돌려준다.
async function callNotion(res, payload) {
  const e = env();
  if (!e) return send(res, 500, { error: 'server_not_configured' });
  let r;
  try {
    r = await fetch(TOKEN_URL, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Notion-Version': VERSION,
        Authorization: 'Basic ' + Buffer.from(`${e.id}:${e.secret}`).toString('base64'),
      },
      body: JSON.stringify(payload(e)),
    });
  } catch {
    return send(res, 502, { error: 'notion_unreachable' });
  }
  const j = await r.json().catch(() => ({}));
  if (!r.ok) {
    // 내용은 로그에 남기지 않고, 오류 종류만 앱에 알린다.
    return send(res, r.status === 400 || r.status === 401 ? 400 : 502, { error: typeof j.error === 'string' ? j.error : 'notion_error' });
  }
  const out = {};
  for (const k of KEEP) if (j[k] !== undefined) out[k] = j[k];
  if (!out.access_token) return send(res, 502, { error: 'notion_error' });
  return send(res, 200, out);
}

module.exports = { env, send, bodyOf, callNotion };

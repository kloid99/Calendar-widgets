// 외부 연결 없이 함수 동작을 확인한다: node test/run.js
const assert = require('assert');
process.env.NOTION_CLIENT_ID = 'cid';
process.env.NOTION_CLIENT_SECRET = 'csecret';
process.env.NOTION_REDIRECT_URI = 'https://example.test/api/notion/callback';
const callback = require('../api/notion/callback');
const token = require('../api/notion/token');
const refresh = require('../api/notion/refresh');

function mk(method, extra = {}) {
  const r = { method, ...extra };
  const out = { headers: {} };
  const res = {
    status(c) { out.status = c; return res; },
    setHeader(k, v) { out.headers[k] = v; return res; },
    json(b) { out.body = b; return res; },
    send(b) { out.body = b; return res; },
    redirect(c, u) { out.status = c; out.location = u; return res; },
    end() { return res; },
  };
  return { req: r, res, out };
}

(async () => {
  const good = '5123.abcdefghijklmnopqrstuv';
  // 콜백: 정상
  let t = mk('GET', { query: { code: 'c1', state: good } });
  callback(t.req, t.res);
  assert.equal(t.out.status, 302);
  assert.ok(t.out.location.startsWith('http://127.0.0.1:5123/?'), t.out.location);
  assert.ok(t.out.location.includes('code=c1') && t.out.location.includes('state=' + encodeURIComponent(good)));
  // 콜백: 거부됨
  t = mk('GET', { query: { error: 'access_denied', state: good } });
  callback(t.req, t.res);
  assert.ok(t.out.location.includes('error=access_denied'));
  // 콜백: 잘못된 state (다른 호스트로 넘기려는 시도 포함)
  for (const s of ['', 'evil.com/x', '80.abcdefghijklmnopqrstuv', '99999.abcdefghijklmnopqrstuv', '5123.short', '5123@evil.com.abcdefghijklmnopqrstuv']) {
    t = mk('GET', { query: { code: 'c', state: s } });
    callback(t.req, t.res);
    assert.equal(t.out.status, 400, 'state ' + s);
  }
  t = mk('POST', { query: {} }); callback(t.req, t.res); assert.equal(t.out.status, 405);

  // 토큰 교환
  let seen;
  global.fetch = async (url, init) => {
    seen = { url, init };
    return { ok: true, status: 200, json: async () => ({ access_token: 'a', refresh_token: 'r', bot_id: 'b', workspace_name: 'w', owner: { secret: 'x' }, other: 1 }) };
  };
  t = mk('POST', { body: { code: 'abc', redirect_uri: 'https://evil.test' } });
  await token(t.req, t.res);
  assert.equal(t.out.status, 200);
  assert.deepEqual(t.out.body, { access_token: 'a', refresh_token: 'r', bot_id: 'b', workspace_name: 'w' });
  assert.equal(seen.url, 'https://api.notion.com/v1/oauth/token');
  assert.equal(seen.init.headers.Authorization, 'Basic ' + Buffer.from('cid:csecret').toString('base64'));
  const sent = JSON.parse(seen.init.body);
  assert.equal(sent.redirect_uri, 'https://example.test/api/notion/callback'); // 앱이 보낸 값을 쓰지 않는다
  assert.equal(sent.grant_type, 'authorization_code');
  // 갱신
  t = mk('POST', { body: { refresh_token: 'rr' } });
  await refresh(t.req, t.res);
  assert.equal(JSON.parse(seen.init.body).grant_type, 'refresh_token');
  assert.equal(t.out.status, 200);
  // 입력 검증
  t = mk('POST', { body: {} }); await token(t.req, t.res); assert.equal(t.out.status, 400);
  t = mk('POST', { body: { code: 5 } }); await token(t.req, t.res); assert.equal(t.out.status, 400);
  t = mk('POST', { body: {} }); await refresh(t.req, t.res); assert.equal(t.out.status, 400);
  t = mk('GET', {}); await token(t.req, t.res); assert.equal(t.out.status, 405);
  // Notion 거절
  global.fetch = async () => ({ ok: false, status: 400, json: async () => ({ error: 'invalid_grant', secretish: 'zzz' }) });
  t = mk('POST', { body: { code: 'abc' } }); await token(t.req, t.res);
  assert.equal(t.out.status, 400); assert.deepEqual(t.out.body, { error: 'invalid_grant' });
  // 연결 실패
  global.fetch = async () => { throw new Error('x'); };
  t = mk('POST', { body: { code: 'abc' } }); await token(t.req, t.res); assert.equal(t.out.status, 502);
  // 설정 누락
  delete process.env.NOTION_CLIENT_SECRET;
  t = mk('POST', { body: { code: 'abc' } }); await token(t.req, t.res); assert.equal(t.out.status, 500);
  console.log('server tests ok');
})().catch((e) => { console.error(e); process.exit(1); });

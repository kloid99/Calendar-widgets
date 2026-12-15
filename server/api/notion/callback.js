// 노션 승인이 끝나면 브라우저가 여기로 돌아온다. 코드를 교환하지 않고, 사용자 PC의 앱(임시 주소)으로 넘겨 주기만 한다.
// state 형식: "<포트>.<난수>" (앱이 만든다). 포트가 127.0.0.1 임시 포트가 아니면 거절한다.
const STATE = /^(\d{4,5})\.[A-Za-z0-9_-]{16,64}$/;

module.exports = (req, res) => {
  if (req.method !== 'GET') return res.status(405).end();
  const q = req.query || {};
  const state = typeof q.state === 'string' ? q.state : '';
  const m = STATE.exec(state);
  const port = m ? Number(m[1]) : 0;
  if (!m || port < 1024 || port > 65535) {
    return res.status(400).setHeader('Content-Type', 'text/plain; charset=utf-8').send('잘못된 요청이에요. 앱에서 다시 로그인해 주세요.');
  }
  const p = new URLSearchParams({ state });
  if (typeof q.code === 'string' && q.code) p.set('code', q.code);
  else p.set('error', typeof q.error === 'string' && q.error ? q.error.slice(0, 40) : 'unknown');
  res.setHeader('Cache-Control', 'no-store');
  res.setHeader('Referrer-Policy', 'no-referrer');
  res.redirect(302, `http://127.0.0.1:${port}/?${p}`);
};

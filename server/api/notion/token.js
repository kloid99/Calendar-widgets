// 앱이 받은 일회용 코드를 Notion 토큰으로 바꿔 준다. 서버에는 아무것도 남기지 않는다.
const { send, bodyOf, callNotion } = require('../../lib/notion');

module.exports = async (req, res) => {
  if (req.method !== 'POST') return res.status(405).end();
  const { code } = bodyOf(req);
  if (typeof code !== 'string' || !code || code.length > 200) return send(res, 400, { error: 'bad_request' });
  // redirect_uri는 앱이 정하게 두지 않고 서버 설정값만 쓴다.
  return callNotion(res, (e) => ({ grant_type: 'authorization_code', code, redirect_uri: e.redirect }));
};

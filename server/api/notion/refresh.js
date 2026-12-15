// 만료된 액세스 토큰을 갱신 토큰으로 새로 받는다. (Notion은 갱신할 때 새 갱신 토큰도 준다. 앱이 새 값을 저장해야 한다.)
const { send, bodyOf, callNotion } = require('../../lib/notion');

module.exports = async (req, res) => {
  if (req.method !== 'POST') return res.status(405).end();
  const { refresh_token: rt } = bodyOf(req);
  if (typeof rt !== 'string' || !rt || rt.length > 500) return send(res, 400, { error: 'bad_request' });
  return callNotion(res, () => ({ grant_type: 'refresh_token', refresh_token: rt }));
};

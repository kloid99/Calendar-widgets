// 화면 코드의 입력 검증 함수 시험: node test/ui.js
// ui/app.js 는 DOM 에 묶여 있어 통째로 불러오지 않고, 필요한 선언만 잘라 실행한다.
const assert = require('assert');
const fs = require('fs');
const path = require('path');
const src = fs.readFileSync(path.join(__dirname, '..', 'ui', 'app.js'), 'utf8');
const grab = re => { const m = src.match(re); assert(m, 'app.js 에서 찾지 못함: ' + re); return m[0]; };
const code = [
  grab(/^const esc=.*$/m),
  grab(/^const okItem=.*$/m),
  grab(/^const okMarks=.*$/m),
  grab(/^function parseMarks\(t\)\{[\s\S]*?return u\.length[^\n]*\}/m),
].join('\n');
const { esc, okItem, okMarks, parseMarks } = new Function(code + '\nreturn {esc,okItem,okMarks,parseMarks}')();

assert.strictEqual(esc('<img src=x onerror="a(\'b\')">&'), '&lt;img src=x onerror=&quot;a(&#39;b&#39;)&quot;&gt;&amp;');
assert.strictEqual(esc(null), '');

const item = { id: 'a', days: [0, 6], s: 540, e: 600 };
assert(okItem(item));
for (const bad of [null, { ...item, id: 1 }, { ...item, days: [] }, { ...item, days: [7] }, { ...item, s: '540' }, { ...item, e: 540 }, { ...item, e: 1441 }])
  assert(!okItem(bad), JSON.stringify(bad));

assert(okMarks([0, 60]));
for (const bad of [null, [0], [60, 0], [0, 0], [0, 1441], [0, 1.5]]) assert(!okMarks(bad), JSON.stringify(bad));

assert.deepStrictEqual(parseMarks('9, 13:30 7시'), [420, 540, 810]);
for (const bad of ['', '9', '25, 26', '9, 10:99', '<b>, 9']) assert.strictEqual(parseMarks(bad), null, bad);

console.log('ui tests ok');

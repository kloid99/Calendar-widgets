// 릴리스에 올릴 latest.json(자동 업데이트가 읽는 파일)을 만든다.
// 사용: node scripts/make-latest-json.js <태그 예: v1.1.0>
// 빌드 결과(tauri/target/release/bundle/nsis)의 설치 파일과 .sig 서명 파일을 읽는다.
const fs = require('fs');
const path = require('path');

const tag = process.argv[2];
if (!/^v\d+\.\d+\.\d+/.test(tag || '')) {
  console.error('태그를 v1.2.3 형식으로 넘겨 주세요.');
  process.exit(1);
}
const conf = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'tauri', 'tauri.conf.json'), 'utf8'));
if (tag !== 'v' + conf.version) {
  console.error(`태그(${tag})와 tauri.conf.json의 버전(${conf.version})이 달라요. 버전을 먼저 맞춰 주세요.`);
  process.exit(1);
}
const dir = path.join(__dirname, '..', 'tauri', 'target', 'release', 'bundle', 'nsis');
const exe = fs.readdirSync(dir).find((f) => f.includes('_' + conf.version + '_') && f.endsWith('-setup.exe'));
if (!exe || !fs.existsSync(path.join(dir, exe + '.sig'))) {
  console.error('설치 파일 또는 서명 파일(.sig)이 없어요. 서명 키를 넣고 업데이트용 설정으로 빌드했는지 확인해 주세요.');
  process.exit(1);
}
const signature = fs.readFileSync(path.join(dir, exe + '.sig'), 'utf8').trim();
// 파일 이름의 공백은 GitHub 릴리스에서 점으로 바뀌어 주소가 어긋나므로, 공백 없는 이름으로 바꿔 올린다.
const assetName = `CalendarWidget_${conf.version}_x64-setup.exe`;
if (exe !== assetName) fs.renameSync(path.join(dir, exe), path.join(dir, assetName));
const latest = {
  version: conf.version,
  notes: process.env.RELEASE_NOTES || '',
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature,
      url: `https://github.com/kloid99/Calendar-widgets/releases/download/${tag}/${assetName}`,
    },
  },
};
fs.writeFileSync(path.join(dir, 'latest.json'), JSON.stringify(latest, null, 2));
console.log('latest.json →', path.join(dir, 'latest.json'));

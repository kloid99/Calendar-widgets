# Calendar Widget

Notion 데이터베이스 일정과 Google 캘린더 일정을 한 달 달력으로 바탕화면에 띄워 두는 Windows 위젯이에요.
[Tauri](https://tauri.app)로 만들어서 설치 파일이 작고, Windows 10/11에 이미 들어 있는 WebView2를 써서 따로 깔 런타임이 없어요.

## 기능

- Notion 데이터베이스(예: 하루 계획표 > 오늘 할 일)와 Google 캘린더 일정을 한 화면에 표시
- 날짜 칸을 눌러 그날 할 일 바로 추가, 일정 눌러 수정·삭제
- 설정에서 캘린더별로 보이기·숨기기
- 할 일 완료 체크 (Notion): 날짜를 눌러 나오는 목록의 체크 칸, 일정 수정 창, 또는 일정 오른쪽 클릭
- 일정 검색(돋보기 버튼, `Ctrl+F`): 앞뒤 1년의 제목·장소·메모
- 반복 일정 만들기(매일·매주·2주·매월·매년): Google은 반복 일정으로, Notion은 반복 기능이 없어 하나씩 따로 생성
- 일정을 끌어서 다른 날짜로 옮기기 (반복·읽기 전용 일정 제외)
- 일정 알림: 시간이 있는 일정을 시작 전에 Windows 알림으로 (설정에서 시점 선택, 위젯이 켜져 있을 때)
- 테마(팔레트 아이콘): 디자인 기본 / Fluent 글래스 / Notion 미니멀 / 글래스+미니멀, 시스템·라이트·다크
- 투명도 30~100%, 12시간/24시간 표시
- 마우스 휠로 달 이동, 5분마다 자동 새로고침 (새로고침 시각은 월 제목 옆)
- 창 위치: 바탕화면에 고정(다른 창 뒤에 깔림) / 보통 창 / 항상 위
- Windows 시작할 때 자동 실행, 트레이 아이콘, 단축키 `Alt+Shift+C`
- 창 위치·크기 기억

## 설치

1. [Releases](https://github.com/kloid99/Calendar-widgets/releases)에서 `Calendar Widget_x.y.z_x64-setup.exe`를 받아 실행해요.
   (릴리스가 아직 없으면 [Actions](https://github.com/kloid99/Calendar-widgets/actions)의 최신 빌드에서 `CalendarWidget-windows` 아티팩트를 받아도 돼요.)
2. 서명되지 않은 앱이라 SmartScreen 경고가 뜰 수 있어요. **추가 정보 → 실행**을 눌러 주세요.
3. 처음 실행하면 **캘린더 연결** 창이 떠요. 아래 방법으로 Notion이나 Google을 연결해 주세요.

창 위쪽(월 제목 줄)을 끌어서 옮기고, 가장자리를 끌어서 크기를 바꿀 수 있어요.
`Alt+F4`로 창을 숨길 수 있고, 완전히 끄려면 트레이 아이콘 → **종료**를 눌러요.

## Notion 연결

Notion 공식 API를 써요. 각자 자기 워크스페이스에서 **내부 통합 토큰**을 만들어 넣으면 돼요.

1. <https://www.notion.so/profile/integrations> 에서 **새 통합**을 만들어요.
   - 유형: **내부(Internal)**
   - 기능: **콘텐츠 읽기, 콘텐츠 업데이트, 콘텐츠 삽입**을 켜요.
2. 만든 통합의 **내부 통합 시크릿**(`ntn_…`)을 복사해요.
3. 달력에 보여 줄 데이터베이스 페이지(예: 하루 계획표 안의 "오늘 할 일")를 열고
   오른쪽 위 **⋯ → 연결(Connections)** 에서 방금 만든 통합을 추가해요.
   상위 페이지(하루 계획표)에 추가하면 그 아래 데이터베이스가 모두 공유돼요.
4. 위젯의 **설정 → 캘린더 연결 설정**에서 토큰을 붙여 넣고 **연결**을 눌러요.
5. 찾은 데이터베이스 목록에서 보여 줄 것을 고르고, 날짜 속성이 여러 개면 일정 날짜로 쓸 속성을 골라요.

데이터베이스의 페이지 하나가 일정 하나예요. 제목 속성이 일정 이름, 고른 날짜 속성이 일정 기간이 돼요.
장소와 메모는 데이터베이스에 텍스트 속성 `장소`(또는 `위치`, `Location`), `메모`(또는 `설명`, `Notes`)가 있을 때만 입력 칸이 나오고 그 속성에 저장돼요.
완료 체크는 데이터베이스에 체크박스 속성 `완료`(또는 `Done`)나 상태 속성이 있을 때 나와요. 둘 다 있으면 어느 한쪽만 완료여도 끝난 일로 보고, 위젯에서 바꿀 때는 둘 다 맞춰요.
속성을 새로 만들었으면 **데이터베이스 다시 불러오기**를 눌러 주세요.
위젯에서 일정을 추가하면 그 데이터베이스에 페이지가 생기고, 삭제하면 페이지가 휴지통으로 가요.

## Google 캘린더 연결

Google은 앱마다 OAuth 클라이언트가 필요해서, 처음 한 번 Google Cloud 콘솔에서 만들어 줘야 해요. (무료)

1. <https://console.cloud.google.com/> 에서 프로젝트를 하나 만들어요.
2. **API 및 서비스 → 라이브러리**에서 **Google Calendar API**를 찾아 **사용**을 눌러요.
3. **API 및 서비스 → OAuth 동의 화면(Google 인증 플랫폼)** 을 설정해요.
   - 사용자 유형: **외부**, 앱 이름·이메일만 넣으면 돼요.
   - **테스트 사용자**에 내 Google 계정을 추가해요.
4. **사용자 인증 정보 → 사용자 인증 정보 만들기 → OAuth 클라이언트 ID**
   - 애플리케이션 유형: **데스크톱 앱**
5. 만든 클라이언트의 **클라이언트 ID**와 **클라이언트 보안 비밀**을 위젯의 **캘린더 연결 설정**에 넣고 **Google로 로그인**을 눌러요.
6. 브라우저에서 로그인하고 권한을 허용하면 위젯으로 돌아와요.

> **7일마다 다시 로그인해야 한다면:** OAuth 동의 화면이 "테스트" 상태면 Google이 로그인을 7일 뒤 만료시켜요.
> 동의 화면에서 **앱 게시(프로덕션으로 푸시)** 를 누르면 만료되지 않아요. 개인용이면 Google 심사 없이도 쓸 수 있고,
> 로그인할 때 "확인되지 않은 앱" 경고가 뜨면 **고급 → (앱 이름)으로 이동**을 누르면 돼요.

위젯이 요청하는 권한은 캘린더 목록 읽기(`calendar.calendarlist.readonly`)와 일정 읽기·쓰기(`calendar.events`)뿐이에요.

## 자동 업데이트와 릴리스

앱이 켜지고 조금 뒤, 그리고 6시간마다 GitHub 릴리스에 새 버전이 있는지 확인해요. 있으면 머리글에 내려받기 아이콘이 생기고, 누르면 받아서 설치한 뒤 다시 시작해요. 업데이트 파일은 서명을 확인한 뒤에만 설치돼요. (개발 창에서는 확인하지 않아요.)

새 버전 내는 방법 (저장소 관리자용):

1. 처음 한 번: 서명 키를 만들고(`npx tauri signer generate -w 키파일 -p ""`), 공개 키(`.pub`)를 `tauri/tauri.conf.json`의 `plugins.updater.pubkey`에 넣어요. 비밀 키는 저장소에 올리지 않고, GitHub 저장소의 Settings → Secrets and variables → Actions에 `TAURI_SIGNING_PRIVATE_KEY`(키 파일 내용 전체)로 등록해요. 비밀 키를 잃어버리면 이미 설치한 사용자에게 업데이트를 보낼 수 없어요.
2. `tauri/tauri.conf.json`, `tauri/Cargo.toml`, `package.json`의 버전을 같은 숫자로 올려요.
3. 커밋 후 태그를 푸시해요. 예: `git tag v1.1.0` → `git push origin v1.1.0`.
4. GitHub Actions가 서명해서 빌드하고, 설치 파일과 `latest.json`을 릴리스에 올려요.

내 PC에서 서명해 빌드하려면 `TAURI_SIGNING_PRIVATE_KEY`에 키 파일 경로를 넣고 `npm run release`를 실행해요. 그냥 `npm run build`는 서명 없이 설치 파일만 만들어요.

## "계정으로 로그인" 설정 (운영자용)

앱에 "Google로 로그인" / "Notion으로 로그인" 버튼이 동작하려면, 빌드할 때 아래 값이 들어가야 해요. 없으면 그 버튼은 숨겨지고 "고급 설정"의 직접 입력 방식만 써요. 사용자가 고급 설정에 넣은 값이 있으면 그 값이 우선이에요.

| 값 | 어디서 | 설명 |
| --- | --- | --- |
| `NCW_GOOGLE_CLIENT_ID`, `NCW_GOOGLE_CLIENT_SECRET` | GitHub Secrets | Google Cloud의 "데스크톱 앱" OAuth 클라이언트. 데스크톱 앱용 시크릿은 구글 기준으로 비밀이 아니지만 저장소에는 넣지 않아요. |
| `NCW_NOTION_CLIENT_ID` | GitHub Secrets | Notion 공개 통합의 클라이언트 ID (공개되는 값). 시크릿은 서버에만 둬요. |
| `NCW_AUTH_BASE` | GitHub Variables | 중계 서버 주소. 예: `https://내도메인` (끝에 `/` 없이, `https://`만 허용) |

태그 릴리스 빌드(`v*`)에만 이 값들이 들어가요. 내 PC에서 빌드할 때는 같은 이름의 환경변수를 설정하고 `npm run release`를 실행하세요. 중계 서버는 [`server/`](server/README.md)를 Vercel에 배포해요.

## 저장 위치와 보안

- 설정: `%APPDATA%\io.github.kloid99.calendarwidget\config.json`
- 토큰(Notion 토큰, Google 갱신 토큰, 클라이언트 보안 비밀): 같은 폴더의 `secrets.bin`.
  Windows DPAPI로 암호화돼서 이 PC의 내 Windows 계정에서만 풀 수 있어요.
- 토큰은 화면(웹뷰) 쪽으로 넘어가지 않고, Notion·Google 호출은 모두 앱 본체(Rust)에서 해요.
- 저장소에는 어떤 토큰이나 클라이언트 비밀도 들어 있지 않아요.

연결을 끊으려면 **캘린더 연결 설정 → 연결 해제**를 누르세요. Google은 토큰 폐기까지 같이 해요.

## 직접 빌드하기

필요한 것:

- [Node.js](https://nodejs.org) 20 이상
- [Rust](https://rustup.rs) (stable)
- Visual Studio C++ Build Tools ("C++를 사용한 데스크톱 개발" 워크로드)

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

```powershell
npm ci
npm run dev      # 개발 모드로 실행
npm run build    # 설치 파일 만들기 → tauri/target/release/bundle/nsis/
```

아이콘을 바꾸려면 `scripts/make-icon.js`를 고친 뒤 `npm run icons`를 실행해요.

`main`에 푸시하거나 PR을 열면 GitHub Actions가 Windows 설치 파일을 빌드해요.
`v1.0.0` 같은 태그를 푸시하면 그 릴리스에 설치 파일이 붙어요.

## 폴더 구조

```
ui/                 화면 (index.html, app.js)
tauri/src/
  lib.rs            앱 시작, 트레이, 단축키, 화면에서 부르는 명령
  notion.rs         Notion API 연동
  google.rs         Google Calendar API + OAuth 로그인
  oauth.rs          로그인 공통 (내장 값, 임시 로컬 주소로 코드 받기)
  desk.rs           바탕화면 고정 / 항상 위 / 보통 창
  state.rs          설정·토큰 저장 (DPAPI 암호화)
server/             Notion 로그인 중계 함수 (Vercel)
scripts/            아이콘 생성 스크립트, 릴리스 도구
```

## 라이선스

MIT

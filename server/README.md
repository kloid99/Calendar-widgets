# 로그인 중계 서버 (Vercel)

Notion 로그인은 토큰을 받을 때 클라이언트 시크릿이 필요해서, 시크릿을 앱에 넣지 않으려고 이 작은 서버를 둡니다.
서버는 아무것도 저장하거나 기록하지 않고, 코드를 토큰으로 바꾸거나 갱신해 앱에 돌려주기만 합니다.

| 주소 | 하는 일 |
| --- | --- |
| `GET /api/notion/callback` | Notion 승인이 끝난 브라우저를 사용자 PC의 앱(`127.0.0.1:임시포트`)으로 넘깁니다. `state`가 `포트.난수` 형식이 아니면 거절합니다. |
| `POST /api/notion/token` | `{code}` → Notion 토큰 교환. 리디렉션 주소는 서버 설정값만 씁니다. |
| `POST /api/notion/refresh` | `{refresh_token}` → 새 액세스·갱신 토큰 (갱신하면 이전 갱신 토큰은 못 씁니다). |

## 배포 (운영자)
1. Vercel에서 이 저장소를 가져오고 **Root Directory를 `server`** 로 지정합니다.
2. 환경변수 3개를 넣습니다. **저장소나 채팅에 올리지 마세요.**
   - `NOTION_CLIENT_ID`, `NOTION_CLIENT_SECRET`: Notion 공개 통합의 값
   - `NOTION_REDIRECT_URI`: `https://내도메인/api/notion/callback` (Notion 통합의 리디렉션 주소와 똑같이)
3. 도메인을 연결합니다. 앱에는 이 도메인이 `NCW_AUTH_BASE`로 들어갑니다.

## 시험
`npm test` (외부 연결 없이 실행합니다.)

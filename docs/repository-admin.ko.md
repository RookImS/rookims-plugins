# 저장소 관리 안내

[English](repository-admin.md) | **한국어**

이 저장소의 자동 리뷰, 의존성 업데이트, GitHub 설정을 관리하는 사람을 위한 안내다. 플러그인을 고치고 배포하는 방법은 [개발 안내](development.ko.md)에 있다.

## 자동으로 실행되는 것
| 이름 | 언제 | 하는 일 |
|---|---|---|
| `claude-pr-review` | PR의 Draft를 해제하거나, Draft가 아닌 PR을 열거나 커밋을 올릴 때 | PR마다 처음 한 번 [`REVIEW.ko.md`](../REVIEW.ko.md)의 기준으로 리뷰한다. 이미 리뷰한 PR에서는 바로 성공으로 끝난다 |
| `claude-mention` | 저장소 소유자가 댓글에 `@claude`를 쓸 때 | 질문에 답하거나 다시 리뷰한다 |
| Dependabot 버전 업데이트 | 매달 1일 | 새 버전이 나온 의존성을 올리는 PR을 연다 |
| Dependabot 보안 업데이트 | 의존성에서 취약점이 알려질 때 | 고친 버전으로 올리는 PR을 연다 |

`claude-pr-review`는 [`claude-code-review.yml`](../.github/workflows/claude-code-review.yml), `claude-mention`은 [`claude-mention.yml`](../.github/workflows/claude-mention.yml), 버전 업데이트는 [`dependabot.yml`](../.github/dependabot.yml)이 정한다. 보안 업데이트는 저장소 설정으로 켠다. 두 워크플로는 한 파일로 합치지 않는다. 합치면 코드 줄에 댓글이 달릴 때마다 건너뛴 `claude-pr-review` 검사가 생겨, 리뷰가 끝나기 전에 필수 검사를 통과한 것으로 보일 수 있다.

## Claude 리뷰
### 쓰는 법
- PR을 Draft로 열어 두고, 리뷰받을 준비가 되면 Draft를 해제한다. 요약 댓글이 달리면 리뷰가 끝난 것이다.
- 리뷰한 뒤에 올린 커밋은 자동으로 다시 리뷰하지 않는다. 필요하면 `@claude review`라고 댓글을 단다.
- Claude는 코드를 읽기만 하고 테스트를 실행하지 않는다. 개발 안내의 '검사'에 있는 검사는 PR을 올리는 사람이 따로 실행한다.

### 준비
1. [Claude GitHub 앱](https://github.com/apps/claude)을 이 저장소에 설치한다. 댓글을 다는 권한이 이 앱에서 온다.
2. `claude setup-token`으로 구독 OAuth 토큰을 만들어 `CLAUDE_CODE_OAUTH_TOKEN`이라는 이름의 시크릿으로 등록한다. Dependabot이 시작한 실행은 Actions 시크릿을 읽지 못하므로 Dependabot 시크릿에도 같은 이름으로 등록한다.

   ```
   gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo RookImS/rookims-plugins
   gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo RookImS/rookims-plugins --app dependabot
   ```

3. 워크플로가 `main`에 들어간 뒤, 다른 PR에서 요약 댓글이 달리는지 확인한다. 확인한 다음에 `claude-pr-review`를 필수 상태 검사로 지정한다('GitHub 설정'). 인증이 되지 않는 상태에서 지정하면 모든 PR의 병합이 막힌다.

리뷰는 토큰을 만든 사람의 구독 사용량을 쓴다.

### 알아 둘 동작
- **리뷰 워크플로를 바꾸는 PR은 자동으로 리뷰되지 않는다.** Claude 앱은 실행되는 워크플로 파일이 `main`의 것과 같을 때만 토큰을 내준다. PR에서 워크플로를 고쳐 앱의 권한을 쓰지 못하게 하려는 것이다. `claude-code-review.yml`을 바꾸는 PR에서는 `claude-pr-review`가 실패하므로, 사람이 리뷰하고 필수 검사를 우회해 병합한다.
- **포크에서 온 PR은 건너뛴다.** 포크의 실행은 시크릿을 받지 못하고, 리뷰에 쓰는 액션(`claude-code-action`)도 포크의 PR을 처리하지 않는다. `@claude`로 불러도 답하지 않는다.
- **건너뛴 작업은 필수 검사를 통과한 것으로 친다.** 포크에서 온 PR과 Dependabot의 액션 업데이트 PR은 Claude 리뷰 없이 병합할 수 있으므로 사람이 직접 리뷰한다.
- **실행 로그는 공개된다.** 액션의 `show_full_output`을 켜면 Claude가 읽은 내용이 모두 로그에 남으므로 켜지 않는다.

## 의존성 업데이트
- 버전 업데이트는 나온 지 7일 이상 지난 버전만 받는다. 마이너와 패치는 한 PR로 묶고, 메이저는 의존성마다 따로 연다.
- 액션 업데이트 PR은 리뷰 워크플로 파일을 바꾸므로 Claude가 리뷰하지 못한다. 릴리스 노트와 바뀐 SHA를 사람이 확인하고 병합한다. 병합한 뒤에는 다음 PR에서 리뷰가 달리는지 본다.
- 그 밖의 의존성 업데이트 PR은 Claude가 `REVIEW.ko.md`의 '의존성 업데이트 PR'에 따라 리뷰한다. 병합하기 전에 개발 안내의 '검사'에 있는 검사를 실행한다.
- 고칠 코드가 있으면 Dependabot 브랜치에 커밋하지 않고, 업데이트와 수정을 함께 담은 PR을 새로 연다. Dependabot 브랜치에 커밋하면 Dependabot이 그 PR을 더 갱신하지 않는다.
- 커밋 SHA로 고정한 액션에는 취약점 알림이 오지 않는다. 그래서 매달 오는 버전 업데이트를 미루지 않는다.
- 패키지 관리 파일이 있는 플러그인을 더하면 `dependabot.yml`에 그 디렉터리의 항목을 더한다.

## GitHub 설정
공개 저장소에서는 누구나 포크해 PR을 열고 댓글을 달 수 있고, 플러그인을 설치한 컴퓨터에서는 이 저장소의 코드가 실행된다. 그래서 설정은 외부인이 워크플로를 실행하지 못하게 하고, 배포되는 브랜치를 함부로 바꿀 수 없게 하는 데 맞춘다.

| 위치(Settings 아래) | 설정 | 이유 |
|---|---|---|
| Actions → General | GitHub의 액션과 `anthropics/claude-code-action@*`, `oven-sh/setup-bun@*`만 허용한다 | 검토하지 않은 액션이 실행되지 않는다. `setup-bun`은 `claude-code-action`이 안에서 쓴다 |
| Actions → General | 액션을 전체 커밋 SHA로 고정하게 한다 | 태그는 다른 커밋으로 옮겨질 수 있다 |
| Actions → General | 외부 기여자의 포크 PR은 모두 승인을 받아야 워크플로가 실행되게 한다 | 기본값에서는 전에 기여한 적이 있는 사람의 PR이면 워크플로가 승인 없이 실행된다 |
| Actions → General | 워크플로 토큰의 기본 권한은 읽기로 두고, PR 승인은 허용하지 않는다 | 필요한 쓰기 권한은 작업마다 따로 적는다 |
| Advanced Security | Dependabot 알림과 보안 업데이트를 켠다 | 취약점이 알려지면 고치는 PR이 온다 |
| Advanced Security | 비공개 취약점 신고를 켠다 | 찾은 사람이 공개 이슈 대신 비공개로 알릴 수 있다 |
| Advanced Security | 시크릿 스캔과 push 보호를 켜 둔다 | 비밀값이 든 커밋이 올라가지 않게 막는다 |
| Rules → Rulesets, `main` | PR로만 바꾸고, 병합 방식은 squash와 rebase만 허용한다. 댓글 대화를 모두 해결해야 병합할 수 있게 하고, `claude-pr-review`를 필수 상태 검사로 지정한다. 강제 push와 삭제를 막고, 관리자에게는 PR에서만 우회를 허용한다 | 리뷰가 끝나기 전에 병합하거나 지적을 놓치지 않게 한다. 우회는 워크플로를 바꾸는 PR에 쓴다 |
| Rules → Rulesets, `release` | 강제 push와 삭제를 막는다 | 설치한 사람이 받는 브랜치라 이력이 바뀌면 안 된다 |
| General | 병합한 브랜치를 자동으로 삭제한다 | 끝난 작업 브랜치가 쌓이지 않는다 |

병합 방식은 저장소 전체 설정이 아니라 `main`의 규칙에서 제한한다. `main`을 `release`에 병합할 때는 병합 커밋을 쓸 수 있어야 하기 때문이다.

## 문제 해결
| 증상 | 확인할 것 |
|---|---|
| `claude-pr-review`가 `Claude 리뷰 없음`으로 실패한다 | 리뷰 단계의 로그에 `Skipping action due to workflow validation`이 있으면 PR이 워크플로를 바꾼 것이다('알아 둘 동작'). 없으면 토큰이 만료되었는지, 사용 한도나 턴 수(`--max-turns`)를 넘었는지 본다 |
| 리뷰 단계가 앱 토큰을 받지 못해 실패한다 | Claude 앱이 이 저장소에 설치되어 있는지 |
| Dependabot PR에서만 인증이 실패한다 | Dependabot 시크릿에도 토큰을 등록했는지 |
| `@claude`에 답이 없다 | 소유자의 계정으로 단 댓글인지, 포크에서 온 PR인지, 코드 줄에 단 댓글이면 PR이 `claude-mention.yml`을 바꿨는지 |

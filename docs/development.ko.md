# 개발 안내

[English](development.md) | **한국어**

이 저장소의 플러그인을 고치고, 더하고, 배포하는 사람을 위한 안내다. 플러그인을 설치해 쓰는 방법은 [저장소 README](../README.ko.md)에 있다.

## 브랜치와 버전
| 브랜치 | 쓰임 |
|---|---|
| `main` | 개발. 고친 것을 개발하는 컴퓨터에서 바로 써 본다 |
| `release` | 배포. 다른 컴퓨터와 다른 사람은 이 브랜치를 등록한다 |
| 작업 브랜치 | 변경 하나. `main`에서 따고, PR로 `main`에 넣는다 |

배포를 `release`로 따로 두는 것은 `main`에서 고치는 중인 변경이 설치한 곳에 퍼지지 않게 하려는 것이다.

- `main`에서 써 보고 문제가 없으면 `release`에 병합하고, 바뀐 플러그인의 `.claude-plugin/plugin.json`에서 `version`을 높인다. 얼마나 높일지는 그 플러그인에 걸린 커밋의 종류('커밋 메시지')로 정한다. 호환되지 않는 변경이 있으면 주 버전, `feat`가 있으면 부 버전, 그 밖에는 수 버전을 올린다.
- 설치한 곳은 `version`이 높아졌을 때만 새 내용을 받는다. 내용을 바꾸고 `version`을 그대로 두면 갱신해도 "already at the latest version"으로 끝난다.
- `version`은 `release`에 처음 병합할 때 적는다. `version`이 없으면 git 커밋이 버전이 되어, `main`에서는 커밋할 때마다 새 버전이 된다.
- 버전은 `plugin.json` 한 곳에만 적는다. `marketplace.json`의 플러그인 항목에 적은 `version`은 설치할 때 무시되고, 두 값이 다르면 검사가 경고한다.

## 변경을 넣는 법
`main`과 `release`에는 직접 커밋하지 않는다. 변경은 `main`에서 딴 작업 브랜치에서 하고, PR로 `main`에 넣는다.

- PR 하나에는 한 단위의 일을 담는다. 그 안의 커밋은 그 일의 단계로서 하나씩 되돌릴 수 있고, 각각 '검사'를 통과해야 한다. 리뷰에 답해 고친 것은 기존 커밋을 고치지 않고 새 커밋으로 더한다.
- PR 제목은 커밋 제목처럼 '커밋 메시지'를 따라 영어로 쓰고, 설명은 주로 한국어로 쓰되 영어로 써도 된다. 설명에는 배경, 무엇을 왜 바꾸는지, 리뷰어가 볼 곳, 확인한 방법을 적는다. 브랜치가 다루지 않은 것은 리뷰어가 이 브랜치에서 찾을 만한 것일 때만 적고, 이 브랜치가 건드리지 않는 후속 계획이나 이 저장소만 보는 사람이 알 수 없는 맥락은 넣지 않는다.
- PR은 Draft로 열고, 리뷰받을 준비가 되면 Draft를 해제한다. 그러면 Claude가 한 번 리뷰한다. 기준은 [리뷰 지침](../REVIEW.ko.md)에, 리뷰를 쓰고 설정하는 방법은 [저장소 관리 안내](repository-admin.ko.md)에 있다.
- 브랜치의 커밋이 하나면 rebase로, 여럿이면 squash로 병합한다. squash 커밋의 제목은 PR 제목 뒤에 `(#번호)`를 붙이고, 본문은 '커밋 메시지'를 따른다.
- `main`을 `release`에 병합하는 것은 배포라 '브랜치와 버전'을 따른다.
- 작업 브랜치에서 고친 것도 '고치면서 써 보기'의 로컬 등록으로 바로 써 볼 수 있다. 로컬 디렉터리는 지금 체크아웃한 브랜치를 읽는다.

## 커밋 메시지
커밋 제목은 Conventional Commits 형식 `종류(범위): 설명`으로 쓴다. 제목만 보고 무엇이 어디서 바뀌었는지 알 수 있고, `release`에 올릴 때 버전을 얼마나 높일지 정하는 근거가 된다. 메시지는 영어로 쓴다.

| 종류 | 쓰는 경우 |
|---|---|
| `feat` | 쓰는 사람이 알아챌 새 기능이나 동작 |
| `fix` | 잘못된 동작을 바로잡음 |
| `docs` | 문서나 주석만 바뀜 |
| `refactor` | 동작은 그대로 두고 구조만 바꿈 |
| `test` | 테스트만 바뀜 |
| `chore` | 그 밖의 정리. 설정, 라이선스, 메타데이터 등 |

범위는 변경이 걸린 곳을 좁혀 적는다.

- 한 플러그인 안의 변경이면 플러그인 이름을 쓴다. 예: `fix(relations-check): …`
- 그 플러그인의 구성 요소 하나에만 걸리면 플러그인 이름 뒤에 `/`와 구성 요소를 붙인다. 구성 요소는 플러그인을 쓰는 사람이 구별하는 단위로 부르고, 훅은 `hooks`, 명령줄 도구는 `cli`, 템플릿은 `templates`, 스킬은 그 스킬의 이름으로 쓴다. 예: `feat(relations-check/hooks): …`, `fix(relations-check/cli): …`
- 여러 플러그인이나 저장소 전체(마켓플레이스 목록, 저장소 문서, 라이선스)에 걸리면 범위를 쓰지 않는다. 예: `docs: …`, `chore: …`

설명과 본문은 아래를 따른다.

- 설명은 소문자로 시작하는 명령형으로, 마침표 없이 쓴다. 제목 전체는 72자 안에 둔다.
- 본문은 제목 뒤 빈 줄 하나 다음에 쓴다. 왜 바꿨는지를 먼저, 무엇을 바꿨는지를 그 뒤에 적고, 한 줄은 72자 안에서 줄을 바꾼다.
- 이 저장소만 보는 사람이 알 수 없는 맥락(대화 내용, 다른 저장소의 작업 이름 등)은 넣지 않는다.
- 호환되지 않는 변경은 제목의 `:` 바로 앞에 `!`를 붙이고(예: `feat(relations-check)!: …`, `feat!: …`), 본문 끝에 `BREAKING CHANGE:`로 무엇이 깨지는지 적는다.

## 고치면서 써 보기
저장소를 clone한 디렉터리를 마켓플레이스로 등록한다. 로컬 디렉터리는 복사되지 않고 그 자리에서 읽히므로, 파일을 고친 뒤 세션에서 `/reload-plugins`를 하면 바로 반영된다.

```
claude plugin marketplace add <저장소 경로>
claude plugin install relations-check@rookims-plugins
```

- 마켓플레이스는 이름 하나에 출처 하나만 등록된다. 같은 이름을 다른 출처로 다시 등록하면 그 이름이 새 출처를 가리키고, 설치된 플러그인도 새 출처에서 갱신된다. 개발하는 컴퓨터에서 배포본을 확인하려면 `RookImS/rookims-plugins#release`로 다시 등록하고, 개발로 돌아올 때 저장소 경로로 다시 등록한다.
- 설치하지 않고 한 세션만 써 보려면 `claude --plugin-dir plugins/<플러그인>`으로 시작한다. 같은 이름의 플러그인이 설치되어 켜져 있으면 한쪽의 훅만 등록되므로, 이때는 `claude plugin disable <플러그인>@rookims-plugins`로 설치본을 끈다.
- 훅 스크립트의 경로가 바뀌는 브랜치로 바꾸면, `/reload-plugins`를 하기 전까지 그 세션의 훅이 옛 경로를 불러 셸 명령이 막힌다.

## 플러그인을 더할 때
플러그인 하나는 목적 하나를 갖는다. 새 기능을 기존 플러그인에 넣을지 새 플러그인으로 둘지는 아래 기준으로 정한다.
- 늘 함께 켜고 끄는 기능, 같은 코드나 자료를 쓰는 기능, 버전을 함께 올리는 기능은 한 플러그인에 둔다.
- 훅은 플러그인을 켠 모든 세션에서 실행되므로, 훅이 있는 기능은 작은 플러그인으로 따로 둔다.
- 켠 플러그인의 스킬 설명은 매 세션 컨텍스트에 들어가므로, 함께 쓰지 않는 스킬을 한 플러그인에 모으지 않는다.

새 플러그인은 `plugins/<이름>/`에 두고, `.claude-plugin/marketplace.json`의 `plugins`에 항목을 더하고, 저장소 루트 README(`README.ko.md`와 그 번역 `README.md`)의 '들어 있는 플러그인' 표에도 한 줄 더한다. 항목의 `name`이 설치 이름(`<name>@rookims-plugins`)이 되므로, 플러그인 `plugin.json`의 `name`과 같게 두고 한 번 배포한 뒤에는 바꾸지 않는다. 바꾸면 이미 설치한 곳에서 플러그인을 불러오지 못한다. 플러그인의 README에는 그 플러그인을 설치하는 한 줄(`/plugin install <플러그인> --marketplace RookImS/rookims-plugins#release`)을 둔다. 저장소 README와 겹치지만 `claude plugin validate`가 그 줄을 찾고, 없으면 경고한다.

## 문서 언어
문서는 쓰고 검토하는 사람의 언어인 한국어본(`*.ko.md`)이 원본이고, 같은 이름에서 `.ko`를 뺀 파일이 그 영어 번역이다. 영어본은 GitHub이 기본으로 보여 주는 문서다.

- 영어본 첫머리의 주석이 원본을 가리키고, 두 본이 다르면 한국어본을 따른다. 문서를 고칠 때는 한국어본을 먼저 고치고, 바뀐 항목만 같은 작업에서 영어본에 다시 번역한다. 그 밖의 항목은 표현을 그대로 둔다.
- 스킬은 `SKILL.ko.md`가 원본이고 `SKILL.md`가 그 번역이다. 기계가 읽는 frontmatter는 `SKILL.md`에만 있다. `SKILL.guide.ko.md`는 한국어 설명 문서라 번역본이 없다.
- 관계 파일과 `docs/REFERENCES.md`는 번역본을 두지 않는다.

## 구조
| 경로 | 담는 것 |
|---|---|
| `.claude-plugin/marketplace.json` | 마켓플레이스 이름, 소유자, 플러그인 목록 |
| `plugins/<플러그인>/` | 플러그인 하나. 쓰는 법은 그 안의 README에 있다 |
| `REVIEW.md` | Claude가 PR을 리뷰할 때 따르는 지침 |
| `.github/` | Claude 리뷰 워크플로와 Dependabot 설정. 관리하는 방법은 [저장소 관리 안내](repository-admin.ko.md)에 있다 |
| `docs/relations.json` | 한 플러그인 안에서 끝나지 않는 파일 사이의 관계. `relations-check`가 읽는다 |
| `docs/REFERENCES.md` | 위 관계를 표로 보여 주는 색인. `docs/relations.json`에서 만든다 |
| `plugins/<플러그인>/docs/relations.json` | 그 플러그인 안의 파일 사이의 관계 |

관계를 어느 관계 파일에 적을지는 관계가 걸친 범위로 정한다. 묶인 두 파일이 모두 한 플러그인 안에 있으면 그 플러그인의 관계 파일에, 그 밖의 관계는 `docs/relations.json`에 적는다. 그러면 플러그인을 고치는 사람은 대개 그 플러그인의 관계만 보면 되고, 플러그인을 옮기거나 지우면 관계도 함께 옮겨지거나 없어진다. `relations-check`는 고친 파일의 위쪽에 있는 관계 파일을 모두 읽으므로, 나눠 적어도 빠지는 관계가 없다.

플러그인 안의 구조는 플러그인마다 정한다. 다만 훅 진입점(`hooks.json`이 실행하는 스크립트)은 `hooks.json`과 함께 그 플러그인의 `hooks/`에 둔다. 훅 설정과 훅으로 실행되는 파일이 한곳에 모여, 어느 파일이 훅으로 실행되는지 디렉터리만 보고 알 수 있다.

## 검사
`release`에 병합하기 전에 마켓플레이스와 바뀐 플러그인의 형식, Python 코드의 타입, 바뀐 Rust 코드를 검사하고, 바뀐 플러그인의 테스트를 실행한다.

```
claude plugin validate .
claude plugin validate plugins/<플러그인>
pyright
```

- 타입 검사는 저장소 루트에서 `pyright`로 하고, 설정 파일 `pyrightconfig.json`은 가장 엄격한 `strict` 단계로 검사하게 한다. 훅은 실패해도 아무것도 하지 않고 끝날 뿐 작업을 막지 않아서, 플러그인을 쓰는 동안에는 타입 오류가 있어도 잘 드러나지 않는다. 그래서 실행하기 전에 타입 검사로 잡는다. `pyright`는 npm 패키지라 `npm install -g pyright`로 설치한다.
- 확장자가 없는 Python 파일(`bin/` 아래 명령줄 도구 등)은 pyright가 스스로 찾지 못한다. 그런 파일을 더하면 `pyrightconfig.json`의 `include`에 경로를 적는다.
- Rust 코드는 `Cargo.toml`이 있는 디렉터리에서 `cargo fmt --check`와 `cargo clippy --all-targets -- -D warnings`로 검사한다. 어떤 검사를 켰는지는 `Cargo.toml`의 `[lints]`에 있다. Rust는 [rustup](https://rustup.rs)으로 설치한다.

| 플러그인 | 테스트 |
|---|---|
| `relations-check` | `plugins/relations-check`에서 `python3 -m unittest discover -s tests`를 실행한다. 지원하는 가장 낮은 버전인 Python 3.9로도 실행해 하한을 확인한다 |
| `boundary-check` | `plugins/boundary-check/checker`에서 `cargo test`를 실행한다. 인터페이스 파일(`_interface.toml`)을 고쳤으면 먼저 `cargo run -- --project .. record --write`로 구조 기록(`_structure.toml`)을 다시 만든다. 훅과 `boundary-check` 명령을 확인하려면 같은 곳에서 `cargo build --release`로 검사기를 빌드한 뒤, `plugins/boundary-check`에서 `python3 -m unittest discover -s hooks`와 `python3 -m unittest discover -s tests`를 실행한다. 이 둘은 지원하는 가장 낮은 버전인 Python 3.9로도 실행해 하한을 확인한다. 규칙 문서, 기준 문서와 한 항목씩 대조하는 일도 반드시 거치며, 방법은 [플러그인의 개발 안내](../plugins/boundary-check/docs/development.ko.md)에 있다 |

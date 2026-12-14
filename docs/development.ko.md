# 개발 안내

[English](development.md) | **한국어**

이 저장소의 플러그인을 고치고, 더하고, 배포하는 사람을 위한 안내다. 플러그인을 설치해 쓰는 방법은 [저장소 README](../README.ko.md)에 있다.

## 브랜치와 버전
| 브랜치 | 쓰임 |
|---|---|
| `main` | 개발. 고친 것을 개발하는 컴퓨터에서 바로 써 본다 |
| `release` | 배포. 다른 컴퓨터와 다른 사람은 이 브랜치를 등록한다 |

배포를 `release`로 따로 두는 것은 `main`에서 고치는 중인 변경이 설치한 곳에 퍼지지 않게 하려는 것이다.

- `main`에서 써 보고 문제가 없으면 `release`에 병합하고, 바뀐 플러그인의 `.claude-plugin/plugin.json`에서 `version`을 높인다. 얼마나 높일지는 그 플러그인에 걸린 커밋의 종류('커밋 메시지')로 정한다. 호환되지 않는 변경이 있으면 주 버전, `feat`가 있으면 부 버전, 그 밖에는 수 버전을 올린다.
- 설치한 곳은 `version`이 높아졌을 때만 새 내용을 받는다. 내용을 바꾸고 `version`을 그대로 두면 갱신해도 "already at the latest version"으로 끝난다.
- `version`은 `release`에 처음 병합할 때 적는다. `version`이 없으면 git 커밋이 버전이 되어, `main`에서는 커밋할 때마다 새 버전이 된다.
- 버전은 `plugin.json` 한 곳에만 적는다. `marketplace.json`의 플러그인 항목에 적은 `version`은 설치할 때 무시되고, 두 값이 다르면 검사가 경고한다.

## 커밋 메시지
커밋 제목은 Conventional Commits 형식 `종류(범위): 설명`으로 쓴다. 제목만 보고 무엇이 어디서 바뀌었는지 알 수 있고, `release`에 올릴 때 버전을 얼마나 높일지 정하는 근거가 된다. 메시지는 영어로 쓴다.

| 종류 | 쓰는 경우 |
|---|---|
| `feat` | 쓰는 사람이 알아챌 새 기능이나 동작 |
| `fix` | 잘못된 동작을 바로잡음 |
| `docs` | 문서나 주석만 바뀜 |
| `refactor` | 동작은 그대로 두고 구조만 바꿈 |
| `test` | 시험만 바뀜 |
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

## 플러그인을 더할 때
플러그인 하나는 목적 하나를 갖는다. 새 기능을 기존 플러그인에 넣을지 새 플러그인으로 둘지는 아래 기준으로 정한다.
- 늘 함께 켜고 끄는 기능, 같은 코드나 자료를 쓰는 기능, 버전을 함께 올리는 기능은 한 플러그인에 둔다.
- 훅은 플러그인을 켠 모든 세션에서 돌므로, 훅이 있는 기능은 작은 플러그인으로 따로 둔다.
- 켠 플러그인의 스킬 설명은 매 세션 컨텍스트에 들어가므로, 함께 쓰지 않는 스킬을 한 플러그인에 모으지 않는다.

새 플러그인은 `plugins/<이름>/`에 두고, `.claude-plugin/marketplace.json`의 `plugins`에 항목을 더하고, 저장소 루트 README(`README.ko.md`와 그 번역 `README.md`)의 '들어 있는 플러그인' 표에도 한 줄 더한다. 항목의 `name`이 설치 이름(`<name>@rookims-plugins`)이 되므로, 플러그인 `plugin.json`의 `name`과 같게 두고 한 번 배포한 뒤에는 바꾸지 않는다. 바꾸면 이미 설치한 곳에서 플러그인을 불러오지 못한다. 플러그인의 README에는 그 플러그인을 설치하는 한 줄(`/plugin install <플러그인> --marketplace RookImS/rookims-plugins#release`)을 둔다. 저장소 README와 겹치지만 `claude plugin validate`가 그 줄을 찾고, 없으면 경고한다.

## 문서 언어
문서는 쓰고 검토하는 사람의 언어인 한국어본(`*.ko.md`)이 원본이고, 같은 이름에서 `.ko`를 뺀 파일이 그 영어 번역이다. 영어본은 GitHub이 기본으로 보여 주는 문서다.

- 영어본 첫머리의 주석이 원본을 가리키고, 두 본이 다르면 한국어본을 따른다. 문서를 고칠 때는 한국어본을 먼저 고치고, 바뀐 항목만 같은 작업에서 영어본에 옮긴다. 그 밖의 항목은 표현을 그대로 둔다.
- 스킬은 `SKILL.ko.md`가 원본이고 `SKILL.md`가 그 번역이다. 기계가 읽는 frontmatter는 `SKILL.md`에만 있다. `SKILL.guide.ko.md`는 한국어 설명 문서라 번역본이 없다.
- 관계 파일과 `docs/REFERENCES.md`는 번역본을 두지 않는다.

## 구조
| 경로 | 담는 것 |
|---|---|
| `.claude-plugin/marketplace.json` | 마켓플레이스 이름, 소유자, 플러그인 목록 |
| `plugins/<플러그인>/` | 플러그인 하나. 쓰는 법은 그 안의 README에 있다 |
| `docs/relations.json` | 이 저장소 파일 사이의 관계. `relations-check`가 읽는다 |
| `docs/REFERENCES.md` | 위 관계를 표로 보여 주는 색인. `relations.json`에서 만든다 |

## 검사
`release`에 병합하기 전에 마켓플레이스와 바뀐 플러그인의 형식을 검사하고, 바뀐 플러그인의 시험을 돌린다.

```
claude plugin validate .
claude plugin validate plugins/<플러그인>
```

| 플러그인 | 시험 |
|---|---|
| `relations-check` | `plugins/relations-check`에서 `python3 -m unittest discover -s tests`를 실행한다. 지원하는 가장 낮은 버전인 Python 3.9로도 실행해 하한을 확인한다 |

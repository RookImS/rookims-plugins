# rookims-plugins

[English](README.md) | **한국어**

Claude Code 플러그인을 모아 둔 마켓플레이스다. 이 저장소를 Claude Code에 마켓플레이스로 등록하면 아래 플러그인을 골라 설치할 수 있다.

## 들어 있는 플러그인
| 플러그인 | 하는 일 |
|---|---|
| [`relations-check`](plugins/relations-check/README.ko.md) | 어떤 파일을 고치면 어떤 파일을 함께 확인해야 하는지 관계 파일에 적어 두고, Claude가 확인한 뒤에 응답을 마치게 한다 |

플러그인마다 쓰는 법과 필요한 것은 각 플러그인의 README에 있다.

## 설치
아래 명령 한 줄로 마켓플레이스를 등록하고 플러그인을 설치한다. `#release`는 배포용 브랜치를 받게 한다.

```
claude plugin install relations-check --marketplace RookImS/rookims-plugins#release
```

- Claude Code 세션 안에서는 `/plugin install relations-check --marketplace RookImS/rookims-plugins#release`로 같은 일을 한다.
- 마켓플레이스를 등록한 뒤에는 플러그인을 `<플러그인>@rookims-plugins`로 가리킨다. 예: `claude plugin install relations-check@rookims-plugins`.
- 기본으로는 모든 프로젝트에서 켜진다(사용자 범위, `~/.claude/settings.json`). 한 프로젝트에서만 쓰려면 그 프로젝트에서 `--scope project`(`.claude/settings.json`, 저장소에 커밋해 함께 쓰는 설정)나 `--scope local`(`.claude/settings.local.json`, 자기만 쓰는 설정)을 붙여 설치한다.

## 갱신
공식이 아닌 마켓플레이스는 자동 갱신이 꺼져 있다. 새 버전은 마켓플레이스를 먼저 새로 받은 뒤 플러그인을 갱신해서 받는다. 마켓플레이스를 새로 받지 않으면 플러그인 갱신이 새 버전을 보지 못한다. 갱신은 Claude Code를 다시 시작하면 적용된다.

```
claude plugin marketplace update rookims-plugins
claude plugin update relations-check@rookims-plugins
```

`/plugin`의 마켓플레이스 화면에서 자동 갱신을 켤 수도 있다.

## 지우기
첫 줄은 플러그인을 지운다. 마켓플레이스 등록까지 지우려면 둘째 줄도 실행한다.

```
claude plugin uninstall relations-check@rookims-plugins
claude plugin marketplace remove rookims-plugins
```

## 개발
플러그인을 고치거나 더하는 방법은 [`docs/development.ko.md`](docs/development.ko.md)에 있다.

## 라이선스
[MIT](LICENSE)

# 참조 색인

이 저장소의 파일 사이의 관계 가운데, 검색으로 드러나지 않고 한 플러그인 안에서 끝나지 않는 것을 한눈에 보는 읽기용 색인이다. 한 플러그인 안의 관계는 그 플러그인의 `docs/relations.json`에 있다. 원본은 `docs/relations.json`이고, 아래 표는 `relations-check render --write`가 그것으로 만든다. 표를 손으로 고치지 않는다. `relations-check` 명령이 없으면 관계 파일만 고치고 표는 그대로 둔다. 표는 다음에 명령이 있는 곳에서 다시 만든다.

## 문서 ↔ 문서

<!-- relations:doc-doc -->
| From | To | Why the link exists |
| --- | --- | --- |
| `docs/REFERENCES.md` | `docs/relations.json` | Its tables are generated from this file by `relations-check render --write`. Editing the tables by hand is undone at the next render. |
<!-- /relations:doc-doc -->

## 문서 ↔ 코드

<!-- relations:doc-code -->
| From | To | Why the link exists |
| --- | --- | --- |
| `README.ko.md` '들어 있는 플러그인' | `.claude-plugin/marketplace.json` | The table lists every plugin the marketplace offers and what it does. Adding, removing or renaming an entry, or changing what a plugin does, leaves the table wrong. |
<!-- /relations:doc-code -->

## 코드 ↔ 코드

<!-- relations:code-code -->
| From | To | Why the link exists |
| --- | --- | --- |
| `.claude-plugin/marketplace.json` | `plugins/relations-check/.claude-plugin/plugin.json` | The marketplace entry's name is the install name (`plugin@marketplace`) and its source points at this plugin's directory. Keep the entry name equal to plugin.json's name: renaming the entry after a release leaves existing installs failing to load with "not found in marketplace", and moving the directory leaves the source pointing at nothing. |
<!-- /relations:code-code -->

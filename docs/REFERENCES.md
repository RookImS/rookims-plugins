# 참조 색인

이 저장소의 파일 사이의 관계 가운데 한 플러그인 안에서 끝나지 않는 것을 한눈에 보는 읽기용 색인이다. 한 플러그인 안의 관계는 그 플러그인의 `docs/relations.json`에 있다. 원본은 `docs/relations.json`이고, 아래 표는 `relations-check render --write`가 그것으로 만든다. 표를 손으로 고치지 않는다. `relations-check` 명령이 없으면 관계 파일만 고치고 표는 그대로 둔다. 표는 다음에 명령이 있는 곳에서 다시 만든다.

표의 셋째 칸에 나오는 `must`와 `both`의 뜻은 [`relations-check` README](../plugins/relations-check/README.ko.md)의 '형식'에 있다.

<!-- relations -->
| When this changes | Check this | Setting | Why |
| --- | --- | --- | --- |
| `docs/relations.json` | `docs/REFERENCES.md` | `must` | Its table is generated from this file. Until `relations-check render --write` runs again, it shows the old relations. |
| `.claude-plugin/marketplace.json` | `README.ko.md` '들어 있는 플러그인' | `must` | The table lists every plugin the marketplace offers and what it does. Adding, removing or renaming an entry, or changing what a plugin does, leaves the table wrong. |
<!-- /relations -->

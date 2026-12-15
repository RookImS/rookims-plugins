# 참조 색인

이 저장소에서 검색으로 드러나지 않는 파일 사이의 관계를 한눈에 보는 읽기용 색인이다. 원본은 `docs/relations.json`이고, 아래 표는 `relations-check render --write`가 그것으로 만든다. 표를 손으로 고치지 않는다. `relations-check` 명령이 없으면 관계 파일만 고치고 표는 그대로 둔다. 표는 다음에 명령이 있는 곳에서 다시 만든다.

## 문서 ↔ 문서

<!-- relations:doc-doc -->
| From | To | Why the link exists |
| --- | --- | --- |
| `docs/REFERENCES.md` | `docs/relations.json` | Its tables are generated from this file by `relations-check render --write`. Editing the tables by hand is undone at the next render. |
| `plugins/relations-check/skills/relations/SKILL.ko.md` '관계를 적을 때' | `plugins/relations-check/README.ko.md` '관계 파일' | The skill restates what to record and how to fill why and from_part/to_part from this section, and cites it only by a relative link. A rule or format change here leaves the skill teaching the old one. |
<!-- /relations:doc-doc -->

## 문서 ↔ 코드

<!-- relations:doc-code -->
| From | To | Why the link exists |
| --- | --- | --- |
| `plugins/relations-check/README.ko.md` '관계 파일', '읽기용 색인', '훅' | `plugins/relations-check/scripts/` | The README is the specification these scripts implement and their comments cite it by section. A format or behaviour change on one side leaves the other describing something that no longer holds. |
| `plugins/relations-check/README.ko.md` '명령' | `plugins/relations-check/bin/relations-check` | The README lists the subcommands, their output and exit codes; a changed command leaves the table wrong. |
| `README.ko.md` '들어 있는 플러그인' | `.claude-plugin/marketplace.json` | The table lists every plugin the marketplace offers and what it does. Adding, removing or renaming an entry, or changing what a plugin does, leaves the table wrong. |
| `plugins/relations-check/skills/relations/SKILL.ko.md` '경고를 받았을 때', '관계를 적을 때' | `plugins/relations-check/messages/notices.json` `not_exhaustive`, `unmatched_tail` | The hook notices tell Claude when to record a link the relations file lacks (not_exhaustive) and what to do with a relation that points at no file (unmatched_tail); both must say what the skill says about recording, fixing and removing relations. Changing the rule on one side leaves the hook and the skill telling Claude different things. |
<!-- /relations:doc-code -->

## 코드 ↔ 코드

<!-- relations:code-code -->
| From | To | Why the link exists |
| --- | --- | --- |
| `plugins/relations-check/hooks/hooks.json` | `plugins/relations-check/scripts/` | Registers post_edit.py, call_start.py, call_end.py and stop.py by path. Renaming or moving one silently disables its hook, since Claude Code does not report a missing hook script. |
| `.claude-plugin/marketplace.json` | `plugins/relations-check/.claude-plugin/plugin.json` | The marketplace entry's name is the install name (`plugin@marketplace`) and its source points at this plugin's directory. Keep the entry name equal to plugin.json's name: renaming the entry after a release leaves existing installs failing to load with "not found in marketplace", and moving the directory leaves the source pointing at nothing. |
| `plugins/relations-check/templates/relations.template.json` | `plugins/relations-check/scripts/relations.py` | The template must pass parse_config. Only the test that loads it notices when a format change leaves it invalid. |
<!-- /relations:code-code -->

"""고치기 전에 알아야 하는데 Claude가 아직 보지 못한 것을, 훅마다 언제 보여 줄지 정한다.

고치기 전에 메시지를 전할 수 있는 때는 파일을 읽은 도구가 끝난 뒤와, 고치려는 도구를 거부할 때뿐이다. PreToolUse 훅이 거부하지 않고
덧붙인 메시지는 도구의 결과와 함께, 이미 고친 뒤에 전달된다(https://code.claude.com/docs/en/hooks.md).
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import Iterable

from call_places import edited_file, text_after_edit
from hook_run import HookInput, record_directory
from notices.notices import Notices
from opened_files import opened_files, texts_of
from project_files.projects import project_of
from required_reading.reading import Reading
from required_reading.required_reading import RequiredReading
from session_work.session_work import SessionWork

PLUGIN = Path(__file__).resolve().parents[1]
# Claude Code에 들어 있는 에이전트 가운데 파일을 고치지 못하는 것. CLAUDE.md도 받지 않는다(https://code.claude.com/docs/en/sub-agents.md).
READ_ONLY_AGENTS = ("Explore", "Plan")
KEEP_THE_CONVERSATION = ("resume", "fork")  # 앞선 대화를 이어받는 SessionStart의 source. 훅이 보여 준 것도 그 대화에 남아 있다


def forget_what_was_lost(hook: HookInput) -> None:
    """앞서 보여 준 것이 대화에서 없어졌으면 다시 보여 줄 수 있게 한다.

    세션을 시작하거나 대화가 압축되면 없어지고(SessionStart), 응답하는 도중에 앞의 메시지로 되돌리면 그 뒤의 것이 없어진다(Interrupt).
    """
    begun_anew = hook.hook_event_name == "SessionStart" and hook.source not in KEEP_THE_CONVERSATION
    if begun_anew or hook.reason == "rewind":
        _required(hook).forget()


def rules_at_start(hook: HookInput) -> str:
    """세션을 시작할 때와 대화가 압축된 뒤에 보여 줄 짧은 규칙. 작업 디렉터리가 프로젝트 안일 때만 보여 준다.

    프로젝트 밖에서 시작한 세션과 하위 에이전트는, 경계의 파일을 처음 다룰 때 본다.
    """
    project = project_of(Path(hook.cwd))
    if project is None or not _may_edit(hook):
        return ""
    return Notices().rules() if _required(hook).shows_rules() else ""


def refusal(hook: HookInput, work: SessionWork) -> str:
    """도구가 파일을 고치지 못하게 할 까닭. 고쳐도 되면 빈 문자열이다."""
    file = edited_file(hook, Path(hook.cwd))
    if file is None:
        return ""
    return Notices().refusal(_required(hook).before_edit(file, text_after_edit(hook, file), work.given_up()))


def unseen_after_calls(hook: HookInput, work: SessionWork, changed: Iterable[Path], notices: Notices) -> Reading:
    """방금 끝난 도구들이 열거나 고치려 한 파일에 관해 보여 줄 것. changed는 그 도구들이 실행되는 동안 바뀐 파일이다.

    거부한 수정이 만들려던 파일도 본다. 다른 훅도 그 수정을 거부하면 Claude는 한쪽의 까닭만 받으므로, refusal의 메시지가 전해졌는지는
    도구의 결과를 보아야 안다.
    """
    if not _may_edit(hook):
        return Reading()
    cwd, calls, texts = Path(hook.cwd), hook.tool_calls, texts_of(hook.tool_calls)
    # 훅과 스킬은 이 플러그인의 문서(예: 규칙 문서)를 읽으라고 한다. 그것을 읽었다고 해서 이 플러그인을 고치려는 것은 아니다.
    read = [file for file in opened_files(calls, cwd) if PLUGIN not in Path(os.path.realpath(file)).parents]
    edited = [file for file in (edited_file(call, cwd) for call in calls) if file is not None]
    required = _required(hook)
    found = required.after_calls([*read, *edited], changed, texts, work.given_up())
    told = notices.included(found, texts)
    required.showed(told)
    return found.without(told)


def remember_shown(hook: HookInput, reading: Reading) -> None:
    """메시지에 내용이 들어간 것을 적어 두어, 다시 보여 주지 않게 한다."""
    _required(hook).showed(reading)


def _required(hook: HookInput) -> RequiredReading:
    return RequiredReading(record_directory(hook), hook.agent_id)


def _may_edit(hook: HookInput) -> bool:
    return hook.agent_type not in READ_ONLY_AGENTS

"""PreToolUse 훅: 도구가 파일을 바꾸기 전의 상태를 남긴다. 호출을 막지 않는다."""

from __future__ import annotations

from pathlib import Path

from call_places import projects_touched
from hook_run import HookInput, HookOutput, run_hook
from notices.notices import Notices
from session_work.session_work import SessionWork


def before_call(hook: HookInput, work: SessionWork) -> HookOutput:
    report = work.call_starts(hook.agent_id, projects_touched([hook], Path(hook.cwd)))
    notices = Notices()
    return HookOutput(context=notices.while_working(report), message=notices.for_user(report))


if __name__ == "__main__":
    run_hook(before_call)

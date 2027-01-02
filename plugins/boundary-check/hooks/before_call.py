"""PreToolUse 훅: 도구가 파일을 바꾸기 전의 상태를 남긴다. 고치기 전에 알아야 할 것이 남은 파일을 고치려 할 때만 호출을 막는다."""

from __future__ import annotations

from pathlib import Path

from call_places import projects_touched
from hook_run import HookInput, HookOutput, run_hook
from notices.notices import Notices
from session_work.session_work import SessionWork
from unread import refusal


def before_call(hook: HookInput, work: SessionWork) -> HookOutput:
    reason = refusal(hook, work)
    if reason:  # 실행하지 않을 호출이므로 상태를 남기지 않는다
        return HookOutput(refusal=reason)
    report = work.call_starts(hook.agent_id, projects_touched([hook], Path(hook.cwd)))
    notices = Notices()
    return HookOutput(context=notices.while_working(report), message=notices.for_user(report))


if __name__ == "__main__":
    run_hook(before_call)

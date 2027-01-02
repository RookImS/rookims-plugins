"""SessionStart 훅: 세션을 시작하거나 대화가 압축되면, 앞서 보여 준 것을 다시 보여 줄 수 있게 한다. 프로젝트 안이면 짧은 규칙을 보여 준다."""

from __future__ import annotations

from hook_run import HookInput, HookOutput, run_hook
from session_work.session_work import SessionWork
from unread import forget_what_was_lost, rules_at_start


def at_start(hook: HookInput, _: SessionWork) -> HookOutput:
    forget_what_was_lost(hook)
    return HookOutput(context=rules_at_start(hook))


if __name__ == "__main__":
    run_hook(at_start)

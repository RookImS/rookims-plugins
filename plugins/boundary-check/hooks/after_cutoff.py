"""Interrupt와 StopFailure 훅: 응답이 중단되거나 API 오류로 끝나면, 여기까지 한 일을 적어 둔다.

Claude Code는 이 두 훅의 출력을 무시하므로 아무것도 알리지 않는다.
"""

from __future__ import annotations

from hook_run import HookInput, HookOutput, run_hook
from session_work.session_work import SessionWork
from unread import forget_what_was_lost


def after_cutoff(hook: HookInput, work: SessionWork) -> HookOutput:
    forget_what_was_lost(hook)
    work.response_cut_off()
    return HookOutput()


if __name__ == "__main__":
    run_hook(after_cutoff)

"""Stop 훅: 응답을 마치기 전에 한 번 멈춰, 남은 위반을 알리고 검사기가 잘 찾지 못하는 것을 묻는다."""

from __future__ import annotations

from hook_run import HookInput, HookOutput, run_hook
from notices.notices import Notices
from session_work.session_work import SessionWork

COMMANDS = ("shell", "monitor")  # 백그라운드 작업 가운데 명령을 실행하는 것. 나머지는 에이전트처럼 도구를 부르는 것으로 본다


def before_end(hook: HookInput, work: SessionWork) -> HookOutput:
    running = {task.type in COMMANDS for task in hook.background_tasks}
    report = work.response_ends(hook.prompt_id, hook.stop_hook_active, commands_running=True in running,
                                agents_running=False in running)
    notices = Notices()
    return HookOutput(stop_reason=notices.before_finishing(report), message=notices.for_user(report))


if __name__ == "__main__":
    run_hook(before_end)

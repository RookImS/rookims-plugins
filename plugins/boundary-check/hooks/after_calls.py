"""PostToolBatch 훅: 한꺼번에 실행한 도구가 모두 끝나면, 새로 어긋난 것과 고치기 전에 알아야 할 것을 Claude에게 알린다.

도구마다 실행되는 PostToolUse에서 보면, 한 번에 여러 곳을 고칠 때 반쯤 고친 상태를 어긋났다고 알리고 검사도 그만큼 더 한다.
"""

from __future__ import annotations

import re
from pathlib import Path

from call_places import edited_file, projects_touched
from hook_run import HookInput, HookOutput, ToolCall, run_hook
from notices.notices import Notices
from session_work.session_work import SessionWork
from typed_json.typed_json import to_json
from unread import remember_shown, unseen_after_calls

# 시간이 지나거나 사용자가 메시지를 보내서 도중에 백그라운드로 넘어간 명령의 결과에 Claude Code가 적는 문장. 넘어간 것을 알 다른
# 방법은 없다. 예: "Command was moved to the background (ID: b1) so that …"(2.1.357에서 확인)
MOVED = re.compile(r"\bbackground\b.{0,40}\bID: \w")


def after_calls(hook: HookInput, work: SessionWork) -> HookOutput:
    cwd, calls = Path(hook.cwd), hook.tool_calls
    edited = [file for file in (edited_file(call, cwd) for call in calls) if file is not None]
    report = work.calls_end(hook.agent_id, edited, projects_touched(calls, cwd),
                            any(runs_in_background(call) for call in calls))
    notices = Notices()
    unseen = unseen_after_calls(hook, work, report.changed, notices)
    context = notices.while_working(report, unseen)
    remember_shown(hook, notices.included(unseen, context))
    return HookOutput(context=context, message=notices.for_user(report))


def runs_in_background(call: ToolCall) -> bool:
    """호출이 끝난 것으로 나왔지만 시작한 명령은 계속 실행되는지."""
    if call.tool_name == "Monitor" or call.tool_input.get("run_in_background") is True:
        return True
    result = call.tool_response if isinstance(call.tool_response, str) else to_json(call.tool_response)
    return "command" in call.tool_input and MOVED.search(result) is not None


if __name__ == "__main__":
    run_hook(after_calls)

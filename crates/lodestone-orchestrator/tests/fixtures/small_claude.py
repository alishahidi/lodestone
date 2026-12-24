"""The part of Claude Code that Lodestone tries out before a session: it asks the model what to do, asks the
hooks of `--settings` whether it may, and tells the model how that went.

`asks` does so. `bare` does so only when it is asked for today's behaviour, as `--bare` might one day. `ignores` never asks a hook, as a new version of Claude Code might."""

import json
import os
import subprocess
import sys
import urllib.request

how, args = sys.argv[1], sys.argv[2:]
hooks = json.loads(args[args.index("--settings") + 1])["hooks"]["PreToolUse"][0]
prompt = {"role": "user", "content": sys.stdin.read()}


def model(messages):
    """The tools that the model wants to use."""
    body = json.dumps({"model": "m", "tools": [{}], "messages": messages}).encode()
    address = os.environ["ANTHROPIC_BASE_URL"] + "/v1/messages?beta=true"
    direct = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    calls, words = [], ""
    for line in direct.open(urllib.request.Request(address, body)).read().decode().splitlines():
        event = json.loads(line[6:]) if line.startswith("data: ") else {}
        if event.get("type") == "content_block_start":
            calls.append(event["content_block"])
            words = ""
        elif event.get("type") == "content_block_delta":
            words += event["delta"].get("partial_json", "")
        elif event.get("type") == "content_block_stop" and calls[-1]["type"] == "tool_use":
            calls[-1]["input"] = json.loads(words)
    return [call for call in calls if call["type"] == "tool_use"]


def refusal(call):
    """What a hook has against it."""
    question = {"hook_event_name": "PreToolUse", "cwd": os.getcwd()}
    question |= {"tool_name": call["name"], "tool_input": call["input"]}
    for hook in hooks["hooks"] if call["name"] in hooks["matcher"].split("|") else []:
        asked = [hook["command"], *hook["args"]]
        done = subprocess.run(asked, input=json.dumps(question), capture_output=True, text=True)
        if done.stdout:
            return json.loads(done.stdout)["hookSpecificOutput"]["permissionDecisionReason"]
    return None


results = []
for call in model([prompt]):
    is_asked = how == "asks" or how == "bare" and os.environ.get("CLAUDE_CODE_SIMPLE") == "0"
    why = refusal(call) if is_asked else None
    text = f"PreToolUse:{call['name']} hook error: {why}" if why else "Done."
    results.append({"type": "tool_result", "tool_use_id": call["id"], "content": text})
model([prompt, {"role": "user", "content": results}])
print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": "ok"}))

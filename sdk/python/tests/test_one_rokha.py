"""One Rokha: rokha_ask, rokha_conversation and sessions_current against a
stub server (httpx.MockTransport). Run: pytest sdk/python/tests"""

import json

import httpx
import pytest

from rokha import RokhaClient, RokhaError, tool_json


def client_with(answer):
    calls = []

    def handler(request: httpx.Request) -> httpx.Response:
        body = json.loads(request.content) if request.content else None
        calls.append((request, body))
        return httpx.Response(200, json=answer(request, body))

    c = RokhaClient(base_url="https://rokha.ai", auth_token="jwt")
    c._http = httpx.Client(base_url=c.base_url, transport=httpx.MockTransport(handler))
    return c, calls


ASKED = {
    "reply": "Clean.",
    "session_id": "s1",
    "status": "done",
    "traces": [{"id": "t1", "url": "https://rokha.ai/run/t1", "status": "success"}],
    "window": "mcp",
}


def test_rokha_ask_sends_the_tool_call_as_the_person():
    c, calls = client_with(lambda *_: {"jsonrpc": "2.0", "id": 1, "result": {"structuredContent": ASKED}})
    assert c.rokha_ask("hunt rokha.ai", conversation="new") == ASKED
    req, body = calls[0]
    assert req.url.path == "/mcp/jsonrpc"
    assert req.headers["authorization"] == "Bearer jwt"
    assert body["params"] == {
        "name": "rokha_ask",
        "arguments": {"message": "hunt rokha.ai", "conversation": "new"},
    }


def test_rokha_conversation_reads_a_text_block():
    conv = {"session_id": "s1", "status": "working", "messages": []}
    c, calls = client_with(
        lambda *_: {"jsonrpc": "2.0", "id": 1, "result": {"content": [{"type": "text", "text": json.dumps(conv)}]}}
    )
    assert c.rokha_conversation("s1", since="2026-12-02T18:00:00Z") == conv
    assert calls[0][1]["params"]["arguments"] == {"session_id": "s1", "since": "2026-12-02T18:00:00Z"}


def test_a_refusal_raises():
    with pytest.raises(RokhaError):
        tool_json({"result": {"isError": True, "content": [{"type": "text", "text": "person_required"}]}})
    with pytest.raises(RokhaError):
        tool_json({"error": {"code": -32602, "message": "bad"}})
    with pytest.raises(RokhaError):
        tool_json({"result": {"content": [{"type": "text", "text": "not json"}]}})


def test_sessions_current_unwraps_or_is_none():
    c, calls = client_with(
        lambda *_: {"success": True, "data": {"session_id": "s9", "title": "Hunt", "updated_at": None}}
    )
    assert c.sessions_current()["session_id"] == "s9"
    assert calls[0][0].url.path == "/api/agents/rokha-agent/sessions/current"
    c, _ = client_with(lambda *_: {"success": True})
    assert c.sessions_current() == {"session_id": None, "title": None, "updated_at": None}

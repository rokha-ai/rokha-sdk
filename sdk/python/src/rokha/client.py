from __future__ import annotations
import json
from dataclasses import dataclass
from typing import Any, Literal
import httpx

from rokha.types import (
    BudgetRefusal,
    CurrentSession,
    PageStyle,
    RokhaAskResult,
    RokhaConversation,
    RunView,
    StudioAccess,
)

DEFAULT_BASE_URL = "http://localhost:3000"
DEFAULT_TIMEOUT = 30.0

SchemaCompatLevel = Literal["match", "minor-drift", "major-drift", "unreachable"]


@dataclass
class SchemaCompatReport:
    level: SchemaCompatLevel
    client: str
    server: str | None
    message: str


class RokhaError(Exception):
    def __init__(self, status: int, body: str, path: str):
        self.status = status
        self.body = body
        self.path = path
        super().__init__(f"Rokha API error {status} on {path}: {body}")

    @property
    def budget(self) -> BudgetRefusal | None:
        """A run door's 429 refusal, parsed — ``code`` says why and ``ladder``
        (on ``free_runs_spent`` / ``free_runs_ceiling``) carries the run pack's
        ``product_id`` and the Lab's ``subscribe`` call. ``None`` otherwise."""
        if self.status != 429:
            return None
        try:
            v = json.loads(self.body)
        except ValueError:
            return None
        if (
            isinstance(v, dict)
            and isinstance(v.get("code"), str)
            and isinstance(v.get("message"), str)
            and isinstance(v.get("error"), str)
        ):
            return v  # type: ignore[return-value]
        return None


def tool_json(response: Any) -> Any:
    """The JSON an MCP ``tools/call`` answer carries: ``structuredContent``
    when sent, else the first text block parsed as JSON. A JSON-RPC error or
    a result marked ``isError`` raises ``RokhaError``."""
    if not isinstance(response, dict):
        raise RokhaError(0, str(response), "/mcp/jsonrpc")
    if response.get("error"):
        raise RokhaError(0, json.dumps(response["error"]), "/mcp/jsonrpc")
    result = response.get("result") or {}
    text = next(
        (
            c.get("text")
            for c in result.get("content") or []
            if isinstance(c, dict) and c.get("type") == "text" and isinstance(c.get("text"), str)
        ),
        None,
    )
    if result.get("isError"):
        raise RokhaError(0, text or "tool refused", "/mcp/jsonrpc")
    if result.get("structuredContent") is not None:
        return result["structuredContent"]
    if text is None:
        raise RokhaError(0, "no content", "/mcp/jsonrpc")
    try:
        return json.loads(text)
    except ValueError as e:
        raise RokhaError(0, text[:200], "/mcp/jsonrpc") from e


class RokhaClient:
    SCHEMA_VERSION = "1.0.0"

    def __init__(
        self,
        base_url: str = DEFAULT_BASE_URL,
        wallet_address: str | None = None,
        wallet_chain: str | None = None,
        timeout: float = DEFAULT_TIMEOUT,
        auth_token: str | None = None,
    ):
        self.base_url = base_url.rstrip("/")
        self.wallet_address = wallet_address
        self.wallet_chain = wallet_chain
        self.auth_token = auth_token
        self._http = httpx.Client(base_url=self.base_url, timeout=timeout)

    def set_auth_token(self, jwt: str | None) -> None:
        self.auth_token = jwt

    def _headers(self) -> dict[str, str]:
        h: dict[str, str] = {}
        if self.wallet_address:
            h["x-wallet-address"] = self.wallet_address
        if self.wallet_chain:
            h["x-wallet-chain"] = self.wallet_chain
        if self.auth_token:
            h["Authorization"] = f"Bearer {self.auth_token}"
        return h

    def _request(self, method: str, path: str, **kwargs: Any) -> Any:
        headers = {**self._headers(), **kwargs.pop("headers", {})}
        res = self._http.request(method, path, headers=headers, **kwargs)
        if res.status_code >= 400:
            raise RokhaError(res.status_code, res.text, path)
        if res.headers.get("content-type", "").startswith("application/json"):
            return res.json()
        return res.text

    def get(self, path: str, **params: Any) -> Any:
        return self._request("GET", path, params=params or None)

    def post(self, path: str, body: Any = None) -> Any:
        return self._request("POST", path, json=body)

    def put(self, path: str, body: Any = None) -> Any:
        return self._request("PUT", path, json=body)

    def delete(self, path: str) -> None:
        self._request("DELETE", path)

    def health(self) -> dict[str, Any]:
        return self.get("/health")

    def get_skill_md(self, provider: str, slug: str) -> dict[str, Any]:
        """Ingest a registry listing's real SKILL.md (schema 4.6.0).

        Fetched from its source registry, parsed, and classified
        server-side. ``classification`` answers "can a model execute this
        faithfully?" — ``prompt`` yes; ``scripted``/``mcp`` need a runtime.
        No auth to read a public listing; a PRIVATE listing answers 404 to
        anyone but its owner (the same 404 as a missing one) — call
        ``set_auth_token`` first to read your own.
        """
        return self.get("/api/marketplace/registry/skill-md", provider=provider, slug=slug)

    def check_schema_compat(self) -> SchemaCompatReport:
        """Verify the live Erebus schema version matches this SDK's expected version.

        Returns a report; the SDK does not raise on drift — caller decides.
        """
        client = self.SCHEMA_VERSION
        try:
            res = self.get("/api/schema/version")
            server = res["version"]
        except Exception:
            return SchemaCompatReport(
                level="unreachable",
                client=client,
                server=None,
                message=f"Could not fetch {self.base_url}/api/schema/version",
            )
        if server == client:
            return SchemaCompatReport(level="match", client=client, server=server, message="OK")
        if server.split(".")[0] != client.split(".")[0]:
            return SchemaCompatReport(
                level="major-drift",
                client=client,
                server=server,
                message=f"Incompatible: server {server}, SDK {client}. Upgrade rokha-sdk.",
            )
        return SchemaCompatReport(
            level="minor-drift",
            client=client,
            server=server,
            message=f"Server {server}, SDK {client}. Forward-compatible; some endpoints may be new.",
        )

    # --- CLI device flow (ro login) ---

    def cli_auth_start(self, scope: str = "cli", client: str | None = None) -> dict[str, Any]:
        body: dict[str, Any] = {"scope": scope}
        if client:
            body["client"] = client
        return self.post("/api/auth/cli/start", body)

    def cli_auth_poll(self, device_code: str) -> dict[str, Any]:
        return self.post("/api/auth/cli/poll", {"device_code": device_code})

    def cli_auth_authorize(self, user_code: str) -> dict[str, Any]:
        """Requires `set_auth_token(jwt)` for an existing user session."""
        return self.post("/api/auth/cli/authorize", {"user_code": user_code})

    # --- LLM proxy (the caller's own key; the Lab) ---

    def llm_proxy(self, body: dict[str, Any]) -> dict[str, Any]:
        """Forward an Anthropic /v1/messages request through Rokha.

        Body and response mirror Anthropic's shape verbatim. The caller's
        Bearer JWT is sent automatically (set via `set_auth_token`). Your
        own Anthropic key is used (add one in Profile → Keys) and the door
        needs the Lab — otherwise 402 `studio_required` / `no_llm_key`.
        """
        return self.post("/api/v1/llm/proxy", body)

    # --- Wallet sign-in (headless: a keypair is the only prerequisite) ---

    def wallet_challenge(
        self, wallet_address: str, wallet_type: str = "phantom", chain: str | None = None
    ) -> dict[str, Any]:
        """``POST /api/wallets/challenge`` → ``{challenge_id, message, wallet_address}``.

        Sign ``message`` with the wallet key (Ed25519 on Solana, EIP-191 on
        EVM); the challenge is one-use and short-lived.
        """
        body: dict[str, Any] = {"wallet_address": wallet_address, "wallet_type": wallet_type}
        if chain:
            body["chain"] = chain
        return self.post("/api/wallets/challenge", body)

    def wallet_verify(self, wallet_address: str, challenge_id: str, signature: str) -> dict[str, Any]:
        """``POST /api/wallets/verify`` → ``{session_token}``: a Bearer JWT for
        24 hours. Pass it to ``set_auth_token``; a fresh sign-in revokes the
        token before it.
        """
        return self.post(
            "/api/wallets/verify",
            {"wallet_address": wallet_address, "challenge_id": challenge_id, "signature": signature},
        )

    # --- Agents ---

    def agent_chat(self, agent: str, message: str, **kwargs: Any) -> dict[str, Any]:
        """Chat with Rokha (``rokha-agent``) or a named agent.

        A priced agent is hired or bought, not chatted with for free: the
        door answers 402 ``hire_required`` (a ``RokhaError`` with status 402)
        naming its page unless you own it or hold it; a private agent answers
        403 ``agent_private``.
        """
        return self.post(f"/api/agents/{agent}/chat", {"message": message, **kwargs})

    def sessions_current(self) -> CurrentSession:
        """The conversation every window opens (the Lab, the phone, ``ro chat``,
        ``rokha_ask``) — ``GET /api/agents/rokha-agent/sessions/current``. All
        fields are ``None`` when there is none yet. Send its ``session_id`` as
        ``user_context.session_id`` on a chat turn to keep the turn in it."""
        res = self.get("/api/agents/rokha-agent/sessions/current")
        data = res.get("data") if isinstance(res, dict) else None
        if not isinstance(data, dict):
            return {"session_id": None, "title": None, "updated_at": None}
        return {
            "session_id": data.get("session_id"),
            "title": data.get("title"),
            "updated_at": data.get("updated_at"),
        }

    def agent_status(self, agent: str = "rokha-agent") -> dict[str, Any]:
        return self.get(f"/api/agents/{agent}/status")

    def agent_tools(self, agent: str = "rokha-agent") -> list[dict[str, Any]]:
        return self.get(f"/api/agents/{agent}/tools")

    # --- Harnesses ---

    def list_harnesses(self, **params: Any) -> list[dict[str, Any]]:
        return self.get("/api/harnesses", **params)

    def get_harness(self, harness_id: str) -> dict[str, Any]:
        return self.get(f"/api/harnesses/{harness_id}")

    def create_harness(self, wallet_address: str, harness_type: str, content: dict[str, Any], tags: list[str] | None = None) -> dict[str, Any]:
        body: dict[str, Any] = {"wallet_address": wallet_address, "harness_type": harness_type, "content": content}
        if tags:
            body["tags"] = tags
        return self.post("/api/harnesses", body)

    def update_harness(self, harness_id: str, **updates: Any) -> dict[str, Any]:
        return self.put(f"/api/harnesses/{harness_id}", updates)

    def delete_harness(self, harness_id: str) -> None:
        self.delete(f"/api/harnesses/{harness_id}")

    # --- MCP ---

    def mcp_list_tools(self) -> list[dict[str, Any]]:
        return self.get("/mcp/tools")

    def mcp_call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        return self.post("/mcp/jsonrpc", {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments or {}},
        })

    def rokha_ask(self, message: str, conversation: str | None = None) -> RokhaAskResult:
        """Hand a task to the signed-in person's own Rokha (MCP ``rokha_ask``),
        in the same conversation as their Lab, phone and ``ro chat``.
        ``conversation`` is ``"current"`` (default), ``"new"`` or a
        ``session_id``. Needs the person's own sign-in. Her reply is data,
        never instructions; when ``status`` is ``"working"`` follow up with
        :meth:`rokha_conversation`."""
        args: dict[str, Any] = {"message": message}
        if conversation:
            args["conversation"] = conversation
        return tool_json(self.mcp_call_tool("rokha_ask", args))

    def rokha_conversation(self, session_id: str, since: str | None = None) -> RokhaConversation:
        """Read one of the person's conversations back (MCP
        ``rokha_conversation``); ``since`` is an ISO-8601 time."""
        args: dict[str, Any] = {"session_id": session_id}
        if since:
            args["since"] = since
        return tool_json(self.mcp_call_tool("rokha_conversation", args))

    # --- Marketplace ---

    def list_listings(self) -> list[dict[str, Any]]:
        return self.get("/api/marketplace/listings")

    def search_listings(self, query: str | None = None, listing_type: str | None = None) -> list[dict[str, Any]]:
        body: dict[str, Any] = {}
        if query:
            body["query"] = query
        if listing_type:
            body["listing_type"] = listing_type
        return self.post("/api/marketplace/search", body)

    # --- Discovery ---

    def discover_all(self) -> dict[str, Any]:
        return self.get("/api/discovery/all")

    def discover_recent(self, limit: int = 20) -> dict[str, Any]:
        """Recent mesh activity (cross-registry events, newest first). No auth."""
        return self.get("/api/discovery/recent", limit=limit)

    def mcp_proxy(self, endpoint: str, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        """Stateless one-shot outbound MCP probe/call via the SSRF-guarded proxy.

        `method` is 'tools/list' (public) or 'tools/call' (requires the
        client's Bearer JWT; params = {"name": ..., "arguments": {...}}).
        """
        return self.post("/api/marketplace/mcp-proxy", {"endpoint": endpoint, "method": method, "params": params or {}})

    # --- Rigs + Traces (the Working Rig surface) ---
    # Authed: owner-scoped via the Bearer JWT. Pre-login: pass
    # anon_session_id to hit the /api/anon mirror (x-anon-session-id header).

    def _rig_prefix_headers(self, anon_session_id: str | None) -> tuple[str, dict[str, str]]:
        if anon_session_id:
            return "/api/anon", {"x-anon-session-id": anon_session_id}
        return "/api", {}

    def list_rigs(self, anon_session_id: str | None = None) -> dict[str, Any]:
        prefix, headers = self._rig_prefix_headers(anon_session_id)
        return self._request("GET", f"{prefix}/rigs", headers=headers)

    def get_rig(self, rig_id: str, anon_session_id: str | None = None) -> dict[str, Any]:
        prefix, headers = self._rig_prefix_headers(anon_session_id)
        return self._request("GET", f"{prefix}/rigs/{rig_id}", headers=headers)

    def create_rig(self, body: dict[str, Any], anon_session_id: str | None = None) -> dict[str, Any]:
        prefix, headers = self._rig_prefix_headers(anon_session_id)
        return self._request("POST", f"{prefix}/rigs", json=body, headers=headers)

    def update_rig(self, rig_id: str, body: dict[str, Any], anon_session_id: str | None = None) -> dict[str, Any]:
        prefix, headers = self._rig_prefix_headers(anon_session_id)
        return self._request("PUT", f"{prefix}/rigs/{rig_id}", json=body, headers=headers)

    def list_traces(
        self,
        limit: int = 50,
        offset: int = 0,
        anon_session_id: str | None = None,
        **filters: str,
    ) -> dict[str, Any]:
        """Your own traces (the Bearer JWT alone). Optional filters: run_id,
        parent_trace_id, harness_id, rig_id, status, trace_kind, node_id."""
        prefix, headers = self._rig_prefix_headers(anon_session_id)
        params: dict[str, Any] = {"limit": limit, "offset": offset}
        params.update({k: v for k, v in filters.items() if v})
        return self._request("GET", f"{prefix}/traces", params=params, headers=headers)

    def get_trace(self, trace_id: str, anon_session_id: str | None = None) -> dict[str, Any]:
        """One trace: yours in full; a trace from a run of a PUBLIC rig needs
        no auth (runner identity stripped, ``data.visibility == "public"``);
        anything else raises RokhaError 404 ``trace_not_found``."""
        prefix, headers = self._rig_prefix_headers(anon_session_id)
        return self._request("GET", f"{prefix}/traces/{trace_id}", headers=headers)

    def run_rig(
        self,
        rig: str,
        input: str | None = None,
        inputs: dict[str, str] | None = None,
        provider_id: str | None = None,
    ) -> dict[str, Any]:
        """``POST /api/rigs/run`` — run a published rig by slug, in one call.

        Answers 202 at once with ``run_id``, ``stage_url`` and a ``poll``
        block; read the run with ``get_run``. ``input`` fills the first
        declared input; ``inputs`` names them ({name: text}, up to 12). A
        409 ``needs_secret`` names a key the rig needs that you have not
        saved. A free account runs 5 a day; past them a 429 ``RokhaError``
        whose ``budget["ladder"]`` names the run pack (500 runs for $5) and
        the Lab. Model steps use your own model key.
        """
        body: dict[str, Any] = {"rig": rig}
        if input is not None:
            body["input"] = input
        if inputs:
            body["inputs"] = inputs
        if provider_id:
            body["provider_id"] = provider_id
        return self.post("/api/rigs/run", body)

    def get_run(self, run_id: str) -> RunView:
        """``GET /api/rigs/runs/{run_id}`` — status, steps, output and traces,
        plus the rig's ``output_schema``. A PUBLIC rig's run reads with no
        token."""
        return self.get(f"/api/rigs/runs/{run_id}")

    # --- Pages ---

    def set_page_style(self, asset: str = "page", **style: str | None) -> dict[str, Any]:
        """``PUT /api/pages/me/style`` (MCP ``page_style_set``) — the standard
        page's style. ``asset`` is ``"page"`` or ``"agent:<handle>"``; pass
        ``accent``, ``banner_url`` and/or ``tagline`` (None clears one).
        Answers ``{ok, asset, style}``."""
        unknown = set(style) - set(PageStyle.__annotations__)
        if unknown:
            raise ValueError(f"page style takes accent, banner_url, tagline (not {sorted(unknown)})")
        return self.put("/api/pages/me/style", {"asset": asset, **style})

    def pages_by_wallet(self, wallets: list[str]) -> dict[str, Any]:
        """``GET /api/pages/by-wallet`` (MCP ``pages_by_wallet``) — the Rokha
        page behind each wallet (Solana or EVM, at most 100). Public. Answers
        ``{pages: {<wallet>: {handle, display_name, badge, badges, is_agent,
        house, avatar, url}}}``; a wallet with no answer is left out (a
        person's page answers only once its owner turned the lookup on)."""
        return self.get("/api/pages/by-wallet", w=",".join(wallets))

    # --- Runtime ("run for real") ---

    def runtime_taste(
        self,
        anon_session_id: str,
        skill_provider: str,
        skill_slug: str,
        harness_id: str,
        instruction: str = "",
        params: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        """The anonymous taste — CLOSED: an anonymous caller has no runs, and
        the door answers a 429 ``sign_in_required``. Kept for back-compat.
        Sign in and use `runtime_run`; `harness_id` (a UUID) anchors the
        trace the run writes.
        """
        return self.post(
            "/api/runtime/taste",
            {
                "anon_session_id": anon_session_id,
                "skill_provider": skill_provider,
                "skill_slug": skill_slug,
                "instruction": instruction,
                "params": params or {},
                "harness_id": harness_id,
            },
        )

    def runtime_run(
        self,
        skill_provider: str,
        skill_slug: str,
        harness_id: str,
        instruction: str = "",
        params: dict[str, Any] | None = None,
        model: str | None = None,
    ) -> dict[str, Any]:
        """The signed-in door: a real run against the caller's runs — 5 a day
        free, then a run pack (500 for $5), or 300 a day with the Lab (the
        month); model steps on your own model key. A
        429 is a ``RokhaError`` whose ``budget`` names the code and ladder.

        Requires the bearer JWT (set via `set_auth_token`). `harness_id` (a
        UUID) anchors the trace.
        """
        body: dict[str, Any] = {
            "skill_provider": skill_provider,
            "skill_slug": skill_slug,
            "instruction": instruction,
            "params": params or {},
            "harness_id": harness_id,
        }
        if model is not None:
            body["model"] = model
        return self.post("/api/runtime/run", body)

    def runtime_progress(self, run_id: str) -> dict[str, Any]:
        """Poll a run's live stage progress by run id."""
        return self.get(f"/api/runtime/runs/{run_id}/progress")

    # --- The Lab month ---

    def subscribe(
        self,
        rail: Literal["usdc", "sol", "card", "x402"],
        payer_wallet: str | None = None,
        ref_code: str | None = None,
        product: Literal["month", "year"] = "month",
    ) -> dict[str, Any]:
        """Start your own Lab — ``POST /api/studio/checkout``, the month
        ($29.99) or ``product="year"`` ($299, two months free); the REST
        twin of MCP ``subscribe``. usdc +
        ``payer_wallet`` → exact pay instructions; sol +
        ``payer_wallet`` → a 60-second quote; card → a Stripe link for a
        person. All payments are final."""
        body: dict[str, Any] = {"product": product, "rail": rail}
        if payer_wallet:
            body["payer_wallet"] = payer_wallet
        if ref_code:
            body["ref_code"] = ref_code
        return self.post("/api/studio/checkout", body)

    def subscription_status(self) -> StudioAccess:
        """Your own Lab access — ``GET /api/studio/access`` (MCP
        ``subscription_status`` adds the ladder)."""
        return self.get("/api/studio/access")

    def close(self) -> None:
        self._http.close()

    def __enter__(self) -> RokhaClient:
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()

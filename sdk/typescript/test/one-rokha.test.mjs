// One Rokha: rokhaAsk, rokhaConversation and sessionsCurrent against a stub
// server. Run with `npm test` (builds first).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { RokhaClient, toolJson } from '../dist/index.js';

function stub(answer) {
  const calls = [];
  globalThis.fetch = async (url, init = {}) => {
    const body = init.body ? JSON.parse(init.body) : undefined;
    calls.push({ url, method: init.method ?? 'GET', body, headers: new Headers(init.headers) });
    return new Response(JSON.stringify(answer(url, body)), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  };
  return calls;
}

const asked = {
  reply: 'Clean.',
  session_id: 's1',
  status: 'done',
  traces: [{ id: 't1', url: 'https://rokha.ai/run/t1', status: 'success' }],
  window: 'mcp',
};

test('rokhaAsk calls the tool with the person token and reads structuredContent', async () => {
  const calls = stub(() => ({ jsonrpc: '2.0', id: 1, result: { structuredContent: asked, content: [] } }));
  const c = new RokhaClient({ baseUrl: 'https://rokha.ai' });
  c.setAuthToken('jwt');
  const got = await c.mcp.rokhaAsk({ message: 'hunt rokha.ai', conversation: 'current' });
  assert.deepEqual(got, asked);
  assert.equal(calls[0].url, 'https://rokha.ai/mcp/jsonrpc');
  assert.equal(calls[0].headers.get('authorization'), 'Bearer jwt');
  assert.equal(calls[0].body.method, 'tools/call');
  assert.deepEqual(calls[0].body.params, {
    name: 'rokha_ask',
    arguments: { message: 'hunt rokha.ai', conversation: 'current' },
  });
});

test('rokhaConversation reads a text block and leaves out an empty since', async () => {
  const conv = { session_id: 's1', status: 'working', messages: [] };
  const calls = stub(() => ({ jsonrpc: '2.0', id: 1, result: { content: [{ type: 'text', text: JSON.stringify(conv) }] } }));
  const c = new RokhaClient({ baseUrl: 'https://rokha.ai' });
  assert.deepEqual(await c.mcp.rokhaConversation('s1'), conv);
  assert.deepEqual(calls[0].body.params.arguments, { session_id: 's1' });
});

test('a refusal throws, never reads as a reply', () => {
  assert.throws(
    () => toolJson({ isError: true, content: [{ type: 'text', text: 'person_required' }] }),
    /person_required/,
  );
  assert.throws(() => toolJson({ content: [{ type: 'text', text: 'not json' }] }), /not JSON/);
});

test('sessionsCurrent unwraps data, nulls when none', async () => {
  const calls = stub(() => ({ success: true, data: { session_id: 's9', title: 'Hunt', updated_at: '2026-12-02T18:00:00Z' } }));
  const c = new RokhaClient({ baseUrl: 'https://rokha.ai' });
  assert.equal((await c.agents.sessionsCurrent()).session_id, 's9');
  assert.equal(calls[0].url, 'https://rokha.ai/api/agents/rokha-agent/sessions/current');
  stub(() => ({ success: true }));
  assert.deepEqual(await c.agents.sessionsCurrent(), { session_id: null, title: null, updated_at: null });
});

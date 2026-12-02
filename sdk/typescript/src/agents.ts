import type { RokhaClient } from './client.js';
import type {
  AgentStatus,
  ChatRequest,
  ChatResponse,
  CurrentSession,
  ModelInfo,
  Task,
  TaskCreateRequest,
  MCPToolInfo,
  LLMCompletionRequest,
  LLMCompletionResponse,
} from './types.js';

export class AgentsClient {
  constructor(private client: RokhaClient) {}

  async health(): Promise<{ status: string }> {
    return this.client.get('/api/agents/health');
  }

  // --- Chat ---

  /**
   * Chat with Rokha (`rokha-agent`) or a named agent. A priced agent is hired
   * or bought, not chatted with for free: the door answers 402 `hire_required`
   * (a `RokhaError` with status 402) naming its page unless you own it or hold
   * it; a private agent answers 403 `agent_private`.
   */
  async chat(agent: string, request: ChatRequest): Promise<ChatResponse> {
    return this.client.post(`/api/agents/${agent}/chat`, request);
  }

  async rokhaAgentChat(request: ChatRequest): Promise<ChatResponse> {
    return this.chat('rokha-agent', request);
  }

  /**
   * The conversation every window opens (the Lab, the phone, `ro chat`,
   * `rokha_ask`): the caller's most recently updated one, or nulls. Send its id
   * as `user_context.session_id` on a chat turn to keep the turn in it.
   */
  async sessionsCurrent(): Promise<CurrentSession> {
    const res = await this.client.get<{ success: boolean; data: CurrentSession }>(
      '/api/agents/rokha-agent/sessions/current',
    );
    return res.data ?? { session_id: null, title: null, updated_at: null };
  }

  async clearHistory(agent = 'rokha-agent'): Promise<void> {
    await this.client.post(`/api/agents/${agent}/clear`);
  }

  async getHistory(agent = 'rokha-agent'): Promise<unknown[]> {
    return this.client.get(`/api/agents/${agent}/history`);
  }

  // --- Status & Models ---

  async status(agent = 'rokha-agent'): Promise<AgentStatus> {
    return this.client.get(`/api/agents/${agent}/status`);
  }

  async availableModels(agent = 'rokha-agent'): Promise<ModelInfo[]> {
    return this.client.get(`/api/agents/${agent}/available-models`);
  }

  async modelInfo(agent = 'rokha-agent'): Promise<ModelInfo> {
    return this.client.get(`/api/agents/${agent}/model-info`);
  }

  async setModel(agent: string, modelId: string): Promise<void> {
    await this.client.post(`/api/agents/${agent}/set-model`, { model: modelId });
  }

  async searchModels(agent = 'rokha-agent', query?: string): Promise<ModelInfo[]> {
    const qs = query ? `?q=${encodeURIComponent(query)}` : '';
    return this.client.get(`/api/agents/${agent}/search-models${qs}`);
  }

  // --- Tools ---

  async tools(agent = 'rokha-agent'): Promise<MCPToolInfo[]> {
    return this.client.get(`/api/agents/${agent}/tools`);
  }

  // --- Personality ---

  async getPersonality(agent = 'rokha-agent'): Promise<{ personality: string }> {
    return this.client.get(`/api/agents/${agent}/personality`);
  }

  async setPersonality(agent: string, personality: string): Promise<void> {
    await this.client.post(`/api/agents/${agent}/personality`, { personality });
  }

  // --- Tasks ---

  async createTask(request: TaskCreateRequest): Promise<Task> {
    return this.client.post('/api/agents/tasks', request);
  }

  async listTasks(): Promise<Task[]> {
    return this.client.get('/api/agents/tasks');
  }

  async getTask(taskId: string): Promise<Task> {
    return this.client.get(`/api/agents/tasks/${taskId}`);
  }

  async updateTask(taskId: string, updates: Partial<TaskCreateRequest>): Promise<Task> {
    return this.client.put(`/api/agents/tasks/${taskId}`, updates);
  }

  async deleteTask(taskId: string): Promise<void> {
    await this.client.delete(`/api/agents/tasks/${taskId}`);
  }

  async startTask(taskId: string): Promise<Task> {
    return this.client.post(`/api/agents/tasks/${taskId}/start`);
  }

  async cancelTask(taskId: string): Promise<Task> {
    return this.client.post(`/api/agents/tasks/${taskId}/cancel`);
  }

  async taskStats(): Promise<unknown> {
    return this.client.get('/api/agents/tasks/stats');
  }

  // --- OpenAI-compatible LLM proxy ---

  async chatCompletion(request: LLMCompletionRequest): Promise<LLMCompletionResponse> {
    return this.client.post('/api/v1/chat/completions', request);
  }

  async listModels(): Promise<{ data: ModelInfo[] }> {
    return this.client.get('/api/v1/models');
  }
}

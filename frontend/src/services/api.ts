import axios from 'axios'

const api = axios.create({
  baseURL: '/api',
  timeout: 120000,
})

api.interceptors.response.use(
  (response) => response,
  (error) => {
    const msg = error.response?.data?.error || error.message || '请求失败'
    return Promise.reject(new Error(msg))
  }
)

export const videoApi = {
  parse: (url: string) => api.post('/video/parse', { url }),
  download: (url: string, format_id?: string, output_dir?: string) =>
    api.post('/video/download', { url, format_id, output_dir }),
  getFormats: (url: string) => api.post('/video/formats', { url }),
  getDownloads: (dir?: string) => api.get('/video/downloads', { params: { dir } }),
  downloadFile: (filename: string) => `/api/video/download-file/${encodeURIComponent(filename)}`,
  deleteFile: (filename: string) => api.delete(`/video/delete-file/${encodeURIComponent(filename)}`),
  transcribe: (url?: string, file_path?: string, model?: string, language?: string, video_record_id?: string) =>
    api.post('/video/transcribe', { url, file_path, model, language, video_record_id }, { timeout: 600000 }),
  getAsrModels: () => api.get('/video/asr-models'),
  getAsrHealth: () => api.get('/video/asr-health'),
  getEmbeddingModels: () => api.get('/video/embedding-models'),
  computeEmbedding: (text: string, video_record_id?: string, model?: string, chunk_size?: number) =>
    api.post('/video/embed', { text, video_record_id, model, chunk_size }, { timeout: 300000 }),
  semanticSearch: (query: string, model?: string, limit?: number) =>
    api.post('/video/semantic-search', { query, model, limit }, { timeout: 120000 }),
  deleteEmbedding: (id: string) => api.delete(`/video/embedding/${encodeURIComponent(id)}`),
  deleteEmbeddingsByVideo: (videoId: string) => api.delete(`/video/embeddings/by-video/${encodeURIComponent(videoId)}`),
  getCookies: () => api.get('/video/cookies'),
  saveCookies: (cookies: string) => api.post('/video/cookies', { cookies }),
  getCookiesFromBrowser: () => api.get('/video/cookies-from-browser'),
  saveCookiesFromBrowser: (browser: string) => api.post('/video/cookies-from-browser', { browser }),
}

export const aiModelApi = {
  getProviders: () => api.get('/ai-model/providers'),
  getProviderModels: (providerId: string, apiKey?: string) => {
    const params: any = {}
    if (apiKey) params.api_key = apiKey
    return api.get(`/ai-model/providers/${providerId}/models`, { params })
  },
  testConnection: (provider: string, apiKey: string, modelId: string) =>
    api.post('/ai-model/test-connection', { provider, api_key: apiKey, model_id: modelId }),
  getConfigs: () => api.get('/ai-model/configs'),
  createConfig: (data: {
    name: string
    provider: string
    api_key: string
    model_id: string
    model_type: string
    is_active?: boolean
  }) => api.post('/ai-model/configs', data),
  updateConfig: (id: string, data: any) => api.put(`/ai-model/configs/${id}`, data),
  deleteConfig: (id: string) => api.delete(`/ai-model/configs/${id}`),
  getActiveModels: () => api.get('/ai-model/active-models'),
  getBuiltinModels: () => api.get('/ai-model/builtin-models'),
  downloadModel: (modelName: string, source?: string) =>
    api.post('/ai-model/download-model', { model_name: modelName, source: source || 'huggingface' }, { timeout: 600000 }),
  getDownloadStatus: (taskId: string) => api.get(`/ai-model/download-status/${taskId}`),
}

export const skillApi = {
  list: () => api.get('/skill/list'),
  add: (data: { name: string; source_type: string; source_url: string; description?: string }) =>
    api.post('/skill/add', data),
  uploadZip: (name: string, file: File) => {
    const formData = new FormData()
    formData.append('name', name)
    formData.append('file', file)
    return api.post('/skill/upload-zip', formData, {
      headers: { 'Content-Type': 'multipart/form-data' },
    })
  },
  toggle: (id: number) => api.put(`/skill/${id}/toggle`),
  delete: (id: number) => api.delete(`/skill/${id}`),
  getDetail: (id: number) => api.get(`/skill/${id}/detail`),
}

export const mcpApi = {
  list: () => api.get('/mcp/list'),
  addJson: (data: { name: string; config_json: string }) => api.post('/mcp/add-json', data),
  addNpm: (data: { name: string; npm_package: string; npm_args?: string }) =>
    api.post('/mcp/add-npm', data),
  toggle: (id: number) => api.put(`/mcp/${id}/toggle`),
  delete: (id: number) => api.delete(`/mcp/${id}`),
  getConfigAll: () => api.get('/mcp/config-all'),
}

export const chatApi = {
  getHistory: () => api.get('/chat/history'),
  clearHistory: () => api.delete('/chat/history'),
  deleteMessage: (id: string) => api.delete(`/chat/history/${id}`),
  deleteMessagesBatch: (ids: string[]) => api.delete('/chat/history/batch', { data: { ids } }),
  send: (message: string, model_id?: string, use_skills?: boolean, use_mcps?: boolean) =>
    api.post('/chat/send', { message, model_id, use_skills, use_mcps }),
  saveMessage: (role: string, content: string, model_id?: string) =>
    api.post('/chat/save-message', { role, content, model_id }),
  getContext: () => api.get('/chat/context'),
  getMcpTools: () => api.get('/chat/mcp-tools'),
  executeTool: (server_name: string, tool_name: string, args: any) =>
    api.post('/chat/execute-tool', { server_name, tool_name, arguments: args }),
  transcribeAudio: (formData: FormData) =>
    api.post('/chat/transcribe-audio', formData, {
      headers: { 'Content-Type': 'multipart/form-data' },
      timeout: 60000,
    }),
  tts: (text: string, voice?: string) =>
    api.post('/chat/tts', { text, voice: voice || 'zh-CN-XiaoxiaoNeural' }, { responseType: 'blob' }),
  executeCode: (code: string, language: string) =>
    api.post('/chat/execute-code', { code, language }, { timeout: 30000 }),
}

export default api

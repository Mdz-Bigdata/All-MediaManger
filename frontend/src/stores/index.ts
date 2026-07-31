import { create } from 'zustand'
import { videoApi, chatApi, aiModelApi } from '../services/api'

interface VideoInfo {
  id?: string
  url: string
  platform: string
  title: string
  author: string
  description: string
  video_url: string
  audio_url: string
  cover_url: string
  duration: number | null
  view_count: number | null
  like_count: number | null
  comment_count: number | null
  share_count: number | null
  tags: string[]
  subtitles: string | null
  danmaku: string | null
  formats?: any[]
  chapters?: any[]
  transcription_text?: string | null
}

interface VideoStore {
  loading: boolean
  videoInfo: VideoInfo | null
  error: string | null
  parseVideo: (url: string) => Promise<void>
  setVideoInfo: (info: VideoInfo | null) => void
}

export const useVideoStore = create<VideoStore>((set) => ({
  loading: false,
  videoInfo: null,
  error: null,
  parseVideo: async (url: string) => {
    set({ loading: true, error: null })
    try {
      const res = await videoApi.parse(url)
      const info = res.data.info
      const id = res.data.id
      const transcription_text = res.data.transcription_text || null
      if (info) {
        set({ videoInfo: { ...info, id, transcription_text }, loading: false })
      } else {
        set({ error: '解析失败', loading: false })
      }
    } catch (e: any) {
      const msg = e.response?.data?.detail || e.response?.data?.error || e.message || '解析失败'
      set({ error: msg, loading: false })
    }
  },
  setVideoInfo: (info) => set({ videoInfo: info }),
}))

interface ChatMessage {
  id?: string
  role: 'user' | 'assistant' | 'system'
  content: string
  model_id?: string | null
  created_at?: string | null
}

interface ChatStore {
  messages: ChatMessage[]
  loading: boolean
  streamingContent: string
  selectedIds: Set<string>
  loadHistory: () => Promise<void>
  sendMessage: (content: string, modelId?: string) => Promise<void>
  clearHistory: () => Promise<void>
  deleteMessage: (id: string) => Promise<void>
  deleteMessagesBatch: (ids: string[]) => Promise<void>
  toggleSelect: (id: string) => void
  selectAll: () => void
  deselectAll: () => void
  setStreamingContent: (content: string) => void
}

export const useChatStore = create<ChatStore>((set, get) => ({
  messages: [],
  loading: false,
  streamingContent: '',
  selectedIds: new Set(),
  loadHistory: async () => {
    try {
      const res = await chatApi.getHistory()
      const messages = res.data.messages || []
      set({ messages, selectedIds: new Set() })
    } catch {}
  },
  sendMessage: async (content: string, modelId?: string) => {
    const { messages } = get()
    const newMessages = [...messages, { role: 'user' as const, content }]
    set({ messages: newMessages, loading: true, streamingContent: '' })

    try {
      const response = await fetch('/api/chat/send', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          message: content,
          model_id: modelId,
          use_skills: true,
          use_mcps: true,
        }),
      })

      const reader = response.body?.getReader()
      if (!reader) {
        set({ loading: false })
        return
      }

      const decoder = new TextDecoder()
      let fullContent = ''

      while (true) {
        const { done, value } = await reader.read()
        if (done) break
        const text = decoder.decode(value, { stream: true })

        for (const line of text.split('\n')) {
          if (line.startsWith('data:')) {
            const data = line.slice(5).trim()
            if (data === '[DONE]') {
              break
            }
            if (data && data !== '') {
              fullContent += data
              set({ streamingContent: fullContent })
            }
          }
        }
      }

      let finalContent = fullContent

      const toolCallRegex = /```json\s*\n?(\{[\s\S]*?"tool_call"[\s\S]*?\})\n?```/g
      let toolMatch
      while ((toolMatch = toolCallRegex.exec(fullContent)) !== null) {
        try {
          const parsed = JSON.parse(toolMatch[1])
          if (parsed.tool_call && parsed.tool_call.server && parsed.tool_call.tool) {
            try {
              const result = await chatApi.executeTool(
                parsed.tool_call.server,
                parsed.tool_call.tool,
                parsed.tool_call.arguments || {}
              )
              const resultStr = typeof result.data.result === 'string'
                ? result.data.result
                : JSON.stringify(result.data.result || result.data, null, 2)
              finalContent += `\n\n**工具 ${parsed.tool_call.tool} 执行结果:**\n\`\`\`\n${resultStr}\n\`\`\``
            } catch (toolErr: any) {
              finalContent += `\n\n**工具 ${parsed.tool_call.tool} 执行失败:** ${toolErr.message}`
            }
          }
        } catch {}
      }

      set({
        loading: false,
        streamingContent: '',
      })
      try {
        const res = await chatApi.getHistory()
        const freshMessages = res.data.messages || []
        set({ messages: freshMessages })
      } catch {
        set({
          messages: [...newMessages, { role: 'assistant', content: finalContent }],
        })
      }
    } catch (e: any) {
      set({
        messages: [...newMessages, { role: 'assistant', content: `错误: ${e.message}` }],
        loading: false,
        streamingContent: '',
      })
    }
  },
  clearHistory: async () => {
    try {
      await chatApi.clearHistory()
      set({ messages: [], selectedIds: new Set() })
    } catch {}
  },
  deleteMessage: async (id: string) => {
    try {
      await chatApi.deleteMessage(id)
      set((state) => ({
        messages: state.messages.filter(m => m.id !== id),
        selectedIds: new Set([...state.selectedIds].filter(i => i !== id)),
      }))
    } catch {}
  },
  deleteMessagesBatch: async (ids: string[]) => {
    try {
      await chatApi.deleteMessagesBatch(ids)
      set((state) => ({
        messages: state.messages.filter(m => m.id && !ids.includes(m.id)),
        selectedIds: new Set(),
      }))
    } catch {}
  },
  toggleSelect: (id: string) => {
    set((state) => {
      const newSelected = new Set(state.selectedIds)
      if (newSelected.has(id)) {
        newSelected.delete(id)
      } else {
        newSelected.add(id)
      }
      return { selectedIds: newSelected }
    })
  },
  selectAll: () => {
    set((state) => {
      const newSelected = new Set(state.messages.map(m => m.id).filter(Boolean) as string[])
      return { selectedIds: newSelected }
    })
  },
  deselectAll: () => set({ selectedIds: new Set() }),
  setStreamingContent: (content) => set({ streamingContent: content }),
}))

interface AIModelConfig {
  id: string
  name: string
  provider: string
  api_key: string
  model_id: string
  model_type: string
  is_active: boolean
  created_at: string | null
  updated_at: string | null
}

interface AIModelStore {
  configs: AIModelConfig[]
  activeModels: { text: any[]; image: any[]; video: any[] }
  loadConfigs: () => Promise<void>
  loadActiveModels: () => Promise<void>
}

export const useAIModelStore = create<AIModelStore>((set) => ({
  configs: [],
  activeModels: { text: [], image: [], video: [] },
  loadConfigs: async () => {
    try {
      const res = await aiModelApi.getConfigs()
      set({ configs: res.data.configs || [] })
    } catch {}
  },
  loadActiveModels: async () => {
    try {
      const res = await aiModelApi.getActiveModels()
      set({
        activeModels: {
          text: res.data.text || [],
          image: res.data.image || [],
          video: res.data.video || [],
        },
      })
    } catch {}
  },
}))

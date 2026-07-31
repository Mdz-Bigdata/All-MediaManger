import { useState, useEffect } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import {
  Link,
  Search,
  Download,
  Play,
  User,
  Eye,
  Heart,
  MessageCircle,
  Share2,
  Clock,
  Tag,
  FileText,
  ChevronDown,
  ChevronUp,
  Loader2,
  AlertCircle,
  FolderOpen,
  HardDrive,
  RefreshCw,
  Trash2,
  Mic,
  Copy,
  Check,
  Cookie,
  Save,
  Sparkles,
  Zap,
  X,
} from 'lucide-react'
import { useVideoStore } from '../stores'
import { videoApi } from '../services/api'
import toast from 'react-hot-toast'

interface DownloadFile {
  name: string
  size: number
  is_dir: boolean
}

interface AsrModel {
  id: string
  name: string
  loaded: boolean
  installed: boolean
}

interface EmbeddingModel {
  id: string
  name: string
  dimension: number
  active: boolean
  loaded: boolean
  installed: boolean
}

interface SemanticSearchResult {
  id: string
  text_chunk: string
  chunk_index: number
  model_name: string
  dimension: number
  similarity: number
}

interface TranscriptionResult {
  text: string
  segments: Array<{ start: number; end: number; text: string }>
  language: string
  duration: number
  method: string
  title?: string
  author?: string
  platform?: string
}

export default function VideoParser() {
  const [url, setUrl] = useState('')
  const [downloading, setDownloading] = useState(false)
  const [downloadFiles, setDownloadFiles] = useState<DownloadFile[]>([])
  const [loadingFiles, setLoadingFiles] = useState(false)
  const [transcribing, setTranscribing] = useState(false)
  const [transcription, setTranscription] = useState<TranscriptionResult | null>(null)
  const [transcriptionError, setTranscriptionError] = useState<string | null>(null)
  const [streamingText, setStreamingText] = useState<string>('')
  const [streamingProgress, setStreamingProgress] = useState<string>('')
  const [streamingPercent, setStreamingPercent] = useState<number>(0)
  const [totalChunks, setTotalChunks] = useState<number>(0)
  const [copied, setCopied] = useState(false)
  const [expandedSections, setExpandedSections] = useState<Record<string, boolean>>({
    info: true,
    stats: true,
    formats: false,
    subtitles: false,
    chapters: false,
    downloads: false,
    transcription: true,
    cookies: false,
  })
  const [cookies, setCookies] = useState('')
  const [savingCookies, setSavingCookies] = useState(false)
  const [cookiesLoaded, setCookiesLoaded] = useState(false)
  const [browserSource, setBrowserSource] = useState('')
  const [savingBrowser, setSavingBrowser] = useState(false)
  const [asrModels, setAsrModels] = useState<AsrModel[]>([])
  const [selectedAsrModel, setSelectedAsrModel] = useState<string>('')
  const [asrHealth, setAsrHealth] = useState<{available: boolean} | null>(null)
  const [embeddingModels, setEmbeddingModels] = useState<EmbeddingModel[]>([])
  const [selectedEmbedModel, setSelectedEmbedModel] = useState<string>('')
  const [embeddingStatus, setEmbeddingStatus] = useState<string>('')
  const [embedding, setEmbedding] = useState(false)
  const [searchQuery, setSearchQuery] = useState('')
  const [searchResults, setSearchResults] = useState<SemanticSearchResult[]>([])
  const [searching, setSearching] = useState(false)
  const [searchError, setSearchError] = useState<string | null>(null)
  const { loading, videoInfo, error, parseVideo } = useVideoStore()

  useEffect(() => {
    loadDownloadFiles()
    loadCookies()
    loadAsrModels()
    loadEmbeddingModels()
  }, [])

  useEffect(() => {
    if (videoInfo?.transcription_text) {
      setTranscription({
        text: videoInfo.transcription_text,
        segments: [],
        language: 'auto',
        duration: 0,
        method: 'sherpa_onnx',
      })
    } else {
      setTranscription(null)
    }
  }, [videoInfo])

  const loadCookies = async () => {
    try {
      const res = await videoApi.getCookies()
      setCookies(res.data.cookies || '')
      setCookiesLoaded(true)
    } catch {
      setCookiesLoaded(true)
    }
    try {
      const res = await videoApi.getCookiesFromBrowser()
      setBrowserSource(res.data.browser || '')
    } catch {}
  }

  const loadAsrModels = async () => {
    try {
      const healthRes = await videoApi.getAsrHealth()
      setAsrHealth({ available: healthRes.data.available ?? false })
    } catch {
      setAsrHealth({ available: false })
    }
    try {
      const res = await videoApi.getAsrModels()
      const models: AsrModel[] = res.data.models || []
      setAsrModels(models)
      const loadedModels = models.filter((m: AsrModel) => m.loaded)
      const installedModels = models.filter((m: AsrModel) => m.installed)
      if (loadedModels.length > 0 && !selectedAsrModel) {
        setSelectedAsrModel(loadedModels[0].id)
      } else if (installedModels.length > 0 && !selectedAsrModel) {
        setSelectedAsrModel(installedModels[0].id)
      }
    } catch {}
  }

  const loadEmbeddingModels = async () => {
    try {
      const res = await videoApi.getEmbeddingModels()
      const models: EmbeddingModel[] = res.data.models || []
      setEmbeddingModels(models)
      const activeModel = models.find((m: EmbeddingModel) => m.active)
      if (activeModel) {
        setSelectedEmbedModel(activeModel.id)
      }
    } catch {}
  }

  const handleSaveCookies = async () => {
    setSavingCookies(true)
    try {
      await videoApi.saveCookies(cookies)
      toast.success('Cookies 保存成功！抖音视频解析将使用这些 cookies')
    } catch (e: any) {
      toast.error('保存失败: ' + e.message)
    } finally {
      setSavingCookies(false)
    }
  }

  const handleSaveBrowser = async () => {
    setSavingBrowser(true)
    try {
      await videoApi.saveCookiesFromBrowser(browserSource)
      toast.success(browserSource ? `已设置从 ${browserSource} 浏览器自动提取 cookies` : '已清除浏览器 cookies 来源')
    } catch (e: any) {
      toast.error('保存失败: ' + e.message)
    } finally {
      setSavingBrowser(false)
    }
  }

  const loadDownloadFiles = async () => {
    setLoadingFiles(true)
    try {
      const res = await videoApi.getDownloads()
      setDownloadFiles(res.data.files || [])
    } catch {} finally {
      setLoadingFiles(false)
    }
  }

  const handleParse = async () => {
    if (!url.trim()) {
      toast.error('请输入视频链接')
      return
    }
    await parseVideo(url.trim())

    const store = useVideoStore.getState()
    const info = store.videoInfo
    if (!info) return

    if (info.transcription_text) return

    if (!asrHealth?.available) {
      toast('ASR 服务不可用，请先启动 Sidecar 并加载 ASR 模型', { icon: '⚠️' })
      return
    }

    const hasModel = asrModels.some(m => m.loaded || m.installed)
    if (!hasModel) {
      toast('未安装 ASR 模型，请在 AI 模型设置中安装并加载', { icon: '⚠️' })
      return
    }

    handleTranscribe(true)
  }

  const handleDownload = async (formatId?: string) => {
    if (!videoInfo) return
    setDownloading(true)
    try {
      const res = await videoApi.download(videoInfo.url, formatId)
      toast.success('下载成功！文件已保存到: ' + res.data.path)
      loadDownloadFiles()
    } catch (e: any) {
      toast.error('下载失败: ' + (e.response?.data?.detail || e.message))
    } finally {
      setDownloading(false)
    }
  }

  const toggleSection = (section: string) => {
    setExpandedSections((prev) => ({ ...prev, [section]: !prev[section] }))
  }

  const handleTranscribe = async (auto: boolean = false) => {
    if (!videoInfo) return
    setTranscribing(true)
    setTranscriptionError(null)
    setTranscription(null)
    setStreamingText('')
    setStreamingProgress(auto ? '正在自动提取视频文字...' : '正在启动转录...')
    setStreamingPercent(0)
    setTotalChunks(0)

    if (auto) {
      toast('正在自动提取视频文字内容...', { icon: '🎙️', duration: 3000 })
    }

    try {
      const response = await fetch('/api/video/transcribe-stream', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url: videoInfo.url, language: 'zh', model: selectedAsrModel || undefined, video_record_id: videoInfo.id }),
      })

      if (!response.ok) {
        throw new Error(`HTTP ${response.status}`)
      }

      const reader = response.body?.getReader()
      if (!reader) throw new Error('无法读取响应流')

      const decoder = new TextDecoder()
      let buffer = ''
      let allText = ''
      let allSegments: Array<{ start: number; end: number; text: string }> = []
      let metaInfo: Partial<TranscriptionResult> = {}

      let transcriptionSet = false

      while (true) {
        const { done, value } = await reader.read()
        if (done) break

        buffer += decoder.decode(value, { stream: true })
        const lines = buffer.split('\n')
        buffer = lines.pop() || ''

        for (const line of lines) {
          if (!line.startsWith('data: ')) continue
          const jsonStr = line.slice(6).trim()
          if (!jsonStr) continue

          try {
            const event = JSON.parse(jsonStr)

            if (event.type === 'progress') {
              setStreamingProgress(event.message || '')
              if (event.stage === 'parsed') {
                metaInfo.title = event.title
                metaInfo.author = event.author
                metaInfo.platform = event.platform
              }
            } else if (event.type === 'info') {
              setTotalChunks(event.num_chunks || 0)
              setStreamingProgress(`音频 ${Math.round(event.total_duration)}s，分 ${event.num_chunks} 段转录...`)
            } else if (event.type === 'chunk') {
              if (event.text) {
                allText += event.text
                setStreamingText(allText)
              }
              if (event.start !== undefined) {
                allSegments.push({ start: event.start, end: event.end, text: event.text || '' })
              }
              const chunkIdx = event.index + 1
              const chunkTotal = event.total || totalChunks
              const pct = chunkTotal > 0 ? Math.round((chunkIdx / chunkTotal) * 100) : 0
              setStreamingPercent(pct)
              setStreamingProgress(`转录进度: ${chunkIdx}/${chunkTotal} 段 (${pct}%)`)
            } else if (event.type === 'done') {
              const finalText = event.text || allText
              const finalSegments = event.segments && event.segments.length > 0 ? event.segments : allSegments
              setStreamingText(finalText)
              setStreamingPercent(100)
              metaInfo = {
                text: finalText,
                segments: finalSegments,
                language: event.language || 'auto',
                duration: event.duration || 0,
                method: event.method || 'sherpa_onnx',
                title: metaInfo.title,
                author: metaInfo.author,
                platform: metaInfo.platform,
              }
              setTranscription(metaInfo as TranscriptionResult)
              transcriptionSet = true
              toast.success(`转录完成！共 ${finalText.length} 字`)
            } else if (event.type === 'refined') {
              if (event.text) {
                setStreamingText(event.text)
                setTranscription(prev => prev ? { ...prev, text: event.text } : prev)
                toast.success(`文本精炼完成！共 ${event.text.length} 字`)
              }
            } else if (event.type === 'error') {
              setTranscriptionError(event.message || '转录失败')
              toast.error('转录失败: ' + (event.message || '未知错误'))
            }
          } catch {
          }
        }
      }

      if (!transcriptionSet && allText) {
        setTranscription({
          text: allText,
          segments: allSegments,
          language: 'auto',
          duration: 0,
          method: 'sherpa_onnx',
          title: metaInfo.title,
          author: metaInfo.author,
          platform: metaInfo.platform,
        })
      }
    } catch (e: any) {
      const errMsg = e.message || '转录失败'
      setTranscriptionError(errMsg)
      toast.error('转录失败: ' + errMsg)
    } finally {
      setTranscribing(false)
      setStreamingProgress('')
    }
  }

  const handleCopyText = async () => {
    if (!transcription?.text) return
    try {
      await navigator.clipboard.writeText(transcription.text)
      setCopied(true)
      toast.success('已复制到剪贴板')
      setTimeout(() => setCopied(false), 2000)
    } catch {
      toast.error('复制失败')
    }
  }

  const handleDownloadText = () => {
    if (!transcription?.text) return
    const blob = new Blob([transcription.text], { type: 'text/plain;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `transcription_${Date.now()}.txt`
    a.click()
    URL.revokeObjectURL(url)
    toast.success('文本已下载')
  }

  const handleEmbed = async () => {
    if (!transcription?.text) return
    setEmbedding(true)
    setEmbeddingStatus('正在向量化文本...')
    try {
      const res = await videoApi.computeEmbedding(
        transcription.text,
        videoInfo?.id,
        selectedEmbedModel || undefined,
      )
      setEmbeddingStatus(`向量化完成：${res.data.chunks} 个文本块已存储 (${res.data.model})`)
      toast.success(`向量化完成！${res.data.chunks} 个文本块已存储`)
    } catch (e: any) {
      setEmbeddingStatus('向量化失败: ' + e.message)
      toast.error('向量化失败: ' + e.message)
    } finally {
      setEmbedding(false)
    }
  }

  const handleSemanticSearch = async () => {
    if (!searchQuery.trim()) {
      toast.error('请输入搜索关键词')
      return
    }
    setSearching(true)
    setSearchError(null)
    setSearchResults([])
    try {
      const res = await videoApi.semanticSearch(
        searchQuery.trim(),
        selectedEmbedModel || undefined,
        20,
      )
      const results: SemanticSearchResult[] = res.data.results || []
      setSearchResults(results)
      if (results.length === 0) {
        toast('未找到相关内容，请先对转录文本进行向量化', { icon: '💡' })
      } else {
        toast.success(`找到 ${results.length} 条相关结果`)
      }
    } catch (e: any) {
      setSearchError(e.message)
      toast.error('语义搜索失败: ' + e.message)
    } finally {
      setSearching(false)
    }
  }

  const handleDeleteEmbedding = async (id: string) => {
    try {
      await videoApi.deleteEmbedding(id)
      setSearchResults(prev => prev.filter(r => r.id !== id))
      toast.success('已删除该向量记录')
    } catch (e: any) {
      toast.error('删除失败: ' + e.message)
    }
  }

  const formatDuration = (seconds: number | null) => {
    if (!seconds) return '未知'
    const h = Math.floor(seconds / 3600)
    const m = Math.floor((seconds % 3600) / 60)
    const s = seconds % 60
    return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`
  }

  const formatCount = (count: number | null) => {
    if (!count) return '0'
    if (count >= 10000) return (count / 10000).toFixed(1) + '万'
    return count.toLocaleString()
  }

  const formatFileSize = (bytes: number) => {
    if (bytes === 0) return '0 B'
    const k = 1024
    const sizes = ['B', 'KB', 'MB', 'GB']
    const i = Math.floor(Math.log(bytes) / Math.log(k))
    return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i]
  }

  const formatDate = (timestamp: number) => {
    return new Date(timestamp * 1000).toLocaleString('zh-CN', {
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    })
  }

  return (
    <div className="h-full overflow-auto p-8">
      <div className="max-w-5xl mx-auto">
        <div className="mb-8">
          <h1 className="text-3xl font-bold gradient-text mb-2">视频解析</h1>
          <p className="text-dark-400">输入视频链接，一键解析提取全部内容</p>
        </div>

        <div className="glass-card p-6 mb-8">
          <div className="flex gap-4">
            <div className="flex-1 relative">
              <Link className="absolute left-4 top-1/2 -translate-y-1/2 w-5 h-5 text-dark-400" />
              <input
                type="text"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && handleParse()}
                placeholder="粘贴视频链接（支持抖音/小红书/快手/B站/YouTube等）"
                className="input-field pl-12"
              />
            </div>
            <button
              onClick={handleParse}
              disabled={loading}
              className="btn-primary flex items-center gap-2 min-w-[140px] justify-center"
            >
              {loading ? (
                <Loader2 className="w-5 h-5 animate-spin" />
              ) : (
                <Search className="w-5 h-5" />
              )}
              {loading ? '解析中...' : '解析视频'}
            </button>
          </div>
          <div className="flex flex-wrap gap-2 mt-4">
            {['抖音', '小红书', '快手', 'B站', 'YouTube', 'Twitter/X', 'TikTok', 'Instagram'].map(
              (p) => (
                <span key={p} className="platform-tag">
                  {p}
                </span>
              ),
            )}
          </div>
          <div className="glass-card mt-4 border-dark-700/30">
            <button
              onClick={() => toggleSection('cookies')}
              className="w-full flex items-center justify-between p-4 text-sm font-semibold text-dark-200 hover:text-white transition-colors"
            >
              <span className="flex items-center gap-2">
                <Cookie className="w-4 h-4 text-amber-400" />
                Cookies 配置
                {cookies && (
                  <span className="text-xs font-normal text-green-400 ml-1">已配置</span>
                )}
              </span>
              {expandedSections.cookies ? (
                <ChevronUp className="w-4 h-4" />
              ) : (
                <ChevronDown className="w-4 h-4" />
              )}
            </button>
            {expandedSections.cookies && (
              <div className="px-4 pb-4">
                <div className="mb-4 p-3 rounded-xl bg-blue-500/10 border border-blue-500/20">
                  <p className="text-blue-300 text-xs font-semibold mb-2 flex items-center gap-1.5">
                    <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M13 10V3L4 14h7v7l9-11h-7z" /></svg>
                    推荐方式：从浏览器自动提取
                  </p>
                  <p className="text-dark-400 text-xs mb-3">
                    选择你登录了抖音的浏览器，yt-dlp 将自动从浏览器提取 cookies。这是最简单可靠的方式，无需手动复制 cookies。
                  </p>
                  <div className="flex items-center gap-3">
                    <select
                      value={browserSource}
                      onChange={(e) => setBrowserSource(e.target.value)}
                      className="flex-1 px-3 py-2 rounded-lg bg-dark-800/60 border border-dark-700/50 text-dark-200 text-sm focus:outline-none focus:border-blue-500/50 focus:ring-1 focus:ring-blue-500/20"
                    >
                      <option value="">不使用浏览器 cookies</option>
                      <option value="chrome">Google Chrome</option>
                      <option value="safari">Safari</option>
                      <option value="edge">Microsoft Edge</option>
                      <option value="firefox">Firefox</option>
                      <option value="brave">Brave</option>
                      <option value="opera">Opera</option>
                      <option value="vivaldi">Vivaldi</option>
                    </select>
                    <button
                      onClick={handleSaveBrowser}
                      disabled={savingBrowser}
                      className="flex items-center gap-2 px-4 py-2 rounded-lg bg-blue-600/20 text-blue-300 text-sm hover:bg-blue-600/30 transition-colors border border-blue-500/20 disabled:opacity-50 whitespace-nowrap"
                    >
                      {savingBrowser ? (
                        <Loader2 className="w-4 h-4 animate-spin" />
                      ) : (
                        <Save className="w-4 h-4" />
                      )}
                      {savingBrowser ? '保存中...' : '保存'}
                    </button>
                  </div>
                  {browserSource && (
                    <p className="text-green-400 text-xs mt-2">
                      ✓ 当前设置：从 {browserSource.charAt(0).toUpperCase() + browserSource.slice(1)} 浏览器提取 cookies
                    </p>
                  )}
                </div>

                <div className="relative mb-3">
                  <div className="absolute inset-0 flex items-center">
                    <div className="w-full border-t border-dark-700/50"></div>
                  </div>
                  <div className="relative flex justify-center text-xs">
                    <span className="px-2 bg-dark-900/80 text-dark-500">或手动输入 Cookies</span>
                  </div>
                </div>

                <p className="text-dark-400 text-xs mb-3">
                  抖音视频解析需要 cookies 才能正常工作。请从浏览器登录抖音后，复制 cookies 粘贴到下方。
                  格式支持：浏览器原始 cookies 字符串（如 <code className="text-primary-400">key1=val1; key2=val2</code>）或 Netscape 格式。
                </p>
                <textarea
                  value={cookies}
                  onChange={(e) => setCookies(e.target.value)}
                  placeholder="粘贴抖音 cookies（从浏览器开发者工具 → 网络 → 任意请求 → Cookie 头中复制）"
                  className="w-full h-32 px-4 py-3 rounded-xl bg-dark-800/60 border border-dark-700/50 text-dark-200 text-sm placeholder-dark-500 focus:outline-none focus:border-primary-500/50 focus:ring-1 focus:ring-primary-500/20 resize-none font-mono"
                />
                <div className="flex items-center justify-between mt-3">
                  <p className="text-dark-500 text-xs">
                    提示：关键 cookies 包括 ttwid、msToken、passport_csrf_token 等
                  </p>
                  <button
                    onClick={handleSaveCookies}
                    disabled={savingCookies}
                    className="flex items-center gap-2 px-4 py-2 rounded-lg bg-amber-600/20 text-amber-300 text-sm hover:bg-amber-600/30 transition-colors border border-amber-500/20 disabled:opacity-50"
                  >
                    {savingCookies ? (
                      <Loader2 className="w-4 h-4 animate-spin" />
                    ) : (
                      <Save className="w-4 h-4" />
                    )}
                    {savingCookies ? '保存中...' : '保存 Cookies'}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>

        {error && (
          <motion.div
            initial={{ opacity: 0, y: -10 }}
            animate={{ opacity: 1, y: 0 }}
            className="glass-card p-4 mb-6 border-red-500/30 bg-red-500/5"
          >
            <div className="flex items-center gap-3 text-red-400">
              <AlertCircle className="w-5 h-5 flex-shrink-0" />
              <p>{error}</p>
            </div>
          </motion.div>
        )}

        <AnimatePresence>
          {videoInfo && (
            <motion.div
              initial={{ opacity: 0, y: 20 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -20 }}
              className="space-y-4"
            >
              <div className="glass-card card-shine overflow-hidden">
                <div className="flex gap-6 p-6">
                  {videoInfo.cover_url && (
                    <div className="flex-shrink-0 w-64 h-40 rounded-xl overflow-hidden border border-dark-700/50">
                      <img
                        src={videoInfo.cover_url}
                        alt={videoInfo.title}
                        className="w-full h-full object-cover"
                        onError={(e) => {
                          (e.target as HTMLImageElement).style.display = 'none'
                        }}
                      />
                    </div>
                  )}
                  <div className="flex-1 min-w-0">
                    <div className="flex items-start justify-between gap-4">
                      <div className="flex-1 min-w-0">
                        <h2 className="text-xl font-bold text-white mb-2 line-clamp-2">
                          {videoInfo.title || '未知标题'}
                        </h2>
                        <div className="flex items-center gap-4 text-dark-400 text-sm mb-3">
                          <span className="flex items-center gap-1.5">
                            <User className="w-4 h-4" />
                            {videoInfo.author || '未知作者'}
                          </span>
                          <span className="flex items-center gap-1.5">
                            <Play className="w-4 h-4" />
                            {videoInfo.platform}
                          </span>
                          <span className="flex items-center gap-1.5">
                            <Clock className="w-4 h-4" />
                            {formatDuration(videoInfo.duration)}
                          </span>
                        </div>
                      </div>
                      <div className="flex items-center gap-2 flex-shrink-0">
                        <select
                          value={selectedAsrModel}
                          onChange={(e) => setSelectedAsrModel(e.target.value)}
                          className="px-3 py-2 rounded-lg bg-dark-800/60 border border-dark-700/50 text-dark-200 text-sm focus:outline-none focus:border-purple-500/50 focus:ring-1 focus:ring-purple-500/20 min-w-[140px]"
                        >
                          {asrModels.length > 0 ? (
                            asrModels.map((m) => (
                              <option key={m.id} value={m.id} disabled={!m.installed}>
                                {m.name} {!m.installed ? '(未安装)' : !m.loaded ? '(未加载)' : ''}
                              </option>
                            ))
                          ) : (
                            <>
                              <option value="sensevoice">SenseVoice</option>
                              <option value="paraformer">Paraformer-zh</option>
                              <option value="qwen3_asr">Qwen3-ASR-1.7B</option>
                            </>
                          )}
                        </select>
                        {asrHealth && (
                          <span className={`w-2 h-2 rounded-full flex-shrink-0 ${asrHealth.available ? 'bg-green-400' : 'bg-red-400'}`} title={asrHealth.available ? 'ASR 服务可用' : 'ASR 服务不可用'} />
                        )}
                        <button
                          onClick={() => handleTranscribe()}
                          disabled={transcribing}
                          className="btn-primary flex items-center gap-2 flex-shrink-0 bg-purple-600 hover:bg-purple-500"
                        >
                          {transcribing ? (
                            <Loader2 className="w-4 h-4 animate-spin" />
                          ) : (
                            <Mic className="w-4 h-4" />
                          )}
                          {transcribing ? '转录中...' : '提取文字'}
                        </button>
                        <button
                          onClick={() => handleDownload()}
                          disabled={downloading}
                          className="btn-primary flex items-center gap-2 flex-shrink-0"
                        >
                          {downloading ? (
                            <Loader2 className="w-4 h-4 animate-spin" />
                          ) : (
                            <Download className="w-4 h-4" />
                          )}
                          {downloading ? '下载中...' : '下载视频'}
                        </button>
                      </div>
                    </div>

                    <div className="flex gap-6 text-sm">
                      <span className="stat-item">
                        <Eye className="w-4 h-4 text-blue-400" />
                        {formatCount(videoInfo.view_count)} 播放
                      </span>
                      <span className="stat-item">
                        <Heart className="w-4 h-4 text-red-400" />
                        {formatCount(videoInfo.like_count)} 点赞
                      </span>
                      <span className="stat-item">
                        <MessageCircle className="w-4 h-4 text-green-400" />
                        {formatCount(videoInfo.comment_count)} 评论
                      </span>
                      <span className="stat-item">
                        <Share2 className="w-4 h-4 text-yellow-400" />
                        {formatCount(videoInfo.share_count)} 分享
                      </span>
                    </div>
                  </div>
                </div>
              </div>

              {videoInfo.description && (
                <div className="glass-card p-5">
                  <h3 className="text-sm font-semibold text-dark-200 mb-2">视频描述</h3>
                  <p className="text-dark-300 text-sm whitespace-pre-wrap leading-relaxed">
                    {videoInfo.description}
                  </p>
                </div>
              )}

              {videoInfo.tags && videoInfo.tags.length > 0 && (
                <div className="glass-card p-5">
                  <h3 className="text-sm font-semibold text-dark-200 mb-3 flex items-center gap-2">
                    <Tag className="w-4 h-4" />
                    标签
                  </h3>
                  <div className="flex flex-wrap gap-2">
                    {videoInfo.tags.map((tag, i) => (
                      <span
                        key={i}
                        className="px-3 py-1 rounded-full bg-primary-500/10 text-primary-300 text-xs border border-primary-500/20"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                </div>
              )}

              {videoInfo.formats && videoInfo.formats.length > 0 && (
                <div className="glass-card">
                  <button
                    onClick={() => toggleSection('formats')}
                    className="w-full flex items-center justify-between p-5 text-sm font-semibold text-dark-200 hover:text-white transition-colors"
                  >
                    <span className="flex items-center gap-2">
                      <FileText className="w-4 h-4" />
                      可用格式 ({videoInfo.formats.length})
                    </span>
                    {expandedSections.formats ? (
                      <ChevronUp className="w-4 h-4" />
                    ) : (
                      <ChevronDown className="w-4 h-4" />
                    )}
                  </button>
                  {expandedSections.formats && (
                    <div className="px-5 pb-5 max-h-80 overflow-auto">
                      <div className="space-y-2">
                        {videoInfo.formats.map((f: any, i: number) => (
                          <div
                            key={i}
                            className="flex items-center justify-between p-3 rounded-lg bg-dark-800/40 border border-dark-700/30"
                          >
                            <div className="flex items-center gap-4 text-sm">
                              <span className="text-primary-300 font-mono">{f.format_id}</span>
                              <span className="text-dark-300">{f.resolution || f.ext}</span>
                              {f.vcodec && f.vcodec !== 'none' && (
                                <span className="badge-text">视频</span>
                              )}
                              {f.acodec && f.acodec !== 'none' && (
                                <span className="badge-image">音频</span>
                              )}
                            </div>
                            <button
                              onClick={() => handleDownload(f.format_id)}
                              className="flex items-center gap-1.5 text-xs text-primary-400 hover:text-primary-300 transition-colors"
                            >
                              <Download className="w-3.5 h-3.5" />
                              下载
                            </button>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              )}

              {videoInfo.subtitles && (
                <div className="glass-card">
                  <button
                    onClick={() => toggleSection('subtitles')}
                    className="w-full flex items-center justify-between p-5 text-sm font-semibold text-dark-200 hover:text-white transition-colors"
                  >
                    <span className="flex items-center gap-2">
                      <FileText className="w-4 h-4" />
                      字幕信息
                      <span className="text-xs font-normal text-dark-400 ml-2">
                        {videoInfo.subtitles.length} 字
                      </span>
                    </span>
                    {expandedSections.subtitles ? (
                      <ChevronUp className="w-4 h-4" />
                    ) : (
                      <ChevronDown className="w-4 h-4" />
                    )}
                  </button>
                  {expandedSections.subtitles && (
                    <div className="px-5 pb-5">
                      <div className="p-4 rounded-lg bg-dark-800/60 border border-dark-700/30 max-h-[600px] overflow-auto">
                        <p className="text-dark-200 text-sm whitespace-pre-wrap leading-7 select-all">{videoInfo.subtitles}</p>
                      </div>
                    </div>
                  )}
                </div>
              )}

              {videoInfo.danmaku && (
                <div className="glass-card p-5">
                  <h3 className="text-sm font-semibold text-dark-200 mb-2 flex items-center gap-2">
                    <MessageCircle className="w-4 h-4" />
                    弹幕
                    <span className="text-xs font-normal text-dark-400 ml-2">
                      {videoInfo.danmaku.split('\n').length} 条
                    </span>
                  </h3>
                  <div className="p-4 rounded-lg bg-dark-800/60 border border-dark-700/30 max-h-[400px] overflow-auto">
                    <p className="text-dark-300 text-sm whitespace-pre-wrap leading-6 select-all">{videoInfo.danmaku}</p>
                  </div>
                </div>
              )}

              {videoInfo.chapters && videoInfo.chapters.length > 0 && (
                <div className="glass-card">
                  <button
                    onClick={() => toggleSection('chapters')}
                    className="w-full flex items-center justify-between p-5 text-sm font-semibold text-dark-200 hover:text-white transition-colors"
                  >
                    <span className="flex items-center gap-2">
                      <Clock className="w-4 h-4" />
                      章节列表 ({videoInfo.chapters.length})
                    </span>
                    {expandedSections.chapters ? (
                      <ChevronUp className="w-4 h-4" />
                    ) : (
                      <ChevronDown className="w-4 h-4" />
                    )}
                  </button>
                  {expandedSections.chapters && (
                    <div className="px-5 pb-5 space-y-2">
                      {videoInfo.chapters.map((ch: any, i: number) => (
                        <div
                          key={i}
                          className="flex items-center gap-3 p-2 rounded-lg bg-dark-800/40 text-sm"
                        >
                          <span className="text-primary-300 font-mono">
                            {formatDuration(ch.start_time)}
                          </span>
                          <span className="text-dark-300">{ch.title}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {transcribing && (
                <motion.div
                  initial={{ opacity: 0, y: 20 }}
                  animate={{ opacity: 1, y: 0 }}
                  className="glass-card p-6 border-purple-500/30 bg-purple-500/5"
                >
                  <div className="flex items-center gap-4 mb-4">
                    <Loader2 className="w-8 h-8 text-purple-400 animate-spin" />
                    <div className="flex-1">
                      <h3 className="text-lg font-semibold text-purple-300">正在提取视频文字...</h3>
                      <p className="text-dark-400 text-sm mt-1">{streamingProgress}</p>
                    </div>
                    {streamingPercent > 0 && (
                      <span className="text-2xl font-bold text-purple-400">{streamingPercent}%</span>
                    )}
                  </div>
                  <div className="mt-4 w-full bg-dark-800 rounded-full h-2.5 overflow-hidden">
                    <div
                      className="bg-purple-500 h-2.5 rounded-full transition-all duration-300 progress-bar-animated"
                      style={{ width: `${streamingPercent > 0 ? streamingPercent : 5}%` }}
                    />
                  </div>
                  {streamingText && (
                    <div className="mt-4 p-4 rounded-lg bg-dark-800/60 border border-purple-500/20 max-h-[500px] overflow-auto">
                      <div className="flex items-center justify-between mb-2">
                        <span className="text-xs text-purple-400">已识别 {streamingText.length} 字</span>
                      </div>
                      <p className="text-dark-200 text-sm leading-7 whitespace-pre-wrap select-all">
                        {streamingText}
                      </p>
                    </div>
                  )}
                </motion.div>
              )}

              {transcriptionError && (
                <motion.div
                  initial={{ opacity: 0, y: -10 }}
                  animate={{ opacity: 1, y: 0 }}
                  className="glass-card p-4 border-red-500/30 bg-red-500/5"
                >
                  <div className="flex items-center gap-3 text-red-400">
                    <AlertCircle className="w-5 h-5 flex-shrink-0" />
                    <p className="text-sm">{transcriptionError}</p>
                  </div>
                </motion.div>
              )}

              {transcription && (
                <motion.div
                  initial={{ opacity: 0, y: 20 }}
                  animate={{ opacity: 1, y: 0 }}
                  className="glass-card"
                >
                  <button
                    onClick={() => toggleSection('transcription')}
                    className="w-full flex items-center justify-between p-5 text-sm font-semibold text-dark-200 hover:text-white transition-colors"
                  >
                    <span className="flex items-center gap-2">
                      <Mic className="w-4 h-4 text-purple-400" />
                      语音转录结果
                      <span className="text-xs font-normal text-dark-400 ml-2">
                        {transcription.text.length} 字 · {formatDuration(Math.round(transcription.duration))} · {transcription.method === 'sherpa_onnx' ? 'SenseVoice' : transcription.method}
                        {asrModels.find(m => m.id === selectedAsrModel)?.name && (
                          <span className="ml-1 text-purple-400">({asrModels.find(m => m.id === selectedAsrModel)?.name})</span>
                        )}
                      </span>
                    </span>
                    <div className="flex items-center gap-2">
                      <button
                        onClick={(e) => {
                          e.stopPropagation()
                          handleCopyText()
                        }}
                        className="p-1.5 rounded-lg text-dark-400 hover:text-purple-400 hover:bg-purple-500/10 transition-all"
                        title="复制全文"
                      >
                        {copied ? <Check className="w-4 h-4 text-green-400" /> : <Copy className="w-4 h-4" />}
                      </button>
                      <button
                        onClick={(e) => {
                          e.stopPropagation()
                          handleDownloadText()
                        }}
                        className="p-1.5 rounded-lg text-dark-400 hover:text-purple-400 hover:bg-purple-500/10 transition-all"
                        title="下载文本"
                      >
                        <Download className="w-4 h-4" />
                      </button>
                      {expandedSections.transcription ? (
                        <ChevronUp className="w-4 h-4" />
                      ) : (
                        <ChevronDown className="w-4 h-4" />
                      )}
                    </div>
                  </button>
                  {expandedSections.transcription && (
                    <div className="px-5 pb-5">
                      <div className="p-4 rounded-lg bg-dark-800/60 border border-dark-700/30 max-h-[1200px] overflow-auto">
                        <p className="text-dark-200 text-sm leading-7 whitespace-pre-wrap select-all">
                          {transcription.text}
                        </p>
                      </div>
                      {transcription.segments && transcription.segments.length > 1 && (
                        <div className="mt-4">
                          <h4 className="text-xs font-semibold text-dark-400 mb-2">分段详情 ({transcription.segments.length} 段)</h4>
                          <div className="max-h-[500px] overflow-auto space-y-1">
                            {transcription.segments.map((seg, i) => (
                              <div
                                key={i}
                                className="flex items-start gap-3 p-2 rounded-lg bg-dark-800/30 text-sm hover:bg-dark-800/50 transition-colors"
                              >
                                <span className="text-purple-400 font-mono text-xs flex-shrink-0 mt-0.5">
                                  {formatDuration(Math.round(seg.start))}
                                </span>
                                <span className="text-dark-300 leading-6">{seg.text}</span>
                              </div>
                            ))}
                          </div>
                        </div>
                      )}
                    </div>
                  )}
                </motion.div>
              )}

              {transcription && (
                <motion.div
                  initial={{ opacity: 0, y: 20 }}
                  animate={{ opacity: 1, y: 0 }}
                  className="glass-card border-cyan-500/20"
                >
                  <div className="p-5">
                    <div className="flex items-center justify-between mb-4">
                      <h3 className="text-sm font-semibold text-dark-200 flex items-center gap-2">
                        <Sparkles className="w-4 h-4 text-cyan-400" />
                        语义搜索与向量化
                      </h3>
                      <div className="flex items-center gap-3">
                        <select
                          value={selectedEmbedModel}
                          onChange={(e) => setSelectedEmbedModel(e.target.value)}
                          className="px-3 py-1.5 rounded-lg bg-dark-800/60 border border-dark-700/50 text-dark-200 text-xs focus:outline-none focus:border-cyan-500/50 focus:ring-1 focus:ring-cyan-500/20 min-w-[180px]"
                        >
                          {embeddingModels.length > 0 ? (
                            embeddingModels.map((m) => (
                              <option key={m.id} value={m.id} disabled={!m.installed}>
                                {m.name} ({m.dimension}维) {!m.installed ? '(未安装)' : !m.loaded ? '(未加载)' : m.active ? '✓' : ''}
                              </option>
                            ))
                          ) : (
                            <>
                              <option value="bge-base-zh-v1.5">bge-base-zh-v1.5 (768维)</option>
                              <option value="Qwen3-Embedding-0.6B">Qwen3-Embedding-0.6B (1024维)</option>
                            </>
                          )}
                        </select>
                        <button
                          onClick={handleEmbed}
                          disabled={embedding || !transcription?.text}
                          className="flex items-center gap-2 px-4 py-1.5 rounded-lg bg-cyan-600/20 text-cyan-300 text-xs hover:bg-cyan-600/30 transition-colors border border-cyan-500/20 disabled:opacity-50 disabled:cursor-not-allowed"
                        >
                          {embedding ? (
                            <Loader2 className="w-3.5 h-3.5 animate-spin" />
                          ) : (
                            <Zap className="w-3.5 h-3.5" />
                          )}
                          {embedding ? '向量化中...' : '向量化文本'}
                        </button>
                      </div>
                    </div>

                    {embeddingStatus && (
                      <div className={`mb-4 p-3 rounded-lg text-xs ${
                        embeddingStatus.includes('失败')
                          ? 'bg-red-500/10 border border-red-500/20 text-red-400'
                          : embeddingStatus.includes('完成')
                            ? 'bg-green-500/10 border border-green-500/20 text-green-400'
                            : 'bg-cyan-500/10 border border-cyan-500/20 text-cyan-400'
                      }`}>
                        {embeddingStatus}
                      </div>
                    )}

                    <div className="flex gap-3 mb-4">
                      <div className="flex-1 relative">
                        <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-dark-500" />
                        <input
                          type="text"
                          value={searchQuery}
                          onChange={(e) => setSearchQuery(e.target.value)}
                          onKeyDown={(e) => e.key === 'Enter' && handleSemanticSearch()}
                          placeholder="输入搜索关键词，进行语义搜索..."
                          className="w-full pl-10 pr-4 py-2.5 rounded-lg bg-dark-800/60 border border-dark-700/50 text-dark-200 text-sm placeholder-dark-500 focus:outline-none focus:border-cyan-500/50 focus:ring-1 focus:ring-cyan-500/20"
                        />
                      </div>
                      <button
                        onClick={handleSemanticSearch}
                        disabled={searching || !searchQuery.trim()}
                        className="flex items-center gap-2 px-5 py-2.5 rounded-lg bg-cyan-600 hover:bg-cyan-500 text-white text-sm font-medium transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
                      >
                        {searching ? (
                          <Loader2 className="w-4 h-4 animate-spin" />
                        ) : (
                          <Sparkles className="w-4 h-4" />
                        )}
                        {searching ? '搜索中...' : '语义搜索'}
                      </button>
                    </div>

                    {searchError && (
                      <div className="mb-4 p-3 rounded-lg bg-red-500/10 border border-red-500/20 text-red-400 text-xs">
                        <AlertCircle className="w-4 h-4 inline mr-2" />
                        {searchError}
                      </div>
                    )}

                    {searchResults.length > 0 && (
                      <div className="space-y-2 max-h-[600px] overflow-auto">
                        <div className="flex items-center justify-between mb-2">
                          <span className="text-xs text-dark-400">
                            找到 {searchResults.length} 条相关结果
                          </span>
                          <span className="text-xs text-dark-500">
                            模型: {searchResults[0]?.model_name || selectedEmbedModel}
                          </span>
                        </div>
                        {searchResults.map((result, i) => (
                          <motion.div
                            key={result.id}
                            initial={{ opacity: 0, x: -10 }}
                            animate={{ opacity: 1, x: 0 }}
                            transition={{ delay: i * 0.03 }}
                            className="p-3 rounded-lg bg-dark-800/40 border border-dark-700/30 hover:border-cyan-500/20 transition-all group relative"
                          >
                            <button
                              onClick={() => handleDeleteEmbedding(result.id)}
                              className="absolute top-2 right-2 w-6 h-6 rounded-full bg-dark-700/60 hover:bg-red-500/80 flex items-center justify-center opacity-0 group-hover:opacity-100 transition-all"
                              title="删除此向量记录"
                            >
                              <X className="w-3.5 h-3.5 text-dark-400 hover:text-white" />
                            </button>
                            <div className="flex items-start gap-3">
                              <div className="flex-shrink-0 w-8 h-8 rounded-lg bg-cyan-500/10 flex items-center justify-center">
                                <span className="text-cyan-400 text-xs font-bold">#{i + 1}</span>
                              </div>
                              <div className="flex-1 min-w-0">
                                <p className="text-dark-200 text-sm leading-6 whitespace-pre-wrap select-all">
                                  {result.text_chunk}
                                </p>
                                <div className="flex items-center gap-4 mt-2 text-xs text-dark-500">
                                  <span>块 #{result.chunk_index}</span>
                                  <span>维度: {result.dimension}</span>
                                </div>
                              </div>
                              <div className="flex-shrink-0 text-right">
                                <div className="text-lg font-bold text-cyan-400">
                                  {(result.similarity * 100).toFixed(1)}%
                                </div>
                                <div className="text-xs text-dark-500">相似度</div>
                              </div>
                            </div>
                            <div className="mt-2 w-full bg-dark-800 rounded-full h-1.5 overflow-hidden">
                              <div
                                className="bg-cyan-500 h-1.5 rounded-full transition-all duration-500"
                                style={{ width: `${Math.max(result.similarity * 100, 2)}%` }}
                              />
                            </div>
                          </motion.div>
                        ))}
                      </div>
                    )}

                    {searchResults.length === 0 && searchQuery && !searching && !searchError && (
                      <div className="text-center py-6">
                        <Sparkles className="w-8 h-8 text-dark-600 mx-auto mb-2" />
                        <p className="text-dark-400 text-sm">输入关键词进行语义搜索</p>
                        <p className="text-dark-500 text-xs mt-1">需要先对转录文本进行向量化</p>
                      </div>
                    )}
                  </div>
                </motion.div>
              )}
            </motion.div>
          )}
        </AnimatePresence>

        <div className="glass-card mt-6">
          <button
            onClick={() => toggleSection('downloads')}
            className="w-full flex items-center justify-between p-5 text-sm font-semibold text-dark-200 hover:text-white transition-colors"
          >
            <span className="flex items-center gap-2">
              <FolderOpen className="w-4 h-4" />
              已下载文件 ({downloadFiles.length})
            </span>
            <div className="flex items-center gap-2">
              <button
                onClick={(e) => {
                  e.stopPropagation()
                  loadDownloadFiles()
                }}
                className="p-1.5 rounded-lg text-dark-400 hover:text-primary-400 hover:bg-primary-500/10 transition-all"
              >
                <RefreshCw className={`w-4 h-4 ${loadingFiles ? 'animate-spin' : ''}`} />
              </button>
              {expandedSections.downloads ? (
                <ChevronUp className="w-4 h-4" />
              ) : (
                <ChevronDown className="w-4 h-4" />
              )}
            </div>
          </button>
          {expandedSections.downloads && (
            <div className="px-5 pb-5">
              {downloadFiles.length === 0 ? (
                <div className="text-center py-8">
                  <HardDrive className="w-12 h-12 text-dark-600 mx-auto mb-3" />
                  <p className="text-dark-400 text-sm">暂无下载文件</p>
                  <p className="text-dark-500 text-xs mt-1">解析视频后点击下载，文件将显示在这里</p>
                </div>
              ) : (
                <div className="space-y-2">
                  {downloadFiles.map((file, i) => (
                    <motion.div
                      key={i}
                      initial={{ opacity: 0, x: -10 }}
                      animate={{ opacity: 1, x: 0 }}
                      transition={{ delay: i * 0.05 }}
                      className="flex items-center justify-between p-3 rounded-lg bg-dark-800/40 border border-dark-700/30 hover:border-primary-500/20 transition-all group"
                    >
                      <div className="flex items-center gap-3 min-w-0 flex-1">
                        <div className="flex-shrink-0 w-10 h-10 rounded-lg bg-primary-500/10 flex items-center justify-center">
                          <FileText className="w-5 h-5 text-primary-400" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="text-sm text-white truncate group-hover:text-primary-300 transition-colors">
                            {file.name}
                          </p>
                          <div className="flex items-center gap-3 text-xs text-dark-500 mt-0.5">
                            <span>{formatFileSize(file.size)}</span>
                            {file.is_dir && <span className="text-primary-400">文件夹</span>}
                          </div>
                        </div>
                      </div>
                      <div className="flex items-center gap-2">
                        <a
                          href={videoApi.downloadFile(file.name)}
                          download
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs text-primary-400 hover:text-primary-300 hover:bg-primary-500/10 transition-all"
                        >
                          <Download className="w-3.5 h-3.5" />
                          保存
                        </a>
                        <button
                          onClick={async () => {
                            if (!confirm(`确定删除 "${file.name}" 吗？`)) return
                            try {
                              await videoApi.deleteFile(file.name)
                              toast.success(`已删除 ${file.name}`)
                              loadDownloadFiles()
                            } catch (e: any) {
                              toast.error('删除失败: ' + (e?.response?.data?.detail || e.message))
                            }
                          }}
                          className="flex items-center justify-center w-7 h-7 rounded-lg text-dark-500 hover:text-red-400 hover:bg-red-500/10 transition-all"
                          title="删除"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </motion.div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

import { useState, useEffect, useCallback, useRef } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import {
  Brain,
  Plus,
  Trash2,
  Wifi,
  WifiOff,
  ChevronDown,
  Loader2,
  CheckCircle,
  XCircle,
  Eye,
  EyeOff,
  Sparkles,
  Type,
  Image,
  Video,
  X,
  Download,
  Mic,
  Search,
  HardDrive,
  RefreshCw,
} from 'lucide-react'
import { aiModelApi } from '../../services/api'
import { useAIModelStore } from '../../stores'
import toast from 'react-hot-toast'

interface Provider {
  id: string
  name: string
  base_url: string
}

interface ModelItem {
  id: string
  name: string
  type: string
  provider: string
  multimodal: boolean
}

interface ModelConfig {
  id: string
  name: string
  provider: string
  api_key: string
  model_id: string
  model_type: string
  is_active: boolean
  created_at: string
}

interface BuiltinModel {
  name: string
  sidecar_id?: string
  model_type: string
  dimension: number
  description: string
  hf_repo: string
  ms_repo: string
  loaded: boolean
  installed: boolean
}

interface DownloadTask {
  task_id: string
  status: string
  progress: number
  message: string
}

const MODEL_TYPE_ICONS: Record<string, any> = {
  text: Type,
  image: Image,
  video: Video,
  embedding: Search,
  asr: Mic,
}

const MODEL_TYPE_LABELS: Record<string, string> = {
  text: '文本模型',
  image: '图像模型',
  video: '视频/多模态',
  embedding: '嵌入模型',
  asr: 'ASR 语音模型',
}

export default function AIModelConfig() {
  const [providers, setProviders] = useState<Provider[]>([])
  const [configs, setConfigs] = useState<ModelConfig[]>([])
  const [showAddModal, setShowAddModal] = useState(false)
  const [selectedProvider, setSelectedProvider] = useState('')
  const [apiKey, setApiKey] = useState('')
  const [showApiKey, setShowApiKey] = useState(false)
  const [models, setModels] = useState<ModelItem[]>([])
  const [loadingModels, setLoadingModels] = useState(false)
  const [selectedModel, setSelectedModel] = useState<ModelItem | null>(null)
  const [testing, setTesting] = useState(false)
  const [testResult, setTestResult] = useState<boolean | null>(null)
  const [saving, setSaving] = useState(false)
  const { loadConfigs } = useAIModelStore()

  const [builtinModels, setBuiltinModels] = useState<BuiltinModel[]>([])
  const [loadingBuiltin, setLoadingBuiltin] = useState(false)
  const [downloadingModel, setDownloadingModel] = useState<string | null>(null)
  const [downloadTasks, setDownloadTasks] = useState<Record<string, DownloadTask>>({})
  const [downloadSource, setDownloadSource] = useState<Record<string, string>>({})
  const pollingRef = useRef<Record<string, ReturnType<typeof setInterval>>>({})

  useEffect(() => {
    loadProviders()
    loadConfigsList()
    loadBuiltinModels()
    return () => {
      Object.values(pollingRef.current).forEach(clearInterval)
    }
  }, [])

  const loadProviders = async () => {
    try {
      const res = await aiModelApi.getProviders()
      setProviders(res.data.providers || [])
    } catch {}
  }

  const loadConfigsList = async () => {
    try {
      const res = await aiModelApi.getConfigs()
      setConfigs(res.data.configs || [])
    } catch {}
  }

  const loadBuiltinModels = async () => {
    setLoadingBuiltin(true)
    try {
      const res = await aiModelApi.getBuiltinModels()
      setBuiltinModels(res.data.models || [])
    } catch {
      setBuiltinModels([
        { name: 'bge-base-zh-v1.5', model_type: 'embedding', dimension: 768, description: 'BGE 中文基础嵌入模型 (768维)', hf_repo: 'BAAI/bge-base-zh-v1.5', ms_repo: 'Xorbits/bge-base-zh-v1.5', loaded: false, installed: false },
        { name: 'Qwen3-Embedding-0.6B', model_type: 'embedding', dimension: 1024, description: 'Qwen3 嵌入模型 (1024维)', hf_repo: 'Qwen/Qwen3-Embedding-0.6B', ms_repo: 'Qwen/Qwen3-Embedding-0.6B', loaded: false, installed: false },
        { name: 'SenseVoice', model_type: 'asr', dimension: 0, description: '阿里 SenseVoice 语音识别模型', hf_repo: 'csukuangfj/sherpa-onnx-sensevoice-zh', ms_repo: 'xiaowangge/sherpa-onnx-sense-voice-small', loaded: false, installed: false },
        { name: 'Paraformer-zh', model_type: 'asr', dimension: 0, description: '阿里 Paraformer 中文语音识别模型', hf_repo: 'csukuangfj/sherpa-onnx-paraformer-zh-2023-09-14', ms_repo: 'pengzhendong/sherpa-onnx-paraformer-zh', loaded: false, installed: false },
        { name: 'Qwen3-ASR-1.7B', model_type: 'asr', dimension: 0, description: 'Qwen3 语音识别模型 (1.7B)', hf_repo: 'csukuangfj/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25', ms_repo: 'Qwen/Qwen3-ASR-1.7B', loaded: false, installed: false },
      ])
    } finally {
      setLoadingBuiltin(false)
    }
  }

  const handleDownloadModel = async (modelName: string) => {
    const model = builtinModels.find(m => m.name === modelName)
    let source = downloadSource[modelName] || 'huggingface'
    if (source === 'modelscope' && model && !model.ms_repo) {
      source = 'huggingface'
    }
    setDownloadingModel(modelName)
    try {
      const res = await aiModelApi.downloadModel(modelName, source)
      const taskId = res.data.task_id
      if (taskId) {
        setDownloadTasks(prev => ({ ...prev, [modelName]: { task_id: taskId, status: 'downloading', progress: 0, message: '开始下载...' } }))
        startPolling(modelName, taskId)
        toast.success(`开始下载 ${modelName}`)
      } else {
        const errMsg = res.data?.error || '未获取到下载任务ID'
        toast.error(`下载失败: ${errMsg}`)
        setDownloadingModel(null)
      }
    } catch (e: any) {
      const errMsg = e?.response?.data?.error || e?.message || '未知错误'
      toast.error(`下载失败: ${errMsg}`)
      setDownloadingModel(null)
    }
  }

  const startPolling = (modelName: string, taskId: string) => {
    if (pollingRef.current[modelName]) {
      clearInterval(pollingRef.current[modelName])
    }
    pollingRef.current[modelName] = setInterval(async () => {
      try {
        const res = await aiModelApi.getDownloadStatus(taskId)
        const task = res.data
        const errorMsg = (task.error && task.error !== 'null') ? task.error : (task.message && task.message !== 'null' ? task.message : '')
        setDownloadTasks(prev => ({
          ...prev,
          [modelName]: { task_id: taskId, status: task.status || 'downloading', progress: task.progress || 0, message: task.status === 'failed' ? errorMsg : (task.message || '') },
        }))
        if (task.status === 'completed') {
          clearInterval(pollingRef.current[modelName])
          delete pollingRef.current[modelName]
          setDownloadingModel(prev => prev === modelName ? null : prev)
          toast.success(`${modelName} 下载完成！`)
          loadBuiltinModels()
        } else if (task.status === 'failed') {
          clearInterval(pollingRef.current[modelName])
          delete pollingRef.current[modelName]
          setDownloadingModel(prev => prev === modelName ? null : prev)
          toast.error(`${modelName} 下载失败: ${errorMsg || '未知错误'}`)
        }
      } catch {
        clearInterval(pollingRef.current[modelName])
        delete pollingRef.current[modelName]
        setDownloadingModel(prev => prev === modelName ? null : prev)
      }
    }, 2000)
  }

  useEffect(() => {
    if (selectedProvider && selectedProvider !== 'builtin') {
      if (selectedProvider === 'ollama' || apiKey.trim()) {
        const timer = setTimeout(() => {
          loadModels()
        }, selectedProvider === 'ollama' ? 300 : 800)
        return () => clearTimeout(timer)
      } else {
        setModels([])
        setSelectedModel(null)
      }
    } else if (selectedProvider === 'builtin') {
      loadBuiltinModelsAsProviderModels()
    } else {
      setModels([])
      setSelectedModel(null)
    }
  }, [selectedProvider, apiKey])

  const loadBuiltinModelsAsProviderModels = async () => {
    setLoadingModels(true)
    try {
      const res = await aiModelApi.getProviderModels('builtin')
      const grouped = res.data.grouped || {}
      const allModels: ModelItem[] = []
      for (const [type, items] of Object.entries(grouped)) {
        for (const m of items as any[]) {
          allModels.push({
            id: m.id,
            name: m.name || m.id,
            type,
            provider: 'builtin',
            multimodal: false,
          })
        }
      }
      setModels(allModels)
    } catch {
      setModels([])
    } finally {
      setLoadingModels(false)
    }
  }

  const loadModels = async () => {
    if (!selectedProvider) return
    if (selectedProvider !== 'builtin' && selectedProvider !== 'ollama' && !apiKey.trim()) return
    setLoadingModels(true)
    setModels([])
    setSelectedModel(null)
    try {
      const res = await aiModelApi.getProviderModels(selectedProvider, selectedProvider === 'builtin' ? undefined : apiKey.trim())
      const grouped = res.data.grouped || {}
      const allModels: ModelItem[] = []
      for (const [type, items] of Object.entries(grouped)) {
        for (const m of items as any[]) {
          allModels.push({
            id: m.id,
            name: m.name || m.id,
            type,
            provider: selectedProvider,
            multimodal: m.multimodal || false,
          })
        }
      }
      setModels(allModels)
      if (allModels.length === 0 && res.data.error) {
        toast.error(res.data.error)
      } else if (allModels.length === 0) {
        toast.error('该供应商下没有可用模型')
      }
    } catch (e: any) {
      toast.error('加载模型列表失败: ' + (e.response?.data?.detail || e.message))
    } finally {
      setLoadingModels(false)
    }
  }

  const testConnection = async () => {
    if (!selectedProvider || !apiKey.trim() || !selectedModel) {
      toast.error('请先完成供应商、API Key 和模型选择')
      return
    }
    if (selectedProvider === 'builtin' || selectedProvider === 'ollama') {
      setTestResult(true)
      toast.success(selectedProvider === 'builtin' ? '内置模型无需测试连接' : 'Ollama 本地模型无需测试连接')
      return
    }
    setTesting(true)
    setTestResult(null)
    try {
      const res = await aiModelApi.testConnection(selectedProvider, apiKey.trim(), selectedModel.id)
      const connected = res.data.success
      setTestResult(connected)
      toast[connected ? 'success' : 'error'](
        connected ? '连接成功！' : '连接失败，请检查配置',
      )
    } catch {
      setTestResult(false)
      toast.error('连接测试失败')
    } finally {
      setTesting(false)
    }
  }

  const saveConfig = async () => {
    if (!selectedProvider || !selectedModel) {
      toast.error('请完成所有必填项')
      return
    }
    if (selectedProvider !== 'builtin' && selectedProvider !== 'ollama' && !apiKey.trim()) {
      toast.error('请输入 API Key')
      return
    }
    setSaving(true)
    try {
      await aiModelApi.createConfig({
        name: `${selectedModel.name} (${selectedProvider === 'builtin' ? '内置' : selectedProvider})`,
        provider: selectedProvider,
        api_key: selectedProvider === 'builtin' ? '' : apiKey.trim(),
        model_id: selectedModel.id,
        model_type: selectedModel.type,
      })
      toast.success('模型配置保存成功！')
      setShowAddModal(false)
      resetForm()
      loadConfigsList()
      loadConfigs()
    } catch (e: any) {
      toast.error('保存失败: ' + (e.response?.data?.detail || e.message))
    } finally {
      setSaving(false)
    }
  }

  const deleteConfig = async (id: string) => {
    if (!confirm('确定要删除此模型配置吗？')) return
    try {
      await aiModelApi.deleteConfig(id)
      toast.success('已删除')
      loadConfigsList()
      loadConfigs()
    } catch {
      toast.error('删除失败')
    }
  }

  const toggleConfig = async (id: string, isActive: boolean) => {
    try {
      await aiModelApi.updateConfig(id, { is_active: !isActive })
      loadConfigsList()
      loadConfigs()
    } catch {}
  }

  const handleToggleBuiltinModel = async (model: BuiltinModel) => {
    const config = configs.find(c => c.provider === 'builtin' && c.model_id === model.name && c.model_type === model.model_type)
    if (config) {
      try {
        if (config.is_active) {
          await aiModelApi.updateConfig(config.id, { is_active: false })
          loadConfigsList()
          loadConfigs()
          loadBuiltinModels()
        } else {
          await aiModelApi.updateConfig(config.id, { is_active: true })
          toast.success(`正在加载 ${model.name}...`)
          loadConfigsList()
          loadConfigs()
          pollModelLoaded(model.name)
        }
      } catch {}
    } else {
      try {
        await aiModelApi.createConfig({
          name: `${model.name} (内置)`,
          provider: 'builtin',
          api_key: '',
          model_id: model.name,
          model_type: model.model_type,
          is_active: true,
        })
        toast.success(`正在加载 ${model.name}...`)
        loadConfigsList()
        loadConfigs()
        pollModelLoaded(model.name)
      } catch (e: any) {
        toast.error('启用失败: ' + (e?.response?.data?.detail || e.message))
      }
    }
  }

  const pollModelLoaded = (modelName: string) => {
    let attempts = 0
    const maxAttempts = 30
    const interval = setInterval(async () => {
      attempts++
      try {
        const res = await aiModelApi.getBuiltinModels()
        const models: BuiltinModel[] = res.data.models || []
        const target = models.find(m => m.name === modelName)
        if (target && target.loaded) {
          clearInterval(interval)
          setBuiltinModels(models)
          loadConfigsList()
          loadConfigs()
          toast.success(`${modelName} 已加载完成`)
        } else {
          setBuiltinModels(models)
        }
      } catch {}
      if (attempts >= maxAttempts) {
        clearInterval(interval)
        loadBuiltinModels()
        toast(`${modelName} 加载超时，请稍后刷新查看`, { icon: '⏳' })
      }
    }, 2000)
  }

  const resetForm = () => {
    setSelectedProvider('')
    setApiKey('')
    setShowApiKey(false)
    setModels([])
    setSelectedModel(null)
    setTestResult(null)
  }

  const groupedModels = models.reduce(
    (acc, m) => {
      if (!acc[m.type]) acc[m.type] = []
      acc[m.type].push(m)
      return acc
    },
    {} as Record<string, ModelItem[]>,
  )

  const builtinEmbedding = builtinModels
    .filter(m => m.model_type === 'embedding')
    .sort((a, b) => {
      if (a.loaded !== b.loaded) return a.loaded ? -1 : 1
      if (a.installed !== b.installed) return a.installed ? -1 : 1
      return 0
    })
  const builtinAsr = builtinModels
    .filter(m => m.model_type === 'asr')
    .sort((a, b) => {
      if (a.loaded !== b.loaded) return a.loaded ? -1 : 1
      if (a.installed !== b.installed) return a.installed ? -1 : 1
      return 0
    })

  return (
    <div className="h-full overflow-auto p-8">
      <div className="max-w-5xl mx-auto">
        <div className="flex items-center justify-between mb-8">
          <div>
            <h1 className="text-3xl font-bold gradient-text mb-2">AI 模型配置</h1>
            <p className="text-dark-400">配置文本、图像、视频模型，支持多模型叠加</p>
          </div>
          <button onClick={() => setShowAddModal(true)} className="btn-primary flex items-center gap-2">
            <Plus className="w-5 h-5" />
            添加模型
          </button>
        </div>

        <div className="glass-card card-shine p-5 mb-6">
          <div className="flex items-center gap-3 mb-4">
            <div className="w-8 h-8 rounded-lg flex items-center justify-center bg-amber-500/20 text-amber-400">
              <HardDrive className="w-4 h-4" />
            </div>
            <h3 className="text-lg font-semibold text-white">内置模型</h3>
            <span className="text-xs text-dark-400">嵌入 & ASR 模型，本地推理</span>
            <div className="flex items-center gap-2 ml-2">
              {builtinModels.some(m => m.loaded) && (
                <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[10px] font-medium bg-green-500/15 text-green-400 border border-green-500/20">
                  <span className="w-1.5 h-1.5 rounded-full bg-green-400" />
                  {builtinModels.filter(m => m.loaded).length} 已加载
                </span>
              )}
              {builtinModels.some(m => m.installed && !m.loaded) && (
                <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded text-[10px] font-medium bg-amber-500/15 text-amber-400 border border-amber-500/20">
                  <span className="w-1.5 h-1.5 rounded-full bg-amber-400" />
                  {builtinModels.filter(m => m.installed && !m.loaded).length} 已安装
                </span>
              )}
            </div>
            <button
              onClick={loadBuiltinModels}
              disabled={loadingBuiltin}
              className="ml-auto p-1.5 rounded-lg text-dark-400 hover:text-white hover:bg-dark-700/50 transition-all"
            >
              <RefreshCw className={`w-4 h-4 ${loadingBuiltin ? 'animate-spin' : ''}`} />
            </button>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div>
              <div className="flex items-center gap-2 mb-3">
                <Search className="w-4 h-4 text-blue-400" />
                <span className="text-sm font-medium text-dark-200">嵌入模型</span>
                <span className="text-xs text-dark-500">({builtinEmbedding.filter(m => m.loaded).length}/{builtinEmbedding.length} 已加载)</span>
              </div>
              <div className="space-y-2">
                {builtinEmbedding.map(m => (
                  <BuiltinModelCard
                    key={m.name}
                    model={m}
                    downloading={downloadingModel === m.name}
                    downloadTask={downloadTasks[m.name]}
                    downloadSource={downloadSource[m.name] || 'huggingface'}
                    onSourceChange={(src) => setDownloadSource(prev => ({ ...prev, [m.name]: src }))}
                    onDownload={() => handleDownloadModel(m.name)}
                    isActive={configs.some(c => c.provider === 'builtin' && c.model_id === m.name && c.is_active && c.model_type === 'embedding')}
                    onToggle={() => handleToggleBuiltinModel(m)}
                  />
                ))}
              </div>
            </div>

            <div>
              <div className="flex items-center gap-2 mb-3">
                <Mic className="w-4 h-4 text-green-400" />
                <span className="text-sm font-medium text-dark-200">ASR 语音模型</span>
                <span className="text-xs text-dark-500">({builtinAsr.filter(m => m.loaded).length}/{builtinAsr.length} 已加载)</span>
              </div>
              <div className="space-y-2">
                {builtinAsr.map(m => (
                  <BuiltinModelCard
                    key={m.name}
                    model={m}
                    downloading={downloadingModel === m.name}
                    downloadTask={downloadTasks[m.name]}
                    downloadSource={downloadSource[m.name] || 'huggingface'}
                    onSourceChange={(src) => setDownloadSource(prev => ({ ...prev, [m.name]: src }))}
                    onDownload={() => handleDownloadModel(m.name)}
                    isActive={configs.some(c => c.provider === 'builtin' && c.model_id === m.name && c.is_active && c.model_type === 'asr')}
                    onToggle={() => handleToggleBuiltinModel(m)}
                  />
                ))}
              </div>
            </div>
          </div>
        </div>

        <div className="grid gap-4 mb-8">
          {/* 文本、图像、视频模型 - 保持原有逻辑 */}
          {['text', 'image', 'video'].map((type) => {
            const Icon = MODEL_TYPE_ICONS[type]
            const typeConfigs = configs.filter((c) => c.model_type === type)
            if (typeConfigs.length === 0) return null
            return (
              <div key={type} className="glass-card card-shine p-5">
                <div className="flex items-center gap-3 mb-4">
                  <div
                    className={`w-8 h-8 rounded-lg flex items-center justify-center ${
                      type === 'text'
                        ? 'bg-blue-500/20 text-blue-400'
                        : type === 'image'
                          ? 'bg-green-500/20 text-green-400'
                          : 'bg-purple-500/20 text-purple-400'
                    }`}
                  >
                    <Icon className="w-4 h-4" />
                  </div>
                  <h3 className="text-lg font-semibold text-white">{MODEL_TYPE_LABELS[type]}</h3>
                  <span className="text-xs text-dark-400">{typeConfigs.length} 个模型</span>
                </div>
                <div className="space-y-2">
                  {typeConfigs.map((c) => (
                    <div
                      key={c.id}
                      className="flex items-center justify-between p-3 rounded-xl bg-dark-800/40 border border-dark-700/30"
                    >
                      <div className="flex items-center gap-3">
                        <button
                          onClick={() => toggleConfig(c.id, c.is_active)}
                          className={`w-5 h-5 rounded-md border-2 flex items-center justify-center transition-all ${
                            c.is_active
                              ? 'bg-primary-500 border-primary-500'
                              : 'border-dark-500 hover:border-dark-400'
                          }`}
                        >
                          {c.is_active && <CheckCircle className="w-3.5 h-3.5 text-white" />}
                        </button>
                        <div>
                          <p className="text-sm font-medium text-white">{c.name}</p>
                          <p className="text-xs text-dark-400">
                            {c.provider === 'builtin' ? '内置' : c.provider} · {c.model_id}
                          </p>
                        </div>
                      </div>
                      <div className="flex items-center gap-2">
                        <span
                          className={`badge ${c.is_active ? 'bg-green-500/20 text-green-300' : 'bg-dark-600/30 text-dark-400'}`}
                        >
                          {c.is_active ? '已启用' : '已禁用'}
                        </span>
                        <button
                          onClick={() => deleteConfig(c.id)}
                          className="p-1.5 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all"
                        >
                          <Trash2 className="w-4 h-4" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )
          })}

          {/* 嵌入模型 - 显示所有内置模型 */}
          <div key="embedding" className="glass-card card-shine p-5">
            <div className="flex items-center gap-3 mb-4">
              <div className="w-8 h-8 rounded-lg flex items-center justify-center bg-amber-500/20 text-amber-400">
                <Search className="w-4 h-4" />
              </div>
              <h3 className="text-lg font-semibold text-white">{MODEL_TYPE_LABELS['embedding']}</h3>
              <span className="text-xs text-dark-400">
                {builtinEmbedding.filter(m => m.loaded).length} 已加载 / {builtinEmbedding.filter(m => m.installed).length} 已安装
              </span>
            </div>
            <div className="space-y-2">
              {builtinEmbedding.map((m) => {
                const config = configs.find(c => c.provider === 'builtin' && c.model_id === m.name && c.model_type === 'embedding')
                const isActive = config?.is_active || false
                const canToggle = m.installed || m.loaded
                return (
                  <div
                    key={m.name}
                    className={`flex items-center justify-between p-3 rounded-xl border transition-all ${
                      isActive
                        ? 'bg-primary-500/5 border-primary-500/30'
                        : m.loaded
                          ? 'bg-green-500/5 border-green-500/40'
                          : m.installed
                            ? 'bg-amber-500/5 border-amber-500/30'
                            : 'bg-dark-800/40 border-dark-700/30'
                    }`}
                  >
                    <div className="flex items-center gap-3">
                      <button
                        onClick={() => canToggle && handleToggleBuiltinModel(m)}
                        disabled={!canToggle}
                        className={`w-5 h-5 rounded-md border-2 flex items-center justify-center transition-all ${
                          isActive
                            ? 'bg-primary-500 border-primary-500'
                            : canToggle
                              ? 'border-dark-500 hover:border-primary-400 cursor-pointer'
                              : 'border-dark-700 cursor-not-allowed opacity-30'
                        }`}
                      >
                        {isActive && <CheckCircle className="w-3.5 h-3.5 text-white" />}
                      </button>
                      <div>
                        <div className="flex items-center gap-2">
                          <p className={`text-sm font-medium ${canToggle ? 'text-white' : 'text-dark-500'}`}>{m.name}</p>
                          {m.loaded && (
                            <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[10px] font-medium bg-green-500/20 text-green-300 border border-green-500/30">
                              <span className="w-1.5 h-1.5 rounded-full bg-green-400 animate-pulse" />
                              已加载
                            </span>
                          )}
                          {!m.loaded && m.installed && (
                            <span className="badge bg-amber-500/20 text-amber-300 text-[10px] border border-amber-500/30">已安装</span>
                          )}
                          {isActive && (
                            <span className="badge bg-primary-500/20 text-primary-300 text-[10px]">已启用</span>
                          )}
                        </div>
                        <p className="text-xs text-dark-400">{m.description}</p>
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      {config ? (
                        <>
                          <span
                            className={`badge ${isActive ? 'bg-green-500/20 text-green-300' : 'bg-dark-600/30 text-dark-400'}`}
                          >
                            {isActive ? '已启用' : '已禁用'}
                          </span>
                          <button
                            onClick={() => deleteConfig(config.id)}
                            className="p-1.5 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all"
                          >
                            <Trash2 className="w-4 h-4" />
                          </button>
                        </>
                      ) : canToggle ? (
                        <span className="text-xs text-dark-400">点击启用</span>
                      ) : (
                        <span className="text-xs text-dark-500">未安装</span>
                      )}
                    </div>
                  </div>
                )
              })}
            </div>
          </div>

          {/* ASR 语音模型 - 显示所有内置模型 */}
          <div key="asr" className="glass-card card-shine p-5">
            <div className="flex items-center gap-3 mb-4">
              <div className="w-8 h-8 rounded-lg flex items-center justify-center bg-teal-500/20 text-teal-400">
                <Mic className="w-4 h-4" />
              </div>
              <h3 className="text-lg font-semibold text-white">{MODEL_TYPE_LABELS['asr']}</h3>
              <span className="text-xs text-dark-400">
                {builtinAsr.filter(m => m.loaded).length} 已加载 / {builtinAsr.filter(m => m.installed).length} 已安装
              </span>
            </div>
            <div className="space-y-2">
              {builtinAsr.map((m) => {
                const config = configs.find(c => c.provider === 'builtin' && c.model_id === m.name && c.model_type === 'asr')
                const isActive = config?.is_active || false
                const canToggle = m.installed || m.loaded
                return (
                  <div
                    key={m.name}
                    className={`flex items-center justify-between p-3 rounded-xl border transition-all ${
                      isActive
                        ? 'bg-primary-500/5 border-primary-500/30'
                        : m.loaded
                          ? 'bg-green-500/5 border-green-500/40'
                          : m.installed
                            ? 'bg-amber-500/5 border-amber-500/30'
                            : 'bg-dark-800/40 border-dark-700/30'
                    }`}
                  >
                    <div className="flex items-center gap-3">
                      <button
                        onClick={() => canToggle && handleToggleBuiltinModel(m)}
                        disabled={!canToggle}
                        className={`w-5 h-5 rounded-md border-2 flex items-center justify-center transition-all ${
                          isActive
                            ? 'bg-primary-500 border-primary-500'
                            : canToggle
                              ? 'border-dark-500 hover:border-primary-400 cursor-pointer'
                              : 'border-dark-700 cursor-not-allowed opacity-30'
                        }`}
                      >
                        {isActive && <CheckCircle className="w-3.5 h-3.5 text-white" />}
                      </button>
                      <div>
                        <div className="flex items-center gap-2">
                          <p className={`text-sm font-medium ${canToggle ? 'text-white' : 'text-dark-500'}`}>{m.name}</p>
                          {m.loaded && (
                            <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[10px] font-medium bg-green-500/20 text-green-300 border border-green-500/30">
                              <span className="w-1.5 h-1.5 rounded-full bg-green-400 animate-pulse" />
                              已加载
                            </span>
                          )}
                          {!m.loaded && m.installed && (
                            <span className="badge bg-amber-500/20 text-amber-300 text-[10px] border border-amber-500/30">已安装</span>
                          )}
                          {isActive && (
                            <span className="badge bg-primary-500/20 text-primary-300 text-[10px]">已启用</span>
                          )}
                        </div>
                        <p className="text-xs text-dark-400">{m.description}</p>
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      {config ? (
                        <>
                          <span
                            className={`badge ${isActive ? 'bg-green-500/20 text-green-300' : 'bg-dark-600/30 text-dark-400'}`}
                          >
                            {isActive ? '已启用' : '已禁用'}
                          </span>
                          <button
                            onClick={() => deleteConfig(config.id)}
                            className="p-1.5 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all"
                          >
                            <Trash2 className="w-4 h-4" />
                          </button>
                        </>
                      ) : canToggle ? (
                        <span className="text-xs text-dark-400">点击启用</span>
                      ) : (
                        <span className="text-xs text-dark-500">未安装</span>
                      )}
                    </div>
                  </div>
                )
              })}
            </div>
          </div>
        </div>
      </div>

      <AnimatePresence>
        {showAddModal && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4"
            onClick={() => {
              setShowAddModal(false)
              resetForm()
            }}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.95 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.95 }}
              className="glass-card w-full max-w-2xl max-h-[90vh] overflow-auto p-6"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="flex items-center justify-between mb-6">
                <h2 className="text-xl font-bold text-white flex items-center gap-2">
                  <Sparkles className="w-5 h-5 text-primary-400" />
                  添加 AI 模型
                </h2>
                <button
                  onClick={() => {
                    setShowAddModal(false)
                    resetForm()
                  }}
                  className="p-2 rounded-lg text-dark-400 hover:text-white hover:bg-dark-700/50 transition-all"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>

              <div className="space-y-5">
                <div>
                  <label className="block text-sm font-medium text-dark-200 mb-2">模型供应商</label>
                  <div className="relative">
                    <select
                      value={selectedProvider}
                      onChange={(e) => {
                        setSelectedProvider(e.target.value)
                        setModels([])
                        setSelectedModel(null)
                        setTestResult(null)
                      }}
                      className="input-field appearance-none cursor-pointer"
                    >
                      <option value="">选择供应商...</option>
                      {providers.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                    <ChevronDown className="absolute right-4 top-1/2 -translate-y-1/2 w-4 h-4 text-dark-400 pointer-events-none" />
                  </div>
                </div>

                {selectedProvider && selectedProvider !== 'builtin' && selectedProvider !== 'ollama' && (
                  <div>
                    <label className="block text-sm font-medium text-dark-200 mb-2">API Key</label>
                    <div className="relative">
                      <input
                        type={showApiKey ? 'text' : 'password'}
                        value={apiKey}
                        onChange={(e) => {
                          setApiKey(e.target.value)
                          setSelectedModel(null)
                          setTestResult(null)
                        }}
                        placeholder="输入 API Key 后自动加载模型列表..."
                        className="input-field pr-12"
                      />
                      <button
                        onClick={() => setShowApiKey(!showApiKey)}
                        className="absolute right-4 top-1/2 -translate-y-1/2 text-dark-400 hover:text-dark-200"
                      >
                        {showApiKey ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
                      </button>
                    </div>
                    <p className="text-xs text-dark-500 mt-1">填入 API Key 后将自动加载模型列表</p>
                  </div>
                )}

                {selectedProvider === 'builtin' && (
                  <div className="p-3 rounded-xl bg-amber-500/5 border border-amber-500/20">
                    <p className="text-sm text-amber-300">内置模型无需 API Key，模型列表将在下方显示</p>
                  </div>
                )}

                {selectedProvider === 'ollama' && (
                  <div className="p-3 rounded-xl bg-blue-500/5 border border-blue-500/20">
                    <p className="text-sm text-blue-300">Ollama 本地运行无需 API Key，请确保 Ollama 服务已启动</p>
                  </div>
                )}

                {loadingModels && (
                  <div className="flex items-center justify-center gap-2 py-4">
                    <Loader2 className="w-5 h-5 animate-spin text-primary-400" />
                    <span className="text-dark-300 text-sm">正在加载模型列表...</span>
                  </div>
                )}

                {models.length > 0 && (
                  <div>
                    <label className="block text-sm font-medium text-dark-200 mb-3">
                      选择模型
                      <span className="text-dark-400 ml-2">
                        (共 {models.length} 个，按类型归类)
                      </span>
                    </label>
                    <div className="space-y-4 max-h-60 overflow-auto">
                      {['text', 'image', 'video', 'embedding', 'asr'].map((type) => {
                        const typeModels = groupedModels[type] || []
                        if (typeModels.length === 0) return null
                        const Icon = MODEL_TYPE_ICONS[type]
                        return (
                          <div key={type}>
                            <div className="flex items-center gap-2 mb-2">
                              <Icon className="w-4 h-4 text-dark-400" />
                              <span className="text-xs font-medium text-dark-300">
                                {MODEL_TYPE_LABELS[type]}
                              </span>
                              <span className="text-xs text-dark-500">({typeModels.length})</span>
                            </div>
                            <div className="grid grid-cols-1 gap-1">
                              {typeModels.map((m) => (
                                <button
                                  key={m.id}
                                  onClick={() => {
                                    setSelectedModel(m)
                                    setTestResult(null)
                                  }}
                                  className={`flex items-center justify-between p-2.5 rounded-lg text-left text-sm transition-all ${
                                    selectedModel?.id === m.id
                                      ? 'bg-primary-500/15 border border-primary-500/30 text-primary-300'
                                      : 'bg-dark-800/40 border border-dark-700/20 text-dark-300 hover:border-dark-600/40 hover:text-dark-200'
                                  }`}
                                >
                                  <span className="font-mono text-xs">{m.id}</span>
                                  {m.multimodal && (
                                    <span className="badge-video text-[10px]">多模态</span>
                                  )}
                                </button>
                              ))}
                            </div>
                          </div>
                        )
                      })}
                    </div>
                  </div>
                )}

                {selectedModel && (
                  <div className="flex items-center gap-3 p-4 rounded-xl bg-primary-500/5 border border-primary-500/20">
                    <div
                      className={`w-10 h-10 rounded-lg flex items-center justify-center ${
                        selectedModel.type === 'text'
                          ? 'bg-blue-500/20'
                          : selectedModel.type === 'image'
                            ? 'bg-green-500/20'
                            : selectedModel.type === 'video'
                              ? 'bg-purple-500/20'
                              : selectedModel.type === 'embedding'
                                ? 'bg-amber-500/20'
                                : 'bg-teal-500/20'
                      }`}
                    >
                      {(() => {
                        const Icon = MODEL_TYPE_ICONS[selectedModel.type] || Type
                        return <Icon className="w-5 h-5" />
                      })()}
                    </div>
                    <div className="flex-1">
                      <p className="text-sm font-medium text-white">{selectedModel.id}</p>
                      <p className="text-xs text-dark-400">
                        {MODEL_TYPE_LABELS[selectedModel.type] || selectedModel.type}
                        {selectedModel.multimodal ? ' · 多模态' : ''}
                      </p>
                    </div>
                  </div>
                )}

                {testResult !== null && (
                  <div
                    className={`flex items-center gap-2 p-3 rounded-xl ${
                      testResult
                        ? 'bg-green-500/10 border border-green-500/20 text-green-400'
                        : 'bg-red-500/10 border border-red-500/20 text-red-400'
                    }`}
                  >
                    {testResult ? (
                      <CheckCircle className="w-5 h-5" />
                    ) : (
                      <XCircle className="w-5 h-5" />
                    )}
                    <span className="text-sm">{testResult ? '连接测试成功！' : '连接测试失败，请检查配置'}</span>
                  </div>
                )}

                <div className="flex gap-3 pt-2">
                  {selectedProvider !== 'builtin' && selectedProvider !== 'ollama' && (
                    <button
                      onClick={testConnection}
                      disabled={!selectedModel || testing}
                      className="btn-secondary flex-1 flex items-center justify-center gap-2"
                    >
                      {testing ? (
                        <Loader2 className="w-4 h-4 animate-spin" />
                      ) : testResult ? (
                        <Wifi className="w-4 h-4" />
                      ) : (
                        <WifiOff className="w-4 h-4" />
                      )}
                      {testing ? '测试中...' : '测试连接'}
                    </button>
                  )}
                  <button
                    onClick={saveConfig}
                    disabled={!selectedModel || saving}
                    className="btn-primary flex-1 flex items-center justify-center gap-2"
                  >
                    {saving ? <Loader2 className="w-4 h-4 animate-spin" /> : <CheckCircle className="w-4 h-4" />}
                    {saving ? '保存中...' : '保存配置'}
                  </button>
                </div>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

function BuiltinModelCard({
  model,
  downloading,
  downloadTask,
  downloadSource,
  onSourceChange,
  onDownload,
  isActive,
  onToggle,
}: {
  model: BuiltinModel
  downloading: boolean
  downloadTask?: DownloadTask
  downloadSource: string
  onSourceChange: (src: string) => void
  onDownload: () => void
  isActive: boolean
  onToggle: () => void
}) {
  const isDownloading = downloading || (downloadTask && downloadTask.status === 'downloading')
  const isFailed = downloadTask?.status === 'failed'
  const isCompleted = downloadTask?.status === 'completed' || model.installed

  const borderClass = model.loaded
    ? 'bg-green-500/5 border-green-500/40'
    : model.installed
      ? 'bg-amber-500/5 border-amber-500/30'
      : isActive
        ? 'bg-primary-500/5 border-primary-500/30'
        : 'bg-dark-800/40 border-dark-700/20'

  return (
    <div className={`p-3 rounded-xl border transition-all ${borderClass}`}>
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-start gap-2 flex-1 min-w-0">
          {(model.installed || model.loaded) && (
            <button
              onClick={onToggle}
              className={`mt-0.5 w-5 h-5 rounded-md border-2 flex items-center justify-center shrink-0 transition-all ${
                isActive
                  ? 'bg-primary-500 border-primary-500'
                  : 'border-dark-500 hover:border-dark-400'
              }`}
              title={isActive ? '点击禁用' : '点击启用'}
            >
              {isActive && <CheckCircle className="w-3.5 h-3.5 text-white" />}
            </button>
          )}
          <div className="flex-1 min-w-0">
          <div className="flex items-center gap-2 flex-wrap">
            <p className="text-sm font-medium text-white truncate">{model.name}</p>
            {model.loaded && (
              <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[10px] font-medium bg-green-500/20 text-green-300 border border-green-500/30">
                <span className="w-1.5 h-1.5 rounded-full bg-green-400 animate-pulse" />
                已加载
              </span>
            )}
            {!model.loaded && model.installed && (
              <span className="badge bg-amber-500/20 text-amber-300 text-[10px] border border-amber-500/30">已安装</span>
            )}
            {isActive && (
              <span className="badge bg-primary-500/20 text-primary-300 text-[10px]">已启用</span>
            )}
          </div>
          <p className="text-xs text-dark-400 mt-0.5">{model.description}</p>
          {model.dimension > 0 && (
            <p className="text-xs text-dark-500 mt-0.5">{model.dimension} 维</p>
          )}
          </div>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          {!isCompleted && !isDownloading && !isFailed && (
            <div className="flex items-center gap-1">
              <select
                value={downloadSource}
                onChange={(e) => onSourceChange(e.target.value)}
                className="text-xs bg-dark-700 border border-dark-600 rounded px-1.5 py-1 text-dark-300"
              >
                <option value="huggingface">HuggingFace</option>
                <option value="modelscope" disabled={!model.ms_repo}>
                  ModelScope{!model.ms_repo ? ' (不支持)' : ''}
                </option>
              </select>
              <button
                onClick={onDownload}
                className="p-1.5 rounded-lg bg-primary-500/20 text-primary-400 hover:bg-primary-500/30 transition-all"
                title="下载模型"
              >
                <Download className="w-4 h-4" />
              </button>
            </div>
          )}
          {isCompleted && !model.loaded && (
            <CheckCircle className="w-5 h-5 text-amber-400" />
          )}
          {model.loaded && (
            <CheckCircle className="w-5 h-5 text-green-400" />
          )}
          {isDownloading && (
            <div className="flex items-center gap-2">
              <Loader2 className="w-4 h-4 animate-spin text-primary-400" />
              {downloadTask && (
                <div className="text-right">
                  <p className="text-xs font-medium text-primary-400">{downloadTask.progress}%</p>
                </div>
              )}
            </div>
          )}
          {isFailed && (
            <div className="flex items-center gap-1">
              <XCircle className="w-4 h-4 text-red-400" />
              <span className="text-[10px] text-red-400">失败</span>
              <button
                onClick={onDownload}
                className="p-1 rounded-lg bg-red-500/20 text-red-400 hover:bg-red-500/30 transition-all ml-1"
                title="重新下载"
              >
                <RefreshCw className="w-3 h-3" />
              </button>
            </div>
          )}
        </div>
      </div>
      {isDownloading && downloadTask && (
        <div className="mt-2">
          <div className="flex items-center justify-between mb-1">
            <span className="text-[10px] text-dark-400">
              {downloadTask.message || '下载中...'}
            </span>
            <span className="text-[10px] text-primary-400">{downloadTask.progress}%</span>
          </div>
          <div className="h-2 bg-dark-700 rounded-full overflow-hidden">
            <div
              className="h-full bg-gradient-to-r from-primary-500 to-primary-400 rounded-full transition-all duration-500 ease-out"
              style={{ width: `${Math.max(downloadTask.progress, 2)}%` }}
            />
          </div>
        </div>
      )}
      {isFailed && downloadTask?.message && (
        <div className="mt-2 p-2 rounded-lg bg-red-500/10 border border-red-500/20">
          <p className="text-[10px] text-red-400 break-all">{downloadTask.message}</p>
        </div>
      )}
    </div>
  )
}

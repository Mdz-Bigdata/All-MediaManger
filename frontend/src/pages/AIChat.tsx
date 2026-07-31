import { useState, useEffect, useRef, useCallback, useMemo } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { Prism as SyntaxHighlighter } from 'react-syntax-highlighter'
import { oneDark } from 'react-syntax-highlighter/dist/esm/styles/prism'
import prettier from 'prettier'
import {
  MessageSquare,
  Send,
  Trash2,
  Loader2,
  Bot,
  User,
  Sparkles,
  Settings,
  Puzzle,
  Plug,
  ChevronDown,
  Image,
  Video,
  Type,
  Mic,
  MicOff,
  Volume2,
  VolumeX,
  Paperclip,
  Wrench,
  CheckCircle2,
  XCircle,
  Zap,
  RefreshCw,
  Copy,
  Check,
} from 'lucide-react'
import { useChatStore, useAIModelStore } from '../stores'
import { aiModelApi, skillApi, mcpApi, chatApi } from '../services/api'
import toast from 'react-hot-toast'

interface ActiveSkill {
  id: number
  name: string
  is_active: boolean
  description?: string
}

interface ActiveMCP {
  id: number
  name: string
  is_active: boolean
  install_type?: string
}

interface MCPTool {
  name: string
  description?: string
  mcp_server?: string
  original_name?: string
  inputSchema?: any
}

interface ToolCallResult {
  server: string
  tool: string
  arguments: any
  result?: string
  error?: string
  status: 'pending' | 'running' | 'success' | 'error'
}

interface ParsedContent {
  text: string
  toolCalls: ToolCallResult[]
}

// 检测文本是否是代码块
function detectLanguage(text: string): string | null {
  const trimmed = text.trim()
  
  // Java 检测
  if (/public\s+class\s+\w+/.test(trimmed) || /public\s+static\s+void\s+main/.test(trimmed) || /import\s+java\./.test(trimmed)) {
    return 'java'
  }
  
  // Python 检测
  if (/def\s+\w+\s*\(/.test(trimmed) || /import\s+\w+/.test(trimmed) || /from\s+\w+\s+import/.test(trimmed)) {
    return 'python'
  }
  
  // Go 检测
  if (/package\s+\w+/.test(trimmed) || /func\s+\w+/.test(trimmed) || /import\s+"\w+"/.test(trimmed)) {
    return 'go'
  }
  
  // Rust 检测
  if (/fn\s+\w+/.test(trimmed) || /use\s+\w+::/.test(trimmed) || /impl\s+\w+/.test(trimmed)) {
    return 'rust'
  }
  
  // JavaScript/TypeScript 检测
  if (/const\s+\w+\s*=/.test(trimmed) || /function\s+\w+/.test(trimmed) || /import\s+.*from/.test(trimmed)) {
    if (/:\s*\w+/.test(trimmed) || /interface\s+\w+/.test(trimmed) || /type\s+\w+/.test(trimmed)) {
      return 'typescript'
    }
    return 'javascript'
  }
  
  // SQL 检测
  if (/SELECT\s+.*FROM/i.test(trimmed) || /INSERT\s+INTO/i.test(trimmed) || /CREATE\s+TABLE/i.test(trimmed)) {
    return 'sql'
  }
  
  // Bash/Shell 检测
  if (/#!\/bin\/bash/.test(trimmed) || /#!\/bin\/sh/.test(trimmed) || /^\$\s+/.test(trimmed)) {
    return 'bash'
  }
  
  // Kotlin 检测
  if (/fun\s+\w+/.test(trimmed) || /val\s+\w+/.test(trimmed) || /class\s+\w+\s*\(/.test(trimmed)) {
    return 'kotlin'
  }
  
  // C/C++ 检测
  if (/#include\s+<\w+>/.test(trimmed) || /int\s+main\s*\(/.test(trimmed)) {
    return 'cpp'
  }
  
  return null
}

// 自动包裹未格式化的代码块
function autoWrapCodeBlocks(content: string): string {
  let result = content
  
  // 查找可能的代码段（看起来像代码但没有被包裹的）
  // 这个模式会查找包含常见代码特征的段落
  const lines = result.split('\n')
  let inCodeBlock = false
  let codeBuffer: string[] = []
  let resultLines: string[] = []
  
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]
    
    // 检查是否是代码块开始/结束
    if (/^```[\w]*$/.test(line.trim())) {
      if (inCodeBlock) {
        // 结束代码块
        resultLines.push(line)
        inCodeBlock = false
      } else {
        // 开始代码块
        resultLines.push(line)
        inCodeBlock = true
      }
      continue
    }
    
    if (inCodeBlock) {
      resultLines.push(line)
      continue
    }
    
    // 检查当前行是否看起来像代码
    const isCodeLine = /^\s*(public|private|protected|class|def|fn|func|function|const|let|var|if|else|for|while|import|package|#include|#define)/.test(line) ||
                       /^\s*[\w\.]+\s*\(/.test(line) ||
                       /^\s*[\w\.]+\s*=/.test(line) ||
                       /^\s*--\s*/.test(line) || // SQL 注释
                       /^\s*\/\/\s*/.test(line) || // 单行注释
                       /^\s*\/\*/.test(line) || // 多行注释开始
                       /^\s*\*\//.test(line) || // 多行注释结束
                       /^\s*\*\s*/.test(line) // 多行注释内容
    
    if (isCodeLine || (codeBuffer.length > 0 && line.trim() !== '')) {
      codeBuffer.push(line)
    } else {
      if (codeBuffer.length > 0) {
        // 检查积累的行是否是代码
        const codeText = codeBuffer.join('\n')
        const detectedLang = detectLanguage(codeText)
        
        if (detectedLang && codeBuffer.length >= 2) {
          // 自动包裹代码块
          resultLines.push('```' + detectedLang)
          resultLines.push(...codeBuffer)
          resultLines.push('```')
        } else {
          // 不是代码，原样输出
          resultLines.push(...codeBuffer)
        }
        codeBuffer = []
      }
      resultLines.push(line)
    }
  }
  
  // 处理剩余的代码
  if (codeBuffer.length > 0) {
    const codeText = codeBuffer.join('\n')
    const detectedLang = detectLanguage(codeText)
    
    if (detectedLang && codeBuffer.length >= 2) {
      resultLines.push('```' + detectedLang)
      resultLines.push(...codeBuffer)
      resultLines.push('```')
    } else {
      resultLines.push(...codeBuffer)
    }
  }
  
  return resultLines.join('\n')
}

function parseToolCalls(content: string): ParsedContent {
  const toolCalls: ToolCallResult[] = []
  let text = content

  const jsonBlockRegex = /```json\s*\n?([\s\S]*?)\n?```/g
  let match

  while ((match = jsonBlockRegex.exec(content)) !== null) {
    try {
      const parsed = JSON.parse(match[1])
      if (parsed.tool_call && parsed.tool_call.server && parsed.tool_call.tool) {
        toolCalls.push({
          server: parsed.tool_call.server,
          tool: parsed.tool_call.tool,
          arguments: parsed.tool_call.arguments || {},
          status: 'pending',
        })
        text = text.replace(match[0], '')
      }
    } catch {}
  }

  const inlineRegex = /\{"tool_call":\s*\{[^}]+\}\}/g
  while ((match = inlineRegex.exec(content)) !== null) {
    try {
      const parsed = JSON.parse(match[0])
      if (parsed.tool_call && parsed.tool_call.server && parsed.tool_call.tool) {
        const alreadyFound = toolCalls.some(
          (tc) =>
            tc.server === parsed.tool_call.server &&
            tc.tool === parsed.tool_call.tool &&
            JSON.stringify(tc.arguments) === JSON.stringify(parsed.tool_call.arguments)
        )
        if (!alreadyFound) {
          toolCalls.push({
            server: parsed.tool_call.server,
            tool: parsed.tool_call.tool,
            arguments: parsed.tool_call.arguments || {},
            status: 'pending',
          })
          text = text.replace(match[0], '')
        }
      }
    } catch {}
  }

  return { text: text.trim(), toolCalls }
}

const RUNNABLE_LANGUAGES = [
  'sql', 'python', 'python3', 'py',
  'javascript', 'js', 'node',
  'typescript', 'ts',
  'bash', 'sh', 'shell', 'zsh',
  'java',
  'go', 'golang',
  'rust', 'rs',
  'ruby', 'rb',
  'php',
  'perl', 'pl',
  'lua',
  'r',
  'swift',
  'kotlin', 'kt',
  'c', 'cpp', 'c++', 'cc',
  'dart',
  'groovy',
  'scala',
]
const FORMATABLE_LANGUAGES = ['javascript', 'typescript', 'css', 'scss', 'less', 'json', 'html', 'xml', 'md', 'markdown', 'yaml', 'yml']

function simpleFormatCode(code: string, language: string): string {
  try {
    const lang = language.toLowerCase()
    
    if (lang === 'json') {
      return JSON.stringify(JSON.parse(code), null, 2)
    }
    
    if (lang === 'html' || lang === 'xml') {
      return code.replace(/></g, '>\n<').replace(/\s+$/g, '')
    }
    
    return code
  } catch {
    return code
  }
}

function CodeBlock({ language, code }: { language: string; code: string }) {
  const [running, setRunning] = useState(false)
  const [copied, setCopied] = useState(false)
  const [result, setResult] = useState<{ success: boolean; output: string; error: string } | null>(null)
  const [formattedCode, setFormattedCode] = useState(code)

  const normalizedLanguage = useMemo(() => {
    const lang = language.toLowerCase()
    const langMap: Record<string, string> = {
      'js': 'javascript',
      'ts': 'typescript',
      'py': 'python',
      'python3': 'python',
      'rb': 'ruby',
      'go': 'go',
      'golang': 'go',
      'rs': 'rust',
      'md': 'markdown',
      'yml': 'yaml',
      'sh': 'bash',
      'zsh': 'bash',
      'shell': 'bash',
      'kt': 'kotlin',
      'pl': 'perl',
      'cc': 'cpp',
      'c++': 'cpp',
      'node': 'javascript',
    }
    return langMap[lang] || lang
  }, [language])

  const isRunnable = RUNNABLE_LANGUAGES.includes(normalizedLanguage)
  const isFormatable = FORMATABLE_LANGUAGES.includes(normalizedLanguage)

  useEffect(() => {
    if (isFormatable) {
      setFormattedCode(simpleFormatCode(code, normalizedLanguage))
    } else {
      setFormattedCode(code)
    }
  }, [code, normalizedLanguage, isFormatable])

  const handleCopy = () => {
    navigator.clipboard.writeText(formattedCode)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }

  const handleRun = async () => {
    setRunning(true)
    setResult(null)
    try {
      const res = await chatApi.executeCode(formattedCode, normalizedLanguage)
      setResult(res.data)
    } catch (e: any) {
      setResult({ success: false, output: '', error: e?.response?.data?.error || e.message || '执行失败' })
    } finally {
      setRunning(false)
    }
  }

  return (
    <div className="relative group">
      <div className="flex items-center justify-between px-3 py-1.5 bg-dark-800/80 border border-b-0 border-dark-700/30 rounded-t-lg">
        <span className="text-[11px] text-dark-400 font-mono">{normalizedLanguage}</span>
        <div className="flex items-center gap-2">
          <button
            onClick={handleCopy}
            className="flex items-center gap-1 px-2 py-0.5 rounded text-[11px] font-medium bg-dark-700/50 text-dark-300 hover:bg-dark-700 transition-all"
            title={copied ? '已复制' : '复制代码'}
          >
            {copied ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
            {copied ? '已复制' : '复制'}
          </button>
          {isRunnable && (
            <button
              onClick={handleRun}
              disabled={running}
              className="flex items-center gap-1 px-2.5 py-0.5 rounded text-[11px] font-medium bg-primary-500/20 text-primary-300 hover:bg-primary-500/30 disabled:opacity-50 disabled:cursor-not-allowed transition-all"
            >
              {running ? (
                <>
                  <Loader2 className="w-3 h-3 animate-spin" />
                  运行中...
                </>
              ) : (
                <>
                  <Zap className="w-3 h-3" />
                  运行
                </>
              )}
            </button>
          )}
        </div>
      </div>
      <SyntaxHighlighter
        style={oneDark}
        language={normalizedLanguage}
        PreTag="div"
        customStyle={{
          margin: 0,
          borderRadius: '0 0 0.5rem 0.5rem',
          fontSize: '0.8rem',
          background: 'rgba(17, 24, 39, 0.8)',
          border: '1px solid rgba(55, 65, 81, 0.3)',
          borderTop: 'none',
        }}
        showLineNumbers
        wrapLines
        lineNumberStyle={{
          minWidth: '2.5rem',
          paddingRight: '1rem',
          textAlign: 'right',
          userSelect: 'none',
          color: 'rgba(156, 163, 175, 0.5)',
          borderRight: '1px solid rgba(55, 65, 81, 0.3)',
          marginRight: '1rem',
        }}
      >
        {formattedCode}
      </SyntaxHighlighter>
      {result && (
        <div className={`mt-1 p-3 rounded-lg text-xs font-mono whitespace-pre-wrap max-h-60 overflow-auto ${
          result.success
            ? 'bg-green-500/10 border border-green-500/20 text-green-300'
            : 'bg-red-500/10 border border-red-500/20 text-red-300'
        }`}>
          {result.success ? (
            result.output || '(无输出)'
          ) : (
            <>
              <div className="text-red-400 font-semibold mb-1">Error:</div>
              {result.error}
            </>
          )}
        </div>
      )}
    </div>
  )
}

function ToolCallCard({
  toolCall,
  onExecute,
}: {
  toolCall: ToolCallResult
  onExecute: (tc: ToolCallResult) => void
}) {
  const statusConfig = {
    pending: {
      icon: Wrench,
      color: 'text-yellow-400',
      bg: 'bg-yellow-500/10 border-yellow-500/20',
      label: '待执行',
    },
    running: {
      icon: Loader2,
      color: 'text-blue-400',
      bg: 'bg-blue-500/10 border-blue-500/20',
      label: '执行中...',
    },
    success: {
      icon: CheckCircle2,
      color: 'text-green-400',
      bg: 'bg-green-500/10 border-green-500/20',
      label: '执行成功',
    },
    error: {
      icon: XCircle,
      color: 'text-red-400',
      bg: 'bg-red-500/10 border-red-500/20',
      label: '执行失败',
    },
  }

  const config = statusConfig[toolCall.status]
  const StatusIcon = config.icon

  return (
    <motion.div
      initial={{ opacity: 0, y: 5, scale: 0.98 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      className={`rounded-xl border ${config.bg} p-3 my-2`}
    >
      <div className="flex items-center justify-between mb-2">
        <div className="flex items-center gap-2">
          <StatusIcon
            className={`w-4 h-4 ${config.color} ${
              toolCall.status === 'running' ? 'animate-spin' : ''
            }`}
          />
          <span className={`text-xs font-medium ${config.color}`}>{config.label}</span>
        </div>
        {toolCall.status === 'pending' && (
          <button
            onClick={() => onExecute(toolCall)}
            className="flex items-center gap-1 px-2.5 py-1 rounded-lg bg-primary-500/20 text-primary-300 text-xs hover:bg-primary-500/30 transition-all"
          >
            <Zap className="w-3 h-3" />
            执行
          </button>
        )}
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center gap-2 text-xs">
          <Plug className="w-3 h-3 text-dark-400" />
          <span className="text-dark-300">服务器:</span>
          <span className="text-white font-mono">{toolCall.server}</span>
        </div>
        <div className="flex items-center gap-2 text-xs">
          <Wrench className="w-3 h-3 text-dark-400" />
          <span className="text-dark-300">工具:</span>
          <span className="text-white font-mono">{toolCall.tool}</span>
        </div>
        {Object.keys(toolCall.arguments).length > 0 && (
          <div className="text-xs">
            <span className="text-dark-400">参数:</span>
            <pre className="mt-1 p-2 rounded-lg bg-dark-900/60 text-dark-200 font-mono text-[11px] overflow-x-auto max-h-24 overflow-y-auto">
              {JSON.stringify(toolCall.arguments, null, 2)}
            </pre>
          </div>
        )}
      </div>

      {toolCall.result && (
        <div className="mt-2">
          <span className="text-xs text-dark-400">结果:</span>
          <pre className="mt-1 p-2 rounded-lg bg-dark-900/60 text-green-300 font-mono text-[11px] overflow-x-auto max-h-40 overflow-y-auto whitespace-pre-wrap">
            {toolCall.result}
          </pre>
        </div>
      )}

      {toolCall.error && (
        <div className="mt-2">
          <span className="text-xs text-dark-400">错误:</span>
          <pre className="mt-1 p-2 rounded-lg bg-dark-900/60 text-red-300 font-mono text-[11px] overflow-x-auto max-h-24 overflow-y-auto whitespace-pre-wrap">
            {toolCall.error}
          </pre>
        </div>
      )}
    </motion.div>
  )
}

function MessageContent({
  content,
  toolCalls,
  onExecuteTool,
}: {
  content: string
  toolCalls: ToolCallResult[]
  onExecuteTool: (tc: ToolCallResult) => void
}) {
  // 自动包裹未格式化的代码块
  const processedContent = autoWrapCodeBlocks(content)
  const parsed = parseToolCalls(processedContent)
  const allToolCalls = [...toolCalls, ...parsed.toolCalls]

  return (
    <div className="text-sm leading-relaxed">
      {parsed.text && (
        <div className="prose prose-invert prose-sm max-w-none prose-p:text-dark-100 prose-headings:text-white prose-code:text-primary-300 prose-pre:bg-dark-900/60 prose-pre:border prose-pre:border-dark-700/30">
          <ReactMarkdown
            remarkPlugins={[remarkGfm]}
            components={{
              code({ node, className, children, ...props }) {
                const match = /language-(\w+)/.exec(className || '')
                const codeString = String(children).replace(/\n$/, '')
                if (match) {
                  return (
                    <CodeBlock language={match[1]} code={codeString} />
                  )
                }
                return (
                  <code className={className} {...props}>
                    {children}
                  </code>
                )
              },
            }}
          >{parsed.text}</ReactMarkdown>
        </div>
      )}
      {allToolCalls.map((tc, i) => (
        <ToolCallCard key={`${tc.server}-${tc.tool}-${i}`} toolCall={tc} onExecute={onExecuteTool} />
      ))}
    </div>
  )
}

export default function AIChat() {
  const { messages, loading, streamingContent, loadHistory, sendMessage, clearHistory, deleteMessage, deleteMessagesBatch, selectedIds, toggleSelect, selectAll, deselectAll } =
    useChatStore()
  const { activeModels, loadActiveModels } = useAIModelStore()
  const [input, setInput] = useState('')
  const [inputHistory, setInputHistory] = useState<string[]>([])
  const [historyIndex, setHistoryIndex] = useState(-1)
  const [savedInput, setSavedInput] = useState('')
  const [skills, setSkills] = useState<ActiveSkill[]>([])
  const [mcps, setMcps] = useState<ActiveMCP[]>([])
  const [mcpTools, setMcpTools] = useState<MCPTool[]>([])
  const [showContext, setShowContext] = useState(false)
  const [toolCallMap, setToolCallMap] = useState<Map<string, ToolCallResult[]>>(new Map())
  const [chatMode, setChatMode] = useState<'text' | 'voice'>('text')
  const [isRecording, setIsRecording] = useState(false)
  const [isTranscribing, setIsTranscribing] = useState(false)
  const [playingMessageId, setPlayingMessageId] = useState<string | null>(null)
  const [audioError, setAudioError] = useState<string | null>(null)
  const [selectMode, setSelectMode] = useState(false)
  const [confirmDelete, setConfirmDelete] = useState<{
    show: boolean
    message: string
    onConfirm: () => void
  }>({ show: false, message: '', onConfirm: () => {} })
  const messagesEndRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const mediaRecorderRef = useRef<MediaRecorder | null>(null)
  const audioChunksRef = useRef<Blob[]>([])
  const currentAudioRef = useRef<HTMLAudioElement | null>(null)

  useEffect(() => {
    loadHistory()
    loadActiveModels()
    loadContext()
  }, [])

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [messages, streamingContent])

  const loadContext = async () => {
    try {
      const [skillRes, mcpRes, toolsRes] = await Promise.all([
        skillApi.list(),
        mcpApi.list(),
        chatApi.getMcpTools().catch(() => ({ data: { tools: [] } })),
      ])
      setSkills((skillRes.data.skills || []).filter((s: any) => s.is_active))
      setMcps((mcpRes.data.mcps || []).filter((m: any) => m.is_active))
      setMcpTools(toolsRes.data.tools || [])
    } catch {}
  }

  const executeToolCall = useCallback(
    async (tc: ToolCallResult) => {
      const key = `${tc.server}::${tc.tool}::${JSON.stringify(tc.arguments)}`
      setToolCallMap((prev) => {
        const next = new Map(prev)
        const existing = next.get(key) || []
        const updated = existing.map((item) =>
          item.server === tc.server && item.tool === tc.tool ? { ...item, status: 'running' as const } : item
        )
        if (updated.length === 0) {
          updated.push({ ...tc, status: 'running' })
        }
        next.set(key, updated)
        return next
      })

      try {
        const res = await chatApi.executeTool(tc.server, tc.tool, tc.arguments)
        const result = res.data.result || JSON.stringify(res.data)

        setToolCallMap((prev) => {
          const next = new Map(prev)
          const existing = next.get(key) || []
          const updated = existing.map((item) =>
            item.server === tc.server && item.tool === tc.tool
              ? { ...item, status: 'success' as const, result }
              : item
          )
          next.set(key, updated)
          return next
        })

        toast.success(`工具 ${tc.tool} 执行成功`)
      } catch (e: any) {
        const error = e.message || '执行失败'

        setToolCallMap((prev) => {
          const next = new Map(prev)
          const existing = next.get(key) || []
          const updated = existing.map((item) =>
            item.server === tc.server && item.tool === tc.tool
              ? { ...item, status: 'error' as const, error }
              : item
          )
          next.set(key, updated)
          return next
        })

        toast.error(`工具 ${tc.tool} 执行失败: ${error}`)
      }
    },
    []
  )

  const autoExecuteToolCalls = useCallback(
    (content: string) => {
      const { toolCalls } = parseToolCalls(content)
      for (const tc of toolCalls) {
        if (tc.status === 'pending') {
          executeToolCall(tc)
        }
      }
    },
    [executeToolCall]
  )

  const handleSend = () => {
    if (!input.trim() || loading) return
    const msg = input.trim()
    sendMessage(msg)
    setInputHistory((prev) => {
      const filtered = prev.filter((h) => h !== msg)
      return [msg, ...filtered].slice(0, 100)
    })
    setHistoryIndex(-1)
    setSavedInput('')
    setInput('')
    if (inputRef.current) {
      inputRef.current.style.height = 'auto'
    }
  }

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      handleSend()
      return
    }

    const textarea = e.currentTarget as HTMLTextAreaElement
    const cursorAtStart = textarea.selectionStart === 0 && textarea.selectionEnd === 0
    const cursorAtEnd = textarea.selectionStart === textarea.value.length && textarea.selectionEnd === textarea.value.length

    if (e.key === 'ArrowUp' && cursorAtStart && inputHistory.length > 0) {
      e.preventDefault()
      if (historyIndex === -1) {
        setSavedInput(input)
        const newIndex = 0
        setHistoryIndex(newIndex)
        setInput(inputHistory[newIndex])
      } else if (historyIndex < inputHistory.length - 1) {
        const newIndex = historyIndex + 1
        setHistoryIndex(newIndex)
        setInput(inputHistory[newIndex])
      }
      return
    }

    if (e.key === 'ArrowDown' && cursorAtEnd && historyIndex !== -1) {
      e.preventDefault()
      if (historyIndex > 0) {
        const newIndex = historyIndex - 1
        setHistoryIndex(newIndex)
        setInput(inputHistory[newIndex])
      } else {
        setHistoryIndex(-1)
        setInput(savedInput)
      }
      return
    }
  }

  const handleInputChange = (e: React.ChangeEvent<HTMLTextAreaElement>) => {
    setInput(e.target.value)
    setHistoryIndex(-1)
    setSavedInput('')
    e.target.style.height = 'auto'
    e.target.style.height = Math.min(e.target.scrollHeight, 200) + 'px'
  }

  const stopCurrentAudio = useCallback(() => {
    if (currentAudioRef.current) {
      currentAudioRef.current.pause()
      currentAudioRef.current = null
    }
    setPlayingMessageId(null)
  }, [])

  const playTTS = useCallback(async (text: string, messageId: string) => {
    if (playingMessageId === messageId) {
      stopCurrentAudio()
      return
    }
    stopCurrentAudio()
    setPlayingMessageId(messageId)
    setAudioError(null)

    try {
      const cleanText = text.replace(/```[\s\S]*?```/g, '').replace(/`[^`]+`/g, '').replace(/\*\*[^*]+\*\*/g, '').replace(/[#*_~]/g, '').trim()
      if (!cleanText) {
        setPlayingMessageId(null)
        return
      }

      const res = await chatApi.tts(cleanText)
      const blob = new Blob([res.data], { type: 'audio/mpeg' })
      const url = URL.createObjectURL(blob)
      const audio = new Audio(url)
      currentAudioRef.current = audio

      audio.onended = () => {
        setPlayingMessageId(null)
        currentAudioRef.current = null
        URL.revokeObjectURL(url)
      }
      audio.onerror = () => {
        setPlayingMessageId(null)
        setAudioError('语音播放失败')
        currentAudioRef.current = null
        URL.revokeObjectURL(url)
      }

      await audio.play()
    } catch (e: any) {
      setPlayingMessageId(null)
      setAudioError('语音生成失败: ' + (e.message || '未知错误'))
    }
  }, [playingMessageId, stopCurrentAudio])

  const startRecording = useCallback(async () => {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      const mediaRecorder = new MediaRecorder(stream, { mimeType: 'audio/webm;codecs=opus' })
      mediaRecorderRef.current = mediaRecorder
      audioChunksRef.current = []

      mediaRecorder.ondataavailable = (e) => {
        if (e.data.size > 0) {
          audioChunksRef.current.push(e.data)
        }
      }

      mediaRecorder.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop())
        const audioBlob = new Blob(audioChunksRef.current, { type: 'audio/webm' })
        await transcribeAndSend(audioBlob)
      }

      mediaRecorder.start()
      setIsRecording(true)
      setAudioError(null)
    } catch (e: any) {
      setAudioError('无法访问麦克风: ' + (e.message || '请检查权限'))
    }
  }, [])

  const stopRecording = useCallback(() => {
    if (mediaRecorderRef.current && isRecording) {
      mediaRecorderRef.current.stop()
      setIsRecording(false)
    }
  }, [isRecording])

  const transcribeAndSend = useCallback(async (audioBlob: Blob) => {
    setIsTranscribing(true)
    try {
      const formData = new FormData()
      formData.append('audio', audioBlob, 'recording.webm')
      const res = await chatApi.transcribeAudio(formData)
      const text = res.data.text || ''
      if (text.trim()) {
        await sendMessage(text.trim())
        if (chatMode === 'voice') {
          setTimeout(() => {
            const lastMsg = useChatStore.getState().messages
            const lastAssistant = [...lastMsg].reverse().find((m) => m.role === 'assistant')
            if (lastAssistant) {
              playTTS(lastAssistant.content, lastAssistant.id || String(lastMsg.length - 1))
            }
          }, 2000)
        }
      } else {
        toast.error('未能识别语音内容')
      }
    } catch (e: any) {
      toast.error('语音识别失败: ' + (e.message || '未知错误'))
    } finally {
      setIsTranscribing(false)
    }
  }, [chatMode, sendMessage, playTTS])

  const toggleRecording = useCallback(() => {
    if (isRecording) {
      stopRecording()
    } else {
      startRecording()
    }
  }, [isRecording, startRecording, stopRecording])

  useEffect(() => {
    return () => {
      stopCurrentAudio()
      if (mediaRecorderRef.current && isRecording) {
        mediaRecorderRef.current.stop()
      }
    }
  }, [stopCurrentAudio, isRecording])

  const modelTypeIcons: Record<string, any> = { text: Type, image: Image, video: Video }
  const modelTypeLabels: Record<string, string> = {
    text: '文本',
    image: '图像',
    video: '视频',
  }

  const getToolCallsForMessage = (msgIndex: number, content: string): ToolCallResult[] => {
    const { toolCalls } = parseToolCalls(content)
    const extraCalls: ToolCallResult[] = []
    toolCallMap.forEach((calls) => {
      for (const tc of calls) {
        const alreadyInParsed = toolCalls.some(
          (pc) => pc.server === tc.server && pc.tool === tc.tool
        )
        if (!alreadyInParsed) {
          extraCalls.push(tc)
        }
      }
    })
    return [...toolCalls, ...extraCalls]
  }

  return (
    <div className="h-full flex flex-col bg-dark-950">
      <div className="flex-shrink-0 border-b border-dark-700/50 px-6 py-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 gradient-bg rounded-xl flex items-center justify-center shadow-lg shadow-primary-500/20">
              <Bot className="w-5 h-5 text-white" />
            </div>
            <div>
              <h1 className="text-lg font-bold text-white">AI 对话</h1>
              <p className="text-xs text-dark-400">
                使用已配置的模型、Skill 和 MCP 进行智能对话
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            {selectMode ? (
              <>
                <button
                  onClick={() => {
                    selectAll()
                  }}
                  className="btn-secondary text-sm px-3 py-2 flex items-center gap-1.5"
                >
                  <CheckCircle2 className="w-4 h-4" />
                  全选
                </button>
                <button
                  onClick={() => {
                    if (selectedIds.size > 0) {
                      setConfirmDelete({
                        show: true,
                        message: `确定要删除选中的 ${selectedIds.size} 条消息吗？`,
                        onConfirm: async () => {
                          await deleteMessagesBatch(Array.from(selectedIds))
                          setSelectMode(false)
                        }
                      })
                    }
                  }}
                  disabled={selectedIds.size === 0}
                  className="p-2 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all disabled:opacity-50 disabled:cursor-not-allowed"
                  title="删除选中"
                >
                  <Trash2 className="w-5 h-5" />
                </button>
                <button
                  onClick={() => {
                    setSelectMode(false)
                    deselectAll()
                  }}
                  className="btn-secondary text-sm px-3 py-2 flex items-center gap-1.5"
                >
                  取消
                </button>
              </>
            ) : (
              <>
                <button
                  onClick={loadContext}
                  className="p-2 rounded-lg text-dark-400 hover:text-primary-300 hover:bg-primary-500/10 transition-all"
                  title="刷新上下文"
                >
                  <RefreshCw className="w-4 h-4" />
                </button>
                <button
                  onClick={() => setShowContext(!showContext)}
                  className="btn-secondary text-sm px-3 py-2 flex items-center gap-1.5"
                >
                  <Sparkles className="w-4 h-4" />
                  上下文
                  <ChevronDown
                    className={`w-3 h-3 transition-transform ${showContext ? 'rotate-180' : ''}`}
                  />
                </button>
                <button
                  onClick={() => setSelectMode(true)}
                  className="btn-secondary text-sm px-3 py-2 flex items-center gap-1.5"
                  title="选择删除"
                >
                  <CheckCircle2 className="w-4 h-4" />
                  选择
                </button>
                <button
                  onClick={() => {
                    if (confirm('确定要清空对话记录吗？')) clearHistory()
                  }}
                  className="p-2 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all"
                  title="清空全部"
                >
                  <Trash2 className="w-5 h-5" />
                </button>
              </>
            )}
          </div>
        </div>

        <AnimatePresence>
          {showContext && (
            <motion.div
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: 'auto' }}
              exit={{ opacity: 0, height: 0 }}
              className="mt-4 space-y-3 overflow-hidden"
            >
              <div className="glass-card card-shine p-4">
                <h4 className="text-xs font-semibold text-dark-300 uppercase tracking-wider mb-3 flex items-center gap-2">
                  <Settings className="w-3.5 h-3.5" />
                  活跃模型
                </h4>
                <div className="flex flex-wrap gap-2">
                  {['text', 'image', 'video'].map((type) => {
                    const models = activeModels[type as keyof typeof activeModels] || []
                    if (models.length === 0) return null
                    const Icon = modelTypeIcons[type]
                    return models.map((m: any) => (
                      <span
                        key={m.id}
                        className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs border ${
                          type === 'text'
                            ? 'bg-blue-500/10 border-blue-500/20 text-blue-300'
                            : type === 'image'
                              ? 'bg-green-500/10 border-green-500/20 text-green-300'
                              : 'bg-purple-500/10 border-purple-500/20 text-purple-300'
                        }`}
                      >
                        <Icon className="w-3 h-3" />
                        {m.name}
                      </span>
                    ))
                  })}
                  {Object.values(activeModels).every((arr) => arr.length === 0) && (
                    <span className="text-xs text-dark-500">暂无活跃模型，请先在设置中配置</span>
                  )}
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="glass-card card-shine p-4">
                  <h4 className="text-xs font-semibold text-dark-300 uppercase tracking-wider mb-3 flex items-center gap-2">
                    <Puzzle className="w-3.5 h-3.5" />
                    活跃 Skill ({skills.length})
                  </h4>
                  {skills.length === 0 ? (
                    <p className="text-xs text-dark-500">暂无活跃 Skill</p>
                  ) : (
                    <div className="space-y-1.5">
                      {skills.map((s) => (
                        <div
                          key={s.id}
                          className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-primary-500/10 border border-primary-500/10"
                        >
                          <Puzzle className="w-3 h-3 text-primary-400" />
                          <span className="text-xs text-primary-300 font-medium">{s.name}</span>
                          {s.description && (
                            <span className="text-[10px] text-dark-400 truncate max-w-[120px]">
                              {s.description}
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
                <div className="glass-card card-shine p-4">
                  <h4 className="text-xs font-semibold text-dark-300 uppercase tracking-wider mb-3 flex items-center gap-2">
                    <Plug className="w-3.5 h-3.5" />
                    活跃 MCP ({mcps.length})
                  </h4>
                  {mcps.length === 0 ? (
                    <p className="text-xs text-dark-500">暂无活跃 MCP</p>
                  ) : (
                    <div className="space-y-1.5">
                      {mcps.map((m) => (
                        <div
                          key={m.id}
                          className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-green-500/10 border border-green-500/10"
                        >
                          <Plug className="w-3 h-3 text-green-400" />
                          <span className="text-xs text-green-300 font-medium">{m.name}</span>
                          <span className="text-[10px] text-dark-500 uppercase">
                            {m.install_type}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              {mcpTools.length > 0 && (
                <div className="glass-card card-shine p-4">
                  <h4 className="text-xs font-semibold text-dark-300 uppercase tracking-wider mb-3 flex items-center gap-2">
                    <Wrench className="w-3.5 h-3.5" />
                    可用 MCP 工具 ({mcpTools.length})
                  </h4>
                  <div className="grid grid-cols-1 gap-1.5 max-h-48 overflow-y-auto">
                    {mcpTools.map((tool, i) => (
                      <div
                        key={i}
                        className="flex items-start gap-2 px-2.5 py-2 rounded-lg bg-dark-800/40 border border-dark-700/20"
                      >
                        <Wrench className="w-3 h-3 text-amber-400 mt-0.5 flex-shrink-0" />
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="text-xs text-amber-300 font-mono font-medium">
                              {tool.name}
                            </span>
                            {tool.mcp_server && (
                              <span className="text-[10px] text-dark-500">
                                @{tool.mcp_server}
                              </span>
                            )}
                          </div>
                          {tool.description && (
                            <p className="text-[10px] text-dark-400 mt-0.5 line-clamp-2">
                              {tool.description}
                            </p>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      <div className="flex-1 overflow-auto px-6 py-4">
        {messages.length === 0 && !loading ? (
          <div className="h-full flex flex-col items-center justify-center">
            <div className="w-20 h-20 gradient-bg rounded-2xl flex items-center justify-center shadow-xl shadow-primary-500/20 mb-6 animate-float">
              <Sparkles className="w-10 h-10 text-white" />
            </div>
            <h2 className="text-2xl font-bold gradient-text mb-2">开始对话</h2>
            <p className="text-dark-400 text-center max-w-md">
              输入消息开始与 AI 对话，系统将自动使用已配置的模型、Skill 和 MCP
            </p>
            <div className="flex flex-wrap gap-2 mt-8 max-w-lg justify-center">
              {[
                '帮我分析一段视频内容',
                '生成一张图片',
                '总结这篇文章',
                '翻译这段文字',
              ].map((prompt) => (
                <button
                  key={prompt}
                  onClick={() => setInput(prompt)}
                  className="px-4 py-2 rounded-xl bg-dark-800/60 border border-dark-700/30 text-dark-300 text-sm hover:border-primary-500/30 hover:text-primary-300 transition-all"
                >
                  {prompt}
                </button>
              ))}
            </div>
          </div>
        ) : (
          <div className="max-w-4xl mx-auto space-y-4 pb-4">
            {messages.map((msg, i) => {
              const msgId = msg.id || ''
              const canDelete = !!msg.id
              return (
              <motion.div
                key={msg.id || i}
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                className={`flex gap-3 ${msg.role === 'user' ? 'justify-end' : 'justify-start'} group relative`}
              >
                {selectMode && canDelete && (
                  <button
                    onClick={() => toggleSelect(msgId)}
                    className={`absolute ${msg.role === 'user' ? 'right-0' : 'left-0'} top-1/2 -translate-y-1/2 w-6 h-6 flex items-center justify-center rounded-full border-2 transition-all ${
                      selectedIds.has(msgId)
                        ? 'bg-primary-500 border-primary-500 text-white'
                        : 'bg-dark-700 border-dark-600 text-dark-400 hover:border-primary-400'
                    }`}
                    style={{ marginLeft: msg.role === 'assistant' ? '-30px' : 'auto', marginRight: msg.role === 'user' ? '-30px' : 'auto' }}
                  >
                    {selectedIds.has(msgId) && <CheckCircle2 className="w-3 h-3" />}
                  </button>
                )}
                {msg.role === 'assistant' && (
                  <div className="flex-shrink-0 w-8 h-8 gradient-bg rounded-lg flex items-center justify-center mt-1">
                    <Bot className="w-4 h-4 text-white" />
                  </div>
                )}
                <div
                  className={`max-w-[75%] relative ${
                    msg.role === 'user' ? 'chat-bubble-user' : 'chat-bubble-ai'
                  }`}
                >
                  {!selectMode && canDelete && (
                    <button
                      onClick={() => {
                        setConfirmDelete({
                          show: true,
                          message: '确定要删除这条消息吗？',
                          onConfirm: async () => {
                            await deleteMessage(msgId)
                          }
                        })
                      }}
                      className="absolute -top-2 -right-2 w-6 h-6 flex items-center justify-center rounded-full bg-dark-800 text-dark-400 hover:bg-red-500/20 hover:text-red-400 opacity-0 group-hover:opacity-100 transition-all border border-dark-700"
                      title="删除"
                    >
                      <XCircle className="w-3 h-3" />
                    </button>
                  )}
                  {msg.role === 'user' ? (
                    <p className="text-sm leading-relaxed whitespace-pre-wrap">{msg.content}</p>
                  ) : (
                    <div>
                      <MessageContent
                        content={msg.content}
                        toolCalls={getToolCallsForMessage(i, msg.content)}
                        onExecuteTool={executeToolCall}
                      />
                      {chatMode === 'voice' && (
                        <button
                          onClick={() => playTTS(msg.content, msgId || String(i))}
                          className="mt-2 flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-primary-500/10 border border-primary-500/20 text-primary-300 text-xs hover:bg-primary-500/20 transition-all"
                        >
                          {playingMessageId === (msgId || String(i)) ? (
                            <>
                              <VolumeX className="w-3.5 h-3.5" />
                              停止播放
                            </>
                          ) : (
                            <>
                              <Volume2 className="w-3.5 h-3.5" />
                              语音播放
                            </>
                          )}
                        </button>
                      )}
                    </div>
                  )}
                  {msg.model_id && (
                    <p className="text-[10px] text-dark-500 mt-2">模型: {msg.model_id}</p>
                  )}
                </div>
                {msg.role === 'user' && (
                  <div className="flex-shrink-0 w-8 h-8 bg-dark-700 rounded-lg flex items-center justify-center mt-1">
                    <User className="w-4 h-4 text-dark-300" />
                  </div>
                )}
              </motion.div>
              )
            })}

            {loading && streamingContent && (
              <motion.div
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                className="flex gap-3"
              >
                <div className="flex-shrink-0 w-8 h-8 gradient-bg rounded-lg flex items-center justify-center mt-1">
                  <Bot className="w-4 h-4 text-white" />
                </div>
                <div className="chat-bubble-ai max-w-[75%]">
                  <MessageContent
                    content={streamingContent}
                    toolCalls={[]}
                    onExecuteTool={executeToolCall}
                  />
                  <span className="typing-cursor" />
                </div>
              </motion.div>
            )}

            {loading && !streamingContent && (
              <motion.div
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                className="flex gap-3"
              >
                <div className="flex-shrink-0 w-8 h-8 gradient-bg rounded-lg flex items-center justify-center mt-1">
                  <Bot className="w-4 h-4 text-white" />
                </div>
                <div className="chat-bubble-ai">
                  <div className="flex items-center gap-2">
                    <Loader2 className="w-4 h-4 animate-spin text-primary-400" />
                    <span className="text-sm text-dark-400">思考中...</span>
                  </div>
                </div>
              </motion.div>
            )}

            <div ref={messagesEndRef} />
          </div>
        )}
      </div>

      <div className="flex-shrink-0 border-t border-dark-700/50 px-6 py-4">
        <div className="max-w-4xl mx-auto">
          {audioError && (
            <div className="mb-2 px-3 py-2 rounded-lg bg-red-500/10 border border-red-500/20 text-red-300 text-xs">
              {audioError}
            </div>
          )}
          {isTranscribing && (
            <div className="mb-2 px-3 py-2 rounded-lg bg-blue-500/10 border border-blue-500/20 text-blue-300 text-xs flex items-center gap-2">
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
              正在识别语音...
            </div>
          )}
          <div className="glass-card flex items-end gap-3 p-3">
            <div className="flex items-center gap-1 flex-shrink-0">
              <button
                onClick={() => setChatMode(chatMode === 'text' ? 'voice' : 'text')}
                className={`p-2 rounded-lg transition-all ${
                  chatMode === 'voice'
                    ? 'bg-primary-500/20 text-primary-300'
                    : 'text-dark-400 hover:text-dark-200 hover:bg-dark-700/50'
                }`}
                title={chatMode === 'text' ? '切换到语音模式' : '切换到文本模式'}
              >
                {chatMode === 'voice' ? (
                  <Mic className="w-5 h-5" />
                ) : (
                  <Type className="w-5 h-5" />
                )}
              </button>
              <button
                onClick={toggleRecording}
                disabled={isTranscribing}
                className={`p-2 rounded-lg transition-all ${
                  isRecording
                    ? 'bg-red-500/20 text-red-400 animate-pulse'
                    : chatMode === 'voice'
                      ? 'text-dark-300 hover:text-red-400 hover:bg-red-500/10'
                      : 'text-dark-400 hover:text-dark-200 hover:bg-dark-700/50'
                }`}
                title={isRecording ? '停止录音' : '开始录音'}
              >
                {isRecording ? <MicOff className="w-5 h-5" /> : <Mic className="w-5 h-5" />}
              </button>
            </div>
            <textarea
              ref={inputRef}
              value={input}
              onChange={handleInputChange}
              onKeyDown={handleKeyDown}
              placeholder={
                chatMode === 'voice'
                  ? '语音模式：点击麦克风录音，或输入文字...'
                  : '输入消息... (Enter 发送, Shift+Enter 换行, ↑↓ 翻阅历史)'
              }
              rows={1}
              className="flex-1 bg-transparent border-none outline-none text-white placeholder-dark-500 resize-none text-sm leading-relaxed max-h-[200px] py-2"
            />
            <button
              onClick={handleSend}
              disabled={!input.trim() || loading}
              className={`p-2.5 rounded-xl flex-shrink-0 transition-all ${
                input.trim() && !loading
                  ? 'gradient-bg text-white shadow-lg shadow-primary-500/20 hover:opacity-90 active:scale-95'
                  : 'bg-dark-700/50 text-dark-500 cursor-not-allowed'
              }`}
            >
              <Send className="w-5 h-5" />
            </button>
          </div>
          <div className="flex items-center justify-between mt-2 px-1">
            <div className="flex items-center gap-2">
              <span className={`px-2 py-0.5 rounded-full text-[10px] ${
                chatMode === 'voice'
                  ? 'bg-red-500/10 text-red-300'
                  : 'bg-blue-500/10 text-blue-300'
              }`}>
                {chatMode === 'voice' ? (
                  <><Mic className="w-3 h-3 mr-1 inline" />语音模式</>
                ) : (
                  <><Type className="w-3 h-3 mr-1 inline" />文本模式</>
                )}
              </span>
              {activeModels.text?.length > 0 && (
                <span className="badge-text text-[10px]">
                  <Type className="w-3 h-3 mr-1" />
                  文本
                </span>
              )}
              {activeModels.image?.length > 0 && (
                <span className="badge-image text-[10px]">
                  <Image className="w-3 h-3 mr-1" />
                  图像
                </span>
              )}
              {activeModels.video?.length > 0 && (
                <span className="badge-video text-[10px]">
                  <Video className="w-3 h-3 mr-1" />
                  视频
                </span>
              )}
              {skills.length > 0 && (
                <span className="px-2 py-0.5 rounded-full bg-primary-500/10 text-primary-300 text-[10px]">
                  <Puzzle className="w-3 h-3 mr-1 inline" />
                  {skills.length} Skill
                </span>
              )}
              {mcps.length > 0 && (
                <span className="px-2 py-0.5 rounded-full bg-green-500/10 text-green-300 text-[10px]">
                  <Plug className="w-3 h-3 mr-1 inline" />
                  {mcps.length} MCP
                </span>
              )}
              {mcpTools.length > 0 && (
                <span className="px-2 py-0.5 rounded-full bg-amber-500/10 text-amber-300 text-[10px]">
                  <Wrench className="w-3 h-3 mr-1 inline" />
                  {mcpTools.length} 工具
                </span>
              )}
            </div>
            <span className="text-[10px] text-dark-500">
              {chatMode === 'voice' ? '语音自动回复' : '按 Enter 发送'}
            </span>
          </div>
        </div>
      </div>

      <AnimatePresence>
        {confirmDelete.show && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
            onClick={() => setConfirmDelete({ ...confirmDelete, show: false })}
          >
            <motion.div
              initial={{ scale: 0.9, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.9, opacity: 0 }}
              className="bg-dark-900 border border-dark-700 rounded-2xl p-6 max-w-sm w-full shadow-2xl"
              onClick={(e) => e.stopPropagation()}
            >
              <h3 className="text-lg font-semibold text-white mb-2">确认删除</h3>
              <p className="text-dark-300 mb-6">{confirmDelete.message}</p>
              <div className="flex gap-3 justify-end">
                <button
                  onClick={() => setConfirmDelete({ ...confirmDelete, show: false })}
                  className="btn-secondary px-4 py-2"
                >
                  取消
                </button>
                <button
                  onClick={async () => {
                    await confirmDelete.onConfirm()
                    setConfirmDelete({ ...confirmDelete, show: false })
                  }}
                  className="px-4 py-2 rounded-lg bg-red-500/20 text-red-300 border border-red-500/30 hover:bg-red-500/30 transition-all font-medium"
                >
                  确认删除
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

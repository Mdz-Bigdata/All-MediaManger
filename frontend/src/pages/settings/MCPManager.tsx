import { useState, useEffect } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import {
  Plug,
  Plus,
  Trash2,
  ToggleLeft,
  ToggleRight,
  Code,
  Package,
  Loader2,
  X,
  CheckCircle,
  Copy,
} from 'lucide-react'
import { mcpApi } from '../../services/api'
import toast from 'react-hot-toast'

interface MCPItem {
  id: number
  name: string
  install_type: string
  config_json: string | null
  npm_package: string | null
  npm_args: string | null
  is_active: boolean
  created_at: string
}

const JSON_TEMPLATE = `{
  "command": "npx",
  "args": ["-y", "@modelcontextprotocol/server-name"],
  "env": {}
}`

export default function MCPManager() {
  const [mcps, setMcps] = useState<MCPItem[]>([])
  const [loading, setLoading] = useState(true)
  const [showAddModal, setShowAddModal] = useState(false)
  const [addType, setAddType] = useState<'json' | 'npm'>('json')
  const [formData, setFormData] = useState({
    name: '',
    config_json: JSON_TEMPLATE,
    npm_package: '',
    npm_args: '',
  })
  const [adding, setAdding] = useState(false)

  useEffect(() => {
    loadMcps()
  }, [])

  const loadMcps = async () => {
    setLoading(true)
    try {
      const res = await mcpApi.list()
      setMcps(res.data.mcps || [])
    } catch {
      toast.error('加载 MCP 列表失败')
    } finally {
      setLoading(false)
    }
  }

  const handleAdd = async () => {
    if (!formData.name.trim()) {
      toast.error('请输入 MCP 名称')
      return
    }
    setAdding(true)
    try {
      if (addType === 'json') {
        await mcpApi.addJson({
          name: formData.name.trim(),
          config_json: formData.config_json,
        })
      } else {
        if (!formData.npm_package.trim()) {
          toast.error('请输入 NPM 包名')
          setAdding(false)
          return
        }
        await mcpApi.addNpm({
          name: formData.name.trim(),
          npm_package: formData.npm_package.trim(),
          npm_args: formData.npm_args.trim() || undefined,
        })
      }
      toast.success('MCP 添加成功！')
      setShowAddModal(false)
      setFormData({ name: '', config_json: JSON_TEMPLATE, npm_package: '', npm_args: '' })
      loadMcps()
    } catch (e: any) {
      toast.error('添加失败: ' + (e.response?.data?.detail || e.message))
    } finally {
      setAdding(false)
    }
  }

  const toggleMcp = async (id: number) => {
    try {
      await mcpApi.toggle(id)
      loadMcps()
    } catch {
      toast.error('操作失败')
    }
  }

  const deleteMcp = async (id: number) => {
    if (!confirm('确定要删除此 MCP 吗？')) return
    try {
      await mcpApi.delete(id)
      toast.success('已删除')
      loadMcps()
    } catch {
      toast.error('删除失败')
    }
  }

  const copyConfig = (text: string) => {
    navigator.clipboard.writeText(text)
    toast.success('已复制到剪贴板')
  }

  return (
    <div className="h-full overflow-auto p-8">
      <div className="max-w-5xl mx-auto">
        <div className="flex items-center justify-between mb-8">
          <div>
            <h1 className="text-3xl font-bold gradient-text mb-2">MCP 管理</h1>
            <p className="text-dark-400">添加和管理 Model Context Protocol 服务器</p>
          </div>
          <button onClick={() => setShowAddModal(true)} className="btn-primary flex items-center gap-2">
            <Plus className="w-5 h-5" />
            添加 MCP
          </button>
        </div>

        {loading ? (
          <div className="flex items-center justify-center py-20">
            <Loader2 className="w-8 h-8 animate-spin text-primary-400" />
          </div>
        ) : mcps.length === 0 ? (
          <div className="glass-card card-shine p-12 text-center">
            <Plug className="w-12 h-12 text-dark-500 mx-auto mb-4" />
            <h3 className="text-lg font-medium text-dark-300 mb-2">暂无 MCP</h3>
            <p className="text-dark-500 text-sm mb-6">添加 MCP 服务器来扩展 AI 工具能力</p>
            <button onClick={() => setShowAddModal(true)} className="btn-primary">
              添加第一个 MCP
            </button>
          </div>
        ) : (
          <div className="grid gap-4">
            {mcps.map((mcp) => (
              <motion.div key={mcp.id} layout className="glass-card-hover p-5">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-4">
                    <div
                      className={`w-12 h-12 rounded-xl flex items-center justify-center ${
                        mcp.install_type === 'json'
                          ? 'bg-blue-500/10 border border-blue-500/20'
                          : 'bg-green-500/10 border border-green-500/20'
                      }`}
                    >
                      {mcp.install_type === 'json' ? (
                        <Code className="w-6 h-6 text-blue-400" />
                      ) : (
                        <Package className="w-6 h-6 text-green-400" />
                      )}
                    </div>
                    <div>
                      <h3 className="text-base font-semibold text-white">{mcp.name}</h3>
                      <div className="flex items-center gap-3 mt-1">
                        <span
                          className={`badge ${mcp.install_type === 'json' ? 'bg-blue-500/20 text-blue-300' : 'bg-green-500/20 text-green-300'}`}
                        >
                          {mcp.install_type === 'json' ? 'JSON 配置' : 'NPM 包'}
                        </span>
                        {mcp.npm_package && (
                          <span className="text-xs text-dark-400 font-mono">{mcp.npm_package}</span>
                        )}
                      </div>
                    </div>
                  </div>
                  <div className="flex items-center gap-3">
                    <button onClick={() => toggleMcp(mcp.id)} className="flex items-center gap-2">
                      {mcp.is_active ? (
                        <ToggleRight className="w-8 h-8 text-green-400" />
                      ) : (
                        <ToggleLeft className="w-8 h-8 text-dark-500" />
                      )}
                    </button>
                    <button
                      onClick={() => deleteMcp(mcp.id)}
                      className="p-2 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all"
                    >
                      <Trash2 className="w-4 h-4" />
                    </button>
                  </div>
                </div>
                {mcp.config_json && (
                  <div className="mt-3 ml-16 relative">
                    <pre className="text-xs text-dark-400 bg-dark-800/60 rounded-lg p-3 overflow-x-auto max-h-32 font-mono">
                      {mcp.config_json}
                    </pre>
                    <button
                      onClick={() => copyConfig(mcp.config_json!)}
                      className="absolute top-2 right-2 p-1 rounded text-dark-500 hover:text-dark-300 transition-colors"
                    >
                      <Copy className="w-3.5 h-3.5" />
                    </button>
                  </div>
                )}
              </motion.div>
            ))}
          </div>
        )}
      </div>

      <AnimatePresence>
        {showAddModal && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4"
            onClick={() => setShowAddModal(false)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.95 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.95 }}
              className="glass-card w-full max-w-lg p-6 max-h-[90vh] overflow-auto"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="flex items-center justify-between mb-6">
                <h2 className="text-xl font-bold text-white flex items-center gap-2">
                  <Plug className="w-5 h-5 text-primary-400" />
                  添加 MCP
                </h2>
                <button
                  onClick={() => setShowAddModal(false)}
                  className="p-2 rounded-lg text-dark-400 hover:text-white hover:bg-dark-700/50"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>

              <div className="space-y-5">
                <div>
                  <label className="block text-sm font-medium text-dark-200 mb-2">添加方式</label>
                  <div className="grid grid-cols-2 gap-2">
                    {(['json', 'npm'] as const).map((type) => (
                      <button
                        key={type}
                        onClick={() => setAddType(type)}
                        className={`flex items-center justify-center gap-2 p-3 rounded-xl border transition-all ${
                          addType === type
                            ? 'bg-primary-500/10 border-primary-500/30 text-primary-300'
                            : 'bg-dark-800/40 border-dark-700/20 text-dark-400 hover:border-dark-600/40'
                        }`}
                      >
                        {type === 'json' ? (
                          <Code className="w-5 h-5" />
                        ) : (
                          <Package className="w-5 h-5" />
                        )}
                        <span className="text-sm">{type === 'json' ? 'JSON 配置' : 'NPM 包'}</span>
                      </button>
                    ))}
                  </div>
                </div>

                <div>
                  <label className="block text-sm font-medium text-dark-200 mb-2">MCP 名称</label>
                  <input
                    type="text"
                    value={formData.name}
                    onChange={(e) => setFormData({ ...formData, name: e.target.value })}
                    placeholder="输入 MCP 名称..."
                    className="input-field"
                  />
                </div>

                {addType === 'json' ? (
                  <div>
                    <label className="block text-sm font-medium text-dark-200 mb-2">JSON 配置</label>
                    <textarea
                      value={formData.config_json}
                      onChange={(e) => setFormData({ ...formData, config_json: e.target.value })}
                      rows={8}
                      className="input-field font-mono text-sm resize-none"
                      placeholder={JSON_TEMPLATE}
                    />
                  </div>
                ) : (
                  <>
                    <div>
                      <label className="block text-sm font-medium text-dark-200 mb-2">NPM 包名</label>
                      <input
                        type="text"
                        value={formData.npm_package}
                        onChange={(e) => setFormData({ ...formData, npm_package: e.target.value })}
                        placeholder="@modelcontextprotocol/server-name"
                        className="input-field font-mono"
                      />
                    </div>
                    <div>
                      <label className="block text-sm font-medium text-dark-200 mb-2">
                        启动参数（可选）
                      </label>
                      <input
                        type="text"
                        value={formData.npm_args}
                        onChange={(e) => setFormData({ ...formData, npm_args: e.target.value })}
                        placeholder="--port 3000"
                        className="input-field font-mono"
                      />
                    </div>
                  </>
                )}

                <button
                  onClick={handleAdd}
                  disabled={adding}
                  className="btn-primary w-full flex items-center justify-center gap-2"
                >
                  {adding ? (
                    <Loader2 className="w-4 h-4 animate-spin" />
                  ) : (
                    <CheckCircle className="w-4 h-4" />
                  )}
                  {adding ? '添加中...' : '添加 MCP'}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

import { useState, useEffect } from 'react'
import { motion, AnimatePresence } from 'framer-motion'
import {
  Puzzle,
  Plus,
  Trash2,
  ToggleLeft,
  ToggleRight,
  Github,
  Globe,
  Archive,
  Loader2,
  X,
  ExternalLink,
  FileCode,
  CheckCircle,
} from 'lucide-react'
import { skillApi } from '../../services/api'
import toast from 'react-hot-toast'

interface Skill {
  id: number
  name: string
  source_type: string
  source_url: string | null
  description: string | null
  version: string | null
  is_active: boolean
  created_at: string
}

const SOURCE_ICONS: Record<string, any> = {
  github: Github,
  clawhub: Globe,
  zip: Archive,
}

const SOURCE_LABELS: Record<string, string> = {
  github: 'GitHub',
  clawhub: 'Clawhub',
  zip: 'ZIP 包',
}

export default function SkillManager() {
  const [skills, setSkills] = useState<Skill[]>([])
  const [loading, setLoading] = useState(true)
  const [showAddModal, setShowAddModal] = useState(false)
  const [addType, setAddType] = useState<'github' | 'clawhub' | 'zip'>('github')
  const [formData, setFormData] = useState({ name: '', source_url: '', description: '' })
  const [zipFile, setZipFile] = useState<File | null>(null)
  const [adding, setAdding] = useState(false)

  useEffect(() => {
    loadSkills()
  }, [])

  const loadSkills = async () => {
    setLoading(true)
    try {
      const res = await skillApi.list()
      setSkills(res.data.skills || [])
    } catch {
      toast.error('加载 Skill 列表失败')
    } finally {
      setLoading(false)
    }
  }

  const handleAdd = async () => {
    if (!formData.name.trim()) {
      toast.error('请输入 Skill 名称')
      return
    }
    setAdding(true)
    try {
      if (addType === 'zip') {
        if (!zipFile) {
          toast.error('请选择 ZIP 文件')
          setAdding(false)
          return
        }
        await skillApi.uploadZip(formData.name.trim(), zipFile)
      } else {
        if (!formData.source_url.trim()) {
          toast.error('请输入来源 URL')
          setAdding(false)
          return
        }
        await skillApi.add({
          name: formData.name.trim(),
          source_type: addType,
          source_url: formData.source_url.trim(),
          description: formData.description.trim() || undefined,
        })
      }
      toast.success('Skill 添加成功！')
      setShowAddModal(false)
      setFormData({ name: '', source_url: '', description: '' })
      setZipFile(null)
      loadSkills()
    } catch (e: any) {
      toast.error('添加失败: ' + (e.response?.data?.detail || e.message))
    } finally {
      setAdding(false)
    }
  }

  const toggleSkill = async (id: number) => {
    try {
      await skillApi.toggle(id)
      loadSkills()
    } catch {
      toast.error('操作失败')
    }
  }

  const deleteSkill = async (id: number) => {
    if (!confirm('确定要删除此 Skill 吗？')) return
    try {
      await skillApi.delete(id)
      toast.success('已删除')
      loadSkills()
    } catch {
      toast.error('删除失败')
    }
  }

  return (
    <div className="h-full overflow-auto p-8">
      <div className="max-w-5xl mx-auto">
        <div className="flex items-center justify-between mb-8">
          <div>
            <h1 className="text-3xl font-bold gradient-text mb-2">Skill 管理</h1>
            <p className="text-dark-400">从 GitHub、Clawhub 或 ZIP 包导入 Skill 能力</p>
          </div>
          <button onClick={() => setShowAddModal(true)} className="btn-primary flex items-center gap-2">
            <Plus className="w-5 h-5" />
            添加 Skill
          </button>
        </div>

        {loading ? (
          <div className="flex items-center justify-center py-20">
            <Loader2 className="w-8 h-8 animate-spin text-primary-400" />
          </div>
        ) : skills.length === 0 ? (
          <div className="glass-card card-shine p-12 text-center">
            <Puzzle className="w-12 h-12 text-dark-500 mx-auto mb-4" />
            <h3 className="text-lg font-medium text-dark-300 mb-2">暂无 Skill</h3>
            <p className="text-dark-500 text-sm mb-6">添加 Skill 来扩展 AI 对话能力</p>
            <button onClick={() => setShowAddModal(true)} className="btn-primary">
              添加第一个 Skill
            </button>
          </div>
        ) : (
          <div className="grid gap-4">
            {skills.map((skill) => {
              const SourceIcon = SOURCE_ICONS[skill.source_type] || FileCode
              return (
                <motion.div
                  key={skill.id}
                  layout
                  className="glass-card-hover p-5"
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-4">
                      <div className="w-12 h-12 rounded-xl bg-primary-500/10 border border-primary-500/20 flex items-center justify-center">
                        <Puzzle className="w-6 h-6 text-primary-400" />
                      </div>
                      <div>
                        <h3 className="text-base font-semibold text-white">{skill.name}</h3>
                        <div className="flex items-center gap-3 mt-1">
                          <span className="flex items-center gap-1.5 text-xs text-dark-400">
                            <SourceIcon className="w-3.5 h-3.5" />
                            {SOURCE_LABELS[skill.source_type] || skill.source_type}
                          </span>
                          {skill.version && (
                            <span className="text-xs text-dark-500">v{skill.version}</span>
                          )}
                          {skill.source_url && (
                            <a
                              href={skill.source_url}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="flex items-center gap-1 text-xs text-primary-400 hover:text-primary-300"
                            >
                              <ExternalLink className="w-3 h-3" />
                              来源
                            </a>
                          )}
                        </div>
                      </div>
                    </div>
                    <div className="flex items-center gap-3">
                      <button
                        onClick={() => toggleSkill(skill.id)}
                        className="flex items-center gap-2"
                      >
                        {skill.is_active ? (
                          <ToggleRight className="w-8 h-8 text-green-400" />
                        ) : (
                          <ToggleLeft className="w-8 h-8 text-dark-500" />
                        )}
                      </button>
                      <button
                        onClick={() => deleteSkill(skill.id)}
                        className="p-2 rounded-lg text-dark-400 hover:text-red-400 hover:bg-red-500/10 transition-all"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  </div>
                  {skill.description && (
                    <p className="mt-3 text-sm text-dark-400 pl-16">{skill.description}</p>
                  )}
                </motion.div>
              )
            })}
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
              className="glass-card w-full max-w-lg p-6"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="flex items-center justify-between mb-6">
                <h2 className="text-xl font-bold text-white flex items-center gap-2">
                  <Puzzle className="w-5 h-5 text-primary-400" />
                  添加 Skill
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
                  <label className="block text-sm font-medium text-dark-200 mb-2">导入方式</label>
                  <div className="grid grid-cols-3 gap-2">
                    {(['github', 'clawhub', 'zip'] as const).map((type) => {
                      const Icon = SOURCE_ICONS[type]
                      return (
                        <button
                          key={type}
                          onClick={() => setAddType(type)}
                          className={`flex flex-col items-center gap-2 p-3 rounded-xl border transition-all ${
                            addType === type
                              ? 'bg-primary-500/10 border-primary-500/30 text-primary-300'
                              : 'bg-dark-800/40 border-dark-700/20 text-dark-400 hover:border-dark-600/40'
                          }`}
                        >
                          <Icon className="w-5 h-5" />
                          <span className="text-xs">{SOURCE_LABELS[type]}</span>
                        </button>
                      )
                    })}
                  </div>
                </div>

                <div>
                  <label className="block text-sm font-medium text-dark-200 mb-2">Skill 名称</label>
                  <input
                    type="text"
                    value={formData.name}
                    onChange={(e) => setFormData({ ...formData, name: e.target.value })}
                    placeholder="输入 Skill 名称..."
                    className="input-field"
                  />
                </div>

                {addType !== 'zip' ? (
                  <div>
                    <label className="block text-sm font-medium text-dark-200 mb-2">
                      {addType === 'github' ? 'GitHub 仓库 URL' : 'Clawhub URL'}
                    </label>
                    <input
                      type="text"
                      value={formData.source_url}
                      onChange={(e) => setFormData({ ...formData, source_url: e.target.value })}
                      placeholder={
                        addType === 'github'
                          ? 'https://github.com/user/skill-repo'
                          : 'https://clawhub.com/skills/...'
                      }
                      className="input-field"
                    />
                  </div>
                ) : (
                  <div>
                    <label className="block text-sm font-medium text-dark-200 mb-2">上传 ZIP 文件</label>
                    <div className="relative">
                      <input
                        type="file"
                        accept=".zip"
                        onChange={(e) => setZipFile(e.target.files?.[0] || null)}
                        className="w-full file:mr-4 file:py-2 file:px-4 file:rounded-lg file:border-0 file:text-sm file:font-medium file:bg-primary-500/20 file:text-primary-300 hover:file:bg-primary-500/30 file:cursor-pointer text-dark-400"
                      />
                    </div>
                  </div>
                )}

                <div>
                  <label className="block text-sm font-medium text-dark-200 mb-2">描述（可选）</label>
                  <textarea
                    value={formData.description}
                    onChange={(e) => setFormData({ ...formData, description: e.target.value })}
                    placeholder="描述此 Skill 的功能..."
                    rows={3}
                    className="input-field resize-none"
                  />
                </div>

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
                  {adding ? '添加中...' : '添加 Skill'}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

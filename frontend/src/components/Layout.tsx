import { Outlet, NavLink, useLocation } from 'react-router-dom'
import { motion } from 'framer-motion'
import {
  Play,
  MessageSquare,
  Settings,
  Brain,
  Puzzle,
  Plug,
  Sparkles,
  ChevronDown,
} from 'lucide-react'
import { useState } from 'react'

const navItems = [
  { path: '/video', icon: Play, label: '视频解析' },
  { path: '/chat', icon: MessageSquare, label: 'AI 对话' },
]

const settingItems = [
  { path: '/settings/ai-model', icon: Brain, label: 'AI 模型' },
  { path: '/settings/skill', icon: Puzzle, label: 'Skill 管理' },
  { path: '/settings/mcp', icon: Plug, label: 'MCP 管理' },
]

export default function Layout() {
  const [settingsOpen, setSettingsOpen] = useState(false)
  const location = useLocation()
  const isSettingsActive = location.pathname.startsWith('/settings')

  return (
    <div className="flex h-screen bg-dark-950 bg-grid overflow-hidden">
      <aside className="w-64 flex-shrink-0 bg-dark-900/80 backdrop-blur-xl border-r border-dark-700/50 flex flex-col">
        <div className="p-6 border-b border-dark-700/50">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 gradient-bg rounded-xl flex items-center justify-center shadow-lg shadow-primary-500/20 animate-pulse-glow">
              <Sparkles className="w-5 h-5 text-white" />
            </div>
            <div>
              <h1 className="text-lg font-bold gradient-text">AllMedia</h1>
              <p className="text-xs text-dark-400">全能媒体管理器</p>
            </div>
          </div>
        </div>

        <nav className="flex-1 p-4 space-y-1 overflow-y-auto">
          <p className="text-xs text-dark-500 uppercase tracking-wider px-4 mb-2">功能</p>
          {navItems.map((item) => (
            <NavLink
              key={item.path}
              to={item.path}
              className={({ isActive }) => (isActive ? 'sidebar-item-active' : 'sidebar-item')}
            >
              <item.icon className="w-5 h-5" />
              <span className="text-sm font-medium">{item.label}</span>
            </NavLink>
          ))}

          <div className="pt-4">
            <button
              onClick={() => setSettingsOpen(!settingsOpen)}
              className={`w-full flex items-center justify-between px-4 py-3 rounded-xl text-sm transition-all duration-200 ${
                isSettingsActive
                  ? 'text-white bg-dark-800/60'
                  : 'text-dark-300 hover:text-white hover:bg-dark-800/40'
              }`}
            >
              <div className="flex items-center gap-3">
                <Settings className="w-5 h-5" />
                <span className="font-medium">系统设置</span>
              </div>
              <ChevronDown
                className={`w-4 h-4 transition-transform duration-200 ${
                  settingsOpen ? 'rotate-180' : ''
                }`}
              />
            </button>

            {settingsOpen && (
              <motion.div
                initial={{ opacity: 0, height: 0 }}
                animate={{ opacity: 1, height: 'auto' }}
                exit={{ opacity: 0, height: 0 }}
                className="mt-1 ml-4 space-y-1"
              >
                {settingItems.map((item) => (
                  <NavLink
                    key={item.path}
                    to={item.path}
                    className={({ isActive }) =>
                      isActive ? 'sidebar-item-active' : 'sidebar-item'
                    }
                  >
                    <item.icon className="w-4 h-4" />
                    <span>{item.label}</span>
                  </NavLink>
                ))}
              </motion.div>
            )}
          </div>
        </nav>

        <div className="p-4 border-t border-dark-700/50">
          <div className="glass-card p-3 text-center">
            <p className="text-xs text-dark-400">v1.0.0</p>
          </div>
        </div>
      </aside>

      <main className="flex-1 overflow-auto">
        <motion.div
          key={location.pathname}
          initial={{ opacity: 0, y: 8 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.2 }}
          className="h-full"
        >
          <Outlet />
        </motion.div>
      </main>
    </div>
  )
}

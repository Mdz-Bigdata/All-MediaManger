import { Routes, Route, Navigate } from 'react-router-dom'
import Layout from './components/Layout'
import VideoParser from './pages/VideoParser'
import AIChat from './pages/AIChat'
import AIModelConfig from './pages/settings/AIModelConfig'
import SkillManager from './pages/settings/SkillManager'
import MCPManager from './pages/settings/MCPManager'

function App() {
  return (
    <Routes>
      <Route path="/" element={<Layout />}>
        <Route index element={<Navigate to="/video" replace />} />
        <Route path="video" element={<VideoParser />} />
        <Route path="chat" element={<AIChat />} />
        <Route path="settings/ai-model" element={<AIModelConfig />} />
        <Route path="settings/skill" element={<SkillManager />} />
        <Route path="settings/mcp" element={<MCPManager />} />
      </Route>
    </Routes>
  )
}

export default App

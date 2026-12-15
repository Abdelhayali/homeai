import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import './highlights.css'
import App from './App.tsx'
import { AppErrorBoundary } from './components/AppErrorBoundary'
import { installDesktopAuth } from './api/auth'
import { enableSharedStreams } from './api/stream-hub'
import { backgroundSuspendsSockets } from './hooks/use-platform'
import { installAndroidBackButton } from './lib/back-button'
import { initBackgroundThrottle } from './lib/background-throttle'
import { installDesktopShell } from './lib/desktop-shell'
import { initTheme } from './lib/theme'
import { installSessionReadSync } from './stores/useUnreadStore'
import { installTemporaryChatCleanup } from './lib/temporary-chat'
import { useAgentStore } from './stores/useAgentStore'
import { deleteSession } from './api/client'

// Install the desktop session token interceptor *before* any other module
// has a chance to capture a reference to the original `window.fetch`.
installDesktopAuth()
initBackgroundThrottle()
initTheme()
installDesktopShell()
installSessionReadSync()
installAndroidBackButton()
installTemporaryChatCleanup(useAgentStore, deleteSession)
if (!backgroundSuspendsSockets()) enableSharedStreams()

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <AppErrorBoundary>
      <App />
    </AppErrorBoundary>
  </StrictMode>,
)

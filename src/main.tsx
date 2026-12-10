import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App'
import { reportError } from './lib/api'

// screen crashes and unhandled failures go to the Error log (Settings → Logs)
window.addEventListener('error', (e) => reportError('screen', e.error ?? e.message, `${e.filename}:${e.lineno}`))
window.addEventListener('unhandledrejection', (e) => reportError('screen (async)', e.reason))

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)

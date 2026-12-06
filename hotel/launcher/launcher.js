const launcher = document.querySelector('main[data-pos-port]');
const base = new URL(launcher.dataset.posOrigin || location.origin);
if (!launcher.dataset.posOrigin) base.port = launcher.dataset.posPort;
document.getElementById('restaurant').href = new URL('/login', base);
document.getElementById('setup').href = new URL('/signup', base);

const status = document.getElementById('connection');
async function checkConnection() {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 3500);
  try {
    const response = await fetch('/health', { cache: 'no-store', signal: controller.signal });
    if (!response.ok) throw Error('Server did not respond');
    status.textContent = 'Connected to Staydex';
  } catch {
    status.textContent = 'Staydex server is unreachable. Connect to the restaurant Wi-Fi and check the host computer.';
  } finally {
    clearTimeout(timer);
  }
}
window.addEventListener('pageshow', checkConnection);
window.addEventListener('online', checkConnection);
window.addEventListener('offline', checkConnection);
void checkConnection();

const button = document.getElementById('install');
let prompt;
window.addEventListener('beforeinstallprompt', (event) => {
  event.preventDefault();
  prompt = event;
  button.hidden = false;
});
button.addEventListener('click', async () => {
  if (!prompt) return;
  const currentPrompt = prompt;
  prompt = null;
  button.hidden = true;
  await currentPrompt.prompt();
});
window.addEventListener('appinstalled', () => { button.hidden = true; });

if (window.isSecureContext && 'serviceWorker' in navigator) {
  navigator.serviceWorker.register('/launcher/sw.js', { scope: '/' }).catch(() => {});
}

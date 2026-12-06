const cacheName = 'staydex-launcher-v1';
const assets = [
  '/start', '/launcher/manifest.webmanifest', '/launcher/launcher.js',
  '/launcher/icon-192.png', '/launcher/icon-512.png',
];

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(cacheName).then((cache) => cache.addAll(assets)));
});

self.addEventListener('activate', (event) => {
  event.waitUntil(caches.keys().then((keys) => Promise.all(
    keys.filter((key) => key.startsWith('staydex-launcher-') && key !== cacheName)
      .map((key) => caches.delete(key))
  )));
});

self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== 'GET' || url.origin !== self.location.origin ||
      !assets.includes(url.pathname) || url.search) return;
  event.respondWith(fetch(event.request).catch(async () =>
    await caches.match(url.pathname) || Response.error()));
});

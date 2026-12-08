// Aliseo Service Worker — v7
// - app shell in precache, navigazioni network-first con fallback offline
// - cache runtime same-origin con potatura (non cresce all'infinito)
// - cleanup delle cache di versioni precedenti su activate
// NOTA: attivo solo su HTTPS o localhost. Su HTTP da IP di rete il browser lo ignora.

const CACHE_NAME = 'aliseo-v7';
const RUNTIME_LIMIT = 80; // voci massime nella cache runtime
const PRECACHE_URLS = [
  './',
  './index.html',
  './manifest.json',
  './apple-touch-icon.png',
  './icons/icon-180.png',
  './icons/icon-192.png',
  './icons/icon-512.png',
  // Icona personalizzata da cartella (mancanti = salto singolo, mai blocco)
  './app-icon/icon-180.png',
  './app-icon/icon-192.png',
  './app-icon/icon-512.png',
  './app-icon/icon-nav.png'
];

/** Mantiene la cache runtime sotto una soglia, rimuovendo le voci più vecchie. */
async function trimRuntimeCache(cache) {
  try {
    const keys = await cache.keys();
    if (keys.length <= RUNTIME_LIMIT) return;
    const excess = keys.slice(0, keys.length - RUNTIME_LIMIT);
    await Promise.all(excess.map((req) => cache.delete(req)));
  } catch {
    // la potatura è un extra: se fallisce non deve rompere nulla
  }
}

self.addEventListener('install', (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(CACHE_NAME);
      // Cache singola per file: se uno fallisce gli altri restano (prima falliva tutto)
      await Promise.all(
        PRECACHE_URLS.map(async (url) => {
          try {
            await cache.add(url);
          } catch (err) {
            console.warn('[SW] precache saltata per', url, err);
          }
        })
      );
    })().then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k)))
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', (event) => {
  if (event.request.method !== 'GET') return;

  const url = new URL(event.request.url);

  // Navigazioni SPA: network-first con fallback a index.html (offline / standalone)
  if (event.request.mode === 'navigate') {
    event.respondWith(
      fetch(event.request)
        .then((response) => {
          const clone = response.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put('./index.html', clone));
          return response;
        })
        .catch(() => caches.match('./index.html').then((m) => m || caches.match('./')))
    );
    return;
  }

  // Solo same-origin in cache runtime (niente API meteo di terze parti)
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    caches.match(event.request).then(
      (cached) =>
        cached ||
        fetch(event.request).then((response) => {
          if (!response || response.status !== 200) return response;
          const clone = response.clone();
          caches.open(CACHE_NAME).then(async (cache) => {
            await cache.put(event.request, clone);
            trimRuntimeCache(cache); // evita crescita illimitata nel tempo
          });
          return response;
        })
    )
  );
});

// --- Web Push: allerte anche a web app chiusa (serve il push-server attivo) ---
self.addEventListener('push', (event) => {
  let payload = {};
  try {
    payload = event.data ? event.data.json() : {};
  } catch {
    payload = { title: 'Aliseo', body: event.data ? event.data.text() : '' };
  }
  const title = payload.title || '⚠️ Allerta meteo';
  const options = {
    body: payload.body || 'Nuova allerta per la tua posizione.',
    icon: './icons/icon-192.png',
    badge: './icons/icon-120.png',
    tag: payload.tag || `alert-${Date.now()}`,
    renotify: true,
    data: { url: payload.url || './' },
    actions: [{ action: 'open', title: 'Apri Aliseo' }],
  };
  event.waitUntil(self.registration.showNotification(title, options));
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const targetUrl = (event.notification.data && event.notification.data.url) || './';
  event.waitUntil(
    (async () => {
      const allClients = await clients.matchAll({ type: 'window', includeUncontrolled: true });
      for (const client of allClients) {
        if ('focus' in client) {
          await client.focus();
          if ('navigate' in client) {
            try {
              await client.navigate(targetUrl);
            } catch {
              // navigazione non riuscita: resta la finestra attiva
            }
          }
          return;
        }
      }
      if (clients.openWindow) {
        await clients.openWindow(targetUrl);
      }
    })()
  );
});

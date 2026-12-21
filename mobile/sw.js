const CACHE = "rui-mobile-v2";
const FILES = ["./","./index.html","./app.js","./manifest.webmanifest"];
self.addEventListener("install", e=>e.waitUntil(caches.open(CACHE).then(c=>c.addAll(FILES))));
self.addEventListener("fetch", e=>{
  if(e.request.method!=="GET")return;
  e.respondWith(caches.match(e.request).then(hit=>hit || fetch(e.request)));
});

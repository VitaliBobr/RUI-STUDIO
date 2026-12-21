const CACHE = "rui-mobile-v6";
const FILES = ["./","./index.html","./app.js","./manifest.webmanifest","./icon.svg","./icon-192.png","./icon-512.png"];
self.addEventListener("install", e=>e.waitUntil(caches.open(CACHE).then(async c=>{
  await c.addAll(FILES);
  for(const file of ["./editor.bundle.js","./wasm/rui_mobile_core.js","./wasm/rui_mobile_core_bg.wasm"]) {
    try {await c.add(file);}catch {}
  }
})));
self.addEventListener("activate", e=>e.waitUntil(caches.keys().then(keys=>Promise.all(keys.filter(k=>k.startsWith("rui-mobile-")&&k!==CACHE).map(k=>caches.delete(k))))));
self.addEventListener("fetch", e=>{
  if(e.request.method!=="GET")return;
  const url=new URL(e.request.url);
  if(url.origin===self.location.origin && /\/wasm\/rui_mobile_core(?:_bg\.wasm|\.js)$/.test(url.pathname)) {
    e.respondWith(caches.open(CACHE).then(async c=>{
      const hit=await c.match(e.request);if(hit)return hit;
      const response=await fetch(e.request);if(response.ok)await c.put(e.request,response.clone());return response;
    }));return;
  }
  e.respondWith(caches.match(e.request).then(hit=>hit || fetch(e.request)));
});

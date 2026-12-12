// Rafiq fixed address: a free workers.dev URL that forwards every request to the PC's current
// Cloudflare quick tunnel (its address changes on each Rafiq start). Rafiq posts the new tunnel
// address to /_rafiq/target with the shared secret; the address is kept in KV.
export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (url.pathname === "/_rafiq/target") {
      if (req.headers.get("x-rafiq-secret") !== env.SECRET) return new Response("forbidden", { status: 403 });
      if (req.method === "POST") {
        const { url: t } = await req.json();
        if (!/^https:\/\/[a-z0-9-]+\.trycloudflare\.com\/?$/.test(t || "")) return new Response("bad url", { status: 400 });
        await env.KV.put("target", t.replace(/\/+$/, ""));
        return new Response("ok");
      }
      return new Response((await env.KV.get("target")) || "", { status: 200 });
    }
    const target = await env.KV.get("target");
    if (!target) return new Response("Rafiq is not running on the PC", { status: 503 });
    const dest = target + url.pathname + url.search;
    const init = { method: req.method, headers: req.headers, redirect: "manual" };
    if (req.method !== "GET" && req.method !== "HEAD") init.body = req.body;
    try {
      return await fetch(dest, init);
    } catch (e) {
      return new Response("Rafiq PC is offline (" + e.message + ")", { status: 502 });
    }
  },
};

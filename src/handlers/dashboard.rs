//! Built-in zero-dependency HTML home dashboard served at `GET /`.

use axum::extract::State;
use axum::response::Html;

use crate::providers::AppState;

/// `GET /` — renders a responsive local dashboard consuming `/api/v1/digest`.
pub async fn index_handler(State(state): State<AppState>) -> Html<String> {
    let default_city = html_escape(&state.config.defaults.city);
    let default_topic = html_escape(&state.config.defaults.news_topic);
    let default_country = html_escape(&state.config.defaults.country);
    let default_currency = html_escape(&state.config.defaults.currency);

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>HomePulse — Public API Dashboard</title>
  <style>
    :root {{
      --bg: #0b1020;
      --card: #131a2e;
      --border: #232d4b;
      --text: #e6ecff;
      --muted: #8f9bb8;
      --accent: #4f8cff;
      --ok: #2bd48f;
      --warn: #f5b942;
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0; font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
      background: var(--bg); color: var(--text); padding: 24px;
    }}
    header {{
      max-width: 1200px; margin: 0 auto 20px; display: flex; flex-wrap: wrap;
      gap: 12px; justify-content: space-between; align-items: center;
    }}
    h1 {{ margin: 0; font-size: 1.5rem; }}
    .sub {{ color: var(--muted); font-size: 0.9rem; }}
    .controls {{
      max-width: 1200px; margin: 0 auto 20px; display: flex; flex-wrap: wrap; gap: 10px;
      background: var(--card); border: 1px solid var(--border); padding: 14px; border-radius: 12px;
    }}
    input, button {{
      padding: 8px 12px; border-radius: 8px; border: 1px solid var(--border);
      background: #0e1425; color: var(--text); font-size: 0.9rem;
    }}
    button {{
      background: var(--accent); border-color: var(--accent); color: #fff;
      font-weight: 600; cursor: pointer;
    }}
    .grid {{
      max-width: 1200px; margin: 0 auto; display: grid;
      grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 16px;
    }}
    .card {{
      background: var(--card); border: 1px solid var(--border);
      border-radius: 12px; padding: 16px;
    }}
    .card h2 {{ margin: 0 0 10px; font-size: 1.1rem; display: flex; justify-content: space-between; }}
    .badge {{ font-size: 0.75rem; padding: 2px 8px; border-radius: 999px; background: #1e2945; }}
    .badge.ok {{ color: var(--ok); }}
    .badge.degraded {{ color: var(--warn); }}
    ul {{ list-style: none; padding: 0; margin: 0; }}
    li {{ padding: 6px 0; border-bottom: 1px solid #1d2642; font-size: 0.9rem; }}
    li:last-child {{ border-bottom: none; }}
    a {{ color: #8cb4ff; text-decoration: none; }}
    a:hover {{ text-decoration: underline; }}
    .links {{ display: flex; gap: 12px; font-size: 0.85rem; }}
  </style>
</head>
<body>
  <header>
    <div>
      <h1>HomePulse</h1>
      <div class="sub">Enterprise-grade public data aggregator for your home network</div>
    </div>
    <div class="links">
      <a href="/api/v1/openapi.json">OpenAPI</a>
      <a href="/health/ready">Health</a>
      <a href="/metrics">Metrics</a>
    </div>
  </header>

  <form class="controls" onsubmit="event.preventDefault(); loadDigest();">
    <input id="city" value="{default_city}" placeholder="City" />
    <input id="topic" value="{default_topic}" placeholder="News topic" />
    <input id="base" value="{default_currency}" placeholder="FX Base (USD)" maxlength="3" style="width:90px" />
    <input id="country" value="{default_country}" placeholder="Country (US)" maxlength="2" style="width:90px" />
    <input id="apikey" type="password" placeholder="Optional API Key" />
    <button type="submit">Refresh Digest</button>
  </form>

  <main class="grid" id="grid">
    <div class="card">Loading home digest...</div>
  </main>

  <script>
    async function loadDigest() {{
      const city = encodeURIComponent(document.getElementById('city').value.trim());
      const topic = encodeURIComponent(document.getElementById('topic').value.trim());
      const base = encodeURIComponent(document.getElementById('base').value.trim());
      const country = encodeURIComponent(document.getElementById('country').value.trim());
      const key = document.getElementById('apikey').value.trim();
      const headers = key ? {{ 'x-api-key': key }} : {{}};
      const grid = document.getElementById('grid');
      try {{
        const res = await fetch(`/api/v1/digest?city=${{city}}&topic=${{topic}}&base=${{base}}&country=${{country}}`, {{ headers }});
        if (!res.ok) {{
          const err = await res.json().catch(() => ({{}}));
          grid.innerHTML = `<div class="card"><h2>Error</h2><p>${{err?.error?.message || res.statusText}}</p></div>`;
          return;
        }}
        const d = await res.json();
        grid.innerHTML = [
          renderWeather(d.weather),
          renderNews(d.news),
          renderFx(d.fx),
          renderHolidays(d.holidays),
          renderEarthquakes(d.earthquakes),
        ].join('');
      }} catch (e) {{
        grid.innerHTML = `<div class="card"><h2>Network Error</h2><p>${{e.message}}</p></div>`;
      }}
    }}

    function badge(sec) {{
      return `<span class="badge ${{sec.status}}">${{sec.status}}</span>`;
    }}

    function renderWeather(sec) {{
      if (!sec.data) return `<div class="card"><h2>Weather ${{badge(sec)}}</h2><p>${{sec.error}}</p></div>`;
      const w = sec.data;
      return `<div class="card">
        <h2>Weather — ${{w.location.name}} ${{badge(sec)}}</h2>
        <p style="font-size:1.4rem;margin:6px 0">${{w.current.temperature_c}}°C · ${{w.current.condition}}</p>
        <div class="sub">Feels like ${{w.current.apparent_temperature_c}}°C · Humidity ${{w.current.humidity_percent}}% · Wind ${{w.current.wind_speed_kmh}} km/h</div>
      </div>`;
    }}

    function renderNews(sec) {{
      if (!sec.data) return `<div class="card"><h2>News ${{badge(sec)}}</h2><p>${{sec.error}}</p></div>`;
      const items = sec.data.articles.map(a => `<li><a href="${{a.url}}" target="_blank" rel="noopener">${{a.title}}</a></li>`).join('');
      return `<div class="card"><h2>News (${{sec.data.topic}}) ${{badge(sec)}}</h2><ul>${{items}}</ul></div>`;
    }}

    function renderFx(sec) {{
      if (!sec.data) return `<div class="card"><h2>FX Rates ${{badge(sec)}}</h2><p>${{sec.error}}</p></div>`;
      const rows = Object.entries(sec.data.rates).map(([k, v]) => `<li>1 ${{sec.data.base}} = <strong>${{v}}</strong> ${{k}}</li>`).join('');
      return `<div class="card"><h2>FX (${{sec.data.date}}) ${{badge(sec)}}</h2><ul>${{rows}}</ul></div>`;
    }}

    function renderHolidays(sec) {{
      if (!sec.data) return `<div class="card"><h2>Holidays ${{badge(sec)}}</h2><p>${{sec.error}}</p></div>`;
      const items = sec.data.holidays.slice(0, 5).map(h => `<li><strong>${{h.date}}</strong> — ${{h.name}}</li>`).join('');
      return `<div class="card"><h2>Holidays (${{sec.data.country}} ${{sec.data.year}}) ${{badge(sec)}}</h2><ul>${{items}}</ul></div>`;
    }}

    function renderEarthquakes(sec) {{
      if (!sec.data) return `<div class="card"><h2>Seismic Feed ${{badge(sec)}}</h2><p>${{sec.error}}</p></div>`;
      const items = sec.data.events.map(e => `<li><strong>M${{e.magnitude ?? '?'}}</strong> — ${{e.place}}</li>`).join('');
      return `<div class="card"><h2>Earthquakes (M≥${{sec.data.min_magnitude}}) ${{badge(sec)}}</h2><ul>${{items}}</ul></div>`;
    }}

    loadDigest();
  </script>
</body>
</html>"#
    );

    Html(html)
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

# Megnix AI Browser Bridge Extension

Lets Megnix AI control your **default Chromium browser** (Microsoft Edge, Google Chrome, Brave, Opera, Vivaldi, Arc) using **text-only DOM snapshots**—no image vision model required.

## Install (1 minute)
1. Open your default browser's extensions page:
   - **Edge:** `edge://extensions`
   - **Chrome:** `chrome://extensions`
   - **Brave:** `brave://extensions`
   - **Opera / Vivaldi:** `opera://extensions` / `vivaldi://extensions`
2. Turn on **Developer mode**.
3. Click **Load unpacked** and select this folder (`assistent-main/megnix_ai/browser_extension`).
4. Start Megnix AI — the extension connects automatically to `http://127.0.0.1:47321`.

*(For **Firefox**, change `"service_worker": "background.js"` in `manifest.json` to `"scripts": ["background.js"]` and load it temporarily from `about:debugging`.)*

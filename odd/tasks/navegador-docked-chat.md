# Navegador: docked help chat, no gutter, real page thumbnails

Objective: in the Navegador only, the help bubble moves to a fixed right rail and the chat docks beside the page instead of floating over it; the start page tiles show real page thumbnails.
Branch: `feat/navegador-docked-chat`. Delivery: ask-on-risk. Test runner: Vitest (`pnpm --filter @entropia-pro/desktop test`), cargo test for Rust.

## Specs

- S1 Fixed bubble in the Navegador. User: "dejar la burbuja sobre el margen derecho en el centro vertical del margen derecho fijo, que no se pueda arrastrar". User: "para que ocupe menos la burbuja la podemos reducir un 50% ¿no?" (56px to 28px). Scope (user answer): "Solo el Navegador"; every other view keeps today's floating, draggable bubble.
- S2 Docked chat. User: "cuando lo accionamos de despliega hasta un 25% el chat en el margen derecho". User: "que el ancho del chat tenga un mínimo de 25 y un máximo de 35%". User (earlier): "cuando lo abrimos si o si tapa la página que estábamos viendo". The chat sits beside the page and narrows it; the person drags its edge between 25% and 35%; the width is remembered. It is the same conversation as the floating chat.
- S3 No gutter. User: "quiero que no haya zócalo". The page area no longer avoids the bubble.
- S4 Real thumbnails. User: "las miniaturas de la pagina quiero que sean eso una imagen con la miniatura de la página correspondiente no una sigla de dos letras mayúsculas". Option A (user: "si"): the Navegador captures the page itself when a saved site is visited.
- S6 Defaults. User: "DEJALO PRIVADO POR AHORA, y eliminá googler scholar como miniatura". Google Scholar leaves the default tiles; the Navegador's tabs stay incognito. User: "habría que incorporar como miniatura de fábrica https://openalex.org/ en reemplazo de google academico": OpenAlex takes Scholar's place (seven defaults).
- S5 Style. User: "fijate de respetar el etilo y la estética de la app nunca html crudo". Existing components (IconButton, ResizeHandle, ActionIcon, tokens), no raw controls.

## Tasks

| ID | Specs | Route | Status | Commit |
|---|---|---|---|---|
| T1 | S1, S2, S3, S5 | inline | done | 6238f4d5 |
| T2 | S4, S5 | inline | done | 088dea59 |
| T3 | S6 | inline | done | eb1d01c1, (OpenAlex commit) |

## Log

- L1 (2026-11-30, user, verbatim): "si, investiguemos bien primero, encontré otro problema que limita más lo del chat, es que cuando lo abrimos si o si tapa la página que estábamos viendo, esto me hace pensar que una salida posible es dejar la burbuja sobre el margen derecho en el centro vertical del margen derecho fijo, que no se pueda arrastrar y que cuando lo accionamos de despliega hasta un 25% el chat en el margen derecho ¿me explico?, antes de aplicarlo armá un boceto del diseño y muéstramelo"
- L2 (user, verbatim): "para que ocupe menos la burbuja la podemos reducir un 50% ¿no? y que el ancho del chat tenga un mínimo de 25 y un máximo de 35% ¿se peude?"
- L3 (user, verbatim): "si, arrancá, fijate de respetar el etilo y la estética de la app nunca html crudo". Scope question answered "Solo el Navegador".
- L4: design. One HelpBubble instance for the whole app; NavegadorView registers a rail slot and a chat slot (`lib/help-dock.ts`) and the bubble and panel attach there while the view is mounted, so the conversation is the same one. The chat edge reuses `ResizeHandle` from `@entropia/ui`.
- L5: T1 RED then GREEN: 4 docked-bubble tests and 3 dock-width tests failed before the code; Navegador dock tests and the no-gutter test pass. The fixed-overlays guard requires `{@attach portal}`, so the bubble keeps the portal and a second attachment moves it into the view's slot. Full desktop suite 4823 passed, lint, typecheck (Lite) and format clean. Not verified visually yet.
- L6: T2. Capture: WebView2 `CapturePreview` (Windows) and WebKitGTK `snapshot` (Linux) on the active tab, no new crates (`webview2-com`, `windows` Win32_UI_Shell, `gtk::cairo`, `image` already in the tree). macOS has no capture yet: tiles show a browser icon there. The view asks for a capture 1.5 s after a tile site's page loads, while not covered; the backend keeps it only when the page is still on that site, shrinks it to 320x200 and stores it under the cache (`navegador-thumbs/<host>.png`). Monograms removed. RED: 2 view tests and the helper tests failed before the code. Checks: cargo thumbs tests 4 passed, app_acl 15 passed, clippy -D warnings and fmt clean (Windows), desktop suite 4829 passed, lint, typecheck (Lite), format clean. The Linux capture code compiles only in CI; nothing is verified visually yet.
- L7 (2026-12-01, user, verbatim): "DEJALO PRIVADO POR AHORA, y eliminá googler scholar como miniatura". Context: Scholar showed Google's unusual-traffic page in the incognito tabs and worked after signing in. A persistent profile was researched (separate data_directory on Windows/Linux, data_store_identifier on macOS 14+, unverified two WebView2 environments in one window) and deferred. A list the person already saved keeps its tiles; only the defaults change.
- L8 (2026-12-01, user, verbatim): "habría que incorporar como miniatura de fábrica https://openalex.org/ en reemplazo de google academico". OpenAlex sits where Scholar was, between AHIRA and DuckDuckGo.

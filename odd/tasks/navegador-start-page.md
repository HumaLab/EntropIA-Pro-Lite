# Navegador: overlay and resize fixes, start page, search from the address bar

Objective: fix two Navegador bugs found in the 1.9.2 QA, add a start page of editable site shortcuts, and search from the address bar.
Branch: `feat/navegador-start-page`. Delivery: ask-on-risk. Test runner: Vitest (`pnpm --filter @entropia-pro/desktop test`), cargo test for Rust.

## Specs

- S1 (bug) The Navegador covers app overlays. User: "creo que quedó detrás del navegador, hallazgo en el navegador, es un bug, tapa la ventana emergente y tapa también el burbuja del chat". While an approval dialog or the help-chat bubble panel is open, the page must not draw over it.
- S2 (bug) The Navegador does not follow the window size. User: "el navegador no se adapta al cambio en el tamaño de la app, cuando minimizo no minimiza y viceversa". After the window is resized, maximized, restored or minimized and restored, the page fills the page area again.
- S3 (feature) Start page. User: "quiero que la pantalla inicial tenga miniaturas de acceso a paginas web ampliable y modificable-editable: hlab.com.ar, https://archive.org/ , https://americalee.cedinci.org/s/americalee/page/bienvenides , https://www.europeana.eu/es/collections , https://ahira.com.ar/ , https://scholar.google.com/ , https://duckduckgo.com/". A blank tab shows a grid of tiles for those seven sites (the user's sketch: tiles in rows and a "+" tile). The person can add, edit and remove tiles; the list persists.
- S4 (feature) Search from the address bar. User: "me gustaría incorporar un motor de búsqueda directamente en el navegador como tiene chrome que cuando escribís en el campo de direcciones url y no es una URL busca en google". Default engine: DuckDuckGo (user: "si", to "¿Arranco con DuckDuckGo de fábrica?"). The start page can switch to Brave, Google or Startpage.

## Tasks

| ID | Specs | Route | Status | Commit |
|---|---|---|---|---|
| T1 | S1, S2 | inline | done | d09a48a7 |
| T2 | S3 | inline | done | (feature commit) |
| T3 | S4 | inline | done | (feature commit) |

## Log

- L1 (2026-11-30, user, verbatim): "Si, pero espera que te mando mas info: el navegador no se adapta al cambio en el tamaño de la app, cuando minimizo no minimiza y viceversa . Además quiero que la pantalla inicial tenga miniaturas de acceso a paginas web ampliable y modificable-editable: hlab.com.ar, https://archive.org/ , https://americalee.cedinci.org/s/americalee/page/bienvenides , https://www.europeana.eu/es/collections , https://ahira.com.ar/ , https://scholar.google.com/ , https://duckduckgo.com/ Además me gustaría incorporar un motor de búsqueda directamente en el navegador como tiene chrome que cuando escribís en  el campo de direcciones url y no es una URL busca en google, que motor de búsqueda se pude integrar ¿se puede un Brave por ejemplo???"
- L2: the approval dialog is portalled into `[data-overlay-root]`, which NavegadorView already watches to hide the page. So S1 and S2 share one suspect: the view's calls (hide, set bounds) do not reach the backend. Reproducing on a dev profile (`qa-nav`).
- L3: root cause of S1 and S2. Since the help bubble (`ad66adaf`, 1.8.0) both its button and its panel are portalled into `[data-overlay-root]`, so NavegadorView counted the root as permanently covered: `syncBounds` returned early (no resize ever reached the backend) and the hide effect never fired again for a real dialog. RED: two view tests failed before the fix. Fix: `overlayCovers` ignores `data-overlay-passive` and `hidden` children; the page area avoids the bubble (`avoidObstacle`).
- L4: verified on the `qa-nav` dev profile (Lite, Windows) with temporary backend logging (removed): after maximize the page got 1848x690, after restore 1208x450 (asked == actual); opening the help panel sent `set_visible false`, closing it `true`. A typed phrase opened DuckDuckGo results. Start page renders the seven tiles.
- L5: "ampliable" read as "you can add more" (the "+" tile in the user's sketch). The engine picker lives on the start page, not in Configuración.

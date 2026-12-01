# Release 1.9.3

## Part 1 — Release notes (draft for the GitHub release body)

## Español

Esta versión le da al Navegador una página de inicio con tus sitios y el chat de Ayuda al costado de la página, y hace que el agente de investigación trabaje siempre sobre el archivo actual.

**No agrega migraciones.** Un equipo con 1.9.2 sigue sincronizando con uno que tenga 1.9.3.

### Pro y Lite

- **Página de inicio del Navegador.** Una pestaña nueva muestra tus sitios como tarjetas: HLab, Internet Archive, AméricaLee, Europeana, AHIRA, OpenAlex y DuckDuckGo para empezar. Podés agregar, editar y quitar sitios. Las tarjetas muestran una miniatura real de la página después de la primera visita.
- **Buscar desde la barra de direcciones.** Lo que escribas en la barra que no sea una dirección se busca con el buscador que elijas en la página de inicio: DuckDuckGo (por defecto), Brave, Google o Startpage.
- **El chat de Ayuda al costado de la página.** En el Navegador, la burbuja de Ayuda queda fija en un riel a la derecha y el chat se abre en una columna junto a la página, que podés ensanchar entre el 25 % y el 35 % del ancho, en lugar de flotar encima.
- **El Navegador sigue a la ventana.** La página vuelve a acomodarse al cambiar el tamaño de la ventana, maximizarla o restaurarla, y se oculta cuando aparece un diálogo, como la aprobación de un asistente.
- **El agente de investigación ve el archivo actual.** Un trabajo de investigación nuevo ya no usa una copia vieja de los fragmentos: ve lo que se agregó, el OCR corregido y lo que se borró o cambió de colección desde el último trabajo, sin reiniciar la app.
- **Búsqueda en el espacio correcto.** El agente compara la consulta solo con fragmentos calculados con el mismo modelo de embeddings. Los de otro modelo se siguen encontrando por sus palabras, y el trabajo lo registra.
- **Fechas en la verificación.** El verificador recibe la fecha de cada documento, para no leer como contradicción dos fuentes de momentos distintos que describen estados distintos.
- **Buscar en páginas todavía sin procesar.** En Configuración → Agente, la opción «Buscar en páginas sin fragmentos» suma al agente las páginas que ya tienen texto pero todavía no se dividieron en fragmentos. Viene apagada.

## English

This release gives the Navegador a start page with your sites and puts the Help chat beside the page, and keeps the research agent working on the current archive.

**No migrations.** A machine on 1.9.2 keeps syncing with one on 1.9.3.

### Pro and Lite

- **Navegador start page.** A new tab shows your sites as tiles: HLab, Internet Archive, AméricaLee, Europeana, AHIRA, OpenAlex and DuckDuckGo to begin with. You can add, edit and remove sites. Tiles show a real thumbnail of the page after the first visit.
- **Search from the address bar.** Text in the address bar that is not an address is searched with the engine you pick on the start page: DuckDuckGo (default), Brave, Google or Startpage.
- **The Help chat beside the page.** In the Navegador the Help bubble sits fixed on a right rail and the chat opens in a column next to the page, resizable between 25% and 35% of the width, instead of floating over it.
- **The Navegador follows the window.** The page resizes again when the window is resized, maximized or restored, and hides when a dialog shows up, such as an assistant approval.
- **The research agent sees the current archive.** A new research job no longer uses a stale copy of the chunks: it sees what was added, corrected OCR, and what was deleted or moved to another collection since the last job, without restarting the app.
- **Search in the right space.** The agent compares the query only with chunks computed by the same embedding model. Chunks from another model are still found by their words, and the job records it.
- **Dates in verification.** The verifier receives each document's date, so two sources from different moments describing different states are not read as a contradiction.
- **Search pages not yet processed.** In Settings → Agent, the "Search pages without chunks" option adds pages that already have text but no chunks yet. It is off by default.

---

## Part 2 — Release checklist

- [x] Version bump — `pnpm version:bump 1.9.3`; `pnpm version:check` passes (Store 1.9.3.0). `Cargo.lock` carries only the version line (the local entropia-agent patch stays out).
- [x] `cargo audit`: no vulnerabilities (9 allowed warnings, as in 1.9.2).
- [x] No migration: the last one is still `0066_transcription_versions.sql` (1.8.7).
- [x] Runtime packs unchanged since v1.9.2: no change under `runtime-pack/`, Python scripts or requirements. The same four packs are reused.
- [x] Runtime bootstrap for **app_version 1.9.3**, all four entries in production (Publish Runtime Bootstrap with `reuse_from_app_version=1.9.2`, one run per pack, in sequence):
  - CPU `2026.11.10` Windows (46662468582) and Linux (46662596688)
  - CUDA `2026.11.24-cuda129` Windows (46662698996) and Linux (46662825412)

  `check-runtime-bootstrap.mjs --app-version 1.9.3` passes on both platforms.
- [ ] PR to main, CI green, merge.
- [ ] Push tag `v1.9.3` on main; release run passes with all assets.
- [ ] Release published: «EntropIA Pro & Lite v1.9.3», Part 1 as the body.
- [ ] Pro Store MSIX 1.9.3.0 built with `build-pro-store-msix.ps1` from the release MSI; Lite MSIX 1.9.3.0 from the release run. The Store version is set by hand.
- [ ] Upload Pro and Lite MSIX 1.9.3.0 to Partner Center with their release notes.

# Release 1.9.4

## Part 1 — Release notes (draft for the GitHub release body)

## Español

Esta versión importa los paquetes de la app móvil EntropIA App, importa carpetas enteras con sus subcarpetas y deja que el chat de Ayuda abra páginas en el Navegador.

**No agrega migraciones.** Un equipo con 1.9.3 sigue sincronizando con uno que tenga 1.9.4.

### Pro y Lite

- **Paquetes de EntropIA App.** En Importar fuentes, «Importar paquete de EntropIA App» abre un `.entropia.zip` de la app móvil. Antes de escribir nada, el escritorio revisa el paquete completo y muestra su huella y qué va a importar. Un lote se convierte en una colección. Las fotos y las páginas de documentos entran en orden, con la versión editada guardada junto al original sin tocar. Una entrevista conserva su audio, consentimiento, participantes y marcas. Al terminar muestra un código de acuse de 8 caracteres para comparar con la app. Si el paquete ya estaba importado, lo dice y vuelve a mostrar el código.
- **Reimportar un paquete.** La misma revisión no cambia nada. Una revisión más nueva actualiza el ítem, y las páginas que quitó pasan a un ítem aparte, «Páginas quitadas — <título>»: nunca se borran. Una revisión más vieja se saltea.
- **El consentimiento se respeta.** Si la entrevista no permite guardarse en la nube, su audio nunca se sincroniza. Si no permite un servicio de transcripción, solo se puede transcribir con un motor local.
- **Importar una carpeta con subcarpetas.** «Elegir carpeta» toma una carpeta entera, y también funciona soltar una carpeta sobre una colección. Cada archivo guarda su ruta dentro de la carpeta, por ejemplo `Fondo/Caja 2/f2.jpg`, y cada subcarpeta aparece como su propio grupo en la colección, en orden de ruta.
- **Importar desde más lugares.** Además de Inicio, el botón de importar está en la barra de Colecciones y en la barra lateral, junto a «Nueva colección».
- **La Ayuda abre páginas en el Navegador.** Pedile al chat de Ayuda que abra una página o haga una búsqueda y la carga en el Navegador, en vez de explicar los pasos. Un asistente externo también puede pedirlo, pero la página se abre recién cuando lo aprobás.

## English

This release imports packages from the EntropIA App mobile app, imports whole folders with their subfolders, and lets the Help chat open pages in the Navegador.

**No migrations.** A machine on 1.9.3 keeps syncing with one on 1.9.4.

### Pro and Lite

- **EntropIA App packages.** In Import sources, "Import EntropIA App package" opens a `.entropia.zip` from the mobile app. Before anything is written, the desktop checks the whole package and shows its fingerprint and what it will import. A batch becomes a collection. Photos and document pages come in page order, with the edited version stored beside the untouched original. An interview keeps its audio, consent, participants and markers. At the end it shows an 8-character acknowledgement code to compare with the app. If the package was already imported, it says so and shows the code again.
- **Reimporting a package.** The same revision changes nothing. A newer revision updates the item, and pages it removed move to a separate item titled «Páginas quitadas — <title>»: they are never deleted. An older revision is skipped.
- **Consent is enforced.** If an interview does not allow cloud storage, its audio never syncs. If it does not allow a transcription service, only a local engine can transcribe it.
- **Import a folder with subfolders.** "Choose folder" takes a whole folder, and dropping a folder on a collection works too. Each file keeps its path inside the folder, for example `Fondo/Caja 2/f2.jpg`, and each subfolder shows up as its own group in the collection, in path order.
- **Import from more places.** Besides Home, the import button is in the Collections toolbar and in the sidebar, next to "New collection".
- **Help opens pages in the Navegador.** Ask the Help chat to open a page or run a search and it loads it in the Navegador instead of explaining the steps. An external assistant can ask for it too, but the page opens only once you approve it.

---

## Part 2 — Release checklist

- [x] Version bump — `pnpm version:bump 1.9.4`; `pnpm version:check` passes (Store 1.9.4.0). `Cargo.lock` carries only the version line (the local entropia-agent patch stays out).
- [x] `cargo audit`: no vulnerabilities (8 allowed warnings).
- [x] No migration: the last one is still `0066_transcription_versions.sql` (1.8.7). The package state goes under the reserved metadata key `__entropia_app_package`.
- [x] Runtime packs unchanged since v1.9.3: no change under `runtime-pack/`, Python scripts or requirements. The same four packs are reused.
- [x] Runtime bootstrap for **app_version 1.9.4**, all four entries in production (Publish Runtime Bootstrap with `reuse_from_app_version=1.9.3`, one run per pack, in sequence):
  - CPU `2026.11.10` Windows (46993639677) and Linux (46993726275)
  - CUDA `2026.11.24-cuda129` Windows (46993836276) and Linux (46993911624)

  `check-runtime-bootstrap.mjs --app-version 1.9.4` passes on both platforms.
- [x] PR to main, CI green, merge (#496, merge commit `b0412f95`).
- [x] Push tag `v1.9.4` on main; release run passes with all assets (run 47013968484: the macOS arm64 smoke was cancelled without a runner, a rerun of the failed job passed and attached the Lite `.deb` and `.dmg`; 7 assets).
- [x] Release published: «EntropIA Pro & Lite v1.9.4», Part 1 as the body.
- [x] Pro Store MSIX 1.9.4.0 built with `build-pro-store-msix.ps1` from the release MSI; Lite MSIX 1.9.4.0 from the release run. The Store version is set by hand.
- [x] Upload Pro and Lite MSIX 1.9.4.0 to Partner Center with their release notes.

Internal, not in the notes: Tauri 2.13 and Rust 1.94 (#489; `tauri-plugin-mcp-bridge` removed from dev builds until upstream supports 2.13); entropia-agent bumps #486 and #490 (docs and repo housekeeping only).

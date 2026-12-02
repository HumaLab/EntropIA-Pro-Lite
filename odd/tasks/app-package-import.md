# App package import (EntropIA App → Lite/Pro)

Import `.entropia.zip` packages from the mobile app into Lite and Pro. Branch `feat/app-package-import`, own worktree `../EntropIA-Pro-Lite-worktrees/app-package-import`. Delivery: ask-on-risk. Runner: `cargo test --lib app_package` (Lite build) + `pnpm --filter @entropia-pro/desktop test`.
Contract: `G:\EntropIA-Stack\EntropIA-App\spec\package-v1.md` (with the six amendments applied, app commit `9dc955e`), schema, `examples/`, `tools/validate-package.py`, `tools/item-digest.py`.

## Specs

- **S1** UI entry, Lite and Pro: «En la interfaz de Lite y de Pro, una opción visible: «Importar paquete de EntropIA App», que abre un selector de archivos `.entropia.zip`.»
- **S2** «Validar TODO el paquete antes de escribir nada (reglas del zip, BagIt, checksums, schema, límites, schema_version), respetando los alcances de error de la especificación: alcance «paquete»: no se importa nada y no queda nada escrito; alcance «ítem»: ese ítem se rechaza y se lista, el resto se importa.» Every `invalid/` example fails with the code and scope of `expected.json`; every `valid/` example imports. Validation and parsing live in Rust.
- **S3** «Mostrar la HUELLA (primeros 8 hex del sha256 de los bytes exactos de `manifest-sha256.txt`) antes de importar».
- **S4** Data mapping (approved 2026-12-02): batch → one collection named `batch.name`, reused on reimport (found through the items of that `batch.id`); item → one `items` row; page/photo → image asset, `sort_index` = list order, original copied byte for byte, edited stored as `<stem>_v1` and made current (the image-version family convention); interview audio → `audio` asset, untouched; Dublin Core → user metadata keys (`subject` joined with `; `, participants → `contributor` as «Nombre (rol)»); identity, revision, digest, page/original map, audio sha, consent, participants and markers → reserved key `__entropia_app_package`. No migration. «Entrevistas con consentimiento `pending` o `denied`: se saltean». «Los originales se guardan tal cual, byte a byte; nunca se recomprimen ni se modifican.»
- **S5** Reimport: «el mismo ítem con la misma `revision` no se duplica. Una revisión nueva actualiza el ítem según «Cómo comparar paquetes», y los conflictos usan los códigos de la especificación (`revision_content_conflict`, `original_changed`, `audio_changed`).» Same revision compares the spec's item digest. Older revision: skipped, «revisión anterior a la importada». Removed page: moved (asset row and files) to a separate item «Páginas quitadas — <título>» in the same collection, never deleted. Missing item: kept, listed «ya no está en el lote».
- **S6** «Al terminar, mostrar un resumen (importados, salteados, rechazados con su motivo) y el CÓDIGO DE ACUSE de 8 caracteres». «Vector de prueba: los pares a/1 y b/2 dan el acuse `6408fdc5`.» Ack over items present at that revision after import (imported now + unchanged already present); matches `expected.json` `ack`.
- **S7** Consent enforcement (decided 2026-12-02, recommendation accepted): an interview with `allow_cloud_storage: false` never has its audio uploaded by sync; `allow_transcription_service: false` blocks external transcription for that audio. The UI explains it.
- **S8** «Textos de interfaz en español e inglés, con las mismas convenciones del resto de la app.» «Nada de datos personales ni fotos reales en el repositorio: solo los ejemplos sintéticos de spec/examples.»

## Tasks

| ID | Specs | Route | Status | Commit |
|---|---|---|---|---|
| T1 | S2, S3 | inline | done: 45/45 examples (code+scope), digest/ack vectors; RED by mutation (`jpeg_corrupt`→`jpeg_truncated` fails the invalid test) | f7339325 |
| T2 | S4, S5, S6 | inline | done: 12 import tests on a migrated archive (all valid examples, byte-identical originals, `_v1` edited, consent skip, idempotent reimport, update + removed pages, older revision, the three conflict codes, package scope writes nothing, `package_changed`, missing items); RED by mutation (older-revision and unchanged branches each fail a test); commands `app_package_inspect` / `app_package_import` | cd4c9e18 |
| T3 | S7 | inline (Risk item 2: guard) | done: guards at the single AssemblyAI entry (`transcribe_with_assemblyai_provider`, every mode and fallback) and at `prepare_asset_push` (row and blob skipped); RED by mutation (both tests fail with the guards off); sync 513 + transcription 58 tests green; independent verifier pending | (this commit) |
| T4 | S1, S6, S8 | inline | pending | |

## Log

- **L1** (2026-12-02, user, verbatim): «Necesito implementar en EntropIA Lite y Pro el IMPORTADOR de paquetes de EntropIA App (la app móvil: G:\EntropIA-Stack\EntropIA-App). Hoy no existe: la app genera archivos `.entropia.zip`, pero el escritorio no los puede leer. […] Pruebas primero: todos los ejemplos válidos se importan; cada inválido falla con el código y el alcance esperados; el acuse coincide con el vector de prueba y con `expected.json`; reimportar es idempotente.» (full request in the session transcript)
- **L2** (2026-12-02) Plan and mapping approved; cloud/transcription enforcement added (S7). Six spec amendments proposed (`odd/plans/app-package-v1-spec-amendments.md`), applied by the user in EntropIA-App and verified: 45/45 examples match `expected.json` with the reference validator; spec tool tests 11/11 OK.
- **L3** `zip` becomes a non-optional dependency (Lite had none). Lock unchanged: `zip 9.4.1` was already resolved for Pro.
- **L4** `unicode-normalization` added for the NFC name fold: the lock gains one dependency edge only. The 45 fixture zips are registered as `kind: fixture` in `binary-provenance.json` (`binaries:check` OK, 57 files); they are byte-identical to EntropIA-App `spec/examples` at 7432910.

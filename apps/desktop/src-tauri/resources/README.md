# Recursos empaquetados de Tauri

**English:** [README.en.md](./README.en.md)

Este directorio contiene los recursos empaquetados por Tauri, las licencias asociadas, los activos de OCR nativo y los _fixtures_ del `runtime-pack` de EntropIA Pro.

## Contenido del directorio

| Ruta | Propósito |
| --- | --- |
| `provider-compatibility.json` | Cadena de respaldo de esquemas para la transcripción con AssemblyAI en EntropIA Lite; se empaqueta con la aplicación para funcionar sin descarga previa. |
| `fonts/LICENSE` | Avisos de licencia (SIL Open Font License 1.1) de las familias tipográficas incluidas en la aplicación (paquetes Fontsource, subconjuntos `latin` y `latin-ext`). |
| `lib/pdfium.dll` y `lib/LICENSE` | Biblioteca nativa PDFium para Windows x86_64 y su licencia (`bblanchon/pdfium-binaries`). |
| `tools/uv/` | Binarios fijados de `uv` `0.6.14` para Windows (`windows-x86_64/uv.exe` y `windows-aarch64/uv.exe`). |
| `tools/llama-server/` | Directorio poblado en tiempo de compilación para instaladores `.deb` de Linux Pro mediante `apps/desktop/scripts/fetch-llama-server.sh` (no versionado en git). |
| `models/embeddings/bge-m3/` | Directorio reservado para embeddings locales BGE-M3 en ONNX; los pesos no se versionan en git y se descargan bajo demanda en el almacenamiento de modelos del usuario. |
| `models/ner/` | Directorio marcador (`.gitkeep`); el modelo NER local `es_core_news_md` de spaCy se distribuye dentro del `runtime-pack` administrado de Pro. |
| `models/ocr/` | Archivos MNN empaquetados de PP-OCRv5 Latin para el motor OCR nativo (OCRL). |
| `runtime-pack/` | _Fixtures_ estructurales (`windows-x86_64` y `linux-x86_64`) y documentación de mantenimiento del entorno Python administrado de Pro. |

## Procedencia de los binarios

Cada binario versionado en el repositorio está fijado por SHA-256, tamaño y origen en `apps/desktop/src-tauri/binary-provenance.json`.

- `pnpm binaries:check` valida el manifiesto y comprueba que cada binario registrado en git coincida con su hash esperado.
- `pnpm binaries:verify-upstream` descarga los binarios originales publicados y verifica que sean idénticos byte a byte a la versión fijada.

Integración continua ejecuta ambas comprobaciones de forma semanal y en cada pull request que modifique estas rutas.

`lib/pdfium.dll` (`bblanchon/pdfium-binaries`, etiqueta `chromium/7543`) y los binarios `uv.exe` (Astral `0.6.14`) están verificados como idénticos byte a byte a sus lanzamientos oficiales. Permanecen en el repositorio porque `tauri.windows.conf.json` se fusiona en toda compilación de Windows (incluido `cargo test` en CI), de modo que migrarlos a descarga en tiempo de compilación requeriría un paso de obtención en cada trabajo de Windows y en desarrollo local.

Los modelos `.mnn` de `models/ocr/` y el MSIX base se mantienen con hashes fijados sin una fuente pública reproducible registrada; su procedencia exacta debe documentarse cuando se regeneren.

## Bibliotecas nativas

- **Windows (`lib/pdfium.dll`)**: biblioteca nativa PDFium para renderizado PDF en Windows x86_64, fijada a `bblanchon/pdfium-binaries` (`chromium/7543`) y verificada mediante `apps/desktop/src-tauri/binary-provenance.json` (licencia en `lib/LICENSE`). En tiempo de ejecución se resuelve en tres niveles: recurso empaquetado → ruta de desarrollo → biblioteca del sistema.
- **Linux y macOS (`resources/pdfium/`)**: los binarios de PDFium no se versionan en git. Se descargan en tiempo de compilación desde la misma etiqueta `chromium/7543` con verificación SHA-256 mediante `apps/desktop/scripts/fetch-pdfium.sh <linux-x64|mac-univ>` hacia `resources/pdfium/` (`libpdfium.so` o `libpdfium.dylib` junto con `LICENSE`). En Linux los empaquetan únicamente los overlays explícitos `tauri.pro.linux.conf.json` y `tauri.lite.linux.conf.json` (no `tauri.linux.conf.json`), por lo que `cargo build` y `cargo test` no requieren descarga previa. El resolutor de `src/ocr/pdf.rs` descarta cualquier candidato que no sea una biblioteca nativa válida (cabecera ELF/PE/Mach-O/fat y tamaño ≥ 1 MiB).
- **`lib/linux-x86_64/` (eliminado)**: los antiguos marcadores de texto fueron trasladados a `tests/fixtures/resource-audit/` como artefactos de auditoría y ya no se empaquetan en Linux.
- **ONNX Runtime**: los paquetes de `runtime-pack` pueden incluir `onnxruntime.dll` / `libonnxruntime.so` bajo `runtime-pack/<platform>/resources/lib/` para los componentes que dependen de ONNX Runtime.

## Herramientas empaquetadas y de tiempo de compilación

- `tools/uv/windows-x86_64/uv.exe`: `uv` `0.6.14` empaquetado en los instaladores de Windows x64.
- `tools/uv/windows-aarch64/uv.exe`: `uv` `0.6.14` para Windows ARM64, conservado en el repositorio para un futuro instalador ARM64 (no se incluye en instaladores x64). En tiempo de ejecución la resolución prioriza recursos empaquetados, luego recursos de desarrollo, luego la copia administrada heredada en datos de aplicación y por último el `PATH` del sistema.
- `tools/llama-server/`: poblado únicamente en tiempo de compilación para los instaladores `.deb` de Linux Pro mediante `apps/desktop/scripts/fetch-llama-server.sh linux-x64` (compila `llama-server` y sus bibliotecas compartidas desde la revisión fijada de `llama.cpp`, con CUDA por defecto o con `--cpu`, y se empaqueta vía `tauri.pro.linux.conf.json`). No se sube a git; en Windows la aplicación descarga bajo demanda la versión oficial de `llama.cpp` correspondiente (`src/ocr/llama_server_download.rs`).

## Fixtures de runtime-pack

- `runtime-pack/windows-x86_64/` y `runtime-pack/linux-x86_64/` existen en el repositorio como **packs de fixture mínimos viables**.
- Cada fixture incluye `manifest.json`, lanzadores de marcador para Python y `uv`, scripts administrados, marcadores de caché, notas de `wheelhouse/` y rutas espejo para bibliotecas nativas.
- `payload_profile: fixture` indica que estos packs son estructuralmente válidos y empaquetables, pero no contienen los binarios ni cachés pesados de producción.
- `release_injection_required: true` declara que el fixture no constituye un runtime completo: la aplicación obtiene el runtime real en el primer arranque, no desde el instalador.
- El runtime administrado y su descarga inicial pertenecen exclusivamente a **EntropIA Pro** (`local-ml`). **EntropIA Lite** emplea proveedores remotos y no descarga ni utiliza este runtime local.
- **Modelo de distribución: instalador liviano.** El instalador incluye solo el fixture; el runtime de IA se aloja aparte en la etiqueta `runtime-bootstrap` (dividido por debajo de 2 GiB por archivo y firmado con Ed25519). Al iniciar, la aplicación descarga las partes de forma reanudable con indicador de progreso, pausa y reintento, verifica la firma y el SHA-256 completo y configura automáticamente el entorno desde el `wheelhouse/` sin conexión. No se incrusta el runtime en el instalador porque NSIS y WiX no admiten paquetes superiores a 2 GiB.

### Flujo de lanzamiento del runtime

1. **Build Runtime Pack** (`.github/workflows/build-runtime-pack.yml`): se ejecuta manualmente para cada plataforma objetivo —`windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` y `linux-x86_64-cuda`—, ensambla el pack completo y sube el artefacto `runtime-archive` para `windows-x86_64` o `runtime-archive-<platform>` para las otras tres plataformas (`runtime-archive-linux-x86_64`, `runtime-archive-windows-x86_64-cuda`, `runtime-archive-linux-x86_64-cuda`).
2. **Publish Runtime Bootstrap** (`.github/workflows/publish-runtime-bootstrap.yml`): toma el `runtime_pack_run_id` correspondiente, divide el archivo por debajo de 2 GiB por asset (`part_size`, por defecto `1900M`), sube las partes a la etiqueta `runtime-bootstrap` y publica un `manifest.json` firmado con Ed25519.
3. **Release** (al publicar una etiqueta `v*`): construye los instaladores livianos de EntropIA Pro (NSIS y MSI en Windows; DEB en Linux) con la URL del manifiesto y la clave pública integradas en el binario. Antes de compilar, verifica mediante `apps/desktop/scripts/check-runtime-bootstrap.mjs` que el manifiesto firmado contenga la entrada exacta de versión y plataforma, y `build.rs` falla de forma cerrada si una compilación de lanzamiento empaqueta el fixture sin fuente configurada.

Véanse `scripts/prepare_runtime_payload.py`, `scripts/materialize_windows_runtime_payload.py`, `scripts/build_runtime_pack.py`, `scripts/runtime-pack-smoke.py`, [MAINTENANCE.md](./runtime-pack/MAINTENANCE.md) y el `ASSEMBLY_NOTES.md` de cada plataforma para el contrato completo de ensamblado.

## Modelos OCR

### OCR nativo (OCRL)

- **PP-OCRv5 Latin (empaquetado, predeterminado)**: los archivos MNN en `models/ocr/` proveen el motor OCR nativo sin descarga adicional:
  - `PP-OCRv5_mobile_det.mnn`
  - `latin_PP-OCRv5_mobile_rec_infer.mnn`
  - `PP-LCNet_x1_0_doc_ori.mnn`
  - `ppocr_keys_latin.txt`
- **PP-OCRv6 Tiny (opcional, descarga en tiempo de ejecución)**: perfil liviano MNN (`PP-OCRv6_tiny_det.mnn`, `PP-OCRv6_tiny_rec.mnn`, `ppocr_keys_v6_tiny.txt`) que puede descargarse bajo demanda desde una revisión fijada con verificación de tamaño y SHA-256 (`src/ocr/ppocr_v6_local.rs`). Se almacena en el directorio de caché/modelos del usuario (`<cache>/models/ppocr-v6-tiny`) y no se versiona en este directorio.

### OCR de alta calidad local (OCRH)

- **Backends GGUF mediante `llama-server`**: EntropIA Pro admite reconocimiento local con **GLM-OCR GGUF** (`GLM-OCR-Q8_0.gguf` y `mmproj-GLM-OCR-Q8_0.gguf`) y **PaddleOCR-VL 1.6 GGUF** (`PaddleOCR-VL-1.6-GGUF.gguf` y `PaddleOCR-VL-1.6-GGUF-mmproj.gguf`). Estos archivos se descargan bajo demanda en los directorios de datos/caché de modelos del usuario y no se versionan en git.
- **Ruta Python administrada**: **PaddleOCR-VL** y la detección de diseño con **PP-DocLayoutV3** se ejecutan mediante el entorno Python administrado y sus cachés locales, sin requerir archivos de modelo versionados en `resources/models/ocr/`.

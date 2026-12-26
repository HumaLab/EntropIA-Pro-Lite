# Avisos de terceros y política de payloads de release

**English:** [THIRD_PARTY_NOTICES.en.md](./THIRD_PARTY_NOTICES.en.md)

EntropIA (Pro y Lite) depende de crates de Rust, paquetes de Node.js, librerías nativas y, en Pro, de un entorno Python administrado, modelos de IA y artefactos de runtime. Este documento establece la política de revisión para releases y resume los componentes conocidos; todavía no constituye un SBOM completo autogenerado.

## Regla de release

No debe publicarse un instalador autocontenido salvo que cada artefacto de runtime empaquetado sea trazable y legalmente redistribuible.

Antes de firmar o publicar un instalador final, verificar:

- [ ] Las licencias de las dependencias de Rust y Node.js son compatibles con la redistribución.
- [ ] Los wheels de Python incluidos en el wheelhouse de release fueron revisados por licencia.
- [ ] Las librerías nativas fueron revisadas por licencia y fijadas por versión.
- [ ] Los modelos empaquetados o cachés presembradas cuentan con términos compatibles con la redistribución.
- [ ] `runtime-pack-smoke.py --release --install-probe` finaliza con éxito sobre el `runtime-pack` ensamblado.
- [ ] Las notas de release incluyen hashes verificables de los instaladores.

## Componentes de runtime y modelos conocidos

| Componente | Propósito | Fuente o ruta actual | Estado de revisión y licencia |
| --- | --- | --- | --- |
| Pdfium | Renderizado y extracción de texto de PDF (Pro y Lite) | `resources/lib/pdfium.dll` en el repositorio; en Linux y macOS se descarga durante la compilación con `apps/desktop/scripts/fetch-pdfium.sh` | Fijado a `bblanchon/pdfium-binaries` `chromium/7543` (BSD-3-Clause / Apache-2.0); la copia de Windows está verificada byte a byte en `binary-provenance.json`. |
| ONNX Runtime | Consumidores ONNX activos en Pro: embeddings `BGE-M3` local, reranker RAG `bge-reranker-v2-m3` y `parakeet-rs` (Parakeet TDT 0.6B v3 + Nemotron-3 Sortformer v3) | Payload de release `resources/lib/onnxruntime.dll` o `resources/lib/libonnxruntime.so` | Requerido en los payloads de release (MIT). El NER ONNX heredado fue eliminado y el código residual `layout_onnx.rs` (`PP-DocLayout-L`) está inactivo. |
| `uv` | Bootstrap del entorno Python administrado (Pro) | `resources/tools/uv/*`, payload de runtime `uv/` | Fijado a `uv` `0.6.14` (MIT OR Apache-2.0) en `binary-provenance.json`; el binario incluido en el payload sigue el manifiesto del `runtime-pack`. |
| Runtime Python | Subprocesos de Python para OCR, NLP y transcripción (Pro) | Payload de release `python/` | Debe ser redistribuible y estar fijado por versión (Python 3.11, PSF-2.0). |
| Wheelhouse Python | Instalación offline de dependencias de IA (Pro) | Payload de release `wheelhouse/` | Debe generarse únicamente a partir de paquetes revisados. |
| Wheels CUDA 12.9 (`paddlepaddle-gpu`, `nvidia-cudnn-cu12`, `nvidia-cublas-cu12`, `nvidia-cuda-runtime-cu12`) | Aceleración GPU NVIDIA en los runtime packs `-cuda` (`windows-x86_64-cuda`, `linux-x86_64-cuda`) | Empaquetados en `wheelhouse/` de los runtime packs `-cuda` desde el índice `cu129` de PaddlePaddle y PyPI | **Revisión pendiente obligatoria:** `paddlepaddle-gpu` es Apache-2.0, pero los wheels `nvidia-*` se rigen por las licencias redistribuibles del CUDA Toolkit / cuDNN de NVIDIA (EULA). Verificar términos de redistribución antes de cualquier publicación masiva. |
| Cachés Hugging Face | Caché presembrada de `faster-whisper` (Pro) | Payload de release `caches/hf/` | Revisar la licencia de cada modelo antes de incluirlo en el payload. |
| Cachés PaddleX | Caché presembrada de PaddleOCR-VL y diseño de página `PP-DocLayoutV3` (Pro) | Payload de release `caches/paddlex/` | Revisar la licencia de cada modelo incluido en la caché. |
| `llama-server` (`llama.cpp`) | Servidor local persistente para GLM-OCR, PaddleOCR-VL 1.6 GGUF, Qwen3-VL y Gemma 4 en GPU (Pro) | Descarga bajo demanda desde el release `b11429` de `ggml-org/llama.cpp` (tamaño y SHA-256 fijados en `ocr/llama_server_download.rs`) para Windows NVIDIA (CUDA 12.4 + `cudart-llama-bin`), Windows AMD/Intel (Vulkan), Linux AMD/Intel (ROCm 10.0 / HIP con respaldo Vulkan) y macOS arm64 (Metal). En Linux Pro, el `.deb` incluye un `llama-server` compilado con CUDA (`apps/desktop/scripts/fetch-llama-server.sh`) | MIT (`llama.cpp`). El archivo `cudart-llama-bin` contiene `cudart64_12.dll`, `cublas64_12.dll` y `cublasLt64_12.dll` de NVIDIA (CUDA Toolkit EULA): los descarga el usuario directamente desde el release de `llama.cpp`; EntropIA no los redistribuye. |
| PaddleOCR-VL 1.6 GGUF (`PaddleOCR-VL-1.6-GGUF.gguf` + `mmproj`, ~1,7 GB) | Motor OCRH local acelerado por GPU vía `llama-server` (Pro) | Descarga bajo demanda desde `PaddlePaddle/PaddleOCR-VL-1.6-GGUF` (revisión y SHA-256 fijados en `ocr/paddle_vl_local.rs`) | Apache-2.0 (PaddlePaddle); no se incluye en el instalador. |
| PP-OCRv6 Tiny MNN (`PP-OCRv6_tiny_det.mnn`, `rec.mnn`, `ppocr_keys_v6_tiny.txt`) | Reconocimiento de OCRL local vía `ocr-rs` (Lite; en Pro, si se elige ese motor) | Descarga bajo demanda desde `zibo-chen/rust-paddle-ocr` (revisión y SHA-256 fijados en `ocr/ppocr_v6_local.rs`) | Apache-2.0 (`ocr-rs` / PaddleOCR); no se incluye en el instalador. |
| PP-DocLayoutV4 FP16 MNN (`PP-DocLayoutV4_official_fp16.mnn`, 67 061 996 B) | Layout de OCRL en Lite y, si se elige ese motor, en Pro: detecta bloques y orden de lectura antes de leer cada bloque con PP-OCRv6 Tiny | Descarga bajo demanda, junto con Tiny, desde el release `models-ocrl-v1` de `HumaLab/EntropIA-Pro-Lite` (SHA-256 fijado en `ocr/ppocr_v6_local.rs`). Convertido con `mnnconvert` 3.6.2 `--fp16` desde `PaddlePaddle/PP-DocLayoutV4_onnx` (revisión `70eac53301e3c064b848e7c9ec89b30a6f8d65ff`) | Apache-2.0 (PaddlePaddle); no se incluye en el instalador. |
| GLM-OCR GGUF (`GLM-OCR-Q8_0.gguf` + `mmproj`, ~1,4 GB) | Motor OCRH local vía `llama-server` (Pro) | Descarga bajo demanda desde `ggml-org/GLM-OCR-GGUF` (`ocr/glm_ocr_local.rs`) | Revisar la licencia del modelo GLM-OCR (Zhipu AI) antes de redistribuirlo; no se incluye en el instalador. |
| Qwen3-VL-4B-Instruct GGUF (`Q4_K_M` + `mmproj`, ~2,9 GB) | Corrector visual de OCR local vía `llama-server` (Pro) | Descarga bajo demanda desde `Qwen/Qwen3-VL-4B-Instruct-GGUF` (`ocr/qwen_local.rs`) | Apache-2.0 (Qwen); no se incluye en el instalador. |
| Gemma 4 GGUF (`gemma-4-E2B-it-Q4_K_M.gguf`) | LLM local para CPU (`llama-cpp-2`) o GPU (`llama-server`) (Pro) | Descarga bajo demanda desde `unsloth/gemma-4-E2B-it-GGUF` (URL por defecto configurable en `llm/mod.rs`) | Sujeto a los *Gemma Terms of Use* (Google); no se incluye en el instalador. Asegurar visibilidad de los términos para el usuario y no redistribuir sin revisión legal. |
| BGE-M3 ONNX (`model.onnx`, `model.onnx_data`, `tokenizer.json`) | Embeddings semánticos locales en Pro vía ONNX Runtime | Descarga bajo demanda desde `BAAI/bge-m3` (`nlp/embeddings.rs`) | MIT (BAAI); no se incluye en el instalador. |
| `bge-reranker-v2-m3` ONNX (`model_int8.onnx`, `tokenizer.json`) | Reranker RAG local en Pro vía ONNX Runtime | Descarga bajo demanda desde `onnx-community/bge-reranker-v2-m3-ONNX` (revisión fijada en `rag/reranker.rs`) | MIT (BAAI / `onnx-community`); no se incluye en el instalador. |
| Parakeet TDT 0.6B v3 (ONNX fp32, 2,5 GB) | Transcripción local en 25 idiomas vía `parakeet-rs` (Pro) | Descarga al primer uso desde `altunenes/parakeet-rs` rev `664cc74` a `caches/hf/parakeet-tdt-0.6b-v3/` (SHA-256 por archivo en `transcription/parakeet.rs`) | **CC-BY-4.0** (NVIDIA) — requiere atribución; no se utiliza el quantizado comunitario `Orukeet` (CC-BY-SA-4.0). |
| Nemotron-3 Diarization Sortformer v3 (ONNX fp32, ~400 MB) | Diarización local opcional vía `parakeet-rs` (`sortformer`) (Pro) | Descarga al primer uso con diarización desde `altunenes/parakeet-rs` rev `664cc74` a `caches/hf/nemotron-3-diarization/` (SHA-256 y `LICENSE` fijados en `transcription/parakeet.rs`) | **OpenMDW-1.1** (NVIDIA) — uso sin restricciones incluyendo comercial; conservar el acuerdo y avisos de origen al distribuir; sin restricciones sobre las salidas. |

## Dependencias compiladas en la aplicación

Estos componentes se compilan dentro de los binarios o del bundle de interfaz y no viajan como payloads separados del runtime. Las licencias están verificadas contra las versiones fijadas en el repositorio.

| Componente | Propósito | Licencia |
| --- | --- | --- |
| `keyring` | Almacenamiento de claves de API y token de sincronización en el gestor de credenciales del sistema operativo | MIT OR Apache-2.0 |
| `ed25519-dalek` | Verificación de firma Ed25519 del bootstrap remoto del runtime (Pro) | BSD-3-Clause |
| `symphonia` | Decodificación de audio para previsualización y procesamiento | **MPL-2.0** |
| `symphonia-adapter-libopus` (`libopus`) | Decodificación de audio Opus (notas de voz) integrada en Symphonia | MIT OR Apache-2.0 (crate) / BSD-3-Clause (`libopus`) |
| `parakeet-rs` (`0.4.4`) | Runtime Rust de Parakeet TDT y diarización Sortformer (Pro) | MIT |
| `hound` | Lectura y escritura de archivos WAV | Apache-2.0 |
| `hayagriva` (`0.10.1`) | Renderizado de citas y bibliografías CSL con estilos empaquetados | MIT OR Apache-2.0 |
| `rmcp` (`3.8`) | Servidor MCP sobre HTTP con streaming para asistentes externos | Apache-2.0 |
| `ocr-rs` (`2.4`, MNN compilado desde fuente) | Motor OCR local (PaddleOCR MNN) en Pro y Lite; el layout PP-DocLayoutV4 usa el mismo MNN mediante `cpp/layout_v4.cpp` | Apache-2.0 |
| `llama-cpp-2` | Bindings de `llama.cpp` para inferencia local de Gemma en CPU (Pro) | MIT OR Apache-2.0 (sobre `llama.cpp`, MIT) |
| `entropia-agent` | Motor de investigación por etapas (`HumaLab/EntropIA-Agent`) | Proyecto HumaLab (revisar licencia del repositorio vinculado) |
| `entropia-agent-connector` (sidecar) | Binario auxiliar incluido en los instaladores (`entropia-agent-connector` / `entropia-pro-agent-connector`) que enlaza clientes MCP por stdio con el endpoint local | MIT (crate interno del repositorio) |
| `leaflet` | Mapa interactivo de ubicaciones | BSD-2-Clause |
| `@tiptap/*` | Editor de texto enriquecido para notas y Escritura | MIT |
| `tiptap-footnotes` | Extensión de notas al pie en el editor de Escritura | MIT |
| `3d-force-graph` y `three` | Grafo 3D de relaciones de una colección | MIT |
| `pdfjs-dist` | Visor de PDF en la interfaz | Apache-2.0 |
| `markdown-it` | Renderizado del texto OCR con tablas (sanitizado posteriormente) | MIT |
| `@tabler/icons-svelte-runes` | Íconos de la interfaz (canalizados mediante `ActionIcon`) | MIT |
| `pdfmake` | Exportación a PDF | MIT |
| `docx` | Exportación a DOCX | MIT |
| `drizzle-orm` | Capa de acceso al esquema SQLite | Apache-2.0 |
| `@fontsource*/*` (Source Sans 3, Source Serif 4, JetBrains Mono, Inter, Literata, IBM Plex Sans, IBM Plex Mono, Lora, Atkinson Hyperlegible Next, Noto Serif, Source Code Pro) | Presets tipográficos (subconjuntos `latin` y `latin-ext`) | OFL-1.1 — avisos empaquetados en `resources/fonts/LICENSE` |

## Datos incluidos en la aplicación

| Datos | Propósito | Fuente | Licencia |
| --- | --- | --- | --- |
| GeoNames (`apps/desktop/src/lib/entity-geo-data.json`, copia del 2026-12-26) | Lista de referencia de países, capitales, ciudades y localidades argentinas para sugerir lugares (Pro y Lite) | `cities15000.zip`, `AR.zip` y `countryInfo.txt` de [GeoNames](https://www.geonames.org) (SHA-256 registrados en el archivo). Modificados por `apps/desktop/scripts/generate-entity-geo.py`: seleccionados, renombrados en español y reducidos a los nombres | **[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)** — requiere atribución; se ofrecen «tal cual», sin garantía |
| Unicode CLDR 48.0 (mismo archivo) | Nombres de países en español, obtenidos con `Intl.DisplayNames` de Node | [Unicode CLDR](https://cldr.unicode.org) | Unicode-3.0 |

## Binarios registrados en el repositorio

`apps/desktop/src-tauri/binary-provenance.json` registra cada binario almacenado en el repositorio (hash SHA-256, tamaño, origen y, para los de upstream, archivo y release exactos). El comando `pnpm binaries:check` valida el manifiesto sin conexión y `pnpm binaries:verify-upstream` vuelve a contrastar los binarios contra sus fuentes originales; el workflow **Verify Binaries** (job `Verify binary provenance`) ejecuta ambas comprobaciones. Los modelos MNN de OCR de Pro figuran como archivos incorporados (*vendored*), ya que no se registró la versión de origen ni la herramienta exacta de conversión.

## Riesgos de licencia identificados

- **spaCy y `es_core_news_md`:** están incluidos en el wheelhouse del runtime administrado (definición en `deps/registry.rs`, verificados por el smoke test de release). Mientras `spaCy` utiliza licencia MIT, el modelo `es_core_news_md` se distribuye bajo **CC BY-SA** (*share-alike*): verificar las obligaciones antes de redistribuir.
- **Wheels CUDA 12.9 de NVIDIA:** los runtime packs `-cuda` redistribuyen librerías binarias de CUDA (`nvidia-cudnn-cu12`, `nvidia-cublas-cu12`, `nvidia-cuda-runtime-cu12`). Verificar el cumplimiento del EULA redistribuible de NVIDIA antes de promover canales públicos con estos packs.
- **`symphonia` (MPL-2.0):** copyleft débil a nivel de archivo. Puede enlazarse en productos cerrados o abiertos, pero cualquier modificación sobre sus propios archivos fuente debe publicarse. No debe bifurcarse dentro del repositorio sin evaluar previamente esa obligación.
- **Modelos de Hugging Face:** algunos repositorios pueden carecer de metadatos de licencia claros o estar sujetos a términos propios (como Gemma Terms of Use o la licencia de GLM-OCR). No deben empaquetarse dentro de instaladores hasta confirmar su compatibilidad de redistribución.
- **Tamaño de artefactos en Windows:** cachés extensas (como PaddleOCR-VL o wheels CUDA) superan los límites de los empaquetadores NSIS/WiX (2 GiB); por ello se distribuyen mediante el mecanismo de bootstrap remoto firmado y nunca dentro del instalador Windows.

## Expectativa de SBOM

El proceso objetivo de release deberá generar y adjuntar un SBOM que cubra:

- dependencias de Cargo (aplicación y `entropia-agent-connector`);
- dependencias de pnpm;
- wheels de Python del wheelhouse;
- librerías compartidas y DLLs nativas;
- modelos de IA y cachés presembradas;
- checksums del manifiesto del `runtime-pack` de release.

Hasta que se incorpore la generación automática de SBOM, este documento funciona como lista de verificación legible por humanos para las revisiones de release.

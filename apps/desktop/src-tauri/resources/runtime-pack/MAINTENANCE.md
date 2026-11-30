# Contrato de mantenimiento del runtime-pack

**English:** [MAINTENANCE.en.md](./MAINTENANCE.en.md)

## Alcance en este repositorio

- Manifiestos versionados por plataforma (`windows-x86_64` y `linux-x86_64`).
- Estructura empaquetable y verificable para ambas plataformas base.
- Scripts de ensamblado y pruebas de humo (`scripts/build_runtime_pack.py`, `scripts/runtime-pack-smoke.py`).
- _Fixtures_ reducidos para validar el cableado de Tauri sin incorporar binarios ni pesos pesados en git.

## Contenido obligatorio de un runtime-pack de lanzamiento

El _fixture_ del repositorio solo valida la estructura y el contrato; el runtime real se ensambla externamente en **Build Runtime Pack** y se aloja mediante **Publish Runtime Bootstrap**. Todo pack de lanzamiento debe incluir:

1. Intérprete Python reubicable redistribuible para la plataforma objetivo.
2. Binario `uv` auditado si difiere respecto del incluido en el _fixture_.
3. Directorio `wheelhouse/` completo para instalación sin conexión de OCR, transcripción y NER (`paddlepaddle` o `paddlepaddle-gpu` en variantes CUDA, `paddleocr[doc-parser]`, `faster-whisper`, `spacy` y `es_core_news_md`).
4. Cachés de modelos presembrados (HuggingFace y PaddleX) requeridos por los flujos principales. Los embeddings utilizan OpenRouter `baai/bge-m3` o BGE-M3 local mediante ONNX (no existe `scripts/embed.py`); el NER local en Pro utiliza spaCy `es_core_news_md` dentro del entorno administrado, con respaldo remoto cuando corresponde.
5. Bibliotecas nativas auditadas por plataforma (`pdfium.dll` y `onnxruntime.dll` en Windows; `libpdfium.so`, `libonnxruntime.so` y cualquier dependencia `.so` obligatoria en Linux).

## Contrato de payload externo y flujo de publicación

- `scripts/build_runtime_pack.py` acepta `--payload-root` en formato directo (`python/`, `uv/`, `wheelhouse/`, `caches/`, `resources/lib/`) o agrupado por plataforma (`<payload-root>/<platform>/...`).
- Si existe `manifest.overrides.json`, el script aplica esas sobreescrituras al manifiesto final y **recalcula** listados, hashes SHA-256 y tamaños a partir de los archivos efectivamente ensamblados.
- Flujo de publicación vigente:
  1. **Build Runtime Pack** (`.github/workflows/build-runtime-pack.yml`, ejecución manual) ensambla el pack para `windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` o `linux-x86_64-cuda` y sube el artefacto `runtime-archive` (para `windows-x86_64`) o `runtime-archive-<platform>` (para las otras tres plataformas).
  2. **Publish Runtime Bootstrap** (`.github/workflows/publish-runtime-bootstrap.yml`) descarga ese artefacto por `runtime_pack_run_id`, lo divide por debajo del límite de 2 GiB por asset (`part_size`, por defecto `1900M`), sube las partes a la etiqueta `runtime-bootstrap` y publica el `manifest.json` firmado con Ed25519.
     El artefacto se conserva solo 7 días. Para publicar una versión nueva de la aplicación con un pack que ya está alojado, deje `runtime_pack_run_id` vacío y pase `reuse_from_app_version` con la versión que ya lo usa (misma plataforma y `pack_version`). El flujo verifica la firma de esa entrada, firma las mismas partes para `app_version`, comprueba que siguen en la etiqueta y no descarga ni sube ningún archivo.
  3. **Release** (etiqueta `v*`) construye el instalador liviano con la URL del manifiesto y la clave pública integradas en el binario, empaquetando el _fixture_ sin modificarlo. Al iniciar, la aplicación detecta que el runtime no está listo y lo descarga desde la fuente firmada. `build.rs` falla de forma cerrada si una compilación de lanzamiento empaqueta el _fixture_ sin fuente configurada.
- El ensamblado y las pruebas de humo se ejecutan en **Build Runtime Pack**, nunca en **Release**, y nunca sobrescriben el _fixture_ versionado en el repositorio.

### Layouts aceptados para `--payload-root`

Layout directo:

```text
runtime-payloads/
├── manifest.overrides.json
├── python/
├── uv/
├── wheelhouse/
├── caches/
└── resources/lib/
```

Layout por plataforma:

```text
runtime-payloads/
├── windows-x86_64/
│   ├── manifest.overrides.json
│   ├── python/
│   ├── uv/
│   ├── wheelhouse/
│   ├── caches/
│   └── resources/lib/
└── linux-x86_64/
    ├── manifest.overrides.json
    ├── python/
    ├── uv/
    ├── wheelhouse/
    ├── caches/
    └── resources/lib/
```

### Contrato mínimo por plataforma

| Plataforma base | `python_relpath` | `uv_relpath` | Activos nativos mínimos | Artefactos externos mínimos |
| --- | --- | --- | --- | --- |
| `windows-x86_64` | `python/python.exe` | `uv/uv.exe` | `resources/lib/pdfium.dll`, `resources/lib/onnxruntime.dll` | `relocatable-python-windows-x86_64`, `offline-wheelhouse-core`, `seeded-model-caches` |
| `linux-x86_64` | `python/bin/python3` | `uv/bin/uv` | `resources/lib/libpdfium.so`, `resources/lib/libonnxruntime.so` | `relocatable-python-linux-x86_64`, `offline-wheelhouse-core`, `seeded-model-caches`, `linux-native-libs` |

## Variantes CUDA (`windows-x86_64-cuda` y `linux-x86_64-cuda`)

Además de los packs CPU, el flujo de **Build Runtime Pack** y **Publish Runtime Bootstrap** produce variantes aceleradas por CUDA 12.9 (`windows-x86_64-cuda` y `linux-x86_64-cuda`):

- **Contenido del wheelhouse**: sustituyen `paddlepaddle` por `paddlepaddle-gpu` (desde el índice `cu129`) junto con los wheels `nvidia-*-cu12` (`nvidia_cudnn_cu12`, `nvidia_cublas_cu12`, `nvidia_cuda_runtime_cu12`, entre otros). El workflow verifica que no se mezcle el wheel CPU `paddlepaddle` en el pack CUDA.
- **Identidad de plataforma**: dentro del archivo ZIP del pack CUDA, `manifest.json` conserva el identificador base del sistema operativo (`windows-x86_64` o `linux-x86_64`) para mantener compatibles las reglas de descubrimiento, reutilización y limpieza del runtime. En el índice firmado de bootstrap se publica bajo la plataforma `{platform}-cuda` (`windows-x86_64-cuda` o `linux-x86_64-cuda`), de modo que versiones anteriores de la aplicación sin soporte CUDA nunca lo seleccionen.
- **Nombre de artefacto en CI**: `windows-x86_64` utiliza `runtime-archive`; las demás plataformas (`linux-x86_64`, `windows-x86_64-cuda` y `linux-x86_64-cuda`) utilizan `runtime-archive-<platform>`.
- **Selección de hardware en tiempo de ejecución** (`apps/desktop/src-tauri/src/runtime/accelerator.rs`): la aplicación consulta `nvidia-smi` una vez por proceso y selecciona el pack CUDA únicamente cuando la primera GPU cumple ambos requisitos:
  - controlador NVIDIA ≥ `575` en Linux (`MIN_CUDA_DRIVER_MAJOR`, CUDA 12.9 requiere `575.51.03`+) o ≥ `576` en Windows (`MIN_CUDA_DRIVER_MAJOR_WINDOWS`, `576.02`+);
  - memoria VRAM ≥ `7680` MiB (`MIN_CUDA_VRAM_MIB`, equivalente a 7,5 GiB para admitir GPU de 8 GB y mantener en CPU las tarjetas de ≤ 6 GB).
- **Anulación manual**: para pruebas o diagnóstico puede forzarse el acelerador mediante la variable de entorno `ENTROPIA_RUNTIME_ACCELERATOR=cpu` o `ENTROPIA_RUNTIME_ACCELERATOR=cuda`.

## Scripts del runtime-pack frente a scripts empaquetados con la aplicación

`scripts/build_runtime_pack.py` copia en el `runtime-pack` y registra en `script_files` de `manifest.json` exclusivamente los scripts declarados en `REQUIRED_SCRIPTS`:

- `paddle_vl.py`
- `spacy_ner.py`
- `transcribe.py`

Otros scripts incorporados posteriormente en `apps/desktop/src-tauri/scripts/` —`layout_v3.py`, `layout_server.py`, `layout_settings.py`, `glm_ocr_local.py` y `paddle_vl_server.py`— se distribuyen directamente como recursos de Tauri en el instalador (`tauri.conf.json` y overlays de plataforma) y no se listan en `script_files` del `manifest.json` del `runtime-pack`.

## Salida verificable y validación del ensamblado

- Cada ejecución de `build_runtime_pack.py` genera `target/runtime-pack/<platform>/assembly-summary.json` con el `payload_root` resuelto, el perfil final y el listado de archivos ensamblados.
- `runtime-pack-smoke.py` acepta en `--root` tanto el directorio padre (`target/runtime-pack/`) como el directorio específico de la plataforma (`target/runtime-pack/<platform>`).
- La secuencia de validación recomendada es: **ensamblar con payload externo → inspeccionar `assembly-summary.json` → ejecutar el smoke test sobre la salida**.

Diagnóstico rápido de preparación sin simular payloads:

```bash
python3 apps/desktop/src-tauri/scripts/build_runtime_pack.py --platform windows-x86_64 --output-dir apps/desktop/src-tauri/target/runtime-pack --require-release-payload
```

Si no se indica `--payload-root`, este comando debe fallar con `--require-release-payload requires --payload-root`. Ese fallo confirma que el empaquetado impide publicar un _fixture_ como runtime autocontenido.

Ejemplos de validación manual con payload externo:

```bash
python3 apps/desktop/src-tauri/scripts/build_runtime_pack.py --platform windows-x86_64 --payload-root /abs/path/runtime-payloads --output-dir apps/desktop/src-tauri/target/runtime-pack
python3 apps/desktop/src-tauri/scripts/runtime-pack-smoke.py --platform windows-x86_64 --root apps/desktop/src-tauri/target/runtime-pack

python3 apps/desktop/src-tauri/scripts/build_runtime_pack.py --platform linux-x86_64 --payload-root /abs/path/runtime-payloads --output-dir apps/desktop/src-tauri/target/runtime-pack
python3 apps/desktop/src-tauri/scripts/runtime-pack-smoke.py --platform linux-x86_64 --root apps/desktop/src-tauri/target/runtime-pack
```

### Materialización de Windows x86_64 desde un `managed_venv` local

Cuando una máquina Windows dispone de un `managed_venv` operativo, es posible materializar un payload reproducible de lanzamiento sin subir binarios al repositorio:

```powershell
python apps/desktop/src-tauri/scripts/materialize_windows_runtime_payload.py `
  --pack-version 2026.05.0 `
  --app-version 1.9.1 `
  --output-dir apps/desktop/src-tauri/target/runtime-payloads

python apps/desktop/src-tauri/scripts/build_runtime_pack.py `
  --platform windows-x86_64 `
  --payload-root apps/desktop/src-tauri/target/runtime-payloads `
  --output-dir apps/desktop/src-tauri/target/runtime-pack `
  --require-release-payload

python apps/desktop/src-tauri/scripts/runtime-pack-smoke.py `
  --platform windows-x86_64 `
  --root apps/desktop/src-tauri/target/runtime-pack `
  --release `
  --install-probe
```

La salida queda bajo `target/` como artefacto de compilación y no debe incorporarse a git.

### Criterio de cierre para Windows x86_64

El paquete de Windows se considera verificado cuando se cumplen las siguientes condiciones:

1. `materialize_windows_runtime_payload.py` genera `target/runtime-payloads/windows-x86_64` a partir de un `managed_venv` funcional.
2. `build_runtime_pack.py --require-release-payload` produce `target/runtime-pack/windows-x86_64` con `payload_profile=release`, `release_injection_required=false` y `external_artifacts_required=[]`.
3. `runtime-pack-smoke.py --release --install-probe` finaliza con éxito en Windows.
4. El paquete de lanzamiento no contiene ningún archivo marcador `CACHE_NOT_SEEDED.txt` (si aparece, el smoke test debe fallar).
5. En desarrollo, `ENTROPIA_RUNTIME_PACK_ROOT` apunta a `target/runtime-pack` para validar la aplicación sin copiar el payload en `resources/`.

### Política de ejecución OCRH, `layout_server.py` y `llama-server`

- **Detección de diseño (`PP-DocLayoutV3`)**: el proceso persistente `scripts/layout_server.py` mantiene el modelo cargado entre páginas y aplica un límite de `300` s tanto por página (`LAYOUT_TIMEOUT_SECS`) como por inactividad (`IDLE_TIMEOUT`); si el servidor no está disponible, la aplicación recurre automáticamente al script por página `scripts/layout_v3.py`.
- **Reconocimiento GGUF mediante `llama-server`**: cuando el equipo dispone de los modelos locales GGUF (**GLM-OCR** o **PaddleOCR-VL 1.6**) y de `llama-server`, el reconocimiento de cada bloque de diseño se delega al servidor local de `llama.cpp`, manteniendo la detección de diseño en Paddle.
- **PaddleOCR-VL en Python sobre CPU**: en equipos sin GPU compatible, el subproceso Python de PaddleOCR-VL mantiene un timeout aceptado de `900` s por página (`PADDLE_VL_TIMEOUT_SECS`). Alcanzar ese límite no implica por sí mismo un runtime defectuoso; si vence, OCRH falla de forma controlada y desciende a OCR plano. No debe reducirse este límite sin una decisión explícita de producto.

### Verificación local en modo desarrollo (PowerShell)

Para probar un runtime ensamblado sin copiar varios gigabytes a `resources/` y sin tocar el archivo real de la aplicación instalada, se debe ejecutar Tauri desde `apps/desktop/` con un perfil de desarrollo aislado:

```powershell
Set-Location apps/desktop
$env:VITE_LOCAL_ML = '1'
$env:ENTROPIA_DEV_PROFILE = 'runtime-check'
$env:ENTROPIA_RUNTIME_PACK_ROOT = '<repo>\apps\desktop\src-tauri\target\runtime-pack'
pnpm exec tauri dev --features local-ml
```

`ENTROPIA_RUNTIME_PACK_ROOT` acepta tanto el directorio padre (`target/runtime-pack`) como el directorio de la plataforma (`target/runtime-pack/windows-x86_64`). En la línea de arranque debe aparecer `[setup] profile=dev:runtime-check ... sync=disabled`.

Ejemplo mínimo de `manifest.overrides.json` para una inyección completa:

```json
{
  "payload_profile": "release",
  "release_injection_required": false,
  "external_artifacts_required": []
}
```

## Reutilización del runtime entre versiones de la aplicación (`runtime_abi`)

Cada pack registra la `app_version` para la cual fue generado. Un runtime ya instalado para otra versión de la aplicación puede reutilizarse sin volver a descargarlo cuando se cumplen dos condiciones:

- su campo `runtime_abi` coincide con el `runtime_abi` del `manifest.json` empaquetado en la nueva versión;
- sus `script_files` coinciden exactamente en rutas y hashes SHA-256 con los del manifiesto empaquetado (la aplicación ejecuta la copia de los scripts del runtime, por lo que modificar cualquiera de los scripts de `REQUIRED_SCRIPTS` invalida la reutilización).

Se debe incrementar `runtime_abi` en **ambos** manifiestos empaquetados (`windows-x86_64` y `linux-x86_64`) cada vez que cambien la versión de Python, el `wheelhouse/` o las bibliotecas nativas de manera relevante para la aplicación. `build_runtime_pack.py` copia ese valor a cada pack ensamblado. Los packs generados antes de introducir el campo solo aplican a su `app_version` exacta.

En consecuencia, una versión que no altera el runtime no exige reconstruir el paquete para instalaciones existentes. No obstante, las instalaciones nuevas consultan el índice bootstrap firmado por `app_version` exacta, por lo que la publicación debe registrar una entrada para la versión nueva (pudiendo apuntar al archivo del pack existente únicamente cuando su `runtime_abi` y sus `script_files` coincidan con el manifiesto empaquetado de la aplicación; en caso contrario, las instalaciones nuevas lo descargarán y luego lo rechazarán).

## Regla de verificación de estado

Si `payload_profile != release` o `release_injection_required = true`, el runtime no debe presentarse como listo para los flujos principales sin conexión. Además, un pack con perfil `release` no puede conservar entradas en `external_artifacts_required`.

## Responsabilidades sugeridas

- **Producto / aplicación**: define qué capacidades integran el núcleo sin conexión.
- **Ingeniería de lanzamientos**: ensambla los artefactos, recalcula checksums, firma el índice bootstrap y publica instaladores.
- **Mantenimiento de OCR / NLP**: valida licencias, tamaño y compatibilidad de los modelos y cachés incluidos.

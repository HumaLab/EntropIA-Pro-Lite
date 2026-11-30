# Fixture runtime-pack Windows

**English:** [ASSEMBLY_NOTES.en.md](./ASSEMBLY_NOTES.en.md)

- `payload_profile`: `fixture`
- `release_injection_required`: `true`
- El empaquetado de producción debe sustituir estos archivos marcador por Python redistribuible, wheels sin conexión y cachés presembradas.
- Este _fixture_ permite validar y empaquetar la estructura del `runtime-pack` en el repositorio sin incorporar los binarios ni cachés pesados en git.
- Puntos de entrada esperados del runtime tras el ensamblado: `python/python.exe` y `uv/uv.exe`.
- Activos nativos esperados tras el ensamblado: `resources/lib/pdfium.dll` y `resources/lib/onnxruntime.dll`.
- `build_runtime_pack.py --payload-root` acepta tanto un diseño directo como `.../windows-x86_64/...`; el ensamblado que superpone ese payload sobre este _fixture_ y regenera `manifest.json` y `assembly-summary.json` se ejecuta dentro del workflow **Build Runtime Pack** (`.github/workflows/build-runtime-pack.yml`) y el paquete resultante se aloja mediante **Publish Runtime Bootstrap** (`.github/workflows/publish-runtime-bootstrap.yml`), nunca dentro del workflow **Release**.
- **Variante CUDA (`windows-x86_64-cuda`)**: reutiliza este mismo _fixture_ de Windows y conserva `"platform": "windows-x86_64"` dentro de `manifest.json`, pero sustituye el wheel CPU de `paddlepaddle` por `paddlepaddle-gpu` y los wheels `nvidia-*-cu12` en `wheelhouse/`. El índice firmado de bootstrap lo publica bajo la plataforma `windows-x86_64-cuda`.

Árbol mínimo de payload para Windows:

```text
windows-x86_64/
├── manifest.overrides.json
├── python/python.exe
├── uv/uv.exe
├── wheelhouse/
├── caches/
└── resources/lib/
    ├── pdfium.dll
    └── onnxruntime.dll
```

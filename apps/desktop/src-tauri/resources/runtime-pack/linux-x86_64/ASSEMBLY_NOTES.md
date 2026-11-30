# Fixture runtime-pack Linux

**English:** [ASSEMBLY_NOTES.en.md](./ASSEMBLY_NOTES.en.md)

- `payload_profile`: `fixture`
- `release_injection_required`: `true`
- Este _fixture_ de Linux proporciona la estructura empaquetable, el manifiesto base, scripts y cachés marcador y rutas espejo para bibliotecas nativas.
- El empaquetado de producción debe inyectar Python redistribuible, wheels sin conexión, cachés presembradas y bibliotecas nativas de Linux auditadas antes de declararse como runtime completamente autocontenido.
- Puntos de entrada esperados del runtime tras el ensamblado: `python/bin/python3` y `uv/bin/uv`.
- Activos nativos esperados tras el ensamblado: `resources/lib/libpdfium.so` y `resources/lib/libonnxruntime.so`, además de cualquier biblioteca `.so` adicional auditada durante el empaquetado.
- `build_runtime_pack.py --payload-root` acepta tanto un diseño directo como `.../linux-x86_64/...`; el ensamblado que superpone ese payload sobre este _fixture_ y regenera `manifest.json` y `assembly-summary.json` se ejecuta dentro del workflow **Build Runtime Pack** (`.github/workflows/build-runtime-pack.yml`) y el paquete resultante se aloja mediante **Publish Runtime Bootstrap** (`.github/workflows/publish-runtime-bootstrap.yml`), nunca dentro del workflow **Release**.
- **Variante CUDA (`linux-x86_64-cuda`)**: reutiliza este mismo _fixture_ de Linux y conserva `"platform": "linux-x86_64"` dentro de `manifest.json`, pero sustituye el wheel CPU de `paddlepaddle` por `paddlepaddle-gpu` y los wheels `nvidia-*-cu12` en `wheelhouse/`. El índice firmado de bootstrap lo publica bajo la plataforma `linux-x86_64-cuda`.

Árbol mínimo de payload para Linux:

```text
linux-x86_64/
├── manifest.overrides.json
├── python/bin/python3
├── uv/bin/uv
├── wheelhouse/
├── caches/
└── resources/lib/
    ├── libpdfium.so
    └── libonnxruntime.so
```

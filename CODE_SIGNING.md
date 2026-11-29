# Política de firma de código de EntropIA

**English:** [CODE_SIGNING.en.md](./CODE_SIGNING.en.md)

La firma de instaladores no está integrada en el repositorio. Los instaladores y paquetes publicados en GitHub se distribuyen sin firma Authenticode ni notarización de Apple; la firma Ed25519 del bootstrap remoto de Pro protege un límite de confianza distinto y no sustituye la firma del instalador.

**Decisión (2026-09-26):** el proyecto no contrata certificados de firma pagos. El único canal firmado en Windows es **Microsoft Store**, que firma los paquetes MSIX de Lite y de Pro al publicarlos. Los instaladores NSIS y MSI publicados en GitHub (Pro y Lite) se distribuyen sin firma de manera deliberada: Windows SmartScreen los muestra como «editor desconocido» y algunos antivirus pueden demorar o bloquear la primera ejecución.

## Estado actual

| Área | Pro | Lite | Estado |
| --- | --- | --- | --- |
| Windows NSIS / MSI | Sí | Sí | Sin firma, por decisión del proyecto: no hay certificado Authenticode. |
| Microsoft Store MSIX | Sí (script local, sin CI) | Sí | Único canal firmado en Windows: ambos se generan sin firma y Microsoft Store los firma tras su envío a Partner Center. |
| Linux DEB | Sí | Sí | `Release` puede compilarlos; no existe firma de paquetes `.deb` integrada. |
| macOS | Sí, arm64, mediante ejecución manual con `release_platform=all` | Sí, DMG universal | Sin firma con Apple Developer ID ni notarización. El `.dmg` de Lite utiliza firma ad-hoc (`-`). |
| Conector de asistentes (sidecar) | Sí (`entropia-pro-agent-connector`) | Sí (`entropia-agent-connector`) | Empaquetado junto a cada instalador: se distribuye sin firma en los instaladores de GitHub y recibe la firma de Microsoft Store dentro del paquete MSIX. |
| Bootstrap remoto del runtime | Sí, para instaladores livianos | No | Manifiesto/catálogo firmado con Ed25519 y archivo verificado con SHA-256. |
| GitHub Release | `Release` crea un borrador (*draft*) con los assets de Pro aplicables. | NSIS/MSI, `.deb` y `.dmg` se adjuntan en tags; el MSIX queda como artefacto de Actions. | La publicación del borrador es manual y externa al workflow. |
| Controles de cadena de suministro | Ambas variantes | Ambas variantes | No hay attestation de procedencia, SBOM generado, publicación de checksums de instaladores ni aprobación manual de firma exigida por CI. |

## Límites de confianza

### 1. Firma de instaladores, paquetes y conector auxiliar

No existe integración con Authenticode, firma de paquetes Linux ni firma con Developer ID o notarización de Apple. Por decisión del proyecto no se contrata un proveedor de firma pago, ni se solicitó la firma gratuita para código abierto de SignPath Foundation, que publicaría los instaladores bajo su identidad. La firma de los paquetes MSIX de Lite y Pro la aplica Microsoft Store al publicarlos, no el proyecto.

En macOS, el `.dmg` universal de Lite emplea firma ad-hoc (`-`) únicamente para cumplir los requisitos mínimos del formato local, sin certificado Apple Developer ID ni notarización. Además, todos los instaladores incluyen el binario auxiliar (sidecar) del conector MCP (`entropia-agent-connector` en Lite y `entropia-pro-agent-connector` en Pro): en los instaladores de GitHub viaja sin firma igual que el ejecutable principal, mientras que dentro del paquete MSIX queda cubierto por la firma de Microsoft Store. Ningún asset publicado en GitHub debe presentarse como instalador firmado por el proyecto.

### 2. Firma e integridad del bootstrap remoto de Pro

El workflow `Publish Runtime Bootstrap` publica un manifiesto/catálogo firmado con Ed25519 junto con el digest SHA-256 del archivo de runtime. La aplicación verifica la firma usando la clave pública compilada en el binario y exige una coincidencia exacta de `app_version` y plataforma antes de descargar y validar el archivo.

Estos controles protegen exclusivamente el runtime remoto, no el instalador. Las condiciones `payload_profile=release`, `release_injection_required=false` y `external_artifacts_required` vacío describen únicamente un payload de release autocontenido; no representan condiciones generales de firma para los instaladores livianos actuales ni para Lite.

### 3. Borrador de GitHub Release y publicación manual

Ante un tag `v*`, `Release` crea la release de Pro como borrador y adjunta los assets correspondientes. Los instaladores NSIS/MSI de Lite y —si superaron sus pruebas de arranque— el `.deb` y el `.dmg` de Lite también se adjuntan en tags; el MSIX de Lite permanece como artefacto separado para Microsoft Store, mientras que el MSIX de Pro se genera localmente con `apps/desktop/src-tauri/scripts/build-pro-store-msix.ps1`, fuera de CI. Publicar el borrador es una acción manual externa al workflow y no equivale a una aprobación de firma exigida por CI.

## Flujo actual de release

Este es el orden operativo para una release Pro liviana (sin acoplamiento automático entre todos los workflows):

1. Ejecutar `Build Runtime Pack` para la versión de aplicación prevista en cada plataforma aplicable entre las **4 plataformas soportadas**: `windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` y `linux-x86_64-cuda`.
   - En `windows-x86_64` produce los artefactos `runtime-archive` y `runtime-payloads`.
   - En `windows-x86_64-cuda` produce los artefactos `runtime-archive-windows-x86_64-cuda` y `runtime-payloads`.
   - En `linux-x86_64` y `linux-x86_64-cuda` produce únicamente `runtime-archive-linux-x86_64` y `runtime-archive-linux-x86_64-cuda`, respectivamente (Linux no sube el artefacto `runtime-payloads`).
   - En todos los casos ejecuta el smoke test del `runtime-pack` ensamblado.
2. Ejecutar `Publish Runtime Bootstrap` indicando la plataforma (`windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` o `linux-x86_64-cuda`) y el `runtime_pack_run_id` de la ejecución anterior. Consume `runtime-archive` para `windows-x86_64` o `runtime-archive-<platform>` para las otras tres plataformas, divide el archivo bajo el límite de 2 GiB por asset, sube las partes al tag `runtime-bootstrap` y actualiza el `manifest.json` firmado con Ed25519.
3. Verificar que exista una entrada compatible y activa en el catálogo firmado para cada plataforma Pro liviana con coincidencia exacta de `app_version` y plataforma. `Release` repite esta comprobación antes de compilar (paso *Require a published runtime for this Pro build*, `apps/desktop/scripts/check-runtime-bootstrap.mjs`) y aborta la compilación de Pro si falta.
4. Ejecutar `Release` mediante un tag `v*` o manualmente. Sus únicos parámetros manuales son `release_platform` y `lite_only`; no recibe `runtime_payload_artifact` ni `runtime_payload_run_id`.
5. Revisar el borrador generado y publicarlo manualmente una vez verificados todos los artefactos y controles aplicables.

`Release` embebe deliberadamente fixture `runtime-pack` en los instaladores Pro livianos e incorpora la URL del manifiesto de bootstrap junto con su clave pública. La compilación falla cerrada si el manifiesto firmado carece de la entrada exacta de versión y plataforma, aunque no valida automáticamente el resultado del workflow de smoke: revisar ese resultado sigue siendo un control previo obligatorio.

## Lista de verificación previa a publicar

- [ ] Registrar el tag y commit exactos junto con la ejecución de `Release`.
- [ ] Para Pro liviano, registrar las ejecuciones de `Build Runtime Pack` y `Publish Runtime Bootstrap` de cada plataforma publicada, la entrada correspondiente en el catálogo firmado y el digest SHA-256 del archivo de runtime.
- [ ] Confirmar la coincidencia exacta de `app_version` y plataforma contra el catálogo firmado activo, sin depender de valores transitorios documentados en este archivo.
- [ ] Revisar los assets del borrador y confirmar qué formatos, ejecutables y conectores auxiliares se distribuyen sin firma.
- [ ] Completar la revisión aplicable de licencias, avisos de terceros y componentes redistribuibles; el control actual de avisos, SBOM y licencias sigue incompleto.
- [ ] Antes de adoptar cualquier firma futura, generar y revisar el digest del instalador exacto. Actualmente no se publican checksums explícitos de instaladores ni procedencia equivalente en los assets o notas de release.

## Requisitos antes de integrar firma de instaladores

- Seleccionar formalmente un proveedor y definir identidades, custodia de claves, permisos y política de aprobación.
- Firmar únicamente artefactos producidos en CI y trazables al tag y commit revisados; no firmar compilaciones locales ad hoc.
- Mantener certificados, claves y tokens fuera del repositorio, aplicando rotación y principio de mínimo privilegio.
- Agregar verificación posterior a la firma y publicación explícita de checksums y procedencia.
- Completar el control de licencias, avisos de terceros y SBOM para todos los componentes efectivamente distribuidos.
- Definir controles específicos por plataforma antes de declarar soporte firmado: Authenticode para Windows, firma de paquetes para Linux y firma con Developer ID más notarización para macOS.

## Procedencia requerida

Cualquier firma futura de instaladores deberá poder vincularse con:

- el tag y el commit exactos;
- la ejecución de `Release` que produjo el artefacto;
- para Pro liviano, las ejecuciones de `Build Runtime Pack` y `Publish Runtime Bootstrap` por plataforma;
- el manifiesto/catálogo firmado, su entrada exacta de `app_version` y plataforma y el digest SHA-256 del archivo de runtime;
- el digest generado y revisado del instalador exacto antes de firmarlo.

El repositorio todavía no genera ni publica el último digest como asset o checksum en las notas de release; los digests expuestos por la API de GitHub no reemplazan esa publicación explícita ni una attestation de procedencia.

## Respuesta ante incidentes

Si se sospecha que un futuro instalador firmado o un manifiesto/runtime firmado fue comprometido:

1. Detener la publicación o retirar los assets afectados y publicar un aviso visible en la GitHub Release.
2. Identificar el tag, commit, ejecuciones, entradas de catálogo y digests comprometidos.
3. Publicar las versiones, plataformas y digests afectados junto con las instrucciones de mitigación.
4. Revocar o rotar las credenciales involucradas; en el caso de la clave del runtime, coordinar el nuevo manifiesto con la clave pública incorporada en las versiones compatibles de la aplicación.
5. Reconstruir desde ejecuciones limpias, repetir todas las verificaciones y publicar los artefactos corregidos.

# Propuesta de cambios a `spec/package-v1.md` (EntropIA App)

Seis aclaraciones al contrato v1, pensadas desde el importador de Lite/Pro.
Se aplican en el repositorio de EntropIA App antes de integrar el importador.

**Compatibilidad:** ningún cambio rompe los ejemplos actuales ni sube
`schema_version`. Los cambios 1 a 5 aclaran qué hace el importador cuando
combina revisiones, y el 6 aclara un límite del validador. Solo el 1 agrega una
regla nueva, con vectores de prueba, y propone dos campos nuevos en
`expected.json`.

Los vectores de este documento se calcularon con la implementación de
referencia que figura en el cambio 1, sobre los ejemplos de
`spec/examples/valid/` de la versión actual.

---

## Cambio 1 — Digest del ítem (qué es «el mismo contenido»)

**Problema.** `revision_content_conflict` se da cuando una misma `revision`
trae «distinto contenido», pero la spec no define el contenido. Si la app y el
escritorio lo calculan distinto, aparecen conflictos falsos o se escapan
conflictos reales.

**Texto nuevo.** Una sección después de «Acuse de recibo»:

> ## Digest del ítem
>
> El digest identifica el contenido de un ítem en una revisión. Lo calcula el
> importador para decidir si una misma `revision` cambió de contenido.
>
> 1. Tomar del ítem solo los campos que define esta spec y descartar los
>    demás (los campos que no conoce el importador no forman parte del
>    contenido):
>    - `id`, `revision`, `type`, `captured_at`;
>    - `metadata`, con sus nueve campos de Dublin Core;
>    - documento: `pages`, en su orden, cada una con `page_id` y `files`;
>    - foto y entrevista: `files`;
>    - entrevista: `participants` en su orden, `consent` con sus ocho
>      campos, y `markers` ordenados por `ms` y después por `text` (bytes
>      UTF-8). Si `participants` o `markers` faltan, valen `[]`.
> 2. De cada archivo tomar solo `role`, `sha256`, `bytes` y `duration_ms` (si
>    existe). **`path` no entra**: la app puede renumerar los nombres al
>    reordenar páginas sin cambiar el contenido. Dentro de cada lista `files`,
>    ordenar por `role`.
> 3. Serializar el resultado como JSON canónico (RFC 8785, JCS): claves
>    ordenadas, sin espacios, UTF-8 sin escapar lo que no sea ASCII. Para los
>    tipos de este schema (texto, enteros, booleanos, sin decimales) equivale a
>    `json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)`.
> 4. El digest es el sha256 en hexadecimal minúscula (64 caracteres) de esos
>    bytes.
>
> Dos ítems con el mismo `id` y la misma `revision` y distinto digest son un
> `revision_content_conflict`.
>
> Vector de prueba. Para el ítem
>
> ```json
> {"id":"v1","revision":1,"type":"photo","captured_at":"2026-11-23T10:20:00-03:00",
>  "metadata":{"title":"Ñandú","subject":["b","a"]},
>  "files":[{"path":"items/v1/photo.jpg","role":"original",
>            "sha256":"0000000000000000000000000000000000000000000000000000000000000000",
>            "bytes":1,"extra":true}],
>  "unknown":"ignored"}
> ```
>
> la forma canónica es
>
> ```text
> {"captured_at":"2026-11-23T10:20:00-03:00","files":[{"bytes":1,"role":"original","sha256":"0000000000000000000000000000000000000000000000000000000000000000"}],"id":"v1","metadata":{"subject":["b","a"],"title":"Ñandú"},"revision":1,"type":"photo"}
> ```
>
> y el digest `a40ce8e0b58f8552d95dfdfe9e3ae5e011236587a142a784a06fdcf645da439d`.
> `subject` conserva su orden: es una lista de datos, no un conjunto.

**`expected.json`.** Conviene que `make-examples.py` agregue a cada ejemplo
válido sus digests y su acuse:

| Ejemplo | Ítem | Revisión | Digest | Acuse |
|---|---|---|---|---|
| `doc-multipage` | `doc01` | 1 | `b764176487abc4a8f268a20604802ad03174b3270fb117b38b3c27a8495ba830` | `98f9c345` |
| `doc-revision2` | `doc01` | 2 | `6f2929edd6ebaa1860fb80f38275a731bfca98bff63fcb9538913a31ec651e05` | `202bbe34` |
| `interview-granted` | `ent01` | 1 | `ba206e745c9a7785df84b08f1ac72d8cfd7cfdc81bac4c19b97cad52f7083f4d` | `b748d4d3` |
| `mixed-pending` | `doc10` | 1 | `28704320dbf1c2e9e87843d432e50f87f4c972e1bb97a8cf5b471ef36644f471` | `8288ef11` |
| `mixed-pending` | `ent10` | 1 | `e9e95e2f05b1d903d5a904b70f35a32414e3ef846e2c566185ddb251dd1578ba` | (mismo) |
| `mixed-pending` | `ent11` (salteado) | 1 | `0ba7ac6ce95ff36e7ae852602151b8e5b4639dbbd5bec588dbe69b03aa4ab72f` | no entra |
| `photo` | `foto01` | 1 | `01395ebb2ddf5b59a673242d7335d0763e4ba74a31ba3d824e057bb91dcc8011` | `dff94b51` |

Forma sugerida: `"ack": "98f9c345"` en el ejemplo y `"digests": {"doc01": "…"}`.

Implementación de referencia (Python, solo stdlib), para
`spec/tools/`:

```python
import hashlib, json

META = ("title", "description", "date", "creator", "coverage",
        "language", "source", "subject", "rights")
CONSENT = ("status", "start_ms", "end_ms", "marked_later", "formula",
           "formula_version", "allow_transcription_service",
           "allow_cloud_storage")


def pick(obj, keys):
    return {k: obj[k] for k in keys if k in obj}


def file_view(f):
    return pick(f, ("role", "sha256", "bytes", "duration_ms"))


def by_role(files):
    return sorted((file_view(f) for f in files), key=lambda f: f["role"])


def project(item):
    out = pick(item, ("id", "revision", "type", "captured_at"))
    out["metadata"] = pick(item["metadata"], META)
    if item["type"] == "document":
        out["pages"] = [{"page_id": p["page_id"], "files": by_role(p["files"])}
                        for p in item["pages"]]
    else:
        out["files"] = by_role(item["files"])
    if item["type"] == "interview":
        out["participants"] = [pick(p, ("name", "role"))
                               for p in item.get("participants", [])]
        out["consent"] = pick(item["consent"], CONSENT)
        out["markers"] = sorted(
            (pick(m, ("ms", "text")) for m in item.get("markers", [])),
            key=lambda m: (m["ms"], m["text"].encode("utf-8")))
    return out


def item_digest(item):
    canonical = json.dumps(project(item), sort_keys=True,
                           separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()
```

---

## Cambio 2 — Un paquete es siempre el lote entero

**Problema.** Si al reimportar un lote falta un ítem, el importador no sabe si
se borró en el teléfono o si fue una exportación parcial.

**Texto nuevo.** En «Manifiesto», al final de la fila de `items`:

> Un paquete trae siempre el lote entero: todos sus ítems, en su última
> revisión. No hay exportación parcial en v1.

Y en «Reglas de contenido», un punto nuevo:

> - **Borrados:** en v1 no viajan. Un ítem que estaba en una importación
>   anterior y falta en el paquete nuevo se conserva en Lite/Pro y se lista en
>   el resumen como «ya no está en el lote». El importador nunca lo borra.

---

## Cambio 3 — Páginas quitadas en una revisión nueva

**Problema.** En Lite/Pro una página tiene trabajo propio (OCR corregido,
anotaciones). Si el importador la borra porque falta en una revisión nueva,
ese trabajo se pierde sin aviso. Prohibir quitar páginas, en cambio, le impone
a la app una restricción artificial: en el campo se repiten tomas.

`doc-revision2` ya ejercita el caso: la revisión 2 de `doc01` quita
`doc01-p1`, le agrega una editada a `doc01-p2` y agrega `doc01-p3`.

**Texto nuevo.** En «Reglas de contenido», debajo de «Revisiones»:

> - **Páginas en una revisión nueva:** el documento queda con las páginas de
>   la revisión nueva, en su orden. Una página nueva (`page_id` que no estaba)
>   se agrega. Una página que falta se quita del documento, pero el importador
>   no la borra: la conserva aparte con su original y lo que el escritorio le
>   haya sumado, y lo informa en el resumen. La editada de una página puede
>   cambiar entre revisiones; su original no (`original_changed`).

Cómo lo resuelve Lite/Pro (informativo, no entra en la spec): mueve la página a
un ítem aparte de la misma colección, «Páginas quitadas — <título>», sin
tocar su archivo, su OCR ni su historial. Una editada nueva pasa a ser la
versión siguiente de la página (`_vN`) y la anterior queda en su familia de
versiones.

---

## Cambio 4 — Revisión anterior a la importada

**Problema.** Si se importa la revisión 2 y después la 1, la spec no dice qué
pasa.

**Texto nuevo.** En «Reglas de contenido», debajo del cambio 3:

> - **Revisión anterior:** si el paquete trae un ítem con una `revision`
>   menor que la ya importada, el importador lo saltea sin tocar nada y lo
>   lista como «revisión anterior a la importada». No es un error y no entra en
>   el acuse.

Y en «Reglas fuera del schema», el punto «Versión futura (`schema_version`
mayor) y combinación de revisiones» queda igual: este caso es parte de la
combinación de revisiones.

---

## Cambio 5 — El acuse en una reimportación

**Problema.** «Efectivamente importados» es ambiguo cuando el ítem ya estaba,
con la misma revisión y el mismo digest. Si no cuenta, reimportar el mismo
paquete da otro acuse y el teléfono marca un faltante que no existe.

**Texto nuevo.** En «Acuse de recibo», el paso 1 queda:

> 1. Tomar los pares `item.id` y `revision` de los ítems del paquete que, al
>    terminar la importación, están en Lite/Pro en esa misma revisión: los
>    importados ahora y los que ya estaban con la misma `revision` y el mismo
>    digest (en la app: los exportados en ese paquete).

Y el párrafo final:

> No entran en la lista de Lite/Pro los ítems salteados (una entrevista sin
> `granted`, una revisión anterior a la importada) ni los rechazados. Por eso,
> si se exportó algo que no llegó en esa revisión, el acuse no coincide.

---

## Cambio 6 — JPEG dañado: el importador decodifica, el validador no

**Problema.** La spec dice que el importador «decodifica cada imagen entera»,
pero el validador de referencia no decodifica (solo recorre los marcadores, y
lo aclara en su docstring). Una diferencia entre los dos puede leerse como un
bug de uno de ellos.

**Texto nuevo.** En «Reglas de contenido», el punto «Imágenes» agrega:

> El validador de referencia no decodifica: recorre la estructura de
> marcadores y detecta firma, corte y marcadores inválidos. Un daño que solo
> altera coeficientes se ve al decodificar, así que el importador puede dar
> `jpeg_corrupt` en un archivo que el validador acepta. No es una
> contradicción: el importador es la autoridad.

Y en la tabla de códigos, la fila de `jpeg_corrupt`:

> | `jpeg_corrupt` | JPEG con cabecera y fin válidos pero dañado en el medio: marcador inválido en los datos, o falla al decodificar (esto último solo lo detecta el importador) | ítem |

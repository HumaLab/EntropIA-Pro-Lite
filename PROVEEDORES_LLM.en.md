# Coexisting LLM providers: OpenRouter and an OpenAI-compatible server

**Español:** [PROVEEDORES_LLM.md](./PROVEEDORES_LLM.md)

> ENT-004 design for EntropIA Pro and Lite. OpenRouter and the OpenAI-compatible server can be enabled at the same time. Each task selects a provider and a model without the custom server URL changing other tasks.

## 1. Applied design (alternative A: provider per flow)

Each generative flow names its provider in `<flow>_provider` (`openrouter` | `custom` | `local`) and takes the model from that provider's own slot. The in-memory identity is the pair `{ provider, modelId }`, never a concatenated string. A single Rust resolver (`resolve_flow_route` in `src-tauri/src/llm/route.rs`) replaces every URL-presence check; the frontend (`routeFor` in `src/lib/model-fields.ts`) mirrors it with the same rule: an explicit pin always wins; without a pin the legacy route applies (see §4).

The ten routed flows (`Flow::ALL` / `FLOW_IDS`) are:

| Flow | Provider key | OpenRouter slot | Own-server slot | Went to the own server before? |
|---|---|---|---|---|
| `general` | `general_provider` | `openrouter_model` | `openrouter_model_custom_server` (also the shared fallback) | Yes |
| `ocrCorrection` | `ocrCorrection_provider` | `llm_ocr_correction_model` → inherits `openrouter_model` | `llm_ocr_correction_model_custom_server` | Yes |
| `summary` | `summary_provider` | `llm_summary_model` → inherits `openrouter_model` | `llm_summary_model_custom_server` | Yes |
| `ner` | `ner_provider` | `openrouter_ner_model` → inherits `openrouter_model` | `openrouter_ner_model_custom_server` | Yes |
| `triplets` | `triplets_provider` | `llm_triplets_model` → inherits `openrouter_model` | `llm_triplets_model_custom_server` | Yes |
| `schema` | `schema_provider` | Schema's own column → `openrouter_model` | `extraction_schema_model_custom_server:<id>` | Yes |
| `rag` | `rag_provider` | `rag_model` → inherits `openrouter_model` | `rag_model_custom_server` (new) | No, previously always OpenRouter |
| `help` | `help_provider` | `help_model` → inherits `openrouter_model` | `help_model_custom_server` (new) | No, previously always OpenRouter |
| `research` | `research_provider` | Chain shared with RAG (`rag_model`) | `rag_model_custom_server` (shared with RAG) | No, previously always OpenRouter |
| `writingAgent` | `writingAgent_provider` | `llm_writing_agent_model` (no general inheritance) | `llm_writing_agent_model_custom_server` (new) | No, previously always OpenRouter |

The model picker lists the catalogs of the **enabled** providers with a provenance badge (OpenRouter / Own server / Local), and picking one writes the `<flow>_provider` key and the matching slot together. Slots are never mixed: a `custom` flow with no model in its slot (or the shared fallback) fails instead of borrowing the OpenRouter model, and vice versa.

## 2. Rejected alternatives

| | A. Provider per flow (applied) | B. Provider registry | C. Prefixed id `provider:model` |
|---|---|---|---|
| Shape | Two master switches plus `<flow>_provider`; models stay in the two current slots | One JSON holding connections `{id, kind, base_url, secret_ref, enabled}` plus per-flow records | Encode the provider inside the model text |
| Migration | Small: derive pins and switches from the current state | Large: rebuild every slot into records | Rewrites user ids |
| Old builds | Keep routing by URL presence (known divergence, §5) | Do not see the new records; same divergence | **Broken**: they would send `custom:qwen…` as a model id |
| Extensibility | A third remote provider = a new enum value plus its slot | N connections of the same kind | Fragile parsing: OpenRouter ids already contain `/` and `:` |

**A** was applied as the smallest change that makes the already-existing `(provider, model)` pair explicit, keeps old builds working on their keys, and leaves B as the natural next step if N connections are ever requested. C was rejected for breaking old builds and for fragile parsing.

## 3. Independent switches and disabled behavior

Two master switches, one per provider; the URL stops being the switch:

| Key | Effect of switching off |
|---|---|
| `openrouter_enabled` (`"1"` on, `"0"` off) | Flows pinned to `openrouter` fail with `provider_disabled`; the key and every model are kept |
| `openai_compatible_enabled` | Flows pinned to `custom` fail with `provider_disabled`; the URL and every model are kept |

Rules:

- Absent or blank means **on** (legacy behavior). Only an explicit off word disables: `0`, `false`, `no`, `off` (same rule in the backend `is_provider_enabled` and in the UI).
- Switching off **never deletes** the key, the URL, or the models; switching back on restores the state with no reconfiguration.
- A remote flow without a usable provider fails with a loud typed error; there is **no silent retry from one provider to another**:

| Code | Meaning |
|---|---|
| `provider_disabled` | The flow points at a provider switched off in its master switch |
| `provider_unavailable` | A `custom` pin with no usable URL, or a `local` pin with no local engine (Lite) |
| `no_model_for_provider` | Provider on but no model in the flow's slot (or shared fallback) |
| `invalid_custom_server` | The own-server URL is set but unusable (same text as the pre-existing code) |
| `openrouter_key_missing` | The OpenRouter route needs the key and none is stored (legacy Spanish message kept) |

## 4. Migration

Two one-shot settings migrations, idempotent and writing absent keys only; legacy keys are never modified or deleted:

- `custom_server_models_migrated`: copies each non-blank legacy slot into its absent `*_custom_server` slot (only when a custom URL is set; without a URL it does nothing and leaves the marker unset for a later URL). Per-schema models are copied from the `extraction_schemas` table.
- `provider_coexistence_migrated`: sets `openai_compatible_enabled = "1"` when a URL exists, `openrouter_enabled = "1"` when a usable OpenRouter key exists (raw row plus the `<key>_disabled` switch, no keyring I/O), and each `<flow>_provider`: `custom` when a URL exists and the flow was custom-capable (the six in the table), `openrouter` otherwise. After migration every flow routes exactly as before.

Migration only ever writes `"1"` and pins, never `"0"`: a missing provider reads as on, exactly like the legacy code, so resolution is identical before and after — including the missing-key error the batch queue parks on (`configuration_required`). Switching a provider off is always an explicit later user action. Without a pin (databases the migration has not touched yet), the resolver applies the legacy route: URL set → the six custom-capable flows go `custom`, everything else goes `openrouter`.

## 5. Limits with older versions

The new build keeps `openai_compatible_base_url` and both slots as they are, so an older build keeps working with the user's last state. Known divergence while the URL is set: an older build ignores the new pins and switches and sends **every** custom-capable flow to the own server, even when the new build split them across providers or switched the own server off. That is the documented cost of not rewriting legacy keys (the alternative-A decision).

## 6. Separate credentials and destinations

- Settings live in the device-local `app_settings` table (**not synced**); API keys live in the OS keyring behind `secret_ref:`, and reads resolve the secret without logging it. The `<key>_disabled` switch makes a stored key read as absent.
- The custom-server route does not use the OpenRouter key. Desktop and Help clients omit authorization; the shared Research and Writing clients pass an empty credential, which may produce an empty `Bearer` header. Compatibility with that header was not tested against a live server.
- Each provider keeps its endpoint, connection test, catalog, and error state. The custom server does not retry via OpenRouter or Vercel. The OpenRouter route retains its existing Vercel integration; this change does not extend that fallback to the custom server.
- Catalogs are per source too: the OpenRouter list is public and server-cached; the own-server list is always live with a short timeout; an unreachable server is reported as `catalog_unreachable:…`.

## 7. Provider × model identity

Identity is always the pair `{ provider, modelId }`: the provider comes from `<flow>_provider` and the model comes **only** from that provider's slot (own slot, then the shared `openrouter_model_custom_server` fallback on the own-server side; own slot, then the general `openrouter_model` on the OpenRouter side, with the §1 table exceptions). The merged picker writes both keys together so they never drift apart. `research` shares the RAG chain on both sides; `schema` uses its own column on OpenRouter and its per-id key on the own-server side.

## 8. Local engine (Pro) and `auto` mode

- `local` is a third provider value, offered only with the `local-ml` engine built in (Pro). On Lite a `local` pin resolves to the loud `provider_unavailable` backend error instead of silently billing another provider.
- `llm_mode` (`local` | `openrouter` | `auto`) chooses between the local engine and the remote route; the resolver only decides **which** remote provider (or honors an explicit `local` pin, which wins even when `llm_mode` asked for remote). On Pro the default is `local` (always the local Gemma, no network); an unknown value logs a warning and uses the local engine.
- Remote behavior without a usable provider (decision D3): `openrouter` fails with an explicit error; `auto` falls back to the local Gemma and reports which engine answered (`engine_used`). On Lite there is no local engine: RAG chat always resolves the `rag` route and any failure is an explicit error.
- Verified batch-NER nuance (fix `1bc62e43`): on Pro with `llm_mode=local`, NER runs on the local engine via `ner_fallback_config` even when its pin says `openrouter`, so the UI must not demand an OpenRouter key in that case. Verification covered NER only; correction, triplets, summaries, and `auto` keep the pin-wins rule.

## 9. Embeddings out of scope (decision D1)

Embeddings **do not** go through the own server: they stay on OpenRouter or local according to `embedding_provider`, with model `openrouter_embedding_model` (canonical `baai/bge-m3`, 1024-dimension vectors, contract `bge-m3-6000-char-weighted-mean-l2-v1`) or the local directory `local_embedding_model_dir`. RAG, Help, Research, and the Writing agent were opened to the own server; embeddings were deliberately excluded (they would need `/v1/embeddings` plus an index-compatibility rule nobody requested).

## 10. Verification limits

- Verification scope: automated tests for provider resolution, migration, model selection, and Pro/Lite behavior.
- The integrated candidate passed 5,112 Pro and 5,005 Lite desktop tests, along with the Rust tests and Clippy. No live provider or graphical UI checks were run.
- Update these tables when keys, errors, or flows change. The Spanish edition follows the same structure.

## 11. References

- Backend: `src-tauri/src/llm/route.rs` (resolver and errors), `src-tauri/src/db/repairs.rs` (`provider_coexistence_migrated`, `custom_server_models_migrated` migrations), `src-tauri/src/llm/openrouter.rs` (no auth or Vercel fallback on the own-server destination), `src-tauri/src/rag/commands.rs` (`resolve_answer_mode`, D3), `src-tauri/src/nlp/embeddings.rs` (embeddings scope).
- Frontend: `src/lib/model-fields.ts` (`routeFor`, per-provider slots), `src/lib/settings.ts` (`SETTINGS_KEYS`), `ModelPicker.svelte`, `SettingsView.svelte`, Help/RAG/batch tabs.

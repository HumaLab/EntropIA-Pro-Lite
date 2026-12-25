# EntropIA — Pro & Lite (monorepo unifié)

**Español :** [README.md](./README.md) · **English :** [README.en.md](./README.en.md) · **Português :** [README.pt.md](./README.pt.md)

Un seul code source qui produit **deux variantes** de l’application de bureau pour la recherche sur des corpus documentaires : **EntropIA Pro** (IA locale et distante) et **EntropIA Lite** (distante, au moyen d’API, sauf l’OCR léger, qui tourne sur la machine). Les deux sont compilées à partir du même arbre, et la variante est fixée au moment de la compilation. Elle est conçue pour les chercheuses, les chercheurs et les équipes qui organisent, traitent, analysent et écrivent à partir de collections d’images, de PDF et d’enregistrements audio.

EntropIA organise des collections, traite des images, des PDF et de l’audio, et enrichit les résultats par l’OCR, la transcription, la recherche, les embeddings, les entités et les triplets sémantiques.

## Les deux variantes

| Aspect | **EntropIA Pro** | **EntropIA Lite** |
| --- | --- | --- |
| **OCR** | OCRL local avec `PP-DocLayoutV3` + `PP-OCRv5 Latin`, inclus dans la base d’IA, ou, au choix, le moteur de Lite (`PP-DocLayoutV4` + `PP-OCRv6 Tiny`, paquet de 67 MiB téléchargé une seule fois) (Light) + `PaddleOCR-VL` (Python ou `1.6 GGUF` sur GPU), `GLM-OCR` local (GPU NVIDIA, AMD, Intel ou Apple) ou `GLM-OCR` distant (High) ; correcteur visuel local `Qwen3-VL` | OCRL local avec `PP-DocLayoutV4` + `PP-OCRv6 Tiny`, paquet de 67 MiB téléchargé une seule fois (Light) + `GLM-OCR` distant (High) |
| **Transcription** | `Parakeet TDT` ou `faster-whisper` en local (diarisation facultative avec `Sortformer`) + `AssemblyAI` | `AssemblyAI` |
| **LLM / NER / RAG** | `Gemma 4` en local (`gemma-4-E2B-it-Q4_K_M.gguf`, CPU ou GPU via `llama-server`) + OpenRouter (`openai/gpt-6-luna` par défaut ; `google/gemini-2.5-flash-lite` pour la correction OCR) ; `spaCy` en local pour la NER (`es_core_news_md`) ; reranker local `bge-reranker-v2-m3` (ONNX) | OpenRouter (`openai/gpt-6-luna` par défaut ; `google/gemini-2.5-flash-lite` pour la correction OCR ; reranker `cohere/rerank-4-fast`) ou un serveur propre compatible OpenAI ; Vercel AI Gateway en secours facultatif |
| **Embeddings** | `BGE-M3` en local (ONNX) + OpenRouter (`baai/bge-m3`) | OpenRouter (`baai/bge-m3`) |
| **Runtime ML natif** | Oui (téléchargé automatiquement au démarrage ; pack CUDA facultatif pour les GPU NVIDIA avec ≥ 8 Go de VRAM) | Non |
| **Installateurs** | Windows : NSIS + MSI (GitHub) · MSIX (Store, script local) · Linux : DEB (GitHub) | Windows : NSIS + MSI (GitHub) · MSIX (Store) · macOS : DMG universel (GitHub) · Linux : DEB (GitHub) |
| **Identifiant Tauri** | `com.entropia.pro.desktop` | `com.entropia.lite` |
| **Identité MSIX du Store** | `CONICET.EntropIAPro` | `CONICET.EntropIALite` |
| **Compilation** | `--features local-ml` + `VITE_LOCAL_ML=1` | features lean par défaut + `VITE_LOCAL_ML=0` |

**Pro** exécute l’IA sur la machine par défaut (*offline-first*) et permet d’activer des fournisseurs distants dans la Configuration ; les modes `auto` basculent vers une solution de secours là où c’est prévu. **Lite** utilise des fournisseurs distants (OpenRouter, AssemblyAI et GLM-OCR, avec Vercel AI Gateway en secours facultatif d’OpenRouter), sauf l’OCRL, qui lit sur la machine avec un paquet téléchargé une seule fois et avec consentement (67 MiB) : ni modèles dans l’installateur ni runtime Python, un installateur réduit et une distribution par le Microsoft Store.

## Démarrage rapide

- **Manuel d’utilisation :** [Manuel d’utilisation](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.fr.html) — guide complet d’utilisation de Lite et de Pro en français, également disponible en [espagnol](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.html), en [anglais](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.en.html) et en [portugais](https://humalab.github.io/EntropIA-Pro-Lite/manual-usuario/manual-usuario.pt.html). Dans l’application, le chat d’aide répond à partir de l’édition du manuel dans la langue de l’interface.
- **EntropIA Pro :** Windows x64 (`.exe` NSIS et `.msi`) et Linux x64 pour Ubuntu 22.04 ou ultérieur (`.deb`). Sur les deux systèmes, le runtime local d’IA est téléchargé automatiquement au démarrage —un bandeau affiche la progression et permet de mettre en pause ou de réessayer— puis les dépendances d’IA s’installent depuis leur wheelhouse local. Sur les machines dotées d’un GPU NVIDIA (≥ 8 Go de VRAM), le pack CUDA facultatif peut être utilisé. Disponible dans les [Releases du dépôt](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
- **EntropIA Lite :** Windows x64 sur le [Microsoft Store](https://apps.microsoft.com/detail/9N328K9L95JD) ou en `.exe`/`.msi` ; macOS (Apple Silicon et Intel) en `.dmg` universel ; Linux x64 (Ubuntu 22.04 ou ultérieur) en `.deb`. Tous disponibles dans les [Releases du dépôt](https://github.com/HumaLab/EntropIA-Pro-Lite/releases).
  - **macOS :** nécessite **macOS 13.3 Ventura ou ultérieur** (l’application utilise le moteur du système, et la visionneuse PDF requiert celui de Safari 16.4 ou supérieur). Le `.dmg` porte une signature ad hoc et n’est pas notarié par Apple. À la première ouverture, ouvrir **Réglages Système → Confidentialité et sécurité** et choisir **Ouvrir quand même**.
  - **Linux :** les clés d’API sont stockées dans le trousseau du système (`gnome-keyring` ou `KWallet`). Ubuntu Desktop en fournit un par défaut ; sur les installations minimales, il faut installer `gnome-keyring` et configurer un trousseau par défaut.
- **Installateurs Windows de GitHub (`.exe`/`.msi`, Pro et Lite) :** ils sont distribués sans signature Authenticode. Windows SmartScreen affiche « Windows a protégé votre ordinateur » : choisir **Informations complémentaires → Exécuter quand même**. Certains antivirus peuvent retarder ou bloquer la première exécution. Pour Lite, la version du Microsoft Store est signée par la boutique et évite ces avertissements. Détails dans [CODE_SIGNING.md](./CODE_SIGNING.md) (en espagnol).

## Développement

### Prérequis

- Node.js 22+ et pnpm 9
- Rust 1.94.0 (fixé dans `rust-toolchain.toml`) et toolchain MSVC sous Windows

### Installation

```bash
git clone git@github.com:HumaLab/EntropIA-Pro-Lite.git
cd EntropIA-Pro-Lite
pnpm install --frozen-lockfile
```

### Manuel d’utilisation

Les sources du manuel (Markdown en espagnol `*.md`, en anglais `*.en.md`, en portugais `*.pt.md` et en français `*.fr.md`, ainsi que le générateur) se trouvent dans `manual/` et sont publiées automatiquement sur GitHub Pages par `.github/workflows/manual-pages.yml`. Pour le générer en local :

```bash
python manual/manual-usuario/build_html.py --out _site
```

(Nécessite `pip install -r manual/manual-usuario/requirements.txt`.)

### Exécuter et compiler chaque variante

Les commandes Tauri s’exécutent depuis **`apps/desktop/`** (ou depuis la racine avec `pnpm --filter @entropia-pro/desktop exec tauri ...`), car la CLI Tauri est installée dans le workspace de bureau. La variante est déterminée par trois éléments : la feature Cargo (`local-ml` explicite pour Pro ; default lean pour Lite), la variable frontend `VITE_LOCAL_ML` et, pour Lite, le fichier de configuration `tauri.lite.conf.json`.

> [!WARNING]
> **Profil de développement (`ENTROPIA_DEV_PROFILE`) :** par défaut, `tauri dev` ouvre la même archive partagée (`com.entropia.shared`) que l’application installée et accède à sa session de synchronisation dans le trousseau du système. Avant de tester des migrations ou des modifications de données en développement, définir `ENTROPIA_DEV_PROFILE=<nom>` pour isoler les données et désactiver la synchronisation. Voir le guide complet dans [CONTRIBUTING.md](./CONTRIBUTING.md) (en espagnol).

**EntropIA Pro** (compile MNN depuis les sources à la première exécution ; sous Windows, cela prend environ 30 minutes) :

```powershell
# 1. Uniquement pour produire des installateurs : compiler le connecteur sidecar pour la cible actuelle
node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-pc-windows-msvc --variant pro

# 2. Exécuter ou compiler depuis apps/desktop
cd apps/desktop
$env:VITE_LOCAL_ML='1'
pnpm exec tauri dev   --features local-ml
pnpm exec tauri build --features local-ml --config src-tauri/tauri.connector.pro.conf.json --bundles nsis,msi
```

Sous Linux x64, pour construire le `.deb` de Pro, il faut d’abord exécuter `bash scripts/fetch-pdfium.sh linux-x64` et `node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-unknown-linux-gnu --variant pro`, puis compiler avec `--config src-tauri/tauri.pro.linux.conf.json --config src-tauri/tauri.connector.pro.conf.json --features local-ml --bundles deb`.

**EntropIA Lite** (variante lean ; compile aussi MNN, utilisé par l’OCRL) :

```powershell
# 1. Uniquement pour produire des installateurs : compiler le connecteur sidecar pour la cible actuelle
node apps/desktop/scripts/build-agent-connector.mjs --target x86_64-pc-windows-msvc

# 2. Exécuter ou compiler depuis apps/desktop
cd apps/desktop
$env:VITE_LOCAL_ML='0'
pnpm exec tauri dev   --config src-tauri/tauri.lite.conf.json
pnpm exec tauri build --config src-tauri/tauri.lite.conf.json --config src-tauri/tauri.lite.windows.conf.json --config src-tauri/tauri.connector.conf.json --bundles nsis,msi
```

Points clés de compilation et de développement :

- **Connecteur MCP dans les installateurs :** la configuration de base n’inclut pas `entropia-agent-connector`. Tout installateur doit d’abord compiler le sidecar avec `node apps/desktop/scripts/build-agent-connector.mjs --target <triple>` (en ajoutant `--variant pro` pour Pro) et passer `--config src-tauri/tauri.connector.conf.json` (Lite) ou `--config src-tauri/tauri.connector.pro.conf.json` (Pro). Sans cette étape, les assistants externes ne peuvent pas se connecter.
- **Overlay Windows pour Lite :** `tauri.lite.windows.conf.json` exclut des installateurs Windows les ressources propres à Pro (`uv`, modèles, `runtime-pack`, scripts Python). Sans ce fichier, l’installateur compile quand même, mais pèse environ 100 Mo de plus.
- **Invocation de Tauri :** toujours utiliser **`pnpm exec tauri`** (et non `pnpm tauri … -- …`), car pnpm consomme le premier `--` et fausse la transmission des arguments à Cargo.
- **Développement avec `EntropIA-Agent` :** par défaut, aucun dépôt voisin n’est surveillé. Pour activer le rechargement à chaud sur un checkout local d’`EntropIA-Agent`, exécuter `pnpm exec tauri dev --config '{"build":{"additionalWatchFolders":["../../../../EntropIA-Agent/src"]}}'` (chemins relatifs à `apps/desktop/src-tauri`).
- **Features Cargo :** Lite est la configuration lean par défaut ; ne pas passer `--features local-ml` avec `tauri.lite.conf.json`.
- **Variable `VITE_LOCAL_ML` :** dans PowerShell, `$env:VITE_LOCAL_ML` **persiste pendant toute la session** ; il faut la mettre à jour à chaque changement de variante ou ouvrir un nouveau terminal. Dans bash, elle précède la commande (`VITE_LOCAL_ML=0 pnpm exec tauri …`).
- **Archive partagée :** Lite utilise `com.entropia.lite` et Pro `com.entropia.pro.desktop` (installations, raccourcis et désinstallateurs distincts), mais **les deux ouvrent la même archive** dans `com.entropia.shared` (voir `src-tauri/src/path_utils.rs`). Elles ne doivent pas être ouvertes en même temps.
- **Paquet MSIX de Lite :** `tauri build` produit le `.exe` (NSIS) et le `.msi` ; le `.msix` pour le Microsoft Store est produit par le script de réempaquetage (voir *Release et installateurs*).
- **Variables de bootstrap pour Pro :** avec le `runtime-pack` fixture du dépôt, une compilation de release de **Pro** (`--features local-ml`) pour Windows ou Linux exige de définir `ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL`, `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID` et `ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64` avec les valeurs de [`.github/workflows/release.yml`](./.github/workflows/release.yml). **Lite n’en exige aucune** (sans `local-ml`, la vérification de `build.rs` ne s’exécute pas), et `tauri dev` non plus.

### Validation

```bash
pnpm lint                                                       # tout le workspace (0 warnings)
pnpm format:check                                               # formatage du code source
pnpm typecheck                                                  # workspace et frontend desktop Pro
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop typecheck   # frontend desktop Lite
pnpm test                                                       # workspace et tests desktop Pro
VITE_LOCAL_ML=0 pnpm --filter @entropia-pro/desktop test        # tests desktop Lite
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --features local-ml  # Pro (Rust)
cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml                      # Lite (Rust)
```

## Fonctionnalités

Les deux variantes couvrent les mêmes parcours de recherche principaux ; la différence tient aux moteurs d’inférence (locaux et distants dans Pro, distants dans Lite, sauf l’OCRL, local dans les deux) et aux écrans de gestion des modèles et des dépendances locales, propres à Pro.

- **Accueil :** écran de démarrage avec l’activité récente à reprendre, l’état du corpus (OCR, embeddings, tâches en attente) et des accès rapides aux Collections, au Chat, à la Recherche et à l’Écriture. Une archive neuve contient trois collections d’exemple déjà analysées, qui ne sont pas synchronisées.
- **Organisation du corpus :** collections, éléments et fichiers locaux conservés dans SQLite.
- **Import et export :** images, PDF (en conservant le texte natif à l’import) et audio ; import depuis Internet Archive (recherche, collection ou lien, avec filtre par type de fichier, notices complètes et files traitées par lots avec vérification, déduplication et reprise) ; export d’une collection en JSON (documents, textes, notes, entités, mise en page) et de son texte en TXT, Markdown, PDF, Word ou CSV.
- **OCR Light et OCR High :** conservation de la mise en page ; OCRL local dans les deux variantes : dans Lite, `PP-DocLayoutV4` + `PP-OCRv6 Tiny` ; dans Pro, il démarre avec `PP-DocLayoutV3` (seuil configurable, `0.4` par défaut) + `PP-OCRv5 Latin`, et le moteur de Lite peut être choisi dans Moteurs ; choix entre OCRL et OCRH dans les lots et, dans Lite, aussi pour la Bibliothèque (dans Pro, elle est lue par l’OCRL) ; `PaddleOCR-VL` (Python ou `1.6 GGUF` sur GPU via `llama-server`) et `GLM-OCR` local ou distant en OCRH, correction visuelle locale avec `Qwen3-VL`, correction manuelle des boîtes avec reconnaissance par OCRL et suivi de provenance pour repérer les décalages entre image, mise en page et texte.
- **Transcription audio :** moteurs locaux (`Parakeet TDT`, `faster-whisper`, diarisation facultative avec `Sortformer`) ou `AssemblyAI`, renommage des locuteurs, historique des versions de transcription (`Versions précédentes`) et protection contre l’écrasement accidentel des textes ou transcriptions modifiés à la main.
- **Correction, résumé et extraction sémantique :** assistés par LLM, avec un contexte de projet par collection partagé entre le chat, la recherche, la correction et l’agent de rédaction.
- **Entités, triplets et recherche :** entités avec alias globaux et suggestions de fusion, triplets avec leur phrase d’origine, NER, FTS et embeddings par document (RAG).
- **Traitement par lots :** OCR (éventuellement sur les pages ayant un texte natif), embeddings, entités, triplets, correction OCR, résumés par page et extraction selon des schémas personnalisés (exportable en CSV) en arrière-plan, avec priorités, flux enregistrés, nouvelles tentatives par élément et reprise après fermeture ou interruption.
- **Notes, annotations et édition manuelle :** les entités et les triplets peuvent être créés, modifiés et supprimés à la main.
- **Traçabilité et audit :** état de chaque processus pour chaque document (indexation, embeddings, NER, triplets) et historique des processus vérifiable (outil, modèle, versions et empreintes SHA-256), exportable en JSON.
- **Versions d’image :** historique des images modifiées, avec choix de la version active et une révision de maintenance qui répare les incohérences avec leur mise en page.
- **Graphe 3D et analyse lexicale :** graphe 3D configurable des relations (triplets), avec accès au passage surligné et export GEXF pour Gephi ; phrases fréquentes, cooccurrences G² et arbre de mots par collection.
- **Chat de recherche :** questions sur le corpus, la Biblioteca ou les deux, avec un titre automatique pour chaque nouvelle conversation et des citations interactives qui ouvrent le fragment cité.
- **Recherche par étapes (agent) :** choix du modèle, périmètre configurable (collections et/ou Biblioteca), contrôle du budget et rapport final avec des sources vérifiables.
- **Biblioteca (Zotero) :** synchronisation de bibliothèques Zotero (catalogue, texte des PDF et des captures web, recherche hybride par texte et par sens), annotations synchronisables avec la Web API de Zotero, vue par œuvre et retraitement des textes endommagés avec un coût estimé.
- **Navigateur intégré :** navigateur web intégré dans Pro et Lite sur toutes les plateformes, avec onglets, capture de pages entières ou de sélections de texte et copie directe vers des collections ou vers Zotero.
- **Écriture :** éditeur de manuscrits avec plan, panneau de recherche et citations ancrées au corpus, à des passages de la Biblioteca ou au Zotero local (styles CSL) ; agent de rédaction qui ne remplace jamais rien sans approbation ; historique des versions avec restauration complète ou par section ; synchronisation, manuscrits partagés entre comptes, envoi au blog de `hlab.com.ar` et export en Markdown, HTML ou Word avec notes de bas de page et bibliographie.
- **Interface et apparence :** onglets façon navigateur (jusqu’à 4), vue scindée en deux panneaux, grille avec pagination keyset et vignettes à la demande, arborescence latérale paginée, sélecteur **« Utiliser cette API »** par fournisseur (pour désactiver un fournisseur sans effacer sa clé), thèmes visuels (Sombre, Chaud, Clair, Lite, Papier, Forêt et Vif), niveaux de contraste, préréglages typographiques et zoom de l’interface (75 %–125 % ou `Ctrl +/-/0`).
- **Synchronisation, sauvegardes et maintenance :** synchronisation entre appareils (identifiants déterministes pour une convergence sans doublons, y compris les manuscrits, les recherches terminées et les résultats dérivés de la Biblioteca lorsque le serveur annonce cette capacité) ; sauvegardes manuelles ou programmées (quotidiennes/hebdomadaires) conservant les *N* dernières ; migrations appliquées en Rust au démarrage, audit des triggers et des vues, et compactage à la fermeture.
- **Avis de mise à jour (Windows, installation depuis le Microsoft Store) :** détecte si une version plus récente est publiée sur le Microsoft Store et ouvre la fiche correspondante, sans rien télécharger ni installer de lui-même.
- **Assistants externes via MCP (24 outils) :** intégration avec Claude Code, Codex, OpenCode, Pi ou d’autres clients MCP, avec configuration en un clic, diagnostic `--check`, connecteur inclus dans chaque installateur, transport local (loopback et, sous Windows, named pipe propre à l’utilisateur) et approbation explicite dans l’application pour toute opération qui entraîne une dépense, importe, remplace du texte ou supprime des données. Voir [integrations/agents/README.es.md](./integrations/agents/README.es.md) (en espagnol).
- **Chat d’aide dans l’application :** répond à partir du manuel intégré, avec des réponses locales déterministes aux questions fréquentes, un diagnostic facultatif nettoyé et l’accès aux outils MCP avec l’approbation de l’utilisateur.

## Fonctionnement du flag de variante

L’unification suit un modèle *strangler* appliqué au code de Pro : l’inférence locale se trouve derrière la feature Cargo `local-ml` (avec la sous-feature `paddle-ocr` pour PP-OCRv5 et PaddleOCR-VL), sauf l’OCRL, que les deux variantes compilent avec MNN. Le frontend la reflète avec `VITE_LOCAL_ML`.

- **`cargo build --features local-ml`** compile **Pro** (moteurs locaux et distants).
- **`cargo build` (par défaut)** compile la variante lean **Lite** (distante, sauf l’OCRL, qui utilise MNN/`ocr-rs`), en omettant `ort`/ONNX Runtime, `llama-cpp-2`, `tokenizers`, `parakeet-rs` et le téléchargement du runtime signé.
- Le **frontend** lit `VITE_LOCAL_ML` : dans Lite, il masque l’onglet des Dépendances, les avis de runtime et la configuration des modèles locaux propres à Pro, et affiche la marque « EntropIA Lite ».
- La **liste des commandes Tauri est identique** dans les deux variantes ; seule l’implémentation interne change (dans Lite, les commandes propres à l’IA locale renvoient des réponses saines ou no-op).

À chaque push ou pull request, la CI exécute `pnpm lint`, `pnpm format:check`, `pnpm typecheck` et `pnpm test` sur le workspace avec le frontend Pro, ainsi que le typecheck et les tests desktop avec `VITE_LOCAL_ML=0`, le `runtime-pack-smoke` avec les tests unitaires des scripts Python, la compilation du frontend Pro et l’audit bloquant des dépendances (`pnpm audit --prod --audit-level high` et `cargo audit`). ESLint comme `svelte-check` échouent au moindre avertissement. Lorsque des fichiers Rust ou Tauri pertinents changent, s’exécutent le contrat de features sous Windows (compilation, `clippy` et tests de Pro), le job `rust-lite-linux` (`rustfmt`, `clippy` et `cargo test`), le job `rust-pro-linux` (`clippy --features local-ml`), la matrice de tests de l’`agent-connector` sur les trois systèmes d’exploitation (Linux, Windows et macOS) et le rapport `rust-quality-report` (y compris les suites Pester et la vérification du formatage et de clippy). Le workflow **Verify Binaries** (job `Verify binary provenance`) vérifie que chaque binaire enregistré dans le dépôt correspond à `apps/desktop/src-tauri/binary-provenance.json` et à ses sources upstream.

## Release et installateurs

**Pro — installateur léger et téléchargement au démarrage.** Le runtime complet d’IA (~2,2 Go sur CPU, davantage avec CUDA) dépasse la limite de 2 Gio de NSIS et de WiX sous Windows. C’est pourquoi l’installateur contient un fixture minimal de `runtime-pack` et l’application télécharge le vrai runtime au premier démarrage (hors développement et tests) depuis une source distante signée avec Ed25519, en parties reprenables, en vérifiant la signature et le SHA-256 avant de faire confiance au fichier. Le bandeau du runtime affiche la progression et permet de mettre en pause ou de réessayer ; à la fin, les dépendances d’IA s’installent automatiquement depuis leur wheelhouse hors ligne. Sous Windows et Linux, `build.rs` échoue de façon fermée si une compilation de release de Pro (`local-ml`) embarque le fixture sans les métadonnées de bootstrap intégrées ; Lite ne télécharge aucun runtime et n’exécute pas cette vérification.

Processus de release de Pro :

1. **Build Runtime Pack** prend en charge **4 plateformes** : `windows-x86_64`, `linux-x86_64`, `windows-x86_64-cuda` et `linux-x86_64-cuda`. Il produit un `runtime-pack` neuf et le téléverse comme artefact `runtime-archive` (pour `windows-x86_64`) ou `runtime-archive-<platform>` (pour les trois autres plateformes).
2. **Publish Runtime Bootstrap** reçoit le `runtime_pack_run_id` correspondant, découpe l’archive sous la limite de 2 Gio par asset, téléverse les parties sur le tag `runtime-bootstrap` et publie le `manifest.json` signé avec Ed25519.
3. Lors du push du tag `v*`, le workflow **Release** compile NSIS + MSI sous Windows et le `.deb` de Pro sous Linux, avec l’URL du manifeste et la clé publique intégrées au binaire. Avant de compiler, il vérifie que le manifeste signé contient une entrée exacte pour la version et la plateforme (`apps/desktop/scripts/check-runtime-bootstrap.mjs`) et arrête la compilation si elle manque.

Les détails d’assemblage, de tests smoke et de maintenance du runtime sont documentés dans [`apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md`](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md).

La version du projet a une seule source de vérité : `apps/desktop/package.json`. Pour la mettre à jour, exécuter `pnpm version:bump x.y.z` (qui met à jour `Cargo.toml`, `Cargo.lock`, les configurations Tauri, les manifestes du runtime et l’empaquetage MSIX) et valider avec `pnpm version:check`.

**Lite — installateurs sur GitHub et MSIX pour le Microsoft Store.** Le job `build-lite` de **Release** compile la variante lean avec `--bundles nsis,msi` (connecteur sidecar compris) et `attach-lite-installers` joint le `.exe` (NSIS) et le `.msi` au release GitHub. En parallèle, `repack-store-msix.ps1` prend l’exécutable compilé (`-ExePath`), `pdfium.dll` (`-PdfiumPath`) et `entropia-agent-connector.exe` (`-ConnectorPath`) pour réempaqueter le MSIX de base capturé (`apps/desktop/src-tauri/msix/`), en appliquant l’identité `CONICET.EntropIALite` et la version correspondante. Le `.msix` non signé (le Microsoft Store le signe à la publication) reste un artefact Actions destiné au Partner Center, et non un asset public du release.

**Pro — MSIX pour le Microsoft Store (script local, sans CI).** `apps/desktop/src-tauri/scripts/build-pro-store-msix.ps1` produit un `.msix` non signé à partir du MSI de release (manifeste généré de zéro, sans base capturée) ; l’identité Partner Center est passée en paramètre et le Microsoft Store signe le paquet à la publication. Détails dans [`apps/desktop/src-tauri/msix/README.md`](./apps/desktop/src-tauri/msix/README.md) (en anglais).

**Lite — macOS et Linux.** Le job `lite-unix` de **Release** appelle **Lite preview** (`lite-preview.yml`), qui construit le `.dmg` universel et le `.deb` et vérifie que l’application démarre correctement sous Ubuntu 22.04, Ubuntu 24.04 et macOS (arm64 et Intel). Le job `attach-lite-unix` ne joint ces installateurs que si tous les tests de démarrage réussissent. Le `.dmg` porte une signature ad hoc sans notarisation. **Lite preview** peut aussi être lancé à la main pour obtenir des installateurs de test sans publier de release.

- Pour tester **uniquement** le MSIX de Lite sans compiler Pro : lancer le workflow **Release** avec `lite_only=true` (`gh workflow run release.yml -f lite_only=true`).
- Le MSIX de base n’est recapturé (VM Hyper-V, opération manuelle) que si la structure du paquet change (assets ou capacités) ; les releases habituels se contentent de remplacer l’exécutable et de mettre à jour la version.

## Documentation utile

Les documents ci-dessous sont en espagnol, la langue de référence du dépôt ; plusieurs ont une édition anglaise avec le suffixe `*.en.md`.

| Catégorie | Document | Contenu |
| --- | --- | --- |
| **Index et utilisation** | [Index de la documentation](./DOCUMENTACION.md) | Carte complète de toute la documentation en espagnol du dépôt. |
| | [Manuel d’utilisation](./Manual-de-Uso.md) | Accès au manuel publié et aux sources canoniques du manuel et de la FAQ. |
| **Architecture et développement** | [Architecture](./ARQUITECTURA.md) | Structure du monorepo, variantes Pro/Lite, sous-systèmes et flux de données. |
| | [Guide de contribution](./CONTRIBUTING.md) | Configuration locale, profil de développement (`ENTROPIA_DEV_PROFILE`), validation et méthode de travail. |
| | [Guide de design](./docs/GUIA_DISENO.md) | Tokens visuels, thèmes, typographie et conventions d’interface. |
| **Intégrations et runtime** | [Assistants externes (MCP)](./integrations/agents/README.es.md) | Connexion d’assistants MCP, outils disponibles, transport local et approbations. |
| | [Ressources de bureau](./apps/desktop/src-tauri/resources/README.md) | Inventaire des ressources empaquetées et modèle du `runtime-pack` fixture. |
| | [Maintenance du runtime-pack](./apps/desktop/src-tauri/resources/runtime-pack/MAINTENANCE.md) | Assemblage, tests smoke, bootstrap signé et mise à jour des payloads. |
| **Base de données** | [SQLite](./SQLite.md) | Schéma, migrations, tables de synchronisation et inspection de la base locale. |
| | [Diagnostic de la base de données](./DATABASE_DEBUGGING.md) | Requêtes opérationnelles pour déboguer la persistance et la synchronisation. |
| **Sécurité, confidentialité et licences** | [Signature du code](./CODE_SIGNING.md) | Politique de signature, canaux de distribution et chaîne d’approvisionnement des releases. |
| | [Confidentialité](./PRIVACY.md) | Données locales, activité réseau, synchronisation et contrôles de l’utilisateur. |
| | [Avis de tiers](./THIRD_PARTY_NOTICES.md) | Dépendances compilées, modèles d’IA, payloads du runtime et politique de licences. |
| | [Licence](./LICENSE) | Licence MIT du projet. |

---

<p align="center">
  <a href="https://github.com/Gentleman-Programming/gentle-ai">
    <img
      src="https://raw.githubusercontent.com/Gentleman-Programming/gentle-ai/main/docs/assets/brand/built-with-gentle-ai.png"
      alt="Built with Gentle-AI"
      width="25%"
    >
  </a>
</p>

---

**IA locale dans Pro. API distantes et OCRL local dans Lite.**

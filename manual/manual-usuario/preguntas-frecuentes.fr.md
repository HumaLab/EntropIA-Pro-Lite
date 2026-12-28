# Questions fréquentes de l’aide intégrée

Réponses déterministes que l’aide donne sur cet ordinateur, sans consulter OpenRouter (S10).
Chaque réponse est tirée du manuel de l’utilisateur, avec les mêmes noms de boutons et de menus.

## Premiers pas

### Comment créer ma première collection ?
Variantes: créer une collection; nouvelle collection; créer ma collection
Source: Capítulo 1. Inicio rápido › 1.3. Crear o seleccionar una colección

1. Dans **Collections**, cliquez sur le bouton **Nouvelle collection** (ou sur le bouton en forme de dossier avec un signe plus de l’explorateur latéral).
2. Saisissez un **Nom de la collection**, par exemple `Presse locale, 1930–1940`. La **Description (facultatif)** peut rester vide.
3. Cliquez sur **Créer la collection** et vérifiez que la nouvelle carte apparaît ; cliquez sur son nom pour l’ouvrir.

### Comment importer un PDF ?
Variantes: importer un pdf; ajouter un pdf; téléverser un pdf; ajouter des fichiers à la collection
Source: Capítulo 4. Crear y organizar una colección de documentos › 4.2. Importar archivos

1. Dans la collection, cliquez sur **Importer un document** ou faites glisser les fichiers depuis le gestionnaire de fichiers du système sur la collection.
2. Choisissez un ou plusieurs PDF, images ou fichiers audio pris en charge, puis confirmez.
3. Attendez la fin : **Résumé de l’importation** indique combien ont été importés, ignorés ou ont échoué.
4. L’importation n’exécute pas l’OCR et ne transcrit pas l’audio (elle enregistre seulement automatiquement le **texte natif** des PDF numériques) : pour les pages numérisées, les images ou l’audio, continuez avec **Texte**.

### Comment ouvrir un document ?
Variantes: ouvrir un document; voir un document; afficher un document; consulter un document
Source: Capítulo 5. Trabajar con documentos, páginas y archivos › 5.1. Abrir y recorrer un documento

1. Dans la collection, sélectionnez la carte du document.
2. Déplacez-vous avec **Page précédente** et **Page suivante**, ou depuis l’explorateur latéral.
3. Zoomez ou dézoomez avec les commandes de zoom de la visionneuse. Si toute l’interface paraît petite, réglez **Paramètres → Apparence → Zoom**.

### Comment obtenir le texte d’un PDF numérisé ?
Variantes: texte d’un pdf numérisé; lire un pdf scanné; extraire le texte d’un scan; pdf numérisé sans texte
Source: Capítulo 18. Ejemplos paso a paso › 18.1. Tengo un PDF escaneado y quiero buscar su contenido

1. Ouvrez le PDF, choisissez la page et ouvrez **Texte** dans le panneau de droite.
2. Cliquez sur **OCRL** ou **OCRH** (ou sur **Toutes les pages** pour traiter toutes les pages en attente du PDF). **OCRL** tourne sur votre ordinateur, gratuitement et sans clé : dans Pro, il est fourni avec la base d’IA de Pro ; dans Lite, son paquet se télécharge une seule fois (67 MiB). Dans Lite, **OCRH** nécessite une connexion et **GLM-OCR** configuré et actif dans **Paramètres → API distantes** ; dans Pro, il peut être local selon **Paramètres → Moteurs** et **Modèles locaux**.
3. Comparez le texte avec l’image et corrigez les noms ou les chiffres. S’il manque un paragraphe entier, corrigez ce bloc dans **Mise en page** au lieu de le saisir à la main.
4. Recherchez un mot ; s’il n’apparaît pas, utilisez **Analyse → INDEX** et relancez la recherche.

### Comment faire l’OCR d’un document ?
Variantes: reconnaître le texte; extraire le texte d’une image; reconnaissance de texte
Source: Capítulo 6. Obtener texto de documentos › 6.1. OCR de PDF o imagen

1. Sélectionnez un PDF ou une image compatible et ouvrez **Texte** dans le panneau de droite.
2. Cliquez sur **OCRL**, qui lit sur votre ordinateur, ou sur **OCRH** ; pour un PDF de plusieurs pages, vous pouvez aussi utiliser **Toutes les pages**. Dans Lite, **OCRH** nécessite **GLM-OCR** dans **Paramètres → API distantes** ; dans Pro, le moteur choisi dans **Paramètres → Moteurs** et téléchargé dans **Modèles locaux**.
3. Relisez le résultat en regard de la page d’origine et corrigez à la main les erreurs qui comptent.
4. Convertissez en PNG ou JPG les images WebP, TIFF ou TIF avant de les reconnaître avec GLM-OCR : ce fournisseur n’accepte pas ces formats.

### Comment transcrire un fichier audio ?
Variantes: transcrire un audio; convertir l’audio en texte; stt; transcription audio
Source: Capítulo 6. Obtener texto de documentos › 6.3. Transcribir audio

1. Ouvrez l’audio, vérifiez qu’il peut être lu et écoutez un extrait.
2. Dans le panneau **Texte**, choisissez **STT** et attendez la transcription. L’importation ou la lecture ne la lance pas.
3. Relisez le texte en écoutant l’audio et corrigez les noms, les dates et les tours de parole.
4. Pour la conserver hors d’EntropIA, copiez le champ modifiable dans un fichier à vous : l’audio n’a pas de menu **Télécharger**.

### Comment supprimer une image ?
Variantes: supprimer une image; effacer une page; supprimer la page active; retirer une page
Source: Capítulo 5. Trabajar con documentos, páginas y archivos › 5.6. Eliminar un documento o una página

1. Pour retirer seulement la page ou le fichier ouvert, utilisez **Supprimer la page active** à côté du chemin de cet onglet.
2. Pour retirer le document entier avec ses fichiers et ses données, utilisez la corbeille de sa carte.
3. Vérifiez le nom et la confirmation : il n’y a pas d’annulation ; seule une sauvegarde antérieure permet de le récupérer.

### Comment saisir ma clé OpenRouter ?
Variantes: clé openrouter; api key openrouter; configurer openrouter; ajouter la clé openrouter
Source: Capítulo 16. Configuración y herramientas generales › 16.1. Configurar proveedores

1. Ouvrez **Paramètres → API distantes**, cherchez **OpenRouter** et vérifiez que **Utiliser cette API** est activé.
2. Collez la clé dans **Clé d’API** et cliquez sur **Tester la connexion**.
3. Une fois le test réussi, cliquez sur **Enregistrer les modifications** : tester n’enregistre pas la clé.
4. Gardez un **Modèle génératif** et un **Modèle d’embeddings** valides pour votre compte.

### Comment rechercher un mot dans mes documents ?
Variantes: rechercher un mot dans mes documents; trouver un mot; recherche dans les documents
Source: Capítulo 7. Buscar información › 7.1. Buscar una palabra o varios términos

1. Saisissez le terme dans la recherche de la barre supérieure ou dans **Recherche**.
2. Ouvrez le résultat et vérifiez l’extrait dans le document d’origine.
3. Si le texte tout juste reconnu n’apparaît pas, ouvrez **Analyse** dans ce document, cliquez sur **INDEX** et relancez la recherche.
4. Essayez une autre graphie ou une partie distinctive de la phrase si l’OCR a produit une variante.

### Comment exporter le texte d’un document ?
Variantes: exporter le texte; télécharger le texte; copier le texte extrait; enregistrer le texte
Source: Capítulo 6. Obtener texto de documentos › 6.4. Comprobar, copiar y descargar

1. Ouvrez la page et dépliez **Texte extrait** au-dessus de la visionneuse (images et PDF avec OCR).
2. Utilisez **Copier** ou **Télécharger → Markdown / PDF / Word (.docx)**.
3. La transcription d’un audio n’a pas ce menu : copiez manuellement son champ modifiable.
4. Pour tout conserver (base et fichiers), utilisez les sauvegardes : les téléchargements isolés ne permettent pas de restaurer EntropIA.

## Questions fréquentes

### J’ai importé un document mais je ne vois aucun texte, que faire ?
Variantes: pas de texte après l’importation; importé sans texte; texte vide après l’importation; aucun texte visible
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. C’est normal : l’importation n’exécute pas l’OCR et ne transcrit rien automatiquement (elle enregistre seulement le **texte natif** des PDF numériques) ; les pages numérisées et les images restent sans texte tant que vous ne les reconnaissez pas.
2. Ouvrez **Texte** et utilisez **OCRL** ou **OCRH** pour une image ou un PDF compatible, ou **STT** pour convertir l’audio en texte.
3. Si le texte existe déjà et que vous ne le trouvez pas, préparez-le avec **Analyse → INDEX**.

### La reconnaissance confond des lettres et des mots, comment corriger ?
Variantes: erreurs de reconnaissance; lettres mal reconnues; corriger des mots mal lus; ocr avec des erreurs
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Comparez le résultat avec l’image et corrigez ce qu’il faut à la main dans **Texte extrait**.
2. Pour les photos, utilisez PNG ou JPG et vérifiez que l’image n’est ni floue, ni inclinée, ni sombre.
3. S’il manque un paragraphe entier ou la fin d’un bloc, corrigez ce bloc dans **Mise en page** au lieu de relancer l’OCR.

### OCRH n’est pas disponible ou renvoie une erreur, que vérifier ?
Variantes: ocrh ne fonctionne pas; ocrh renvoie une erreur; erreur de reconnaissance distante; ocrh indisponible
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Dans Lite, OCRH nécessite Internet (**OCRL** non) : vérifiez la connexion, ouvrez **Paramètres → API distantes → GLM-OCR**, vérifiez que **Utiliser cette API** est activé, testez la connexion et cliquez sur **Enregistrer les modifications**.
2. Dans Pro, vérifiez le **Mode OCRH** dans **Paramètres → Moteurs**, contrôlez les modèles et `llama-server` dans **Modèles locaux** et l’état de l’environnement dans **Dépendances d’IA** (ou utilisez **OCRL** si vous n’avez pas de GPU compatible).
3. Convertissez en PNG ou JPG les images WebP, TIFF ou TIF avant de les reconnaître avec GLM-OCR.

### OpenRouter n’a plus de crédit ou ne répond pas, que faire ?
Variantes: plus de crédit openrouter; openrouter ne répond pas; erreur de crédit; openrouter sans crédit
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Vérifiez votre compte OpenRouter et contrôlez que **Utiliser cette API** est activé dans **Paramètres → API distantes → OpenRouter** : la clé ne garantit ni le crédit ni la disponibilité de chaque modèle.
2. Si vous avez configuré le secours **Vercel AI Gateway**, la correction, les résumés, les entités, les triplets, les schémas et le Chat passent par Vercel ; Enquêter, l’Agent d’écriture et les embeddings, non. Dans Pro, vous pouvez aussi passer le **Mode LLM** sur **Local** dans **Paramètres → Moteurs** pour utiliser Gemma sur votre ordinateur sans crédit OpenRouter.
3. Réessayez une fois le problème résolu.

### La première transcription avec AssemblyAI échoue, que vérifier ?
Variantes: la transcription a échoué; erreur 401 assemblyai; enregistrer les modifications assemblyai; assemblyai ne fonctionne pas
Source: Capítulo 16. Configuración y herramientas generales › 16.1. Configurar proveedores

1. Ouvrez **Paramètres → API distantes → AssemblyAI**, vérifiez que **Utiliser cette API** est activé et que la clé est la bonne.
2. Cliquez sur **Tester la connexion** puis sur **Enregistrer les modifications** : tester n’enregistre pas la clé, et sans enregistrement la transcription échoue.
3. Relancez la transcription avec **STT** dans **Texte**.

### Les PDF ne s’ouvrent pas sur mon Mac, que faire ?
Variantes: pdf ne s’ouvre pas sur mac; ancien macos pdf; safari pdf ne s’ouvre pas; pdf mac ne s’affiche pas
Source: Capítulo 2. Introducción a EntropIA Pro y Lite › 2.1. Qué necesitás para cada tarea

1. La visionneuse PDF nécessite Safari 16.4, fourni avec **macOS 13.3 Ventura ou ultérieur** : mettez le système à jour.
2. Sur les versions antérieures, les PDF ne s’ouvrent pas ; ce n’est pas un problème de vos fichiers.
3. Après la mise à jour, rouvrez le document.

### Un document n’apparaît pas, comment le retrouver ?
Variantes: document perdu; document introuvable; retrouver un document; le document n’apparaît pas
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Ouvrez la bonne collection et effacez les filtres.
2. Cherchez par nom dans **Rechercher des documents...** ou utilisez la recherche supérieure.
3. Si vous l’avez supprimé, seule une sauvegarde antérieure permet de le récupérer.

### Une recherche ne donne aucun résultat, que faire ?
Variantes: recherche sans résultat; mot sans résultat; indexer le texte; aucun résultat de recherche
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Vérifiez que la bonne page contient du texte reconnu.
2. Dans **Analyse**, cliquez sur **INDEX** et essayez un mot plus court ou écrit autrement.
3. Vérifiez que vous cherchez dans la bonne collection.

### Pages similaires n’affiche aucun résultat, que manque-t-il ?
Variantes: pages similaires vide; pourquoi les pages similaires n’apparaissent pas; aucune page similaire; pages similaires sans résultat
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Vérifiez que la page ou le fichier contient du texte et que **EMBED** est terminé dans **Analyse**.
2. Dans Lite, vérifiez la clé et que **Utiliser cette API** est activé dans **Paramètres → API distantes → OpenRouter** ; dans Pro, vous pouvez utiliser **ONNX local** (BGE-M3) depuis **Paramètres → Moteurs** (en vérifiant le téléchargement dans **Modèles locaux**) ou le mode distant d’OpenRouter.
3. Préparez aussi les autres documents que vous voulez comparer : une seule page avec des embeddings ne suffit pas.

### Mon lot est en pause, comment le reprendre ?
Variantes: lot en pause; reprendre un lot; lot arrêté; relancer un lot
Source: Capítulo 14. Procesamiento por lotes › Capítulo 14. Procesamiento por lotes

1. Ouvrez **Laboratoire → Lots** et entrez dans **Lots actifs et récupérés → Voir le détail**.
2. Vérifiez les éléments en attente, interrompus et en échec avant de continuer.
3. Utilisez **Reprendre** quand l’état le permet ; à la réouverture de l’application, l’avis de récupération propose **Laisser en pause** ou **Reprendre**.

### Comment sauvegarder tout mon travail ?
Variantes: sauvegarde; sauvegarder entropia; backup; faire une sauvegarde
Source: Capítulo 17. Exportar, descargar y respaldar › 17.3. Copias de seguridad

1. Ouvrez **Paramètres → Sauvegardes** et, dans **Dossier de sauvegarde**, cliquez sur **Choisir un dossier** (idéalement sur un autre disque).
2. Choisissez la **Sauvegarde automatique** et combien en garder dans **Sauvegardes à conserver**.
3. Cliquez sur **Sauvegarder maintenant** ; à la fin s’affiche **Sauvegarde enregistrée dans** avec le chemin.
4. Il n’y a pas de bouton pour restaurer : on recopie à la main, EntropIA fermé.

### Comment connecter Zotero à EntropIA ?
Variantes: connecter zotero; connexion zotero; lier zotero; associer zotero
Source: Capítulo 12. Zotero y Biblioteca › 12.1. Conectar Zotero

1. Ouvrez Zotero et activez **Autoriser d’autres applications de cet ordinateur à communiquer avec Zotero** dans **Édition → Paramètres → Avancé**.
2. Dans EntropIA, créez ou ouvrez un manuscrit dans **Écriture**, affichez le panneau de recherche et choisissez **Zotero**.
3. Quand Zotero répond, l’onglet affiche les références et active **Actualiser**.

### Zotero n’apparaît pas dans Écriture, que vérifier ?
Variantes: zotero n’apparaît pas; écriture sans zotero; autoriser la communication zotero; zotero introuvable
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Ouvrez Zotero et activez **Autoriser d’autres applications de cet ordinateur à communiquer avec Zotero** dans **Édition → Paramètres → Avancé**.
2. Revenez à **Écriture → Zotero** et utilisez **Actualiser** si c’est disponible.
3. Si vous avez ouvert Zotero après coup, changez d’onglet du panneau puis revenez à **Zotero** pour vérifier la connexion.

### Mes annotations n’arrivent pas dans Zotero, que manque-t-il ?
Variantes: les annotations ne se synchronisent pas; permission d’écriture zotero; vérifier la clé zotero; annotations absentes de zotero
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Lisez l’avis du panneau **Annotations**.
2. Il faut une clé de la Web API avec permission d’écriture sur la bibliothèque personnelle : vérifiez-la dans **Paramètres → API distantes → Zotero → Vérifier la clé**, pour le même compte que celui ouvert dans Zotero. On ne peut pas annoter dans les groupes.
3. Hors ligne, elles restent **En attente** ; cliquez sur **Synchroniser avec Zotero** quand la connexion revient.

### Je me suis inscrit dans le cloud mais rien ne se synchronise, que faire ?
Variantes: l’inscription ne synchronise pas; se connecter à la synchronisation; impossible de synchroniser; la synchronisation ne marche pas
Source: Capítulo 15. Sincronización y nube › 15.1. Iniciar sesión y sincronizar

1. Après **Créer un compte**, cliquez sur **Se connecter** : l’inscription ne lance pas la synchronisation.
2. Utilisez **Synchroniser maintenant** ou activez la **Synchronisation automatique** avec un intervalle en minutes.
3. Vérifiez l’indicateur en bas, la connexion et la session dans **Paramètres → Synchronisation** ; ne supprimez pas de données pour tester.
4. S’il manque les collections ou les photos, choisissez **Tout** sous **Que voulez-vous synchroniser ?** et confirmez, en étant connecté à Internet ; vos autres ordinateurs l’adoptent à leur prochaine synchronisation. L’option par défaut, **Écrits uniquement**, ne synchronise que les documents d’Écriture.
5. Si vous manquez d’espace dans le cloud, avec **Écrits uniquement** utilisez **Libérer de l’espace dans le cloud** : cela retire les collections, les photos et les fichiers du cloud, pas de vos ordinateurs. Si vous choisissez ensuite **Tout**, ils sont renvoyés.

### Internet Archive indique restreint ou le téléchargement s’est interrompu, que faire ?
Variantes: archive restreint; téléchargement interrompu archive; reprendre l’import archive; internet archive bloqué
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. S’il indique **restreint**, **chiffré** ou **privé**, Internet Archive ne permet pas de le télécharger : cherchez une autre édition ou un dérivé disponible.
2. S’il s’est interrompu, rouvrez la boîte de dialogue d’Internet Archive et utilisez **Imports en cours → Reprendre l’import** (ou **Poursuivre la file** si vous importiez toute une recherche par lots).
3. L’importation n’exécute pas l’OCR : utilisez ensuite **OCRL**, **OCRH** ou un lot.

### Je ne trouve pas Télécharger dans une transcription, comment l’enregistrer ?
Variantes: télécharger la transcription; enregistrer la transcription; copier la transcription; sauvegarder une transcription
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Ce menu n’existe que pour l’OCR des images et des PDF, dans **Texte extrait** au-dessus de la visionneuse.
2. Sélectionnez et copiez manuellement le texte du champ modifiable de la transcription dans un fichier à vous.
3. Conservez aussi l’audio d’origine.

### OCRC a modifié mon texte sans demander, comment revenir en arrière ?
Variantes: restaurer le texte d’origine; correction automatique; annuler la correction; revenir au texte original
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. C’est le fonctionnement prévu : **OCRC** applique la correction à la fin, sans demander de validation.
2. Dans **Texte extrait** au-dessus de la visionneuse, utilisez **Restaurer l’OCR d’origine** pour revenir au texte précédent.
3. Si vous avez modifié le texte à la main après la correction, conservez à part ce que vous voulez garder.

### Enregistrer les modifications échoue après avoir collé une clé, que vérifier ?
Variantes: la clé ne s’enregistre pas; erreur à l’enregistrement de la clé; validation des prompts; impossible d’enregistrer la clé
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Lisez le message et l’onglet indiqué : **Prompts**, **Paramètres du modèle**, **Paramètres RAG**, **Agent** et **Aide** sont aussi validés.
2. Si l’enregistrement vous amène à un autre onglet, corrigez le paramètre indiqué.
3. Réessayez après la correction.

### Analyser la sélection est désactivé dans Lots, que manque-t-il ?
Variantes: analyser la sélection bloqué; bouton de lot désactivé; clé manquante pour le lot; impossible de lancer le lot
Source: Capítulo 19. ¿Qué hago si…? › Capítulo 19. ¿Qué hago si…?

1. Choisissez au moins une collection et une opération.
2. Dans Lite, si vous avez coché **Embeddings**, **Entités**, **Triplets**, **Correction de l’OCR**, **Résumés** ou un schéma personnalisé, enregistrez d’abord la clé et activez **Utiliser cette API** dans **Paramètres → API distantes → OpenRouter**. Dans Pro, **Embeddings**, **Entités**, **Triplets** et **Résumés** peuvent s’exécuter en local selon **Paramètres → Moteurs** (OpenRouter n’est exigé que pour les opérations en mode distant et pour la **Correction de l’OCR** par lots).
3. Vérifiez aussi qu’il y a du texte : sans texte, ces opérations attendent l’OCR.

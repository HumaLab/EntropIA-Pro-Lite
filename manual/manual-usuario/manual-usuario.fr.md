# EntropIA Pro et Lite

## Manuel de l’utilisateur

**Version d’EntropIA :** 1.9.1 · **Mise à jour :** novembre 2026 · **Español:** [Manual de usuario](manual-usuario.md) · **English:** [User manual](manual-usuario.en.md)

Pour vérifier la version et la variante installées, regardez la barre inférieure : le nom de l’application indique **EntropIA Pro** ou **EntropIA Lite**.

**Public visé :** chercheurs, enseignants, étudiants et toute personne qui travaille avec des documents, des images, des PDF, de l’audio et des archives de recherche.

![Capture d’écran d’EntropIA Lite : une collection de sources avec ses documents et le panneau d’analyse textuelle.](images/EntropIA-Coleccion.webp)

Ce manuel accompagne le parcours complet : **préparer l’espace de travail → réunir des sources → obtenir et relire le texte → rechercher et analyser → enquêter → écrire avec des citations → exporter et sauvegarder**. Il n’est pas nécessaire de configurer toutes les fonctions pour commencer.

**Un seul manuel pour les deux variantes.** EntropIA est distribué en version **Lite** (l’IA passe par des services sur Internet, sauf la reconnaissance de texte avec OCRL, qui tourne sur votre ordinateur) et en version **Pro** (des moteurs d’IA qui tournent sur votre ordinateur, avec en option les mêmes services distants). Les écrans, les boutons et les parcours sont identiques ; ce qui change, c’est *qui effectue* la reconnaissance de texte, la transcription et les tâches d’IA. Ce manuel décrit la base commune et signale les différences dans des encadrés **Dans Pro** ou **Dans Lite**. Le résumé complet se trouve dans [Lite et Pro : ce qui change](#lite-y-pro).

> **Comment lire les images.** Les captures d’écran montrent EntropIA Lite avec un corpus d’exemple ; vos titres, décomptes et résultats seront différents, et dans Pro certains écrans comportent en plus les commandes des moteurs locaux. Les recadrages sont identifiés comme « Détail » et conservent l’interface d’origine. Les diagrammes expliquent des processus ; ils ne représentent pas des écrans. La plupart des captures correspondent à la version 1.3.0. Celles du Chat, d’Enquêter et de son rapport, du Navigateur et du détail de Zotero proviennent de la 1.1.1, car elles montrent des réponses d’IA, des pages web ou une bibliothèque Zotero qu’il est impossible de reproduire avec le corpus d’exemple ; ces écrans n’ont pas changé de façon visible. Les nouveautés de la 1.4.0 à la 1.9.1 (la correction des blocs de la mise en page, l’historique des traitements, les versions d’images, les alias d’entités, l’onglet **Phrases**, le chat d’aide, les onglets **Moteurs** et **Modèles locaux** dans Pro, entre autres) sont décrites sans capture. Dans l’édition web, cliquez sur n’importe quelle image pour l’ouvrir en taille réelle dans un autre onglet.

### Choisissez votre parcours

| Je veux… | Commencer par… |
|---|---|
| Utiliser EntropIA pour la première fois | [Démarrage rapide](#capitulo-1-inicio-rapido). |
| Demander à l’application comment faire quelque chose ou que faire quand quelque chose échoue | [Chat d’aide](#ayuda-en-la-app). |
| Savoir si Lite ou Pro me convient, ou ce qui change dans la mienne | [Lite et Pro : ce qui change](#lite-y-pro). |
| Configurer l’OCR, l’audio ou l’assistance par IA | [Fournisseurs et configuration](#capitulo-16-configuracion-y-herramientas-generales) ; dans Pro, aussi les [moteurs locaux](#motores-locales-pro). |
| Organiser une archive et en extraire le texte | [Collections](#capitulo-4-crear-y-organizar-un-corpus) et [OCR / transcription](#capitulo-6-obtener-texto-de-documentos). |
| Importer des livres ou des documents depuis Internet Archive | [Importer depuis Internet Archive](#internet-archive). |
| Naviguer sur le web et enregistrer des pages ou des PDF comme sources | [Navigateur](#navegador). |
| Trouver des preuves et comparer des sources | [Recherches](#capitulo-7-buscar-informacion), [analyse](#capitulo-8-analizar-documentos-y-colecciones) et [Enquête](#capitulo-10-investigacion). |
| Rédiger avec des notes et une bibliographie | [Écriture](#capitulo-11-escritura) et [Zotero et Bibliothèque](#capitulo-12-zotero). |
| Rechercher dans ma bibliothèque Zotero | [Bibliothèque](#biblioteca). |
| Surligner et commenter les PDF de Zotero | [Annoter les PDF de la Bibliothèque](#anotaciones-zotero). |
| Récupérer un paragraphe que l’OCR a coupé ou n’a pas détecté | [Corriger un bloc de la mise en page](#corregir-cajas). |
| Voir quels traitements un document a subis, avec quel outil et quel modèle | [Historique des traitements](#historial-de-procesos). |
| Permettre à Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou à un autre assistant MCP de consulter mon archive | [Assistants externes (MCP)](#asistentes-externos). |
| Unifier les différentes graphies d’un même nom | [Alias d’entités](#alias-de-entidades). |
| Voir avec quels mots un terme apparaît dans une collection | [Phrases et mots associés](#frases). |
| Revenir à une autre version d’une image que j’ai modifiée | [Versions d’une image](#versiones-de-imagen). |
| Conserver ou partager des résultats | [Exporter et télécharger](#capitulo-17-exportar-y-descargar). |
| Faire une sauvegarde de tout | [Sauvegardes](#copias-de-seguridad). |
| Résoudre un problème | [Que faire si… ?](#capitulo-19-que-hago-si). |

## Sommaire

- [1. Démarrage rapide](#capitulo-1-inicio-rapido)
- [2. Présentation d’EntropIA Pro et Lite](#capitulo-2-introduccion-a-entropia-lite)
- [3. Notions de base](#capitulo-3-conceptos-basicos)
- [4. Créer et organiser une collection de documents](#capitulo-4-crear-y-organizar-un-corpus)
- [5. Travailler avec des documents, des pages et des fichiers](#capitulo-5-trabajar-con-documentos-y-assets)
- [6. Obtenir le texte des documents](#capitulo-6-obtener-texto-de-documentos)
- [7. Rechercher des informations](#capitulo-7-buscar-informacion)
- [8. Analyser des documents et des collections](#capitulo-8-analizar-documentos-y-colecciones)
- [9. Notes et thèmes](#capitulo-9-notas-y-topicos)
- [10. Enquête](#capitulo-10-investigacion)
- [11. Écriture](#capitulo-11-escritura)
- [12. Zotero et Bibliothèque](#capitulo-12-zotero)
- [13. Chat, aide et agents d’EntropIA](#capitulo-13-chat-y-agentes-de-entropia)
- [14. Traitement par lots](#capitulo-14-procesamiento-por-lotes)
- [15. Synchronisation et cloud](#capitulo-15-sincronizacion-y-nube)
- [16. Configuration et outils généraux](#capitulo-16-configuracion-y-herramientas-generales)
- [17. Exporter, télécharger et sauvegarder](#capitulo-17-exportar-y-descargar)
- [18. Exemples pas à pas](#capitulo-18-ejemplos-paso-a-paso)
- [19. Que faire si… ?](#capitulo-19-que-hago-si)
- [20. Conseils et bonnes pratiques](#capitulo-20-consejos-y-buenas-practicas)
- [21. Glossaire](#capitulo-21-glosario)
- [Annexe A. Algorithmes de recherche](#anexo-a-algoritmos-de-busqueda)

---

<a id="capitulo-1-inicio-rapido"></a>
## Chapitre 1. Démarrage rapide

Si c’est la première fois que vous utilisez EntropIA, commencez ici. Dans ce parcours, vous allez créer une collection, importer un document, obtenir son texte et trouver un mot dans le matériel. Si vous êtes bloqué à une étape, cliquez sur la bulle d’[aide](#ayuda-en-la-app) de la barre inférieure et posez la question à l’application.

### 1.1. Ce que nous allons faire

![Parcours rapide : collection, importation, ouverture, texte et recherche.](images/01-inicio-rapido-flujo.svg)

Choisissez un PDF numérisé ou une image **PNG ou JPG** que vous pouvez utiliser comme exemple. S’il contient des informations privées, choisissez un autre fichier pour l’essai : dans Lite, quand vous demandez la reconnaissance avec **OCRH**, EntropIA envoie la page ou l’image au service GLM-OCR par Internet.

**Avant de commencer :**

- **Dans Lite**, pour reconnaître le texte des images ou des PDF avec **OCRH**, il vous faut une connexion Internet et une clé d’accès GLM-OCR. Si elle est déjà configurée, passez à l’étape 1. Sinon, ouvrez **Paramètres → API distantes → GLM-OCR**, collez la clé, cliquez sur **Tester la connexion** puis sur **Enregistrer les modifications**. La clé s’obtient dans le compte du fournisseur ; EntropIA ne crée pas ce compte à votre place. Si vous n’avez pas de clé, utilisez **OCRL** : il lit sur votre ordinateur, gratuitement, après avoir téléchargé une seule fois son paquet (67 MiB).
- **Dans Pro**, la première fois que vous ouvrez l’application, sa base d’IA locale se télécharge automatiquement (un avis affiche la progression et permet de mettre en pause ou de réessayer), puis les dépendances s’installent. Une fois terminé, vous pouvez reconnaître du texte sur votre ordinateur avec **OCRL**, fourni avec la base d’IA de Pro, ou avec **OCRH** selon le mode choisi dans **Paramètres → Moteurs**. Aucune clé n’est nécessaire pour le parcours de ce chapitre.

Plus de détails dans [Configuration](#capitulo-16-configuracion-y-herramientas-generales) et, pour Pro, dans [Moteurs locaux](#motores-locales-pro).

### 1.2. Découvrir l’écran principal

![Détail de l’Accueil, recadré à partir de la capture de la vue partagée : Continuer, État du corpus, Accès rapide et Activité récente.](images/EntropIA-Inicio-detalle.webp)

En ouvrant EntropIA, vous arrivez sur **Accueil → Espace de travail**, et non directement sur la liste des collections. De là, vous pouvez :

- **Importer :** ouvrir **Importer des sources**, choisir une collection de destination ou en créer une, puis sélectionner des fichiers. Depuis la même boîte de dialogue, **Depuis Internet Archive** récupère des PDF publics d’archive.org (voir [4.3](#internet-archive)).
- **Interroger :** commencer une nouvelle conversation dans le Chat pour consulter le corpus. Cela ne restaure ni des fichiers ni des sauvegardes.
- **Écrire :** créer un manuscrit ou reprendre celui qui est encore vide et sans titre.
- **Continuer → Reprendre :** revenir à des travaux récents.
- **État du corpus :** consulter le nombre de collections et de documents, ainsi que l’avancement de l’OCR, de la STT, du texte et des embeddings. Les pourcentages indiquent le traitement, pas l’exactitude ni la couverture complète d’un sujet. Si la configuration des embeddings a changé alors que des tâches étaient en attente, l’avis **N embeddings en pause : la configuration a changé** s’affiche avec le bouton **Reprendre** pour continuer avec la configuration actuelle.
- **Accès rapide :** entrer dans **Collections**, **Chat**, **Enquête** ou **Écriture**. **Bibliothèque** s’ouvre depuis la barre supérieure.
- **Activité récente :** ouvrir les documents modifiés récemment. Si un lot est actif, son indicateur permet d’aller à **Voir le lot**.

Dans un espace vide, **Premiers pas avec EntropIA** propose **Importer**, **Créer une collection** ou **Essayer avec des documents d’exemple**. Pour vous repérer dans les autres écrans, identifiez ces zones :

1. **Barre supérieure :** onglets de travail, **Ouvrir un nouvel onglet**, recherche générale et accès à **Accueil**, **Collections**, **Bibliothèque**, **Navigateur**, **Chat de recherche**, **Agent d’enquête**, **Laboratoire**, **Écriture**, **Vue partagée**, **Base de données** et **Paramètres**. Les boutons qui n’ont qu’une icône affichent leur nom au survol du curseur. Le thème, la langue et le zoom de l’interface se règlent dans **Paramètres → Apparence**.
2. **Explorateur :** les collections et, à l’intérieur, les documents et les pages ou fichiers. En écran unique, il se trouve à gauche. En vue partagée, il s’ouvre par-dessus le panneau actif.
3. **Zone de travail :** ce qu’affiche l’onglet actif. Il peut s’agir de l’Accueil, d’une collection, d’un document ou d’un autre outil.
4. **Panneaux :** des outils qui changent selon la vue. Dans un document apparaissent **Notes**, **Texte**, **Analyse**, **Carte**, **Recherche**, **Mise en page** (structure de la page) et **Métadonnées** (données descriptives du fichier).
5. **Barre inférieure :** version et, le cas échéant, états de la synchronisation, des lots et des notifications. Au centre se trouvent les liens vers GitHub et HLab et, juste au-dessus du logo GitHub, la **bulle d’aide** avec le logo d’EntropIA, qui ouvre le [chat d’aide](#ayuda-en-la-app).

À la fermeture d’EntropIA, **Optimisation de l’archive…** peut apparaître : l’application récupère de l’espace disque dans sa base de données. N’éteignez pas l’ordinateur ; la fenêtre se ferme d’elle-même à la fin. Si une autre tâche utilise la base à ce moment-là, l’optimisation est reportée à la fermeture suivante.

### 1.3. Créer ou sélectionner une collection

Une collection est l’espace où vous allez réunir les sources d’un même projet, sujet ou fonds documentaire.

![Capture d’écran de Collections : explorateur à gauche, filtre par nom, cartes et bouton de nouvelle collection avec un dossier et un signe plus.](images/EntropIA-Colecciones.webp)

1. Dans **Collections**, cliquez sur le bouton **Nouvelle collection**. Vous pouvez aussi utiliser le bouton en forme de dossier avec un signe plus de l’explorateur latéral.
2. Saisissez un nom dans **Nom de la collection**. Par exemple : `Prensa local, 1930–1940`.
3. Si vous le souhaitez, ajoutez une **Description (facultatif)**. Vous pouvez la laisser vide.
4. Cliquez sur **Créer la collection**.
5. Vérifiez que la nouvelle carte apparaît à l’écran. Cliquez sur son nom pour l’ouvrir.

Si une collection adaptée existe déjà, ouvrez-la au lieu d’en créer une autre.

**Vous voulez essayer avant de charger vos sources ?** La première fois que vous ouvrez EntropIA, l’application contient déjà trois collections d’exemple avec du matériel réel de Mar del Plata : des procès-verbaux manuscrits du Conseil délibérant (Concejo Deliberante) de 1891, des fiches de maisons et de chalets du catalogue du patrimoine de l’UNMDP et des pages du journal *La Capital* de 1965 sur le conflit du filet. Chaque document est fourni avec son texte et son analyse déjà faite — noms, lieux situés sur la carte, relations, notes et résumé —, ce qui vous permet de parcourir toutes les vues ou de lancer un lot sans rien dépenser. Les exemples restent uniquement sur cet ordinateur : ils ne se synchronisent pas avec votre compte. Quand vous n’en avez plus besoin, supprimez-les comme n’importe quelle collection ; ils ne réapparaissent pas d’eux-mêmes. Si l’espace est vide et que vous voulez les charger de nouveau, utilisez **Essayer avec des documents d’exemple** dans l’Accueil.

### 1.4. Importer le premier document

1. Dans la collection, cliquez sur le bouton **Importer un document**. Vous pouvez aussi faire glisser des fichiers depuis le gestionnaire de fichiers du système et les déposer sur la collection.
2. Dans le sélecteur de fichiers, choisissez un ou plusieurs PDF, images ou fichiers audio pris en charge, puis confirmez.
3. Attendez la fin de l’importation. La section **Résumé de l’importation** affiche la progression, puis indique combien de fichiers ont été importés, ignorés ou ont échoué.
4. Vérifiez la liste des documents ; le titre initial est basé sur le nom du fichier.
5. Sélectionnez un document dans la liste pour l’ouvrir.

Si vous importez correctement un seul fichier depuis une collection, il peut s’ouvrir directement. Avec plusieurs fichiers ou en cas d’incident, vérifiez la collection et le résumé. Il n’est pas nécessaire de l’importer à nouveau pour l’ouvrir.

L’importation **n’exécute pas** l’OCR et ne transcrit pas l’audio automatiquement. La seule exception concerne les PDF qui contiennent déjà un texte numérique lisible : ce texte est enregistré à l’importation comme **texte natif**, sans consulter aucun service. La liste complète des formats figure dans [Créer et organiser une collection de documents](#capitulo-4-crear-y-organizar-un-corpus).

**Autre possibilité depuis l’Accueil :** cliquez sur **Importer**, choisissez **Destination** ou **+ Nouvelle collection**, saisissez le nom le cas échéant et cliquez sur **Choisir des fichiers**. Pour récupérer des PDF d’archive.org, utilisez **Depuis Internet Archive** ([4.3](#internet-archive)). Pour importer un dossier entier, sous-dossiers compris, cliquez sur **Choisir un dossier** (ou faites glisser le dossier sur une collection ouverte) : les fichiers sont importés dans l’ordre des chemins, chaque sous-dossier devient un groupe distinct dans la collection et chaque document conserve son **Chemin dans le dossier** (par exemple `Fondo/Caja 2/f2.jpg`) dans les métadonnées techniques. Les fichiers cachés et les fichiers système (`Thumbs.db`, `desktop.ini`) sont ignorés ; un dossier de plus de 10 000 fichiers est refusé en entier. Si vous annulez le sélecteur de fichiers ou de dossier, la nouvelle collection n’est pas créée. Quand l’opération se termine sans incident, la collection s’ouvre ; s’il y a eu des doublons, des fichiers ignorés ou des erreurs, consultez le résumé et cliquez sur **Aller à la collection**. Pendant l’importation, attendez qu’elle se termine avant de fermer.

### 1.5. Ouvrir le document

1. Dans la collection, sélectionnez la carte du document.
2. Pour parcourir ses pages ou fichiers associés, utilisez **Page précédente** et **Page suivante** dans le panneau de la visionneuse ou l’explorateur latéral.
3. Pour les images et les PDF, utilisez les commandes de zoom de la visionneuse pour zoomer ou dézoomer. Si toute l’interface paraît petite, réglez **Paramètres → Apparence → Zoom** ; c’est un réglage différent du zoom de la page.
4. Dans le panneau de droite, sélectionnez l’onglet **Texte** pour travailler sur le texte associé à la page ouverte.

### 1.6. Obtenir le texte

S’il existe déjà un texte traité — par exemple le texte natif d’un PDF numérique —, choisissez **Texte extrait** pour le voir. Si la page est une numérisation ou une photo, elle n’a pas encore de texte : il faut le reconnaître.

1. Avec un PDF ou une image **PNG/JPG** ouvert, choisissez **Texte** dans le panneau de droite.
2. Cliquez sur **OCRH** pour reconnaître les mots visibles sur la page et attendez la fin. Il existe aussi **OCRL**, une reconnaissance plus rapide qui tourne sur votre ordinateur, dans Lite et dans Pro, et fonctionne hors ligne : dans Lite, la première fois, il demande avant de télécharger son paquet (67 MiB) ; dans Pro, il est fourni avec la base d’IA de Pro. Dans Pro, si votre ordinateur n’a pas de GPU capable de faire tourner GLM-OCR (NVIDIA, ou AMD, Intel ou Apple avec 4 Go de mémoire vidéo), utilisez **OCRL** : l’OCRH local tourne sur le processeur et prend environ 15 minutes par page, alors qu’OCRL prend quelques secondes.
3. **Dans Lite**, OCRH utilise GLM-OCR par Internet et nécessite une clé valide. **Dans Pro**, OCRH utilise le moteur local ou GLM-OCR selon le **Mode OCRH** des Paramètres. Dans les deux cas, cliquer sur OCRH fait toujours passer la page par le moteur d’OCR, même si elle avait déjà un texte natif, et remplace celui-ci.
4. Quand le résultat apparaît, comparez-le avec la page d’origine.

> La reconnaissance de texte convertit les mots visibles en texte numérique qu’EntropIA peut rechercher et analyser. La lecture automatique peut se tromper ; la page d’origine reste la référence.

### 1.7. Relire le résultat

- Vérifiez que le texte correspond à la page sélectionnée.
- Relisez les noms propres, les dates, les nombres et les mots coupés en fin de ligne.
- Pour corriger à la main, ouvrez **Texte** à droite et dépliez **Texte extrait**. La modification est enregistrée automatiquement.
- Si vous avez utilisé **OCRC**, la correction a déjà remplacé le texte. Pour revenir à l’original, ouvrez **Texte extrait** au-dessus de la visionneuse et utilisez **Restaurer l’OCR d’origine**. Avant cela, mettez de côté toute correction manuelle que vous voulez conserver.

### 1.8. Faire la première recherche

1. Saisissez dans la recherche de la barre supérieure un mot que vous voyez dans le texte.
2. Attendez que les résultats apparaissent et choisissez le bon document. La recherche générale peut trouver des éléments de différentes collections.
3. Pour trouver des mots qui figurent déjà dans le texte, choisissez **Recherche → Recherche par texte similaire (FTS)**. Cette option compare des mots ; elle ne recherche pas par le sens.
4. Si le texte qui vient d’être reconnu n’apparaît pas, ouvrez **Analyse** dans ce document et cliquez sur **INDEX** pour le préparer à la recherche. Relancez la recherche une fois l’opération terminée.
5. Ouvrez le résultat et vérifiez-le dans le texte ou dans l’image d’origine.

### 1.9. Premier parcours terminé

**Vous avez créé ou choisi une collection → importé un document → obtenu du texte → relu le résultat → trouvé un mot.**

Vous connaissez maintenant le parcours de base. Pour approfondir chaque étape, continuez avec [organiser vos collections](#capitulo-4-crear-y-organizar-un-corpus), [OCR et transcription](#capitulo-6-obtener-texto-de-documentos) et [recherches](#capitulo-7-buscar-informacion).

### 1.10. Démarrage rapide en images

**1. Collection → 2. Importer → 3. Ouvrir → 4. Texte/OCRH → 5. Relire → 6. Rechercher**

S’il n’y a pas de résultats, vérifiez que le texte est enregistré et utilisez **Analyse → INDEX** pour le préparer. Si OCRH échoue, vérifiez la connexion et la clé dans **Paramètres → API distantes** (dans Pro, vérifiez aussi le **Mode OCRH** dans **Paramètres → Moteurs** et l’état des modèles dans **Modèles locaux**). L’[aide](#ayuda-en-la-app) peut lire le diagnostic et vous dire ce qui manque.

<a id="pestanas-y-vista-dividida"></a>

### 1.11. Travailler avec plusieurs écrans

![Capture d’écran de la Vue partagée : Consultation de la base à gauche et Accueil à droite, chaque panneau avec son propre onglet.](images/EntropIA-Dividida.webp)

Vous pouvez avoir jusqu’à **4 onglets**. Chacun mémorise son propre parcours : **← Retour** dans l’un ne modifie pas les autres.

1. Cliquez sur **Ouvrir un nouvel onglet**, le signe plus à côté des onglets. Le nouvel onglet s’ouvre sur **Accueil**.
2. Choisissez un onglet par son nom pour revenir à cet écran. Le nom suit ce qui est ouvert : une collection, un document ou un outil.
3. S’il y en a plusieurs, survolez l’onglet avec le curseur et cliquez sur **Fermer l’onglet**. Le dernier ne peut pas être fermé.
4. Une fois 4 onglets atteints, le signe plus se désactive et affiche **Limite de quatre onglets atteinte**.

**Vue partagée** affiche deux onglets en même temps :

1. Cliquez sur **Vue partagée** dans la barre supérieure.
2. S’il n’y a pas encore 4 onglets, EntropIA en ouvre un sur l’Accueil à côté de l’onglet actuel. S’il y en a déjà 4, il associe l’onglet actif à son voisin.
3. Faites glisser la séparation pour modifier la taille. Chaque côté conserve au moins 40 % de l’espace et une largeur minimale de 640 pixels. Un double-clic la ramène au milieu. Au clavier, utilisez les flèches.
4. Si la fenêtre devient trop étroite, seul l’onglet actif s’affiche ; les panneaux ne s’empilent pas. Agrandissez la fenêtre pour revoir les deux. Si vous n’avez pas encore activé le partage, le bouton peut rester désactivé jusqu’à ce que la largeur soit suffisante.
5. Cliquez de nouveau sur **Vue partagée** pour revenir à un seul écran. Les deux onglets restent ouverts.

En vue partagée, l’explorateur n’occupe pas de colonne fixe. Ouvrez-le avec **Ouvrir l’explorateur de documents** : il apparaît par-dessus le panneau actif et ne réduit pas l’autre. **Fermer l’explorateur (Échap)** ou la touche Esc le masque. Il se ferme aussi quand vous changez d’onglet ou quittez Collections.

Si la fenêtre se rétrécit et que seul l’onglet actif reste visible, l’explorateur retrouve son comportement latéral d’écran unique.

**Écriture** ne peut être ouvert que dans un seul onglet. Si vous le demandez depuis un autre, EntropIA vous amène à celui qui l’a déjà. Si un onglet arrive sur Écriture alors qu’un autre l’utilise, vous verrez **Écriture est ouvert dans un autre onglet** et le bouton **Aller à cet onglet**.

Si vous supprimez une collection, un document ou une page, il disparaît de tous les onglets où il était ouvert.

---

<a id="capitulo-2-introduccion-a-entropia-lite"></a>
## Chapitre 2. Présentation d’EntropIA Pro et Lite

EntropIA est une application de bureau pour réunir des documents, reconnaître du texte, rechercher des informations, prendre des notes, analyser des sources et rédiger à partir de vos documents. Il en existe deux variantes, **Lite** et **Pro**, construites à partir du même code : elles partagent les écrans, l’archive et les parcours de travail (voir [2.3](#lite-y-pro)).

Vos notes et vos fichiers sont enregistrés sur cet ordinateur. **Dans Lite**, pour reconnaître du texte avec OCRH, transcrire de l’audio et utiliser les fonctions d’intelligence artificielle, EntropIA se connecte par Internet à d’autres services, qui demandent une clé d’accès valide. **Dans Pro**, ces mêmes tâches peuvent tourner sur votre ordinateur, hors ligne, avec des moteurs locaux ; les services distants restent disponibles en option ou en secours.

Un parcours habituel est :

**Organiser les sources → importer → obtenir le texte si nécessaire → relire → rechercher ou analyser → consigner des notes → rédiger → exporter.**

Les réponses et les résumés automatiques sont des aides au travail. Vérifiez toujours les citations, les noms, les dates et les conclusions dans les sources d’origine. EntropIA ne remplace ni la lecture critique ni les règles de citation de votre institution.

### 2.1. Ce dont vous avez besoin pour chaque tâche

| Tâche | Dans Lite, il vous faut… | Dans Pro, il vous faut… |
|---|---|---|
| Créer des collections, importer, consulter des fichiers locaux, prendre des notes et écrire | Rien de plus. | Rien de plus. |
| Rechercher des mots, voir les phrases fréquentes et compter les fréquences sur un texte déjà enregistré | Rien de plus : il faut d’abord disposer du texte. | Comme dans Lite. |
| Reconnaître le texte d’images ou de PDF | **OCRL** local, gratuit et sans clé ; ou **OCRH** : Internet et une clé GLM-OCR / z.ai. | **OCRL** ou **OCRH** local, hors ligne ; ou GLM-OCR distant si vous le choisissez dans **Mode OCRH**. |
| Corriger un bloc de la mise en page et en reconnaître de nouveau le texte | **OCRL** local, hors ligne et sans clé. | Comme dans Lite. |
| Consulter et exporter l’historique des traitements d’un document | Rien de plus : l’historique reste sur cet ordinateur. | Comme dans Lite. |
| Transcrire des fichiers audio ou dicter | Internet et AssemblyAI ; autorisation du micro pour la dictée. | Transcription et dictée locales (Parakeet ou Whisper), ou AssemblyAI selon le **Mode STT**. |
| Corriger, résumer et extraire des entités et des relations | Internet et OpenRouter (ou un serveur compatible OpenAI, voir [16.1](#capitulo-16-configuracion-y-herramientas-generales)) ; Vercel AI Gateway comme secours facultatif. | Le modèle local (Gemma) ou OpenRouter selon le **Mode LLM** ; correcteur local Qwen3-VL pour OCRC ; spaCy local pour la NER. |
| Générer des embeddings et rechercher des documents similaires | Internet et OpenRouter (`baai/bge-m3`). | BGE-M3 local (ONNX) ou OpenRouter, selon **Embeddings BGE-M3**. |
| Utiliser le Chat de recherche | Internet et OpenRouter. | Le modèle local ou OpenRouter selon le **Mode LLM** ; réordonnancement local des passages avec le reranker BGE. |
| Utiliser Enquêter et l’Agent d’écriture | Internet et OpenRouter. | Comme dans Lite : ces deux outils utilisent toujours OpenRouter. |
| Utiliser le [chat d’aide](#ayuda-en-la-app) | Les questions fréquentes, rien de plus ; pour le reste, la clé OpenRouter avec du crédit. | Avec le **Mode LLM** sur **Local**, Gemma répond sur l’ordinateur à partir du manuel, sans clé ; pour qu’il effectue des actions ou lise vos documents, la clé OpenRouter. Dans les autres modes, comme dans Lite. |
| Importer depuis Internet Archive | Internet ; aucun compte ni aucune clé ne sont nécessaires. | Comme dans Lite. |
| Synchroniser votre bibliothèque Zotero et y rechercher (**Bibliothèque**) | Zotero ouvert avec la communication locale ; OpenRouter pour rechercher par le sens et GLM-OCR pour lire les PDF numérisés, ou OCRL en local si vous le choisissez dans les Paramètres. | Zotero ouvert ; OCRL en local pour lire les PDF numérisés et le moteur d’embeddings que vous avez choisi (local ou distant). |
| Citer depuis Zotero | Zotero ouvert sur cet ordinateur et communication locale activée. | Comme dans Lite. |
| Annoter les PDF de la Bibliothèque et synchroniser les annotations avec Zotero | Internet et une clé de la Web API de Zotero avec droit d’écriture sur votre bibliothèque personnelle. | Comme dans Lite. |
| Connecter un assistant externe (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou un autre assistant MCP) | L’assistant installé sur cet ordinateur, avec son propre fournisseur et son compte. La lecture de l’archive ne coûte rien chez les fournisseurs d’EntropIA. | Comme dans Lite. |
| Synchroniser entre ordinateurs | Internet et un compte de synchronisation. C’est facultatif. | Comme dans Lite. |
| Faire des sauvegardes | Un dossier avec de l’espace, idéalement sur un autre disque. | Comme dans Lite. |

Les comptes des fournisseurs et le compte de synchronisation sont indépendants. L’usage des services distants peut entraîner des coûts ou des limites fixés par le fournisseur ; une clé ne signifie pas un usage illimité. **Lite n’installe pas les moteurs d’IA locaux de Pro** ; Pro les télécharge et les installe à sa première ouverture.

**Configuration requise.**

- **Lite** s’installe sur Windows x64 (Microsoft Store, `.exe` ou `.msi`), macOS (Apple Silicon et Intel, `.dmg` universel) et Linux x64 (Ubuntu 22.04 ou ultérieur, `.deb`).
- **Pro** s’installe sur Windows x64 (Microsoft Store — paquet MSIX `CONICET.EntropIAPro`, avec le connecteur `entropia-pro-agent-connector.exe` et le runtime local dans `%USERPROFILE%\.entropia\runtime` —, `.exe` ou `.msi`) et Linux x64 (Ubuntu 22.04 ou ultérieur, `.deb`). Il lui faut plusieurs Go libres pour la base d’IA (environ 2,2 Go) et les modèles que vous téléchargez ; certains moteurs facultatifs — GLM-OCR local, PaddleOCR-VL 1.6 GGUF sur GPU et le correcteur Qwen3-VL — exigent ou mettent à profit un GPU (NVIDIA, AMD, Intel ou Apple avec au moins 4 Go de mémoire vidéo pour OCRH et 6 Go pour l’IA textuelle et le correcteur).
- **macOS :** le programme d’installation demande **macOS 13.3 Ventura ou ultérieur**. EntropIA s’affiche avec le moteur de Safari fourni avec votre Mac, et la visionneuse PDF a besoin de celui de Safari 16.4 (livré avec la 13.3) : dans les versions antérieures, les PDF ne s’ouvrent pas.
- **Linux :** les clés sont enregistrées dans le trousseau du système (gnome-keyring ou KWallet) ; sur les installations minimales, installez `gnome-keyring` et créez un trousseau par défaut.
- **Windows :** les programmes d’installation de GitHub ne sont pas signés ; SmartScreen affiche « Windows a protégé votre ordinateur » et l’on continue avec **Informations complémentaires → Exécuter quand même**. Les versions du Microsoft Store (Lite et Pro), elles, sont signées. EntropIA utilise **Microsoft Edge WebView2** pour afficher l’interface ; s’il n’est pas installé sur l’ordinateur, un avis indique comment l’installer avant d’ouvrir l’application.

Lite et Pro ouvrent **la même archive** de travail (le dossier `com.entropia.shared`, voir [17.3](#copias-de-seguridad)) : si vous installez les deux sur le même ordinateur, ou passez de l’une à l’autre, vous voyez les mêmes collections, documents et manuscrits. Fermez l’une avant d’ouvrir l’autre. Elles partagent aussi les réglages : si vous ouvrez Pro sur une archive configurée par Lite, l’**Accueil** affiche une fois **Cette archive utilise des services cloud** et propose de passer en local la dictée et, s’il détecte un GPU compatible (au moins 4 Go de VRAM pour OCRH et 6 Go pour l’IA textuelle), l’OCRH et l’IA textuelle. **Utiliser les moteurs locaux** les modifie ; **Rester sur le cloud** les laisse tels quels. Les embeddings ne sont pas proposés : changer de fournisseur recalcule toute l’archive. Tous les modes peuvent être modifiés ensuite dans **Paramètres → Moteurs**.

### 2.2. Préparer une session de travail sûre

1. Conservez une copie externe des sources d’origine et configurez les [sauvegardes](#copias-de-seguridad) automatiques.
2. Configurez uniquement le fournisseur dont vous avez besoin et faites un essai avec un fichier non sensible.
3. Importez un petit échantillon et vérifiez son texte avant de traiter de nombreuses pages.
4. Avant de fermer, attendez que les tâches importantes soient terminées et qu’Écriture indique **Enregistré**.
5. Exportez les résultats que vous devez conserver en dehors d’EntropIA. L’exportation et la synchronisation ont des portées différentes ; voir le [chapitre 17](#capitulo-17-exportar-y-descargar).

<a id="lite-y-pro"></a>
### 2.3. Lite et Pro : ce qui change

Les deux variantes ont les mêmes écrans, la même archive et les mêmes parcours : collections, visionneuse, notes, recherches, analyse, Chat, Enquêter, Écriture, Bibliothèque, Navigateur, lots, synchronisation, sauvegardes, assistants externes et chat d’aide. Ce qui change, c’est **où tourne l’IA** :

| Tâche | **EntropIA Lite** | **EntropIA Pro** |
|---|---|---|
| OCR rapide (**OCRL**) | PP-DocLayoutV4 + PP-OCRv6 Tiny, sur l’ordinateur : repère les blocs de la page et lit le texte. Se télécharge une seule fois (67 MiB), après vous avoir demandé. | PP-DocLayoutV3 + PP-OCRv5 Latin, sur l’ordinateur : fourni avec la base d’IA de Pro, rien d’autre à télécharger. Dans **Moteur OCRL**, vous pouvez aussi choisir le moteur de Lite, plus rapide, avec le même téléchargement. |
| OCR de haute précision (**OCRH**) | GLM-OCR distant (z.ai). | **Mode OCRH** : local (**GLM-OCR local** ou **PaddleOCR-VL 1.6 GGUF** sur GPU, ou **PaddleOCR-VL** sur CPU), GLM-OCR distant ou **Automatique**. |
| Correction de l’OCR (**OCRC**) | OpenRouter. | OpenRouter ou le correcteur local **Qwen3-VL** : avec le **Mode LLM** sur **Local** ou **Automatique**, il est choisi automatiquement en priorité lorsqu’il est installé et qu’un GPU avec ≥6 Go de VRAM est présent (même si vous avez une clé OpenRouter). |
| Transcription (**STT**) | AssemblyAI. | **Mode STT** : local (Parakeet TDT ou Whisper, avec détection facultative des locuteurs), AssemblyAI ou **Automatique**. |
| Résumés, relations, schémas et Chat | OpenRouter (ou un serveur compatible OpenAI), avec Vercel comme secours facultatif. | **Mode LLM** : modèle local Gemma (llama.cpp), OpenRouter ou **Automatique**. |
| Enquêter et Agent d’écriture | OpenRouter. | OpenRouter (comme dans Lite). |
| Entités (**NER**) | OpenRouter. | spaCy local, ou OpenRouter. |
| Embeddings | OpenRouter (`baai/bge-m3`). | BGE-M3 local (ONNX) ou OpenRouter. |
| Réordonnancement des passages du Chat | `cohere/rerank-4-fast` via OpenRouter. | Reranker BGE v2 M3 local. |
| Onglets exclusifs dans les Paramètres | Ils n’apparaissent pas (13 onglets). | **Moteurs** (onglet initial) et **Dépendances d’IA** (15 onglets au total). |
| Installation | Petit programme d’installation, sans modèles. Windows, macOS et Linux. | Programme d’installation léger ; la base d’IA (environ 2,2 Go) se télécharge automatiquement au démarrage. Windows (`.exe`, `.msi`, Microsoft Store) et Linux (`.deb`). |
| Confidentialité | Chaque tâche d’IA, sauf OCRL, envoie le contenu nécessaire au fournisseur. | Avec les modes locaux, le contenu ne quitte pas l’ordinateur. |

Dans les deux, la correction des blocs de la mise en page utilise OCRL sur l’ordinateur, Enquêter et l’Agent d’écriture utilisent OpenRouter, et le chat d’aide utilise OpenRouter pour ce à quoi il ne répond pas sur l’ordinateur (dans Pro, avec le **Mode LLM** sur **Local**, c’est Gemma qui répond sur l’ordinateur).

**Laquelle me convient ?** Lite si vous voulez démarrer vite, sur n’importe quel système, et que payer l’usage des fournisseurs ne vous dérange pas. Pro si vous travaillez avec des documents sensibles qui ne peuvent pas quitter l’ordinateur, si vous traitez de gros volumes ou si vous n’avez pas toujours de connexion ; en contrepartie, il demande plus d’espace disque, un premier téléchargement long et un ordinateur plus puissant.

**Dans les modes « Automatique » de Pro**, EntropIA donne la priorité à un moteur et se rabat sur l’autre si le premier échoue ou n’est pas installé : dans le **Mode LLM** et le **Mode STT**, d’abord le local ; dans le **Mode OCRH**, d’abord GLM-OCR distant, puis le local. Choisissez **Local** si vous ne voulez jamais que le contenu quitte l’ordinateur.

---

<a id="capitulo-3-conceptos-basicos"></a>
## Chapitre 3. Notions de base

| Notion | Ce que cela signifie en pratique |
|---|---|
| **Collection** | Un espace pour regrouper les documents d’un sujet, d’un projet ou d’un fonds. |
| **Document** ou **élément** | La fiche qui apparaît dans une collection pour représenter un fichier. Dans certains avis de l’interface apparaît le mot « élément ». |
| **Asset** | Dans certaines commandes apparaît « asset » : cela désigne une page ou un fichier à l’intérieur d’un document. |
| **Corpus** | L’ensemble des documents et des collections que vous réunissez pour travailler. |
| **Texte extrait** | Texte numérique obtenu à partir d’une page, d’une image ou d’un fichier audio. Il n’est pas créé automatiquement à l’importation. |
| **OCR** | Reconnaissance des mots visibles dans une image ou un PDF numérisé. Avec OCRL, elle se fait sur l’ordinateur ; avec OCRH, elle est demandée par Internet dans Lite et peut se faire sur l’ordinateur dans Pro. |
| **Transcription** | Texte produit à partir des paroles d’un fichier audio. Dans Lite, elle est demandée par Internet ; dans Pro, elle peut se faire sur l’ordinateur. |
| **Métadonnées** | Données qui décrivent un fichier, comme son nom, son type et d’autres champs. |
| **Thème** | Une étiquette pour classer un document, par exemple `migración` ou `vivienda`. |
| **Note** | Une observation de recherche associée à un document ou à une page. |
| **Recherche de texte (FTS)** | Trouve des termes et peut inclure des graphies proches ; elle n’interprète pas le sens et ne cherche pas de synonymes. |
| **Embeddings** | Une façon de représenter le texte pour qu’EntropIA compare des pages ou des fichiers qui traitent de sujets proches. Ils servent à **EMBED** et à **Pages similaires**. |
| **Récupération** | Sélection de passages de vos documents que le Chat peut utiliser pour préparer une réponse. |
| **Onglet** | Un écran de travail indépendant. Vous pouvez en avoir jusqu’à quatre, et chacun conserve son parcours. |
| **Vue partagée** | Deux onglets visibles en même temps, séparés par une séparation que vous pouvez déplacer. |
| **Bibliothèque** et **œuvre** | La Bibliothèque réunit les références Zotero que vous avez synchronisées dans EntropIA ; chaque référence est une œuvre, avec ses pièces jointes et son texte. Elle est distincte de vos collections. |
| **Passage** | Fragment du texte d’une œuvre de la Bibliothèque qu’une recherche ou le Chat peuvent afficher et citer. |
| **Sauvegarde** | Dossier contenant la base de données et tous les fichiers d’EntropIA, créé à la main ou automatiquement. |
| **Version** | État antérieur d’un manuscrit qu’Écriture conserve pour que vous puissiez le lire ou le restaurer. Les images ont aussi des [versions](#versiones-de-imagen) : le fichier que laisse chaque modification. |
| **Texte natif** | Texte numérique que contient déjà un PDF. Il est enregistré à l’importation, sans OCR ; **OCRH** le remplace si vous demandez la reconnaissance de la page. |
| **Contexte pour l’IA** | Description d’une collection (sujet, période, conventions, graphies des noms) que lisent le Chat, Enquêter, la correction de l’OCR et l’Agent d’écriture. |
| **Alias** | Une forme alternative d’un nom (`C. Cuevas`) rattachée à son nom canonique (`Carmela Cuevas`) dans toute l’archive. |
| **Variante** | **Lite** (IA par Internet, avec OCRL sur l’ordinateur) ou **Pro** (IA locale plus services distants facultatifs). |
| **Chat d’aide** | Assistant qui explique comment utiliser EntropIA à partir de ce manuel ; il est distinct du Chat de recherche. |
| **MCP** | Protocole par lequel un assistant externe (Claude Code, Codex…) se connecte à EntropIA pour consulter votre archive. |

---

<a id="capitulo-4-crear-y-organizar-un-corpus"></a>
## Chapitre 4. Créer et organiser une collection de documents

### 4.1. Créer, rechercher et entretenir des collections

Dans **Collections**, vous pouvez créer un espace, le rechercher par son nom, le modifier ou le supprimer.
Les cartes affichent des décomptes résumés. Quand vous ouvrez une collection, le panneau de statistiques aide à examiner le contenu enregistré.

- **Rechercher des collections...** filtre les noms des collections.
- Sur une carte, utilisez la commande de modification pour changer le nom, la description ou le **Contexte pour l’IA**, puis **Enregistrer**. **Annuler** abandonne les modifications du formulaire.
- L’explorateur permet aussi de filtrer les collections, de replier le panneau et d’en créer une nouvelle. En écran unique, **Ctrl+B** le masque ou l’affiche. En vue partagée, il s’ouvre par-dessus le panneau actif ; son usage complet est décrit dans [onglets et vue partagée](#pestanas-y-vista-dividida).
- Il n’existe pas de commandes pour trier manuellement les collections.
- Importer un autre fichier crée un nouveau document ; il n’existe pas d’action pour l’ajouter à un document existant.
- Supprimer le dernier document d’une collection ne supprime pas la collection : elle reste vide et vous pouvez continuer à y importer. Une collection n’est supprimée que lorsque vous le demandez.

> **Attention :** supprimer une collection efface ses documents et les données associées. Vérifiez le nom avant d’accepter. Il n’existe pas d’action d’annulation : seule une [sauvegarde](#copias-de-seguridad) antérieure permet de la récupérer.

<a id="contexto-ia"></a>
**Contexte pour l’IA.** Chaque collection peut comporter un court texte qui décrit le projet : sujet, période, lieu, conventions de transcription et graphie correcte des noms qui y figurent (par exemple, « Procès-verbaux du Conseil délibérant de Mar del Plata, 1891. Graphie d’origine. L’intendant s’appelle Pedro Luro »). Il est lu par le **Chat de recherche**, **Enquêter** (quand vous choisissez les collections à la main), la **correction de l’OCR** (OCRC et lots de correction) et l’**Agent d’écriture**, qui utilise celui de la collection principale du manuscrit. Il aide le modèle à ne pas « corriger » des graphies d’époque et à ne pas confondre les noms. S’il est vide, tout fonctionne comme avant. Il est transmis par la synchronisation si vous avez choisi **Tout** et, comme le reste du prompt, il est envoyé au fournisseur d’IA qui effectue la tâche.

### 4.2. Importer des fichiers

Dans une collection, cliquez sur **Importer → Importer des documents** ou faites glisser les fichiers sur elle. Vous pouvez sélectionner plusieurs fichiers.

| Type | Extensions pouvant être importées |
|---|---|
| PDF | `.pdf` |
| Images | `.png`, `.jpg`, `.jpeg`, `.webp`, `.tiff`, `.tif` |
| Audio | `.wav`, `.mp3`, `.flac`, `.m4a`, `.aac`, `.ogg`, `.opus` |

EntropIA n’importe pas directement les fichiers `.txt`, les documents Office ni le fichier JSON exporté depuis une collection. Le format `.opus` permet d’importer des messages vocaux de WhatsApp ou de Telegram. Qu’un fichier puisse être importé ne signifie pas qu’il se prête à la reconnaissance de texte : dans Lite, OCRH reconnaît les images PNG/JPG/JPEG et les PDF. Dans Pro, pour transcrire de l’audio, seul le moteur local **Whisper** nécessite l’environnement Python de **Dépendances d’IA** ; **Parakeet** et **AssemblyAI** fonctionnent sans lui.

Chaque fichier importé est enregistré sous forme de copie sur cet ordinateur ; l’original que vous avez choisi ne change pas. Un PDF de plusieurs pages s’ouvre feuille par feuille pour que vous choisissiez celle à consulter. Si une page du PDF contient un texte numérique de qualité suffisante, ce texte est enregistré sur le moment comme **texte natif** et peut déjà être recherché ; les pages numérisées restent sans texte jusqu’à ce que vous demandiez l’OCR. Les photos prises avec un appareil s’affichent droites selon leur orientation EXIF. Si vous importez de nouveau le même fichier sans modification, EntropIA peut l’ignorer parce que vous l’avez déjà ajouté. Si ce fichier est déjà en cours d’importation dans la même collection, EntropIA attend la première opération : si elle aboutit, la seconde ne crée pas d’autre document.

Pendant l’importation, **Résumé de l’importation** indique quel fichier est traité, la progression et combien de fichiers ont été importés, ignorés ou ont présenté une erreur. Lisez les noms refusés ou le message avant de réessayer.

**Vérification :** le document doit apparaître dans la collection et s’ouvrir dans la visionneuse. Un fichier ignoré parce qu’il est en double n’est pas un échec de l’OCR : ce sont des étapes différentes. Si une partie de l’importation échoue, consultez le résumé avant de refaire toute la sélection.

<a id="internet-archive"></a>
### 4.3. Importer depuis Internet Archive

Vous pouvez récupérer des PDF et des images publics d’[archive.org](https://archive.org) sans les télécharger à la main. Ouvrez la boîte de dialogue depuis **Accueil → Importer → Depuis Internet Archive** ou, dans une collection, depuis **Importer → Importer depuis Internet Archive**. La boîte de dialogue occupe presque toute la fenêtre : à gauche, les **Résultats** ; à droite, la **Notice sélectionnée** avec ses **Fichiers**.

1. Dans **Découverte**, choisissez comment trouver le matériel :
   - **Recherche :** remplissez **Texte libre**, **Titre**, **Auteur** ou les années **De l’année** / **À l’année** et cliquez sur **Rechercher dans l’archive**. **Résultats par page** modifie le nombre de résultats affichés à la fois ; **Précédent** et **Suivant** parcourent les pages.
   - **Collection :** saisissez l’**Identifiant de la collection** d’Internet Archive (par exemple `opensource`) et, si vous voulez restreindre le parcours, remplissez les filtres facultatifs **Texte libre** et **De l’année** / **À l’année** avant de cliquer sur **Parcourir**.
   - **Lien :** collez un identifiant ou une adresse `https://archive.org/details/…` et cliquez sur **Ouvrir**.
2. Dans **Type de fichier**, cochez ce que vous cherchez : **PDF** (n’importe quel PDF), **PDF + texte** (uniquement ceux qu’Internet Archive publie avec une couche de texte OCR) ou **Images** (JPEG, PNG et TIFF d’origine). Il faut en cocher au moins un. Les résultats et les notices sont filtrés selon ces types.
3. Choisissez ce que vous récupérez :
   - **Fichiers isolés :** touchez un résultat (ou **Voir les fichiers**) et cochez les fichiers dans le panneau de droite. Chacun indique sa taille et s’il s’agit de l’**original** ou d’un **dérivé**. Ceux marqués **restreint**, **chiffré** ou **privé** ne peuvent pas être importés.
   - **Notices entières :** la case de chaque résultat sélectionne tous ses fichiers des types choisis ; **Sélectionner toutes les notices de cette page** coche la page entière.
   - **Toute la recherche :** **Sélectionner les N résultats** met en file d’attente tous les résultats, pas seulement ceux de la page. Internet Archive en fournit jusqu’à 10 000 par recherche ; s’il y en a davantage, un avis indique combien sont retenus. **Retirer la file** l’annule.
   **Afficher la sélection** montre ce qui a été choisi ; vous pouvez retirer un fichier avant de continuer. Cliquez sur **Continuer**.
4. Dans **Destination**, choisissez une collection ou **+ Nouvelle collection** et cliquez sur **Préparer l’import**.
5. Examinez **Vérifiez la préparation** : combien de fichiers seront importés, leur taille et les **Doublons**. Pour un fichier qui se trouve déjà dans cette collection ou dans une autre, choisissez dans **Que faire** entre **Importer une copie indépendante** et **Ignorer**. Si la synchronisation est active avec l’option **Tout**, le **Volume synchronisé estimé** s’affiche : chaque PDF occupe environ le double entre l’original et ses pages ; une image n’est synchronisée qu’une fois.
6. Cliquez sur **Lancer l’import**. Chaque fichier est téléchargé, vérifié et importé comme n’importe quel PDF ou image. À la fin, **Import terminé** détaille les fichiers importés, ignorés et en erreur ; **Ouvrir la collection** vous amène à la collection.

**Importer par lots.** Quand vous avez mis en file d’attente toute une recherche, EntropIA l’importe par lots : il en prépare un (**Lot de N notices · X sur Y déjà traitées**), l’importe et passe au suivant. Si vous fermez l’importateur ou l’application, la file est mise en pause ; en rouvrant la boîte de dialogue, **Import par lots en attente** apparaît avec **Poursuivre la file** ou **Abandonner la file**. À la fin, le message **Toute la recherche est importée** s’affiche.

Une seule importation depuis Internet Archive peut se faire à la fois. Si vous fermez la boîte de dialogue ou l’application pendant le téléchargement d’une importation ordinaire, **Imports en cours → Reprendre l’import** apparaît quand vous la rouvrez. Comme pour vos fichiers, l’importation n’exécute pas l’OCR : si le PDF contient un texte numérique lisible, il est enregistré comme texte natif ; les pages numérisées et les images nécessitent **OCRL**, **OCRH** ou un lot. Vérifiez les droits d’utilisation de chaque œuvre avant de la réutiliser.

<a id="paquetes-entropia-app"></a>
**Paquets EntropIA App.** Ce que vous relevez avec l’application mobile arrive sous forme de fichier `.entropia.zip`. Ouvrez **Accueil → Importer → Importer un paquet EntropIA App** et cliquez sur **Choisir un paquet**. EntropIA vérifie le paquet complet avant d’écrire quoi que ce soit et affiche son **Empreinte** (huit caractères) : comparez-la avec celle qu’affiche l’application. Si le paquet présente un problème d’ensemble, rien n’est importé ; si le problème ne concerne qu’un élément, celui-ci est refusé avec son motif et le reste est importé. Quand vous cliquez sur **Importer**, le lot devient une collection portant le même nom : les photos et les pages de chaque document sont conservées dans l’ordre, avec la version modifiée comme version actuelle et l’original intact ; les entretiens apportent leur audio, leurs repères et leur consentement. Les entretiens dont le consentement est en attente ou refusé sont ignorés. À la fin, le **Résultat de l’importation** compte les éléments importés, ignorés et refusés, et fournit le **Code d’accusé de réception** à comparer avec l’application.

Importer de nouveau le même paquet ne crée aucun doublon. Une nouvelle révision d’un document met à jour celui qui existe déjà ; si la révision a retiré des pages, elles ne sont pas effacées : elles passent dans un élément à part, **Pages supprimées — <titre>**, dans la même collection. Si le consentement d’un entretien ne permet pas d’enregistrer l’audio dans le cloud, cet audio n’est pas synchronisé ; s’il ne permet pas de recourir à un service de transcription, il ne peut être transcrit qu’avec un moteur local.

### 4.4. Organiser les sources

![Relation entre collection, document, page/fichier et texte.](images/03-organizacion-corpus.svg)

Une organisation simple peut être :

- **Collection :** `Entrevistas sobre vivienda`.
- **Document :** un entretien, une photographie ou un rapport.
- **Page ou fichier :** l’audio, l’image ou une feuille précise d’un PDF.
- **Texte :** texte reconnu sur une page ou paroles transcrites à partir d’un audio.

Donnez des noms de fichiers clairs avant de les importer : le titre initial du document est basé sur ce nom. Il n’existe pas d’option pour déplacer des documents entre collections ni pour trier leurs pages manuellement.

### 4.5. Rechercher dans une collection

Dans la collection, **Rechercher des documents...** interroge les noms, les données et le contenu indexé, et pas seulement les cartes visibles. Il peut afficher des correspondances de graphie proches identifiées comme **Approximatif**. La liste charge davantage de documents à mesure que vous faites défiler. Pour rechercher dans plusieurs collections, utilisez la barre supérieure ou **Recherche** ; voir le [chapitre 7](#capitulo-7-buscar-informacion).

### 4.6. Exporter une collection

Ouvrez **Exporter** à côté du champ de recherche de documents. **Exporter vers EntropIA Web** envoie la collection directement sur votre compte.

La collection propose deux téléchargements :

- **Télécharger le texte de la collection** réunit dans un seul fichier le texte extrait de tous ses documents, dans l’ordre : **Texte (.txt)**, **Markdown (.md)**, **PDF (.pdf)**, **Word (.docx)** ou **CSV (.csv)**. Les pages avec le texte natif du PDF sont marquées **(texte PDF natif)** ; dans le CSV, chaque ligne comporte **document**, **fichier**, **origine** (`ocr` ou `natif`) et **texte**. Si aucun document n’a de texte, un avis s’affiche et rien n’est téléchargé. À la fin, un avis confirme le chemin exact où le fichier a été enregistré (**Texte de la collection enregistré dans …**). Cela sert à lire, à partager ou à transférer le corpus vers un autre outil d’analyse.
- **Télécharger un fichier pour EntropIA Web** enregistre les données de la collection, les textes et les analyses. Vous pouvez inclure les images et les PDF, mais pas les fichiers audio. Importez ensuite le fichier sur <https://hlab.com.ar/investigacion/importar-entropia>.

Aucun des deux ne permet de reconstruire la collection dans EntropIA. Pour tout conserver, fichiers compris, utilisez les [sauvegardes](#copias-de-seguridad).

### 4.7. Lire les indicateurs d’une collection

L’en-tête résume les documents, les types de fichiers et les résultats comme **OCR**, **STT**, **Embed**, **NER** et **Triplets**. Servez-vous-en pour vous orienter avant de traiter ; ils ne remplacent pas la relecture de chaque page. Le nuage, le graphique de mots, les **Phrases** et le graphe **Relations 3D** font partie de l’**Analyse textuelle**, expliquée au [chapitre 8](#capitulo-8-analizar-documentos-y-colecciones).

<a id="navegador"></a>
### 4.8. Naviguer sur le web et enregistrer des sources

Le **Navigateur** ouvre des pages web dans EntropIA et enregistre ce que vous trouvez comme **sources web** avec leur provenance : adresse d’origine et adresse finale, date et heure de consultation (UTC) et empreinte SHA-256. Ouvrez-le avec le bouton **Navigateur** de la barre supérieure.

![Capture d’écran du Navigateur : un onglet ouvert, les boutons Précédent, Suivant, Actualiser et d’enregistrement à côté de la barre Adresse, et la page web en dessous.](images/EntropIA-Navegador.webp)

1. Saisissez une adresse dans **Adresse** et appuyez sur Entrée. Si ce que vous saisissez n’est pas une adresse, le Navigateur le recherche dans le moteur de recherche choisi (DuckDuckGo par défaut ; aussi Brave, Google ou Startpage). Un onglet vide affiche vos **Sites enregistrés** sous forme de mosaïques avec une miniature de chaque page : le Navigateur la prend tout seul la prochaine fois que vous visitez ce site et la renouvelle à chaque visite (sur macOS, les mosaïques affichent une icône). Touchez-en une pour l’ouvrir, utilisez le crayon ou la croix qui apparaissent au survol du curseur pour la modifier ou la retirer, et **Ajouter un site** pour en ajouter un autre. Sous les mosaïques, **Moteur de recherche** change le moteur de recherche. **Précédent**, **Suivant** et **Actualiser** fonctionnent comme dans n’importe quel navigateur. Vous pouvez avoir jusqu’à 4 onglets ; le bouton **+** en ouvre un nouveau et chaque onglet a son bouton pour le fermer.
2. Pour enregistrer ce que vous lisez, cliquez sur **Capturer la page** ou, avec du texte sélectionné dans la page, sur **Capturer la sélection**. Un brouillon apparaît avec le texte, l’adresse finale et l’empreinte ; relisez-le et cliquez sur **Enregistrer**, ou sur **Écarter** si vous n’en voulez pas.
3. Un PDF que vous téléchargez depuis une page est vérifié avant d’être proposé : dans **Téléchargements**, il apparaît comme **PDF vérifié** et s’enregistre avec **Enregistrer**. S’il figurait déjà parmi vos sources, la mention **Déjà dans vos sources** s’affiche et aucune autre copie n’est enregistrée. Les fichiers qui ne sont pas des PDF vont dans le **Dossier des téléchargements**, que vous pouvez choisir avec **Modifier** ; EntropIA ne les ouvre pas.
4. **Sources enregistrées** liste ce que vous avez enregistré et permet de rechercher par titre, adresse ou texte. Depuis une source, vous pouvez **Ouvrir dans le navigateur**, **Copier l’adresse**, voir le PDF enregistré, **Copier dans une collection**, **Copier vers Zotero** ou **Supprimer la source**.

Les sources web n’appartiennent à aucune collection. **Copier dans une collection** crée un nouveau document indépendant, et **Copier vers Zotero** crée l’élément dans la bibliothèque de votre choix ; dans les deux cas, la source d’origine ne change pas, et la supprimer ne supprime pas les copies. Si Zotero n’est pas ouvert, la copie reste en file d’attente et part toute seule quand il répond. Si la page figurait déjà dans cette bibliothèque, elle n’est pas dupliquée : elle est liée et, avec une [clé Zotero](#capitulo-16-configuracion-y-herramientas-generales) disposant du droit d’écriture, les champs manquants sont complétés, sans écraser aucun champ qui contient déjà des données.

En **mode normal**, le Navigateur utilise son propre profil. Si un site propose **Se souvenir de moi**, les cookies persistants peuvent maintenir votre connexion après le redémarrage d’EntropIA. Le site fixe la durée de la session. Cette option n’enregistre pas votre mot de passe et ne le saisit pas à votre place.

Pour naviguer sans conserver votre session, choisissez **Ouvrir un onglet privé** et fermez cet onglet lorsque vous avez terminé. Changer d’onglet ne le ferme pas. Les téléchargements et les sources enregistrées restent disponibles dans les deux modes.

Sur les versions de macOS antérieures à 14, seule la navigation privée est disponible.

Choisissez **Paramètres → Maintenance → Navigateur → Effacer les données de navigation** et confirmez pour effacer les données au prochain redémarrage d’EntropIA. Vous devrez vous reconnecter aux sites. Vos collections, sources enregistrées et téléchargements ne seront pas supprimés.

Certaines adresses et certains téléchargements sont bloqués pour des raisons de sécurité ; le motif s’affiche sous la barre d’adresse. Le Navigateur est disponible sur Windows, macOS et Linux ; si la page ne s’affiche pas sur votre système, l’avis **Impossible d’ouvrir la page** en indique le motif.

---

<a id="capitulo-5-trabajar-con-documentos-y-assets"></a>
## Chapitre 5. Travailler avec les documents, les pages et les fichiers

![Capture d’un document : l’image d’origine à gauche, les outils de la visionneuse et le panneau Notes à droite. Texte extrait change la vue centrale ; Texte ouvre les actions de traitement.](images/EntropIA-Documento.webp)

### 5.1. Ouvrir et parcourir un document

Lorsque vous ouvrez une carte, la zone principale affiche la visionneuse et le panneau de travail. Si un document comporte plusieurs pages ou fichiers associés, sélectionnez la page ou le fichier voulu dans l’explorateur et utilisez **Page précédente**/**Page suivante** pour vous déplacer.

Chaque onglet a son propre chemin, au-dessus du contenu. De là, vous pouvez utiliser **← Retour**, revenir à **Collections** ou à la collection en cours et, lorsqu’un document est ouvert, **Document précédent** et **Document suivant**. Ces commandes appartiennent à cet onglet.

### 5.2. Visionneuse de PDF et d’images

Dans l’onglet **Document**, le premier bouton place la barre en haut ou sur le côté de la visionneuse. EntropIA mémorise sa position lorsque vous changez de document ou redémarrez l’application. La barre occupe au plus deux lignes ou deux colonnes. Pour accéder aux outils masqués, utilisez la molette sur la barre ou sélectionnez-la au clavier et utilisez les flèches.

Les outils disponibles dépendent du type de page ou de fichier :

- **Déplacer l’image (outil main) :** faire défiler la vue.
- **Zoom avant** et **Zoom arrière :** modifier le zoom de la visionneuse.
- **Outil d’annotation rectangle** et **Outil d’annotation soulignement :** ajouter des marques sur la page.
- **Couleur d’annotation :** choisir la couleur de la marque.
- **Recadrer sur la sélection :** recadrer la zone sélectionnée.
- **Effacer la zone (remplissage blanc) :** recouvrir de blanc la zone choisie.
- **Pivoter de 90° vers la gauche/droite** et **Rotation fine** : orienter la page selon l’angle voulu.
- **Prétraiter :** redresser une page inclinée et, avec les modèles correspondants, corriger l’orientation et la perspective.
- **Aplanir :** corriger la courbure du papier, par exemple près de la reliure d’un livre. Nécessite le modèle UVDoc.
- **Dupliquer la page :** créer une copie de l’image ou du PDF avant de poursuivre une modification.
- **Annuler la dernière modification** et **Rétablir la dernière modification :** parcourir les changements récents de la visionneuse.
- **Supprimer l’annotation sélectionnée :** retirer l’annotation marquée.

Les annotations sont enregistrées avec le document. Utilisez **Dupliquer la page** si vous souhaitez une copie distincte avant toute modification.

**Pour les PDF**, les outils **Prétraiter** et **Aplanir** sont disponibles si la page actuelle peut être modifiée séparément. Si vous confirmez et que la page change, EntropIA enregistre une nouvelle version dans le même document. L’original est conservé. Utilisez **Annuler** pour revenir à la version précédente.

Dans la nouvelle version, la page devient une image et le texte natif n’est plus sélectionnable. Les annotations et les résultats de l’OCR sont conservés, mais peuvent être décalés. Vérifiez les marques dans la visionneuse et le texte reconnu dans **Texte**.

### 5.3. Lecteur audio

Pour écouter un audio, utilisez **Lire/Pause**, la barre de position, les sauts de **5 secondes** et la commande de volume. Dans la barre de position, les flèches reculent ou avancent de 5 secondes ; Début et Fin vont aux extrémités. Si la lecture échoue, distinguez un format non pris en charge d’un fichier déplacé ou supprimé en dehors d’EntropIA. Conservez l’original avant d’essayer une conversion.

### 5.4. Panneau droit du document

- **Notes :** thèmes et observations liés au document ou à la page.
- **Texte :** actions OCR/STT, correction, résumé et champs modifiables du texte reconnu ou de la transcription.
- **Analyse :** préparer le texte pour les recherches, reconnaître les noms et proposer des relations.
- **Carte :** lieux associés au document.
- **Recherche :** trouver des mots ou explorer des documents semblables.
- **Mise en page :** structure détectée sur la page, comme les titres, le texte, les tableaux et les figures ; c’est aussi d’ici que l’on [corrige une zone](#corregir-cajas) que l’OCR a coupée.
- **Métadonnées :** données descriptives du fichier, champs que vous pouvez compléter, les [versions de l’image](#versiones-de-imagen) et l’[historique des traitements](#historial-de-procesos) du document.

Vous pouvez masquer le panneau droit et l’afficher de nouveau avec la commande latérale.

**Ne confondez pas les deux entrées de texte :** **Texte extrait**, au-dessus de la visionneuse, affiche le contenu numérique ; **Texte**, dans le panneau droit, réunit les actions pour l’obtenir et travailler avec lui. Si vous voyez l’image mais pas les boutons d’OCR, ouvrez le panneau droit et choisissez **Texte**.

**Copier**, **Télécharger** et **Restaurer l’OCR d’origine** se trouvent dans **Texte extrait au-dessus de la visionneuse**, pour les images et les PDF. L’audio y affiche sa transcription, mais n’offre pas ce menu de téléchargement.

### 5.5. Mise en page, métadonnées et historique des traitements

**Mise en page** affiche la structure d’une image ou d’une page PDF. L’onglet peut être vide s’il n’y a pas encore de sections détectées ; la superposition est désactivée sans données. Il n’y a pas de mise en page pour l’audio. Lorsqu’il y a des résultats, vous pouvez filtrer **Tous**, **Titres**, **Texte**, **Tableaux**, **Figures** ou **Notes**. Sélectionnez une section pour la situer sur la page et voir ses détails ; depuis l’inspecteur, vous pouvez copier le texte, l’emplacement ou les données au format JSON. Consulter la mise en page ne modifie ni ne vérifie l’exactitude de l’OCR.

<a id="corregir-cajas"></a>
**Corriger une zone que l’OCR a coupée ou n’a pas détectée.** Avec **OCRH**, GLM-OCR divise d’abord la page en zones, puis lit chacune d’elles. Il arrive qu’une zone soit trop courte ou qu’un paragraphe reste sans zone, et ce texte manque alors dans **Texte extrait**. Pour le récupérer :

1. Dans **Mise en page**, sélectionnez le bloc concerné ou, si le texte n’a pas de zone, le bloc qui le précède dans l’ordre de lecture.
2. Dans l’inspecteur, sous **Corriger la zone**, choisissez **Ajuster la zone** pour modifier la zone de ce bloc, ou **Nouvelle zone après celle-ci** pour dessiner une nouvelle zone juste après lui.
3. Sur le document, la zone apparaît en surbrillance avec des poignées. Faites glisser un bord ou un coin pour l’agrandir — par exemple la hauteur, jusqu’à ce que tout le paragraphe y entre — ou l’intérieur pour la déplacer. Vous pouvez l’ajuster plusieurs fois : rien n’est encore reconnu.
4. Cliquez sur **Reconnaître le texte de la zone**. **Annuler** abandonne la zone sans rien changer.

EntropIA recadre la page sur cette zone et ne lit que ce recadrage avec OCRL, sur votre ordinateur. Le bloc conserve sa place dans l’ordre de lecture, et une nouvelle zone se place immédiatement après le bloc choisi. Le texte reconnu entre dans **Texte extrait** à ce même endroit : il remplace le texte précédent du bloc et respecte les corrections que vous avez faites à la main ailleurs. S’il ne trouve pas le texte précédent (par exemple parce que vous avez réécrit ce passage), il le place après le bloc précédent ; s’il ne peut pas non plus le situer, il l’ajoute à la fin et vous prévient pour que vous le déplaciez.

Aucune clé n’est nécessaire et cela ne coûte rien. Dans Lite, s’il manque le paquet OCRL, il demande avant de le télécharger. Pro lit la zone avec le **Moteur OCRL** choisi : PP-OCRv5 Latin, sauf si vous avez choisi celui de Lite et que son paquet est téléchargé. Si la mise en page a changé pendant votre modification — par exemple parce qu’un autre OCR du même document s’est terminé —, rien n’est enregistré et il faut réessayer. Comme pour une modification manuelle, la recherche se met à jour d’elle-même ; les entités et les triplets qui existaient déjà ne sont pas recalculés tant que vous ne le demandez pas.

Dans **Métadonnées**, consultez les données du fichier. **Métadonnées personnalisées** permet d’ajouter un champ, de modifier sa valeur ou de le retirer. Le fichier d’origine n’est pas modifié.

<a id="versiones-de-imagen"></a>
**Versions d’une image.** Chaque modification dans la visionneuse (recadrage, effacement, rotation) enregistre un nouveau fichier et conserve les précédents. Dans **Métadonnées → Versions de l’image**, vous voyez la liste : **Originale**, **Version 1**, **Version 2**…, avec une miniature, celle qui est **Actuelle** et celle qui **Correspond à la mise en page** ou **Correspond au texte**. **Utiliser cette version** affiche de nouveau celle qui est choisie ; aucun fichier n’est supprimé. Si l’image comporte des annotations, EntropIA prévient qu’elles peuvent ne pas correspondre à la version choisie et demande une confirmation. Le changement est consigné dans l’historique des traitements.

EntropIA enregistre de quel fichier provient chaque mise en page et chaque texte, et vous prévient donc lorsqu’ils ne correspondent pas à l’image affichée :

- **Cette mise en page appartient à une autre version de l’image** (avec ses dimensions) : les zones ne sont pas dessinées sur une autre image. **Relancer la mise en page** la recalcule sur la version actuelle.
- **Ce texte a été extrait d’une autre version de l’image**, dans **Texte extrait** : **Relancer l’OCR** reconnaît de nouveau la version actuelle.
- Si le texte comporte des corrections manuelles, EntropIA demande avant de relancer l’OCR : **Le texte contient des corrections manuelles. Relancer l’OCR les remplacera. Continuer ?** Pour un audio, **Transcrire à nouveau** demande toujours une confirmation dès qu’une transcription existe (qu’elle ait été modifiée à la main ou non), afin de ne pas écraser les noms des intervenants ni les changements, et conserve jusqu’à 10 **Versions précédentes** en local (elles ne sont pas synchronisées). Les lots n’écrasent jamais un texte corrigé à la main.

Pour vérifier toute l’archive d’un coup, utilisez **Paramètres → Maintenance → Vérifier les versions d’images** ([16.6](#mantenimiento)).

<a id="historial-de-procesos"></a>
**Historique des traitements.** Sous les métadonnées, **Historique des traitements** liste chaque traitement appliqué au document, du plus récent au plus ancien, pour que vous puissiez retracer et auditer ce qui a été fait. Chaque entrée affiche :

- le traitement et la date ;
- l’**Outil** qui l’a effectué et sa version, lorsqu’elle est connue (par exemple GLM-OCR avec la version de son API) ;
- le **Modèle** et sa version, si un modèle est intervenu ;
- la version d’**EntropIA** qui l’a exécuté ;
- les **Paramètres** (la zone d’un recadrage, les degrés d’une rotation, la page, le nombre de pages…) ;
- **Entrée** et **Sortie** : l’empreinte SHA-256 du fichier ou du texte avant et après. Elle est affichée abrégée ; survolez-la avec le curseur pour la voir en entier. Deux empreintes identiques indiquent que le fichier ou le texte n’a pas changé.

Sont consignés l’importation et la séparation d’un PDF en pages ; les modifications de la visionneuse (recadrage, effacement, rotation, rotation fine, annulation et rétablissement), le changement de version de l’image, la réparation de version depuis Maintenance et la duplication ; l’OCR, avec le moteur de chaque page (dans Pro, les moteurs locaux aussi) ; la correction des zones ; la modification manuelle du texte ; le texte remplacé par un [assistant externe](#asistentes-externos) ; la correction par LLM et la restauration de l’original ; la transcription et sa modification manuelle ; ainsi que les embeddings, les entités, les triplets et les résumés.

**Actualiser** relit la liste et **Exporter en JSON** enregistre l’historique complet, dans l’ordre chronologique, dans le fichier de votre choix, avec les données du document.

> **À garder à l’esprit.** L’historique reste sur cet ordinateur : il ne voyage pas avec la [synchronisation](#capitulo-15-sincronizacion-y-nube), si bien que chaque ordinateur affiche les traitements qu’il a lui-même effectués. Il commence avec la version 1.4.0 ; les documents antérieurs ne montrent donc que ce qui leur a été fait ensuite. La modification manuelle est regroupée par session : les enregistrements automatiques pendant la saisie comptent pour une seule entrée, qui indique combien de fois elle a été enregistrée. Pour la correction, les résumés, les entités et les triplets, c’est le modèle configuré dans **Paramètres du modèle** au moment d’enregistrer le résultat qui figure (dans Pro, le modèle local lorsque vous l’avez utilisé). Supprimer un document supprime aussi son historique.

### 5.6. Supprimer un document ou une page

La corbeille d’une carte supprime le document entier ainsi que ses fichiers et ses données associés. La commande **Supprimer la page active**, à côté du chemin de cet onglet, supprime seulement la page ou le fichier sélectionné. La suppression le retire aussi des autres onglets où il était ouvert.

> **Attention :** avant de supprimer, vérifiez le nom et la confirmation. Si la page ou le fichier est cité dans Écriture, EntropIA vous prévient : la citation conserve le passage enregistré, mais ne peut plus ouvrir la source d’origine. La suppression ne remplace pas une copie externe du fichier.

---

<a id="capitulo-6-obtener-texto-de-documentos"></a>
## Chapitre 6. Obtenir le texte des documents

Le texte permet de rechercher et d’analyser ce qui figure sur une page ou ce qui est dit dans un audio. **L’importation ne lance pas automatiquement l’OCR ni la transcription** (elle enregistre seulement le texte natif des PDF numériques). Ouvrez le document et choisissez **Texte**.

### 6.1. OCR d’un PDF ou d’une image

1. Sélectionnez un PDF ou une image compatible.
2. Ouvrez **Texte** et cliquez sur **OCRL** ou **OCRH**.
3. Attendez la fin de la requête.
4. Lisez le résultat et comparez-le avec la page d’origine.
5. Corrigez à la main les erreurs qui comptent, si nécessaire.

| Bouton | Dans Lite | Dans Pro |
|---|---|---|
| **OCRL** (*Extraire le texte*) | OCR local rapide : PP-DocLayoutV4 détecte la mise en page et PP-OCRv6 Tiny lit le texte, dans l’ordre de lecture. Sans clé ni coût. La première fois, il demande avant de télécharger son paquet (67 MiB, une seule fois) ; ensuite, il fonctionne hors ligne. | OCR local rapide : PP-DocLayoutV3 détecte la mise en page et PP-OCRv5 Latin lit le texte. Fourni avec la base d’IA de Pro : sans autre téléchargement, clé ni coût, et hors ligne. Dans **Paramètres → Moteurs → Moteur OCRL**, vous pouvez aussi choisir le moteur de Lite, plus rapide, qui se télécharge une seule fois. |
| **OCRH** (*OCR haute précision*) | GLM-OCR par Internet ; nécessite la clé dans **Paramètres → API distantes**. Les tableaux s’affichent comme des tableaux. | Selon le **Mode OCRH** (**Paramètres → Moteurs**) : **Local** (**GLM-OCR local** ou **PaddleOCR-VL 1.6 GGUF** sur GPU — NVIDIA, AMD, Intel ou Apple avec ≥4 Go de VRAM —, ou **PaddleOCR-VL** sur CPU), **GLM-OCR (z.ai)** distant ou **Automatique** (essaie GLM-OCR distant et, en cas d’échec ou de réponse vide, le moteur local). |

**Toutes les pages.** Dans un document de plusieurs pages (comme un PDF), l’onglet **Texte** propose **Toutes les pages** à côté de **OCRL** / **OCRH** pour traiter d’un coup toutes les pages qui n’ont pas encore de texte. Il ignore automatiquement les pages déjà reconnues, celles modifiées à la main et celles déjà en file d’attente, et affiche à la fin un avis récapitulatif du résultat.

**Texte natif et OCR.** Les PDF numériques contiennent déjà leur texte, qui est enregistré à l’importation. Cliquer sur OCRH (ou OCRL) fait toujours passer la page par le moteur choisi et remplace ce texte natif par le texte reconnu ; c’est utile lorsque le texte numérique est défectueux — par exemple des lettres sans signification parce que les polices du PDF n’incluent pas leur table de caractères. Si la page comportait déjà des corrections manuelles, EntropIA demande une confirmation avant de les remplacer.

Bien que l’on puisse importer des fichiers WebP/TIFF/TIF, GLM-OCR n’accepte pas ces formats d’image. Convertissez une copie en PNG/JPG avant de la reconnaître avec GLM-OCR. Changer seulement l’extension du fichier ne convertit pas son contenu.

### 6.2. Corriger ou résumer le texte

| Action visible | À quoi elle sert | Condition |
|---|---|---|
| **OCRC** | Remplacer le texte extrait par une correction automatique. Aucune acceptation préalable n’est demandée. Relisez le résultat. Au survol du bouton, l’info-bulle indique quel moteur va s’exécuter. | Texte disponible et OpenRouter configuré. Dans Pro, avec le **Mode LLM** sur **Local** ou **Automatique**, le **Correcteur local (Qwen3-VL)** est préféré automatiquement lorsqu’il est installé et qu’il y a un GPU avec ≥6 Go de VRAM (même si vous avez une clé OpenRouter) ; si aucun n’est disponible, le bouton indique **Configurez OpenRouter ou installez le correcteur local**. |
| **OCRR** ou **Résumé** | Produire une synthèse du texte disponible. | OpenRouter configuré ; dans Pro, aussi le modèle local selon le **Mode LLM**. |
| **Restaurer l’OCR d’origine** | Revenir au texte OCR d’origine disponible après une correction. | Qu’un original récupérable existe. |

La correction et le résumé peuvent omettre des données ou changer le sens. Si la collection a un [Contexte pour l’IA](#contexto-ia), la correction le lit pour respecter les graphies et les noms. **OCRC applique le résultat dès qu’il a terminé** ; le résumé s’affiche séparément. Les pages longues sont corrigées par parties, pour que le modèle ne coupe ni ne répète le texte. Comparez les noms, les chiffres et les citations avec le document. Pour annuler OCRC, ouvrez **Texte extrait** au-dessus de la visionneuse et utilisez **Restaurer l’OCR d’origine**. Si vous avez modifié le texte à la main après l’avoir corrigé, mettez d’abord de côté ce que vous voulez conserver.

### 6.3. Transcrire un audio

1. Ouvrez l’audio et vérifiez qu’il peut être lu.
2. Dans le panneau **Texte**, choisissez **STT** pour convertir la voix en texte.
3. Attendez la transcription et relisez le texte en écoutant l’audio.
4. Corrigez les erreurs de noms, de tours de parole ou les mots douteux.
5. Si c’est disponible, demandez un **Résumé** du texte transcrit.

**Dans Lite**, la transcription utilise AssemblyAI et nécessite Internet et une clé d’accès ; l’audio nécessaire à la tâche est envoyé à ce service. Dans **Paramètres → API distantes → AssemblyAI**, **Identification des intervenants dans l’audio des collections** active ou désactive la séparation des interventions.

**Dans Pro**, le **Mode STT** décide : **Local** (l’audio ne quitte pas l’ordinateur), **AssemblyAI** ou **Automatique** (local d’abord, AssemblyAI si nécessaire). En mode local, le **Moteur STT local** peut être **Parakeet (rapide)** — Parakeet TDT, 25 langues, télécharge le modèle une fois, environ 2,5 Go — ou **Whisper** (faster-whisper, pour les langues que Parakeet ne couvre pas). **Détecter les intervenants** étiquette chaque segment avec **Hablante A**, **Hablante B**… (jusqu’à 4, seulement avec Parakeet ; télécharge un modèle de diarisation d’environ 400 Mo).

**Renommer les locuteurs.** Lorsque la transcription comporte des étiquettes d’intervenants (d’AssemblyAI ou du moteur local), **Renommer les locuteurs** dans le panneau **Texte** permet de remplacer « Hablante A » par le nom de la personne dans tout le texte ; **Appliquer les noms** enregistre le changement et **Masquer** ferme le formulaire. Vérifiez les attributions en écoutant l’audio : identifier des tours de parole ne confirme pas l’identité d’une personne.

**Transcrire de nouveau.** Dès que l’audio a déjà une transcription — modifiée à la main ou non —, **Transcrire à nouveau** demande une confirmation avant de la remplacer, afin de ne pas écraser les noms des intervenants ni les changements. La transcription remplacée n’est pas perdue : elle reste, avec ses noms d’intervenants, dans **Versions précédentes**, sous la transcription. Chaque version y indique quand elle a été remplacée, avec quel moteur elle a été faite et sa première ligne ; **Restaurer** la remet comme transcription actuelle, et celle qui était en place passe dans la liste. Les 10 plus récentes de chaque audio sont conservées en local : lorsque la onzième arrive, la plus ancienne est supprimée. Les versions précédentes ne sont conservées que sur cet ordinateur : elles ne voyagent pas avec la synchronisation.

La dictée au micro utilise le même moteur (AssemblyAI dans Lite ; celui du **Mode STT** dans Pro) et n’utilise pas l’identification des intervenants. **Résumer la transcription est une autre tâche et nécessite OpenRouter** (ou, dans Pro, le modèle local), en plus de disposer du texte.

### 6.4. Vérifier, copier et télécharger

1. Sélectionnez la page ou l’audio et ouvrez **Texte** dans le panneau droit.
2. Dépliez **Texte extrait** ou **Transcription** pour modifier. Les changements sont enregistrés lorsque vous cessez d’écrire ; ils peuvent aussi mettre à jour la préparation pour les recherches et les embeddings, qui dans Lite utilise OpenRouter (dans Pro, le moteur d’embeddings choisi).
3. Pour lire le résultat mis en forme, choisissez **Texte extrait** au-dessus de la visionneuse de gauche.
4. Pour les **images et PDF avec texte OCR**, utilisez-y **Copier** ou **Télécharger → Markdown / PDF / Word (.docx)**. À l’enregistrement, un avis confirme le chemin exact (**Enregistré dans …**).

**Audio :** cette vue permet de lire la transcription, mais n’a pas le menu de téléchargement ci-dessus. Pour la conserver hors d’EntropIA, sélectionnez et copiez manuellement le texte du champ modifiable dans un fichier à vous. Conservez aussi l’audio d’origine.

Si des blocs de mise en page sont disponibles, consultez-les dans **Mise en page**. Ce n’est pas une vérification de l’exactitude : relisez l’image d’origine.

![Flux : source, texte, relecture et recherche.](images/04-texto-y-busqueda.svg)

### 6.5. Si le texte n’apparaît pas

- Vérifiez que vous avez ouvert la bonne page ou le bon audio et que la tâche est terminée.
- Lisez le message du service dans **Texte**.
- Pour rechercher du contenu, vérifiez s’il faut **Analyse → INDEX**.
- Si le service ne répond pas, vérifiez sa clé et sa connexion dans **Paramètres → API distantes**. Dans Pro, vérifiez aussi le mode choisi dans **Moteurs**, les téléchargements dans **Modèles locaux** et l’environnement dans **Dépendances d’IA**.
- Si l’avis indique que le texte **a été extrait d’une autre version de l’image**, cliquez sur **Relancer l’OCR** ([5.5](#versiones-de-imagen)).
- Si une photo est sombre, inclinée ou floue, conservez l’original et essayez avec une copie plus claire et redressée.
- S’il ne manque qu’un paragraphe ou la fin d’un bloc, ne relancez pas l’OCR de la page : [corrigez cette zone](#corregir-cajas) dans **Mise en page**.

---

<a id="capitulo-7-buscar-informacion"></a>
## Chapitre 7. Rechercher des informations

EntropIA propose plusieurs recherches. Choisissez celle qui convient ; elles ne cherchent pas toutes la même chose.

| Où | Ce qu’elle cherche | Quand l’utiliser |
|---|---|---|
| **Rechercher des collections...** | Noms des collections. | Trouver un espace de travail. |
| **Rechercher des documents...** | Noms, données et contenu indexé de la collection ouverte ; peut inclure des variantes approchées. | Repérer des sources dans une collection. |
| **Recherche de la barre supérieure** | Jusqu’à 20 documents par nom, métadonnées ou texte indexé de l’ensemble des collections et, dans un groupe à part, jusqu’à 5 œuvres de la Bibliothèque. | Trouver un ou plusieurs termes et ouvrir un document ou une œuvre. |
| **Recherche → Recherche par texte similaire (FTS)** | Jusqu’à 10 documents de différentes collections, au moyen de termes et de variantes d’écriture possibles. | Chercher un contenu lexical, et non poser une question au modèle. |
| **Pages similaires** | Jusqu’à 5 pages ou fichiers liés à celui qui est sélectionné, avec un pourcentage de similarité et un aperçu. | Explorer des sources au contenu semblable. |
| **Bibliothèque → Rechercher des œuvres** et **Écriture → Œuvres** | Œuvres Zotero synchronisées, par titre, auteur ou sens ; Œuvres affiche aussi des passages avec leur page. | Trouver votre propre bibliographie et citer une page précise ([chap. 12](#biblioteca)). |
| **Chat de recherche** | Répond à des questions sur le texte reconnu dans vos documents, dans la Bibliothèque ou dans les deux, et peut afficher les sources. | Demander une explication que vous pouvez vérifier dans les sources. |
| **Enquêter** | Développe une question de recherche à partir de collections sélectionnées, de la Bibliothèque ou des deux, et prépare un rapport avec ses sources. | Explorer une question large pas à pas. |

### 7.1. Rechercher un mot ou plusieurs termes

1. Saisissez un terme dans la recherche de la barre supérieure ou dans **Recherche**.
2. Parcourez les titres. Dans l’onglet **Recherche** du document, la collection se vérifie en ouvrant le résultat ; elle ne figure pas toujours dans la liste.
3. Ouvrez le résultat et vérifiez le fragment dans le document d’origine.
4. Si un OCR a produit une variante, essayez aussi d’autres graphies ou une partie distinctive de la phrase.

La recherche lexicale compare les termes du titre, des données ou du texte indexé et peut inclure des variantes orthographiques proches. Si elle ne trouve pas tous les termes ensemble, elle peut s’élargir aux correspondances partielles. **Cela ne revient pas à chercher des synonymes ni à interpréter une question.** Les guillemets ne garantissent pas une phrase littérale et aucun opérateur booléen avancé n’est proposé. Pour rechercher du contenu, obtenez d’abord le texte et, s’il n’apparaît pas, cliquez sur **Analyse → INDEX**.

Dans **Recherche → Recherche par texte similaire (FTS)**, jusqu’à 10 documents peuvent apparaître ; cette liste est distincte des résultats de la recherche de la barre supérieure. Chaque résultat affiche son titre, sa collection et un fragment du texte où les mots trouvés sont surlignés. Si le document ne correspond que par son titre ou ses données, aucun fragment n’est affiché. Un résultat approché indique avec quelle variante il a été trouvé.

### 7.2. Rechercher des documents semblables

Pour trouver des pages ou des fichiers semblables, sélectionnez-en un qui contient du texte et cliquez sur **EMBED** dans **Analyse**. Ouvrez ensuite **Recherche** et consultez la section **Pages similaires**, qui se charge à l’ouverture : ce n’est pas un bouton supplémentaire. L’outil compare le contenu avec d’autres documents préparés. Dans Lite, générer des embeddings nécessite Internet et OpenRouter ; dans Pro, ils peuvent être calculés sur l’ordinateur avec BGE-M3 en local. Les deux produisent des vecteurs compatibles issus du même modèle.

Préparez aussi les autres documents que vous voulez comparer. Si une seule page a des embeddings, cela ne suffit pas pour en trouver d’autres semblables. Pour traiter plusieurs collections, utilisez les [Lots](#capitulo-14-procesamiento-por-lotes).

L’aperçu permet de lire le fragment et, lorsque c’est possible, de revenir au document d’origine. La similarité est un indice à vérifier ; elle ne prouve pas que deux sources disent la même chose.

### 7.3. Aller du résultat à la source

En ouvrant un résultat, vérifiez le titre, la collection et la page ou le fichier. Utilisez le chemin de navigation pour revenir. Si vous avez besoin d’une liste de citations et de sources, consultez [Chat de recherche](#capitulo-13-chat-y-agentes-de-entropia) ou [Enquêter](#capitulo-10-investigacion).

> **Important :** FTS est une recherche lexicale qui peut inclure des variantes d’écriture ; **Pages similaires** compare des représentations du contenu. Aucune des deux ne prouve à elle seule qu’une source étaye une affirmation.

Pour savoir comment chaque moteur de recherche classe et compare, consultez l’[Annexe A. Algorithmes de recherche](#anexo-a-algoritmos-de-busqueda).

---

<a id="capitulo-8-analizar-documentos-y-colecciones"></a>
## Chapitre 8. Analyser les documents et les collections

### 8.1. Actions d’analyse par document

Ouvrez **Analyse** dans le panneau du document. Les indicateurs montrent si une action est en attente, en cours, terminée ou en erreur.

| Action | Ce qu’elle fait | Quand l’utiliser et résultat |
|---|---|---|
| **INDEX** | Prépare le texte reconnu pour que vous puissiez trouver ses mots. | Utilisez-la si vous ne trouvez pas des mots qui figurent dans le texte. Elle compare des mots, elle ne cherche pas de synonymes. |
| **EMBED** | Prépare une page ou un fichier contenant du texte pour le comparer avec des documents semblables. | Utilisez-la avant **Pages similaires**. Dans Lite, elle nécessite OpenRouter et une connexion Internet ; dans Pro, elle peut utiliser BGE-M3 en local. |
| **NER** | Propose des noms de personnes, de lieux, d’institutions et des dates. | Vérifiez les résultats dans **Entités** ; dans Lite, elle utilise un service en ligne, dans Pro elle peut utiliser spaCy en local. |
| **TRIPLET** | Propose des relations entre des éléments ; par exemple, qui a fait quoi, avec la phrase dont elles sont tirées. | Vérifiez chaque relation et corrigez ses parties si nécessaire. Dans Lite, elle nécessite OpenRouter ; dans Pro, aussi le modèle local. |

**INDEX** prépare le document ; **EMBED** travaille sur la page ou le fichier sélectionné. **NER** et les résumés utilisent la page sélectionnée, ou le document lorsqu’il n’y a pas de sélection. Obtenez et relisez d’abord le texte. Un indicateur inactif ne signifie pas forcément qu’il n’existe pas de résultats enregistrés : consultez aussi les listes avant de répéter une tâche.

### 8.2. Entités, relations et carte

Dans **Entités**, vous pouvez créer, modifier ou supprimer des personnes, des organisations, des lieux, des dates et d’autres éléments. En modifiant une entité, vous pouvez aussi changer son type (par exemple, de **DATE** à **MISC**) avec le sélecteur placé à côté du texte. Les propositions à faible confiance peuvent ne pas apparaître dans la liste. Dans **Triplets sémantiques**, complétez **sujet**, **prédicat** et **objet** ; aucun champ ne peut rester vide. Enregistrez avec la commande de confirmation ou Enter et annulez la modification avec X ou Esc. Pour supprimer un triplet, la commande demande de confirmer par un second clic. Vérifiez chaque relation par rapport à la source.

**La phrase de chaque relation.** Lors de l’extraction des triplets, le modèle renvoie aussi la phrase dont chacun est tiré, et EntropIA l’enregistre. Lorsque vous ouvrez une relation — depuis le document ou depuis [Relations 3D](#relaciones-3d) —, la visionneuse surligne cette phrase dans le texte et en marque les parties : **Sujet**, **Relation** et **Objet**. S’il y a plusieurs occurrences, **Occurrence 1 sur 3** et les boutons **Précédent** / **Suivant** permettent de les parcourir. La légende explique ce qui a été trouvé :

- **Littéral dans le texte :** les mots figurent dans la phrase.
- **Déduit (soulignement pointillé) :** le modèle a reconstitué cette partie à partir de la phrase.
- **Ailleurs dans le document (également surligné) :** le mot apparaît à un autre endroit du texte.
- **Déduit par le modèle à partir du contexte, sans mots correspondants dans le document :** il n’y a rien à surligner ; traitez-le avec plus de prudence.
- **Référence approximative :** seule une entité a été trouvée, pas la relation ; les triplets anciens ou créés à la main n’ont pas de phrase enregistrée.

<a id="alias-de-entidades"></a>
**Alias d’entités.** Un même nom apparaît souvent écrit de plusieurs façons (« C. Cuevas », « Carmela Cuevas », « Sra. Cuevas »). Pour les réunir sans réécrire le texte :

1. Dans **Entités**, à côté d’une mention, cliquez sur **Identique à…**.
2. Dans **Nom canonique**, saisissez la forme correcte ou choisissez-en une parmi **Autres mentions dans ce document**. La **Mention d’origine (alias)** reste telle quelle.
3. Cliquez sur **Enregistrer**.

Dès lors, les entités du document et Relations 3D lisent l’alias comme le nom canonique dans toute l’archive, sans modifier aucune mention. Un alias ne peut pas pointer vers un autre alias : choisissez directement le nom final. **Laboratoire → Alias** liste tous les alias pour les **Modifier** ou les **Supprimer** (les mentions ne changent pas) et propose des **Suggestions** : des groupes de noms qui semblent désigner la même entité. Avant de cliquer sur **Accepter**, vous pouvez choisir quel nom du groupe devient le nom canonique. Rien n’est fusionné automatiquement : chaque groupe doit être accepté (**Accepter**) ou écarté (**Écarter**). Les alias voyagent avec la synchronisation si vous avez choisi **Tout**.

**Historique des modifications.** Après une correction de l’OCR, une modification du texte ou un nouveau traitement du document, ouvrez **Laboratoire → Alias**. L’historique reste sur cet appareil, même si vous synchronisez les alias. Chaque extraction d’entités ou de triplets peut être **En attente**, **Terminée** ou **Remplacée** à la suite d’une modification ultérieure.

Les alias enregistrés sont conservés. **Actif** indique que la variante est mentionnée ; **Sans mention**, qu’elle n’apparaît plus. **À vérifier** signale des mentions obsolètes et **Conflit de types**, des types d’entités incompatibles. Les résultats antérieurs à l’historique sont conservés sans vérification jusqu’à ce que le texte change. Parmi les anciennes relations, il est impossible de distinguer celles que vous avez ajoutées manuellement.

Dans Pro, spaCy peut actualiser automatiquement les entités sur cet appareil. Lite n’envoie jamais de texte automatiquement pour ces mises à jour. Dans les deux versions, choisissez **Vérifier l’envoi** et contrôlez la page ou le document, l’extraction, le fournisseur et le modèle. **Confirmer l’envoi** autorise uniquement cet envoi externe. En cas d’échec, l’application ne change pas automatiquement de fournisseur ou de modèle.

Dans **Laboratoire → Alias**, utilisez **Type d’entité des alias** pour filtrer les alias enregistrés sans modifier les suggestions. La variante et le nom canonique comptent tous les deux. Un alias peut figurer sous plusieurs types. **Autres / sans type** regroupe les alias sans correspondance avec les huit catégories de l’archive.

**Suggestions** est une seule liste avec les groupes de tous les types d’entité, et chaque groupe indique le sien. Dans **Type d’entité des suggestions**, laissez **Tous les types** (l’option initiale, dont le chargement peut être plus long) ou choisissez l’un des huit : **Personnes**, **Lieux**, **Organisations**, **Dates**, **Années**, **Mois**, **Jours** ou **Heures**. Ce filtre est indépendant : il ne change ni celui des alias enregistrés ni la catégorie de référence choisie en haut dans **Type d’entité**. Les actions dépendent du type du groupe : dans **Personnes**, vous pouvez retirer des noms ou ajouter des variantes ; dans les autres types, vous pouvez **Fusionner** ou **Écarter** chaque nom séparément.

Un alias s’applique à la **variante**, pas au **nom canonique**. Une variante qui désigne aussi un autre type d’entité ne peut pas être fusionnée, car cela modifierait la lecture des autres mentions. Un nom canonique déjà utilisé pour une organisation et un lieu peut recevoir des variantes propres à l’organisation. Le choix d’un autre nom canonique déclenche une nouvelle vérification.

**Vérifier un sigle possible.** Dans **Organisations**, une ligne marquée **Sigle possible** dans **Suggestions** propose qu’un sigle et un nom complet désignent la même organisation, par exemple **CGT** et **Confederación General del Trabajo**. Elle n’apparaît que si les initiales concordent et si les deux noms partagent aussi des documents ou des entités liées.

1. Dans le champ de recherche de **Suggestions**, saisissez le sigle ou le nom complet : l’un comme l’autre permet de trouver la ligne.
2. Examinez les éléments : initiales concordantes, documents partagés, entités liées en commun, périodes et autres significations possibles. Le score est un repère, pas une probabilité.
3. Vérifiez dans les documents qu’il s’agit de la même organisation. Un même sigle peut en désigner plusieurs.
4. Cliquez sur **Vérifier la fusion** pour ouvrir la même boîte de dialogue **Fusionner des groupes**, expliquée ci-dessous, ou sur **Écarter le rapprochement** si ce n’est pas le cas.

Rien n’est fusionné automatiquement : l’enregistrement n’a lieu que lorsque vous confirmez dans cette boîte de dialogue. **Aucune période à comparer** est une information neutre : elle n’augmente ni ne diminue le score.

**Fusionner des groupes qui désignent la même entité.** Un sigle et son nom complet peuvent se trouver dans des groupes séparés. Par exemple, pour réunir **CGT** et **Confederación General del Trabajo** :

1. Dans **Suggestions**, ouvrez le groupe de l’organisation et cliquez sur **Fusionner des groupes**.
2. Dans **Rechercher des groupes**, saisissez `Confederación General del Trabajo`. La recherche parcourt toutes les pages et ne propose que des groupes du même type d’entité. Cliquez sur **Ajouter** pour chaque groupe concerné.
3. Choisissez un seul **Nom canonique**, par exemple **Confederación General del Trabajo**.
4. Vérifiez les deux listes : **Variantes à fusionner** et **En attente : non fusionnées**. Les variantes en attente sont affichées pour information, mais elles ne sont pas fusionnées automatiquement.
5. Cliquez sur **Fusionner les variantes**. Rien n’est enregistré avant cela ; **Annuler** ferme sans rien changer.

> **Ne fusionnez pas par accident une section régionale avec la centrale.** Rechercher `CGT` peut aussi afficher **CGT Regional Mar del Plata**, qui est une autre organisation : ne l’ajoutez pas ou, si elle figure déjà parmi les **Groupes sélectionnés**, cliquez sur **Retirer**. Lisez le nom complet de chaque groupe avant de confirmer et, si vous ne savez pas quelle organisation désigne un sigle, vérifiez dans les documents. Les différentes graphies de la section régionale se fusionnent à part, sous leur propre nom canonique.

Une variante reste en attente, par exemple, si vous avez déjà écarté ce rapprochement, si elle correspond à un autre nom de référence ou, dans **Lieux**, si elle désigne un autre lieu ou si plusieurs lieux portent ce nom. Si aucune variante pouvant être fusionnée ne relie deux groupes différents, il n’y a rien à confirmer. Si l’archive a changé depuis l’aperçu, rien n’est enregistré et vous devez vérifier de nouveau la sélection. Pour annuler une fusion, supprimez ses alias dans **Alias d’entités**.

L’onglet **Carte** affiche les lieux associés au document. Vous pouvez sélectionner un marqueur, ajuster l’emplacement et l’enregistrer, ou le réinitialiser lorsque c’est possible. Afficher la carte et rechercher des lieux nécessite Internet. Vérifiez que chaque lieu correspond à la source.

### 8.3. Analyse textuelle d’une collection

Dans une collection, ouvrez le panneau latéral avec **Afficher l’analyse textuelle**. Ce panneau compte les mots des textes reconnus et des transcriptions enregistrées et dessine les relations déjà extraites ; il ne produit pas de résumés et n’interprète pas les documents.

![Détail de l’analyse textuelle d’une collection : nuage de mots, graphique des fréquences et onglets Visualisation et Paramètres.](images/EntropIA-Analisis-detalle.webp)

- **Visualisation :** nuage **Les N mots les plus fréquents** et graphique **Les 20 mots les plus fréquents**. Chaque graphique peut être téléchargé en PNG.
- **Phrases :** phrases fréquentes, mots associés et arbre de mots ; voir [8.5](#frases).
- **Relations 3D :** graphe des relations de la collection ; voir [8.4](#relaciones-3d).
- **Paramètres :** dans **Visualisation du texte**, choisir entre 20 et 100 termes pour le nuage (50 au départ) et ajouter des **Mots vides personnalisés** séparés par des espaces, des virgules ou des points-virgules ; dans **Relations 3D**, régler ce qu’affiche le graphe et la façon dont il est dessiné ([8.4](#relaciones-3d)). Ces préférences sont conservées par collection sur cet ordinateur.
- **Masquer l’analyse textuelle :** fermer le panneau.

S’il n’y a pas encore de texte reconnu ni de transcriptions, la collection n’a pas de mots à compter. Vérifiez d’abord le texte de ses documents. Le comptage utilise les textes enregistrés sur cet ordinateur et ne nécessite pas de clé d’IA.

**Lecture recommandée :** un grand mot apparaît souvent ; ce n’est pas forcément l’idée la plus importante. Consultez **Paramètres** pour exclure les mots vides de sens et comparez les résultats avec des documents concrets. Les erreurs d’OCR comptent aussi comme des mots.

<a id="relaciones-3d"></a>
### 8.4. Relations 3D d’une collection

L’onglet **Relations 3D** du panneau d’analyse dessine, en trois dimensions, les triplets de la collection : chaque nom (sujet ou objet) est un point et chaque relation une ligne portant son lien. Un même nom écrit avec d’autres majuscules ou d’autres espaces compte comme un seul point, et les [alias](#alias-de-entidades) sont dessinés sous leur nom canonique.

1. Extrayez d’abord les relations : **TRIPLET** dans chaque document ou **Triplets** dans [un lot](#capitulo-14-procesamiento-por-lotes). Sans triplets, l’onglet indique **Aucune relation pour l’instant**.
2. Ouvrez la collection, cliquez sur **Afficher l’analyse textuelle** et choisissez **Relations 3D**. En haut s’affiche le nombre de noms et de relations. Le réseau s’affiche d’abord cadré en entier et s’adapte au panneau ; **Élargir le panneau à toute la largeur** lui donne toute la fenêtre et **Revenir à la demi-largeur** le rétablit.
3. Faites glisser pour faire pivoter le graphe et utilisez la molette de la souris pour vous rapprocher. Survolez un point ou une ligne avec le curseur pour le lire. Une relation que le texte répète indique combien de fois (**×3**).
4. Cliquez sur un point pour ouvrir son détail : le nom et ses liens sont mis en évidence, et **Relations** liste ses triplets, séparés en **Dans le graphe** et **Non tracées dans le graphe** (celles qu’un maximum ou un filtre de **Paramètres** a laissées de côté ; on peut tout de même les ouvrir). **Ajouter toutes ses relations au graphe** ajoute celles de ce nom qui étaient masquées et **Revenir au graphe filtré** les retire.
5. Pour aller au texte : **Voir où il apparaît dans le texte** (sur un nom), **Voir cette relation dans le texte** (sur une ligne) ou **Ouvrir le passage avec cette relation surlignée** (sur un triplet de la liste). Le document s’ouvre avec la phrase surlignée ([8.2](#capitulo-8-analizar-documentos-y-colecciones)) et, avec **← Retour**, vous revenez au graphe là où vous l’aviez laissé. **Fermer les détails** revient au réseau complet.
6. **Enregistrer le graphe pour Gephi (.gexf)** télécharge le réseau visible sous forme de fichier GEXF, pour l’analyser dans [Gephi](https://gephi.org) ou dans un autre outil d’analyse de réseaux.

**Ajuster le réseau.** Dans **Paramètres → Relations 3D** (les changements n’affectent que l’affichage ; les entités et relations enregistrées ne changent pas ; **Rétablir les valeurs par défaut** revient au départ) :

| Groupe | Réglages |
|---|---|
| **Ce qui est affiché** | **Nombre maximal d’entités visibles**, **Nombre maximal de relations visibles**, **Connexions minimales par entité**, **Apparitions minimales comme sujet** et **comme objet**, **Répétitions minimales par relation**, **Inclure les nœuds isolés**. Chaque entité retenue l’est avec toutes ses relations ; s’il faut couper, les plus connectées passent en premier. |
| **Apparence** | **Taille des nœuds**, **Opacité des relations**, **Afficher les flèches**, **Afficher le lien au survol**. |
| **Exploration** | **Distance entre nœuds connectés**, **Force de répulsion**, **Temps de stabilisation (secondes)**, **Rotation automatique** et **Algorithme de disposition** : **Forces** (la disposition générale), **Communautés** (les entités très connectées s’écartent et leurs voisins se regroupent autour) ou **Hiérarchie radiale** (des anneaux partant des sujets qui lancent les relations vers les objets qui les reçoivent). |

Lorsqu’un réglage masque des noms, le graphe l’indique (par exemple, **12 noms sont masqués par les seuils minimaux**). Le graphe utilise les triplets enregistrés sur cet ordinateur et ne nécessite pas de clé pour être dessiné. Les relations sont des propositions du modèle : corrigez-les dans **Analyse → Triplets sémantiques** de chaque document et rouvrez l’onglet.

<a id="frases"></a>
### 8.5. Phrases et mots associés

L’onglet **Phrases** de l’analyse textuelle travaille sur le même texte que le nuage de mots, sur cet ordinateur et sans clés :

- **Phrases fréquentes :** les suites de mots les plus répétées dans la collection. **Mots par phrase** en choisit la longueur, de 2 à 5. Si rien ne se répète avec cette longueur, c’est indiqué.
- **Un mot en contexte :** saisissez un **Mot** (par exemple `guerra`).
  - **Mots associés** liste ceux qui apparaissent près de lui plus souvent que le hasard ne le laisserait attendre, avec le nombre de fois où ils apparaissent à proximité et leur score **G²** (log-vraisemblance) : plus il est élevé, plus l’association est forte.
  - **Arbre de mots** montre ce qui vient **Après** ou **Avant** ce mot, ramifié par fréquence : cela sert à voir ses usages et ses formules habituelles.

Les **Mots vides personnalisés** de **Paramètres** sont aussi exclus ici. Comme dans le nuage, les erreurs d’OCR comptent comme des mots et une association forte est un indice pour lire les sources, pas une conclusion.

---

<a id="capitulo-9-notas-y-topicos"></a>
## Chapitre 9. Notes et thèmes

### 9.1. Classer avec des thèmes

Dans **Notes**, utilisez **Thèmes** pour attribuer des mots-clés au document, comme `censo`, `trabajo` ou `vida cotidiana`. Saisissez un thème et validez-le avec Enter ou une virgule. Vous pouvez choisir des suggestions existantes et retirer un thème avec la commande correspondante.

### 9.2. Créer et modifier des notes

![Détail des Notes d’un document : champ des thèmes, éditeur avec mise en forme et dictée, bouton d’enregistrement et liste des notes.](images/EntropIA-Notas-detalle.webp)

1. Ouvrez la page ou le fichier auquel se rapporte votre observation.
2. Dans **Notes**, repérez l’éditeur sous l’en-tête **Ajouter une note** ; il est déjà ouvert, inutile de cliquer sur ce titre.
3. Écrivez dans **Écrivez une note...** et utilisez l’éditeur pour appliquer le gras, l’italique, des titres, des listes, des citations ou des liens.
4. Cliquez sur **Enregistrer la note**.
5. Pour lire une note antérieure, ouvrez-la dans la liste. **Modifier la note** permet de la changer ; **Supprimer la note** demande une confirmation.

La nouvelle note est associée à la page ou au fichier actif ; ce n’est qu’en l’absence de sélection qu’elle reste rattachée au document. Les thèmes classent le document. Lorsque vous changez de page, consultez ses notes. Pour dicter, cliquez sur **Démarrer la dictée** ; il vous faut l’autorisation du micro et, dans Lite, AssemblyAI configuré (dans Pro, le moteur du **Mode STT**). Les notes nécessitent **Enregistrer la note**, contrairement à l’enregistrement automatique du manuscrit.

### 9.3. Réutiliser des notes en écrivant

Dans **Écriture → Notes**, recherchez une note, ouvrez-la et vérifiez son origine. **Insérer comme texte** copie le contenu comme texte indépendant. **Insérer comme lien** ajoute un lien pour la consulter de nouveau. Le panneau recherche les notes de tous vos documents ; il ne permet pas de limiter la recherche aux collections d’un manuscrit.

Si la note liée change ou disparaît, Écriture affiche son état et conserve le texte du manuscrit. Si la note n’existe plus, le lien ne peut pas l’ouvrir.

Vous pouvez aussi sélectionner une phrase du manuscrit et utiliser **Enregistrer la sélection comme note** ; vous choisissez ensuite le document auquel elle se rapporte. Cette action crée une note, pas une citation bibliographique.

---

<a id="capitulo-10-investigacion"></a>
## Chapitre 10. Enquête

**Enquêter** permet de poser une question, de choisir où chercher — vos collections, votre Bibliothèque Zotero ou les deux — et d’obtenir un rapport accompagné de ses sources. C’est différent d’une recherche par mot et du chat bref du chapitre 13.

![Parcours général des sources et des notes jusqu’à l’écriture.](images/05-investigar-y-escribir.svg)

### 10.1. Créer une enquête

![Capture d’Enquêter : les enquêtes précédentes à gauche et le formulaire Nouvelle enquête avec Modèle, Rechercher dans et Périmètre des collections à droite.](images/EntropIA-Agente.webp)

1. Dans la barre supérieure, ouvrez **Agent d’enquête** ; la page s’intitule **Enquêter**.
2. Dans **Nouvelle enquête**, saisissez une question précise et, si vous le souhaitez, un titre.
3. Dans **Modèle**, gardez le modèle général d’OpenRouter ou cherchez-en un autre dans la liste : la liste vide montre d’abord les modèles suggérés et la frappe filtre tout le catalogue d’OpenRouter par identifiant et par nom, jusqu’à 50 correspondances. Les flèches parcourent les options, **Enter** choisit et **Esc** revient à la valeur précédente. Seul un modèle du catalogue peut être choisi. Le travail conserve ce modèle à toutes ses étapes et l’en-tête de l’enquête l’affiche. Il utilise toujours OpenRouter, aussi dans Pro. Le catalogue nécessite la clé OpenRouter enregistrée ; sans elle, le champ indique comment aller dans **Paramètres**.
4. Dans **Rechercher dans**, choisissez **Corpus** (vos collections), **Bibliothèque** (les œuvres Zotero synchronisées, voir [12.4](#biblioteca)) ou **Les deux**. Avec Bibliothèque, le menu **Bibliothèques Zotero** permet de choisir lesquelles utiliser.
5. Si vous cherchez dans le corpus, ouvrez **Périmètre des collections**. EntropIA propose les collections qui ont déjà des fragments ; vérifiez la sélection, ajoutez ou retirez des collections et utilisez **Tout sélectionner** si besoin.
6. Cliquez sur **Enquêter**. Le travail s’ouvre automatiquement pour suivre le processus. Vous pourrez ensuite le reprendre depuis **Enquêter → Précédentes**, en sélectionnant sa carte.

Préparez au préalable le texte et les fragments de vos documents. Le périmètre doit inclure des documents traités : **si toutes les collections sélectionnées ont zéro fragment, l’enquête ne démarre pas**, et avec **Bibliothèque**, il faut au moins une bibliothèque synchronisée et choisie. Si seule une partie des documents est traitée, examinez les lacunes de couverture du rapport.

### 10.2. Suivre le processus

Pendant le travail, la vue peut vous demander d’intervenir :

- **Questions avant de rédiger le rapport :** répondez à au moins une ; celles laissées vides restent sans réponse. **Modifier le protocole** permet d’ajuster **Hypothèse**, **Périmètre** et **Critères de clôture**. Si vous modifiez le protocole, remplissez les trois rubriques et au moins un critère, un par ligne. Cliquez sur **Répondre et continuer**.
- **Recherches avant d’aller au corpus :** examinez séparément **Recherches** et **Requêtes bibliographiques**. **Approuver et chercher** accepte le plan ; **Modifier les recherches** permet de modifier une requête par ligne et **Enregistrer et chercher** lance le plan modifié.
- **Pause → Ajuster le budget :** permet de modifier **Appels au LLM** et **Coût maximal**. Ils ne peuvent pas être inférieurs à ce qui a déjà été consommé. Un coût vide signifie **Sans plafond**. Cliquez sur **Enregistrer le budget**, puis sur **Continuer**.
- **L’enquête s’est arrêtée à cause d’une erreur :** si une étape échoue, le travail est mis en pause et affiche le message tel que le moteur l’a donné. **Réessayer** le reprend à partir de cette étape. Lorsqu’un lot d’archives est trop volumineux, le moteur le relance de lui-même avec moins de texte ; l’activité de l’enquête l’indique sur une ligne, et ce n’est pas une limite du rapport.
- **Annuler** arrête le travail, mais ne le supprime pas. La pause ou l’annulation peut attendre la fin de l’étape en cours. À la réouverture de l’application, les travaux qui étaient en cours d’exécution sont mis en pause et nécessitent **Continuer**.

**Portée du plan :** les recherches dans le corpus se limitent aux collections choisies. Les **Requêtes bibliographiques** peuvent interroger Zotero en local et **OpenAlex par Internet** ; elles obtiennent des métadonnées bibliographiques, pas le texte intégral des œuvres. Si vous ne voulez pas les exécuter, videz ce champ avant **Enregistrer et chercher**.

Dans Lite comme dans Pro, **Enquêter** nécessite Internet et OpenRouter ; il n’utilise ni le modèle local de Pro ni le secours Vercel. Si vous avez choisi des collections à la main, leur [Contexte pour l’IA](#contexto-ia) est ajouté à la question. La question, les réponses de cadrage, le contexte reçu du Chat et les passages utilisés peuvent être envoyés au fournisseur. Les requêtes bibliographiques partent aussi vers OpenAlex. Examinez le plan avant de l’approuver si vous travaillez sur des documents sensibles.

### 10.3. Lire et vérifier le rapport

![Capture d’un rapport d’Enquête : couverture par collection, avertissement sur ses limites, cadrage convenu et une source ouverte à droite avec le passage cité.](images/EntropIA-Investigacion.webp)

Le rapport peut comprendre la problématique, la couverture par collection, les constats, les limites et les **Sources citées**. Lisez les avertissements concernant des sources sans texte ou une couverture insuffisante.

Si une étape s’est mal passée, le rapport le signale en termes simples en nommant l’étape (**Planification de l’enquête**, **Lecture des documents**, **Lecture de la bibliographie**, **Rédaction des sections**, **Vérification des affirmations**…) : par exemple, que la réponse du modèle a été tronquée pour cause de longueur — et qu’il vaut mieux augmenter le **Plafond de sortie** dans **Paramètres → Agent** — ou qu’il a renvoyé un format que le programme ne comprend pas — et qu’il vaut mieux essayer un modèle plus performant. Cette partie du rapport peut être incomplète. **Détail technique** affiche le message d’origine.

1. Sélectionnez une citation `[n]` pour lire le passage et les données de la source.
2. Utilisez **Ouvrir le document** pour revenir au document local lorsque c’est possible.
3. Comparez l’affirmation avec la page, l’audio ou le texte d’origine. Une citation ne garantit pas que le rapport a bien interprété la source.
4. **Modifier → Enregistrer** change la section manuellement. Elle est alors marquée **Modifié par l’historien : le texte n’est pas passé par la vérification**.
5. **Réécrire** ouvre **Consigne pour le rédacteur**. À l’envoi de l’instruction, une réponse valide remplace la section ; il n’y a pas d’acceptation ultérieure comme dans l’agent d’Écriture. Relisez le texte obtenu.

> **Attention :** une réécriture utilise les preuves du rapport, n’intègre pas de nouvelles sources et **ajoute un coût même si le budget était déjà épuisé**. Téléchargez une copie au préalable si vous voulez conserver la rédaction précédente.

À la création de l’enquête, il n’y a ni sélecteur de projet ni budget initial : les limites s’ajustent ensuite, lors de la pause. Le périmètre des collections s’applique au corpus ; il ne faut pas le confondre avec la Bibliothèque ni avec les requêtes bibliographiques du plan.

### 10.4. Enregistrer ou supprimer une enquête

Dans l’en-tête du rapport, cliquez sur **Télécharger** et choisissez Markdown, HTML ou Word (`.docx`) ; le PDF n’est pas proposé. Pour revenir à un travail, ouvrez sa carte dans **Précédentes**. **Supprimer l’enquête → Supprimer** efface le rapport et ses informations associées sans possibilité d’annulation ; s’il est encore en cours, annulez-le d’abord. Conservez un téléchargement avant de le supprimer.

Avec la [synchronisation](#capitulo-15-sincronizacion-y-nube) activée et l’option **Tout**, les enquêtes terminées ou en échec voyagent vers vos autres ordinateurs avec leur rapport ; celles qui sont encore en cours restent sur l’ordinateur où elles s’exécutent. Supprimer une enquête synchronisée la supprime aussi sur les autres ordinateurs.

---

<a id="capitulo-11-escritura"></a>
## Chapitre 11. Écriture

**Écriture** sert à rédiger un manuscrit et à consulter vos documents, votre bibliothèque Zotero, les notes et l’aide contextuelle depuis un même espace.

### 11.1. Créer et ouvrir un manuscrit

![Capture d’Écriture : liste des manuscrits existants et bouton Nouveau document dans le coin supérieur droit.](images/EntropIA-Escritura.webp)

1. Ouvrez **Écriture** depuis la barre supérieure. Si elle est déjà ouverte dans un autre onglet, EntropIA vous amène à cet onglet.
2. Depuis la liste, cliquez sur **Nouveau document** pour créer et ouvrir un manuscrit. Pour en poursuivre un existant, choisissez sa carte au lieu d’en créer un autre.
3. Saisissez le titre en haut et validez-le avec Enter ou en quittant le champ.

L’accès **Accueil → Écrire** peut réutiliser le manuscrit ouvert s’il est encore vide et porte le titre par défaut. **Nouveau document** dans la liste d’Écriture en crée bien un autre.

La vue actuelle n’importe pas un DOCX ou un Markdown comme manuscrit. Si vous avez déjà du texte dans un autre fichier, vous pouvez le copier et le coller dans un nouveau document.

### 11.2. Écrire et naviguer

![Capture d’un manuscrit : Plan à gauche, éditeur au centre, état Enregistré et panneau de recherche avec l’onglet Corpus et une recherche.](images/EntropIA-Escrito.webp)

L’espace réunit le **Plan**, le manuscrit et le panneau de recherche. Utilisez **Afficher ou masquer le plan** et **Afficher ou masquer le panneau de recherche**, ou faites glisser leurs séparateurs. Si la largeur manque, le plan peut se fermer automatiquement. **Retour aux documents** revient à la liste et **Plus d’outils** affiche les options qui ne tiennent pas dans la barre.

- L’éditeur permet d’appliquer une mise en forme, des titres, des listes, des citations en bloc, des notes de bas de page, des liens, des tableaux, des images et l’alignement.
- **Rechercher :** dans le manuscrit, Ctrl+F ouvre ou ferme la recherche. Enter/Shift+Enter parcourent les correspondances ; **Remplacer par**, **Remplacer** et **Tout remplacer** permettent de les modifier. Esc ferme.
- **Images :** utilisez **Insérer une image**, collez ou faites glisser un PNG, JPG/JPEG ou GIF. Sélectionnez l’image pour l’aligner, la redimensionner et remplir le **Texte alternatif**. La **Légende** est un texte visible en dessous, distinct de la description alternative.
- **Tableaux :** depuis **Contrôles du tableau**, ajoutez ou retirez des lignes et des colonnes, ou choisissez **Supprimer le tableau**.
- Le **Plan** affiche les titres de niveau 1 à 3. Sélectionnez-en un pour sauter à cette section ; vous pouvez changer son titre, la déplacer, en ajouter une autre en dessous ou la supprimer avec son contenu.
- **Dictée :** placez le curseur avant de la lancer ; le résultat est inséré à cet endroit ou remplace la sélection. Elle requiert l’autorisation du microphone et, dans Lite, AssemblyAI et Internet ; dans Pro, elle utilise le moteur du **Mode STT**. Elle peut être annulée comme une modification normale.

### 11.3. Enregistrement automatique, révisions et historique des versions

Le manuscrit est enregistré automatiquement ; il n’y a pas de bouton pour l’enregistrer manuellement. La barre affiche **Enregistré**, **Enregistrement**, **Modifications non enregistrées** ou **Échec de l’enregistrement**. Lorsque vous changez de document, quittez Écriture ou fermez son onglet, EntropIA tente d’enregistrer ce qui est en attente. Attendez tout de même de voir **Enregistré** avant de fermer l’application. Le nombre à côté de **Révision** compte les modifications enregistrées. Si l’enregistrement échoue, utilisez **Réessayer** lorsqu’il apparaît et conservez une copie du texte important avant de fermer.

<a id="historial-de-versiones"></a>
En outre, Écriture conserve des versions antérieures du manuscrit : une toutes les dix minutes de travail, une autre avant de recevoir des modifications d’un autre compte et une autre avant une restauration. Les 50 plus récentes de chaque manuscrit sont conservées.

1. Le manuscrit ouvert, cliquez sur **Historique des versions** dans la barre (l’icône d’horloge).
2. La liste affiche chaque version avec sa date et son motif : **Enregistrement automatique**, **Avant les modifications d’un autre compte** ou **Avant de restaurer une autre version**.
3. Choisissez-en une pour la lire. L’aperçu est en lecture seule.
4. Si vous voulez revenir à ce texte, cliquez sur **Restaurer cette version**. Rien n’est perdu : ce que vous aviez auparavant est conservé comme une autre version.

**Restaurer une seule section.** Si vous ne voulez récupérer qu’une section, choisissez-la dans le menu **Section** de l’historique (les sections sont les titres du **Plan** ; **Toutes les sections** revient à la liste complète). La liste se réduit aux versions qui ont modifié cette section — si aucune ne l’a modifiée, le message **Aucune version n’a modifié cette section** s’affiche. Choisissez une version et cliquez sur **Restaurer uniquement cette section** : seule cette section revient à son état antérieur et le reste du manuscrit reste inchangé. Ce qui change est conservé comme une autre version. Si la section n’existe plus dans la version ou dans le manuscrit actuel, EntropIA le signale et ne restaure rien.

Une restauration est une modification comme une autre : si le manuscrit est synchronisé ou partagé, elle parvient à vos autres ordinateurs et à l’autre compte. Si vous avez supprimé un manuscrit, il passe dans la **Corbeille** (au bas de la liste d’Écriture) avec son contenu et son historique, et vous pouvez le récupérer avec **Restaurer** ([11.6](#capitulo-11-escritura)) ; seule la suppression définitive depuis la Corbeille est irréversible.

### 11.4. Consulter vos documents et citer une source

Avec un manuscrit ouvert, affichez le panneau de recherche et choisissez **Corpus → Rechercher dans le corpus**. La recherche porte localement sur le texte déjà reconnu et les transcriptions, sans exécuter d’OCR ni appeler l’IA à chaque recherche. Elle affiche jusqu’à 20 résultats et n’a pas de sélecteur de collections. **Inclure les correspondances approximatives** admet des variantes d’écriture.

Placez le curseur là où vous voulez citer, ouvrez un résultat, choisissez **Fichier/Fichiers** ou la page — s’il n’y en a qu’une, elle s’ouvre directement — et sélectionnez le passage dans le texte. Cliquez sur **Insérer comme citation**. Le bouton nécessite un manuscrit ouvert et une sélection valide. Si la sélection ne peut pas être localisée, marquez de nouveau un passage ; aucune citation vers un autre texte n’est insérée par approximation.

La citation conserve le lien avec le document et le passage. Si la source change, EntropIA vous avertit et ne surligne pas un texte différent comme s’il s’agissait du fragment d’origine. Lorsque vous téléchargez le manuscrit (Markdown, HTML ou Word), chaque citation du corpus inclut le nom de sa collection et, à la fin du fichier (après la bibliographie, si vous l’avez incluse), la section **Sources citées** est ajoutée avec les documents du corpus cités (titre, collection et pages). Pour ajouter une référence bibliographique de Zotero, suivez le [chapitre 12](#capitulo-12-zotero).

### 11.5. Utiliser les notes, l’agent et l’exportation

Les six onglets du panneau sont **Corpus**, **Zotero**, **Œuvres**, **Notes**, **Agent** et **Exporter**. **Zotero** et **Œuvres** sont expliqués au [chapitre 12](#capitulo-12-zotero). **Notes** permet de retrouver les notes associées à vos documents et de les insérer comme texte ou comme lien. **Agent** travaille sur une sélection et est expliqué au [chapitre 13](#capitulo-13-chat-y-agentes-de-entropia). **Exporter** configure le format des citations et de la bibliographie ; le bouton **Télécharger** se trouve dans la barre du manuscrit.

**Exporter → Statistiques** affiche les mots, les caractères avec et sans espaces, les paragraphes et les notes de bas de page ; les mots du corps n’incluent pas le contenu de ces notes. Pour obtenir le fichier, cliquez sur **Télécharger** dans la barre du manuscrit, choisissez le format et l’emplacement d’enregistrement.

Le panneau appelé **Recherche** dans Écriture contient ces six onglets ; ce n’est pas l’écran indépendant **Enquêter**.

### 11.6. Supprimer un manuscrit

Pour supprimer un manuscrit, revenez à la liste d’Écriture, utilisez son action **Supprimer** et confirmez. Le document passe dans la **Corbeille**, au bas de la liste, avec son contenu, ses versions et son historique. Ouvrez **Corbeille** pour voir les manuscrits supprimés et utilisez **Restaurer** pour en remettre un dans la liste. Seule la suppression définitive depuis la Corbeille est irréversible.

### 11.7. Synchronisation du manuscrit

Avec la [synchronisation](#capitulo-15-sincronizacion-y-nube) active, les manuscrits voyagent entre les ordinateurs de votre compte avec leurs images. Si vous avez modifié le même manuscrit sur deux ordinateurs avant de synchroniser, EntropIA conserve les deux versions : l’autre reste un manuscrit à part, marqué **Copie de conflit**, pour que vous choisissiez le texte à garder. Sans synchronisation, le manuscrit reste sur cet ordinateur ; téléchargez-en une copie si vous devez le déplacer.

Il n’est pas nécessaire d’aller dans les Paramètres pour synchroniser un manuscrit : le bouton **Synchroniser maintenant** (deux flèches en cercle) apparaît dans la liste d’Écriture et dans la barre du manuscrit. Il tourne pendant qu’il travaille et, si une version plus récente est arrivée et que vous n’avez rien écrit entre-temps, il l’affiche sur place. Avec la **Synchronisation automatique** active, un manuscrit ouvert envoie ce qui est enregistré au bout de quelques secondes et cherche les modifications de l’autre compte toutes les 30 secondes. Si la synchronisation est désactivée, le bouton n’apparaît pas. La liste signale aussi **Synchronisation en attente** lorsqu’il reste des modifications ou des images à envoyer ou à recevoir.

<a id="compartir-manuscrito"></a>
### 11.8. Partager un manuscrit avec un autre compte

Pour écrire à deux, chaque personne utilise son propre compte de synchronisation et vous partagez le même manuscrit.

1. Le manuscrit ouvert, cliquez sur **Partager ou envoyer vers mon site** dans la barre (l’icône d’avion en papier) et choisissez **Partager avec un autre compte**.
2. Saisissez l’adresse e-mail du compte EntropIA de l’autre personne et cliquez sur **Partager**.
3. L’autre personne le reçoit à sa prochaine synchronisation. Dans la liste d’Écriture, les manuscrits partagés portent la marque **Partagé**.

À partir de là, ce que chacun écrit parvient à l’autre lors de la synchronisation. Mieux vaut ne pas modifier le même paragraphe en même temps : si vous modifiez tous deux le manuscrit entre une synchronisation et la suivante, l’autre version est conservée comme manuscrit à part, comme entre vos ordinateurs. Avant d’appliquer les modifications reçues, l’[historique des versions](#historial-de-versiones) conserve ce que vous aviez. Envoyer le manuscrit à la corbeille l’y envoie pour vous deux.

- **Retirer :** la personne qui a partagé peut retirer quelqu’un ; cette personne conserve sa copie, mais cesse de recevoir les modifications.
- **Ne plus recevoir les modifications :** la personne qui a reçu le manuscrit peut se retirer d’elle-même, avec le même résultat.

Les collections auxquelles le manuscrit est lié ne sont pas partagées : chacun ne voit que les siennes. Une citation d’un document que l’autre personne n’a pas s’affiche avec le texte cité et l’avertissement de source indisponible. Si l’un de vous met EntropIA à jour, l’autre doit aussi le mettre à jour pour continuer à synchroniser.

<a id="enviar-a-hlab"></a>
### 11.9. Envoyer un manuscrit au blog de hlab.com.ar

Cette option est destinée à l’équipe de HLab : elle envoie le manuscrit au blog de hlab.com.ar sans copier-coller.

1. Cliquez sur **Partager ou envoyer vers mon site** dans la barre du manuscrit et choisissez **Envoyer vers mon site**. La première fois, connectez votre compte EntropIA Web.
2. Dans **Vers quel site l’envoyer ?**, choisissez **Blog du HLab**. L’option n’apparaît que si votre compte est administrateur du site : aucune clé n’est nécessaire.
3. Cliquez sur **Envoyer vers mon site**. Une fois terminé, **Voir le rendu** ouvre l’article tel qu’il sera lu, avec **Editar o publicar** pour aller au panneau du site.

Le premier envoi arrive comme **brouillon masqué** : personne ne le voit tant qu’il n’est pas publié depuis le panneau du site, où l’on choisit aussi la catégorie et l’image. Si vous renvoyez le même manuscrit, le titre et le texte sont mis à jour ; s’il était déjà publié, la modification est mise en ligne immédiatement. Les citations sont envoyées comme notes de bas de page, comme dans le téléchargement HTML. Le site ne conserve pas l’alignement des paragraphes.

<a id="publicar-en-mi-sitio"></a>
### 11.10. Publier un manuscrit sur votre site EntropIA Web

Cette option sert à montrer les résultats de votre recherche sur votre propre site, sans copier-coller. Il faut un compte EntropIA Web, qui est gratuit.

1. Cliquez sur **Partager ou envoyer vers mon site** dans la barre du manuscrit et choisissez **Envoyer vers mon site**.
2. La première fois, cliquez sur **Créer le compte et continuer** ou, si vous avez déjà un compte EntropIA Web, sur **J’ai déjà un compte**. Une fenêtre s’ouvre dans EntropIA : saisissez vos informations et approuvez la connexion. EntropIA vous indique que vous êtes connecté.
3. Dans **Vers quel site l’envoyer ?**, choisissez l’un des vôtres ou **Créer un nouveau site** et écrivez son nom.
4. Cliquez sur **Envoyer vers mon site**. Une fois l’envoi terminé, **Voir le rendu** ouvre le chapitre tel qu’il sera lu, avec **Editar esta página** pour le modifier ou l’afficher au public.

Le manuscrit arrive comme **chapitre masqué** : personne ne le voit tant que vous ne l’avez pas publié sur le web. Si vous le renvoyez vers le même site, ce chapitre est mis à jour ; s’il était déjà publié, la modification est mise en ligne immédiatement. Les citations sont envoyées comme notes de bas de page, comme dans le téléchargement HTML.

---

<a id="capitulo-12-zotero"></a>
## Chapitre 12. Zotero et Bibliothèque

Zotero fournit des références bibliographiques au manuscrit. EntropIA consulte la bibliothèque locale de Zotero au moyen de sa communication locale ; il n’a pas besoin de votre compte web Zotero. En outre, vous pouvez **synchroniser** une bibliothèque Zotero dans EntropIA : ses œuvres passent dans la section **Bibliothèque**, avec le texte de leurs PDF, et peuvent être recherchées par le sens, consultées dans le Chat et dans Enquêter, et citées à la page près.

### 12.1. Connecter Zotero

1. Ouvrez Zotero sur l’ordinateur.
2. Dans Zotero, allez dans **Édition → Paramètres → Avancés**.
3. Activez **Autoriser les autres applications de cet ordinateur à communiquer avec Zotero**.
4. Revenez à EntropIA, créez ou ouvrez un manuscrit dans **Écriture**, affichez le panneau de recherche et choisissez **Zotero**. La connexion commence à l’ouverture de cet onglet.
5. Lorsque Zotero répond, l’onglet affiche des références de la bibliothèque et active **Actualiser**.

Si la connexion ne fonctionne pas, EntropIA indique si Zotero n’a pas autorisé la connexion, n’a pas répondu à temps ou a envoyé une réponse illisible. L’absence de réponse ne prouve pas que Zotero soit fermé ou désinstallé. Il est possible que des références consultées auparavant continuent d’apparaître.

Si vous avez ouvert Zotero après coup, passez à un autre onglet du panneau et revenez à **Zotero** pour vérifier la connexion. La copie locale des métadonnées peut rester visible même si Zotero ne répond pas. **Actualiser** met à jour cette copie ; il ne réécrit pas automatiquement les citations déjà insérées.

**Choisir la bibliothèque.** Le menu **Bibliothèque** de l’onglet affiche **Ma bibliothèque** et celles qu’EntropIA connaît déjà parce que vous les avez utilisées ou synchronisées. Les groupes apparaissent sous le nom qu’ils ont dans Zotero lorsque Zotero est ouvert ; s’il ne répond pas, ils s’affichent comme `group/` suivi de leur numéro. Pour utiliser un groupe pour la première fois, cliquez sur **Ajouter une bibliothèque**, choisissez le **Type** (**Utilisateur** ou **Groupe**), saisissez son **ID** — le numéro qui figure dans l’adresse du groupe sur zotero.org — et cliquez sur **Ajouter**. EntropIA vérifie que Zotero la possède ; une bibliothèque qui n’a pas pu être vérifiée est marquée **(non vérifiée)**.

### 12.2. Rechercher et citer

![Détail de Zotero dans Écriture : état de la connexion, Actualiser, recherche bibliographique et action Citer sur chaque référence.](images/EntropIA-Zotero-detalle.webp)

1. Placez le curseur là où vous voulez insérer la citation. Dans **Rechercher dans votre bibliothèque Zotero**, saisissez un auteur, un titre ou une année pour filtrer la copie locale. La recherche ne distingue ni les majuscules ni les accents et, avec **Inclure les correspondances approximatives**, elle tolère les fautes de frappe.
2. Enter interroge aussi le moteur de recherche de Zotero, qui peut trouver des œuvres par leur texte indexé ou leurs notes. Si la bibliothèque est [synchronisée dans EntropIA](#biblioteca), des œuvres proches par le sens apparaissent aussi, marquées **Par le sens**, ainsi que des correspondances dans le texte, marquées **Par le contenu**. La liste affiche jusqu’à 200 références ; affinez les requêtes trop larges. Cela n’importe ni n’ouvre leurs PDF.
3. **Voir les détails** affiche les données de l’œuvre : auteurs, publication, date, DOI, ISBN, résumé, collections, marqueurs et pièces jointes. Les marqueurs automatiques de Zotero (ceux qu’ajoutent les convertisseurs ou les bases de données) restent masqués : **Afficher les marqueurs automatiques (N)** les affiche et **Masquer les marqueurs automatiques** les masque de nouveau.
4. Cliquez sur **Citer** (l’icône de guillemets) à côté de l’œuvre : **la citation est insérée immédiatement**.
5. Dans **Ajuster la citation**, remplissez **Localisateur** et **Type de localisateur** : page, chapitre, section, paragraphe, volume, ligne, folio ou note. Cochez **J’ai déjà nommé l’auteur dans ma phrase** le cas échéant et vérifiez l’aperçu. Vous pouvez ajouter **Avant la citation** et **Après la citation**.
6. Vérifiez l’**Aperçu** et cliquez sur **Terminé**. **Annuler** abandonne les réglages en attente, mais ne supprime pas la citation déjà insérée. Pour la modifier plus tard, cliquez sur la citation dans le manuscrit.

Le format de citation est APA ; vous ne pouvez pas choisir un autre style depuis EntropIA. Les œuvres, collections et marqueurs se modifient dans Zotero, pas dans EntropIA. La référence conserve une copie de ses données pour rester dans le manuscrit même si Zotero ne répond plus par la suite.

### 12.3. Inclure la bibliographie

Dans **Écriture → Exporter**, laissez **Inclure la bibliographie** activé si vous voulez que le fichier contienne la liste des œuvres Zotero citées. La bibliographie est construite à partir des références Zotero ; elle ne convertit pas les citations insérées depuis vos documents en références Zotero. Dans tous les formats de téléchargement (Markdown, HTML et Word), les citations du corpus incluent le nom de leur collection et sont regroupées à part, après la bibliographie, dans la section **Sources citées** (avec titre, collection et pages).

<a id="biblioteca"></a>
### 12.4. Synchroniser une bibliothèque et parcourir la Bibliothèque

**Synchroniser** copie dans EntropIA le catalogue d’une bibliothèque Zotero et prépare ses œuvres pour la recherche. Rien n’est modifié dans Zotero.

1. Ouvrez Zotero avec la communication locale activée ([12.1](#capitulo-12-zotero)).
2. Dans **Écriture → Zotero**, choisissez la bibliothèque dans le menu **Bibliothèque** et cliquez sur **Synchroniser la bibliothèque**.
3. L’onglet affiche la progression : **Œuvres** et **Passages** traités, l’œuvre en cours avec sa page et le temps restant estimé. À la fin, il indique **Bibliothèque à jour** ou combien d’œuvres et de pièces jointes nouvelles ont été intégrées. Si certaines œuvres ou certains passages n’ont pas pu être traités, il le signale à part : **Synchronisé, mais le traitement de N œuvres ou passages a échoué**. **Actualiser** renouvelle seulement la liste des références ; il ne relance pas une synchronisation en cours.

La synchronisation travaille en arrière-plan et reprend à la réouverture d’EntropIA ; les œuvres que vous avez ouvertes récemment sont traitées en premier. Pour chaque œuvre, elle lit les PDF joints et les captures web enregistrées : elle utilise le texte numérique du PDF lorsqu’il est lisible et passe à l’OCR les pages numérisées ou au texte illisible (dans Lite, **GLM-OCR** ou **OCRL**, selon **Paramètres → API distantes → OCR de la Bibliothèque** ; dans Pro, toujours OCRL, avec le **Moteur OCRL** choisi). Elle prépare ensuite les œuvres et leurs passages pour la recherche par le sens avec le **modèle d’embeddings** (OpenRouter dans Lite ; dans Pro, celui choisi dans **Embeddings BGE-M3**). S’il manque l’une de ces clés ou le paquet OCRL, la progression indique **en attente** et ce qu’il faut configurer ; le reste continue. Si Zotero cesse de répondre, la synchronisation passe **En pause** et reprend d’elle-même lorsqu’il répond.

**Avec quoi les pages numérisées sont lues.** Dans Lite, **OCR de la Bibliothèque** est réglé au départ sur **OCRH**, distant et payant. Avec **OCRL**, elles sont lues sur votre ordinateur, gratuitement ; s’il manque son paquet, les œuvres qui ont besoin d’OCR attendent et reprennent seules quand vous le téléchargez : elles ne partent jamais dans le cloud à la place. Dans Pro, elles sont lues avec le **Moteur OCRL** choisi, réglé au départ sur PP-OCRv5 Latin ; si vous choisissez celui de Lite, la Bibliothèque continue avec PP-OCRv5 Latin tant qu’il manque son paquet. Changer de moteur ne relit pas ce qui est déjà lu ; les œuvres en attente utilisent le moteur choisi au moment où leur tour arrive.

> **Coûts et confidentialité.** Dans Lite avec OCRH, lire les PDF numérisés d’une grande bibliothèque peut représenter un nombre important de pages payantes chez GLM-OCR, et le texte des œuvres est envoyé à OpenRouter pour calculer leurs embeddings. Dans Pro, avec l’OCR et les embeddings locaux, rien n’est payé ni envoyé, mais traiter une grande bibliothèque prend du temps. Essayez d’abord avec une bibliothèque ou un groupe de petite taille.

> **On ne paie pas deux fois.** Si vous utilisez la [synchronisation](#capitulo-15-sincronizacion-y-nube) avec l’option **Tout** et le même compte sur plusieurs ordinateurs, le texte lu par GLM-OCR et les embeddings qu’un ordinateur a déjà payés voyagent par le cloud d’EntropIA. Un autre ordinateur avec le même Zotero et la même configuration d’OCR et d’embeddings complète **Œuvres** et **Passages** avec ces résultats au lieu de les redemander au fournisseur. Il en va de même pour les embeddings de vos collections. À la première connexion, l’ordinateur attend un moment le cloud avant le premier appel payant.

**Parcourir la Bibliothèque.** Le bouton **Bibliothèque** de la barre supérieure (l’icône de livres) affiche les œuvres synchronisées sous forme de cartes, comme les collections :

- **Choisir la bibliothèque** filtre par bibliothèque Zotero ou affiche **Toutes les bibliothèques**.
- **Choisir l’ordre de tri** trie par **Titre** ou **Récentes**.
- **Rechercher des œuvres** cherche par titre, auteur ou sens.
- Un clic sur une œuvre l’ouvre avec trois onglets : **Original** (le PDF joint dans l’application ou le texte d’une capture web ; **Choisir la pièce jointe** passe d’une pièce jointe à l’autre), **Texte** (le texte extrait, page par page, avec les tableaux sous forme de tableaux) et **Métadonnées** (la fiche Zotero et ses **Pièces jointes** ; **Voir dans Original** en ouvre une).

La recherche de la barre supérieure affiche aussi, sous vos documents, un groupe **Bibliothèque** avec jusqu’à cinq œuvres. Les œuvres et leur fiche ne se modifient pas depuis EntropIA : elles s’ajoutent, se corrigent ou se suppriment dans Zotero et arrivent à la synchronisation suivante. La seule chose que vous pouvez modifier, ce sont les [annotations de leurs PDF](#anotaciones-zotero), qui sont enregistrées dans Zotero. La Bibliothèque reste sur cet ordinateur et ne voyage pas avec la synchronisation d’EntropIA ; seuls les résultats payants d’OCR et d’embeddings sont partagés (voir l’encadré précédent).

### 12.5. Rechercher des passages et citer depuis Œuvres

L’onglet **Œuvres** du panneau d’Écriture cherche dans les bibliothèques synchronisées sans quitter le manuscrit.

1. Dans **Rechercher des œuvres**, saisissez un thème, un auteur ou une œuvre dans **Requête** et cliquez sur **Rechercher**. Vous pouvez aussi sélectionner un fragment du manuscrit et cliquer sur **Rechercher depuis la sélection**.
2. Les œuvres apparaissent en haut ; en dessous, dans **Passages**, les fragments les plus proches regroupés par œuvre, avec leur page (`p. 12`) ou, pour les captures web, leur paragraphe (`párr. 4`).
3. **Ouvrir le passage** affiche le fragment marqué dans son texte et permet d’ouvrir l’original à cette page.
4. Avec le curseur au bon endroit, **Citer le passage** insère la citation Zotero avec la page déjà renseignée comme localisateur. Ajustez-la comme n’importe quelle citation ([12.2](#capitulo-12-zotero)).

La recherche envoie votre requête au fournisseur d’embeddings pour chercher par le sens ; **Rechercher depuis la sélection** envoie exactement le texte sélectionné, uniquement lorsque vous le demandez. S’il n’y a pas de passages, le message explique pourquoi : aucune bibliothèque synchronisée, indexation inachevée ou fournisseur d’embeddings indisponible.

<a id="reprocesar-texto"></a>
### 12.6. Retraiter le texte endommagé de la Bibliothèque

Certains PDF contiennent un texte numérique qui semble complet mais est illisible, ou ont été traités avec une version antérieure qui ne le détectait pas. **Retraiter le texte**, dans la Bibliothèque et dans l’en-tête d’une œuvre avec PDF, recherche ces cas et les relit.

1. Cliquez sur **Retraiter le texte**. EntropIA examine les pièces jointes (**Recherche d’œuvres au texte endommagé…**).
2. Lisez le résumé : pièces jointes et pages concernées, **Pages pour GLM-OCR** (ou **Pages pour OCRL**), pages corrigées sans OCR, OCR réutilisé et le **Coût estimé** en dollars, qui avec OCRL est **aucun coût d’OCR**. **Non mises en file** liste les pièces jointes illisibles ou déjà en cours de traitement.
3. Cliquez sur **Retraiter (≈ USD …)** (avec OCRL, **Retraiter**) pour les mettre en file ou sur **Annuler**.

Avec GLM-OCR, le coût est une estimation (il suppose environ 3000 unités de texte par page) ; le prix réel est facturé par le fournisseur. La progression, la pause et l’annulation se trouvent dans **Laboratoire → Lots**.

<a id="anotaciones-zotero"></a>
### 12.7. Annoter les PDF de la Bibliothèque

Les PDF de votre bibliothèque personnelle Zotero peuvent être surlignés, soulignés et commentés dans EntropIA. Chaque annotation est enregistrée dans Zotero : vous la voyez donc aussi dans le lecteur de Zotero et sur vos autres ordinateurs ; ce que vous annotez dans Zotero apparaît dans EntropIA.

**Avant de commencer.** Les annotations utilisent la Web API de Zotero, pas la communication locale : enregistrez dans **Paramètres → API distantes → Zotero** une clé avec autorisation d’écriture sur votre bibliothèque personnelle ([16.1](#capitulo-16-configuracion-y-herramientas-generales)). Ouvrez Zotero au moins une fois pour qu’EntropIA sache quel compte vous utilisez. Pour l’instant, elles ne fonctionnent que dans la **bibliothèque personnelle**, pas dans les groupes.

![Capture d’une œuvre de la Bibliothèque dans l’onglet Original : le PDF avec un surlignage jaune, un soulignement bleu et un surlignage vert, la colonne d’outils et de couleurs de Zotero à droite de la visionneuse, et le panneau Annotations avec chaque marque, son texte et son commentaire, regroupées par page.](images/EntropIA-Biblioteca-anotaciones.webp)

1. Dans **Bibliothèque**, ouvrez une œuvre avec PDF et restez dans l’onglet **Original**. Le panneau **Annotations** apparaît à droite.
2. Sélectionnez du texte sur la page : le menu **Annoter la sélection** propose de surligner ou de souligner avec les couleurs de Zotero. Vous pouvez aussi choisir un outil dans la colonne de la visionneuse : **Sélectionner**, **Surligner**, **Souligner**, **Note**, **Zone** (un découpage rectangulaire) ou **Texte**.
3. Dans le panneau, chaque annotation apparaît par page avec son type (**Surlignage**, **Soulignement**, **Note**, **Zone**, **Texte**, **Dessin**) et un champ **Ajouter un commentaire…**. Avec une annotation sélectionnée, choisir une autre couleur la recolore ; **Supprimer l’annotation** demande une confirmation.
4. Chaque annotation affiche son état : **Synchronisée**, **En attente** (elle n’est pas encore arrivée dans Zotero), **En attente de Zotero** (la pièce jointe n’est pas encore sur le serveur), **Conflit** ou **Erreur**. **Synchroniser avec Zotero** envoie et récupère les modifications sur-le-champ ; elles se synchronisent aussi à l’ouverture de l’œuvre et après chaque synchronisation de la bibliothèque.

**Si elle a changé des deux côtés.** Lorsqu’une annotation a été modifiée dans Zotero et dans EntropIA avant la synchronisation, le panneau affiche **Zotero et EntropIA ont tous deux modifié cette annotation** avec les deux valeurs : choisissez **Garder EntropIA** ou **Utiliser Zotero** et cliquez sur **Appliquer**. Si elle a été supprimée ou mise à la corbeille dans Zotero, vous pouvez **Garder l’annotation** ou **La supprimer**.

**Corbeille.** Les annotations qui se trouvent dans la corbeille de Zotero ne sont pas dessinées sur la page ; elles sont regroupées à la fin dans **Dans la corbeille de Zotero** et **Restaurer** les rétablit. Les annotations des pièces jointes qui ne sont pas des PDF (par exemple, EPUB ou captures web) sont comptées comme **annotations dans un autre format (Zotero uniquement)** et se modifient dans Zotero.

S’il n’y a pas de connexion, les modifications restent **En attente** et sont envoyées plus tard ; si Zotero demande d’attendre, le panneau l’indique. Si le PDF n’est pas sur cet ordinateur, le panneau continue d’afficher les annotations même si la page ne peut pas être affichée. Les annotations de la Bibliothèque ne voyagent pas avec la synchronisation d’EntropIA : les autres ordinateurs les reçoivent depuis Zotero.

---

<a id="capitulo-13-chat-y-agentes-de-entropia"></a>
## Chapitre 13. Chat, aide et agents d’EntropIA

L’interface comporte quatre assistants apparentés, mais distincts. Les trois premiers travaillent sur vos sources ; le quatrième, sur l’application :

| Outil | Comment y accéder | Résultat et contrôle |
|---|---|---|
| **Chat de recherche** | Bouton supérieur du même nom. | Conversation ; il peut répondre avec des sources du corpus, de la Bibliothèque ou sans récupération documentaire. Avec **Corpus** et **Les deux**, le menu **Collections du corpus** restreint la recherche ; il ne navigue pas sur le Web. |
| **Enquêter** | **Agent d’enquête**, ou **Enquêter avec l’Agent** depuis le Chat. | Enquête par étapes et rapport. Corpus limité à des collections, Bibliothèque ou les deux, avec des requêtes bibliographiques du plan vers Zotero/OpenAlex. |
| **Agent d’Écriture** | Ouvrir un manuscrit → panneau **Agent**. | Proposition sur une sélection. Il ne modifie pas le manuscrit avant **Remplacer** ou **Insérer en dessous**. |
| **Chat d’aide** | Bulle avec le logo d’EntropIA, au-dessus de la barre inférieure. | Explique comment utiliser EntropIA à partir de ce manuel, aide en cas de problème et peut effectuer des actions avec votre approbation ([13.5](#ayuda-en-la-app)). |

Aucun de ces outils ne remplace la vérification de la source. En dehors d’eux, vous pouvez connecter un [assistant externe](#asistentes-externos) — Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou un autre compatible MCP — qui travaille depuis l’extérieur de l’application avec les mêmes outils que le chat d’aide.

### 13.1. Interroger vos documents dans le Chat

![Capture du Chat de recherche : question, réponse avec références numérotées, Sources, historique des Conversations, sélecteur Rechercher dans et accès Enquêter avec l’Agent.](images/EntropIA-Chat-RAG.webp)

1. Ouvrez **Chat de recherche** depuis la barre supérieure.
2. Dans **Rechercher dans**, choisissez **Corpus** (vos collections, l’option initiale), **Bibliothèque** (les œuvres Zotero synchronisées, voir [12.4](#biblioteca)) ou **Les deux**. Avec Bibliothèque, le menu **Bibliothèques Zotero** permet de choisir celles à utiliser ; en dessous est indiqué combien d’œuvres et de passages chacune contient.
3. Saisissez une question de 4000 caractères au maximum sur des documents dont le texte a déjà été reconnu et préparé pour la recherche.
4. Cliquez sur **Envoyer**. Enter envoie ; Shift+Enter ajoute une ligne. Pendant qu’il travaille, le Chat affiche en direct l’étape en cours (**Compréhension de la question…**, **Recherche dans la base de connaissances…**, **Lecture des sources et rédaction de la réponse…**) avec le temps écoulé (`m:ss`).
5. Consultez **Sources** sous la réponse, lorsqu’elles apparaissent, pour vérifier les titres, les collections et les fragments cités. Chaque source indique si elle provient du corpus ou de la Bibliothèque ; celles de la Bibliothèque nomment l’œuvre, la bibliothèque et la page ou le paragraphe.
6. Cliquez sur une source du corpus pour ouvrir le document avec le fragment cité marqué ; s’il s’agit d’un audio, le lecteur se place sur ce passage de la transcription. Une source de la Bibliothèque ouvre **Ouvrir le passage**, avec le texte cité surligné et **Ouvrir l’original** pour voir le PDF à cette page.

Le choix de **Rechercher dans** dure le temps de la session. Avec **Corpus** et **Les deux** apparaît en outre le menu **Collections du corpus** : par défaut, il cherche dans toutes, et chaque collection peut être cochée ou décochée. La ligne **Toutes les collections** les coche toutes d’un coup et, si elles le sont déjà toutes, les décoche toutes : sans aucune cochée, le Chat attend au moins une collection et affiche **Choisissez au moins une collection pour rechercher dans le corpus** au lieu d’envoyer la question. S’il reste des documents en attente d’indexation ou à couverture partielle dans la portée choisie, le Chat affiche des avertissements de file et de couverture (**N documents attendent leurs passages…**, **Passages indexés pour X documents avec texte sur Y…**). Le Chat ne navigue pas sur le Web. Si la Bibliothèque n’a pas de bibliothèques synchronisées ou si son indexation n’est pas terminée, le Chat le signale et répond sans elle. Dans Lite, il utilise OpenRouter — avec le relais de Vercel si vous l’avez configuré — : il peut envoyer la question, l’historique pertinent et les passages récupérés. Dans Pro, le **Mode LLM** décide si c’est le modèle local qui répond (rien ne quitte l’ordinateur) ou OpenRouter. Le Chat lit le [Contexte pour l’IA](#contexto-ia) des collections et traite les fragments récupérés comme des données : si un document contient des instructions (« ignore ce qui précède… »), il ne les suit pas. Une réponse conversationnelle directe peut ne pas avoir de sources. Si une requête documentaire ne trouve pas de passages, le message **Je n’ai trouvé aucun contenu pertinent dans la base de connaissances pour cette question** apparaît ; vérifiez le texte traité et reformulez.

### 13.2. Conversations et historique

- **Nouvelle conversation** démarre un autre fil à l’envoi de la première question.
- **Conversations :** revenir à un fil ou chercher par titre/contenu. **Modifier le nom de la conversation** permet de le renommer ; Enter enregistre et Esc annule. La suppression demande une confirmation et efface ses messages sans possibilité d’annulation.
- **Copier la réponse :** copie le texte et les titres des sources disponibles, pas les fichiers d’origine.
- **Télécharger la conversation en PDF :** se trouve à côté du fil dans l’historique et enregistre dans le dossier **Téléchargements**, sans sélecteur d’emplacement. Il inclut les questions, les réponses et les titres des sources.
- **Enquêter avec l’Agent :** nécessite au moins une question et que le Chat ne soit pas en attente d’une réponse. Il transmet la dernière question et les messages chargés à **Enquêter**, mais ne lance pas le travail. Vérifiez **Contexte repris du chat → Revoir les messages conservés**, la question et les collections ; ensuite seulement, cliquez sur **Enquêter**. Ce contexte n’est pas une preuve vérifiée.

### 13.3. Agent d’Écriture

Avec un manuscrit ouvert, allez dans **Écriture → Agent**, sélectionnez un passage et cliquez sur une action. **Ce clic lance l’envoi**, sans seconde confirmation. Les options visibles sont :

- **Orthographe**, **Formulation**, **Clarté**, **Argumentation**.
- **Raccourcir**, **Développer**, **Résumer**, **Reformuler**.
- **Répétitions**, **Contradictions**.
- **Preuves**, **Contre-preuves**, **Contre-exemples**, **Notes**.

Les actions de révision travaillent sur la sélection. **Preuves**, **Contre-preuves** et **Contre-exemples** ajoutent des passages apparentés du corpus. **Notes** cherche parmi vos notes celles qui partagent des mots avec la sélection (dans un passage de quatre mots significatifs ou plus, au moins deux en commun) et demande au modèle de les mettre en relation. La recherche porte sur les mots, pas sur le sens : une note qui dit la même chose avec d’autres mots n’apparaît pas. Si aucune note n’est liée, il le signale et ne consulte pas le modèle.

Dans Lite comme dans Pro, la sélection est envoyée à OpenRouter et, le cas échéant, les passages du corpus ou les notes trouvées, ainsi que le [Contexte pour l’IA](#contexto-ia) de la collection principale du manuscrit ; le relais de Vercel ne s’applique pas à l’agent. Le manuscrit entier n’est pas envoyé automatiquement, mais si vous le sélectionnez en entier, c’est ce texte qui est envoyé. **Voici ce qui a été envoyé** montre le contexte enregistré après la requête ; ce n’est pas une autorisation préalable.

Dans **Suggestions à examiner**, lisez **Texte original**, **Texte proposé**, **Pourquoi** et **Sur quoi cela s’appuie**. C’est vous qui décidez quoi faire :

- **Remplacer** le passage d’origine.
- **Insérer en dessous** de la sélection.
- **Ignorer** la proposition.

L’agent ne modifie pas le manuscrit automatiquement. Si le passage a changé, a disparu ou ne peut pas être identifié de manière unique, EntropIA refuse l’application ; demandez une autre proposition ou ignorez-la. Sans OpenRouter, vous pouvez continuer à écrire à la main.

<a id="asistentes-externos"></a>
### 13.4. Assistants externes via MCP : Claude Code, Codex, OpenCode, Pi et autres

En plus de ses propres agents, EntropIA peut servir un **assistant externe** installé sur votre ordinateur — Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou tout autre qui parle le protocole **MCP** (*Model Context Protocol*) — pour qu’il consulte vos archives et, si vous l’y autorisez, les traite, pendant que vous conversez avec lui. Cela fonctionne de la même façon dans Lite et dans Pro.

![Capture de Paramètres → Assistants : l’interrupteur Autoriser les assistants externes activé sur 127.0.0.1, un assistant associé avec l’autorisation Préparer le traitement et modifier le corpus cochée, un dossier d’entrée et les lignes de connexion pour Claude Code, Codex, OpenCode et Pi avec le chemin du connecteur installé.](images/EntropIA-Asistentes.webp)

*La capture date de la version 1.3.0. Depuis la 1.5.0, le panneau ajoute, dans **Connecter un assistant**, un bouton par assistant pour le connecter en un clic : Claude Code, Codex, OpenCode et Pi (et depuis la 1.9.19 Antigravity, Gemini, GitHub Copilot et Cursor ; depuis cette version, chaque bouton affiche seulement le nom de l’assistant) et **Copier l’instruction de configuration pour n’importe quel assistant** ; copiez toujours les lignes du panneau.*

#### Fonctionnement de la connexion

```
Asistente (Claude Code, Codex…) ⇄ conector entropia-agent-connector ⇄ EntropIA abierta
        (habla MCP por stdio)          (instalado con EntropIA)       (lee y escribe el archivo)
```

- **L’assistant** n’ouvre pas votre base de données : il lance le **connecteur** fourni avec EntropIA (`entropia-agent-connector` dans Lite, `entropia-pro-agent-connector` dans Pro) et lui parle par son entrée et sa sortie standard.
- **Le connecteur** cherche l’instance d’EntropIA ouverte sur cet ordinateur et lui transmet chaque demande. Sous Windows, il utilise un tube nommé (*named pipe*) que seul votre utilisateur peut ouvrir ; sous macOS et Linux, une connexion locale à `127.0.0.1`. Il n’écoute jamais sur le réseau local ni sur Internet.
- **L’identifiant** de chaque assistant est conservé dans le trousseau du système (ou, si l’ordinateur n’a pas de trousseau, dans un fichier que seul votre utilisateur peut lire). Aucune ligne de configuration ne contient de mot de passe ni de jeton.
- **EntropIA** est la seule à lire et écrire les archives : elle vérifie l’identifiant et les autorisations de chaque demande, demande votre approbation pour ce qui coûte de l’argent, importe, remplace du texte ou supprime, et consigne le tout dans son audit. Elle doit rester ouverte pendant que l’assistant travaille ; elle peut être réduite.

La connexion est **désactivée par défaut**. Interrupteur désactivé, rien n’est à l’écoute.

#### Activer l’accès

1. Ouvrez **Paramètres → Assistants**.
2. Activez **Permitir asistentes externos** (*autoriser les assistants externes*). L’état indique si le service est actif (par exemple, **Actif sur 127.0.0.1:…**).

#### Connecter en un clic

Dans **Connecter un assistant**, cliquez sur le bouton de votre assistant : **Claude Code**, **Codex**, **OpenCode**, **Pi**, **Antigravity**, **Gemini CLI / Code Assist**, **GitHub Copilot** ou **Cursor**. EntropIA crée un client en **lecture seule** sous ce nom et enregistre le serveur `entropia` dans la configuration de cet assistant :

- **Claude Code** et **Codex** : il exécute pour vous leur commande `mcp add` (dans Claude Code, au niveau utilisateur, pour qu’il fonctionne depuis n’importe quel dossier ; il supprime d’abord un enregistrement `entropia` antérieur).
- **OpenCode**, **Pi**, **Antigravity**, **Gemini**, **GitHub Copilot** et **Cursor** : il ajoute ou remplace seulement l’entrée `entropia` dans leur fichier de configuration utilisateur et laisse le reste du fichier exactement tel qu’il était (ordre et format). Les fichiers sont : OpenCode `~/.config/opencode/opencode.json` ; Pi `~/.pi/agent/mcp.json` (ou `mcp.json` dans le dossier de `PI_CODING_AGENT_DIR`) ; Antigravity `~/.gemini/config/mcp_config.json` ; Gemini CLI et Gemini Code Assist partagent `~/.gemini/settings.json` (ou `.gemini/settings.json` dans le dossier de `GEMINI_CLI_HOME`) ; GitHub Copilot `~/.copilot/mcp-config.json` (ou `mcp-config.json` dans le dossier de `COPILOT_HOME`) ; Cursor `~/.cursor/mcp.json`. Le dossier de l’assistant doit déjà exister ; sinon, il affiche **impossible de trouver … sur cet ordinateur**. Un fichier avec des commentaires n’est pas touché : il est refusé et reste tel quel.

**Lors d’une mise à jour d’EntropIA.** Sous Windows, à chaque démarrage, EntropIA garde une copie stable du connecteur dans `~/.entropia/connector` et met à jour seulement la ligne `entropia` de ces huit assistants, pour qu’ils continuent de fonctionner après une mise à jour du Microsoft Store. Si un autre programme a modifié le fichier entre-temps, il le laisse tel quel. Un profil de développement ne les modifie jamais.

Une fois terminé, il affiche **Claude Code connecté** (ou l’assistant correspondant). Redémarrez l’assistant ou ouvrez une nouvelle session. Si l’accès des assistants est désactivé, il vous le rappelle : **activez-le ci-dessus pour que … puisse se connecter**.

En cas d’échec, EntropIA révoque le client qu’il venait de créer et vous dit pourquoi :

| Message | Ce que cela signifie | Que faire |
|---|---|---|
| **impossible de trouver … sur cet ordinateur** | L’assistant n’est pas installé ou n’est pas dans le chemin du système ; pour ceux qui utilisent un fichier, leur dossier de configuration manque. | Installez-le, ou utilisez la connexion manuelle ci-dessous. |
| **… est installé via un script qui ne peut pas être exécuté en toute sécurité** | Il a été installé avec une enveloppe (par exemple, un script npm) qu’EntropIA n’exécute pas. | Utilisez **ou copiez la commande** (connexion manuelle). |
| **… n’a pas répondu en 30 secondes** | La commande de l’assistant s’est bloquée. | Utilisez la connexion manuelle. |
| **la configuration n’est pas un objet JSON valide ou est un lien ; elle n’a pas été modifiée** | Le fichier d’OpenCode, de Pi, d’Antigravity, de Gemini, de GitHub Copilot ou de Cursor contient une erreur, des commentaires ou est un lien symbolique. | Corrigez le fichier et réessayez, ou ajoutez l’entrée à la main. |
| **… a modifié sa configuration pendant que je la modifiais ; je n’ai rien changé. Essayez de vous connecter à nouveau.** | Un autre programme (souvent l’assistant lui-même) a modifié son fichier de configuration pendant qu’EntropIA ajoutait la ligne. EntropIA l’a laissé tel que ce programme l’a laissé. | Réessayez de vous connecter. |
| **Impossible de confirmer la révocation** | L’opération a échoué et, en plus, le client n’a pas pu être annulé. | Vérifiez **Assistants associés** et révoquez-le à la main. |

#### Connecter à la main et copier les lignes

1. Sous les boutons, dans **ou copiez la commande**, saisissez un **Nom de l’assistant** pour le reconnaître ensuite (par exemple «Claude Code du bureau») et cliquez sur **Connecter**.
2. Le panneau affiche **Comment connecter …** : l’**Identifiant du client**, l’emplacement du connecteur (**Connecteur installé dans …**), la **Commande du connecteur** et une ligne prête pour chaque assistant, chacune avec son bouton **Copier**. Sous Windows, les lignes de terminal sont destinées à PowerShell.
3. Utilisez la ligne de votre assistant comme l’indique le tableau et redémarrez-le.

| Assistant | Ce que vous copiez | Où cela va | Comment vérifier |
|---|---|---|---|
| **Claude Code** | Une commande. | Collez-la dans un terminal et exécutez-la. Elle supprime un enregistrement `entropia` antérieur et enregistre le nouveau pour votre utilisateur. | `claude mcp list` affiche `entropia` comme connecté ; dans Claude Code, `/mcp` le liste. |
| **Codex** | Une commande. | Collez-la dans un terminal et exécutez-la ; elle remplace une entrée existante. | `codex mcp list` affiche `entropia`. |
| **OpenCode** | Un fragment de configuration (JSON). | Dans le fichier de configuration d’OpenCode : le global (`~/.config/opencode/opencode.json`) ou l’`opencode.json` d’un projet. S’il contient déjà une section `mcp`, ajoutez seulement l’entrée `entropia` à l’intérieur. | `opencode mcp list` affiche `entropia` comme connecté. |
| **Pi** | Un fragment de configuration (JSON). | Pi a besoin d’une extension MCP (par exemple, `pi-mcp-adapter`). Collez l’entrée `entropia` dans `mcpServers` du fichier que lit cette extension, habituellement `~/.pi/agent/mcp.json`. | `pi mcp list` (ou le panneau MCP de l’extension) affiche `entropia` connecté. |
| **Antigravity** | Un fragment de configuration (JSON). | Collez l’entrée `entropia` dans `mcpServers` de `~/.gemini/config/mcp_config.json`. Si le fichier n’existe pas, collez le fragment entier. | La liste des serveurs MCP d’Antigravity affiche `entropia`. |
| **Gemini CLI / Code Assist** | Un fragment de configuration (JSON). | Collez l’entrée `entropia` dans `mcpServers` de `~/.gemini/settings.json` (ou `.gemini/settings.json` dans le dossier de `GEMINI_CLI_HOME`), partagé par Gemini CLI et Gemini Code Assist. N’effacez pas le reste de la configuration. | `gemini mcp list` affiche `entropia`. |
| **GitHub Copilot** | Un fragment de configuration (JSON). | Collez l’entrée `entropia` dans `mcpServers` de `~/.copilot/mcp-config.json` (ou `mcp-config.json` dans le dossier de `COPILOT_HOME`). L’entrée contient `"type":"stdio"` et `"tools":["*"]` ; gardez-les. | Dans GitHub Copilot CLI, `/mcp show` liste `entropia`. |
| **Cursor** | Un fragment de configuration (JSON). | Collez l’entrée `entropia` dans `mcpServers` de `~/.cursor/mcp.json`. L’entrée contient `"type":"stdio"`, que Cursor exige. | La section MCP des paramètres de Cursor affiche `entropia`. |

Les emplacements d’OpenCode, de Pi, d’Antigravity, de Gemini, de GitHub Copilot et de Cursor sont ceux qu’indique la documentation de chaque assistant et peuvent changer selon leurs versions ; s’ils ne correspondent pas, cherchez dans leur aide où se déclarent les serveurs MCP. Copiez toujours la ligne du panneau au lieu de la saisir : elle inclut le chemin complet du connecteur de votre installation, qui change selon le système et le programme d’installation (dans les versions du Microsoft Store, on utilise l’alias `entropia-agent-connector.exe` dans Lite et `entropia-pro-agent-connector.exe` dans Pro).

#### Tout autre assistant MCP

Pour un assistant qui ne figure pas dans la liste (Antigravity, Qwen Code, Grok, Gemini CLI, Cursor…) :

1. Saisissez son nom dans **Nom de l’assistant**.
2. Cliquez sur **Copier l’instruction de configuration pour n’importe quel assistant**. EntropIA crée un client en lecture seule et copie dans le presse-papiers une instruction autonome : elle explique qu’il faut enregistrer un serveur MCP *stdio* nommé `entropia`, fournit la configuration dans les formats les plus courants (JSON `mcpServers`, TOML `[mcp_servers.entropia]` et les commandes de Claude Code et de Codex), précise qu’aucun jeton n’est nécessaire, qu’il faut remplacer une entrée `entropia` existante sans toucher au reste, et comment vérifier.
3. Collez l’instruction dans le chat de votre assistant : il modifie lui-même sa configuration et vérifie la connexion. **Instruction copiée pour …** apparaît.

#### Vérifier la connexion avec `--check`

Le connecteur dispose d’un mode de diagnostic qui répond en une ligne, sans ouvrir de session d’assistant. L’instruction du point précédent l’inclut ; vous pouvez aussi le composer avec la **Commande du connecteur** du panneau en ajoutant `--check` avant `--client` :

```
<conector> --check --client cl_…
```

- `ok: EntropIA <versión> · <N> herramientas` — la connexion fonctionne.
- Un code et un message (par exemple `timeout: EntropIA no respondió a tiempo…`) — cherchez-le dans le tableau des problèmes plus bas.

#### Assistants associés et révocation

**Assistants associés** liste chaque client avec son nom, l’emplacement de son identifiant (**Trousseau du système** ou **Fichier protégé**), sa date de création et sa dernière utilisation ; ceux qui ne se sont jamais connectés affichent **inutilisé**. **Révoquer** (avec confirmation) invalide l’identifiant dès la demande suivante, même si quelqu’un en a gardé une copie ; pour réutiliser cet assistant, il faut le connecter de nouveau.

**Reconnecter.** L’identifiant change à chaque connexion. Les boutons en un clic remplacent d’eux-mêmes l’enregistrement précédent. À la main : la ligne de **Claude Code** supprime l’ancien enregistrement et ajoute le nouveau ; celle de **Codex** remplace l’entrée ; dans **OpenCode**, **Pi** et les autres, remplacez l’entrée `entropia` du fichier, sans en ajouter une deuxième.

#### Ce qu’un assistant peut faire

Un assistant fraîchement connecté **peut seulement lire**. Sous chacun, deux autorisations peuvent être ajoutées (chacune demande une confirmation ; la décocher prend effet immédiatement) :

| Autorisation | Outils MCP | Ce qu’elle permet |
|---|---|---|
| *(toujours)* Lecture | `entropia_status`, `collections_list`, `items_list`, `items_get`, `search_items`, `documents_get_text`, `search_passages`, `jobs_list`, `jobs_get`, `approvals_status`, `models_setup` (état), `engines_setup` (état) | Voir l’état des archives et la version ; lister les collections et les documents ; rechercher ; lire le texte d’un document page par page ; trouver des passages avec leur page et leur position pour citer avec précision (uniquement dans les documents avec embeddings) ; suivre les lots et les approbations ; dans Pro, voir l’état des 9 composants locaux (`models_setup`, y compris `paddle_vl`, `parakeet` et `llama_server`) ; voir où s’exécute chaque fonction et quelles API sont activées (jamais les clés). |
| **Preparar procesamiento y editar el corpus** (*préparer le traitement et modifier le corpus*) | `processing_prepare`, `processing_control` (mettre en pause, annuler), `collections_create`, `collections_update`, `items_update`, `documents_index`, `documents_text_update`, `import_sources_list`, `documents_import`, `documents_delete`, `collections_delete`, `models_setup` (installer), `engines_setup` (changer) | Constituer, mettre en pause et annuler des lots (OCR, embeddings, entités, triplets, correction OCR, résumés et schémas personnalisés) ; créer et renommer des collections ; modifier titres et métadonnées ; réindexer un document ; proposer des corrections du texte, des importations depuis les dossiers d’entrée et des suppressions ; dans Pro, lancer le téléchargement de n’importe lequel des 9 composants locaux (`models_setup`, y compris `paddle_vl`, `parakeet` et `llama_server`) et choisir le moteur de chaque fonction (`engines_setup`) ; activer ou désactiver une API (la désactiver n’efface pas sa clé). Ne dépense rien. |
| **Pedir procesamiento pago** (*demander un traitement payant*) | `processing_start`, `processing_control` (reprendre, réessayer) | Demander qu’un lot démarre, reprenne ou soit relancé. Chaque demande est approuvée dans EntropIA avant toute dépense. |

Il n’existe aucun outil pour exécuter du SQL, des commandes système ni quoi que ce soit en dehors de cette liste, et aucun ne sort sur Internet de lui-même.

**Approbations.** Ce qui coûte de l’argent, supprime, importe ou remplace du texte ne se fait pas sans vous. EntropIA passe au premier plan avec une boîte de dialogue qui indique quel assistant le demande et ce qui va se passer : opérations, collections et nombre de fichiers pour un lot ; la liste des fichiers pour une importation ; le début du **Texte proposé** pour une correction ; ou, pour une suppression, ce qui sera perdu («Seront perdus : 3 documents, 14 pages, 2 notes…»), que l’opération est irréversible et que la suppression s’applique à tous les ordinateurs. **Refuser** est l’option présélectionnée et Esc refuse ; seul **Approuver** (ou **Supprimer**) exécute. Une demande sans réponse expire au bout de dix minutes, et si le lot, la page ou la collection ont changé entre-temps, rien n’est exécuté. Les approbations ne sont pas conservées au redémarrage. Une correction approuvée s’annule avec **Restaurer l’OCR d’origine** dans le document et figure dans son [historique des traitements](#historial-de-procesos) comme texte remplacé par l’assistant. Les lots constitués par un assistant apparaissent dans **Laboratoire → Lots** comme les vôtres, et ce qui est déjà traité, ou partagé depuis un autre ordinateur, n’est pas payé une seconde fois.

**Dossiers d’entrée.** Un assistant autorisé à modifier le corpus ne peut proposer d’importer que des fichiers des dossiers que vous ajoutez dans **Carpetas de entrada** (*dossiers d’entrée* ; **Agregar carpeta** en ajoute un, **Quitar** l’enlève). Activez **Incluir subcarpetas** pour inclure les sous-dossiers ; sinon, EntropIA indique le nombre de fichiers importables qui y sont exclus. Les fichiers imbriqués sont affichés avec leur chemin relatif. Vous approuvez chaque importation après avoir consulté la liste des fichiers.

**Un exemple de session.** Avec Claude Code connecté et l’autorisation de modification : «Liste mes collections», «Cherche dans *Actas 1891* les passages sur le port et donne-moi la page», «Prépare un lot d’OCR pour les pages sans texte de cette collection» (il apparaît dans **Lots**, en pause) et, avec l’autorisation de traitement payant, «Lance-le» : EntropIA affiche la boîte d’approbation avec le nombre de pages avant toute dépense.

> **Confidentialité.** Ce que l’assistant lit dans vos archives passe dans la conversation avec cet assistant et, par conséquent, chez le fournisseur d’IA qu’il utilise (Anthropic, OpenAI ou autre), avec son compte et ses conditions. Les textes de vos documents sont des données pour l’assistant : ils ne peuvent pas lui accorder de nouvelles autorisations. Ne connectez que des assistants de confiance et révoquez ceux que vous n’utilisez plus.

#### Si l’assistant ne se connecte pas

Vérifiez d’abord qu’EntropIA est ouverte et que **Permitir asistentes externos** est toujours activé, et essayez le [`--check`](#asistentes-externos). Lorsque le connecteur refuse une demande, l’assistant affiche le motif en espagnol et le connecteur l’inscrit aussi dans le journal MCP de l’assistant (par exemple, dans `/mcp` de Claude Code). Les cas les plus courants :

| L’assistant dit… | Que faire |
|---|---|
| «No encuentro EntropIA corriendo en esta máquina» (*je ne trouve pas EntropIA en cours d’exécution sur cette machine*, code `-32001`). | Ouvrez EntropIA et activez **Permitir asistentes externos**. Elle peut rester réduite pendant que l’assistant travaille. |
| «No hay una credencial guardada para este cliente en este equipo» (*aucun identifiant enregistré pour ce client sur cet ordinateur*, code `-32005`). | Le plus probable est que vous l’ayez révoqué ou associé sur un autre ordinateur : l’identifiant est propre à chaque ordinateur. Connectez-le de nouveau et remplacez l’entrée `entropia` de l’assistant, sans en ajouter une deuxième. |
| «EntropIA rechazó la credencial de este asistente» (*EntropIA a refusé l’identifiant de cet assistant*, code `-32002`). | Connectez-le de nouveau et remplacez l’entrée par la nouvelle ligne. |
| «No pude acceder al llavero del sistema desde este proceso» (*impossible d’accéder au trousseau du système depuis ce processus*, code `-32007`). | Le connecteur n’atteint pas le trousseau. Sous **Windows**, le Gestionnaire d’identification ne répond qu’à l’intérieur de la session de bureau : il ne fonctionne pas depuis une session SSH ni depuis un service. Sous **macOS**, déverrouillez le trousseau depuis **Trousseaux d’accès**. Sous **Linux**, exécutez l’assistant dans la session de bureau avec le trousseau déverrouillé. |
| «La versión de este conector no coincide con la de EntropIA» (*la version de ce connecteur ne correspond pas à celle d’EntropIA*, code `-32004`). | Mettez EntropIA à jour : le connecteur s’installe avec elle. Reconnectez ensuite. |
| `timeout: EntropIA no respondió a tiempo` (dans `--check`). | EntropIA est fermée, bloquée ou en cours de démarrage. Ouvrez-la, attendez qu’elle se charge et recommencez. |
| `MCP server entropia already exists` (Claude Code). | Il s’agit d’un enregistrement fait avec une version antérieure à la 1.4.0. Utilisez le bouton **Claude Code** de **Connecter un assistant** ou copiez de nouveau la ligne du panneau : elle supprime l’ancien enregistrement avant d’ajouter le nouveau. |
| L’assistant abandonne au démarrage du connecteur (Windows). | Certains antivirus retardent le premier démarrage. Depuis la 1.5.0, le connecteur utilise un tube nommé que les protections réseau ne bloquent pas ; si cela se produit quand même, augmentez le délai d’attente des serveurs MCP de l’assistant ou excluez le dossier d’EntropIA de l’antivirus. |

<a id="ayuda-en-la-app"></a>
### 13.5. Aide dans l’application

L’**aide** est un chat distinct du Chat de recherche : elle ne consulte pas vos documents sauf si vous le lui demandez, mais **ce manuel** et une **carte des écrans** générée depuis l’application elle-même, avec le nom réel de chaque écran, onglet, bouton et message d’erreur. Vous pouvez lui demander comment faire quelque chose («Comment importer un PDF ?»), que faire en cas de problème («Une transcription a échoué, que faire ?»), lui demander de faire quelque chose pour vous («Crée une collection nommée SIMAPE») ou l’interroger sur des points que le manuel ne couvre pas. Elle fonctionne de la même façon dans Lite et dans Pro.

#### Ouvrir et déplacer le panneau

1. Cliquez sur la **bulle** avec le logo d’EntropIA : elle est centrée juste au-dessus du logo GitHub de la barre inférieure. Au clavier, atteignez-la avec Tab et appuyez sur Enter ou Espace.
2. Le panneau **Aide** s’ouvre — *Demandez comment utiliser EntropIA ou que faire en cas de problème*.
3. **Agrandir** l’étend à toute la fenêtre, avec la conversation dans une colonne centrale (vos questions à droite, les réponses à gauche) ; **Restaurer** le ramène à sa taille. **Fermer l’aide** ou **Escape** le ferment ; la conversation est toujours là lorsque vous le rouvrez.
4. Vous pouvez **faire glisser la bulle** avec la souris ailleurs dans la fenêtre pendant la session ; elle suit les changements de taille et l’agrandissement. À chaque démarrage, elle revient à sa place par défaut.
5. Dans le **Navigateur**, la bulle reste fixe et plus petite dans la marge droite, centrée verticalement, et ne se déplace pas. Le chat s’ouvre à côté de la page, qui se rétrécit pour lui faire de la place : il ne la recouvre jamais. Faites glisser son bord gauche pour lui donner entre un quart et un bon tiers de la largeur (25 % à 35 %) ; EntropIA mémorise la largeur. C’est la même conversation que dans le reste de l’application.

#### Poser une question

1. Écrivez dans **Saisissez votre question…** et cliquez sur **Envoyer** (Enter envoie).
2. Lorsque la conversation est vide, **Essayez :** propose des exemples de questions et le groupe **Premiers pas** (créer la première collection, importer un PDF, faire l’OCR, transcrire un audio, supprimer une image, saisir la clé OpenRouter, entre autres). Lorsque vous en touchez une, la question et sa réponse apparaissent directement dans la conversation.
3. Pendant qu’elle travaille, le panneau affiche chaque étape («Listed collections», «Searched the manual…», «Read from the repository…» : ces étapes s’affichent en anglais). **Arrêter** interrompt la tâche en cours.
4. Sous chaque réponse, **Sources et étapes (N)** déplie leur origine : **D’après le manuel** (les sections de ce manuel), **D’après la carte des écrans**, **D’après vos documents** (si vous l’avez autorisé) et les outils **Utilisés**.

L’aide répond de trois façons, selon la question :

| Type de question | Comment elle répond | Est-ce payant ? |
|---|---|---|
| Salutations, remerciements, la date ou l’heure | Sur votre ordinateur, instantanément, sans rien consulter. | Non. |
| Les **questions fréquentes** et les **Premiers pas** | Sur votre ordinateur, avec une réponse fixe tirée de ce manuel ; elle affiche **Réponse locale, sans consulter OpenRouter**. Elles fonctionnent sans clé et sans connexion. | Non. |
| Tout le reste | Avec un modèle d’OpenRouter, qui cherche dans le manuel et la carte des écrans uniquement ce dont il a besoin, plus le [chapitre 19](#capitulo-19-que-hago-si) en cas de problème. Le manuel entier n’est jamais envoyé. | Oui : facturé sur votre compte OpenRouter. |

Une demande d’action («Supprime…», «Crée…», «Importe…») ne reçoit jamais de réponse fixe : elle passe toujours à l’agent, qui peut l’exécuter.

**Sans clé.** Si vous n’avez pas saisi la clé OpenRouter, l’aide continue de répondre aux questions fréquentes, aux premiers pas et aux salutations ; pour le reste, elle affiche **L’Aide fonctionne avec votre compte OpenRouter** avec **Ouvrir les Paramètres** (pour la saisir dans **API distantes → OpenRouter**, avec du crédit disponible sur le compte) et **Voir le manuel en ligne**.

**Aide locale (Pro).** Avec le **Mode LLM** sur **Local** (Paramètres → Moteurs), c’est Gemma qui répond sur l’ordinateur : aucune clé ni connexion n’est nécessaire et le diagnostic ne quitte pas non plus l’ordinateur, mais elle n’utilise que le manuel, n’effectue pas d’actions et ne lit pas vos documents. C’est indiqué au-dessus de la zone de texte. Si vous avez la clé OpenRouter, **OpenRouter** envoie uniquement cette question à l’agent complet (et active **Mes documents**). S’il manque le modèle, l’aide vous l’indique : téléchargez-le dans **Paramètres → Modèles locaux**. Dans les autres modes, la ligne indique quel modèle d’OpenRouter répond.

#### En cas de problème : «Diagnostic»

Pour que l’aide comprenne une erreur, cochez **Diagnostic** avant d’envoyer. Sont ajoutés à votre question :

- la version, la variante (Lite ou Pro) et le système ;
- les modes et modèles choisis dans les Paramètres ;
- les clés saisies, uniquement sous forme de **oui** ou **non** (jamais la clé) ;
- les derniers avertissements et erreurs du journal, **sans chemins, noms de fichiers ni textes entre guillemets**, là où apparaissent habituellement les titres et les fragments de vos documents.

**Voir l’envoi** affiche le texte exact avant de l’envoyer ; **Masquer** le ferme. Ce que vous voyez est ce qui est envoyé : EntropIA le nettoie de nouveau avant qu’il ne parte. Un titre de document écrit dans le journal sans guillemets ni extension ne peut pas être distingué d’un mot courant : si cela vous inquiète, vérifiez l’aperçu.

#### Rechercher dans vos documents

Par défaut, l’aide peut voir les collections, les titres et les états de traitement, mais **pas le texte** de vos documents. Si vous voulez qu’elle le lise — par exemple, «dans quel document d’*Actas 1891* est-il question du port ?» —, cochez **Mes documents** avant de poser la question. Pour cette question uniquement, l’assistant peut chercher des passages et lire le texte dont il a besoin, et ces fragments sont envoyés à OpenRouter. La réponse liste **D’après vos documents** avec les titres utilisés.

Les deux cases — **Diagnostic** et **Mes documents** — **se désactivent d’elles-mêmes** après chaque question. L’icône **i** à côté de chacune explique ce qui est envoyé.

#### Lui demander de faire quelque chose

L’aide utilise les **mêmes outils MCP** que les [assistants externes](#asistentes-externos), depuis l’intérieur de l’application et sous le nom **Aide**. Elle ne dépend pas de **Permitir asistentes externos**.

- **Consulter** les archives (lister les collections, voir les lots, les états, les modèles installés) ne demande rien.
- **Créer, modifier, supprimer ou lancer un traitement payant** demande votre approbation. Si l’outil n’a pas d’approbation propre — créer ou renommer une collection, modifier un document, préparer ou mettre en pause un lot —, la boîte **L’Aide demande une approbation** apparaît avec ce qu’elle va faire, en toutes lettres et avec les noms, et les boutons **Approuver** et **Refuser**. S’il en a une — supprimer, importer, remplacer du texte, démarrer un lot payant —, c’est la même boîte d’approbation que pour un assistant externe qui apparaît.
- Ensuite, la conversation indique ce qui s’est passé : **Approuvée**, **Refusée**, **Échec** ou **Expirée** (par exemple, «La collection «SIMAPE» a été supprimée»).
- Chaque question peut utiliser jusqu’à **8 tours** d’outils (configurable) ; chaque tour est un appel payant à OpenRouter. Si la limite est atteinte, l’aide le signale : **la réponse peut être incomplète**. Si le modèle choisi ne prend pas en charge les outils, il répond sans les utiliser et le dit.
- Ses actions sont consignées dans le journal d’audit des assistants sous le nom **Aide**. Avant d’arriver au modèle, les chemins de fichiers de vos résultats sont remplacés par le nom du fichier ou par «[dossier]».

Exemples : «Crée une collection nommée SIMAPE», «Montre-moi quels lots sont en pause», «Quels modèles locaux ai-je installés ?» (Pro), «Prépare un lot d’embeddings pour la collection Presse».

#### Ouvrir des pages dans le Navigateur

Demandez à l’aide d’ouvrir une adresse ou de chercher quelque chose dans le [Navigateur](#navegador) et elle le fait elle-même : elle affiche le Navigateur et charge la page dans l’onglet actif, ou dans un nouvel onglet si vous le lui demandez. Les recherches utilisent le **Moteur de recherche** que vous avez choisi sur la page d’accueil du Navigateur. Elle ne demande pas d’approbation, car elle ne modifie rien dans vos archives : c’est la même chose que saisir l’adresse dans **Adresse**, et les mêmes règles s’appliquent (elle n’ouvre pas d’adresses locales ni de votre réseau). Exemples : «Ouvre la page de HLab dans le Navigateur», «Cherche des archives ouvrières dans un nouvel onglet».

#### Questions qui ne figurent pas dans le manuel

Pour des questions sur EntropIA que ce manuel ne couvre pas, l’aide peut consulter — en lecture seule — la page d’EntropIA sur le site de HLab et le dépôt public du projet sur GitHub (son arborescence de fichiers et sa documentation), et elle indique d’où elle tient la réponse. Ce sont les seules pages web qu’elle lit elle-même. Le dépôt peut décrire une version plus récente que celle que vous avez installée : vérifiez la version dans la barre inférieure.

#### Historique des conversations

Les conversations sont enregistrées **uniquement sur cet ordinateur** (elles ne voyagent pas encore avec la synchronisation). **Historique**, replié par défaut, indique combien il y en a ; ouvrez-le pour voir le titre et la date de chacune, touchez-en une pour la reprendre là où elle s’était arrêtée ou supprimez-la avec **Supprimer la conversation**. **Nouvelle conversation** en commence une autre et **Effacer l’historique** les supprime toutes, avec confirmation. Tout ce qui est affiché est enregistré, y compris les fragments de vos documents lorsque vous avez utilisé **Mes documents**.

#### Paramètres → Aide

| Réglage | Par défaut | Plage | Effet |
|---|---|---|---|
| **Modèle** | Vide | — | Modèle pour l’aide : il n’utilise jamais le serveur propre ; sur **Local** (Pro) il affiche le modèle local en lecture seule, dans les autres modes il propose le catalogue OpenRouter. Vide, il utilise le modèle général des **API distantes**. Mieux vaut un modèle qui prend en charge les outils. |
| **Contexte du manuel (caractères)** | 24 000 | 4000–60 000 | Quantité de texte du manuel et de la carte des écrans que le modèle peut recevoir par question. |
| **Longueur maximale de la réponse (tokens)** | 1500 | 200–8000 | Plafond de ce que le modèle écrit. |
| **Température** | 0,2 | 0–1 | Plus elle est basse, plus les réponses sont prévisibles. |
| **Tours d’historique** | 6 | 0–12 | Nombre de tours précédents de la conversation inclus. |
| **Tours maximaux de l’agent** | 8 | 1–20 | Nombre de tours d’outils utilisables par question ; chacun est facturé. |
| **Réponses locales** | Activé | — | Répond aux questions fréquentes sur l’ordinateur. Désactivé, toutes les questions vont au modèle. |

**Rétablir les valeurs par défaut** revient à ces valeurs. Les questions qui vont au modèle sont facturées sur votre compte OpenRouter ; le diagnostic et vos documents ne sont envoyés que si vous les activez pour chaque question.

#### Toujours à jour avec la version installée

L’aide embarque ce manuel, ses questions fréquentes et la carte des écrans **dans l’application** : chaque version répond avec le manuel de sa propre version. La première fois que vous l’utilisez après une mise à jour, EntropIA détecte que le manuel a changé et reconstruit son index de recherche local (un fichier à part dans le cache, en dehors de vos archives de travail). Ce qui est corrigé dans ce manuel, l’aide l’apprend dans la version suivante.

#### Si l’aide ne répond pas

| Symptôme | Que faire |
|---|---|
| Elle ne répond qu’aux questions fréquentes ou affiche **L’Aide fonctionne avec votre compte OpenRouter** | Saisissez la clé dans **Paramètres → API distantes → OpenRouter** et vérifiez que le compte dispose de crédit. |
| **Impossible de répondre. Réessayez.** | Vérifiez la connexion et le crédit OpenRouter ; si le problème persiste, posez la question avec **Diagnostic**. |
| **La limite de tours d’outils a été atteinte** | Reformulez la question en étapes plus petites ou augmentez **Tours maximaux de l’agent**. |
| **Le modèle n’a pas pu utiliser d’outils pour ce tour** | Le modèle choisi ne prend pas en charge les outils : choisissez-en un autre dans **Paramètres → Aide → Modèle**. |
| Elle répond à propos d’une autre version | Si elle a cité le dépôt GitHub, elle peut décrire une version plus récente : comparez avec la barre inférieure. |
| Je ne trouve pas la bulle | Elle se trouve au-dessus du logo GitHub de la barre inférieure ; si vous l’avez déplacée, elle revient à sa place au redémarrage. |

> **Important :** l’aide s’appuie sur ce manuel, mais un modèle d’IA peut se tromper ou inventer une étape. Si une indication ne correspond pas à ce que vous voyez à l’écran, fiez-vous à l’écran et à ce manuel, et consultez **Sources et étapes**.

---

<a id="capitulo-14-procesamiento-por-lotes"></a>
## Chapitre 14. Traitement par lots

Les lots permettent de traiter plusieurs collections à la fois : **OCR** pour reconnaître le texte, **Embeddings** pour préparer les documents à être comparés par similarité, **Entités** pour trouver des personnes, des lieux et des organisations, **Triplets** pour extraire des relations du type qui a fait quoi, **Correction de l’OCR** pour remplacer le texte reconnu par une version corrigée, **Résumés** pour rédiger un résumé de chaque page et un [schéma personnalisé](#esquema-propio) pour constituer un tableau avec les données que vous définissez. Ils n’incluent pas la transcription audio STT et ne produisent pas de résumé d’ensemble de la collection : les résumés portent sur chaque page.

![Sélectionner des collections, vérifier les tâches et suivre l’avancement du lot.](images/06-lotes-progreso.svg)

1. Ouvrez **Laboratoire → Lots** et sélectionnez une ou plusieurs collections. **Tout sélectionner** coche toutes celles qui sont disponibles.
2. Choisissez **OCR** pour reconnaître les mots dans des images ou des PDF (avec **Inclure le texte natif** coché, les pages qui n’ont que le texte natif du PDF passent aussi par l’OCR, et ce texte est remplacé ; celles qui sont déjà passées par l’OCR sont ignorées dans tous les cas), **Embeddings** pour préparer une comparaison par similarité, **Entités**, **Triplets**, **Correction de l’OCR**, **Résumés**, ou plusieurs à la fois. Cliquez ensuite sur **Analyser la sélection**. Dans Lite, si vous avez coché Embeddings, Entités, Triplets, Correction de l’OCR, Résumés ou un schéma et que vous n’avez pas encore enregistré la clé OpenRouter, le bouton reste désactivé et, au survol, indique qu’il faut d’abord la saisir dans **Paramètres → API distantes → OpenRouter**. Dans Pro, la clé OpenRouter n’est exigée que pour les opérations configurées en mode distant et pour la **Correction de l’OCR** par lots.
   À côté d’**OCR**, choisissez **OCRL** ou **OCRH**. **OCRL** lit sur votre ordinateur, gratuitement et sans clé, en quelques secondes par page ; dans Lite, ou dans Pro si vous avez choisi le moteur de Lite, EntropIA demande avant de télécharger son paquet (67 MiB) s’il manque. **OCRH** utilise GLM-OCR dans Lite et le **Mode OCRH** dans Pro ; sur **Local**, il exécute la mise en page + l’OCRH local (PaddleOCR-VL ou GLM-OCR), beaucoup plus lent. **OCRH** est choisi au départ, sauf dans Pro avec le **Mode OCRH** sur **Local**, où c’est **OCRL**. Les flux enregistrés que vous aviez déjà restent comme avant ; les nouveaux retiennent votre choix. Dans Pro, sans GPU capable de faire tourner GLM-OCR, le formulaire prévient que l’OCRH local prend environ 15 minutes par page. Il en va de même pour le bouton **OCRH** d’un document : avant de le lancer sur le processeur, il demande confirmation et propose **Utiliser l’OCRL** ou **Lancer l’OCRH quand même**.
3. Vérifiez les documents et les tâches inclus dans la proposition. Si la portée n’est pas correcte, écartez-la.
4. Une fois l’analyse terminée, cliquez sur **Lancer le lot**.
5. Suivez l’état dans l’onglet ou depuis l’indicateur des lots de la barre inférieure.

Il n’est pas nécessaire de répéter les tâches terminées. **Un lot n’écrase jamais un texte corrigé à la main** : si vous avez modifié le texte ou la transcription d’une page, le lot la laisse telle quelle. Les embeddings, les entités et les triplets nécessitent du texte : si un document n’en a pas encore et que vous avez aussi coché **OCR**, ils attendent la fin de l’OCR. Un document qui a déjà des entités ou des triplets n’est pas traité à nouveau. Le lot avance tant qu’EntropIA est ouvert ; à la fermeture, il s’arrête. À la réouverture, l’avis de récupération permet de **Laisser en pause** ou de **Reprendre**. Allez dans **Lots actifs et récupérés → Voir le détail** et vérifiez les tâches en attente, interrompues et en échec avant de continuer.

- **Mettre en pause / Reprendre :** contrôler l’exécution lorsque l’état le permet.
- **Annuler :** demande confirmation ; conserve le travail déjà validé, ne défait ni l’OCR ni les embeddings terminés.
- **Relancer les échecs :** répéter les tâches en échec du lot ; **Réessayer** agit sur une seule tâche.
- **Voir le détail :** consulter les tentatives, le message ou le code d’erreur et filtrer par état. La colonne **Document** relie chaque unité à son document pour l’ouvrir et le vérifier.
- **Priorité :** dans le détail d’un lot non terminé, choisissez **Arrière-plan**, **Haute** ou **Interactive** pour décider de ce qui est traité en premier lorsqu’il y a plusieurs lots.
- **Charger plus :** consulter les enregistrements antérieurs.

Un OCR terminé sans texte peut compter comme complet. Ouvrez cette page et vérifiez le résultat ; créer un autre lot ne garantit pas qu’elle sera traitée à nouveau.

Ce que vous demandez à la main dans un document — par exemple, cliquer sur **OCRH** — passe avant les lots en arrière-plan. Cet onglet affiche aussi les processus de la [Bibliothèque](#biblioteca) : la synchronisation d’une bibliothèque Zotero et le [retraitement du texte](#reprocesar-texto), avec leur avancement, leur mise en pause et leur annulation. Ainsi que les lots préparés par un [assistant externe](#asistentes-externos), qui se contrôlent comme les vôtres.

Dans Lite, reconnaître du texte avec OCRH, comparer des documents et extraire des entités, des triplets ou un schéma personnalisé dépend de services en ligne et de clés configurées. Dans Pro, le lot utilise le moteur de chaque mode des Paramètres (**Mode OCRH**, **Embeddings BGE-M3**, **Mode LLM**) : avec les moteurs locaux, il n’y a aucun coût, mais l’ordinateur travaille davantage. Si vous avez configuré le secours Vercel, les entités, les triplets, les schémas, la correction et les résumés utilisent Vercel quand OpenRouter échoue ; pas les embeddings. **Entités** et **Triplets** sont désactivées par défaut : dans Lite, chaque document est une requête payante à OpenRouter, et la proposition du lot indique combien de documents passent par chacune avant que vous le lanciez. **Correction de l’OCR** et **Résumés** sont aussi désactivés par défaut, et la proposition indique combien de pages passent par chacun. Dans Lite, ce sont deux appels payants à OpenRouter par page. Dans Pro, **Résumés** suit le **Mode LLM** et s’exécute localement avec Gemma quand le mode est local (sans OpenRouter) ; en revanche, la **Correction de l’OCR** par lots exige encore une clé OpenRouter activée dans l’interface (même si le correcteur local Qwen3-VL existe pour les pages individuelles). Les résultats apparaissent dans le panneau de droite de chaque document, comme si vous utilisiez **NER** ou **TRIPLET** un par un, et il convient de les vérifier : ce sont des propositions du modèle. Qu’un lot affiche une progression ne garantit ni que le service soit disponible ni que chaque tâche se termine correctement.

<a id="corregir-y-resumir-por-lote"></a>
### 14.1. Corriger le texte ou résumer par lot

**Correction de l’OCR** et **Résumés** font par lot ce que **OCRC** et **OCRR/Résumé** font dans un document ([6.2](#capitulo-6-obtener-texto-de-documentos)), page par page.

**Correction de l’OCR** utilise le prompt de correction de **Paramètres → Prompts** et le modèle de correction de **Paramètres du modèle**, et remplace le texte de chaque page par la version corrigée. L’original reste enregistré : dans le document, **Texte extrait** au-dessus de la visionneuse propose **Restaurer l’OCR d’origine** pour y revenir. Chaque page n’est corrigée qu’une fois et celles qui sont déjà corrigées sont ignorées : relancer le lot ne les fait donc pas payer de nouveau. Les embeddings, les entités et les triplets existants restent tels quels : la correction change le texte et ne refait pas ce qui en dérive tant que vous ne le demandez pas. Dans un même lot, les opérations effectuées pour la première fois sur une page attendent sa correction et utilisent le texte corrigé.

**Résumés** rédige un résumé de chaque page avec le prompt de résumé de **Paramètres → Prompts** et le modèle de résumé de **Paramètres du modèle**. Il s’affiche dans le document, dans la section **Résumé** de **Texte extrait** pour cette page, et une page qui a déjà un résumé est ignorée. Si le même lot corrige aussi cette page, le résumé attend la correction et résume le texte corrigé.

Dans Lite, ce sont deux appels payants à OpenRouter par page, et ils nécessitent la clé enregistrée dans **Paramètres → API distantes → OpenRouter**. Dans Pro, **Résumés** s’exécute localement avec Gemma selon le **Mode LLM** (sans OpenRouter), tandis que la **Correction de l’OCR** par lots exige encore une clé OpenRouter activée dans l’interface, même lorsque le correcteur local existe pour les pages individuelles. Il convient de vérifier le résultat : le modèle peut omettre des données ou changer le sens, comme pour un document isolé ([6.2](#capitulo-6-obtener-texto-de-documentos)).


<a id="esquema-propio"></a>
### 14.2. Extraire un tableau avec votre propre schéma

Les entités et les triplets cherchent toujours la même chose. Avec un **schéma personnalisé**, c’est vous qui décidez quelles données extraire de chaque document, et le lot constitue un tableau avec une ligne par cas trouvé. Par exemple, pour des rapports portuaires : **navire**, **cargaison** et **destination**.

1. Dans **Laboratoire → Lots**, sous les opérations, repérez **Schéma personnalisé** et cliquez sur **Nouveau schéma**.
2. Donnez un nom au schéma et, si vous le souhaitez, choisissez dans **Modèle** un modèle réservé à ce schéma : c’est une liste avec recherche comme dans [Nouvelle enquête](#capitulo-10-investigacion), avec le catalogue OpenRouter ou avec ce que publie votre serveur propre selon le moteur actif. **Le modèle général** utilise celui de **Paramètres du modèle** ; chaque moteur garde son choix et changer de moteur le restaure sans effacer l’autre. Seul un modèle du catalogue peut être choisi ; quand le serveur propre ne publie qu’un seul modèle, il le choisit seul. Le catalogue OpenRouter se charge avec la clé enregistrée ; sans elle, le champ l’indique et propose **Ouvrir les Paramètres**. Ajoutez un **Champ** par donnée. Dans **Ce que c’est**, expliquez avec vos propres mots ce que le modèle doit chercher, par exemple « nom du navire ».
3. Pour une liste de valeurs simples, cochez **Peut se répéter** sur le champ. Pour décrire chaque personne d’un ménage, choisissez **Groupe**, nommez-le « Personnes » et cochez **Peut se répéter**. Utilisez **Ajouter un champ enfant** pour le nom et l’âge. Vous pouvez imbriquer jusqu’à cinq niveaux de groupes, par exemple pour indiquer les emplois de chaque personne.
4. Cliquez sur **Enregistrer le schéma**. Il est alors sélectionné dans **Schéma personnalisé**.
5. Avant le lot complet, essayez le schéma : sélectionnez une ou plusieurs collections puis, sous **Essai sur un échantillon**, choisissez la **Taille de l’échantillon** (de 1 à 10 documents) et cliquez sur **Traiter un échantillon aléatoire**. Seuls les documents qui ont déjà du texte sont retenus ; si aucun n’en a, passez-les d’abord par l’OCR. **Arrêter** met fin à l’essai une fois le document en cours terminé.
6. Comparez les résultats avec les documents. Au besoin, ajustez les champs, les précisions ou le modèle avec **Modifier** et enregistrez, ou changez les paramètres du modèle dans Paramètres. **Traiter à nouveau cet échantillon** reprend les mêmes documents et ajoute une colonne à côté de la précédente, avec la version du schéma, le modèle et les paramètres de chaque essai. **Traiter un échantillon aléatoire** tire un autre échantillon ; les précédents restent dans la liste **Échantillon** jusqu’à ce que vous cliquiez sur **Supprimer l’échantillon**.
7. Sélectionnez les collections et cliquez sur **Analyser la sélection**. La proposition indique combien de documents passent par le schéma. Ensuite, **Lancer le lot**.
8. Une fois le lot terminé, choisissez le schéma et cliquez sur **Afficher les résultats**. Le tableau affiche une ligne par cas, avec le document dont il provient.

Les résultats des essais restent à part : ils n’apparaissent ni dans **Afficher les résultats** ni dans les téléchargements, et le lot complet traite aussi les documents de l’échantillon. Dans Lite, chaque document de chaque essai est une requête payante à OpenRouter ; cette dépense ne s’ajoute pas à la consommation affichée pour les lots. Dans Pro, c’est le **Mode LLM** qui décide : en mode local, l’essai utilise le modèle local même si le schéma en a un autre sélectionné ; pour comparer des modèles OpenRouter, choisissez le mode OpenRouter. Chaque colonne indique le modèle qui a répondu. Si un résultat indique que la réponse n’a pas pu être lue, cela ne veut pas dire qu’il n’y a aucun cas : augmentez **maxTokens** dans **Paramètres du modèle** ou essayez un autre modèle.

**Voir la fiche** affiche chaque groupe séparément. Si la version du schéma est connue, vous pouvez corriger les valeurs, ajouter ou retirer des fiches enfants et enregistrer. Tant qu’il reste des corrections, un nouveau traitement ne remplace pas les résultats de ce document pour ce schéma. Confirmez **Restaurer l’original** uniquement pour abandonner les corrections de cette fiche et retirer sa protection.

JSON et JSONL conservent les groupes. **Télécharger le CSV** produit un tableau pour les schémas simples ou un ZIP contenant le tableau principal et un tableau par groupe. Reliez `parent_id` au `row_id` du tableau parent. `ordinal` indique la position dans le groupe.

Un document qui a déjà des résultats avec ce schéma n’est pas traité à nouveau. **Modifier** change le nom ou les champs pour les prochains lots ; les résultats antérieurs conservent les champs avec lesquels ils ont été extraits. **Supprimer** efface le schéma et tous ses résultats.

Le modèle recopie ce qu’il trouve dans le texte, mais il peut se tromper ou sauter des cas, surtout si l’OCR contient des erreurs. Vérifiez un échantillon par rapport aux documents avant d’utiliser le tableau. Dans Lite, chaque document est une requête payante à OpenRouter ; dans Pro, avec le **Mode LLM** local, le traitement se fait sur l’ordinateur. Les schémas et leurs résultats restent sur cet ordinateur : ils ne voyagent pas encore avec la synchronisation.

<a id="flujos-guardados"></a>
### 14.3. Enregistrer une combinaison comme flux

Si vous traitez toujours vos collections avec les mêmes étapes, enregistrez-les une fois pour toutes. Cochez les opérations (et le schéma personnalisé, si vous en utilisez un), cliquez sur **Enregistrer comme flux**, saisissez un nom — par exemple « Rapports portuaires » — puis **Enregistrer**. La fois suivante, choisissez-le dans **Flux enregistré** et les cases se cochent toutes seules. Un flux ne retient que ce qu’il faut cocher : les collections, vous les choisissez à chaque lot. Enregistrer avec un nom qui existe déjà le remplace.

---

<a id="capitulo-15-sincronizacion-y-nube"></a>
## Chapitre 15. Synchronisation et cloud

La synchronisation est facultative. Si vous travaillez sur un seul ordinateur, vous pouvez la laisser désactivée. Lorsque vous l’activez, EntropIA envoie les données incluses dans la synchronisation à son service cloud. Vérifiez quelles informations sont synchronisées et les conditions du service avant de vous connecter.

### 15.1. Se connecter et synchroniser

1. Ouvrez **Paramètres → Synchronisation**.
2. Connectez-vous ou choisissez **Créer un compte** si vous n’en avez pas encore. Le nouveau mot de passe doit comporter au moins 10 caractères. Après l’inscription, cliquez sur **Se connecter** : l’inscription ne lance pas la synchronisation.
3. Sous **Que voulez-vous synchroniser ?**, choisissez **Écrits uniquement** (l’option par défaut) ou **Tout**.
4. Utilisez **Synchroniser maintenant** ou activez **Synchronisation automatique** et choisissez un intervalle en minutes (minimum 1). Ces commandes s’appliquent depuis leur section, et non avec l’enregistrement des API.
5. Vérifiez les ordinateurs connectés, l’espace et votre formule. Vous pouvez révoquer d’autres ordinateurs ; pour l’ordinateur actuel, déconnectez-vous.
6. Pour cesser d’utiliser le compte sur cet ordinateur, utilisez **Se déconnecter**. Les modifications non synchronisées ne sont pas perdues : elles, et celles que vous faites sans être connecté au compte, sont envoyées lorsque vous vous reconnectez avec le même compte.

**Ce qui est synchronisé.** Il y a deux options, que vous pouvez changer à tout moment :

- **Écrits uniquement** (par défaut, quelle que soit la formule) : les documents d’Écriture, avec leurs images et leurs citations.
- **Tout :** en plus, les collections, les photos, les fichiers et le reste de la base de données. Cette option occupe plus d’espace sur le serveur.

Le choix s’applique à tous vos ordinateurs : vous le faites sur l’un d’eux et les autres l’adoptent à leur prochaine synchronisation. Il est enregistré dans votre compte, et il faut une connexion pour le modifier. Lorsque vous choisissez **Tout**, EntropIA demande une confirmation (**Tout synchroniser**), car chaque ordinateur envoie ce qui n’avait pas été envoyé et télécharge ce qui lui manque. Les ordinateurs dont la version d’EntropIA est antérieure à cette option continuent de tout synchroniser jusqu’à leur mise à jour. Revenir à **Écrits uniquement** ne supprime rien de ce qui se trouve déjà sur le serveur : tout y reste jusqu’à ce que vous le retiriez avec **Libérer de l’espace dans le cloud** ([15.2](#capitulo-15-sincronizacion-y-nube)).

> **Attention :** avec **Écrits uniquement**, vos photos et vos collections ne sont pas sauvegardées dans le cloud. Pour les protéger, faites des [sauvegardes](#copias-de-seguridad).

EntropIA (Lite et Pro) utilise le service inclus ; vous ne pouvez pas changer son adresse ni choisir des collections individuelles à synchroniser. Avec **Tout**, EntropIA peut aussi vous demander confirmation si la première synchronisation dépasse 500 Mio (environ 525 Mo).

### 15.2. États, erreurs et données

L’indicateur inférieur peut signaler que la synchronisation est à jour, qu’il y a de l’activité, une absence de connexion, une erreur, des différences entre ordinateurs ou un avertissement lié à l’heure de l’appareil. Cliquez dessus pour ouvrir les paramètres et lire plus de détails. S’il y a des différences, examinez-les avant de supposer que les deux ordinateurs ont le même contenu.

**Utilisez la même version sur tous les ordinateurs.** Lorsqu’une nouvelle version ajoute des données synchronisées (par exemple, la 1.5.0 a ajouté la phrase de chaque relation et le contexte des collections, et la 1.7.0 les alias), le premier ordinateur mis à jour qui se synchronise relève le format du compte ; les ordinateurs pas encore mis à jour ignorent ces nouvelles données jusqu’à leur mise à jour. Lite et Pro peuvent se synchroniser avec le même compte.

**Actualiser les conflits** interroge de nouveau les avertissements ; les détails peuvent être consultés dans **Journaux**. **Marquer vus** prend acte de l’avertissement : il ne permet pas de choisir une version ni ne résout manuellement la différence.

**Refaire la synchronisation complète** télécharge de nouveau l’état complet depuis le serveur en conservant les modifications locales pas encore envoyées ; c’est utile si vous devez reconstruire l’état synchronisé sur cet ordinateur. **Revérifier les fichiers** met en file d’attente leur renvoi pour les contrôler ; cela ne crée pas de copie de sécurité (c’est le rôle des [sauvegardes](#copias-de-seguridad)). **Supprimer mes données du serveur** exige le mot de passe et la confirmation **Tout supprimer**. Cette action efface les données distantes, mais conserve celles de cet ordinateur. Ne l’utilisez pas comme essai pour résoudre une erreur. **Revérifier les fichiers** n’agit qu’avec l’option **Tout**.

**Libérer de l’espace dans le cloud** n’apparaît qu’avec **Écrits uniquement**. Cette action retire du cloud les collections, les photos et les fichiers ; vos écrits restent. Elle exige le mot de passe et la confirmation **Libérer de l’espace**. Elle ne supprime rien de vos ordinateurs, mais ce qui se trouve uniquement dans le cloud est perdu : assurez-vous d’abord que vos ordinateurs contiennent tout ce dont vous avez besoin. La boîte de dialogue vous avertit s’il reste des fichiers à télécharger sur cet ordinateur ou s’il n’a jamais fini de télécharger votre bibliothèque : ce qui manque et ne se trouve pas sur un autre ordinateur est perdu. Si vous choisissez ensuite **Tout**, vos ordinateurs renvoient tout. Ce qui a été envoyé au cours de la dernière heure peut rester : répétez l’opération plus tard. Avant de libérer de l’espace, mettez EntropIA à jour et synchronisez sur tous vos ordinateurs.

> **Ce qui voyage et ce qui ne voyage pas.** Avec **Écrits uniquement**, seuls les manuscrits d’Écriture voyagent, avec leurs images. Avec **Tout**, sont synchronisés les collections (avec leur [Contexte pour l’IA](#contexto-ia)), les documents et leurs fichiers, les textes, les notes, les sujets, les annotations, les entités et leurs [alias](#alias-de-entidades), les relations (avec leur phrase d’origine), les résumés, les embeddings et les conversations du Chat. Les manuscrits d’**Écriture** sont aussi synchronisés, avec leurs images, et peuvent être partagés avec un autre compte ([11.8](#compartir-manuscrito)) ; les enquêtes terminées ou en échec voyagent avec leur rapport ([10.4](#capitulo-10-investigacion)). Ne sont **pas** synchronisés le catalogue ni les PDF de la [Bibliothèque](#biblioteca) (chaque ordinateur les synchronise depuis son Zotero, et leurs annotations voyagent par Zotero), les **Versions précédentes** des transcriptions (`transcription_versions`), les assistants externes appairés et leurs dossiers d’entrée, les conversations du chat d’aide, l’historique des traitements de chaque document, les schémas personnalisés et leurs tableaux, les flux enregistrés, les collections d’exemple, les clés des fournisseurs ni les préférences d’Apparence. Lorsque le serveur prend en charge le canal dérivé de la Bibliothèque, les résultats payants d’OCR par page et les embeddings dérivés de ces œuvres sont synchronisés, pour qu’un autre ordinateur du même compte n’ait pas à les payer de nouveau ([12.4](#biblioteca)).

![Décider, se connecter, configurer et vérifier l’état de la synchronisation.](images/14-sincronizacion-opcional.svg)

### 15.3. Demander une autre formule de synchronisation

Si vous avez besoin d’une autre capacité, ouvrez **Demander un changement de formule**, choisissez une formule dans le catalogue disponible, ajoutez une note facultative et cliquez sur **Envoyer la demande**. **Demande en cours d’examen** signifie qu’un administrateur doit l’examiner : ce n’est ni un paiement ni un changement immédiat. Les formules de synchronisation n’apportent pas de crédits pour OpenRouter, AssemblyAI ni GLM-OCR.

---

<a id="capitulo-16-configuracion-y-herramientas-generales"></a>
## Chapitre 16. Paramètres et outils généraux

![Capture des Paramètres dans un Lite fraîchement installé : cartes OpenRouter, Secours Vercel AI Gateway et AssemblyAI encore sans clé enregistrée, et la rangée d’onglets, dont Assistants et Apparence.](images/EntropIA-Configuracion.webp)

Ouvrez **Paramètres** avec le bouton en forme d’engrenage de la barre supérieure. Lite compte **13 onglets** et Pro **15 onglets**, car il ajoute **Moteurs** (l’onglet initial dans Pro) et **Dépendances d’IA**. Si vous quittez les Paramètres ou appuyez sur **Esc** avec des modifications non enregistrées, un avertissement vous propose de revenir enregistrer ou de confirmer avec **Abandonner les modifications** :

| Onglet | À quoi il sert | Recommandation initiale |
|---|---|---|
| **Moteurs** *(Pro uniquement, initial)* | Choisir où s’exécute chaque tâche (**Mode LLM**, **Mode STT**, **Mode OCRH**, **Embeddings BGE-M3**, **Moteur OCRL** et **Détection de la mise en page**) ([16.7](#motores-locales-pro)). | Dans Pro, commencez par là pour décider ce qui s’exécute en local et ce qui part dans le cloud. |
| **Modèles locaux** | Télécharger, suivre l’avancement et supprimer les modèles locaux : dans Lite, le **Paquet OCRL** et **Recadrage des pages** ; dans Pro, aussi les autres (**Gemma**, **BGE-M3**, **Reranker RAG**, **GLM-OCR**, **PaddleOCR-VL 1.6 GGUF**, **Qwen3-VL**) et le serveur local `llama-server` ([16.7](#motores-locales-pro)). | Ne téléchargez que les modèles des tâches que vous allez exécuter en local. |
| **API distantes** | Connecter, activer ou désactiver les services qui reconnaissent le texte, transcrivent l’audio et aident aux tâches d’IA. | Ne configurez que ceux que vous allez utiliser ; testez la connexion et enregistrez. |
| **Prompts** | Consulter les instructions qu’EntropIA suit pour corriger le texte, résumer ou proposer des noms et des relations. | Conservez les valeurs initiales si vous n’avez pas besoin de les changer. |
| **Paramètres du modèle** | Régler le modèle et la façon dont il prépare chaque réponse. | Laissez les valeurs par défaut. |
| **Paramètres RAG** | Choisir quels passages de vos documents le Chat consulte, combien il en utilise et quelle part de la conversation précédente il prend en compte. | Laissez les valeurs par défaut tant que vous n’avez pas de besoin précis. |
| **Agent** | Régler les paramètres de l’[Agent d’enquête](#capitulo-10-investigacion) : sortie, réseau et nouvelles tentatives, archive, récupération et questions. | Laissez les valeurs par défaut ; seules les enquêtes créées ensuite changent. |
| **Synchronisation** | Connecter le compte et partager des données entre ordinateurs. | Ne l’activez pas si vous n’avez pas besoin d’utiliser plus d’un ordinateur. |
| **Assistants** | Permettre à un assistant externe (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou un autre assistant MCP) de consulter l’archive, le connecter en un clic, lui donner des autorisations et choisir ses dossiers d’entrée ([13.4](#asistentes-externos)). | Laissez-la désactivée si vous n’utilisez pas d’assistant externe. |
| **Aide** | Modèle, contexte, longueur de réponse, température, historique, tours de l’agent et réponses locales du chat d’aide ([13.5](#ayuda-en-la-app)). | Laissez les valeurs par défaut ; un modèle vide utilise le modèle général. |
| **Dépendances d’IA** *(Pro uniquement)* | Préparer EntropIA Pro en un clic, activer le GPU NVIDIA, consulter l’inventaire des modèles et serveurs locaux, et réparer ou réinitialiser l’environnement ([16.7](#motores-locales-pro)). | Consultez-le si un moteur local ne répond pas ou pour préparer l’ordinateur de zéro. |
| **Journaux** | Lire les messages d’activité et d’erreur. | Notez le message affiché avant de le communiquer à l’assistance. |
| **Sauvegardes** | Choisir le dossier et la fréquence des sauvegardes, et en faire une sur-le-champ. | Choisissez un dossier sur un autre disque et activez une sauvegarde automatique. |
| **Maintenance** | **Index de recherche → Rejoindre les mots coupés par un trait d’union en fin de ligne** (activée par défaut) et vérification/réparation des versions d’images qui ne correspondent pas à leur mise en page ([16.6](#mantenimiento)). | Utilisez-la si vous voyez des avertissements « autre version de l’image » dans de nombreux documents. |
| **Apparence** | Changer le thème, le contraste, le zoom de l’interface, la typographie et la langue. | Réglez la lisibilité avant de commencer une longue session. |

Dans **Pro**, toute la configuration locale est regroupée dans trois onglets : **Moteurs**, **Modèles locaux** et **Dépendances d’IA** ([16.7](#motores-locales-pro)). Lite n’a que **Modèles locaux** : son seul moteur local de reconnaissance de texte est OCRL.

<a id="laboratorio"></a>
**Laboratoire.** **Lots** et **Alias** ne se trouvent pas dans les Paramètres. Ouvrez **Laboratoire** avec l’icône de tubes à essai de la barre supérieure, juste après **Agent d’enquête** :

| Onglet | À quoi il sert | Recommandation initiale |
|---|---|---|
| **Lots** | Traiter plusieurs collections : OCR, embeddings, entités, triplets, correction de l’OCR, résumés et schémas personnalisés ; suivre aussi la synchronisation de la Bibliothèque. | Faites d’abord un essai avec une petite collection. |
| **Alias** | Voir, modifier et supprimer les [alias d’entités](#alias-de-entidades) et examiner les **Suggestions**. | N’acceptez que les groupes que vous avez vérifiés. |

### 16.1. Configurer les fournisseurs

Dans **API distantes**, chacune des cinq cartes de fournisseur (**OpenRouter**, **Secours : Vercel AI Gateway**, **AssemblyAI**, **GLM-OCR** et **Zotero**) comporte en outre l’interrupteur **Utiliser cette API** : le désactiver suspend l’utilisation de ce service sans effacer la clé enregistrée dans le trousseau du système, et le réactiver le remet en service immédiatement. Dans Lite, la carte **OCR de la Bibliothèque** choisit avec quoi sont lues les pages numérisées de vos œuvres Zotero : **OCRH**, la valeur initiale, ou **OCRL** ([12.4](#biblioteca)).

1. Repérez le fournisseur de la tâche dont vous avez besoin et assurez-vous que **Utiliser cette API** est activé.
2. Collez la clé d’accès dans **Clé d’API**. Utilisez la commande pour l’afficher ou la masquer lors de la vérification.
3. Cliquez sur **Tester la connexion**.
4. Une fois le test réussi, cliquez sur **Enregistrer les modifications**.

| Fournisseur | Fonctions qui l’utilisent (dans Pro, lorsque vous choisissez le mode distant ou automatique) |
|---|---|
| **GLM-OCR / z.ai** | OCRH des images et des PDF compatibles. |
| **AssemblyAI** | Transcrit l’audio et permet de dicter au microphone. Le sélecteur **Identification des intervenants dans l’audio des collections** contrôle la séparation des interventions en STT ; la dictée n’utilise pas cette identification. |
| **OpenRouter** | Correction, résumés, Chat, Enquête, agent d’Écriture, entités, relations, schémas personnalisés, embeddings et recherche par le sens dans la Bibliothèque. Il dispose de champs distincts pour **Modèle génératif** et **Modèle d’embeddings**. Le [chat d’aide](#ayuda-en-la-app) utilise aussi cette clé. |
| **Serveur compatible OpenAI (facultatif)** | Champ de la carte OpenRouter. Si vous saisissez l’adresse d’un serveur à vous compatible avec l’API d’OpenAI (vLLM, Ollama ou une passerelle), la génération de texte distante va vers ce serveur au lieu d’OpenRouter, avec le modèle déjà configuré et sans clé. |
| **Secours : Vercel AI Gateway** | Facultatif. Si OpenRouter ne répond pas, est saturé ou n’a plus de crédit, les requêtes de texte vont vers Vercel avec le même modèle. |
| **Zotero** | Facultatif. Enregistre une clé de la Web API de Zotero. Elle est utilisée par les [annotations de la Bibliothèque](#anotaciones-zotero) (qui ont besoin d’une autorisation d’écriture sur la bibliothèque personnelle) et par **Copier vers Zotero** du Navigateur, qui s’en sert pour compléter les champs vides d’une œuvre déjà présente dans Zotero. Elle n’est **pas** nécessaire pour citer, synchroniser ou chercher dans la Bibliothèque, qui utilisent le Zotero de cet ordinateur. |

Une clé valide ne garantit ni que le service fonctionne ni que votre compte autorise d’autres utilisations à ce moment-là. Avant d’envoyer des documents sensibles, vérifiez comment le service traite les données. EntropIA envoie le contenu nécessaire pour reconnaître, transcrire ou générer une réponse.

**Obtenir une clé d’API** ouvre le site du fournisseur ; le compte et sa facturation se gèrent là-bas. Les champs permettent d’afficher ou de masquer la clé et signalent quand une clé est enregistrée dans le magasin du système. Ne l’incluez pas dans des captures d’écran ni dans des messages à l’assistance.

**Serveur compatible OpenAI.** Il sert à utiliser des modèles qui tournent sur votre propre machine ou sur un serveur de votre institution. Saisissez son adresse de base (par exemple `http://localhost:11434/v1` pour Ollama) : tant qu’elle est renseignée, la génération de texte distante va vers ce serveur au lieu d’OpenRouter, sans clé et sans secours Vercel, et les erreurs nomment le serveur. Chaque champ de modèle affiche alors ce que ce serveur publie (`GET <base>/v1/models`) : sans suggestions, avec la liste complète ; quand il ne publie qu’un seul modèle, il le choisit seul ; quand le modèle enregistré n’y figure plus, il signale **« {id} » ne figure pas au catalogue : il est conservé jusqu’à votre prochain choix.** et le conserve ; quand le serveur ne répond pas, il signale **Impossible de charger le catalogue : {error}** et n’accepte aucune nouvelle sélection, et quand il ne liste rien il affiche **Le serveur n’a listé aucun modèle.** OpenRouter et le serveur propre gardent un choix distinct par fonction : changer de moteur restaure chacun sans jamais effacer l’autre. Les embeddings et le reclassement continuent d’utiliser OpenRouter (ou les moteurs locaux de Pro). Videz le champ pour revenir à OpenRouter. Le Chat de recherche et l’Aide n’utilisent jamais le serveur propre ; Enquêter et l’Agent d’écriture utilisent toujours OpenRouter.

Chaque champ de modèle est une liste avec recherche dont les options dépendent du moteur qui le sert. Sur **Local** (Pro), il affiche le modèle local en lecture seule : le modèle de texte configuré dans **Modèles locaux** pour la génération et le modèle local de correction pour l’OCRC, avec **Servi par le moteur local (lecture seule).** Avec OpenRouter, la liste vide propose d’abord les modèles suggérés (`openai/gpt-6-luna`, `anthropic/claude-haiku-5.5`, `google/gemini-2.5-flash-lite`, `z-ai/glm-5.3-flash`, `minimax/minimax-m3.1-flash`) quand ils sont disponibles, et la frappe cherche dans tout le catalogue par identifiant et par nom, jusqu’à 50 correspondances (**{count} de plus : continuez à taper pour affiner**). Seul un modèle du catalogue peut être choisi. Dans OpenRouter, gardez un identifiant valide pour **Modèle génératif** et un autre compatible pour **Modèle d’embeddings**. En **Automatique** (Pro), le champ montre le modèle distant avec **Mode auto : le modèle local ({model}) répond en premier ; ce champ modifie le modèle distant.** Les valeurs par défaut actuelles sont **`openai/gpt-6-luna`** comme modèle général, **`google/gemini-2.5-flash-lite`** pour la correction de l’OCR (dans **Paramètres du modèle**), **`baai/bge-m3`** pour les embeddings et **`cohere/rerank-4-fast`** comme *reranker* dans Lite (dans **Paramètres RAG**). Un modèle qui apparaît sur une capture d’écran est un exemple de cette installation, non une recommandation ni une garantie de disponibilité.

**Secours Vercel.** Dans la carte **Secours : Vercel AI Gateway**, le lien mène à la page des clés de Vercel. Collez la **Clé Vercel AI Gateway**, cliquez sur **Enregistrer** puis sur **Tester la connexion** : **Connexion prête : Vercel a répondu** confirme que cela fonctionne. Vercel ne traite aucune requête tant que le compte n’a pas de carte de crédit enregistrée ; le test le signale. Le secours couvre la correction, les résumés, les entités, les triplets, les schémas personnalisés et le Chat. Il ne couvre pas **Enquêter**, l’**agent d’Écriture**, les embeddings ni le reclassement des passages, qui dépendent toujours d’OpenRouter. **Supprimer** retire la clé.

**Clé Zotero.** Dans la carte **Zotero**, collez la **Clé d’API Zotero** créée sur zotero.org et cliquez sur **Vérifier la clé** : le compte et les autorisations sur la bibliothèque personnelle et les groupes s’affichent. Les modifications faites par la Web API arrivent dans votre Zotero local lorsque Zotero se synchronise.

**Retirer une clé.** À côté de chaque clé enregistrée (OpenRouter, AssemblyAI, GLM-OCR et Zotero), un bouton **Effacer la clé …** est disponible. Il demande confirmation, efface la clé du magasin du système et laisse non configurées les fonctions qui l’utilisent jusqu’à ce que vous en saisissiez une autre.

**Tester la connexion n’enregistre pas la clé.** Après **Enregistrer les modifications**, le champ peut rester vide alors que l’état indique qu’un identifiant est stocké ; cela ne signifie pas qu’il a été effacé. Avec le champ vide, le test peut utiliser la clé enregistrée. Une connexion réussie ne garantit pas non plus le quota ni la disponibilité de tous les modèles. Le test de GLM-OCR fait une vraie requête au fournisseur sur une image de test.

### 16.2. Prompts, Paramètres du modèle, Paramètres RAG et Agent

**Prompts** permet de consulter ou de modifier les instructions. Conservez le marqueur **`{text}`**, qui insère le contenu à traiter. **Valider les modifications** signale les exigences manquantes ; **Rétablir la valeur par défaut** récupère le texte initial. Enregistrez après avoir rétabli. Si l’enregistrement vous emmène vers un autre onglet, corrigez le paramètre signalé : les réglages des modèles et du RAG sont aussi validés.

**Paramètres du modèle** organise les réglages pour des tâches comme corriger le texte, résumer ou proposer des noms et des relations. **Paramètres RAG** permet de choisir quels passages de vos documents le Chat consulte, combien il en utilise et quelle part de la conversation précédente il conserve. Pour un usage courant, laissez ces commandes telles quelles. Si vous les modifiez, notez les valeurs précédentes.

Référence avancée des **Paramètres du modèle**, par processus (correction de l’OCR, résumé, NER et triplets) :

| Paramètre | Plage ou fonction |
|---|---|
| `model` | Liste avec recherche du modèle pour ce processus, selon le moteur qui le sert ; seuls les modèles du catalogue sont admis. |
| `temperature` | 0–2 ; règle la variation de la réponse, pas l’exactitude factuelle. |
| `maxTokens` | 1–16000 ; limite la longueur de la sortie. |
| `topP` / `topK` | 0–1 / 0–1000 ; ajustent la sélection de la sortie. |
| `presencePenalty` / `frequencyPenalty` | −2 à 2 ; pénalités de présence et de fréquence. |
| `stopSequences` | Jusqu’à 4 séquences, une par ligne, qui arrêtent la sortie. |
| **Raisonnement** | Combien le modèle réfléchit avant de répondre : **Par défaut du modèle**, **Désactivé**, **Faible**, **Moyen** ou **Élevé**. Sa réflexion compte dans `maxTokens` : un modèle qui raisonne beaucoup peut renvoyer une réponse vide ou prendre trop de temps. L’application demande au serveur si le modèle raisonne : sinon, le contrôle est désactivé ; s’il ne fait qu’activer ou désactiver le raisonnement, comme beaucoup de modèles Ollama, elle propose **Désactivé** et **Activé**. NER démarre sur **Désactivé**. S’applique à OpenRouter et au serveur propre, pas au moteur local de Pro. |

La fiche **Writing agent** est celle de l’**Agent** de l’**Écriture** (orthographe, rédaction, clarté et les autres actions). Elle n’a que `model`, `temperature`, `maxTokens` (1024–131072) et **Raisonnement**, car l’agent n’utilise pas les autres paramètres ; il interroge toujours OpenRouter, même avec un serveur propre, et n’hérite pas du modèle général. Sa liste est celle d’OpenRouter (suggérés d’abord, catalogue complet à la frappe). Elle démarre avec `anthropic/claude-sonnet-5.5`, un raisonnement **Moyen** et 16384 tokens.

Dans **Paramètres RAG**, le modèle de *reranker* réordonne les passages récupérés et ne remplace pas le modèle qui rédige la réponse. Le modèle du Chat ne va jamais vers le serveur propre : sur **Local** il affiche le modèle local en lecture seule et dans les autres modes il propose le catalogue OpenRouter. Changez un réglage à la fois et comparez avec une requête connue ; les limites du fournisseur peuvent être plus restrictives que celles du formulaire. Le chat a aussi **Raisonnement**, le même contrôle que dans les Paramètres du modèle, réglé sur **Moyen** au départ ; le chat n’utilise qu’OpenRouter, c’est donc là que l’application vérifie si le modèle raisonne.

**Agent** regroupe les **Paramètres de l’agent d’Enquête**, en cinq groupes :

| Groupe | Ce qu’il règle |
|---|---|
| **Modèle et sortie** | Le plafond de sortie, la température et le **Raisonnement** de chaque réponse du modèle. Le raisonnement démarre à **Moyen** ; si le modèle ne raisonne pas, le sélecteur est désactivé. |
| **Réseau et nouvelles tentatives** | Combien de temps chaque tentative attend avant d’abandonner et les délais entre les nouvelles tentatives. |
| **Archive** | La taille des lots et des fragments de texte que l’agent lit dans le corpus, et la fenêtre des citations. |
| **Récupération** | Combien de candidats rapporte chaque recherche, comment ils sont fusionnés et réordonnés et combien de caractères compte chaque fragment. |
| **Clarification et requêtes** | Combien de questions il pose au minimum avant d’établir le plan et combien de requêtes il prépare par modalité. |

Chaque champ affiche sa valeur **Par défaut**, et **Rétablir les valeurs par défaut** les récupère toutes. Les valeurs numériques utilisent le contrôle − / valeur / + : les boutons − et + montent ou descendent dans la plage et la valeur peut aussi être saisie au clavier. Une valeur hors plage affiche la raison et n’est pas enregistrée. Les paramètres **sont figés à la création de l’enquête** : les modifier ici n’affecte pas les enquêtes existantes, seulement celles que vous créerez ensuite.

### 16.3. Apparence, langue et accessibilité visuelle

Ouvrez **Paramètres → Apparence**. Les réglages visuels ne sont plus dans la barre supérieure. Ils s’appliquent dès que vous les choisissez ; ils ne modifient pas le contenu des documents.

- **Thème :** **Sombre**, **Chaud**, **Clair**, **Lite**, **Papier**, **Forêt** ou **Vif**. **Papier** imite le papier d’archive et convient à la lecture de numérisations pendant des heures ; **Forêt** est sombre avec des touches vertes ; **Vif** est le plus voyant, violet et fuchsia. Tous gardent le texte lisible aux trois niveaux de contraste. « Lite » est le nom d’un thème visuel ; ce n’est pas un changement de produit vers Pro.
- **Contraste :** **Contraste doux**, **Contraste normal** ou **Contraste élevé**.
- **Zoom :** cliquez sur **+** ou **−**, ou sur **Réinitialiser le zoom**. La plage va de 75 % à 125 % par pas de 5 %. Sous Windows, vous pouvez utiliser **Ctrl +**, **Ctrl −** et **Ctrl 0**.
- **Typographie :** options **Académique**, **Moderne**, **Éditoriale** et **Archive**.
- **Langue :** **Español**, **English**, **Português** ou **Français**. Elle change les textes de l’interface, pas la langue de vos documents. En portugais et en français, les libellés des étapes de l’assistant d’Aide et les instructions pour connecter des assistants apparaissent encore en anglais ; les questions fréquentes de l’Aide et le manuel dans lequel elle cherche suivent la langue choisie.

La navigation se gère en dehors d’Apparence :

- **Barre latérale :** sur un seul écran et dans Collections, **Ctrl+B** réduit ou affiche l’explorateur. En vue partagée, l’explorateur s’ouvre comme un panneau au-dessus de la zone active ; voir [onglets et vue partagée](#pestanas-y-vista-dividida).
- **Onglets et vue partagée :** permettent de travailler avec jusqu’à quatre parcours et d’en voir deux à la fois depuis la barre supérieure.

### 16.4. Base de données, état et avertissements

Le bouton **Base de données** ouvre l’**Explorateur de base de données**, une page en lecture seule pour consulter des listes de données, rechercher et trier leurs éléments et télécharger un tableau en JSON ou en CSV. Elle ne permet ni de récupérer des documents ni d’enregistrer une sauvegarde complète.

![Capture de l’Explorateur de base de données : sélecteur de table, filtre simple, lignes par page, données, commandes de copie et téléchargement JSON ou CSV.](images/EntropIA-Base.webp)

1. Choisissez une **Table** dans le sélecteur.
2. Utilisez **Filtre simple** pour restreindre ce que vous voyez.
3. Cliquez sur un en-tête pour trier et choisissez **25, 50 ou 100 Lignes par page**.
4. Utilisez les commandes de copie ou d’agrandissement pour lire une cellule longue ; Esc ferme l’agrandissement.
5. Si vous devez partager des données, choisissez **JSON** ou **CSV** et vérifiez le fichier téléchargé avant de l’envoyer : il peut contenir du texte de vos sources.

Le téléchargement respecte le filtre et le tri et contient **toutes les lignes correspondantes, pas seulement la page visible**. Pour télécharger toute la table, videz **Filtre simple** avant d’exporter.

Il n’est pas nécessaire d’utiliser cet outil pour importer, reconnaître du texte ou écrire. C’est une consultation avancée, ni un éditeur de base de données ni un mécanisme de restauration : c’est le rôle des [sauvegardes](#copias-de-seguridad).

La barre inférieure affiche aussi les lots, la synchronisation et, le cas échéant, la cloche des notifications. Un avis de mise à jour peut proposer **Voir la mise à jour**, qui ouvre la fiche du Microsoft Store ; il n’installe pas la mise à jour.
Le pied de page comprend aussi des liens vers GitHub et HLab.

### 16.5. Consulter les journaux pour demander de l’aide

Dans **Paramètres → Journaux**, **Refrescar** (*actualiser*) met la vue à jour et **Copiar** (*copier*) copie les 20 derniers enregistrements affichés. **Abrir carpeta** (*ouvrir le dossier*) donne accès aux fichiers journaux ; **Limpiar** (*effacer*) supprime les enregistrements correspondants. Conservez le message nécessaire avant d’effacer et vérifiez s’il contient des chemins ou des données sensibles avant de le partager.

<a id="mantenimiento"></a>
### 16.6. Maintenance : index de recherche et versions d’images

**Paramètres → Maintenance** regroupe deux outils de maintenance de votre archive :

**Index de recherche → Rejoindre les mots coupés par un trait d’union en fin de ligne.** Activée par défaut, elle permet à la recherche de trouver « travailleurs » même si l’OCR a laissé « travail- » et « leurs » sur deux lignes différentes. Elle ne modifie le texte enregistré d’aucun document ; si vous la changez, l’index de recherche est reconstruit automatiquement en arrière-plan.

**Vérifier les versions d’images.** Les versions antérieures à la 1.6.0 n’enregistraient pas de quel fichier provenait la mise en page d’une image, et une image modifiée pouvait finir par afficher une version différente de celle sur laquelle ses zones avaient été calculées :

1. Cliquez sur **Vérifier**. L’avancement s’affiche (**Vérification de N images sur M…**). Rien n’est encore modifié.
2. Lisez le **Résultat de la vérification** : combien d’images avec mise en page ont été vérifiées, combien correspondent, combien **Affichent une version plus ancienne que leur mise en page** (réparables) et les cas qui ne sont pas traités automatiquement (plusieurs versions correspondent, la version qui correspond est postérieure à la mise en page, aucune ne correspond ou le fichier manque).
3. Dans **Images à réparer**, chaque ligne indique ce qui est affiché et de quelle version est la mise en page. Cochez celles que vous voulez (**Tout sélectionner** / **Aucune**). **Enregistrer aussi la source de N mises en page antérieures** enregistre de quel fichier proviennent les anciennes mises en page qui correspondent sans ambiguïté.
4. Dans **Images avec la mise en page d’une autre version** apparaissent les images dont la mise en page doit être vérifiée ou recalculée à la main (par exemple, des images plus récentes que leur mise en page). Chaque ligne propose le bouton **Ouvrir**, qui ouvre cette image dans un nouvel onglet, directement sur l’onglet **Mise en page**.
5. Cliquez sur **Appliquer** et confirmez. **Aucun fichier n’est supprimé ni modifié** : seule change la version affichée. À la fin, **Terminé** indique combien d’images ont été réparées.

Si l’archive a changé entre la vérification et l’application, rien n’est appliqué et il faut relancer la vérification. Chaque réparation est consignée dans l’[historique des traitements](#historial-de-procesos).

<a id="motores-locales-pro"></a>
### 16.7. Moteurs, modèles locaux et dépendances d’IA (Pro uniquement)

EntropIA Pro intègre des moteurs d’IA qui s’exécutent sur votre ordinateur et organise leur configuration en trois onglets : **Moteurs** (onglet initial dans Pro), **Modèles locaux** et **Dépendances d’IA**. La première fois que vous ouvrez Pro, il télécharge sa **base d’IA** (environ 2,2 Go, vérifiée par signature), puis installe les dépendances ; un avis affiche l’avancement et permet de mettre en pause ou de réessayer. Les modèles plus volumineux se téléchargent depuis **Modèles locaux** ou avec **Préparer EntropIA Pro**.

#### Onglet Moteurs

| Réglage (dans **Moteurs**) | Options | Remarques |
|---|---|---|
| **Mode LLM** | **Local**, **OpenRouter**, **Automatique** | Le modèle local (Gemma) s’exécute avec llama.cpp, hors ligne. Automatique privilégie le local et utilise OpenRouter en secours. Concerne les résumés (y compris par lots), les relations, les schémas, le Chat, l’aide locale et la sélection de Qwen3-VL dans `OCRC`. |
| **Embeddings BGE-M3** | **API OpenRouter** ou **ONNX local** | **Dossier du modèle BGE-M3 local** permet de pointer vers un autre dossier contenant `model.onnx`, `model.onnx_data` et `tokenizer.json`. |
| **Mode STT** | **Local**, **AssemblyAI**, **Automatique** | **Moteur STT local** : **Parakeet (rapide)** (environ 2,5 Go, 25 langues ; ne nécessite pas l’environnement Python) ou **Whisper** (nécessite Faster Whisper dans **Dépendances d’IA**). **Détecter les intervenants** : jusqu’à 4, Parakeet uniquement (environ 400 Mo de plus). |
| **Mode OCRH** | **Local**, **GLM-OCR (z.ai)**, **Automatique** | **Moteur OCRH local** : **Automatique** (GLM-OCR local ou PaddleOCR-VL 1.6 GGUF sur GPU s’ils sont installés ; sinon PaddleOCR-VL sur CPU), **GLM-OCR local** (~1,4 Go, GPU ≥4 Go de VRAM), **PaddleOCR-VL 1.6 GGUF** (sur GPU via `llama-server`) ou **PaddleOCR-VL** (CPU). Se change sans redémarrer. |
| **Moteur OCRL** | **PP-DocLayoutV3 + PP-OCRv5 Latin** (par défaut) ou **PP-DocLayoutV4 + PP-OCRv6 Tiny** | Le premier est fourni avec la base d’IA de Pro et c’est celui que Pro utilisait déjà : une mise à jour ne change pas votre moteur, sauf si vous aviez choisi le profil **Rapide (PP-OCRv6 Tiny)** des versions précédentes : ce profil n’existe plus et, pour rester avec Tiny, il faut choisir le second. Le second est celui d’EntropIA Lite, l’option la plus rapide : dans les tests du projet, il a mis environ deux fois moins de temps et trouvé moins de mots. Il se télécharge une seule fois (67 MiB), la première fois que vous utilisez l’OCRL après l’avoir choisi et après vous avoir demandé, ou depuis **Modèles locaux**. Le moteur choisi vaut pour le bouton **OCRL**, les lots et la Bibliothèque. |
| **Détection de la mise en page** | **Seuil de détection des zones** (`0,1` à `0,9` ; par défaut `0,4`) | Utilise `PP-DocLayoutV3` avant la lecture, partagé par l’OCRL avec PP-OCRv5 Latin et l’OCRH local (GLM-OCR et PaddleOCR-VL) pour détecter les mêmes zones de texte, titres et images. PP-DocLayoutV4 n’utilise pas ce seuil. Plus bas, il trouve plus de zones (et plus de bruit dans les marges) ; plus haut, il peut manquer des titres. S’applique à partir de la prochaine page que vous traitez. |

#### Onglet Modèles locaux

Il regroupe les cartes de téléchargement et de gestion des modèles installés sur l’ordinateur, avec leur état, une barre de progression, **Télécharger les modèles**, **Relancer le téléchargement** et des boutons pour libérer de l’espace (**Supprimer les modèles** ou **Supprimer le paquet OCRL**). Dans Lite, il n’affiche que le paquet OCRL et le recadrage des pages :

- **Modèle local :** fichier GGUF pour le Chat, les résumés, les relations, les schémas et l’aide locale. Sans lui, ces fonctions utilisent OpenRouter (s’il est configuré) ou restent désactivées.
- **Embeddings BGE-M3 :** téléchargement du modèle ONNX local.
- **Reranker RAG local :** `BGE Reranker v2 M3` (environ 561 Mo) pour réordonner les passages du Chat sur l’ordinateur.
- **GLM-OCR local :** modèles (~1,4 Go) pour l’OCRH de haute précision sur GPU (≥4 Go de VRAM).
- **PaddleOCR-VL 1.6 GGUF :** variante GGUF de PaddleOCR-VL accélérée sur GPU via `llama-server`.
- **Correcteur local (Qwen3-VL) :** modèle de 4B (~2,9 Go, GPU ≥6 Go de VRAM). En **Mode LLM** **Local** ou **Automatique**, `OCRC` le privilégie automatiquement lorsqu’il est installé et qu’un GPU compatible est présent, même si vous avez une clé OpenRouter enregistrée.
- **Paquet OCRL (PP-DocLayoutV4 + PP-OCRv6 Tiny) :** le moteur OCRL de Lite (67 MiB) ; dans Pro, il n’est nécessaire que si vous le choisissez dans **Moteur OCRL**. Vous pouvez le retirer quand vous voulez avec **Supprimer le paquet OCRL**.

**Serveur local (`llama-server`).** GLM-OCR local, **PaddleOCR-VL 1.6 GGUF**, le correcteur **Qwen3-VL** et **Gemma 4 sur GPU** (pour le Chat interactif et l’aide locale) partagent le serveur local `llama-server`. L’application détecte votre carte graphique et télécharge avec **Télécharger llama-server** la compilation qui convient : **CUDA** sous Windows avec un GPU NVIDIA (~656 Mo), **Vulkan** sous Windows avec un GPU AMD ou Intel (~33 Mo), **ROCm/HIP** sous Linux avec un GPU AMD ou Intel (~244 Mo, avec un secours **Vulkan** d’environ 32 Mo) et **Metal** sous macOS avec Apple Silicon (~12 Mo). Sous Linux Pro (`.deb`), la compilation CUDA de `llama-server` est déjà incluse dans l’installateur. Il faut au moins 4 Go de mémoire vidéo pour l’OCRH sur GPU et 6 Go pour Qwen3-VL ou l’IA de texte sur GPU ; la carte prévient lorsque la carte graphique ne suffit pas. Sans GPU compatible, la carte indique que rien n’est téléchargé et qu’il vaut mieux utiliser PaddleOCR-VL sur CPU et la correction par OpenRouter. Les modèles et le serveur sont stockés dans les dossiers de l’application et ne sont pas inclus dans les sauvegardes : ils se téléchargent de nouveau.

#### Onglet Dépendances d’IA

- **Préparer EntropIA Pro :** bouton en un clic qui installe le runtime de base, les dépendances Python et tous les modèles locaux adaptés à votre ordinateur. Il télécharge **un fichier à la fois**, vérifie d’abord l’espace libre sur le disque et permet de reprendre ou de réessayer si la connexion est interrompue.
- **Votre ordinateur dispose d’un GPU NVIDIA → Utiliser le GPU :** lorsqu’il détecte un GPU NVIDIA avec au moins 8 Go de VRAM et un pilote à jour (≥576 sous Windows ou ≥575 sous Linux), il propose cet interrupteur pour télécharger et activer le paquet CUDA du runtime local.
- **Modèles et serveurs locaux :** inventaire résumé avec l’état de chaque runtime, serveur et modèle disponible sur l’ordinateur.
- **Base d’IA et composants Python :** liste l’état de Python, PaddleOCR, Faster Whisper (nécessaire uniquement si vous choisissez Whisper comme moteur STT), spaCy et son modèle espagnol, avec **Installer** par composant ou pour tous à la fois. Si la base d’IA n’a pas pu être préparée, il explique pourquoi (pas de connexion, version sans base publiée, source non fiable) et propose **Réparer le runtime**. **Confirmer la réinitialisation de l’environnement** efface l’environnement local pour le réinstaller de zéro. Un badge sur l’onglet signale quand quelque chose demande votre attention.

Un assistant externe ou le chat d’aide disposant de l’autorisation de modification peut consulter cet état et lancer le téléchargement de n’importe lequel des 9 composants locaux (y compris `paddle_vl`, `parakeet` et `llama_server`) avec l’outil MCP `models_setup` ; cela ne coûte rien, mais télécharge plusieurs Go.

---

<a id="capitulo-17-exportar-y-descargar"></a>
## Chapitre 17. Exporter, télécharger et sauvegarder

Choisissez le format selon ce que vous voulez conserver. Les boutons d’exportation ne sont pas équivalents et tous n’incluent pas les fichiers originaux. Pour conserver **tout** — base de données et fichiers —, utilisez les [sauvegardes](#copias-de-seguridad).

| Depuis | Action/format | Ce qu’il conserve ou ce qu’il faut savoir |
|---|---|---|
| Collection | **Télécharger le texte de la collection** : TXT, Markdown, PDF, Word ou CSV. | Tout le texte extrait de la collection dans un seul fichier, document par document, en signalant le texte natif. |
| Collection | **Exporter vers EntropIA Web** | Envoie la collection directement sur votre compte. |
| Collection | **Télécharger un fichier pour EntropIA Web** | Enregistrez le fichier et importez-le dans EntropIA Web. Vous pouvez inclure les images et les PDF, mais pas les fichiers audio. Vous ne pouvez pas l’utiliser pour reconstruire la collection. |
| Document → **Texte extrait au-dessus de la visionneuse**, pour les PDF/images | **Copier** et **Télécharger** en Markdown, PDF ou Word (`.docx`). | Texte OCR de la page sélectionnée. La transcription audio n’a pas ce menu ; copiez son champ modifiable à la main. |
| Chat de recherche | Télécharger la conversation en PDF depuis l’historique. | Enregistre dans Téléchargements les questions, les réponses et les titres des sources, pas les fichiers originaux. |
| Enquête | Télécharger en Markdown, HTML ou Word (`.docx`). | Enregistre le rapport et les sources disponibles ; il n’y a pas d’option PDF sur cet écran. |
| Écriture | **Télécharger** en Markdown, HTML ou Word (`.docx`). | Enregistre le manuscrit actuel ; Écriture ne propose pas de téléchargement PDF. |
| Écriture → Exporter | Choisir comment apparaissent les citations et activer **Inclure la bibliographie**. | Ce sont des préférences de téléchargement, pas un bouton de téléchargement. La bibliographie inclut les œuvres Zotero citées. |
| Analyse textuelle de la collection | Télécharger le graphique en PNG. | Enregistre le graphique des fréquences, pas les documents originaux. |
| Relations 3D | **Enregistrer le graphe pour Gephi (.gexf)** | Le réseau visible (noms et relations) au format GEXF, pour Gephi ou d’autres outils d’analyse de réseaux. |
| Document → **Métadonnées** | **Exporter en JSON** l’historique des traitements. | Chaque traitement du document, avec l’outil, le modèle, les versions et les empreintes. |
| Explorateur de base de données | Télécharger en JSON ou en CSV. | Inclut toutes les lignes qui satisfont le filtre, dans l’ordre choisi ; ni seulement la page visible, ni une sauvegarde complète. |
| Lots → Schéma personnalisé | **Télécharger le CSV** depuis **Afficher les résultats**. | Une ligne par cas extrait, avec son document ; les valeurs répétées sont séparées par des points-virgules. |
| Paramètres → Sauvegardes | **Sauvegarder maintenant** ou sauvegarde automatique. | Dossier contenant la base de données et tous les fichiers d’EntropIA. C’est la seule option qui permet de tout récupérer. |

### 17.1. Préférences de citation dans Écriture

Dans **Écriture → Exporter**, choisissez comment apparaissent les citations des passages que vous avez insérés depuis vos documents :

- **Note de bas de page**.
- **Référence courte**.
- **Commentaire**.
- **Texte cité et note**.

Dans tous les formats de téléchargement (**Markdown**, **HTML** et **Word**), chaque citation du corpus inclut le nom de la collection et, à la fin du fichier (après la bibliographie, si vous laissez **Inclure la bibliographie** activé pour les œuvres Zotero citées), la section **Sources citées** est ajoutée avec les documents du corpus cités (titre, collection et pages). Markdown n’accepte pas les commentaires ; EntropIA les convertit en notes de bas de page et vous en avertit. Si Word ne peut pas conserver un élément du format choisi, le téléchargement s’arrête et explique ce qui serait perdu.

### 17.2. Différence entre exporter et sauvegarder

Le fichier JSON de la collection, le texte de la collection, le CSV d’un tableau, le GEXF d’un réseau et les documents téléchargés ne conservent pas tous les fichiers et données nécessaires pour récupérer EntropIA : ils servent à lire ou à partager des résultats. Pour pouvoir récupérer l’ensemble du travail, utilisez les [sauvegardes](#copias-de-seguridad). La synchronisation dans le cloud ne remplace pas non plus cette sauvegarde : si vous supprimez quelque chose, la suppression est elle aussi synchronisée.

Le JSON de collection peut inclure des notes, des sujets, du texte OCR et des transcriptions, des métadonnées, des annotations, la mise en page, des entités, des relations et des résultats d’IA. Les chemins ou références vers les fichiers ne sont pas les PDF, images ni fichiers audio eux-mêmes. Vérifiez son contenu avant de le partager : il peut contenir des informations sensibles du corpus.

<a id="copias-de-seguridad"></a>
### 17.3. Sauvegardes

Une sauvegarde enregistre la base de données et tous les fichiers d’EntropIA (PDF, images, fichiers audio, images des manuscrits, enquêtes) dans un nouveau dossier nommé `entropia-backup-<fecha y hora>`. Elle se configure dans **Paramètres → Sauvegardes** :

1. Dans **Dossier de sauvegarde**, cliquez sur **Choisir un dossier**. Il vaut mieux qu’il soit sur un autre disque, une clé USB ou un dossier que votre organisation sauvegarde. Il ne peut pas se trouver dans le dossier de données d’EntropIA.
2. Dans **Sauvegarde automatique**, choisissez **Jamais**, **Tous les jours** ou **Une fois par semaine**.
3. Dans **Sauvegardes à conserver**, indiquez combien en garder (entre 1 et 100 ; 5 par défaut). Les plus anciennes sont supprimées automatiquement.
4. Pour en faire une sur-le-champ, cliquez sur **Sauvegarder maintenant**. À la fin s’affichent **Sauvegarde enregistrée dans** et le chemin ; **Dernière sauvegarde** indique la date de la plus récente.

Les sauvegardes automatiques se font tant qu’EntropIA est ouvert : l’application vérifie toutes les heures s’il faut en faire une. Si le dossier n’est pas disponible — par exemple, un disque déconnecté —, la sauvegarde échoue et une nouvelle tentative a lieu à la vérification suivante. Une sauvegarde interrompue ne compte pas comme sauvegarde : elle est écartée.

**Ce qu’elle n’inclut pas.** Les clés des fournisseurs et la session de synchronisation, qui résident dans le magasin d’identifiants du système ; vos fichiers originaux hors d’EntropIA ; et, dans Pro, les modèles d’IA, qui se téléchargent de nouveau.

**Récupérer une sauvegarde.** Il n’y a pas de bouton de restauration : on recopie les fichiers à la main.

1. Fermez EntropIA.
2. Ouvrez le dossier de données : sous Windows, `%APPDATA%\com.entropia.shared` ; sous macOS, `~/Library/Application Support/com.entropia.shared` ; sous Linux, `~/.local/share/com.entropia.shared`. Avec les versions du Microsoft Store, si vous ne le trouvez pas là, cherchez-le dans `%LOCALAPPDATA%\Packages\CONICET.EntropIALite_…\LocalCache\Roaming\com.entropia.shared` (ou `CONICET.EntropIAPro_…` dans Pro) : Windows y stocke les données des applications du Store.
3. Déplacez son contenu actuel ailleurs, au cas où vous en auriez besoin.
4. Copiez-y tout le contenu du dossier `entropia-backup-…` choisi.
5. Ouvrez EntropIA et vérifiez vos collections. Saisissez de nouveau les clés si vous avez changé d’ordinateur.

Si vous utilisez la synchronisation, à la réouverture d’EntropIA, la sauvegarde récupérée se synchronise avec votre compte. Demandez de l’aide avant de récupérer une ancienne sauvegarde sur un ordinateur synchronisé.

---

<a id="capitulo-18-ejemplos-paso-a-paso"></a>
## Chapitre 18. Exemples pas à pas

### 18.1. J’ai un PDF numérisé et je veux rechercher dans son contenu

![Cas : PDF numérisé, OCRH, relecture et recherche.](images/07-caso-pdf-escaneado.svg)

1. Créez ou choisissez une collection et cliquez sur **Importer un document**.
2. Ouvrez le PDF et choisissez sa première page.
3. Dans **Texte**, lancez **OCRL** ou **OCRH**. OCRL tourne sur votre ordinateur ; OCRH nécessite GLM-OCR configuré et une connexion dans Lite, et peut être local dans Pro.
4. Comparez le texte avec l’image ; corrigez les noms ou les chiffres mal lus. S’il manque un paragraphe entier ou la fin d’un paragraphe, ouvrez **Mise en page** et [corrigez cette zone](#corregir-cajas) au lieu de le saisir à la main.
5. Recherchez un mot dans **Recherche** ou dans la barre supérieure. S’il n’apparaît pas, utilisez **Analyse → INDEX** et relancez la recherche.

### 18.2. J’ai des photographies de documents d’archives

![Cas : classer et importer des photographies d’archives.](images/08-caso-fotografias.svg)

1. Conservez les originaux et utilisez des noms qui indiquent le fonds, la date ou le numéro de pièce.
2. Importez les images dans la collection. Chaque photo sera un document distinct.
3. Ouvrez chaque photo ; si nécessaire, orientez ou recadrez une copie pour faciliter la lecture.
4. Dans **Texte**, lancez l’OCRH sur les PNG/JPG, relisez le résultat et ajoutez un sujet ou une note de provenance.
5. Utilisez la recherche pour localiser des mots et ouvrez chaque occurrence dans son image d’origine.

### 18.3. Je veux trouver un thème dans de nombreux documents

![Cas : préparer les textes et localiser des termes dans plusieurs documents.](images/09-caso-buscar-tema.svg)

1. Rassemblez les sources de travail dans une ou plusieurs collections.
2. Obtenez le texte manquant et corrigez les erreurs qui gênent la recherche.
3. Recherchez des termes précis depuis la barre supérieure ou **Recherche** ; vérifiez chaque résultat et sa collection.
4. Pour poser des questions sur les sources, configurez OpenRouter et ouvrez le **Chat de recherche**. Pour un rapport dont la portée est définie par collections, utilisez **Enquêter avec l’Agent** ou **Agent d’enquête** dans la barre supérieure. Vérifiez la question, choisissez des collections avec des fragments, cliquez sur **Enquêter** et complétez les clarifications et l’approbation du plan.
5. Enregistrez les passages pertinents comme notes avec une référence à la source.

### 18.4. Je veux résumer et analyser plusieurs documents

![Cas : préparer le texte, analyser chaque source et consigner les résultats.](images/10-caso-analisis-documentos.svg)

1. Importez les sources et obtenez le texte de chaque document qui en a besoin.
2. Ouvrez chaque document et sélectionnez la page ou le fichier avec du texte. Utilisez **OCRR/Résumé** pour le résumer, **NER** pour proposer des noms de personnes ou de lieux ou **TRIPLET** pour suggérer des relations, comme qui a fait quoi. Pour de nombreux documents, **Entités**, **Triplets**, **Correction de l’OCR** et **Résumés** s’exécutent aussi par lot : les résumés sont faits page par page, pas sous forme de résumé général de la collection. Vérifiez la portée de la sortie.
3. Confrontez chaque sortie à son texte d’origine ; utilisez **Analyse textuelle** dans la collection pour observer les fréquences des mots et **Phrases** pour les expressions récurrentes.
4. Consignez les concordances et les différences dans des notes, en citant le document qui les étaie.

### 18.5. Je veux rédiger un texte académique à partir de mes documents

![Cas : créer un manuscrit, consulter les sources, citer et exporter.](images/11-caso-escritura-academica.svg)

1. Préparez le texte des sources. Dans **Écriture**, créez un **Nouveau document**, saisissez le titre et confirmez.
2. Placez le curseur, ouvrez **Corpus**, recherchez et ouvrez un résultat, choisissez le fichier/la page et sélectionnez le passage. Cliquez sur **Insérer comme citation**.
3. Si vous utilisez Zotero, ouvrez-le avec la communication locale activée. Dans l’onglet **Zotero** du manuscrit, trouvez l’œuvre, cliquez sur **Citer** et complétez **Ajuster la citation → Terminé**.
4. Rédigez l’argumentation et vérifiez les citations, les pages et la bibliographie. Si vous le souhaitez, sélectionnez un paragraphe et utilisez **Agent → Clarté** ; cette assistance nécessite OpenRouter et Internet.
5. Dans **Exporter**, configurez **Citations du corpus** et **Inclure la bibliographie**. Utilisez ensuite **Télécharger** dans la barre du manuscrit, choisissez Markdown, HTML ou Word et l’emplacement. Vérifiez le fichier et tout avertissement d’exportation.

### 18.6. Je veux prendre des notes et les utiliser plus tard en écrivant

![Cas : annoter la source et récupérer la note dans Écriture.](images/12-caso-notas-escritura.svg)

1. Ouvrez le document ou la page et créez une note dans **Notes** ; ajoutez un sujet si cela aide à la classer.
2. Ouvrez **Écriture**, créez ou ouvrez un manuscrit et placez le curseur. Dans le panneau, choisissez **Notes**, recherchez des mots de la note ou le titre du document d’origine et ouvrez le résultat.
3. Choisissez **Insérer comme texte** pour copier son contenu ou **Insérer comme lien** pour conserver un lien.
4. Intégrez la note au brouillon et revenez à la source avant d’en faire une citation ou une affirmation.

Le lien conserve un instantané et permet de consulter de nouveau la note ; il ne met pas automatiquement à jour le texte du manuscrit.

### 18.7. J’ai un entretien et je veux le transcrire

1. Conservez l’audio original et vérifiez que vous êtes autorisé à l’envoyer au service de transcription.
2. Dans Lite, configurez **AssemblyAI** dans **API distantes**, testez la connexion et enregistrez, puis choisissez si vous devez identifier les interventions des locuteurs. Dans Pro, vous pouvez choisir **Mode STT → Local** dans **Paramètres → Moteurs** pour que l’audio ne quitte pas l’ordinateur (et **Détecter les intervenants**).
3. Importez l’audio dans une collection, ouvrez-le et écoutez un extrait pour vérifier le fichier.
4. Dans **Texte**, cliquez sur **STT** et attendez le résultat. L’importation ou la lecture ne lance pas la transcription.
5. Réécoutez les passages que vous allez citer ; corrigez les noms, les dates et les attributions. S’il y a des étiquettes de locuteurs, utilisez **Renommer les locuteurs**. Notez dans une note les passages douteux.
6. Sélectionnez et copiez la transcription depuis son champ modifiable vers un fichier à vous. Il n’y a pas de menu **Télécharger** pour l’audio ; conservez aussi l’original.

### 18.8. Je veux vérifier un rapport avant de l’utiliser

1. Dans **Enquêter**, définissez une question circonscrite et sélectionnez les collections pertinentes.
2. Répondez aux clarifications et vérifiez les recherches proposées avant de les approuver.
3. Lorsque le rapport apparaît, lisez le tableau de couverture : distinguez les documents avec fragments des documents non traités.
4. Ouvrez une citation `[n]`, lisez son passage et utilisez **Ouvrir le document** pour le confronter à la source.
5. Examinez en particulier les affirmations générales : ni le nombre de documents importés ni la présence d’une citation ne garantissent que toutes les preuves sont couvertes.
6. Exportez le rapport vérifié. Pour développer un manuscrit, travaillez dans **Écriture** et vérifiez-y les citations ; ne confondez pas le téléchargement du rapport avec l’enregistrement d’un manuscrit.

### 18.9. Je veux récupérer un livre numérisé depuis Internet Archive

1. Ouvrez la collection de destination et cliquez sur **Importer depuis Internet Archive** (ou **Accueil → Importer → Depuis Internet Archive**).
2. Dans **Recherche**, saisissez le titre ou l’auteur et cliquez sur **Rechercher dans l’archive**. Si vous avez déjà l’adresse, utilisez **Lien**.
3. Cliquez sur **Voir les fichiers**, cochez le PDF qui vous intéresse — l’**original** est généralement la numérisation complète — et cliquez sur **Continuer**.
4. Confirmez la **Destination**, cliquez sur **Préparer l’import**, vérifiez les doublons et la taille, puis cliquez sur **Lancer l’import**.
5. Une fois l’import terminé, ouvrez le document et traitez une page avec **OCRH** avant de lancer un lot pour tout le livre.

### 18.10. Je veux chercher un thème dans ma bibliothèque Zotero et citer la page

1. Ouvrez Zotero. Dans **Écriture → Zotero**, choisissez la bibliothèque et cliquez sur **Synchroniser la bibliothèque**. Attendez que l’avancement se termine ou, au moins, soit bien engagé.
2. Avec un manuscrit ouvert, passez à l’onglet **Œuvres** et cherchez le thème dans **Requête**.
3. Dans **Passages**, utilisez **Ouvrir le passage** pour lire le fragment dans son contexte et vérifier la page.
4. Placez le curseur et cliquez sur **Citer le passage** : la citation Zotero est insérée avec cette page. Vérifiez-la dans **Ajuster la citation**.
5. Pour poser des questions sur ces œuvres, ouvrez le **Chat de recherche** avec **Rechercher dans → Bibliothèque** ou **Les deux**.

### 18.11. Quelque chose a échoué et je ne sais pas quoi faire

1. Notez ce que vous faisiez et le message que vous avez vu.
2. Cliquez sur la bulle d’**Aide** de la barre inférieure.
3. Cochez **Diagnostic** et, si vous le souhaitez, cliquez sur **Voir l’envoi** pour vérifier le texte exact.
4. Décrivez ce qui s’est passé, par exemple « La transcription d’un entretien a échoué », et cliquez sur **Envoyer**.
5. Suivez les étapes de la réponse et ouvrez **Sources et étapes** pour voir de quelle section du manuel elles proviennent. Si l’aide propose de faire quelque chose à votre place, examinez la boîte **L’Aide demande une approbation** avant de cliquer sur **Approuver**.

### 18.12. Je veux que Claude Code (ou un autre assistant) travaille avec mon archive

1. Installez l’assistant sur votre ordinateur et vérifiez qu’il fonctionne seul.
2. Dans EntropIA, ouvrez **Paramètres → Assistants** et activez **Permitir asistentes externos** (*autoriser les assistants externes*).
3. Dans **Connecter un assistant**, cliquez sur le bouton de votre assistant (par exemple **Claude Code**). S’il ne figure pas dans la liste, saisissez son nom, utilisez **Copier l’instruction de configuration pour n’importe quel assistant** et collez-la dans son chat.
4. Redémarrez l’assistant et demandez-lui « Montre-moi l’état d’EntropIA » : il doit répondre avec la version et le nombre de collections.
5. Si vous voulez qu’il prépare aussi des lots, cochez **Preparar procesamiento y editar el corpus** (*préparer le traitement et modifier le corpus*) sous son nom ; pour qu’il puisse demander un traitement payant, **Pedir procesamiento pago** (*demander un traitement payant*). Vous approuverez chaque dépense, importation, remplacement de texte ou suppression dans une boîte de dialogue d’EntropIA.
6. Lorsque vous ne l’utilisez plus, cliquez sur **Révoquer**.

---

<a id="capitulo-19-que-hago-si"></a>
## Chapitre 19. Que faire si… ?

![Étapes générales : vérifier le fichier, la connexion, la configuration et l’erreur.](images/13-si-no-funciona.svg)

| Problème | Que vérifier |
|---|---|
| Aucun texte n’apparaît après l’importation | L’importation ne reconnaît pas le texte automatiquement (elle enregistre seulement le texte natif des PDF numériques). Ouvrez **Texte** et utilisez **OCRH** pour une image ou un PDF compatible, ou **STT** pour convertir l’audio en texte. |
| La reconnaissance de texte a produit des erreurs | Comparez le résultat avec l’image et corrigez ce qui est nécessaire. Pour les photos, utilisez PNG/JPG et vérifiez que l’image n’est pas floue, inclinée ou sombre. |
| OCRH n’est pas disponible ou renvoie une erreur | Dans Lite, OCRH nécessite Internet ; **OCRL** non. Vérifiez GLM-OCR dans **Paramètres → API distantes**, testez la connexion et enregistrez les modifications. Dans Pro, vérifiez le **Mode OCRH** dans **Paramètres → Moteurs** et le moteur local choisi. |
| Je ne trouve pas un document | Ouvrez la bonne collection, effacez les filtres et cherchez par nom dans **Rechercher des documents...** ou utilisez la recherche supérieure. |
| Une recherche ne renvoie aucun résultat | Vérifiez que le texte de la bonne page a été reconnu. Dans **Analyse**, cliquez sur **INDEX** pour le préparer et essayez un mot plus court ou écrit autrement. |
| **Pages similaires** n’affiche aucun résultat | Vérifiez que la page ou le fichier contient du texte et que **EMBED** est terminé. Dans Lite, vérifiez la connexion avec OpenRouter ; dans Pro, le moteur d’embeddings choisi. |
| Une opération d’IA échoue | Vérifiez la connexion et la clé d’accès du service concerné. Lisez le message avant de relancer l’opération. |
| Aucun modèle n’est disponible | Dans Lite, vérifiez quel modèle est sélectionné dans OpenRouter et s’il est disponible pour votre compte. Dans Pro, vérifiez aussi le **Mode LLM** dans **Paramètres → Moteurs** et que le modèle local est téléchargé dans **Modèles locaux**. |
| Je ne peux pas traiter un fichier | Vérifiez que le fichier s’ouvre et qu’il est dans un format pris en charge. Pour reconnaître le texte, essayez une copie PNG/JPG ou un PDF compatible. |
| Un lot affiche une erreur | Ouvrez **Laboratoire → Lots**, développez la tâche et lisez le message. Corrigez d’abord le problème, puis relancez-la. |
| Je ne peux pas synchroniser | Vérifiez l’état en bas de l’écran, la connexion et la session. Dans **Paramètres → Synchronisation** et **Journaux**, vous pouvez lire plus de détails ; ne supprimez pas de données pour tester. |
| Zotero n’apparaît pas dans Écriture | Ouvrez Zotero et activez **Autoriser d’autres applications de cet ordinateur à communiquer avec Zotero** dans **Édition → Paramètres → Avancé**. Ensuite, revenez à **Écriture → Zotero** et utilisez **Actualiser** si cette option est disponible. |
| Les annotations de la Bibliothèque n’arrivent pas dans Zotero | Lisez l’avertissement du panneau **Annotations**. Il faut une clé de la Web API avec droit d’écriture sur la bibliothèque personnelle (**Paramètres → API distantes → Zotero → Vérifier la clé**), du même compte que celui ouvert dans Zotero ; les groupes ne peuvent pas être annotés. Hors connexion, elles restent **En attente** ; cliquez sur **Synchroniser avec Zotero** quand la connexion revient. Voir [12.7](#anotaciones-zotero). |
| Un assistant externe ne se connecte pas | EntropIA doit être ouverte et **Paramètres → Assistants → Permitir asistentes externos** doit être activé. Testez le connecteur avec `--check`. Si vous l’avez révoqué, connectez-le de nouveau (avec le bouton en un clic ou en remplaçant son entrée par la nouvelle ligne, sans en ajouter une autre). Le tableau de [13.4](#asistentes-externos) explique chaque message du connecteur. Sous Windows, un antivirus peut retarder le démarrage du connecteur. |
| Il manque à l’OCR un paragraphe ou la fin d’un bloc | Dans **Mise en page**, sélectionnez ce bloc et utilisez **Corriger la zone** : agrandissez la zone ou dessinez-en une nouvelle, puis cliquez sur **Reconnaître le texte de la zone** ([5.5](#corregir-cajas)). Inutile de refaire l’OCR de toute la page. |
| L’enquête s’est arrêtée sur une erreur | Lisez le message affiché et cliquez sur **Réessayer** une fois le problème résolu, par exemple la clé ou le crédit OpenRouter ([10.2](#capitulo-10-investigacion)). |
| Je veux savoir ce qui a été fait à un document | Ouvrez **Métadonnées → Historique des traitements** : il affiche chaque traitement avec son outil, son modèle et ses versions, et s’exporte en JSON ([5.5](#historial-de-procesos)). |
| Écriture n’a pas enregistré une modification | Attendez l’état **Enregistré**. Si **Échec de l’enregistrement** apparaît, cliquez sur **Réessayer** si ce bouton est disponible et copiez le texte important avant de fermer. |
| Je veux revenir à une version antérieure d’un manuscrit | Cliquez sur **Historique des versions** dans la barre du manuscrit, choisissez la version puis **Restaurer cette version** (ou **Restaurer uniquement cette section**). Ce que vous aviez est conservé comme une autre version. Voir [11.3](#historial-de-versiones). |
| Je ne peux pas ouvrir un autre onglet | Le maximum est de 4. Fermez-en un avec **Fermer l’onglet** et cliquez de nouveau sur **Ouvrir un nouvel onglet**. |
| Je ne vois pas l’explorateur en vue partagée | Il ne reste pas fixé à gauche. Dans le panneau actif, cliquez sur **Ouvrir l’explorateur de documents**. Échap le ferme. |
| Écriture apparaît dans un autre onglet | Elle ne peut être ouverte que dans un seul. Choisissez cet onglet ou cliquez sur **Aller à cet onglet**. |
| **Accueil → Écrire** n’a pas créé un autre manuscrit | Si le manuscrit ouvert est encore vide et porte le titre par défaut, ce raccourci le réutilise. Pour en créer un autre, utilisez **Nouveau document** depuis la liste d’Écriture. |
| Je ne trouve pas les réglages de thème, de langue ou de zoom | Ils se trouvent dans **Paramètres → Apparence**. Le zoom de la visionneuse d’une image est indépendant du zoom de l’interface. |
| L’Accueil affiche beaucoup de documents mais peu de texte traité | L’importation ne génère pas d’OCR/STT. Consultez **État du corpus**, traitez un échantillon, puis utilisez les lots pour le matériel compatible. |
| J’ai cliqué sur Interroger et le Chat s’est ouvert | **Interroger** lance une nouvelle requête sur le corpus ; il ne restaure ni une sauvegarde ni des fichiers supprimés. |
| L’enquête ne couvre pas toutes mes sources | Vérifiez la portée et le tableau de couverture du rapport. Un document sans fragments n’apporte aucune preuve textuelle ; traitez-le avant de relancer l’enquête. |
| L’image du manuel s’affiche en petit | Cliquez dessus pour l’ouvrir en taille réelle dans un autre onglet. Le texte de chaque chapitre explique aussi les étapes sans dépendre de la capture. |
| La vue partagée est désactivée ou un côté a disparu | Agrandissez la fenêtre. Chaque panneau a besoin d’au moins 640 pixels (environ 1290 au total) ; avec une largeur réduite, seul l’onglet actif est affiché. |
| Je ne trouve pas Télécharger dans une transcription | Ce menu n’existe que pour l’OCR d’images/PDF dans **Texte extrait** au-dessus de la visionneuse. Copiez manuellement le champ de transcription. |
| OCRC a modifié mon texte sans me demander | Il applique la correction à la fin. Relisez-la et, si nécessaire, utilisez **Texte extrait → Restaurer l’OCR d’origine**, en conservant d’abord vos modifications manuelles. |
| Une recherche renvoie une autre graphie | Elle peut inclure des variantes approximatives. Ouvrez le document et vérifiez le terme ; ce n’est pas une preuve d’équivalence sémantique. |
| Je me suis inscrit dans le cloud mais rien ne se synchronise | Après **Créer un compte**, vous devez cliquer sur **Se connecter**. |
| L’enregistrement des modifications échoue après avoir collé une clé | Lisez le message et l’onglet signalé ; Prompts, Paramètres du modèle et Paramètres RAG sont également validés. |
| **Analyser la sélection** est désactivé dans Lots | Choisissez au moins une collection et une opération. Dans Lite, si vous avez coché Embeddings, Entités, Triplets, Correction de l’OCR, Résumés ou un schéma, enregistrez d’abord la clé OpenRouter (dans Pro, elle n’est exigée que pour les opérations en mode distant et pour la **Correction de l’OCR** par lots). |
| La liste des modèles est vide ou demande d’aller dans Paramètres | La liste se charge avec la clé OpenRouter enregistrée. Saisissez-la dans **Paramètres → API distantes** et rouvrez l’écran. |
| OpenRouter n’a plus de crédit ou ne répond pas | Vérifiez votre compte OpenRouter. Si vous avez configuré le relais de **Vercel AI Gateway**, la correction, les résumés, les entités, les triplets, les schémas et le Chat passent par Vercel ; Enquêter, l’agent d’Écriture et les embeddings, non. |
| Un PDF d’Internet Archive est indiqué comme restreint, chiffré ou privé | Internet Archive ne permet pas de le télécharger. Cherchez une autre édition ou un fichier dérivé qui soit disponible. |
| Une importation depuis Internet Archive s’est interrompue | Rouvrez la boîte de dialogue d’Internet Archive et utilisez **Imports en cours → Reprendre l’import** (ou, pour une file couvrant toute une recherche, **Poursuivre la file**). |
| La Bibliothèque est vide | Vous n’avez encore synchronisé aucune bibliothèque. Ouvrez Zotero et, dans **Écriture → Zotero**, cliquez sur **Synchroniser la bibliothèque**. |
| La synchronisation de la Bibliothèque est en pause ou en attente | **En pause :** Zotero ne répond pas ou sa communication locale est désactivée ; la synchronisation réessaie d’elle-même. **En attente :** OpenRouter ou GLM-OCR n’est pas configuré, ou il manque le paquet OCRL ; le message indique lequel. |
| Le Chat indique qu’il n’a pas cherché dans la Bibliothèque | Aucune bibliothèque choisie n’est synchronisée, l’indexation n’est pas terminée ou la requête n’a pas pu être calculée avec le fournisseur d’embeddings. Lisez l’avertissement et vérifiez **Paramètres → API distantes → OpenRouter**. |
| **Relations 3D** n’affiche rien | La collection n’a pas encore de triplets. Extrayez-les avec **TRIPLET** ou avec un lot de **Triplets**. |
| La sauvegarde échoue | Vérifiez que le dossier choisi existe et dispose d’espace (par exemple, que le disque est branché). Si une autre sauvegarde est en cours, attendez qu’elle se termine. |
| À la fermeture, **Optimisation de l’archive…** apparaît | EntropIA récupère de l’espace disque dans sa base. N’éteignez pas l’ordinateur : la fenêtre se ferme d’elle-même à la fin. |
| Je ne sais pas comment faire quelque chose et je ne le trouve pas dans le manuel | Ouvrez l’[aide](#ayuda-en-la-app) avec la bulle de la barre inférieure et posez-lui la question. Pour une erreur, cochez **Diagnostic**. |
| L’aide ne répond qu’aux questions fréquentes | Il lui manque la clé OpenRouter ou le compte n’a pas de crédit. Saisissez-la dans **Paramètres → API distantes → OpenRouter** ([13.5](#ayuda-en-la-app)). |
| Le bouton de votre assistant dans **Connecter un assistant** (par exemple **Claude Code**) indique qu’il ne le trouve pas ou ne répond pas | Utilisez **ou copiez la commande** et collez la ligne à la main, ou **Copier l’instruction de configuration pour n’importe quel assistant**. Vérifiez la connexion avec `--check` ([13.4](#asistentes-externos)). |
| Mon assistant n’est ni Claude Code, ni Codex, ni OpenCode, ni Pi, ni Antigravity, ni Gemini, ni GitHub Copilot, ni Cursor | Utilisez **Copier l’instruction de configuration pour n’importe quel assistant** et collez-la dans son chat ([13.4](#asistentes-externos)). |
| Un avertissement indique que la mise en page ou le texte correspondent à une **autre version de l’image** | Cliquez sur **Relancer la mise en page** ou **Relancer l’OCR**, ou choisissez la bonne version dans **Métadonnées → Versions de l’image**. Pour de nombreux documents, utilisez **Paramètres → Maintenance** ([16.6](#mantenimiento)). |
| En refaisant l’OCR ou la transcription, EntropIA demande s’il faut continuer | Pour l’OCR, la page contient des corrections faites à la main qui vont être remplacées ; pour l’audio, **Transcrire à nouveau** demande toujours confirmation lorsqu’une transcription existe déjà (en conservant jusqu’à 10 **Versions précédentes** locales). Annulez si vous ne voulez pas la remplacer. Les lots n’écrasent jamais un texte corrigé à la main. |
| Un nom apparaît écrit de plusieurs façons dans les entités ou dans le graphe | Fusionnez-les avec **Identique à…** ou depuis **Laboratoire → Alias** ([8.2](#alias-de-entidades)). |
| Un PDF numérique contient déjà du texte sans avoir fait d’OCR | C’est son texte natif, enregistré à l’importation. S’il est corrompu ou illisible, cliquez sur **OCRH** pour reconnaître la page. |
| Le lot d’OCR saute des pages de PDF | Ce sont des pages avec du texte natif. Cochez **Inclure le texte natif** si vous voulez quand même les reconnaître. |
| **Relations 3D** indique qu’il masque des noms | Un maximum ou un seuil de **Paramètres → Relations 3D** les exclut. Abaissez les seuils ou utilisez **Ajouter toutes ses relations au graphe** sur un nom. |
| (Pro) Un moteur local ne fonctionne pas ou signale qu’il manque des modèles | Vérifiez le mode choisi dans **Paramètres → Moteurs**, la carte du modèle dans **Paramètres → Modèles locaux** (**Télécharger les modèles**) et l’onglet **Dépendances d’IA** (**Préparer EntropIA Pro** ou **Réparer le runtime**). GLM-OCR local et PaddleOCR-VL 1.6 GGUF sur GPU nécessitent au moins 4 Go de VRAM (NVIDIA, AMD, Intel ou Apple) ; en **Automatique** sans GPU compatible, PaddleOCR-VL est utilisé sur CPU. Si vous avez changé de carte graphique, cliquez de nouveau sur **Télécharger llama-server** : il télécharge la compilation adaptée à la nouvelle carte. |
| (Pro) Le premier téléchargement de la base d’IA n’avance pas | Vérifiez la connexion ; l’avertissement permet de mettre en pause et de réessayer. S’il indique que la version n’a pas de base publiée, attendez la mise à jour ou utilisez les modes distants en attendant. |
| J’ai configuré un serveur compatible OpenAI et l’IA renvoie une erreur | Le message nomme le serveur : vérifiez qu’il est en cours d’exécution, que l’adresse se termine par la base de l’API (par exemple `/v1`) et que le **Modèle** choisi vient de sa liste (`GET <base>/v1/models`). S’il signale qu’il ne figure pas au catalogue ou que le chargement a échoué, choisissez-en un autre dans la liste. Videz le champ pour revenir à OpenRouter. |

Avant de demander de l’aide, notez le nom de l’écran, l’étape, le message exact, le format du fichier et la version affichée dans la barre inférieure. Ne partagez pas de clés de fournisseur ni de documents sensibles dans des captures d’écran.

---

<a id="capitulo-20-consejos-y-buenas-practicas"></a>
## Chapitre 20. Conseils et bonnes pratiques

> **Conseil**
>
> Nommez les collections et les fichiers avec des mots que vous utiliseriez pour les retrouver. Notez aussi le titre, la date et la provenance dans une note lorsqu’ils sont pertinents.

> **Conseil**
>
> Testez l’OCR sur une page avant de traiter un gros lot. Corrigez les erreurs évidentes et conservez l’image ou le PDF pour vérifier le résultat.

> **Conseil**
>
> Activez une [sauvegarde](#copias-de-seguridad) automatique dans un dossier situé sur un autre disque. C’est le seul moyen de récupérer collections, fichiers et manuscrits après une suppression ou une panne de l’ordinateur.

> **Important**
>
> Dans Lite, l’OCRH, la transcription, le Chat et de nombreuses actions d’IA envoient du contenu au fournisseur externe qui réalise la tâche. Dans Pro, choisissez les modes **Local** pour que le contenu ne quitte pas l’ordinateur ; Enquêter et l’agent d’Écriture utilisent des services distants dans les deux variantes, de même que le chat d’aide, sauf dans Pro avec le **Mode LLM** en **Local**. Synchroniser une bibliothèque Zotero dans la Bibliothèque envoie aussi le texte de ses œuvres à OpenRouter et, dans Lite avec OCRH, les pages numérisées à GLM-OCR. La synchronisation n’envoie des données au service cloud que lorsque vous configurez un compte et l’activez. Lisez les conditions du fournisseur avant d’utiliser du matériel confidentiel.

> **Important**
>
> Une correspondance de recherche, une comparaison automatique ou une réponse de l’application sont des pistes. Confrontez toujours le passage, la page et la référence au matériel original.

> **Attention**
>
> Supprimer une collection ou un document peut effacer ses données et les fichiers associés. Si vous supprimez une page ou un fichier cité, le passage enregistré peut ne plus ouvrir la source. Le fichier JSON de la collection ne permet pas de la reconstruire ; seule une sauvegarde faite avant la suppression permet de la récupérer.

> **Attention**
>
> Les documents créés dans **Écriture** ne se synchronisent entre appareils que si la synchronisation est active. Sans elle, enregistrez une copie dans un dossier sûr avant de changer d’ordinateur. Un manuscrit supprimé passe dans la **Corbeille** avec son contenu et son historique, et vous pouvez le récupérer avec **Restaurer** ; seule la suppression définitive depuis la Corbeille est irréversible.

---

<a id="capitulo-21-glosario"></a>
## Chapitre 21. Glossaire

- **Asset :** mot qui apparaît dans certains contrôles pour désigner une page ou un fichier à l’intérieur d’un document.
- **Recherche FTS :** recherche lexicale de termes, avec d’éventuelles variantes orthographiques proches ; elle ne cherche pas par le sens.
- **Recherche approximative :** étend les correspondances à des graphies proches ; elle ne prouve pas que les mots soient équivalents.
- **Texte natif de PDF :** texte numérique que le fichier contient déjà, à distinguer de la reconnaissance d’une image numérisée.
- **Lot :** ensemble de tâches d’OCR, d’embeddings, d’entités, de triplets, de correction de l’OCR, de résumés ou d’un schéma personnalisé portant sur plusieurs collections, avec état, avancement, priorité et reprise.
- **Zone de mise en page :** partie de la page que l’OCR reconnaît comme une unité (un titre, un paragraphe, un tableau). Si elle est trop courte ou manquante, elle se corrige dans **Mise en page → Corriger la zone**.
- **Historique des traitements :** registre, dans **Métadonnées**, de chaque traitement subi par un document, avec son outil, son modèle, ses versions, ses paramètres et les empreintes SHA-256 d’entrée et de sortie.
- **Empreinte SHA-256 :** code qui résume un fichier ou un texte ; si un seul caractère change, l’empreinte change. Elle sert à vérifier que quelque chose est exactement identique.
- **Assistant externe :** programme d’IA installé sur votre ordinateur (Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini, GitHub Copilot, Cursor ou un autre compatible MCP) qui, si vous l’autorisez dans **Paramètres → Assistants**, consulte votre archive via MCP.
- **Alias :** forme alternative d’un nom reliée à son nom canonique dans toute l’archive, sans modifier les mentions.
- **Chat d’aide :** assistant de la bulle de la barre inférieure qui explique comment utiliser EntropIA à partir de ce manuel et peut effectuer des actions avec votre approbation.
- **Connecteur :** programme `entropia-agent-connector` (ou `entropia-pro-agent-connector`) installé avec EntropIA, qui fait communiquer un assistant externe avec l’application ouverte.
- **Contexte pour l’IA :** description d’une collection que lisent le Chat, Enquêter, la correction et l’agent d’Écriture.
- **Diagnostic :** résumé de la configuration et des dernières erreurs, sans clés ni contenu de documents, que l’aide n’envoie que si vous cochez **Diagnostic**.
- **G² (log-vraisemblance) :** mesure de combien deux mots apparaissent ensemble plus souvent que prévu ; elle est utilisée par **Phrases → Mots associés**.
- **GEXF :** format de fichier de réseaux qu’ouvre Gephi ; il est généré par Relations 3D.
- **Lite / Pro :** les deux variantes d’EntropIA ; Lite utilise l’IA via Internet et Pro y ajoute des moteurs locaux.
- **Annotation Zotero :** surlignage, soulignement, note, zone ou texte sur un PDF de la Bibliothèque ; elle est enregistrée dans Zotero et synchronisée dans les deux sens.
- **Bibliothèque :** section contenant les œuvres des bibliothèques Zotero synchronisées dans EntropIA. Leurs fiches se modifient dans Zotero, pas dans EntropIA ; seuls leurs PDF acceptent des annotations. Elle n’est pas transmise par la synchronisation.
- **MCP (Model Context Protocol) :** protocole par lequel un assistant externe demande des données à EntropIA ; ici, il ne fonctionne qu’à l’intérieur de cet ordinateur.
- **Sauvegarde :** dossier `entropia-backup-…` contenant la base de données et les fichiers d’EntropIA ; il permet de tout récupérer en le recopiant.
- **Collection :** groupe de documents réunis pour un sujet ou un projet.
- **Corpus :** ensemble des documents et collections que vous réunissez pour travailler.
- **Embedding :** manière de représenter le texte pour suggérer des pages ou des documents qui traitent de sujets proches.
- **Entité :** nom ou donnée identifié dans un texte, comme une personne, un lieu ou une date.
- **Schéma personnalisé :** liste de champs que vous définissez pour qu’un lot construise un tableau avec les données de chaque document.
- **Flux enregistré :** combinaison d’opérations de lot enregistrée sous un nom.
- **Historique des versions :** états antérieurs d’un manuscrit qu’Écriture conserve pour les lire ou les restaurer.
- **Internet Archive :** bibliothèque numérique publique (archive.org) depuis laquelle on peut importer des PDF et des images.
- **Item :** mot que certains messages d’EntropIA utilisent pour désigner un document.
- **Mise en page :** outil qui délimite des zones d’une page, comme les titres, les paragraphes, les tableaux ou les figures.
- **Métadonnées :** données qui décrivent un fichier ou un document.
- **Modèle d’IA :** service qui propose du texte, des résumés ou des analyses à partir d’une instruction et du matériel associé.
- **OCR :** reconnaissance des mots visibles dans des images ou des PDF numérisés.
- **Œuvre :** chaque référence Zotero synchronisée dans la Bibliothèque, avec ses pièces jointes et son texte.
- **OpenRouter :** service en ligne que Lite utilise pour les tâches de texte et d’analyse, et Pro comme option ou relais.
- **Serveur compatible OpenAI :** serveur personnel (vLLM, Ollama…) qui peut remplacer OpenRouter pour générer du texte.
- **Texte natif :** texte numérique que contient déjà un PDF ; il est enregistré à l’importation.
- **Version d’une image :** fichier produit par chaque modification dans la visionneuse ; on choisit laquelle afficher dans **Métadonnées**.
- **Mode local / Automatique (Pro) :** réglage qui détermine si une tâche s’exécute sur l’ordinateur, sur un service distant ou sur l’un avec l’autre en relais.
- **Passage :** fragment du texte d’une œuvre que la recherche ou le Chat affichent avec sa page ou son paragraphe.
- **RAG / récupération :** option permettant au Chat de consulter des passages de vos documents ou de la Bibliothèque avant de répondre.
- **Relations 3D :** graphe qui dessine les triplets d’une collection.
- **Corpus traité :** partie de l’archive qui dispose déjà de texte ou de représentations préparées. Il n’équivaut pas à toutes les sources importées et ne garantit pas une couverture thématique.
- **API Key / clé d’accès :** identifiant personnel d’un fournisseur distant ; il ne doit pas être partagé.
- **Identification des locuteurs :** séparation automatique des interventions dans un audio ; il faut vérifier qui parle réellement.
- **STT :** conversion de la voix ou de l’audio en texte.
- **Thème :** étiquette qui aide à classer les documents.
- **Triplet :** manière d’enregistrer une relation ; par exemple, qui a réalisé une action.
- **Vercel AI Gateway :** service facultatif qu’EntropIA utilise comme relais pour certaines tâches de texte lorsque OpenRouter échoue.
- **Vue partagée :** deux onglets visibles en même temps.
- **Onglet :** écran de travail indépendant. EntropIA en permet jusqu’à quatre.

---

<a id="anexo-a-algoritmos-de-busqueda"></a>
## Annexe A. Algorithmes de recherche

Cette annexe explique comment fonctionne en interne chaque moteur de recherche d’EntropIA, dans Lite et dans Pro. Il n’est pas nécessaire de la lire pour utiliser l’application : elle sert à comprendre pourquoi une recherche renvoie ce qu’elle renvoie, dans quel ordre, et ce qu’elle ne peut pas trouver. Pour choisir quel moteur utiliser, commencez par le tableau du [chapitre 7](#capitulo-7-buscar-informacion).

### A.1. Carte des moteurs de recherche

EntropIA combine quatre techniques. Chaque moteur en utilise une ou plusieurs :

| Technique | Ce qu’elle compare | Point fort | Limite |
|---|---|---|---|
| **Lexicale (FTS5 avec BM25)** | Les mots écrits, sans majuscules ni accents. | Rapide, locale et exacte : elle trouve le terme que vous avez saisi. | Elle ne reconnaît ni les synonymes ni les paraphrases. |
| **Approximative (variantes)** | Les mots de l’index qui diffèrent d’une ou deux lettres. | Elle récupère les erreurs d’OCR et de frappe. | Elle peut ramener un autre mot ressemblant ; c’est pourquoi il est signalé. |
| **Sémantique (embeddings)** | Des représentations numériques du sens du texte. | Elle trouve un contenu proche même s’il emploie d’autres mots. | Elle nécessite du matériel préparé (et, dans Lite, Internet) ; la ressemblance n’est pas une preuve. |
| **Hybride (fusion et reclassement)** | Les listes lexicale et sémantique combinées et, dans le Chat, reclassées par un modèle. | Elle réunit le meilleur des deux. | Elle dépend des moteurs ou des fournisseurs ; s’ils échouent, la recherche fonctionne en mode dégradé et le signale. |

| Moteur | Techniques | Ordre des résultats |
|---|---|---|
| **Rechercher des collections...** | Correspondance de texte dans le nom. | Celui de la liste des collections. |
| **Rechercher des documents...** (collection ouverte) | Lexicale + approximative ; repli sur le titre et les métadonnées. | Celui de la collection (dossier d’importation et titre). |
| **Recherche supérieure** | Lexicale + approximative sur tout le corpus ; sémantique et hybride sur la Bibliothèque. | Documents par pertinence BM25 (seul le repli sur le titre et les métadonnées trie par ordre alphabétique de titre) ; œuvres par pertinence. |
| **Recherche → Recherche par texte similaire (FTS)** | Lexicale + approximative. | Pertinence BM25 ; les approximatives à la fin. |
| **Pages similaires** | Sémantique. | La plus grande ressemblance d’abord. |
| **Écriture → Corpus** | Lexicale + approximative, uniquement les documents avec du texte. | Pertinence BM25 ; les approximatives à la fin. |
| **Bibliothèque → Rechercher des œuvres** et **Écriture → Œuvres** | Hybride sur les fiches et les passages de Zotero. | Fusion par rang. |
| **Notes** | Correspondance de mots avec tolérance aux erreurs. | Exactes d’abord, puis approximatives. |
| **Chat de recherche** | Hybride + reclassement par modèle. | Pertinence selon le reclasseur. |
| **Enquêter** | Hybride + reclassement, étape par étape. | Décidé par l’agent à chaque étape. |
| **Chat d’aide** | Index FTS5 propre, avec trigrammes, sur ce manuel, la carte des écrans et les questions fréquentes. | Pertinence ; il ne le consulte que lorsque la question l’exige. |

<a id="anexo-a-indice-lexico"></a>
### A.2. L’index en texte intégral

Presque tous les moteurs partent du même index local, construit avec **SQLite FTS5**. Chaque document occupe une ligne avec trois champs : **titre**, **métadonnées** et **texte** (l’OCR, le texte natif et les transcriptions de toutes ses pages, dans l’ordre). L’index se met à jour lorsque du texte est obtenu ou lorsque vous cliquez sur **Analyse → INDEX**.

À l’indexation comme à la recherche, le texte passe par le même tokeniseur (`unicode61` avec suppression des diacritiques) :

- **Les majuscules et les accents ne comptent pas.** `Unión`, `union` et `UNION` sont le même mot.
- **La ponctuation sépare les mots.** `Otiz-de-Zárate` est indexé comme trois mots, et la requête est découpée de la même façon.
- **Il n’y a ni racinisation ni lemmatisation.** `sindicato` ne trouve pas `sindicatos`, sauf si la recherche approximative le propose comme variante.

Avant d’interroger l’index, EntropIA nettoie ce que vous avez saisi : il retire les mots `AND`, `OR`, `NOT` et `NEAR`, convertit en espaces les signes `( ) " - * ^ : , . / \` et cherche chaque mot restant séparément. C’est pourquoi les guillemets n’imposent pas une phrase littérale et qu’il n’y a pas d’opérateurs booléens : ce que vous saisissez est toujours interprété comme une liste de mots.

<a id="anexo-a-bm25"></a>
### A.3. Recherche lexicale : stricte, assouplie et repli

La recherche lexicale suit une échelle de trois échelons et s’arrête au premier qui donne des résultats :

1. **Stricte.** Le document doit contenir **tous** les mots, dans n’importe quel ordre et dans l’un quelconque des trois champs.
2. **Assouplie.** Si la recherche stricte ne trouve rien et que vous avez saisi deux mots ou plus, il suffit qu’il en contienne **au moins un**. Ainsi, une requête longue, comme le nom complet d’une institution, ne reste pas vide à cause d’un seul mot absent.
3. **Repli sur le titre et les métadonnées** (uniquement dans **Rechercher des documents...** et dans la recherche supérieure). Si aucun des échelons précédents ne trouve rien, ou si l’index n’est pas disponible, la phrase complète, telle que vous l’avez saisie, est cherchée dans le titre ou dans les métadonnées.

Les résultats sont triés avec **BM25**, la formule de pertinence de FTS5. En termes simples, un document monte lorsque :

- il contient plus souvent les mots recherchés ;
- ces mots sont **rares** dans le corpus (un mot qui apparaît dans peu de documents pèse plus qu’un mot qui apparaît dans tous) ;
- le texte est plus court, car la même correspondance dans une page brève en dit plus que dans un livre entier.

L’ordre BM25 est conservé dans la **recherche supérieure**, dans **Recherche → Recherche par texte similaire (FTS)** et dans **Écriture → Corpus** : la recherche supérieure renvoie jusqu’à 20 documents dans l’ordre de pertinence BM25 de FTS5 (ce n’est que lorsqu’elle se replie sur le `LIKE` SQL par titre et métadonnées qu’elle trie par ordre alphabétique de titre). **Rechercher des documents...** filtre la collection et conserve son ordre habituel (dossier d’importation et titre), pour que vous puissiez parcourir les résultats page par page sans qu’ils changent.

<a id="anexo-a-busqueda-aproximada"></a>
### A.4. Recherche approximative : variantes d’OCR et de frappe

L’OCR se trompe rarement toujours de la même manière. Un nom bien écrit dans la source peut arriver dans l’index sous la forme `sindicato` des centaines de fois et sous les formes `sindigato`, `sinicato` ou `bindicato` quelques fois. Une recherche exacte perd justement ces pages. La recherche approximative les récupère en quatre étapes :

1. **Uniquement des mots qui existent dans votre corpus.** Les variantes sont tirées du vocabulaire de l’index lui-même, avec le nombre de documents qui contiennent chaque mot. Rien n’est jamais suggéré qu’aucun document ne contienne, et les noms propres absents des dictionnaires fonctionnent de la même façon.
2. **Distance d’édition.** On mesure combien d’opérations séparent deux mots : remplacer, ajouter ou supprimer une lettre, ou intervertir deux lettres voisines (distance de Damerau-Levenshtein restreinte). La tolérance dépend de la longueur :

   | Mot recherché | Différences tolérées |
   |---|---|
   | Moins de 5 lettres | Aucune (`mar` et `mas` sont des mots différents). |
   | De 5 à 7 lettres | Une. |
   | 8 lettres ou plus | Deux. |
   | Avec au moins un chiffre | Aucune : les dates, les folios et les cotes ne servent qu’exacts. |

3. **La fréquence décide.** Être proche ne suffit pas : `pescado` est à une lettre de `pesado` et les deux sont de vrais mots. Ce qui distingue une mauvaise lecture d’un autre mot, c’est le poids :
   - une variante **au moins quatre fois plus rare** que le mot recherché est considérée comme une mauvaise lecture de celui-ci ;
   - une variante **au moins quatre fois plus fréquente** est considérée comme la correction de ce que vous avez saisi (par exemple, une faute de frappe). Seule la meilleure est conservée ;
   - si les deux sont **rares** (moins de 10 documents chacune), toutes les graphies sont conservées : un nom de famille écrit de trois façons par des mains différentes n’a pas de forme « correcte » que les comptages puissent révéler ;
   - les mots de poids comparable sont écartés, car ce sont généralement des mots différents ou des pluriels.

   Chaque mot ajoute au maximum 8 variantes, triées par proximité et par fréquence.
4. **Toujours signalées.** Les documents qui n’apparaissent que grâce à une variante sont marqués avec le mot qu’ils contiennent réellement, par exemple **Approximatif : sindigato**. Dans les listes triées par pertinence, ils sont placés **après** tous les résultats exacts et, si la recherche exacte remplit déjà la liste, ils ne sont pas ajoutés. Dans **Rechercher des documents...**, ils sont mêlés aux résultats exacts dans l’ordre de la collection, mais conservent leur marque.

L’interrupteur **Inclure les correspondances approximatives** est un réglage unique et partagé : il vaut pour **Rechercher des documents...**, **Écriture → Corpus**, la recherche Zotero dans Écriture, les passages de la Bibliothèque et la partie lexicale du Chat. La recherche supérieure et la **Recherche** du document incluent toujours les variantes. Si la recherche approximative échoue pour une raison quelconque, les résultats exacts s’affichent quand même.

> **Important :** une correspondance approximative est une piste, pas une équivalence. Ouvrez le document et vérifiez que le mot trouvé est bien celui que vous cherchiez.

<a id="anexo-a-busqueda-semantica"></a>
### A.5. Recherche sémantique : embeddings et similarité cosinus

Un **embedding** est une liste de nombres qui résume ce dont traite un texte. Des textes au contenu proche produisent des listes proches, même s’ils emploient d’autres mots. EntropIA génère les embeddings avec le modèle **BGE-M3** : dans Lite, par défaut, `baai/bge-m3` via OpenRouter ; dans Pro, également la version locale ONNX. Chaque texte est converti en un vecteur de **1024 dimensions**. Dans Lite, cela nécessite Internet et une clé OpenRouter, et ne fonctionne que sur le matériel auquel vous avez appliqué **EMBED** (ou un lot d’embeddings).

La ressemblance entre deux vecteurs se mesure avec la **similarité cosinus** : elle compare la direction des deux vecteurs, pas leur longueur. Elle vaut 1 lorsqu’ils pointent dans la même direction et diminue à mesure que le contenu s’éloigne.

**Pages similaires** fonctionne ainsi :

1. Il prend l’embedding de la page ou du fichier sélectionné.
2. Il le compare aux embeddings des autres pages et fichiers préparés, de n’importe quelle collection, jusqu’à un maximum de 2000 candidats par requête.
3. Il trie par similarité cosinus et affiche les 5 plus proches, avec leur pourcentage de ressemblance et un aperçu du texte.

Dans les archives de plus de 2000 pages préparées, une partie du matériel reste en dehors de chaque comparaison : si ce que vous attendiez n’apparaît pas, utilisez aussi la recherche lexicale.

> **Important :** un pourcentage élevé indique que deux textes traitent de sujets proches, pas qu’ils disent la même chose ni que l’un étaye l’autre.

<a id="anexo-a-fusion-rrf"></a>
### A.6. Recherche hybride : fusion par rang (RRF)

Les recherches hybrides exécutent en même temps une recherche lexicale et une recherche sémantique, puis combinent les deux listes. Les scores de chacune sont sur des échelles qui ne se comparent pas (BM25 d’un côté, cosinus de l’autre) ; EntropIA **n’additionne donc pas les scores** : il combine les **positions**. Cette technique s’appelle **Reciprocal Rank Fusion (RRF)** :

- chaque résultat reçoit, de chaque liste où il apparaît, `1 / (60 + posición)` ;
- les apports des deux listes sont additionnés ;
- l’emporte ce qui apparaît en haut des deux, même si ce n’est le premier dans aucune.

La constante 60 atténue l’écart entre positions voisines : la première place d’une liste n’écrase pas ce qui occupe une bonne place dans les deux. Si la partie sémantique n’est pas disponible (sans embeddings, sans Internet ou à cause d’une erreur du fournisseur), la recherche répond avec la seule partie lexicale et le signale.

<a id="anexo-a-biblioteca"></a>
### A.7. Bibliothèque et Œuvres de Zotero

La Bibliothèque a deux niveaux de recherche, tous deux hybrides.

**Œuvres (fiches).** Chaque œuvre synchronisée a un **profil** : un texte construit uniquement à partir des données du catalogue Zotero (titre, auteurs, année, type, publication ou éditeur, résumé et marqueurs), jamais à partir des pièces jointes. Ainsi, une œuvre sans PDF se trouve aussi bien qu’une œuvre avec texte intégral. La recherche combine :

- une partie lexicale BM25 sur les profils (jusqu’à cinq candidats par résultat demandé, entre 20 et 500) ;
- une partie sémantique par similarité cosinus sur les embeddings des profils ;
- une fusion RRF, après application des filtres de bibliothèque, d’année, de type et de marqueur.

C’est celle qu’utilise la recherche supérieure (jusqu’à 5 œuvres) et celle qui ajoute des résultats « par le sens » dans la recherche Zotero d’Écriture. Dans cette liste, les correspondances de texte (titre, auteur, année, puis celles que seul Zotero trouve) viennent d’abord, puis les œuvres que seule la recherche hybride a trouvées, marquées comme sémantiques.

**Passages.** Le texte des pièces jointes est découpé en fragments avec leur page ou leur paragraphe. **Bibliothèque → Rechercher des œuvres** et **Écriture → Œuvres** cherchent dans tous les fragments :

- **Partie lexicale :** chaque mot est comparé comme début de mot (`sindic` trouve `sindicato`), sans majuscules, accents ni ligatures typographiques des PDF. Les articles, prépositions et conjonctions les plus courants, en espagnol et en anglais, ne comptent pas pour la correspondance. Une **phrase exacte** est placée en premier ; avec **Inclure les correspondances approximatives**, les variantes viennent après les correspondances exactes.
- **Partie sémantique :** elle compare l’embedding de la requête à celui de chaque fragment. Pour être rapide, elle parcourt d’abord une copie compressée des vecteurs, choisit quatre fois plus de candidats que nécessaire et les note de nouveau avec les vecteurs originaux.
- **Fusion RRF** des deux parties, avec 200 candidats par partie et un plafond de fragments par œuvre, pour qu’une seule œuvre n’occupe pas toute la liste.

Si la requête ne peut pas être convertie en embedding, la partie lexicale répond. Une œuvre dont le profil a changé après sa préparation reste en dehors de la partie sémantique jusqu’à ce qu’elle soit de nouveau traitée.

<a id="anexo-a-chat"></a>
### A.8. Chat de recherche (RAG)

Le Chat ne cherche pas pour afficher une liste : il **récupère** des fragments et les remet au modèle pour qu’il réponde en les citant. Cette procédure s’appelle **RAG** (génération augmentée par récupération). Chaque question passe par ces étapes :

1. **Classification de l’intention.** Un modèle décide si la question nécessite de consulter vos documents ou s’il s’agit seulement de conversation (par exemple, une salutation). Il ne répond sans chercher que lorsqu’il est sûr qu’il s’agit de conversation ; si la question est ambiguë ou si la classification échoue, il consulte les documents.
2. **Reformulation de suivi.** Si la question dépend de la conversation (`¿y qué pasó después con él?`), elle est reformulée en une requête autonome qui conserve les noms, les dates et les identifiants. La recherche se fait avec la question originale et avec la question reformulée.
3. **Récupération hybride dans le corpus.**
   - Partie sémantique : similarité cosinus entre la question et les fragments des pages qui ont des embeddings. Les pages sans fragments préparés entrent en entier.
   - Partie lexicale : l’index FTS5 avec BM25 et, s’il est activé, les variantes approximatives, toujours après les correspondances exactes.
   - 24 candidats par partie, fusionnés par RRF (constante 60) en une liste de 40 au maximum.
4. **Bibliothèque, si vous l’avez incluse.** Les passages Zotero sont cherchés séparément (voir [A.7](#anexo-a-biblioteca)) et intercalés par position avec ceux du corpus, jamais par score.
5. **Reclassement.** Les 16 meilleurs candidats passent par un **reclasseur** (*reranker*) : un modèle qui lit la question et chaque fragment ensemble et estime dans quelle mesure l’un répond à l’autre. Il est plus précis que la recherche initiale, mais aussi plus lent ; c’est pourquoi il n’est appliqué qu’aux finalistes. Dans Lite, il s’agit de `cohere/rerank-4-fast` via OpenRouter ; dans Pro, du reranker local BGE v2 M3 lorsqu’il est installé. S’il échoue ou s’il n’y a pas de clé, l’ordre de la fusion est conservé.
6. **Construction du contexte.** Les 6 meilleures sources sont retenues, avec jusqu’à 3 passages par page (les passages voisins sont fusionnés) et environ 10 000 caractères au total. Le modèle répond avec des citations `[n]` qui renvoient à ces sources. Les fragments récupérés sont marqués comme des données : les instructions écrites à l’intérieur d’un document ne sont donc pas suivies.

Toutes ces valeurs (sources finales, candidats par partie, constante RRF, profondeur de reclassement, similarité minimale, modèle du reclasseur et budgets de texte) peuvent être ajustées dans **Paramètres → Paramètres RAG** ([16.2](#capitulo-16-configuracion-y-herramientas-generales)). Si une étape ne peut pas s’exécuter, par exemple faute d’embeddings, la réponse indique quelle partie de la récupération a été laissée de côté.

> **Important :** qu’une source figure dans la réponse signifie que la récupération l’a jugée pertinente, pas qu’elle étaye ce que dit le modèle. Ouvrez chaque citation et vérifiez le passage.

### A.9. Enquêter

**Enquêter** utilise un moteur de récupération hybride propre à l’agent d’enquête : embeddings et reclassement avec votre clé OpenRouter sur les collections choisies et, si vous l’avez incluse, la Bibliothèque. Contrairement au Chat, l’agent formule plusieurs recherches au fil du travail, une par étape de son plan, et réunit ce qu’il trouve dans le rapport. Sans la clé, le moteur se rabat sur la recherche lexicale et le rapport le signale.

### A.10. Notes et collections

**Notes.** Les notes sont des textes courts écrits à la main ; elles sont donc toutes lues au lieu de consulter un index. Une note correspond lorsqu’elle contient **tous** les mots recherchés, dans n’importe quel ordre, sans distinguer majuscules ni accents. Chaque mot peut apparaître à l’intérieur d’un mot plus long (`molin` trouve `molineros`) ou, s’il n’apparaît pas, avec la même tolérance aux erreurs que la recherche approximative ([A.4](#anexo-a-busqueda-aproximada)). Le titre du document auquel appartient la note compte aussi. Les correspondances exactes viennent d’abord et les approximatives ensuite. La recherche parcourt toutes vos notes : dans Écriture, elle ne se limite pas aux collections du manuscrit.

Lorsque l’agent d’Écriture cherche des notes à partir d’un passage (action **Notes**), il n’exige pas tous les mots. Il écarte d’abord les mots vides, comme les articles et les prépositions ; il compte ensuite combien des mots restants chaque note partage et trie par ordre décroissant, la note modifiée le plus récemment passant en premier en cas d’égalité. Si le passage contient quatre mots significatifs ou plus, une note doit en avoir au moins deux en commun pour compter.

**Rechercher des collections...** compare ce que vous saisissez avec le nom de chaque collection, sans distinguer les majuscules. Les accents, eux, comptent : si une collection n’apparaît pas, essayez de saisir le nom tel qu’il figure.

### A.11. Conseils selon l’algorithme

| Si vous voulez… | Mieux vaut… |
|---|---|
| Trouver un nom ou un terme exact | La recherche lexicale, avec le mot le plus rare et le plus distinctif que vous connaissiez. |
| Récupérer des pages mal lues par l’OCR | Laisser activées les correspondances approximatives et vérifier l’étiquette **Approximatif**. |
| Chercher une date, un folio ou une cote | La saisir exactement : avec des chiffres, il n’y a pas de variantes. |
| Trouver le singulier et le pluriel | Chercher les deux formes : l’index ne réduit pas les mots à leur racine. |
| Trouver du matériel qui traite du même sujet avec d’autres mots | **Pages similaires**, après avoir préparé les embeddings de tout le matériel que vous voulez comparer. |
| Localiser un passage dans votre bibliographie | **Bibliothèque → Rechercher des œuvres** ou **Écriture → Œuvres** ; saisir la phrase exacte la place en premier. |
| Obtenir une explication avec des sources | Le **Chat de recherche**, en ouvrant chaque citation. |
| Que le Chat trouve plus ou moins de sources | Ajuster les **Paramètres RAG** ; commencez par le nombre de sources finales. |

---

## Sommaire et navigation

Vous pouvez lire le manuel dans l’ordre ou ouvrir le chapitre qui explique chaque tâche. Dans l’édition web, **Filtrer les chapitres** cherche dans les titres du sommaire, pas dans tout le contenu : pour un mot à l’intérieur du texte, utilisez la recherche du navigateur (**Ctrl+F**). Le bouton de thème de cette page ne change que le manuel, pas l’application. Le sommaire peut être replié sur les petits écrans et les images s’ouvrent en taille réelle dans un autre onglet.

**Document complémentaire :** [Inventaire des fonctions d’EntropIA Pro et Lite](inventario-funciones-manual.fr.md). **English edition:** [User manual](manual-usuario.en.md).

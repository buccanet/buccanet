# **WhatsApp — Spécification fonctionnelle, UX/UI et technique exhaustive**

**300 spécifications pour reproduire le niveau de qualité, de fluidité, de cohérence et de finition de WhatsApp.**

L'objectif n'est pas simplement de recenser les fonctionnalités de WhatsApp. Il s'agit de décomposer l'application comme le ferait une équipe composée d'un Product Designer senior, d'un ingénieur frontend spécialisé dans les interactions, d'un architecte logiciel, d'un expert en ergonomie et d'un responsable qualité produit.

La qualité de WhatsApp ne vient pas du fait qu'il est possible d'envoyer des messages, des photos ou de passer des appels. Des centaines d'applications le permettent. Elle vient de la manière dont plusieurs milliers de petits comportements fonctionnent ensemble, sans demander à l'utilisateur de comprendre le fonctionnement technique de l'application.

Une réaction à un message, par exemple, n'est pas simplement un emoji ajouté à une base de données. C'est un ensemble de problèmes résolus simultanément : positionnement, animation, agrégation, synchronisation, retour tactile, notifications, modification, suppression, gestion hors ligne, concurrence entre utilisateurs et stabilité du reste de l'interface.

C'est ce niveau d'exigence qui est retenu dans cette spécification.

## **Principes de lecture**

Chaque élément doit être considéré selon plusieurs dimensions :

- **UI :** apparence, positionnement, dimensions, couleurs, hiérarchie visuelle.
- **UX :** découvrabilité, compréhension, anticipation du comportement.
- **Motion :** animations, transitions, continuité visuelle, feedback.
- **Interaction :** clic, pression longue, geste, clavier, tactile.
- **Technique :** états, persistance, synchronisation, concurrence, performances.
- **Robustesse :** erreurs, interruptions, réseau lent, absence de données et cas limites.
- **Cohérence :** relation avec les autres composants de l'application.

**Périmètre :** WhatsApp mobile iOS et Android, Web et Desktop, messagerie individuelle et collective, communications multimédias, statuts, communautés, chaînes, confidentialité et infrastructure perceptible par l'utilisateur.

Les fonctionnalités publiques de WhatsApp constituent la base de cette rétroconception. Les durées d'animation, dimensions et mécanismes internes proposés sont des spécifications cibles pour reproduire cette qualité, et non des mesures issues du code propriétaire de WhatsApp. Certaines interactions réelles diffèrent selon le système d'exploitation, la version et le déploiement des fonctionnalités.

# **PARTIE I — Design system et langage visuel**

## **1. Les fondations visuelles de l'application**

[Abhishek Yadav (@yabhishekhd) on X](https://images.openai.com/static-rsc-4/19HkPIMO9U1aj-pFN06TQYMdIy-OyTvIOLXKRcOEv9TPX4LaF0uV7MHLiRIM0nDK5mO2UpVeLY5S1waq4-lEG43pH-TFcqoaIywF1Z5leF5ESJQ6ypa5w1WhGyR9orhWBh7zlVYNdwfiUaXhrpqaKPkQH1Ztyhvd6G521LGzj8c?purpose=inline)

Liste des conversations

[Meta dice que la IA de WhatsApp no puede leer el chat | Meta AI](https://images.openai.com/static-rsc-4/ln5Ythg6AfckB4VEOj-22zTXGVATx5-Dm7PGlvzuk6ZdcCbETgNjChAAfTSRZ5CiCaTl4ixX1-_dfXpRcCBicbqOa4DfVOM0t0HSON6rho9t7oxvYrJITd3QSOTnqxA_gYu0Q08v94PZzZ1NGqIkoHrZOh8X90N4b6BYN5YDMPA?purpose=inline)

Conversation

[How to Enable WhatsApp Dark Mode](https://images.openai.com/static-rsc-4/RIw8pDjABA6Ta5SPT6SX6JX2TtqHfkJ3aR6niL0h8JOaKmybboz1FUe0IyoqHQVTirPrv3qFrzCJwyXCkSIka0-vA6r85iiajU6pEJLQ0oyMWVuKKCOhGT7pyVmfwX807LxGb_iBcX-bHuqjZrO_ZgKeLPjzEH8SNUohrMyFSJE?purpose=inline)

Mode sombre

**001 — Palette chromatique sémantique**

Chaque couleur possède une fonction. Le vert indique principalement une action positive, une sélection ou une activité. Le bleu peut indiquer la lecture d'un message, le rouge une action destructrice, le gris une information secondaire. Une couleur ne doit jamais être choisie arbitrairement par un développeur au niveau d'un composant.

**002 — Hiérarchie des surfaces**

L'application possède plusieurs niveaux de surfaces : arrière-plan, contenu, bulle, barre de navigation, menu, fenêtre modale. Chaque niveau dispose de ses propres tokens de couleur, de bordure et d'élévation. Les éléments superposés doivent être immédiatement identifiables comme tels, sans multiplication d'ombres artificielles.

**003 — Système typographique**

Le nom d'un interlocuteur, un message, une heure et une information de confidentialité ne possèdent pas la même importance visuelle. Prévoir environ cinq niveaux typographiques, avec des tailles, graisses et hauteurs de ligne normalisées. Aucun composant ne doit inventer sa propre typographie. Respecter les préférences de taille du système.

**004 — Système d'espacement**

Utiliser une grille de base de 4 dp avec des espacements usuels de 4, 8, 12, 16 et 24 dp. Les écarts entre des éléments liés doivent être inférieurs aux écarts entre des groupes indépendants. L'espacement exprime la structure de l'information avant même que l'utilisateur lise le texte.

**005 — Arrondis fonctionnels**

Les avatars sont circulaires, les boutons d'action principaux peuvent être circulaires, les bulles possèdent des angles souples et les menus des rayons plus importants. Définir une échelle d'arrondis cohérente. L'arrondi d'un élément doit renseigner sur sa nature et non constituer une décoration aléatoire.

**006 — Iconographie homogène**

Les icônes partagent une grille, une épaisseur de trait et un poids optique similaires. Une caméra ne doit pas apparaître deux fois plus lourde qu'un téléphone à côté d'elle. Chaque icône possède des variantes normale, active, désactivée et, si nécessaire, remplie.

**007 — Séparation entre contenu et commandes**

Le contenu des conversations doit rester visuellement dominant. Les actions secondaires sont regroupées dans des menus contextuels plutôt qu'affichées en permanence autour des messages. La densité fonctionnelle est élevée, mais la densité visuelle demeure faible.

**008 — Zones tactiles invisibles**

Une icône peut mesurer 22 à 24 dp tout en possédant une zone interactive de 44 à 48 dp. Cette zone ne doit pas entrer en conflit avec celle du bouton voisin. L'utilisateur doit pouvoir toucher approximativement un élément sans devoir viser son dessin exact.

**009 — Alignements optiques**

Les éléments ne sont pas uniquement centrés mathématiquement. Une icône triangulaire, une flèche ou un emoji asymétrique peuvent nécessiter une correction optique de quelques pixels. Les textes, avatars et indicateurs doivent donner une impression d'alignement naturel sur toutes les résolutions.

**010 — Séparateurs discrets**

Les séparateurs structurent les listes sans transformer l'écran en tableau administratif. Lorsqu'ils sont présents, ils peuvent commencer après l'avatar plutôt qu'au bord de l'écran. Leur contraste doit rester inférieur à celui du contenu.

**011 — Mode sombre natif**

Le mode sombre ne doit pas être une inversion automatique des couleurs. Les surfaces, textes, bulles, icônes, menus, images et états désactivés disposent de leurs propres variantes. Les zones de lecture prolongée doivent éviter les contrastes inutilement agressifs.

**012 — Synchronisation du thème**

Un changement de thème doit affecter simultanément la navigation, les conversations, les menus ouverts et les composants système compatibles. Aucun écran ne doit rester temporairement dans l'ancien thème. Les ressources graphiques sont chargées avant la bascule afin d'éviter un flash blanc.

**013 — Personnalisation des conversations**

Les fonds d'écran et couleurs de bulles peuvent être personnalisés sans modifier le langage fonctionnel. La personnalisation d'une conversation ne doit pas affecter les autres conversations, sauf choix global explicite. Les indicateurs d'envoi et de lecture restent reconnaissables.

**014 — Lisibilité sur fond personnalisé**

Un fond d'écran particulièrement clair, sombre ou chargé ne doit jamais compromettre la lisibilité. Les bulles, contrôles et séparateurs de date utilisent des surfaces suffisamment opaques ou adaptées au contraste. Prévoir une prévisualisation avant validation.

**015 — Feedback visuel à la pression**

Chaque élément interactif doit réagir dès le contact : variation légère de couleur, opacité, ripple natif ou autre état pressé. Le feedback apparaît idéalement en moins de 50 ms, indépendamment du temps nécessaire à l'exécution de l'action.

**016 — Distinction entre états**

Un composant peut être normal, pressé, sélectionné, en cours d'exécution, désactivé, en erreur ou en succès. Ces états doivent être explicitement définis dans le design system. Aucun bouton ne doit rester visuellement neutre pendant une opération dont l'utilisateur attend le résultat.

**017 — Animation fonctionnelle**

Une animation doit expliquer une relation, signaler un changement d'état ou préserver la continuité. Les micro-interactions peuvent durer environ 100 à 180 ms, les transitions contextuelles 180 à 250 ms et les changements d'écran 220 à 320 ms. Ces valeurs sont des cibles, non des mesures officielles.

**018 — Interruption des animations**

Si l'utilisateur ouvre puis ferme immédiatement un menu, l'animation de fermeture repart de l'état visuel courant. Elle ne doit pas attendre la fin de l'ouverture. Toute animation interactive doit être réversible, interruptible et compatible avec des actions rapides successives.

**019 — Retour haptique**

Les événements importants peuvent produire un retour tactile léger : sélection d'un message, verrouillage d'un enregistrement vocal, activation d'une réaction. L'intensité dépend de la nature de l'action. Les opérations fréquentes ne doivent pas générer des vibrations permanentes ou fatigantes.

**020 — Invisibilité du design system**

Le design ne doit jamais devenir le sujet principal de l'application. Aucun gradient gratuit, carte imbriquée, animation spectaculaire, bordure excessive ou titre disproportionné. La réussite se mesure au temps nécessaire pour comprendre et utiliser l'interface, pas à son apparence dans une présentation marketing.

La philosophie de design publiée par Meta insiste notamment sur la familiarité, la simplicité, l'accessibilité et l'utilisation réfléchie des couleurs.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://about.fb.com\&sz=32)

Sobre a Meta+1



# **PARTIE II — Navigation et liste des conversations**

## **2. Architecture générale de l'expérience**

**021 — Navigation principale immédiatement identifiable**

Les grandes destinations — discussions, appels, actualités et communautés selon la plateforme — sont accessibles depuis une navigation persistante. Chaque destination dispose d'une icône et d'un état actif distinct. L'utilisateur sait à tout moment dans quelle partie de l'application il se trouve.

**022 — Navigation adaptée à chaque plateforme**

La version Android respecte les comportements Android, la version iOS les conventions iOS et Desktop les conventions du clavier et de la souris. La cohérence du produit ne signifie pas une reproduction pixel par pixel entre plateformes.

**023 — Conservation de l'état des onglets**

Quitter un onglet puis y revenir ne doit pas réinitialiser son scroll, son filtre ou son contenu inutilement. Les états de navigation sont conservés indépendamment. Une mise à jour reçue en arrière-plan modifie les données, mais ne doit pas détruire l'état de consultation.

**024 — Action principale accessible au pouce**

La création d'une conversation se trouve dans une zone facilement identifiable et accessible. Le bouton principal se distingue des actions secondaires. Sa pression ouvre immédiatement le sélecteur de contacts, éventuellement avant la fin de leur chargement.

**025 — Structure d'une ligne de conversation**

Chaque ligne contient un avatar, un nom, un aperçu du dernier message, une heure et éventuellement des indicateurs. Le nom bénéficie de la priorité horizontale. L'heure reste alignée à droite et l'aperçu est tronqué proprement sans chevaucher les autres informations.

**David**

14:32

Parfait, je t'envoie ça demain.

3

**Équipe projet**

13:18

Sarah : Message vocal

Reconstitution illustrative : hiérarchie, états, métadonnées et alignements d'une ligne de conversation.

**026 — Avatars chargés progressivement**

La taille de l'avatar est réservée avant le chargement de l'image. Une silhouette ou une représentation locale apparaît immédiatement. Lorsque l'image distante arrive, elle remplace le placeholder sans modifier la hauteur de ligne. Le cache évite les rechargements visibles à chaque retour.

**027 — Aperçu adapté au type de message**

Un message textuel affiche son contenu ; un vocal affiche une icône de microphone ; une image, une icône de média et une légende éventuelle. L'utilisateur comprend le type du message avant d'ouvrir la discussion. Les messages système utilisent une présentation distincte.

**028 — Indication de l'auteur dans un groupe**

Dans un groupe, le dernier message est précédé du nom de son auteur lorsque cela est pertinent. Le préfixe ne doit pas consommer toute la largeur disponible. Lorsque l'utilisateur est lui-même l'auteur, employer un libellé localisé et naturel équivalent à « Vous ».

**029 — Format temporel contextuel**

Une conversation récente affiche l'heure, une conversation de la veille peut afficher « Hier », et une conversation ancienne une date. Les libellés évoluent automatiquement au passage de minuit sans nécessiter de redémarrage. Les formats respectent la langue et le fuseau horaire.

**030 — Badge de messages non lus**

Le nombre de messages non lus apparaît dans un badge compact. Sa largeur s'adapte au nombre de chiffres sans déplacer le nom de la conversation. Il disparaît lorsque les messages concernés sont effectivement considérés comme lus. Un message dupliqué par le réseau ne doit jamais incrémenter deux fois le compteur.

**031 — Marquage manuel comme non lu**

Une conversation peut être marquée comme non lue même si tous ses messages ont été consultés. Cet état constitue un rappel personnel distinct des véritables messages entrants non lus. Il ne doit pas révoquer rétroactivement les confirmations de lecture envoyées à l'interlocuteur.

**032 — Réorganisation dynamique des conversations**

Lorsqu'un message arrive, la conversation concernée remonte selon son ordre d'activité. Une éventuelle animation de repositionnement doit préserver la perception de l'identité de la ligne. L'ordre ne doit pas osciller à cause de plusieurs mises à jour asynchrones concurrentes.

**033 — Conversations épinglées**

Une conversation épinglée reste dans une zone prioritaire indépendamment de l'activité des autres conversations. Une petite icône rappelle cet état. La suppression de l'épinglage réintègre immédiatement la conversation dans son ordre normal, sans la faire disparaître.

**034 — Conversations archivées**

L'archivage retire une conversation du flux principal sans supprimer ses messages. Un point d'entrée dédié permet de retrouver toutes les archives. L'arrivée d'un nouveau message suit la préférence configurée concernant la conservation des conversations archivées.

**035 — Conversations silencieuses**

Une icône discrète matérialise la désactivation des notifications. Le silence n'affecte ni la réception des messages ni leur synchronisation. La conversation conserve son compteur de non-lus et reste consultable normalement.

**036 — Filtres de conversations**

Des filtres tels que Toutes, Non lues, Favoris ou Groupes permettent de réduire immédiatement la liste. Le changement de filtre ne doit déclencher aucun chargement plein écran lorsque les données sont déjà locales. L'état sélectionné est visuellement évident.

**037 — Listes personnalisées**

L'utilisateur peut créer ses propres regroupements, par exemple Travail, Famille ou Clients. Une conversation peut appartenir à plusieurs listes sans être dupliquée dans le stockage. Toute modification de son contenu est reflétée dans chacune de ses représentations.

**038 — Brouillon visible dans la liste**

Lorsqu'un texte a été commencé mais non envoyé, un indicateur de brouillon peut remplacer l'aperçu du dernier message. Le texte saisi est restauré à la réouverture, y compris les retours à la ligne. Le brouillon n'est jamais présenté comme un message déjà transmis.

**039 — Actions contextuelles sur une conversation**

Une pression longue sur Android, un menu contextuel ou un geste latéral sur iOS expose les actions pertinentes : archiver, épingler, rendre silencieux, marquer comme non lu ou supprimer. Les actions destructrices sont séparées visuellement des actions réversibles.

**040 — Conservation du scroll de la liste**

Lorsqu'une conversation située très bas dans la liste est ouverte, le retour doit ramener l'utilisateur à la même zone. La restauration doit reposer sur un identifiant stable de conversation et un décalage, plutôt que sur une simple coordonnée susceptible de devenir obsolète.

Les filtres, listes personnalisées et comportements de navigation ont notamment été enrichis depuis 2024.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://about.fb.com\&sz=32)

Facebook About+2



# **PARTIE III — Anatomie d'une conversation**

## **3. Structure et comportement des messages**

**041 — En-tête de conversation**

L'en-tête contient le bouton de retour, l'avatar, le nom, un éventuel statut et les actions d'appel. Il reste stable pendant le défilement. L'arrivée ou la disparition d'un statut temporaire ne doit pas faire varier la hauteur de l'en-tête.

**042 — Accès naturel au profil**

Toucher le nom ou l'avatar ouvre les informations de la conversation. Toute cette zone constitue une cible interactive cohérente. L'utilisateur n'a pas besoin de rechercher une icône de paramètres pour obtenir les informations sur son interlocuteur.

**043 — Indicateur de présence**

Lorsqu'il est autorisé par les paramètres de confidentialité, un statut tel qu'« en ligne » apparaît sous le nom. Il ne doit pas être déduit de la seule connectivité du compte. Les événements de présence anciens doivent expirer pour éviter d'afficher un état trompeur.

**044 — Indicateur de saisie**

L'indication de saisie apparaît lorsque l'interlocuteur compose effectivement un message. Les événements sont temporaires, limités en fréquence et expirent automatiquement. L'animation éventuelle doit être légère et ne pas déplacer les messages existants.

**045 — Indicateur d'enregistrement vocal**

Un statut spécifique distingue une personne qui enregistre un vocal de celle qui écrit un texte. Cette information est éphémère, non historisée et soumise à la confidentialité applicable. Elle disparaît également si le téléphone distant perd sa connexion.

**046 — Alignement des messages**

Les messages sortants apparaissent d'un côté de la conversation, les messages entrants de l'autre. Cette distinction reste visible pour les textes, photos, fichiers, vocaux et messages transférés. L'alignement doit être adapté aux interfaces utilisant une direction d'écriture droite-gauche.

**047 — Largeur intrinsèque des bulles**

La bulle s'adapte à son contenu avec une largeur minimale et maximale. Une cible de largeur maximale comprise entre 75 % et 85 % de l'écran préserve la lisibilité et l'identification de l'auteur. Les messages très courts ne deviennent pas des rectangles inutilement larges.

**048 — Queue directionnelle de la bulle**

La petite pointe d'une bulle renseigne sur son origine et participe à l'identification d'un groupe de messages. Elle ne doit pas être répétée mécaniquement sur chaque message consécutif. Son positionnement respecte les angles et la couleur de la bulle.

**049 — Regroupement des messages consécutifs**

Plusieurs messages successifs du même auteur sont visuellement regroupés avec un espacement réduit. Une rupture d'auteur, de date ou de séquence crée un nouvel ensemble. Le regroupement doit pouvoir être recalculé lors de l'insertion ou de la suppression d'un message.

**050 — Couleur des auteurs dans les groupes**

Le nom de l'auteur d'un message collectif peut recevoir une couleur stable, calculée à partir de son identité. Cette couleur doit rester lisible sur tous les thèmes. Elle ne doit pas changer aléatoirement lorsque de nouveaux participants rejoignent le groupe.

**051 — Métadonnées intégrées à la bulle**

L'heure et les indicateurs d'état sont placés dans une zone secondaire, généralement au bas de la bulle. Le calcul de la disposition doit éviter tout chevauchement avec le texte. Si la dernière ligne ne dispose pas d'assez de place, les métadonnées occupent une ligne dédiée.

**052 — Alignement dynamique des heures**

Un message très court comme « OK » peut partager sa dernière ligne avec son heure. Un message plus long peut nécessiter un retour à la ligne. Le moteur de disposition doit mesurer le texte réellement rendu, y compris les emojis, plutôt que se baser uniquement sur le nombre de caractères.

**053 — Séparateurs de date**

Un changement de journée introduit un libellé temporel centré, séparé des messages. La date est calculée selon le fuseau local. Lors du chargement de messages plus anciens, les séparateurs sont fusionnés afin d'éviter deux libellés identiques successifs.

**054 — Messages système**

Les événements tels qu'un changement de nom de groupe, l'arrivée d'un participant ou l'activation d'une option sont présentés sous une forme distincte des messages humains. Ils ne possèdent ni bulle d'auteur classique ni actions contextuelles non pertinentes.

**055 — Marqueur des messages non lus**

À l'ouverture d'une conversation comprenant plusieurs nouveaux messages, un séparateur indique où commence la partie non consultée. L'utilisateur peut reprendre exactement au bon endroit. Le marqueur ne doit pas disparaître avant d'avoir rempli son rôle d'orientation.

**056 — Ancrage initial de la conversation**

Une conversation lue s'ouvre généralement à sa partie la plus récente. Une conversation non lue peut s'ouvrir au premier message non lu. Une conversation ouverte depuis une recherche doit s'ouvrir au résultat sélectionné. Ces trois intentions nécessitent trois stratégies distinctes.

**057 — Bouton de retour aux messages récents**

Lorsque l'utilisateur remonte dans l'historique, un bouton flottant permet de revenir au bas de la conversation. Il apparaît et disparaît avec une transition légère. Il ne doit masquer ni le champ de saisie ni une interaction essentielle.

**058 — Compteur des nouveaux messages hors écran**

Si de nouveaux messages arrivent pendant que l'utilisateur consulte l'historique, le bouton de retour peut afficher un compteur. L'application ne doit pas imposer un scroll automatique vers le bas et interrompre la lecture en cours.

**059 — Chargement de l'historique vers le haut**

En approchant des messages les plus anciens déjà chargés, l'application précharge la page précédente. L'insertion de nouvelles lignes au-dessus de la zone visible conserve l'ancre du scroll. Aucun saut visuel n'est acceptable, même lorsque les messages contiennent des images de hauteurs variables.

**060 — Surlignage d'un message ciblé**

Un message atteint depuis une citation, une notification ou un résultat de recherche peut recevoir un surlignage temporaire. Celui-ci disparaît progressivement sans affecter la bulle ni ses dimensions. L'utilisateur comprend immédiatement pourquoi l'application l'a amené à cet endroit.

# **PARTIE IV — Composition et envoi des messages**

## **4. Le champ de saisie comme composant central**

**061 — Champ de saisie toujours accessible**

Le champ de composition reste ancré au bas de la conversation, au-dessus du clavier ou de la zone système. Il est indépendant du défilement des messages. Son placement prend en compte les safe areas, les gestes système et les différentes hauteurs de clavier.

**062 — Placeholder contextualisé**

Lorsque le champ est vide, un texte discret indique sa fonction. Dès le premier caractère, il disparaît sans animation disproportionnée. Le placeholder n'est jamais enregistré comme contenu et ne doit pas gêner le déplacement initial du curseur.

**063 — Transformation du microphone en bouton d'envoi**

Lorsque le champ est vide, l'action principale permet généralement d'enregistrer un vocal. Dès qu'un texte valide est saisi, cette action devient un bouton d'envoi. Le centre du bouton et sa zone tactile restent identiques. La transformation peut être réalisée par une transition d'icônes de 100 à 150 ms.

Écrivez un message pour observer la transformation du bouton.

Prototype de l'état du compositeur. Le microphone représente uniquement l'état visuel, sans enregistrement audio.

**064 — Validation du contenu saisissable**

Un champ contenant uniquement des espaces ou des retours à la ligne ne déclenche pas l'envoi d'un message vide. En revanche, les espaces internes, la ponctuation et les sauts de ligne volontaires sont conservés. La validation ne doit jamais corriger silencieusement le contenu de l'utilisateur.

**065 — Expansion verticale du compositeur**

Le champ grandit progressivement lorsque le texte dépasse une ligne, jusqu'à une hauteur maximale. Au-delà de cette limite, son contenu devient défilable. Le clavier, le bouton d'envoi et les derniers messages visibles ne doivent pas se repositionner de manière saccadée.

**066 — Conservation du curseur**

Une modification du brouillon, un changement d'orientation, une actualisation du chat ou l'arrivée d'un message ne doit pas déplacer le curseur vers la fin du texte. La sélection active et la position de saisie doivent être préservées.

**067 — Clavier et ouverture de conversation**

Ouvrir une conversation ne doit pas systématiquement ouvrir le clavier. Celui-ci apparaît lorsque l'utilisateur manifeste une intention de composition. Les éléments de conversation restent visibles pendant la transition du clavier, dont le mouvement doit être synchronisé avec celui du compositeur.

**068 — Fermeture du clavier**

Fermer le clavier doit restituer immédiatement l'espace disponible à l'historique. Si l'utilisateur consulte les messages récents, leur ancre inférieure est maintenue. S'il consulte un ancien message, son point de lecture est conservé.

**069 — Dictée et saisie native**

Le champ est compatible avec la dictée du système, l'autocomplétion, la correction orthographique et les méthodes de saisie complexes. Les compositions intermédiaires d'un clavier chinois, japonais ou hébreu ne doivent pas être interrompues par une reconstruction du composant.

**070 — Persistance locale du brouillon**

Le brouillon est sauvegardé régulièrement dans un stockage local associé à l'identifiant de la conversation. Une interruption par un appel, une fermeture accidentelle ou un redémarrage ne doit pas effacer le texte déjà composé. Prévoir également la restauration de la citation associée au brouillon.

**071 — Mise en forme du texte**

Le compositeur supporte les formats autorisés, tels que gras, italique, barré, monospace et structures textuelles compatibles. Le rendu doit être déterministe entre plateformes. Les caractères ressemblant à des marqueurs mais utilisés littéralement ne doivent pas produire une mise en forme incorrecte.

**072 — Sélection et copie de texte**

L'utilisateur peut sélectionner, copier, coller et modifier du texte selon les conventions natives de son système. Les poignées de sélection, menus système et loupe éventuelle doivent fonctionner avec les bulles, le champ et les textes multilingues.

**073 — Détection automatique des liens**

Une URL, une adresse électronique ou certains numéros de téléphone deviennent des éléments interactifs lorsque leur syntaxe est reconnue. La ponctuation située en fin de phrase ne doit pas être intégrée par erreur à l'URL. Les liens restent distincts sans transformer tout le message en bouton.

**074 — Prévisualisation des liens**

Après la saisie d'une URL, une prévisualisation peut apparaître au-dessus du texte. Sa construction est asynchrone et annulable. L'utilisateur peut la retirer sans supprimer le lien lui-même. Toute récupération de métadonnées doit respecter ses réglages de confidentialité.

**075 — Suggestions de mentions**

La saisie du caractère @ dans un groupe fait apparaître une liste de participants pertinents, avec recherche progressive par nom. Le panneau est ancré au compositeur et n'obstrue pas inutilement le texte. La sélection insère la mention à la position exacte du curseur.

**076 — Mentions liées à l'identité**

Une mention référence un identifiant de participant, pas uniquement une chaîne de caractères. Un changement de nom ne doit pas rendre la mention incohérente. La notification de mention dépend de cette référence structurée et des règles de notification du destinataire.

**077 — Envoi optimiste**

Au toucher du bouton d'envoi, le message est créé localement et apparaît immédiatement dans l'historique avec un état d'attente. L'utilisateur ne dépend pas d'un aller-retour réseau pour voir le résultat de son action. Le message et son opération d'envoi sont persistés atomiquement.

**078 — Effacement synchronisé du compositeur**

Le champ se vide dès que le message a été correctement enregistré dans la file d'envoi locale. L'animation éventuelle d'apparition de la bulle et la réduction de hauteur du compositeur se déroulent sans clignotement. Si l'écriture locale échoue, le brouillon doit rester récupérable.

**079 — Envois rapides successifs**

L'utilisateur peut envoyer plusieurs messages de suite sans attendre leur livraison. Chaque pression produit une opération unique, munie d'un identifiant stable. La file d'envoi préserve leur ordre logique malgré les différences de latence.

**080 — Protection contre les doubles envois**

Un double clic involontaire ou une nouvelle tentative réseau ne doit pas créer deux messages identiques. L'idempotence repose sur un identifiant d'opération, non sur la comparaison du contenu. Deux messages volontairement identiques restent parfaitement autorisés.

# **PARTIE V — Cycle de vie d'un message**

## **5. Envoi, livraison, lecture et mutations**

**081 — Indicateur de message en attente**

Lorsqu'un message ne peut pas encore être transmis, une petite horloge peut apparaître à l'emplacement réservé aux confirmations d'envoi. Elle signifie que le message existe localement, mais n'a pas encore franchi l'étape de transmission. La bulle demeure accessible et consultable.

**082 — Première coche**

Une première coche grise indique que le message a été envoyé avec succès selon la sémantique du service. Elle remplace l'indicateur d'attente sans modifier la largeur de la bulle. Elle ne doit jamais être confondue avec une confirmation de réception ou de lecture.

**083 — Deuxième coche**

Deux coches grises indiquent la livraison au destinataire selon les règles du produit. Dans un groupe, l'état agrégé dépend de la livraison aux participants concernés. L'apparition de la deuxième coche doit rester visuellement discrète et ne pas modifier la position du texte.

**084 — Confirmations de lecture**

Les coches deviennent bleues lorsque la confirmation de lecture applicable a été reçue. Le changement de couleur peut être animé brièvement. L'état ne doit pas être déduit d'une notification affichée, d'une simple connexion du destinataire ou d'une estimation temporelle.

À demain !

14:32

**En attente**

Persisté localement

À demain !

14:32

**Envoyé**

Transmission confirmée

À demain !

14:32

**Distribué**

Réception confirmée

À demain !

14:32

**Lu**

Confirmation de lecture reçue

**085 — États indépendants du média**

Un fichier peut être en cours d'envoi, alors qu'un message textuel suivant a déjà été distribué. Chaque message possède son propre cycle de vie. Une opération lente ne doit pas entraîner un état de blocage global de toute la conversation.

**086 — Informations détaillées du message**

Une action contextuelle donne accès à une vue détaillant les heures d'envoi, de distribution et de lecture disponibles. Pour les groupes, les destinataires peuvent être répartis entre les différents états. Cette vue se met à jour lorsqu'une nouvelle confirmation arrive.

**087 — Confidentialité des confirmations**

La désactivation des confirmations de lecture affecte leur émission et leur représentation selon les règles applicables. Les exceptions, notamment certaines conversations collectives et confirmations d'écoute, doivent être modélisées explicitement, non comme des anomalies du système.

**088 — Absence de régression accidentelle**

Un événement de livraison ancien reçu après une confirmation de lecture ne doit pas faire repasser les coches du bleu au gris. Le moteur de réconciliation utilise les versions ou relations causales des événements. Une modification du message peut toutefois créer un nouveau cycle de lecture prévu par le produit.

**089 — Échec explicite d'envoi**

Lorsqu'un échec exige une intervention, un indicateur identifiable apparaît à proximité du message. Un toucher propose une nouvelle tentative ou une action adaptée. Le texte original ne disparaît jamais silencieusement. Une erreur locale et une indisponibilité du réseau doivent être distinguées.

**090 — Nouvelle tentative transparente**

Les erreurs réseau temporaires peuvent être retentées automatiquement avec un délai progressif et une composante aléatoire. Le même identifiant de message est réutilisé. Le retour de la connexion déclenche la reprise sans exiger que l'utilisateur rouvre chaque conversation.

**091 — Modification d'un message**

L'action Modifier est proposée sur les messages éligibles. Le texte original est réinjecté dans un état de composition spécifique, distinct d'un nouveau message. Le contexte visuel signale clairement le mode édition et propose de l'annuler.

**092 — Mise à jour sans duplication**

La validation d'une modification met à jour la bulle existante, sans créer un nouveau message. Sa position chronologique initiale est conservée. Si sa hauteur change, le système préserve l'ancrage visuel du scroll.

**093 — Mention « Modifié »**

Un libellé discret informe les participants qu'un message a été édité. Il partage la zone de métadonnées avec l'heure. Il est ajouté sans chevaucher les confirmations de lecture. L'édition possède une fenêtre d'éligibilité, notamment 15 minutes dans la fonctionnalité documentée.

**094 — Expiration de l'éligibilité à l'édition**

Si la fenêtre d'édition expire alors que le menu est ouvert, l'action ne doit pas aboutir silencieusement. Le serveur ou le protocole valide l'éligibilité au moment de la mutation. En cas de refus, le brouillon modifié reste récupérable.

**095 — Suppression pour soi**

La suppression locale retire le message de l'historique de l'utilisateur selon les règles de synchronisation. Elle ne doit pas être présentée comme une suppression pour les autres participants. Une action destructrice distingue clairement les différents périmètres disponibles.

**096 — Suppression pour tous**

Lorsqu'elle est autorisée, cette action transforme le message en représentation de suppression dans les historiques concernés. Une référence stable doit subsister afin de traiter correctement les citations et les événements tardifs. Le contenu original n'est plus affiché comme un message normal.

**097 — Annulation d'une suppression accidentelle**

Pour les suppressions locales réversibles, une courte notification intégrée à l'écran peut proposer Annuler. Elle expire sans bloquer le reste de l'interface. L'opération inverse doit restaurer le message à sa position initiale, avec ses métadonnées.

**098 — Gestion des événements reçus dans le désordre**

Une réaction, une édition ou une suppression peut arriver avant le message auquel elle s'applique. Le système conserve temporairement l'événement et le réconcilie lorsque sa référence devient disponible. L'utilisateur ne doit pas voir apparaître des messages fantômes ou des erreurs techniques.

**099 — Références aux messages supprimés**

Si un message est supprimé alors qu'il était cité dans une réponse, la citation doit suivre les règles de conservation du produit. L'interface ne doit ni planter ni afficher un objet vide sans explication. L'identité du message référencé reste distincte de la disponibilité de son contenu.

**100 — Machine d'états des messages**

Le composant de message repose sur une machine d'états explicite. Envoi, livraison, lecture, téléchargement, édition, suppression et réactions sont des dimensions partiellement indépendantes. Éviter un unique champ `status` qui mélangerait toutes ces notions et produirait des combinaisons incohérentes.

Les confirmations de lecture, leurs particularités dans les groupes et l'édition sont documentées par WhatsApp.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://faq.whatsapp.com\&sz=32)

WhatsApp Help Center+1



# **PARTIE VI — Réactions et micro-interactions**

## **6. L'exemple parfait d'une fonctionnalité apparemment simple**

[WhatsApp te permitirá reaccionar a los mensajes con cualquier Emoji](https://images.openai.com/static-rsc-4/CuPqH8VDeY3Gz8wwZLZ9N3x4hu5Y--pHHNMGppY6rx4GD5lqoryMJJfZ4ZbMljpIZABEOYZJxX5s9-jDmfuMcQYyX0ZpV7VuV5wM_P9N3B_sJa_AgGsTZWGYMf6JDYo7vGPsx_ZpGuJfj5EuN5rIMEhbbQ32SLNI29fvLs-5BF8?purpose=inline)

Sélecteur contextuel de réactions

[WhatsApp: Cómo reaccionar a los mensajes en iPhone – FayerWayer](https://images.openai.com/static-rsc-4/tq67sFDsCzZmzTKmvfew0BuLCyePpJ3Xtl-ssAz0EDp-yYr86J2sIFbqWHLE5u4N9jzM3CUy6PCW_xzqdJA9viOqurqoCMPOGortuays0JtQodfS-et87Wb_DvmItMzL2uH3Uq0YpsxDkGGrH-6Gy9gUeyxE4Po0IM-r5qg6cbU?purpose=inline)

Agrégation et détails des réactions

**101 — Déclenchement par pression longue**

Une pression longue sur une bulle déclenche son contexte d'interaction. Une durée cible de 350 à 500 ms peut être adaptée aux conventions natives. La reconnaissance du geste est annulée si le doigt se déplace au-delà d'un seuil, afin de ne pas confondre défilement et sélection.

**102 — Déclenchement rapide par double toucher**

Un double toucher peut ouvrir ou appliquer la réaction rapide prévue par la version du produit. Le système distingue le double toucher d'un toucher simple sur une image, un lien ou un vocal. La priorité des gestes est définie pour chaque type de message.

**103 — Apparition du sélecteur de réactions**

Le sélecteur apparaît à proximité du message ciblé, au-dessus ou autour de la bulle selon l'espace disponible. Une légère transition de mise à l'échelle et d'opacité peut renforcer la relation visuelle. Il ne doit jamais apparaître hors écran ou sous le clavier.

**104 — Placement intelligent du sélecteur**

Le moteur calcule l'espace libre au-dessus et au-dessous du message, ainsi que les limites horizontales. Lorsque le message est proche du bord supérieur, le sélecteur change de placement. Sa position reste liée à l'objet sélectionné plutôt qu'à une coordonnée absolue arbitraire.

**105 — Réactions les plus fréquentes**

Le sélecteur expose immédiatement des emojis usuels, éventuellement enrichis par les préférences récentes de l'utilisateur. Ils sont suffisamment espacés pour éviter une sélection accidentelle. Un accès aux autres emojis reste disponible sans nécessiter de quitter le contexte du message.

**106 — Ouverture du catalogue complet**

Le bouton permettant d'accéder à davantage d'emojis ouvre un sélecteur enrichi avec catégories et recherche. Le message ciblé reste identifié en arrière-plan. La fermeture du catalogue ne doit pas créer de réaction si aucun emoji n'a été explicitement choisi.

**107 — Feedback de sélection de l'emoji**

Au toucher d'un emoji, celui-ci peut brièvement augmenter de taille ou produire une vibration légère. L'application confirme immédiatement que la sélection a été prise en compte. Le sélecteur se ferme de manière continue plutôt que de disparaître puis de faire apparaître brutalement une réaction.

**108 — Apparition de la première réaction**

La première réaction crée une petite capsule attachée au bas de la bulle, légèrement superposée selon le style retenu. L'emoji apparaît avec un léger effet d'échelle, par exemple de 0,85 à 1,08 puis 1,0 en environ 180 ms. L'espace vertical nécessaire est réservé sans chevaucher le message suivant.

**109 — Ajout d'une réaction identique**

Lorsqu'une deuxième personne utilise le même emoji, le composant agrège les réactions au lieu de dupliquer arbitrairement l'emoji. Le compteur évolue dans la capsule existante. Le nombre précédent et le nouveau peuvent effectuer une transition verticale ou d'opacité de 120 à 180 ms, sans déplacement de l'ancrage.

**110 — Ajout d'une réaction différente**

Lorsqu'un nouvel emoji apparaît, la capsule s'élargit pour l'accueillir ou adapte son contenu selon la règle d'agrégation. Le nouvel emoji bénéficie d'une transition d'entrée indépendante. Les emojis déjà présents conservent leur identité visuelle pendant la modification.

On a enfin terminé le projet ! 🎉

14:32

❤️👍3

Choisissez votre réaction. Touchez le même emoji pour la retirer, ou un autre pour la remplacer.

👍❤️😂😮😢🙏

Prototype interactif de l'agrégation et du cycle de vie d'une réaction. Les animations de production sont spécifiées dans le texte.

**111 — Ordonnancement stable des réactions**

Les emojis doivent être ordonnés selon une règle déterministe, par exemple fréquence, ordre d'apparition ou combinaison des deux. Éviter qu'une réaction change continuellement de position à chaque événement. Les mouvements éventuels se font par transition de position plutôt que par destruction et recréation du composant.

**112 — Nombre total de réactions**

Le compteur représente exactement ce que le composant annonce : selon sa présentation, total des réactions ou nombre par catégorie. Il est calculé à partir des réactions actives et non incrémenté aveuglément à chaque événement. Les mises à jour dupliquées ne doivent pas fausser ce total.

**113 — Passage de 9 à 10 réactions**

Le passage d'un compteur à deux chiffres doit agrandir naturellement la capsule. Les chiffres utilisent idéalement des glyphes tabulaires pour limiter les variations de largeur. La capsule ne doit ni repousser brutalement la bulle ni entrer en collision avec l'heure.

**114 — Limitation visuelle des emojis**

Lorsqu'un message reçoit de nombreuses réactions différentes, seule une sélection représentative des emojis peut être affichée dans la capsule. Le compteur conserve le total exact. Le détail complet reste accessible par un toucher, sans transformer la conversation en mur d'emojis.

**115 — Ouverture du détail des réactions**

Toucher la capsule ouvre une feuille contextuelle ou une fenêtre adaptée à la plateforme. Elle affiche les participants, leurs réactions et, si nécessaire, des onglets de filtrage par emoji. La conversation reste identifiable derrière cette surface.

**116 — Mise à jour en temps réel du panneau**

Si une nouvelle personne réagit pendant que le panneau est ouvert, sa ligne apparaît sans recharger tout le panneau. Les compteurs des filtres sont actualisés. La position de scroll et le filtre sélectionné restent stables. Une suppression ne doit pas fermer automatiquement toute la fenêtre.

**117 — Remplacement de sa propre réaction**

Chaque utilisateur possède au maximum une réaction active par message. Sélectionner un autre emoji remplace atomiquement le précédent. Il ne doit pas exister d'état intermédiaire visible où les deux réactions de la même personne sont simultanément comptabilisées.

**118 — Retrait d'une réaction**

Sélectionner à nouveau sa réaction ou utiliser le contrôle prévu la retire. Le compteur diminue immédiatement. Si un type d'emoji n'a plus aucun participant associé, il disparaît avec une transition courte. Lorsque la dernière réaction est retirée, la capsule entière se rétracte.

**119 — Synchronisation concurrente des réactions**

Le modèle recommandé utilise une clé composée de l'identifiant du message et de celui de l'utilisateur, avec version de mutation. Deux personnes réagissant simultanément ne doivent pas écraser leurs réactions respectives. Deux appareils modifiant la même réaction doivent converger vers un état unique.

**120 — Notifications et erreurs des réactions**

Une réaction ne génère pas un nouveau message visible dans le fil. Elle peut néanmoins déclencher une notification conforme aux préférences du destinataire. Une réaction hors ligne est affichée localement puis synchronisée ; un rejet définitif doit réconcilier l'interface. Les animations spéciales, comme les confettis, restent ponctuelles.

WhatsApp documente la règle d'une réaction par utilisateur et par message, la consultation des réactions, les réactions rapides et certaines animations spéciales. Les courbes d'animation et détails de réconciliation ci-dessus constituent des exigences de reconstruction.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://faq.whatsapp.com\&sz=32)

WhatsApp Help Center+2



# **PARTIE VII — Actions contextuelles et relations entre messages**

## **7. Transformer les messages en objets interactifs**

**121 — Mise en évidence du message sélectionné**

Lorsqu'une pression longue active les actions contextuelles, le message concerné reçoit un traitement visuel distinct. Le reste de l'interface peut être légèrement atténué selon la plateforme. La sélection ne doit pas modifier ses dimensions ni déplacer les messages adjacents.

**122 — Menu contextuel dépendant du contenu**

Les actions proposées varient selon le type de message, son auteur, son âge et les permissions disponibles. Un texte peut être copié ; un média peut être enregistré ; un message personnel récent peut être modifié. Les actions impossibles sont omises ou expliquées lorsqu'elles restent visibles.

**123 — Fermeture naturelle du menu**

Le menu peut être fermé par un toucher extérieur, le bouton Retour, la touche Échap ou un geste natif pertinent. La fermeture restaure exactement l'état antérieur de la conversation. Elle ne doit pas provoquer une action accidentelle sur l'élément situé derrière.

**124 — Réponse par glissement horizontal**

Un glissement latéral sur une bulle permet de préparer une réponse. La bulle suit partiellement le doigt, une icône de réponse apparaît et un seuil déclenche l'action. Un retour élastique ramène ensuite la bulle à sa position initiale.

**125 — Arbitrage entre glissement et scroll**

La direction dominante du mouvement est déterminée après quelques pixels de déplacement. Un geste principalement vertical doit rester un défilement, même si sa trajectoire n'est pas parfaitement droite. Un geste horizontal intentionnel ne doit pas ouvrir accidentellement une autre page.

**126 — Seuil et feedback du geste de réponse**

Une cible de déplacement de 45 à 65 dp peut déclencher la réponse, avec résistance progressive au-delà. Un retour haptique unique confirme que le seuil a été franchi. Revenir en arrière avant validation annule le geste sans effet sur le compositeur.

**127 — Prévisualisation de la citation dans le compositeur**

La réponse affiche au-dessus du champ une carte compacte comprenant l'auteur, un extrait du message et éventuellement sa miniature. Une couleur ou une bordure verticale identifie la relation. Un bouton de fermeture retire la citation sans effacer le texte saisi.

**128 — Citation intégrée à une bulle envoyée**

Une réponse envoyée contient une représentation compacte du message original à l'intérieur de sa propre bulle. L'extrait ne doit pas envahir la conversation. Les contenus très longs sont tronqués, les médias utilisent une miniature et les vocaux affichent un libellé adapté.

Tu peux m'envoyer la dernière version du fichier ?

14:30

David

Tu peux m'envoyer la dernière version du fichier ?

Oui, je termine les modifications.

14:31

Relation visuelle entre un message source et une réponse, sans répéter une conversation complète.

**129 — Navigation vers un message cité**

Toucher la citation charge le message source s'il n'est pas déjà présent, puis positionne la liste sur celui-ci. Un surlignage temporaire indique le résultat. En cas d'indisponibilité du message source, le système fournit un retour compréhensible sans déclencher un scroll vers une position incorrecte.

**130 — Conservation de l'identité des citations**

Une citation possède une référence au message original et une représentation adaptée au protocole. Elle ne doit pas être reconstruite à partir d'une recherche textuelle. Deux messages ayant exactement le même texte restent deux objets différents.

**131 — Sélection multiple**

L'utilisateur peut sélectionner plusieurs messages pour les copier, les transférer ou les supprimer. Le nombre sélectionné est indiqué dans la barre contextuelle. Chaque touche modifie la sélection sans ouvrir le contenu du message. Les messages système non éligibles sont correctement exclus.

**132 — Cohérence des actions de sélection multiple**

Une action collective n'est proposée que si elle est applicable aux éléments sélectionnés ou si ses exceptions sont clairement signalées. Si seuls certains messages peuvent être supprimés pour tous, l'application ne doit pas prétendre que cette opération affectera indistinctement toute la sélection.

**133 — Transfert d'un message**

L'action Transférer ouvre un sélecteur de conversations permettant de choisir les destinataires. Les contacts récents sont facilement accessibles et la recherche reste disponible. Une étape de validation limite le risque d'envoyer un contenu à la mauvaise personne.

**134 — Indication d'un message transféré**

Un message transféré peut comporter un libellé distinct dans sa bulle. Ce marqueur renseigne sur son origine sans nécessairement révéler l'identité de l'auteur initial. Les transferts répétés suivent les restrictions du produit concernant la propagation massive de messages.

**135 — Conservation des légendes au transfert**

Lors du transfert d'un média accompagné d'un texte, l'interface indique si la légende est conservée et permet son adaptation lorsqu'elle est autorisée. L'image et sa légende constituent une relation structurée ; elles ne doivent pas être accidentellement séparées par le mécanisme de transfert.

**136 — Copie de plusieurs messages**

La copie collective produit un texte dans un ordre chronologique cohérent, avec les métadonnées utiles selon les conventions du produit. Les retours à la ligne et caractères Unicode sont préservés. Les identifiants internes et données techniques ne doivent jamais apparaître dans le presse-papiers.

**137 — Messages favoris**

Une étoile permet de sauvegarder un message pour consultation ultérieure sans modifier la conversation des autres participants. L'indicateur reste compact dans les métadonnées. Le changement est réversible et doit être synchronisé entre les appareils personnels autorisés.

**138 — Accès aux messages favoris**

Une vue dédiée rassemble les messages enregistrés. Chaque entrée conserve le contexte de sa conversation et permet de retourner au message original. Si celui-ci est devenu indisponible, l'interface gère cette situation explicitement.

**139 — Épinglage d'un message**

Un message épinglé devient accessible depuis une zone fixe située près de l'en-tête de conversation. Cette zone affiche un extrait et une icône adaptée à son type. L'épinglage respecte les permissions du groupe et les durées de conservation disponibles.

**140 — Navigation entre messages épinglés**

Lorsque plusieurs messages sont épinglés, l'utilisateur peut passer de l'un à l'autre ou consulter leur liste. Un changement de sélection n'entraîne pas de modification de leur position dans l'historique. Un message supprimé ou arrivé à expiration est retiré de la zone d'épinglage.

Les règles d'épinglage et la limitation de certains transferts sont documentées publiquement.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://faq.whatsapp.com\&sz=32)

WhatsApp Help Center+2



# **PARTIE VIII — Messages vocaux et expérience audio**

## **8. Un produit audio complet intégré dans la messagerie**

[WhatsApp implementa las notas de voz con previsualización de las ondas sonoras](https://images.openai.com/static-rsc-4/66zHUgoy3t5b1jx6IVY0C_IfQjIq8oHwRFmcmTh267uDSM0zPicPQeRy3nveSAcghWPzhqPiH2eIh1TLODT0rhSv7ha7lRbVs2ARrpDfMR_1rqIPLuXuZ2ZCe9_gHo_T8fLeOJIGSdNMPhs2LoJsgfwNDGqv2QAXU7GapLktN6w?purpose=inline)

Enregistrement et verrouillage

[Stižu poboljšanja za glasovne poruke na WhatsAppu - Mobilne aplikacije @          Bug.hr](https://images.openai.com/static-rsc-4/KNMi0Pq38ntGIcnE_sfO_6lcJAqmApT02ZPCD76Dj20QOY8WTobyn8trmFGEdPm_aBzJTT9OmZBx4dn1KATMK509GbsqEnRCvWU71KStXn2mODRcKbi49otQ5SR58sH-4XqyH5bs-bAZppgNKN9Lnq4RqEhcd9r0znfquhLQGew?purpose=inline)

Lecture et contrôle de vitesse

**141 — Démarrage immédiat de l'enregistrement**

Maintenir le bouton microphone commence un enregistrement lorsque les permissions nécessaires sont disponibles. Le feedback visuel apparaît immédiatement, suivi d'un compteur. Le démarrage du pipeline audio doit être suffisamment rapide pour éviter de couper les premiers mots prononcés.

**142 — Permission microphone au bon moment**

L'autorisation système est demandée lorsque l'utilisateur manifeste une intention réelle d'enregistrer. Si elle est refusée, un message explique comment la réactiver. L'application ne doit pas laisser croire qu'un enregistrement est en cours alors qu'aucun signal audio n'est capturé.

**143 — Compteur d'enregistrement**

Un compteur affiche la durée écoulée avec une largeur stable grâce à des chiffres tabulaires. Son actualisation est découplée du thread d'enregistrement audio. Un ralentissement de l'interface ne doit jamais entraîner une perte de données sonores.

**144 — Forme d'onde en temps réel**

Pendant l'enregistrement, les amplitudes audio sont échantillonnées et représentées par de petites barres arrondies. Un lissage évite les variations visuelles agressives. La forme d'onde doit correspondre au signal capté et non être une animation décorative indépendante.

**145 — Annulation par glissement**

Pendant que le doigt maintient le microphone, un déplacement horizontal vers la zone d'annulation permet d'abandonner l'enregistrement. Le texte d'aide et le déplacement des éléments accompagnent le geste. Le seuil d'annulation est suffisamment éloigné pour éviter les suppressions accidentelles.

**146 — Verrouillage mains libres**

Un glissement vertical vers le cadenas verrouille l'enregistrement. Le cadenas change d'état et un feedback tactile peut confirmer l'opération. L'utilisateur peut relâcher le bouton sans envoyer le vocal. Les contrôles d'enregistrement deviennent alors autonomes.

**147 — Arbitrage des gestes d'enregistrement**

Glisser vers le haut signifie verrouiller ; glisser sur le côté signifie annuler ; relâcher peut signifier envoyer selon l'état. Une machine d'états de gestes empêche le déclenchement simultané de ces actions. Une fois verrouillé, le relâchement ne doit plus envoyer automatiquement.

**148 — Pause de l'enregistrement**

Le mode verrouillé permet de suspendre la capture. Le compteur s'immobilise et l'interface indique clairement l'état de pause. Aucun segment silencieux correspondant à la durée de pause ne doit être ajouté involontairement au fichier final.

**149 — Reprise de l'enregistrement**

La reprise prolonge l'enregistrement existant en préservant les segments précédents. Le compteur continue à partir de la durée réelle capturée. L'assemblage doit éviter les ruptures, duplications de trames ou pertes audio à la jonction.

**150 — Préécoute avant envoi**

L'utilisateur peut écouter son vocal avant validation. Le compositeur devient un petit lecteur comportant lecture, progression, suppression et envoi. Écouter le brouillon ne doit pas créer de message dans la conversation.

**151 — Brouillon vocal persistant**

Un enregistrement interrompu peut être conservé lorsque le contexte le permet. Le fichier temporaire, sa forme d'onde et son état doivent être associés à la conversation. Les brouillons abandonnés sont nettoyés selon une politique de rétention et non conservés indéfiniment.

**152 — Interruption par un appel ou le système**

Un appel entrant, une perte de focus audio ou une interruption du microphone suspend la capture proprement. L'utilisateur retrouve un état compréhensible après l'interruption. L'application ne doit jamais prétendre avoir enregistré une période pendant laquelle elle n'avait plus accès au microphone.

**153 — Bulle vocale identifiable**

Un message vocal possède un bouton lecture, une forme d'onde, une durée et des indicateurs d'auteur et d'état. Ces éléments restent reconnaissables dans les thèmes clairs et sombres. La durée est lisible même avant le téléchargement complet.

**154 — Progression de lecture de la forme d'onde**

Les barres déjà lues changent de couleur au fur et à mesure de la lecture. Un curseur permet de localiser précisément la progression. L'animation est pilotée par la position réelle du lecteur audio et non par un simple compteur indépendant.

1×

0:44 / 2:04

14:32

Position de lecture

Simulation visuelle de la progression et du sélecteur de vitesse. Aucun audio réel n'est joué.

**155 — Recherche d'une position audio**

Toucher ou faire glisser le curseur sur la forme d'onde permet d'accéder à une autre position. L'interface affiche immédiatement la nouvelle position demandée. Le lecteur la confirme une fois le seek effectué. Les zones non encore disponibles déclenchent un chargement localisé.

**156 — Changement de vitesse**

Un contrôle compact permet de choisir les vitesses disponibles, typiquement 1×, 1,5× et 2×. La position de lecture est conservée lors du changement. L'algorithme audio préserve autant que possible la hauteur des voix et leur intelligibilité.

**157 — Lecture séquentielle des vocaux**

Après la fin d'un vocal, le lecteur peut enchaîner avec le suivant lorsque le contexte correspond aux règles de lecture. Les séparations et changements d'auteur sont pris en compte. Un bref signal peut indiquer la fin ou le passage au message suivant.

**158 — Lecteur global hors conversation**

Quitter une conversation pendant l'écoute ne doit pas arrêter systématiquement le vocal. Une barre de lecture compacte permet de continuer, mettre en pause, fermer ou revenir au message source. Il doit exister une seule source de vérité concernant le lecteur actif.

**159 — Capteur de proximité et sortie audio**

Approcher le téléphone de l'oreille peut basculer le son vers l'écouteur interne et désactiver temporairement l'écran. L'éloigner restaure une sortie adaptée. Bluetooth, casque et haut-parleur doivent être arbitrés selon les routes audio disponibles, sans basculements agressifs.

**160 — Transcription et écoute unique**

Une transcription, lorsqu'elle est disponible, apparaît comme une extension du vocal original plutôt qu'un message indépendant. Elle expose ses états de préparation, disponibilité ou échec. Les vocaux à écoute unique suivent un cycle distinct empêchant les fonctions incompatibles, comme la réécoute après consommation.

La pause, la préécoute, la forme d'onde, les vitesses de lecture et la lecture hors conversation font partie des améliorations publiquement présentées par WhatsApp.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://blog.whatsapp.com\&sz=32)

WhatsApp Blog+3



# **PARTIE IX — Photos, vidéos, documents et pièces jointes**

## **9. Une expérience multimédia qui ne doit jamais casser la conversation**

**161 — Menu de pièces jointes**

Le bouton de pièces jointes ouvre un menu présentant les types de contenus disponibles : document, caméra, galerie, contact, localisation, sondage et autres options selon le contexte. Les icônes, libellés et zones tactiles restent suffisamment espacés pour être compris immédiatement.

**162 — Animation d'ouverture du menu**

Le menu apparaît depuis son point d'origine visuel. Sa transition conserve la relation avec le compositeur, sans faire disparaître brutalement la conversation. Une deuxième pression ou un toucher extérieur peut le refermer proprement.

**163 — Sélecteur de galerie performant**

Les photos récentes apparaissent dans une grille utilisant les miniatures locales du système. Les fichiers originaux ne sont pas décodés intégralement pour chaque cellule. Le défilement doit rester fluide même avec plusieurs dizaines de milliers de photos.

**164 — Sélection multiple de médias**

Chaque photo sélectionnée reçoit un indicateur et éventuellement un numéro d'ordre. Retirer une photo recalcule les indices sans perdre les autres sélections. Le compteur et le bouton de validation sont actualisés simultanément.

**165 — Prévisualisation avant envoi**

Le média sélectionné est affiché dans une vue de composition. L'utilisateur peut vérifier le contenu, modifier sa légende, revenir à la galerie ou ajouter d'autres fichiers. Aucune sélection locale ne doit être interprétée comme un envoi définitif avant validation.

**166 — Légende indépendante de chaque média**

Dans une sélection de plusieurs images, chaque élément peut posséder sa propre légende selon le modèle du produit. Changer de média préserve le texte associé au précédent. La relation entre média et légende doit être enregistrée par identifiant stable.

**167 — Recadrage non destructif**

Le recadrage, la rotation et les annotations modifient une représentation de travail, pas la photo originale de l'utilisateur. Les poignées de recadrage suivent le doigt avec précision. Le rendu final correspond exactement à la zone affichée dans la prévisualisation.

**168 — Annotation et dessin**

Les outils de dessin permettent de choisir une couleur, de tracer des lignes ou d'ajouter du texte. Les gestes sont traités avec un lissage adapté. Les opérations sont conservées dans une pile d'annulation afin de pouvoir retirer la dernière modification sans perdre toutes les précédentes.

**169 — Découpage d'une vidéo**

Une timeline composée de miniatures représente la vidéo. Deux poignées permettent de définir son intervalle. L'image de prévisualisation correspond à la position sélectionnée. L'encodage final ne démarre qu'après validation ou fait l'objet d'une préparation annulable.

**170 — Choix de qualité du média**

Un contrôle de qualité, notamment HD, indique l'option sélectionnée avant envoi. Le produit peut expliquer l'impact sur le volume et la netteté. Le choix doit être transmis au pipeline d'encodage et ne jamais se résumer à un badge purement décoratif.

**171 — Préparation et compression en arrière-plan**

Les opérations de redimensionnement, compression et génération de miniatures sont exécutées en dehors du thread principal. Le compositeur reste utilisable. Les fichiers lourds passent par une file de traitement qui limite la consommation simultanée de mémoire et de CPU.

**172 — Réservation des dimensions du média**

Le ratio largeur-hauteur est connu avant le téléchargement complet. La bulle réserve son espace final et affiche une miniature ou un placeholder. Lorsque l'image devient disponible, elle remplace cette représentation sans provoquer de saut de scroll.

**173 — Indicateur d'envoi d'un média**

Une photo ou une vidéo en cours d'envoi peut comporter un indicateur circulaire de progression superposé. Le pourcentage repose sur des données transférées ou des étapes réellement terminées. L'utilisateur peut comprendre si le média est encore en préparation, en transmission ou en échec.

**174 — Annulation et reprise d'un transfert**

Un transfert peut être annulé ou relancé selon son état. La reprise réutilise les données déjà transférées lorsque le protocole le permet. Elle ne doit ni créer une seconde bulle ni relancer inutilement l'intégralité du processus après une microcoupure.

**175 — Albums et regroupement des médias**

Plusieurs photos envoyées ensemble peuvent être regroupées dans une composition compacte. Une dernière cellule peut indiquer le nombre d'images supplémentaires. Les médias restent des objets individuellement consultables et sélectionnables, malgré leur représentation agrégée.

**176 — Visionneuse plein écran**

Toucher une image ouvre une visionneuse liée au média source. Une transition de continuité peut agrandir la miniature jusqu'à sa position plein écran. L'ouverture doit utiliser d'abord la version déjà disponible, puis afficher la meilleure qualité lorsqu'elle est chargée.

**177 — Zoom et gestes de la visionneuse**

Le pincement contrôle le zoom autour du point focal des doigts. Le double toucher peut agrandir ou réinitialiser l'image. Lorsque l'image est zoomée, le déplacement sert à la parcourir ; lorsqu'elle est à sa taille normale, un geste latéral peut naviguer entre les médias.

**178 — Fermeture interactive d'une image**

Un geste de fermeture peut réduire l'image ou modifier son opacité en suivant le déplacement du doigt. Si le seuil n'est pas atteint, elle revient à son état initial. La conversation est restaurée à la même position, même si de nouveaux messages sont arrivés entre-temps.

**179 — Lecture vidéo intégrée**

La vidéo affiche une miniature, une durée et un bouton de lecture identifiable. Le lecteur gère chargement, pause, recherche temporelle, volume, orientation et plein écran. Une mise en mémoire tampon n'est pas présentée comme une pause volontaire.

**180 — Documents et fichiers**

Une bulle de document affiche le type de fichier, son nom, éventuellement sa taille et son état de disponibilité. Les noms longs sont tronqués sans masquer inutilement l'extension. L'ouverture, la prévisualisation, le téléchargement et le partage utilisent des mécanismes sûrs adaptés au format.

La prise en charge des médias évolue également avec les photos animées, les outils de documents et la prévisualisation de PDF.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://about.fb.com\&sz=32)

Facebook About+2



# **PARTIE X — Emojis, stickers, contenus enrichis et objets interactifs**

## **10. Des fonctionnalités qui se comportent comme des composants natifs de la conversation**

**181 — Panneau d'emojis**

Le sélecteur d'emojis peut remplacer temporairement le clavier tout en occupant une hauteur similaire. Le compositeur conserve son focus et son contenu. La bascule entre les deux panneaux ne doit pas provoquer une oscillation répétée de la hauteur de conversation.

**182 — Historique des emojis récents**

Les emojis fréquemment utilisés sont accessibles sans parcourir toutes les catégories. Leur classement repose sur une règle de récence et de fréquence cohérente. Les variantes de couleur de peau ou de genre choisies par l'utilisateur sont conservées lorsque cela est pertinent.

**183 — Rendu des emojis complexes**

Les séquences Unicode composées, drapeaux, familles et variantes doivent être traités comme des graphèmes. Une suppression au clavier ne doit pas découper arbitrairement une séquence et produire un caractère invalide. Le moteur de mesure doit tenir compte de leur rendu réel.

**184 — Taille contextuelle des emojis isolés**

Un message ne contenant qu'un ou quelques emojis peut être présenté avec une taille supérieure selon le design retenu. Dès qu'un texte ordinaire est associé, les emojis reprennent leur taille typographique normale. Cette règle doit être déterministe et identique sur tous les clients compatibles.

**185 — Recherche de GIF**

Le panneau GIF permet de rechercher des animations par mot-clé. Les aperçus sont chargés progressivement et les animations hors écran sont suspendues. La recherche est temporisée pour éviter une requête réseau à chaque caractère sans sacrifier la réactivité.

**186 — Lecture des GIF**

Un GIF est identifié comme un média animé et peut être lu automatiquement ou sur demande selon les préférences applicables. Les animations multiples ne doivent pas monopoliser les ressources du téléphone. Le mode économie d'énergie et les réglages d'accessibilité peuvent modifier leur comportement.

**187 — Organisation des stickers**

Les stickers sont organisés en collections, favoris et historiques récents. Changer de collection conserve une navigation claire. Les miniatures sont mises en cache et leur chargement ne bloque pas l'accès aux autres catégories.

**188 — Bulle de sticker transparente**

Un sticker est affiché sans fond rectangulaire opaque lorsque son format possède de la transparence. Ses dimensions sont plafonnées afin qu'il ne monopolise pas l'écran. L'heure et les indicateurs restent lisibles sans être superposés de manière gênante à son dessin.

**189 — Sauvegarde d'un sticker reçu**

Une action contextuelle permet d'ajouter un sticker à ses favoris ou collections selon les options disponibles. L'opération ne doit pas renvoyer le sticker à l'interlocuteur. Une déduplication empêche l'accumulation de copies identiques.

**190 — Création de stickers**

La création à partir d'une photo permet de sélectionner ou détourer le sujet, puis de le modifier avant envoi. Les traitements coûteux ne bloquent pas l'interface. Une erreur de détourage laisse toujours une possibilité de retour ou de correction.

**191 — Partage d'un contact**

Une carte de contact affiche au minimum son identité et les coordonnées partagées. Les actions disponibles permettent de l'ajouter au carnet d'adresses ou de le contacter. Seules les informations sélectionnées ou autorisées sont envoyées.

**192 — Partage d'une position fixe**

Une carte de localisation présente un aperçu cartographique et les informations utiles. Le toucher ouvre une carte ou un service de navigation compatible. Si la localisation précise n'est pas disponible, son niveau d'exactitude ne doit pas être artificiellement exagéré.

**193 — Localisation en direct**

Une localisation en direct possède un état actif, une durée restante et une possibilité d'arrêt. Les marqueurs se mettent à jour sans recentrer continuellement la carte si l'utilisateur l'explore. Une position ancienne est distinguée d'une position récemment actualisée.

**194 — Création d'un sondage**

Le compositeur de sondage présente une question et des options éditables. L'ajout d'une option fait apparaître un champ supplémentaire sans réinitialiser les autres. La validation contrôle les champs vides, les limites et les paramètres de vote.

**195 — Choix unique ou multiple**

Une option explicite détermine si plusieurs réponses peuvent être sélectionnées. Les contrôles de vote et leur comportement respectent ce choix. Modifier un vote unique remplace atomiquement le précédent, sans créer temporairement deux votes actifs.

**196 — Animation des résultats du sondage**

Lorsque l'utilisateur vote, la barre de résultat et les compteurs évoluent immédiatement. Les pourcentages sont recalculés à partir de l'état agrégé. L'animation interpolée ne modifie pas la valeur réelle du vote.

**Quel jour pour la réunion ?**

Sélectionnez une réponseMardi4Mercredi7Jeudi2

13 votes

Prototype : le choix, les compteurs et les barres partagent le même état de données.

**197 — Détails et confidentialité des votes**

Le détail d'un sondage affiche les informations de vote autorisées. Si le sondage est configuré pour masquer les identités, aucune liste secondaire, notification ou donnée synchronisée non autorisée ne doit les révéler. L'interface distingue clairement vote public et vote confidentiel.

**198 — Clôture et modification d'un sondage**

Lorsqu'une échéance est configurée, le vote devient indisponible à son expiration. Les résultats restent lisibles et les contrôles prennent un état désactivé. Une modification autorisée de la question est signalée et versionnée, notamment pour gérer les votes existants.

**199 — Événements dans les conversations**

Une carte événement présente une date, une heure, un titre, un lieu éventuel et des réponses de participation. L'utilisateur n'a pas à quitter la conversation pour comprendre les informations essentielles. Les changements d'horaire actualisent la carte existante.

**200 — Réponses et rappels d'événements**

Les réponses de participation sont agrégées et visibles depuis l'événement. Les rappels utilisent son identifiant, afin qu'une modification ou annulation répercute correctement les changements. Une date affichée tient compte du fuseau horaire du participant sans modifier l'instant réel prévu.

Les sondages, événements et fonctions collectives continuent d'évoluer, notamment avec des options de confidentialité, de clôture et de participation enrichies.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://blog.whatsapp.com\&sz=32)

Blag WhatsApp+2



# **PARTIE XI — Groupes, communautés et interactions collectives**

## **11. Gérer des dizaines ou centaines de participants sans complexifier l'expérience**

**201 — Création d'un groupe par étapes**

La création commence par la sélection des participants, puis le choix du nom, de l'image et des paramètres pertinents. Chaque étape possède une intention unique. Revenir à l'étape précédente conserve les sélections déjà effectuées.

**202 — Sélection de participants**

Les personnes sélectionnées peuvent apparaître dans une zone dédiée sous forme d'avatars ou de pastilles supprimables. Le résultat de recherche reste indépendant de la sélection. Effacer le terme recherché ne doit pas retirer les participants choisis précédemment.

**203 — En-tête d'un groupe**

Le nom, l'image et une information secondaire identifient le groupe. Lorsque le nom est trop long, il est tronqué sans repousser les boutons d'appel. L'accès aux informations détaillées reste disponible depuis la même zone que dans une conversation individuelle.

**204 — Identification des auteurs**

Le premier message d'une séquence collective affiche clairement son auteur. Les messages suivants peuvent omettre cette répétition pour réduire le bruit visuel. Un nouveau participant, un message système ou une rupture de séquence rétablit les informations nécessaires.

**205 — Fiche d'un participant**

Toucher un nom, un avatar ou une mention ouvre un contexte adapté permettant de consulter le participant ou d'initier une interaction privée. L'utilisateur distingue une action dans le groupe d'une action adressée directement à la personne.

**206 — Informations du groupe**

Une page rassemble image, nom, description, paramètres, médias partagés et participants. Les sections sont ordonnées selon leur importance et leur fréquence d'utilisation. Les actions administratives ne doivent pas encombrer le parcours d'un membre ordinaire.

**207 — Rôles administratifs**

Les administrateurs sont identifiés par un libellé discret. Les actions d'administration dépendent des permissions réelles du membre. L'interface masque ou désactive les contrôles non autorisés, mais l'autorisation est également vérifiée côté protocole ou serveur.

**208 — Modification des paramètres collectifs**

Les changements de nom, d'image, de description et de permissions se propagent aux participants concernés. Un événement système peut informer le groupe de la modification. Les membres possédant une version ancienne ne doivent pas pouvoir écraser involontairement une configuration plus récente.

**209 — Groupe en lecture seule**

Lorsque seuls les administrateurs peuvent envoyer des messages, le compositeur est remplacé par une explication adaptée. L'utilisateur peut toujours lire l'historique et utiliser les interactions autorisées. Le champ ne doit pas rester actif avant de produire une erreur à chaque tentative d'envoi.

**210 — Invitations à rejoindre un groupe**

Un lien ou QR code d'invitation donne accès à une prévisualisation permettant de reconnaître le groupe avant de le rejoindre. L'utilisateur comprend qu'il s'apprête à participer à un nouvel espace collectif. Un lien révoqué ou expiré produit une explication explicite.

**211 — Demandes d'adhésion**

Lorsque l'approbation est nécessaire, une demande possède des états en attente, acceptée ou refusée. Les administrateurs disposent d'une interface dédiée. Deux administrateurs prenant une décision simultanément ne doivent pas provoquer une double admission ou un état contradictoire.

**212 — Historique lors de l'arrivée d'un membre**

Le partage d'anciens messages avec de nouveaux participants, lorsqu'il est disponible, est une opération explicite et soumise aux règles de confidentialité. L'application ne doit pas supposer qu'un membre dispose automatiquement de l'intégralité des messages antérieurs à son arrivée.

**213 — Mentions collectives**

Une mention individuelle ou collective telle que @all, lorsqu'elle est disponible, est identifiée visuellement. Les permissions et restrictions empêchent son utilisation abusive. Les notifications générées tiennent compte du rôle de l'utilisateur et de ses préférences.

**214 — Priorisation des notifications de groupe**

Un utilisateur peut vouloir être averti uniquement des interactions importantes, comme les mentions ou réponses directes. Les événements sont catégorisés avant l'envoi d'une notification. Un réglage ne doit pas silencier le groupe tout en laissant passer des notifications ordinaires par une autre catégorie.

**215 — Recherche des mentions non consultées**

Un filtre ou un indicateur permet de retrouver les groupes dans lesquels l'utilisateur a été mentionné ou a reçu une réponse. Le résultat reste lié à l'état réel des messages. Une interaction déjà traitée ne doit pas continuer à apparaître comme nouvelle.

**216 — Conversations secondaires**

Lorsqu'une sous-conversation issue d'un groupe est disponible, elle conserve une référence claire au groupe d'origine et à ses participants. L'utilisateur sait où seront envoyés ses messages. Le retour vers le groupe principal ne doit pas supprimer son brouillon secondaire.

**217 — Structure des communautés**

Une communauté regroupe plusieurs espaces collectifs sous une identité commune. La navigation montre l'appartenance des groupes sans les fusionner en un seul historique. Les permissions, notifications et compteurs sont calculés à leur niveau approprié.

**218 — Groupe d'annonces**

Un espace d'annonces permet de diffuser des informations à grande échelle. Sa présentation différencie les publications officielles et les éventuelles réponses autorisées. L'utilisateur ne doit pas confondre une réponse à une annonce avec une publication envoyée à tous.

**219 — Quitter un groupe**

L'action de sortie précise ses conséquences. Une fois sorti, l'utilisateur peut conserver l'historique local selon les règles applicables, mais ne peut plus envoyer de messages. Les demandes réseau en attente sont réconciliées avec la perte de ses permissions.

**220 — Réception d'événements collectifs massifs**

L'arrivée simultanée de nombreux messages, changements de participants et réactions doit être regroupée en mises à jour efficaces. Le rendu de la liste ne doit pas s'effectuer intégralement pour chaque événement. Les identifiants stables empêchent les duplications lors des synchronisations.

Les fonctions collectives récentes incluent notamment les conversations secondaires, les mentions collectives, de nouveaux filtres et le partage encadré de messages antérieurs avec certains nouveaux membres.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://blog.whatsapp.com\&sz=32)

Blag WhatsApp+2



# **PARTIE XII — Appels audio et vidéo**

## **12. Continuité entre messagerie asynchrone et communication en direct**

[Calling that I had to accept by Maggie Dobosz (Guest) — the good coach](https://images.openai.com/static-rsc-4/FP3u846OQ5ip7B-HjWhpIp-E7xgdMy8M82oA4bpf3K1ohLSW_NzTvTwD_xhPS79JANqBEZ2Ilpwh_C9TWVD9CNpypHsNncWqowhZ02JXql9mVQat1cOozYSCWSCENlregRUvhmv-3uwdnEoS3SvUVDyleRuCxQ36YSvsodkSlpc?purpose=inline)

Appel entrant

[WhatsApp lanza efectos y filtros para videollamadas](https://images.openai.com/static-rsc-4/HEsb0xFIoeRV9TI7D7Amu6ohsR75K5qZbUb8Mk5iB3ABBNm75B1VgcJl3NHAt-mJ6Kz7liYVVI6LhUoZ9pnGGE9yKgkRUh93V5gNMoBcQvSq_JdtsjLmEnaEhWSoGsY7xi3Pn6CwjGKDYJBHAhbRuO3ArgDnRyC1lq-_EzQw9D4?purpose=inline)

Appel vidéo

[How to Check Call History of Mobile Number in 2025](https://images.openai.com/static-rsc-4/BVPFVniTq_WRdidM99rxi0L4tY26otUq4mGF74SiN-5OLdUKxEmtCnORFhi57byF_wGlLorJCYNTFPSSBheM07ZoBjMbL-qzOrB15FsHodItrIJSqzEKdD7VDuRqbLhzEL2hPa8beGPRdGdFS2VgXncWjNMoL2AFtoGKdvLLvSk?purpose=inline)

Historique d'appels

**221 — Appel depuis une conversation**

Les actions d'appel sont accessibles directement depuis l'en-tête lorsque le contexte l'autorise. Le bouton audio et le bouton vidéo sont différenciés. Le déclenchement fournit un retour immédiat et n'attend pas l'établissement de la session pour afficher son état.

**222 — Préparation de la session d'appel**

L'appel initialise les permissions, les routes audio, la connexion sécurisée et les paramètres média nécessaires. Ces étapes techniques ne doivent pas être exposées sous forme de termes incompréhensibles. L'utilisateur voit un état de connexion simple et honnête.

**223 — États d'appel sortant**

L'interface distingue notamment connexion, appel en cours de signalisation, sonnerie distante, réponse, reconnexion et fin. La mention Sonnerie ne doit apparaître que lorsque le protocole dispose d'une confirmation appropriée, plutôt que sur un simple minuteur local.

**224 — Écran d'appel entrant**

L'appel entrant présente clairement l'identité de l'appelant, son avatar et le type d'appel. Les actions Accepter et Refuser sont suffisamment éloignées pour limiter les erreurs. Les interactions respectent les mécanismes natifs d'appel du système, notamment lorsque le téléphone est verrouillé.

**225 — Sonnerie et vibration**

Les signaux audio et haptiques sont synchronisés avec l'état réel de l'appel. Refuser, accepter ou interrompre l'appel arrête immédiatement la sonnerie. Une notification dupliquée ne doit jamais créer deux sonneries simultanées.

**226 — Compteur de durée d'appel**

Le compteur démarre lorsque l'appel est effectivement établi, non lorsque le premier bouton est pressé. Sa valeur utilise une référence temporelle monotone pour éviter les anomalies liées aux changements d'heure du téléphone. Une reconnexion préserve la sémantique de durée de la session.

**227 — Commandes audio principales**

Microphone, haut-parleur, caméra et raccrochage sont accessibles sans parcourir un menu complexe. Les états activés et désactivés sont immédiatement distincts. Une désactivation du microphone doit affecter réellement le pipeline média avant d'être présentée comme définitive.

**228 — Bascule de la sortie audio**

La sélection entre écouteur, haut-parleur et appareils Bluetooth affiche uniquement les routes disponibles. Lorsqu'un appareil est déconnecté, une route de secours appropriée est sélectionnée. Le contrôle visuel doit refléter la route réellement utilisée, et non la dernière préférence demandée.

**229 — Activation de la vidéo**

Un appel audio peut devenir un appel vidéo selon les options du produit. L'activation gère les permissions, l'initialisation de la caméra et les états du participant distant. Aucun flux caméra ne doit être transmis avant l'action et les autorisations requises.

**230 — Inversion des caméras**

Le passage de la caméra avant à la caméra arrière conserve la session d'appel. La prévisualisation peut brièvement afficher la dernière image ou un état de transition. Le bouton ne doit pas permettre des bascules concurrentes susceptibles de bloquer le périphérique caméra.

**231 — Prévisualisation vidéo personnelle**

Le retour de sa propre caméra est présenté dans une vignette distincte. Celle-ci peut être déplacée vers différentes zones de l'écran. Elle évite les commandes essentielles et se repositionne intelligemment lors d'un changement d'orientation.

**232 — Mise en page des appels collectifs**

Les participants sont organisés dans une grille qui s'adapte à leur nombre et à la taille de l'écran. Un participant activant sa caméra ne doit pas entraîner une reconstruction complète de toute la grille. Les vignettes conservent leur identité et leur position autant que possible.

**233 — Mise en avant de l'intervenant**

Le participant qui parle peut être mis en avant à partir de l'activité audio. Une hystérésis temporelle évite de changer de disposition à chaque bruit bref ou respiration. Les paroles simultanées et les bruits parasites ne doivent pas faire clignoter continuellement la mise en page.

**234 — Dégradation progressive de la qualité**

Lorsque le débit diminue, le système réduit progressivement la qualité vidéo et peut prioriser la voix. La continuité de l'audio est généralement plus importante que la netteté de l'image. Une caméra figée doit être distinguée d'une caméra volontairement désactivée.

**235 — Reconnexion en cours d'appel**

Une rupture temporaire affiche un état de reconnexion sans fermer immédiatement la session. L'utilisateur conserve la possibilité de raccrocher. Les tentatives de rétablissement sont bornées, et un échec définitif conduit à un état de fin cohérent.

**236 — Appel en arrière-plan**

Quitter l'écran d'appel ne signifie pas raccrocher. Un indicateur, une barre d'appel ou une vignette flottante permet de revenir à la session. Les permissions et services d'arrière-plan respectent les contraintes du système d'exploitation.

**237 — Partage d'écran**

Le partage d'écran exige une validation explicite et présente un indicateur persistant pendant sa durée. L'arrêt est facilement accessible. Le pipeline capture uniquement la source autorisée, avec une qualité et une cadence adaptées à la bande passante.

**238 — Liens d'appel et invités**

Un appel peut être rejoint par un lien lorsque cette fonction est disponible. Le participant passe par un écran de préparation indiquant les réglages de microphone et de caméra. Les invités sans compte et les transferts d'appel entre appareils nécessitent des états de session clairement distingués.

**239 — Historique des appels**

Les appels entrants, sortants et manqués sont identifiés par leur icône, leur état et leur date. Les tentatives rapprochées peuvent être regroupées. Un événement d'appel manqué peut également apparaître dans la conversation sans être dupliqué inutilement lors de la synchronisation.

**240 — Fin d'appel propre**

Raccrocher libère les ressources caméra, microphone, audio, réseau et services associés. L'interface revient à son contexte précédent, qu'il s'agisse d'une conversation ou de l'historique. Une fin d'appel distante doit produire le même nettoyage sans laisser de contrôle actif.

WhatsApp a documenté les appels collectifs, le multitâche, le partage de contexte, les appels depuis le Web et le transfert d'appel entre appareils.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://about.fb.com\&sz=32)

Facebook About+2



# **PARTIE XIII — Statuts, chaînes et contenus éphémères**

## **13. Expériences distinctes sans contaminer la messagerie principale**

[Can Netspark filter WhatsApp channels?](https://images.openai.com/static-rsc-4/Kx6NetMqm8kkUTNJiYqIeE4Ey3LDx7hvvdtqi_-iz1nzY9EQ0nRfLjfSXqSNdUO7ufjkXKCZPAzdQ5F-6v0T9_sd_jHkoSqAbGL-BHQI-2LcFLem0MFZ_aCZX1rTZSnFRpTRHpuFDuiFUxh0KCwyTgh4H465xoYpIZJ0eszmTBo?purpose=inline)

Découverte des statuts et chaînes

[WhatsApp will soon roll out a new reply bar for Status on Android and iOS - India Today](https://images.openai.com/static-rsc-4/itPBdeYjl2h0eqemYBycbttN2zGgTYp56_wxQ3ichF7Cq9keZB4dHACt8gqhuBOFEu_VImQJV0Y_9UDUckJy25K-pF8PA34rNDUkkAkIYS-DOdntSPWYlTDcHlBfqJSZfCg2rmx7cgv0c1I6HXkcUN8u-higFtAY5qb5sNc27v8?purpose=inline)

Visionneuse de statut

**241 — Séparation entre actualités et conversations**

Les statuts et chaînes disposent d'un espace identifié distinct du flux des conversations personnelles. Le contenu public ou semi-public ne doit pas interrompre artificiellement les échanges privés. Les compteurs de navigation distinguent la nature des nouvelles activités.

**242 — Anneaux de statut autour des avatars**

Un anneau segmenté peut indiquer les statuts non consultés d'un contact. Le nombre de segments et leur apparence représentent les contenus disponibles. Les segments consultés prennent un état visuel différent sans changer la taille ou la position de l'avatar.

**243 — Priorisation des statuts non consultés**

Les statuts nouveaux sont facilement identifiables et accessibles. Lorsqu'un statut est consulté, sa représentation évolue sans provoquer une réorganisation incompréhensible de toute la page. Les statuts silencieux ou masqués suivent des règles spécifiques.

**244 — Création d'un statut**

L'utilisateur choisit un texte, une photo, une vidéo ou un format pris en charge. Le compositeur est adapté au type de contenu. Les brouillons restent locaux jusqu'à validation et la publication indique clairement son audience.

**245 — Éditeur visuel de statut**

Les textes, stickers, annotations et éléments graphiques disposent de poignées et gestes de déplacement, rotation ou mise à l'échelle. L'objet sélectionné est visuellement identifiable. Les éléments ne doivent pas sortir involontairement des zones utiles de l'écran.

**246 — Audience avant publication**

Le sélecteur de confidentialité indique les personnes susceptibles de voir le statut. L'utilisateur peut modifier son audience sans perdre le contenu en préparation. La décision d'audience est enregistrée avec la publication conformément aux règles de confidentialité.

**247 — Publication et progression**

Un statut en cours de publication possède un état identifiable. Son aperçu local reste visible, mais l'application ne doit pas prétendre qu'il est accessible aux autres avant confirmation. En cas d'échec, une nouvelle tentative réutilise le brouillon existant.

**248 — Visionneuse plein écran**

Le contenu occupe la majorité de l'écran, avec une identité d'auteur, un indicateur temporel et des commandes discrètes. Les textes et contrôles restent lisibles même sur une image très claire. Les zones tactiles de navigation sont suffisamment larges.

**249 — Barre de progression segmentée**

Chaque publication d'un même auteur possède un segment de progression. Les segments terminés sont pleins, le segment courant évolue et les suivants restent en attente. Pour une vidéo, la progression doit suivre le temps média réel plutôt qu'une durée arbitraire.

Sarah

Aujourd'hui, 14:32

# **Enfin le week-end !**

Répondre

Illustration du système de progression et de la superposition des commandes.

**250 — Navigation par zones tactiles**

Un toucher à droite permet généralement de passer au contenu suivant, un toucher à gauche au précédent. Les zones ne doivent pas intercepter les interactions avec les liens, stickers ou commandes. Un glissement peut naviguer entre différents auteurs selon les conventions de la visionneuse.

**251 — Pause par maintien**

Maintenir le doigt sur un statut suspend sa progression et, lorsque pertinent, sa lecture audio ou vidéo. Le relâchement reprend à la même position. La pause doit être immédiate pour permettre la lecture d'un texte long ou l'observation d'une image.

**252 — Préchargement du contenu suivant**

Pendant la consultation d'un statut, les ressources du suivant peuvent être préparées avec des limites de bande passante et de mémoire. La navigation suivante apparaît ainsi rapidement. Un échec de préchargement ne doit pas empêcher de terminer le contenu courant.

**253 — Réponse privée à un statut**

Une réponse peut créer un message dans la conversation privée avec l'auteur, accompagné d'une référence au statut. Le compositeur doit préciser le contexte. L'utilisateur ne doit pas croire qu'il publie un commentaire visible par toute l'audience du statut.

**254 — Réactions et appréciations de statuts**

Un contrôle rapide permet d'exprimer une réaction ou une appréciation selon les fonctions disponibles. Son état visuel évolue immédiatement. L'identité et la visibilité de cette interaction respectent les règles spécifiques au statut, qui diffèrent des réactions dans un groupe.

**255 — Consultation des vues**

L'auteur peut consulter les personnes ayant vu son statut selon les confirmations et préférences applicables. La liste est mise à jour sans perdre son défilement. Le nombre de vues ne doit pas inclure les événements dupliqués d'un même spectateur.

**256 — Expiration automatique**

Un statut ordinaire expire après sa période de disponibilité, généralement 24 heures. Son retrait s'applique aux listes, anneaux et prévisualisations. Un statut expirant pendant sa lecture doit terminer ou quitter cette lecture conformément à une règle définie, sans produire d'écran noir bloqué.

**257 — Découverte et abonnement aux chaînes**

Les chaînes peuvent être découvertes dans un espace dédié, avec recherche, informations et action d'abonnement. La sélection d'une chaîne n'établit pas une conversation privée. La différence entre suivre une publication et écrire à une personne doit être évidente.

**258 — Publications de chaîne**

Les messages d'une chaîne possèdent leur propre modèle de diffusion, de réactions et de consultation. Les compteurs agrégés sont distingués des confirmations individuelles d'une conversation privée. Les fonctions accessibles dépendent du rôle d'abonné ou d'administrateur.

**259 — Notifications de chaînes**

L'utilisateur peut contrôler les notifications sans se désabonner. L'état du bouton est synchronisé avec les préférences réelles. Une chaîne non suivie ou silencieuse ne doit pas réactiver ses notifications après une simple ouverture.

**260 — Isolation des espaces publics**

La découverte de chaînes, les recommandations, promotions ou autres services éventuels restent séparés de l'espace privé de conversation. Les différences de confidentialité sont expliquées. Le design doit empêcher qu'un contenu destiné à une audience publique soit confondu avec un échange chiffré entre personnes.

Meta a développé les statuts avec de nouveaux outils multimédias et distingue explicitement l'onglet Actualités, où se trouvent chaînes et statuts, des conversations privées.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://about.fb.com\&sz=32)

Facebook About+2



# **PARTIE XIV — Recherche, notifications, paramètres et confidentialité**

## **14. La qualité d'un produit se mesure aussi à sa capacité à retrouver, protéger et organiser l'information**

**261 — Recherche globale instantanée**

Le champ de recherche permet de retrouver conversations, contacts, messages et contenus pris en charge. Les résultats locaux apparaissent progressivement dès les premiers caractères. L'interface ne doit pas attendre qu'une recherche globale soit terminée pour afficher les correspondances déjà disponibles.

**262 — Classification des résultats**

Les résultats sont regroupés par type : conversations, contacts, messages, médias ou autres objets. Une correspondance sur un nom ne doit pas être confondue avec un message contenant ce même nom. Chaque résultat fournit suffisamment de contexte pour anticiper sa destination.

**263 — Surlignage des correspondances**

Le texte correspondant à la requête reçoit un surlignage discret, sans modification du contenu original. Le moteur prend en compte les accents, différentes formes Unicode et règles linguistiques pertinentes. Les positions de surlignage doivent correspondre au texte effectivement rendu.

**264 — Filtres par type de contenu**

Des filtres permettent de rechercher spécifiquement des photos, vidéos, liens, documents, vocaux ou sondages selon les fonctions disponibles. Leur activation ne doit pas effacer la requête. Les résultats sont actualisés de manière progressive, avec un état vide explicite.

**265 — Recherche dans une conversation**

Depuis une conversation, une recherche locale permet de parcourir les occurrences précédentes et suivantes. Le nombre de résultats et la position courante sont indiqués lorsque disponibles. La recherche ne doit pas réinitialiser l'historique ou perdre le point de départ de consultation.

**266 — Navigation vers un résultat ancien**

La sélection d'un résultat déclenche le chargement d'une fenêtre de messages autour de l'identifiant ciblé. L'application ne charge pas nécessairement tous les messages intermédiaires. Une fois la cible affichée, l'utilisateur peut explorer son contexte normalement.

**267 — Recherche temporelle**

Un sélecteur de date permet d'accéder à une période précise lorsque cette fonctionnalité est disponible. Si aucun message n'existe le jour choisi, le système positionne l'utilisateur selon une règle prévisible, par exemple près du message chronologiquement le plus proche, avec un contexte explicite.

**268 — Galerie des médias partagés**

Les informations de conversation proposent des sections regroupant médias, liens et documents. Chaque élément est indexé indépendamment de sa position dans l'historique. Un toucher ouvre le contenu ou permet de rejoindre le message auquel il appartient.

**269 — Notifications par conversation**

Les notifications sont regroupées par conversation afin d'éviter une accumulation de lignes indépendantes. Le système met à jour une notification existante lorsqu'un nouveau message arrive. Toucher une notification ouvre le bon compte, la bonne discussion et, si possible, le bon message.

**270 — Réponse depuis une notification**

Une action de réponse rapide permet d'envoyer un message depuis l'interface système lorsque cela est autorisé. Elle utilise la même file d'envoi et les mêmes mécanismes de chiffrement que le compositeur principal. Une erreur ne doit pas faire perdre silencieusement le texte saisi.

**271 — Synchronisation de l'état des notifications**

Lire une conversation sur un autre appareil doit pouvoir actualiser les notifications correspondantes sur les clients connectés. Les notifications ne constituent pas une seconde source de vérité indépendante. L'état non lu est calculé à partir des messages et confirmations pertinentes.

**272 — Paramètres de notification granulaires**

Les messages privés, groupes, appels, réactions et autres catégories peuvent disposer de réglages distincts. Les contrôles indiquent leur portée. Les restrictions de notification du système d'exploitation sont détectées et distinguées des préférences internes de WhatsApp.

**273 — Verrouillage d'une conversation**

Une conversation verrouillée est déplacée ou protégée derrière un mécanisme d'accès adapté. Ses notifications masquent les informations sensibles lorsque requis. Les aperçus, résultats de recherche, widgets et écrans multitâches doivent appliquer la même politique de confidentialité.

**274 — Code secret et authentification locale**

Les mécanismes de protection supplémentaires utilisent les fonctions sécurisées du système lorsque disponibles. Le retour d'arrière-plan peut nécessiter une nouvelle authentification selon la configuration. Un échec ne doit jamais révéler temporairement les messages avant que le verrouillage soit appliqué.

**275 — Messages éphémères**

Un paramètre définit la durée d'expiration applicable aux nouveaux messages concernés. Un événement système informe les participants de son activation. L'expiration est calculée à partir de métadonnées cohérentes et reste applicable même si un appareil était hors ligne au moment prévu.

**276 — Médias à vue unique**

Un média à vue unique est représenté différemment d'une photo ordinaire. Après consommation, son état empêche une réouverture normale. Les possibilités de transfert, de sauvegarde ou de capture sont limitées selon les capacités de la plateforme, sans promettre une protection absolue contre toute reproduction externe.

**277 — Paramètres de visibilité personnelle**

L'utilisateur contrôle notamment qui peut voir sa photo, son statut de présence et certaines informations personnelles. Les règles sont appliquées au partage des données, non uniquement à leur affichage. Une ancienne valeur mise en cache ne doit pas rester visible indéfiniment après une restriction.

**278 — Blocage et signalement**

Le blocage et le signalement sont des actions distinctes, avec des conséquences expliquées. Un interlocuteur bloqué ne peut pas contourner la règle par un autre point d'entrée de l'interface. Le signalement indique ce qui peut être transmis au service pour examen.

**279 — Protection contre les inconnus et arnaques**

Les messages d'expéditeurs inconnus peuvent comporter des avertissements ou actions de protection supplémentaires. Les alertes doivent être suffisamment visibles sans transformer chaque premier contact légitime en erreur. Les signaux de risque restent distincts d'une affirmation certaine de fraude.

**280 — Vérification de sécurité et chiffrement**

La confidentialité des conversations personnelles repose sur le chiffrement de bout en bout, les identités cryptographiques et la gestion des appareils. Les changements de clés, vérifications de sécurité et restrictions doivent être explicables dans l'interface. Le chiffrement ne doit pas être présenté comme couvrant indistinctement tous les services publics ou interactions externes.

WhatsApp documente les contrôles de confidentialité, le verrouillage des conversations, les sauvegardes chiffrées et les protections renforcées du compte. Une nouvelle fonction facultative Scam Alert, dont le déploiement a été annoncé en décembre 2026, illustre également l'intégration de protections directement sur l'appareil.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://faq.whatsapp.com\&sz=32)

WhatsApp Help Center+4



# **PARTIE XV — Architecture technique et qualité perçue**

## **15. Tout ce que l'utilisateur ne voit pas, mais dont il ressent immédiatement l'absence**

Cette dernière partie est fondamentale. Une application peut reproduire exactement les écrans de WhatsApp et pourtant sembler lente, fragile ou artificielle. Il suffit que les états ne soient pas synchronisés, que les composants soient reconstruits inutilement ou que le moindre appel réseau bloque l'interface.

**281 — Inscription, identité et restauration du compte**

La création de compte, la vérification du numéro et les mécanismes de récupération doivent former un parcours cohérent. Les champs respectent les formats internationaux, les erreurs sont localisées et les tentatives sont sécurisées. Une interruption ne doit pas obliger l'utilisateur à recommencer toutes les étapes déjà validées.

**282 — Architecture local-first**

Les conversations, messages, brouillons et index disponibles sont d'abord lus depuis le stockage local. Le démarrage et l'ouverture d'une conversation ne dépendent pas systématiquement de la disponibilité du réseau. Les mises à jour distantes modifient ensuite cet état local par événements.

**283 — File d'opérations persistante**

Chaque envoi, réaction, édition ou autre mutation autorisée est enregistré dans une file persistante avant transmission. L'arrêt brutal du processus ne doit pas perdre une opération déjà confirmée visuellement. La reprise exploite les identifiants existants et ne recrée pas de nouveaux objets.

**284 — Synchronisation multi-appareils**

Chaque appareil autorisé peut fonctionner de manière autonome selon les capacités du protocole. Les messages et états personnels sont synchronisés de manière sécurisée. Lier ou révoquer un appareil constitue une opération authentifiée, dont les conséquences sont répercutées sur l'ensemble du système.

**285 — Modèle événementiel et source de vérité**

Les messages et leurs mutations sont représentés par des objets et événements versionnés. Les listes, badges, recherches et notifications constituent des projections cohérentes de ces données. Un composant ne doit pas posséder sa propre copie mutable d'un compteur partagé sans mécanisme de réconciliation.

**286 — Identifiants immuables**

Chaque message, conversation, média, réaction et opération possède une identité stable. Les composants utilisent cette identité comme clé de rendu. Employer l'index d'une ligne dans une liste comme clé produit des erreurs de sélection, d'animation et de réutilisation des cellules lorsque l'ordre change.

**287 — Transactions atomiques locales**

L'ajout d'un message, l'actualisation de l'aperçu de conversation et la création de l'opération d'envoi doivent être coordonnés transactionnellement. Une panne entre deux écritures ne doit pas laisser un message visible mais absent de la file d'envoi, ou un aperçu ne correspondant à aucun message.

**288 — Reconnexion et rattrapage**

Après une perte de réseau, le client reprend la synchronisation depuis un curseur ou un état fiable. Les événements manquants sont récupérés et les doublons ignorés. L'utilisateur ne doit pas avoir besoin de redémarrer l'application pour retrouver les données reçues pendant son absence.

**289 — Virtualisation des listes**

Les conversations et historiques volumineux n'instancient que les composants nécessaires autour de la zone visible. La virtualisation doit gérer des hauteurs variables, les réactions, les citations et les médias. Recycler une cellule ne doit jamais y laisser apparaître le contenu du message précédent.

**290 — Ancrage du scroll pendant les mutations**

Toute insertion, suppression ou variation de hauteur située au-dessus du viewport est compensée. Le moteur conserve l'identifiant de l'élément visible servant d'ancre ainsi que son décalage en pixels. C'est l'un des mécanismes les plus importants pour éviter la sensation de bug.

**291 — Cache multimédia multiniveau**

Les miniatures, images décodées, médias chiffrés et fichiers accessibles disposent de politiques de cache adaptées. Une image consultée récemment s'affiche sans redemander inutilement le réseau. Les éléments moins utilisés sont évincés sans compromettre les messages ou brouillons persistants.

**292 — Ordonnancement des traitements**

La saisie, le scroll et les feedbacks tactiles sont prioritaires sur l'indexation, les miniatures, les sauvegardes et autres tâches de fond. Les traitements lourds sont isolés du thread d'interface. Les travaux devenus inutiles sont annulés, par exemple lorsqu'un utilisateur quitte une recherche.

**293 — Budgets de performance mesurables**

Pour une reproduction premium, viser un feedback local inférieur à 50 ms, une apparition de message optimiste inférieure à 100 ms et une ouverture de conversation locale sous 150 à 250 ms sur un appareil de référence. À 60 Hz, une image dispose d'environ 16,7 ms ; à 120 Hz, 8,3 ms.

**294 — Accessibilité complète**

Chaque contrôle possède un nom accessible, un rôle et un état. Les lecteurs d'écran peuvent parcourir un message, connaître son auteur, son heure et ses réactions, puis accéder aux actions associées. Les grandes polices, contrastes renforcés et préférences de réduction des animations sont supportés.

**295 — Internationalisation réelle**

Le système prend en charge les langues droite-gauche, les textes mixtes, les formats de date, les pluriels et les différentes longueurs de traduction. Les contraintes de disposition sont directionnelles plutôt que codées en gauche-droite. Aucun texte essentiel ne doit être coupé à cause d'une traduction plus longue.

**296 — Adaptation Web, Desktop, tablette et fenêtre redimensionnée**

Une interface large peut afficher simultanément la liste des conversations et leur contenu. Les menus utilisent la souris, les raccourcis clavier, les états hover et focus appropriés. Redimensionner une fenêtre ne réinitialise ni les brouillons ni les lecteurs audio.

**297 — Stockage, sauvegarde et migration**

La gestion du stockage permet d'identifier les conversations et médias volumineux. Les opérations de nettoyage distinguent suppression locale, suppression de message et sauvegarde. Une migration vers un nouvel appareil vérifie l'intégrité des données transférées et permet de reprendre après interruption.

**298 — Compatibilité et fonctions additionnelles**

Les nouvelles fonctionnalités, comme les outils IA, l'interopérabilité, les comptes multiples ou services commerciaux, sont activées selon les capacités, régions, versions et permissions disponibles. Un ancien client affiche une représentation compatible lorsqu'il ne comprend pas un nouveau type d'objet. Il ne doit jamais planter en recevant un événement inconnu.

**299 — Observabilité et tests de robustesse**

La qualité est vérifiée sur les véritables parcours utilisateurs : latence d'envoi, frames perdues, erreurs de scroll, messages dupliqués, consommation mémoire et crashs. La télémétrie exclut le contenu privé et les secrets. Des tests injectent des pertes réseau, événements désordonnés, interruptions et changements de configuration.

**300 — Cohérence totale du produit**

Aucune fonctionnalité ne peut être considérée comme terminée tant qu'elle n'est pas cohérente avec les notifications, la recherche, le hors-ligne, les permissions, les autres appareils, les citations, les médias, l'accessibilité et les mécanismes de suppression. La définition de « terminé » inclut tous les états secondaires et leurs transitions, pas uniquement le scénario nominal.

L'architecture multi-appareils de WhatsApp, notamment son approche de distribution chiffrée entre appareils, est documentée par les équipes d'ingénierie de Meta. Les choix de stockage local, de réconciliation, de virtualisation et de budgets de performance proposés ici sont une architecture cible, non une affirmation sur chaque détail interne du logiciel propriétaire.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://engineering.fb.com\&sz=32)

Engineering at Meta+4



# **Synthèse — Ce qui fait réellement la qualité de WhatsApp**

Les 300 spécifications précédentes reposent sur un nombre relativement restreint de principes architecturaux. C'est leur application systématique qui produit cette impression de qualité.

## **1. Chaque interaction possède un cycle de vie complet**

Un développeur moyen implémente une fonctionnalité. Un excellent ingénieur produit implémente tous les états possibles de cette fonctionnalité et toutes les transitions entre ces états.

Le réseau ne doit jamais déterminer directement la réactivité de l'interface.

## **2. Les budgets de qualité doivent être contractuels**

Les valeurs suivantes constituent des objectifs proposés pour une application de niveau premium.

Feedback tactile et visuel

# **≤ 50 ms**

Mutation optimiste visible

# **≤ 100 ms**

Ouverture d'un chat local

# **150–250 ms**

Fluidité cible

# **60–120 FPS**

Déplacement involontaire du scroll

# **0 px**

Messages dupliqués

# **0**

Perte de brouillon déjà persisté

# **0**

Flash lors d'une transition locale

# **0**

## **3. Une fonctionnalité simple représente en réalité des dizaines de scénarios**

Reprenons précisément ton exemple de réaction à un message.

| Scénario                                       | Comportement attendu                          |
| ---------------------------------------------- | --------------------------------------------- |
| Première réaction                              | Apparition progressive de la capsule          |
| Deuxième réaction identique                    | Mise à jour animée du compteur                |
| Nouvel emoji                                   | Extension de la capsule                       |
| Passage de 9 à 10                              | Adaptation de largeur sans déplacement brutal |
| Changement d'emoji                             | Remplacement atomique                         |
| Retrait d'une réaction                         | Décrémentation du compteur                    |
| Retrait du dernier emoji de son type           | Disparition de cet emoji                      |
| Retrait de la dernière réaction                | Disparition de la capsule                     |
| Pression sur la capsule                        | Ouverture du détail                           |
| Réaction pendant la consultation du détail     | Mise à jour temps réel                        |
| Retrait pendant la consultation                | Suppression de la ligne correspondante        |
| Réaction hors ligne                            | Mise à jour locale immédiate                  |
| Reconnexion                                    | Synchronisation sans duplication              |
| Réaction depuis un autre appareil              | Mise à jour de l'état local                   |
| Deux réactions simultanées                     | Agrégation correcte                           |
| Événement réseau reçu deux fois                | Aucune double comptabilisation                |
| Suppression du message                         | Traitement des réactions associées            |
| Message hors écran                             | Mise à jour des données sans rendu inutile    |
| Changement de thème                            | Adaptation immédiate du composant             |
| Police agrandie                                | Adaptation des dimensions                     |
| Mode RTL                                       | Positionnement directionnel correct           |
| Réduction des animations                       | Transition alternative accessible             |
| Fermeture de l'application pendant la mutation | Restauration cohérente                        |
| Réaction à un ancien message                   | Aucun déplacement de l'historique courant     |
| Échec définitif                                | Réconciliation de l'état optimiste            |

**Ce que l'utilisateur perçoit comme un petit emoji avec un chiffre à côté représente en réalité un composant distribué, persistant, animé, accessible et concurrent.**

C'est précisément cette complexité maîtrisée qui donne une impression de simplicité.

## **4. Le niveau de finition doit faire partie de la définition de « terminé »**

### **Definition of Done**

Checklist d'acceptation pour chaque fonctionnalité

## **0/15**

Tous les états visuels sont définis.

Les animations sont interruptibles et réversibles.

L'interface fonctionne sans connexion réseau.

Les opérations concurrentes convergent correctement.

Les brouillons et mutations sont persistés.

Le scroll est conservé pendant les mises à jour.

Les erreurs sont récupérables.

Les actions sont naturellement découvrables.

Les permissions sont vérifiées.

Les différents appareils restent cohérents.

Les cas extrêmes et interruptions sont testés.

L'accessibilité et l'internationalisation sont validées.

Les performances sont mesurées sur appareil réel.

Le résultat visuel est vérifié dans tous les thèmes.

Aucune régression n'est introduite dans les composants associés.

&#x20;Copier la checklist

## **5. La différence entre une application fonctionnelle et une excellente application**

| Application ordinaire                      | Application de niveau WhatsApp                                         |
| ------------------------------------------ | ---------------------------------------------------------------------- |
| Le bouton déclenche une requête            | Le bouton donne immédiatement un feedback                              |
| Le serveur répond avant l'affichage        | L'interface est optimiste et réconciliée                               |
| Les animations sont décoratives            | Les animations expliquent les changements                              |
| Les composants sont indépendants           | Les composants partagent des contrats                                  |
| Les erreurs génèrent des pop-ups           | Les erreurs sont traitées au bon niveau                                |
| La liste est rechargée                     | Seuls les éléments concernés évoluent                                  |
| Le scroll est parfois réinitialisé         | La position de lecture est préservée                                   |
| Le hors-ligne est un cas d'erreur          | Le hors-ligne est un état normal                                       |
| Les fonctionnalités sont testées isolément | Toutes leurs interactions sont testées                                 |
| Le design correspond à une maquette        | Le design existe dans tous les états possibles                         |
| Le développeur vérifie que ça marche       | L'équipe vérifie que rien ne donne une impression de dysfonctionnement |

**Périmètre couvert : 300 spécifications, 15 domaines fonctionnels et techniques, avec des prototypes illustrant plusieurs micro-interactions.**

Cette spécification constitue une rétroconception fonctionnelle et ergonomique approfondie. Elle n'est pas un audit instrumenté du binaire de WhatsApp : les durées exactes des animations, courbes de Bézier, dimensions au pixel près et algorithmes internes ne sont pas tous publiquement accessibles. Les fonctions régionales, notamment certains paiements et parcours WhatsApp Business, ne sont pas détaillées exhaustivement ici.

La conclusion fondamentale est que **la qualité d'une application n'est pas proportionnelle au nombre de fonctionnalités qu'elle possède, mais au nombre de situations qu'elle a correctement anticipées pour chacune d'entre elles.**

Une application exceptionnelle ne demande jamais à l'utilisateur de comprendre sa complexité technique. Elle l'absorbe entièrement à sa place.